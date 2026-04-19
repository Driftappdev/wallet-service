use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use lib_package::{runtime::shutdown_signal, telemetry::init_json_subscriber};
use secrecy::ExposeSecret;
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;

use titan_wallet::adapter::grpc::server::WalletGrpcServer;
use titan_wallet::adapter::http::routes::{wallet_http_routes, HttpState};
use titan_wallet::adapter::lock::redis_lock::RedisLock;
use titan_wallet::adapter::persistence::postgres_repo::PostgresWalletRepository;
use titan_wallet::config::config::AppConfig;
use titan_wallet::proto::wallet_service_server::WalletServiceServer;
use titan_wallet::service_logic::handler::wallet_handler::WalletHandler;
use titan_wallet::service_logic::service::wallet_service::WalletService;
use titan_wallet::service_logic::worker::reconciliation_worker::start_reconciliation_worker;

#[tokio::main]
async fn main() -> Result<()> {
    let config = AppConfig::load()?;
    init_json_subscriber(&config.service_name, "info");

    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .connect(config.database_url.expose_secret())
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    let lock = Arc::new(RedisLock::new(config.redis_url.expose_secret())?);
    let repo = Arc::new(PostgresWalletRepository::new(pool.clone()));

    let service = Arc::new(WalletService::new(
        repo.clone(),
        lock,
        config.wallet_lock_ttl_ms,
        config.max_deposit_amount,
        config.max_daily_deposit_amount,
        config.max_withdraw_amount,
        config.max_daily_withdraw_amount,
        config.max_transfer_amount,
    ));
    let handler = Arc::new(WalletHandler::new(service));

    let grpc_handler = WalletGrpcServer::new(
        handler.clone(),
        config.hmac_secret.expose_secret().to_string(),
    );
    start_reconciliation_worker(
        repo,
        config.reconciliation_interval_seconds,
        config.reserved_timeout_seconds,
    );

    let metrics_addr = SocketAddr::from(([0, 0, 0, 0], config.http_metrics_port));
    let http_app = wallet_http_routes(HttpState {
        db_pool: pool.clone(),
        handler,
        hmac_secret: config.hmac_secret.expose_secret().to_string(),
    });

    tokio::spawn(async move {
        match tokio::net::TcpListener::bind(metrics_addr).await {
            Ok(listener) => {
                tracing::info!(address = %metrics_addr, "health server started");
                if let Err(e) = axum::serve(listener, http_app).await {
                    tracing::error!(error = %e, "health server failed");
                }
            }
            Err(e) => tracing::error!(error = %e, "cannot bind health server"),
        }
    });

    let grpc_addr: SocketAddr = format!("{}:{}", config.host, config.grpc_port).parse()?;
    tracing::info!(address = %grpc_addr, "wallet gRPC server started");

    Server::builder()
        .add_service(WalletServiceServer::new(grpc_handler))
        .serve_with_shutdown(grpc_addr, shutdown_signal())
        .await?;

    tracing::info!("wallet-service stopped");
    Ok(())
}
