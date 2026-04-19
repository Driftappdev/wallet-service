use std::sync::Arc;

use rust_decimal::Decimal;
use uuid::Uuid;

use crate::error::AppError;
use crate::service_logic::service::wallet_service::WalletService;

pub struct WalletHandler {
    service: Arc<WalletService>,
}

impl WalletHandler {
    pub fn new(service: Arc<WalletService>) -> Self {
        Self { service }
    }

    pub async fn deposit(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        self.service.deposit(wallet_id, amount, reference_id).await
    }

    pub async fn withdraw(
        &self,
        wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        self.service.withdraw(wallet_id, amount, reference_id).await
    }

    pub async fn transfer(
        &self,
        from_wallet_id: Uuid,
        to_wallet_id: Uuid,
        amount: Decimal,
        reference_id: String,
    ) -> Result<Uuid, AppError> {
        self.service
            .transfer(from_wallet_id, to_wallet_id, amount, reference_id)
            .await
    }
}
