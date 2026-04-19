use std::sync::Arc;

use rust_decimal::Decimal;
use sqlx::postgres::PgPoolOptions;
use titan_wallet::adapter::{
    lock::redis_lock::RedisLock, persistence::postgres_repo::PostgresWalletRepository,
};
use titan_wallet::error::AppError;
use titan_wallet::interface::wallet_repository::WalletRepository;
use titan_wallet::service_logic::service::wallet_service::WalletService;
use uuid::Uuid;

fn test_wallet_db_url() -> String {
    std::env::var("TEST_WALLET_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@127.0.0.1:5432/wallet_db".to_string())
}

fn test_redis_url() -> String {
    std::env::var("TEST_REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string())
}

async fn setup_pool() -> sqlx::PgPool {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&test_wallet_db_url())
        .await
        .expect("connect wallet test db");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run wallet migrations");

    sqlx::query("TRUNCATE TABLE ledger_entries, transactions, wallets RESTART IDENTITY")
        .execute(&pool)
        .await
        .expect("truncate wallet tables");

    pool
}

fn build_service(pool: sqlx::PgPool) -> WalletService {
    let repo = Arc::new(PostgresWalletRepository::new(pool));
    let lock = Arc::new(RedisLock::new(&test_redis_url()).expect("connect redis"));

    WalletService::new(
        repo,
        lock,
        10_000,
        Decimal::new(25000000, 2),
        Decimal::new(100000000, 2),
        Decimal::new(25000000, 2),
        Decimal::new(100000000, 2),
        Decimal::new(50000000, 2),
    )
}

async fn seed_wallet(pool: &sqlx::PgPool, wallet_id: Uuid, user_id: Uuid, balance: Decimal) {
    sqlx::query(
        "INSERT INTO wallets (id, user_id, balance, currency, version, created_at) VALUES ($1,$2,$3,'THB',0,NOW())",
    )
    .bind(wallet_id)
    .bind(user_id)
    .bind(balance)
    .execute(pool)
    .await
    .expect("seed wallet");
}

#[tokio::test]
async fn transfer_withdraw_2phase_and_idempotency_should_work() {
    let pool = setup_pool().await;
    let service = build_service(pool.clone());

    let wallet_a = Uuid::new_v4();
    let wallet_b = Uuid::new_v4();
    seed_wallet(&pool, wallet_a, Uuid::new_v4(), Decimal::new(100000, 2)).await;
    seed_wallet(&pool, wallet_b, Uuid::new_v4(), Decimal::new(10000, 2)).await;

    let transfer_ref = format!("transfer-{}", Uuid::new_v4());
    let transfer_tx = service
        .transfer(
            wallet_a,
            wallet_b,
            Decimal::new(10000, 2),
            transfer_ref.clone(),
        )
        .await
        .expect("first transfer");

    let transfer_tx_retry = service
        .transfer(wallet_a, wallet_b, Decimal::new(10000, 2), transfer_ref)
        .await
        .expect("idempotent transfer retry");

    assert_eq!(transfer_tx, transfer_tx_retry);

    let withdraw_tx = service
        .withdraw(
            wallet_b,
            Decimal::new(5000, 2),
            format!("withdraw-{}", Uuid::new_v4()),
        )
        .await
        .expect("withdraw");

    let tx_status: String = sqlx::query_scalar("SELECT status FROM transactions WHERE id = $1")
        .bind(transfer_tx)
        .fetch_one(&pool)
        .await
        .expect("transfer tx status");
    assert_eq!(tx_status, "COMPLETED");

    let withdraw_status: String =
        sqlx::query_scalar("SELECT status FROM transactions WHERE id = $1")
            .bind(withdraw_tx)
            .fetch_one(&pool)
            .await
            .expect("withdraw tx status");
    assert_eq!(withdraw_status, "COMPLETED");

    let balance_a: Decimal = sqlx::query_scalar("SELECT balance FROM wallets WHERE id = $1")
        .bind(wallet_a)
        .fetch_one(&pool)
        .await
        .expect("balance a");
    let balance_b: Decimal = sqlx::query_scalar("SELECT balance FROM wallets WHERE id = $1")
        .bind(wallet_b)
        .fetch_one(&pool)
        .await
        .expect("balance b");

    assert_eq!(balance_a, Decimal::new(90000, 2));
    assert_eq!(balance_b, Decimal::new(15000, 2));

    let reserve_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entries WHERE entry_type IN ('TRANSFER_RESERVE','WITHDRAW_RESERVE')",
    )
    .fetch_one(&pool)
    .await
    .expect("reserve count");
    assert_eq!(reserve_count, 2);
}

