pub mod adapter;
pub mod config;
pub mod domain;
pub mod error;
pub mod interface;
pub mod service_logic;
pub mod telemetry;

pub mod proto {
    tonic::include_proto!("wallet");
}

pub use config::config::AppConfig;
pub use error::AppError;
