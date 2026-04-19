use std::sync::Arc;

use chrono::Utc;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::error::AppError;
use crate::interface::distributed_lock::DistributedLock;
use crate::interface::wallet_repository::WalletRepository;

pub struct WalletService {
    repo: Arc<dyn WalletRepository>,
    lock: Arc<dyn DistributedLock>,
    lock_ttl_ms: usize,
    max_deposit_amount: Decimal,
    max_daily_deposit_amount: Decimal,
    max_withdraw_amount: Decimal,
    max_daily_withdraw_amount: Decimal,
    max_transfer_amount: Decimal,
}

impl WalletService {
    pub fn new(
        repo: Arc<dyn WalletRepository>,
        lock: Arc<dyn DistributedLock>,
        lock_ttl_ms: usize,
        max_deposit_amount: Decimal,
        max_daily_deposit_amount: Decimal,
        max_withdraw_amount: Decimal,
        max_daily_withdraw_amount: Decimal,
        max_transfer_amount: Decimal,
    ) -> Self {
        Self {
            repo,
            lock,
            lock_ttl_ms,
            max_deposit_amount,
            max_daily_deposit_amount,
            max_withdraw_amount,
            max_daily_withdraw_amount,
            max_transfer_amount,
        }
    }

    pub async fn deposit(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if reference_id.trim().is_empty() {
            return Err(AppError::Validation("reference_id is required".to_string()));
        }
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }
        if amount > self.max_deposit_amount {
            return Err(AppError::Validation(format!(
                "amount exceeds max deposit limit: {}",
                self.max_deposit_amount
            )));
        }

        if let Some(existing) = self
            .repo
            .find_transaction_by_reference(&reference_id)
            .await?
        {
            return Ok(existing.id);
        }

        let day_window = Utc::now() - chrono::Duration::hours(24);
        let daily_total = self.repo.sum_deposits_since(wallet_id, day_window).await?;
        if daily_total + amount > self.max_daily_deposit_amount {
            return Err(AppError::Validation(
                "daily deposit limit exceeded for wallet".to_string(),
            ));
        }

        let lock_key = format!("wallet:deposit:{}", wallet_id);
        let lock_token = self
            .lock
            .acquire(&lock_key, self.lock_ttl_ms)
            .await?
            .ok_or_else(|| AppError::Conflict("wallet is busy".to_string()))?;

        let result = self.repo.deposit(wallet_id, amount, reference_id).await;

        let _ = self.lock.release(&lock_key, &lock_token).await;

        match result {
            Ok(tx_id) => Ok(tx_id),
            Err(AppError::Conflict(existing_id)) => {
                let parsed = Uuid::parse_str(&existing_id).map_err(|_| AppError::Internal)?;
                Ok(parsed)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn withdraw(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if reference_id.trim().is_empty() {
            return Err(AppError::Validation("reference_id is required".to_string()));
        }
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }
        if amount > self.max_withdraw_amount {
            return Err(AppError::Validation(format!(
                "amount exceeds max withdraw limit: {}",
                self.max_withdraw_amount
            )));
        }

        if let Some(existing) = self
            .repo
            .find_transaction_by_reference(&reference_id)
            .await?
        {
            return Ok(existing.id);
        }

        let day_window = Utc::now() - chrono::Duration::hours(24);
        let daily_total = self
            .repo
            .sum_withdrawals_since(wallet_id, day_window)
            .await?;
        if daily_total + amount > self.max_daily_withdraw_amount {
            return Err(AppError::Validation(
                "daily withdraw limit exceeded for wallet".to_string(),
            ));
        }

        let lock_key = format!("wallet:withdraw:{wallet_id}");
        let lock_token = self
            .lock
            .acquire(&lock_key, self.lock_ttl_ms)
            .await?
            .ok_or_else(|| AppError::Conflict("wallet is busy".to_string()))?;

        let result = self.repo.withdraw(wallet_id, amount, reference_id).await;
        let _ = self.lock.release(&lock_key, &lock_token).await;

        match result {
            Ok(tx_id) => Ok(tx_id),
            Err(AppError::Conflict(existing_id)) => {
                let parsed = Uuid::parse_str(&existing_id).map_err(|_| AppError::Internal)?;
                Ok(parsed)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn transfer(
        &self,
        from_wallet_id: Uuid,
        to_wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        if from_wallet_id == to_wallet_id {
            return Err(AppError::Validation(
                "from_wallet_id and to_wallet_id must be different".to_string(),
            ));
        }
        if reference_id.trim().is_empty() {
            return Err(AppError::Validation("reference_id is required".to_string()));
        }
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "amount must be greater than zero".to_string(),
            ));
        }
        if amount > self.max_transfer_amount {
            return Err(AppError::Validation(format!(
                "amount exceeds max transfer limit: {}",
                self.max_transfer_amount
            )));
        }
        if let Some(existing) = self
            .repo
            .find_transaction_by_reference(&reference_id)
            .await?
        {
            return Ok(existing.id);
        }

        let (first_key, second_key) = if from_wallet_id.as_u128() <= to_wallet_id.as_u128() {
            (
                format!("wallet:transfer:{from_wallet_id}"),
                format!("wallet:transfer:{to_wallet_id}"),
            )
        } else {
            (
                format!("wallet:transfer:{to_wallet_id}"),
                format!("wallet:transfer:{from_wallet_id}"),
            )
        };

        let first_token = self
            .lock
            .acquire(&first_key, self.lock_ttl_ms)
            .await?
            .ok_or_else(|| AppError::Conflict("source wallet is busy".to_string()))?;
        let second_token = match self.lock.acquire(&second_key, self.lock_ttl_ms).await? {
            Some(token) => token,
            None => {
                let _ = self.lock.release(&first_key, &first_token).await;
                return Err(AppError::Conflict("destination wallet is busy".to_string()));
            }
        };

        let result = self
            .repo
            .transfer(from_wallet_id, to_wallet_id, amount, reference_id)
            .await;

        let _ = self.lock.release(&second_key, &second_token).await;
        let _ = self.lock.release(&first_key, &first_token).await;

        match result {
            Ok(tx_id) => Ok(tx_id),
            Err(AppError::Conflict(existing_id)) => {
                let parsed = Uuid::parse_str(&existing_id).map_err(|_| AppError::Internal)?;
                Ok(parsed)
            }
            Err(e) => Err(e),
        }
    }
}
