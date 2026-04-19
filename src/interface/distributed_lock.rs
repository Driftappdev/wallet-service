use async_trait::async_trait;

use crate::error::AppError;

#[async_trait]
pub trait DistributedLock: Send + Sync {
    async fn acquire(&self, key: &str, ttl_ms: usize) -> Result<Option<String>, AppError>;
    async fn release(&self, key: &str, lock_token: &str) -> Result<(), AppError>;
}
