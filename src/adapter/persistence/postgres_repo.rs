use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::domain::entities::{Wallet, WalletTransaction};
use crate::error::AppError;
use crate::interface::wallet_repository::WalletRepository;

pub struct PostgresWalletRepository {
    pool: PgPool,
}

impl PostgresWalletRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WalletRepository for PostgresWalletRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Wallet, AppError> {
        let rec = sqlx::query(
            r#"
            SELECT id, user_id, balance, currency, version, created_at
            FROM wallets
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let Some(row) = rec else {
            return Err(AppError::NotFound("wallet not found".to_string()));
        };

        Ok(Wallet {
            id: row
                .try_get("id")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            user_id: row
                .try_get("user_id")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            balance: row
                .try_get("balance")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            currency: row
                .try_get("currency")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            version: row
                .try_get("version")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            created_at: row
                .try_get("created_at")
                .map_err(|e| AppError::Infra(e.to_string()))?,
        })
    }

    async fn deposit(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let existing = sqlx::query("SELECT id FROM transactions WHERE reference_id = $1")
            .bind(&reference_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        if let Some(row) = existing {
            let existing_id: Uuid = row
                .try_get("id")
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Err(AppError::Conflict(existing_id.to_string()));
        }

        let wallet_row = sqlx::query("SELECT id FROM wallets WHERE id = $1 FOR UPDATE")
            .bind(wallet_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        if wallet_row.is_none() {
            return Err(AppError::NotFound("wallet not found".to_string()));
        }

        let tx_id = Uuid::new_v4();

        sqlx::query(
            "INSERT INTO transactions (id, reference_id, tx_type, status, created_at) VALUES ($1,$2,$3,$4,NOW())",
        )
        .bind(tx_id)
        .bind(&reference_id)
        .bind("DEPOSIT")
        .bind("COMPLETED")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(ledger_id)
        .bind(tx_id)
        .bind(wallet_id)
        .bind(amount)
        .bind("DEPOSIT")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query(
            "UPDATE wallets SET balance = balance + $1, version = version + 1 WHERE id = $2",
        )
        .bind(amount)
        .bind(wallet_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        Ok(tx_id)
    }

    async fn withdraw(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let existing = sqlx::query("SELECT id FROM transactions WHERE reference_id = $1")
            .bind(&reference_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        if let Some(row) = existing {
            let existing_id: Uuid = row
                .try_get("id")
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Err(AppError::Conflict(existing_id.to_string()));
        }

        let wallet_row = sqlx::query("SELECT balance FROM wallets WHERE id = $1 FOR UPDATE")
            .bind(wallet_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        let Some(row) = wallet_row else {
            return Err(AppError::NotFound("wallet not found".to_string()));
        };
        let balance: Decimal = row
            .try_get("balance")
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let tx_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO transactions (id, reference_id, tx_type, status, created_at) VALUES ($1,$2,$3,$4,NOW())",
        )
        .bind(tx_id)
        .bind(&reference_id)
        .bind("WITHDRAW")
        .bind("PENDING")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        if balance < amount {
            sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
                .bind("FAILED")
                .bind(tx_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            tx.commit()
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Err(AppError::InsufficientFunds);
        }

        let reserve_ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(reserve_ledger_id)
        .bind(tx_id)
        .bind(wallet_id)
        .bind(-amount)
        .bind("WITHDRAW_RESERVE")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
            .bind("RESERVED")
            .bind(tx_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query(
            "UPDATE wallets SET balance = balance - $1, version = version + 1 WHERE id = $2",
        )
        .bind(amount)
        .bind(wallet_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let commit_ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(commit_ledger_id)
        .bind(tx_id)
        .bind(wallet_id)
        .bind(-amount)
        .bind("WITHDRAW_COMMIT")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
            .bind("COMPLETED")
            .bind(tx_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        Ok(tx_id)
    }

    async fn transfer(
        &self,
        from_wallet_id: Uuid,
        to_wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }
        if from_wallet_id == to_wallet_id {
            return Err(AppError::Validation(
                "from_wallet_id and to_wallet_id must be different".to_string(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let existing = sqlx::query("SELECT id FROM transactions WHERE reference_id = $1")
            .bind(&reference_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        if let Some(row) = existing {
            let existing_id: Uuid = row
                .try_get("id")
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Err(AppError::Conflict(existing_id.to_string()));
        }

        let (first_wallet, second_wallet) = if from_wallet_id.as_u128() <= to_wallet_id.as_u128() {
            (from_wallet_id, to_wallet_id)
        } else {
            (to_wallet_id, from_wallet_id)
        };

        let first_row = sqlx::query("SELECT id, balance FROM wallets WHERE id = $1 FOR UPDATE")
            .bind(first_wallet)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        if first_row.is_none() {
            return Err(AppError::NotFound(
                "source or destination wallet not found".to_string(),
            ));
        }
        let second_row = sqlx::query("SELECT id, balance FROM wallets WHERE id = $1 FOR UPDATE")
            .bind(second_wallet)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        if second_row.is_none() {
            return Err(AppError::NotFound(
                "source or destination wallet not found".to_string(),
            ));
        }

        let source_balance_row = sqlx::query("SELECT balance FROM wallets WHERE id = $1")
            .bind(from_wallet_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        let source_balance: Decimal = source_balance_row
            .try_get("balance")
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let tx_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO transactions (id, reference_id, tx_type, status, created_at) VALUES ($1,$2,$3,$4,NOW())",
        )
        .bind(tx_id)
        .bind(&reference_id)
        .bind("TRANSFER")
        .bind("PENDING")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        if source_balance < amount {
            sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
                .bind("FAILED")
                .bind(tx_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            tx.commit()
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Err(AppError::InsufficientFunds);
        }

        let reserve_ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(reserve_ledger_id)
        .bind(tx_id)
        .bind(from_wallet_id)
        .bind(-amount)
        .bind("TRANSFER_RESERVE")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
            .bind("RESERVED")
            .bind(tx_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query(
            "UPDATE wallets SET balance = balance - $1, version = version + 1 WHERE id = $2",
        )
        .bind(amount)
        .bind(from_wallet_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query(
            "UPDATE wallets SET balance = balance + $1, version = version + 1 WHERE id = $2",
        )
        .bind(amount)
        .bind(to_wallet_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let source_commit_ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(source_commit_ledger_id)
        .bind(tx_id)
        .bind(from_wallet_id)
        .bind(-amount)
        .bind("TRANSFER_OUT_COMMIT")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let destination_commit_ledger_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
        )
        .bind(destination_commit_ledger_id)
        .bind(tx_id)
        .bind(to_wallet_id)
        .bind(amount)
        .bind("TRANSFER_IN_COMMIT")
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        sqlx::query("UPDATE transactions SET status = $1 WHERE id = $2")
            .bind("COMPLETED")
            .bind(tx_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        Ok(tx_id)
    }

    async fn find_transaction_by_reference(
        &self,
        reference_id: &str,
    ) -> Result<Option<WalletTransaction>, AppError> {
        let rec = sqlx::query(
            r#"
            SELECT id, reference_id, tx_type, status, created_at
            FROM transactions
            WHERE reference_id = $1
            "#,
        )
        .bind(reference_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let Some(row) = rec else {
            return Ok(None);
        };

        Ok(Some(WalletTransaction {
            id: row
                .try_get("id")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            reference_id: row
                .try_get("reference_id")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            tx_type: row
                .try_get("tx_type")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            status: row
                .try_get("status")
                .map_err(|e| AppError::Infra(e.to_string()))?,
            created_at: row
                .try_get("created_at")
                .map_err(|e| AppError::Infra(e.to_string()))?,
        }))
    }

    async fn sum_deposits_since(
        &self,
        wallet_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Decimal, AppError> {
        let total: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(amount), 0)
            FROM ledger_entries
            WHERE wallet_id = $1
              AND entry_type = 'DEPOSIT'
              AND created_at >= $2
            "#,
        )
        .bind(wallet_id)
        .bind(since)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        Ok(total)
    }

    async fn sum_withdrawals_since(
        &self,
        wallet_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Decimal, AppError> {
        let total: Decimal = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(ABS(amount)), 0)
            FROM ledger_entries
            WHERE wallet_id = $1
              AND entry_type = 'WITHDRAW_COMMIT'
              AND created_at >= $2
            "#,
        )
        .bind(wallet_id)
        .bind(since)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        Ok(total)
    }

    async fn find_reserved_transactions_older_than(
        &self,
        before: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<WalletTransaction>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT id, reference_id, tx_type, status, created_at
            FROM transactions
            WHERE status = 'RESERVED'
              AND created_at <= $1
            ORDER BY created_at ASC
            LIMIT $2
            "#,
        )
        .bind(before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Infra(e.to_string()))?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(WalletTransaction {
                id: row
                    .try_get("id")
                    .map_err(|e| AppError::Infra(e.to_string()))?,
                reference_id: row
                    .try_get("reference_id")
                    .map_err(|e| AppError::Infra(e.to_string()))?,
                tx_type: row
                    .try_get("tx_type")
                    .map_err(|e| AppError::Infra(e.to_string()))?,
                status: row
                    .try_get("status")
                    .map_err(|e| AppError::Infra(e.to_string()))?,
                created_at: row
                    .try_get("created_at")
                    .map_err(|e| AppError::Infra(e.to_string()))?,
            });
        }
        Ok(out)
    }

    async fn reconcile_reserved_transaction(&self, transaction_id: Uuid) -> Result<(), AppError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let tx_row =
            sqlx::query("SELECT tx_type, status FROM transactions WHERE id = $1 FOR UPDATE")
                .bind(transaction_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;

        let Some(tx_row) = tx_row else {
            tx.commit()
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Ok(());
        };

        let tx_type: String = tx_row
            .try_get("tx_type")
            .map_err(|e| AppError::Infra(e.to_string()))?;
        let status: String = tx_row
            .try_get("status")
            .map_err(|e| AppError::Infra(e.to_string()))?;
        if status != "RESERVED" {
            tx.commit()
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;
            return Ok(());
        }

        match tx_type.as_str() {
            "WITHDRAW" => {
                let reserve_rows = sqlx::query(
                    r#"
                    SELECT wallet_id, amount
                    FROM ledger_entries
                    WHERE transaction_id = $1
                      AND entry_type = 'WITHDRAW_RESERVE'
                    "#,
                )
                .bind(transaction_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;

                let commit_exists: i64 = sqlx::query_scalar(
                    r#"
                    SELECT COUNT(*)
                    FROM ledger_entries
                    WHERE transaction_id = $1
                      AND entry_type = 'WITHDRAW_COMMIT'
                    "#,
                )
                .bind(transaction_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;

                if commit_exists == 0 {
                    for row in reserve_rows {
                        let wallet_id: Uuid = row
                            .try_get("wallet_id")
                            .map_err(|e| AppError::Infra(e.to_string()))?;
                        let amount: Decimal = row
                            .try_get("amount")
                            .map_err(|e| AppError::Infra(e.to_string()))?;
                        let refund_amount = amount.abs();
                        sqlx::query(
                            "UPDATE wallets SET balance = balance + $1, version = version + 1 WHERE id = $2",
                        )
                        .bind(refund_amount)
                        .bind(wallet_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::Infra(e.to_string()))?;

                        let release_entry_id = Uuid::new_v4();
                        sqlx::query(
                            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
                        )
                        .bind(release_entry_id)
                        .bind(transaction_id)
                        .bind(wallet_id)
                        .bind(refund_amount)
                        .bind("WITHDRAW_RELEASE")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::Infra(e.to_string()))?;
                    }
                }
            }
            "TRANSFER" => {
                let reserve_row = sqlx::query(
                    r#"
                    SELECT wallet_id, amount
                    FROM ledger_entries
                    WHERE transaction_id = $1
                      AND entry_type = 'TRANSFER_RESERVE'
                    LIMIT 1
                    "#,
                )
                .bind(transaction_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;

                let out_commit_exists: i64 = sqlx::query_scalar(
                    r#"
                    SELECT COUNT(*)
                    FROM ledger_entries
                    WHERE transaction_id = $1
                      AND entry_type IN ('TRANSFER_OUT_COMMIT', 'TRANSFER_IN_COMMIT')
                    "#,
                )
                .bind(transaction_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| AppError::Infra(e.to_string()))?;

                if out_commit_exists == 0 {
                    if let Some(row) = reserve_row {
                        let source_wallet_id: Uuid = row
                            .try_get("wallet_id")
                            .map_err(|e| AppError::Infra(e.to_string()))?;
                        let reserve_amount: Decimal = row
                            .try_get("amount")
                            .map_err(|e| AppError::Infra(e.to_string()))?;
                        let refund_amount = reserve_amount.abs();

                        sqlx::query(
                            "UPDATE wallets SET balance = balance + $1, version = version + 1 WHERE id = $2",
                        )
                        .bind(refund_amount)
                        .bind(source_wallet_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::Infra(e.to_string()))?;

                        let release_entry_id = Uuid::new_v4();
                        sqlx::query(
                            "INSERT INTO ledger_entries (id, transaction_id, wallet_id, amount, entry_type, created_at) VALUES ($1,$2,$3,$4,$5,NOW())",
                        )
                        .bind(release_entry_id)
                        .bind(transaction_id)
                        .bind(source_wallet_id)
                        .bind(refund_amount)
                        .bind("TRANSFER_RELEASE")
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::Infra(e.to_string()))?;
                    }
                }
            }
            _ => {}
        }

        sqlx::query("UPDATE transactions SET status = 'FAILED' WHERE id = $1")
            .bind(transaction_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;
        Ok(())
    }
}
