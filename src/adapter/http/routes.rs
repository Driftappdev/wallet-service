use std::{str::FromStr, sync::Arc};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use lib_package::{auth::verify_hmac_sha256_hex, http::add_security_headers};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::service_logic::handler::wallet_handler::WalletHandler;

#[derive(Clone)]
pub struct HttpState {
    pub db_pool: PgPool,
    pub handler: Arc<WalletHandler>,
    pub hmac_secret: String,
}

#[derive(Debug, Deserialize)]
pub struct WithdrawHttpRequest {
    pub wallet_id: Uuid,
    pub amount: String,
    pub reference_id: String,
}

#[derive(Debug, Deserialize)]
pub struct TransferHttpRequest {
    pub from_wallet_id: Uuid,
    pub to_wallet_id: Uuid,
    pub amount: String,
    pub reference_id: String,
}

pub fn wallet_http_routes(state: HttpState) -> Router {
    Router::new()
        .route("/health", get(health_check))
        .route("/ready", get(readiness_check))
        .route("/api/v1/wallet/withdraw", post(withdraw_http))
        .route("/api/v1/wallet/transfer", post(transfer_http))
        .layer(axum::middleware::map_response(add_security_headers))
        .with_state(state)
}

async fn health_check() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(json!({ "status": "UP" })))
}

async fn readiness_check(State(state): State<HttpState>) -> (StatusCode, Json<serde_json::Value>) {
    match sqlx::query("SELECT 1").execute(&state.db_pool).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "status": "READY" }))),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "NOT_READY" })),
        ),
    }
}

async fn withdraw_http(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(payload): Json<WithdrawHttpRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    validate_signature(
        &state.hmac_secret,
        &headers,
        &format!(
            "withdraw|{}|{}|{}",
            payload.wallet_id, payload.amount, payload.reference_id
        ),
    )?;

    let amount = parse_amount(&payload.amount)?;
    let tx_id = state
        .handler
        .withdraw(payload.wallet_id, amount, payload.reference_id)
        .await?;

    Ok((
        StatusCode::OK,
        Json(json!({ "status": "success", "tx_id": tx_id.to_string() })),
    ))
}

async fn transfer_http(
    State(state): State<HttpState>,
    headers: HeaderMap,
    Json(payload): Json<TransferHttpRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    validate_signature(
        &state.hmac_secret,
        &headers,
        &format!(
            "transfer|{}|{}|{}|{}",
            payload.from_wallet_id, payload.to_wallet_id, payload.amount, payload.reference_id
        ),
    )?;

    let amount = parse_amount(&payload.amount)?;
    let tx_id = state
        .handler
        .transfer(
            payload.from_wallet_id,
            payload.to_wallet_id,
            amount,
            payload.reference_id,
        )
        .await?;

    Ok((
        StatusCode::OK,
        Json(json!({ "status": "success", "tx_id": tx_id.to_string() })),
    ))
}

fn parse_amount(amount: &str) -> Result<Decimal, AppError> {
    Decimal::from_str(amount).map_err(|_| AppError::Validation("invalid amount".to_string()))
}

fn validate_signature(secret: &str, headers: &HeaderMap, payload: &str) -> Result<(), AppError> {
    let Some(sig) = headers
        .get("x-wallet-signature")
        .or_else(|| headers.get("x-signature"))
    else {
        return Err(AppError::Unauthorized);
    };
    let sig = sig.to_str().map_err(|_| AppError::Unauthorized)?;
    if !verify_hmac_sha256_hex(secret, payload, sig) {
        return Err(AppError::Unauthorized);
    }
    Ok(())
}