#[tokio::test]
async fn deposit_velocity_limit_should_block_excessive_daily_amount() {
    let pool = setup_pool().await;
    let repo = Arc::new(PostgresWalletRepository::new(pool.clone()));
    let lock = Arc::new(RedisLock::new(&test_redis_url()).expect("connect redis"));
    let service = WalletService::new(
        repo,
        lock,
        10_000,
        Decimal::new(25000000, 2),
        Decimal::new(10000, 2),
        Decimal::new(25000000, 2),
        Decimal::new(100000000, 2),
        Decimal::new(50000000, 2),
    );

    let wallet_id = Uuid::new_v4();
    seed_wallet(&pool, wallet_id, Uuid::new_v4(), Decimal::new(0, 2)).await;

    let _ = service
        .deposit(
            wallet_id,
            Decimal::new(6000, 2),
            format!("deposit-{}", Uuid::new_v4()),
        )
        .await
        .expect("first deposit");

    let second = service
        .deposit(
            wallet_id,
            Decimal::new(5000, 2),
            format!("deposit-{}", Uuid::new_v4()),
        )
        .await;

    match second {
        Err(AppError::Validation(msg)) if msg.contains("daily deposit limit") => {}
        other => panic!("expected daily limit validation, got: {other:?}"),
    }
}

#[tokio::test]
async fn stress_withdraw_concurrency_should_not_overdraw_wallet() {
    let pool = setup_pool().await;
    let service = Arc::new(build_service(pool.clone()));

    let wallet_id = Uuid::new_v4();
    seed_wallet(&pool, wallet_id, Uuid::new_v4(), Decimal::new(10000, 2)).await;

    let mut handles = Vec::new();
    for i in 0..40 {
        let svc = service.clone();
        let reference = format!("stress-withdraw-{}-{}", Uuid::new_v4(), i);
        handles.push(tokio::spawn(async move {
            svc.withdraw(wallet_id, Decimal::new(500, 2), reference)
                .await
        }));
    }

    let mut success = 0;
    for handle in handles {
        let result = handle.await.expect("task join");
        if result.is_ok() {
            success += 1;
        }
    }

    assert_eq!(success, 20);
    let balance: Decimal = sqlx::query_scalar("SELECT balance FROM wallets WHERE id = $1")
        .bind(wallet_id)
        .fetch_one(&pool)
        .await
        .expect("read final balance");
    assert_eq!(balance, Decimal::new(0, 2));
}

#[tokio::test]
async fn reconciliation_should_fail_reserved_and_refund_balance() {
    let pool = setup_pool().await;
    let repo = Arc::new(PostgresWalletRepository::new(pool.clone()));

    let wallet_id = Uuid::new_v4();
    seed_wallet(&pool, wallet_id, Uuid::new_v4(), Decimal::new(5000, 2)).await;

    let tx_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO transactions (id, reference_id, tx_type, status, created_at) VALUES ($1,$2,'WITHDRAW','RESERVED',NOW() - INTERVAL '10 minutes')",
    )
    .bind(tx_id)
    .bind(format!("recon-{}", Uuid::new_v4()))
    .execute(&pool)
    .await
    .expect("insert reserved tx");

    sqlx::query("UPDATE wallets SET balance = balance - $1, version = version + 1 WHERE id = $2")
        .bind(Decimal::new(1000, 2))
        .bind(wallet_id)
        .execute(&pool)
        .await
        .expect("simulate reserved debit");

    sqlx::query(
        "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,'WITHDRAW_RESERVE',NOW() - INTERVAL '10 minutes')",
    )
    .bind(Uuid::new_v4())
    .bind(tx_id)
    .bind(wallet_id)
    .bind(Decimal::new(-1000, 2))
    .execute(&pool)
    .await
    .expect("insert reserve ledger");

    repo.reconcile_reserved_transaction(tx_id)
        .await
        .expect("reconcile reserved tx");

    let status: String = sqlx::query_scalar("SELECT status FROM transactions WHERE id = $1")
        .bind(tx_id)
        .fetch_one(&pool)
        .await
        .expect("read tx status");
    assert_eq!(status, "FAILED");

    let balance: Decimal = sqlx::query_scalar("SELECT balance FROM wallets WHERE id = $1")
        .bind(wallet_id)
        .fetch_one(&pool)
        .await
        .expect("read wallet balance");
    assert_eq!(balance, Decimal::new(5000, 2));
}
