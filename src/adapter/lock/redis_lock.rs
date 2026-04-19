use async_trait::async_trait;
use uuid::Uuid;

use crate::error::AppError;
use crate::interface::distributed_lock::DistributedLock;

pub struct RedisLock {
    client: redis::Client,
}

impl RedisLock {
    pub fn new(url: &str) -> Result<Self, AppError> {
        let client = redis::Client::open(url).map_err(|e| AppError::Infra(e.to_string()))?;
        Ok(Self { client })
    }
}

#[async_trait]
impl DistributedLock for RedisLock {
    async fn acquire(&self, key: &str, ttl_ms: usize) -> Result<Option<String>, AppError> {
        let mut conn = self
            .client
            .get_async_connection()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let token = Uuid::new_v4().to_string();
        let result: Option<String> = redis::cmd("SET")
            .arg(key)
            .arg(&token)
            .arg("NX")
            .arg("PX")
            .arg(ttl_ms)
            .query_async(&mut conn)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        if result.is_some() {
            Ok(Some(token))
        } else {
            Ok(None)
        }
    }

    async fn release(&self, key: &str, lock_token: &str) -> Result<(), AppError> {
        let mut conn = self
            .client
            .get_async_connection()
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        let script = r#"
            if redis.call('GET', KEYS[1]) == ARGV[1] then
                return redis.call('DEL', KEYS[1])
            else
                return 0
            end
        "#;

        let _: i64 = redis::cmd("EVAL")
            .arg(script)
            .arg(1)
            .arg(key)
            .arg(lock_token)
            .query_async(&mut conn)
            .await
            .map_err(|e| AppError::Infra(e.to_string()))?;

        Ok(())
    }
}
