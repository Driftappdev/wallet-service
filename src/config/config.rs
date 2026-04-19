use anyhow::{Context, Result};
use rust_decimal::Decimal;
use secrecy::Secret;

#[derive(Clone)]
pub struct AppConfig {
    pub service_name: String,
    pub environment: String,
    pub host: String,
    pub grpc_port: u16,
    pub http_metrics_port: u16,
    pub database_url: Secret<String>,
    pub database_max_connections: u32,
    pub redis_url: Secret<String>,
    pub hmac_secret: Secret<String>,
    pub wallet_lock_ttl_ms: usize,
    pub max_deposit_amount: Decimal,
    pub max_daily_deposit_amount: Decimal,
    pub max_withdraw_amount: Decimal,
    pub max_daily_withdraw_amount: Decimal,
    pub max_transfer_amount: Decimal,
    pub reconciliation_interval_seconds: u64,
    pub reserved_timeout_seconds: i64,
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        dotenvy::dotenv().ok();

        let cfg = Self {
            service_name: env_or("SERVICE_NAME", "wallet-service"),
            environment: env_or("APP_ENV", "dev"),
            host: env_or("HOST", "0.0.0.0"),
            grpc_port: env_parse_or("GRPC_PORT", 50051),
            http_metrics_port: env_parse_or("METRICS_PORT", 8081),
            database_url: Secret::new(required_env("DATABASE_URL")?),
            database_max_connections: env_parse_or("DATABASE_MAX_CONNECTIONS", 50),
            redis_url: Secret::new(required_env("REDIS_URL")?),
            hmac_secret: Secret::new(required_env("WALLET_HMAC_SECRET")?),
            wallet_lock_ttl_ms: env_parse_or("WALLET_LOCK_TTL_MS", 2000),
            max_deposit_amount: env_decimal_or("MAX_DEPOSIT_AMOUNT", "250000.00"),
            max_daily_deposit_amount: env_decimal_or("MAX_DAILY_DEPOSIT_AMOUNT", "1000000.00"),
            max_withdraw_amount: env_decimal_or("MAX_WITHDRAW_AMOUNT", "250000.00"),
            max_daily_withdraw_amount: env_decimal_or("MAX_DAILY_WITHDRAW_AMOUNT", "1000000.00"),
            max_transfer_amount: env_decimal_or("MAX_TRANSFER_AMOUNT", "500000.00"),
            reconciliation_interval_seconds: env_parse_or("RECONCILIATION_INTERVAL_SECONDS", 30),
            reserved_timeout_seconds: env_parse_or("RESERVED_TIMEOUT_SECONDS", 120),
        };

        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<()> {
        if self.grpc_port == 0 || self.http_metrics_port == 0 {
            anyhow::bail!("ports must be greater than zero");
        }
        if self.database_max_connections == 0 {
            anyhow::bail!("DATABASE_MAX_CONNECTIONS must be greater than zero");
        }
        if self.wallet_lock_ttl_ms < 500 {
            anyhow::bail!("WALLET_LOCK_TTL_MS should be at least 500 ms");
        }
        if self.max_deposit_amount <= Decimal::ZERO
            || self.max_daily_deposit_amount <= Decimal::ZERO
        {
            anyhow::bail!("wallet amount limits must be greater than zero");
        }
        if self.max_daily_deposit_amount < self.max_deposit_amount {
            anyhow::bail!("MAX_DAILY_DEPOSIT_AMOUNT must be >= MAX_DEPOSIT_AMOUNT");
        }
        if self.max_withdraw_amount <= Decimal::ZERO
            || self.max_daily_withdraw_amount <= Decimal::ZERO
            || self.max_transfer_amount <= Decimal::ZERO
        {
            anyhow::bail!("withdraw and transfer limits must be greater than zero");
        }
        if self.max_daily_withdraw_amount < self.max_withdraw_amount {
            anyhow::bail!("MAX_DAILY_WITHDRAW_AMOUNT must be >= MAX_WITHDRAW_AMOUNT");
        }
        if self.reconciliation_interval_seconds < 5 {
            anyhow::bail!("RECONCILIATION_INTERVAL_SECONDS must be >= 5");
        }
        if self.reserved_timeout_seconds < 30 {
            anyhow::bail!("RESERVED_TIMEOUT_SECONDS must be >= 30");
        }
        Ok(())
    }
}

fn required_env(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("missing required env: {name}"))
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_parse_or<T>(name: &str, default: T) -> T
where
    T: std::str::FromStr + Copy,
{
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse::<T>().ok())
        .unwrap_or(default)
}

fn env_decimal_or(name: &str, default: &str) -> Decimal {
    std::env::var(name)
        .unwrap_or_else(|_| default.to_string())
        .parse::<Decimal>()
        .unwrap_or_else(|_| {
            default
                .parse::<Decimal>()
                .expect("default decimal config must be valid")
        })
}
