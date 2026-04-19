use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Wallet {
    pub id: Uuid,
    pub user_id: Uuid,
    pub balance: Decimal,
    pub currency: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct WalletTransaction {
    pub id: Uuid,
    pub reference_id: String,
    pub tx_type: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}
