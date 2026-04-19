use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::domain::entities::{Wallet, WalletTransaction};
use crate::error::AppError;

#[async_trait]
pub trait WalletRepository: Send + Sync {
    async fn find_by_id(&self, id: Uuid) -> Result<Wallet, AppError>;
    async fn deposit(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError>;
    async fn withdraw(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError>;
    async fn transfer(
        &self,
        from_wallet_id: Uuid,
        to_wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError>;
    async fn find_transaction_by_reference(
        &self,
        reference_id: &str,
    ) -> Result<Option<WalletTransaction>, AppError>;
    async fn sum_deposits_since(
        &self,
        wallet_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Decimal, AppError>;
    async fn sum_withdrawals_since(
        &self,
        wallet_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Decimal, AppError>;
    async fn find_reserved_transactions_older_than(
        &self,
        before: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<WalletTransaction>, AppError>;
    async fn reconcile_reserved_transaction(&self, transaction_id: Uuid) -> Result<(), AppError>;
}
