use std::str::FromStr;
use std::sync::Arc;

use lib_package::auth::verify_hmac_sha256_hex;
use rust_decimal::Decimal;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::error::AppError;
use crate::proto::wallet_service_server::WalletService;
use crate::proto::{
    DepositRequest, DepositResponse, TransferRequest, TransferResponse, WithdrawRequest,
    WithdrawResponse,
};
use crate::service_logic::handler::wallet_handler::WalletHandler;

pub struct WalletGrpcServer {
    handler: Arc<WalletHandler>,
    hmac_secret: String,
}

impl WalletGrpcServer {
    pub fn new(handler: Arc<WalletHandler>, hmac_secret: String) -> Self {
        Self {
            handler,
            hmac_secret,
        }
    }

    fn verify_hmac(&self, payload: &str, signature_hex: &str) -> bool {
        verify_hmac_sha256_hex(&self.hmac_secret, payload, signature_hex)
    }

    fn parse_amount(amount: &str) -> Result<Decimal, Status> {
        Decimal::from_str(amount).map_err(|_| Status::invalid_argument("invalid amount"))
    }
}

#[tonic::async_trait]
impl WalletService for WalletGrpcServer {
    async fn deposit(
        &self,
        request: Request<DepositRequest>,
    ) -> Result<Response<DepositResponse>, Status> {
        let req = request.into_inner();

        if req.wallet_id.trim().is_empty() || req.reference_id.trim().is_empty() {
            return Err(Status::invalid_argument(
                "wallet_id and reference_id are required",
            ));
        }

        let payload = format!(
            "deposit|{}|{}|{}",
            req.wallet_id, req.amount, req.reference_id
        );
        if !self.verify_hmac(&payload, &req.signature) {
            return Err(Status::permission_denied("invalid signature"));
        }

        let wallet_id = Uuid::parse_str(&req.wallet_id)
            .map_err(|_| Status::invalid_argument("invalid wallet_id"))?;

        let amount = Self::parse_amount(&req.amount)?;

        let tx_id = self
            .handler
            .deposit(wallet_id, amount, req.reference_id)
            .await
            .map_err(map_app_error_to_status)?;

        Ok(Response::new(DepositResponse {
            success: true,
            tx_id: tx_id.to_string(),
            message: "success".to_string(),
        }))
    }

    async fn withdraw(
        &self,
        request: Request<WithdrawRequest>,
    ) -> Result<Response<WithdrawResponse>, Status> {
        let req = request.into_inner();
        if req.wallet_id.trim().is_empty() || req.reference_id.trim().is_empty() {
            return Err(Status::invalid_argument(
                "wallet_id and reference_id are required",
            ));
        }

        let payload = format!(
            "withdraw|{}|{}|{}",
            req.wallet_id, req.amount, req.reference_id
        );
        if !self.verify_hmac(&payload, &req.signature) {
            return Err(Status::permission_denied("invalid signature"));
        }

        let wallet_id = Uuid::parse_str(&req.wallet_id)
            .map_err(|_| Status::invalid_argument("invalid wallet_id"))?;
        let amount = Self::parse_amount(&req.amount)?;

        let tx_id = self
            .handler
            .withdraw(wallet_id, amount, req.reference_id)
            .await
            .map_err(map_app_error_to_status)?;

        Ok(Response::new(WithdrawResponse {
            success: true,
            tx_id: tx_id.to_string(),
            message: "success".to_string(),
        }))
    }

    async fn transfer(
        &self,
        request: Request<TransferRequest>,
    ) -> Result<Response<TransferResponse>, Status> {
        let req = request.into_inner();
        if req.from_wallet_id.trim().is_empty()
            || req.to_wallet_id.trim().is_empty()
            || req.reference_id.trim().is_empty()
        {
            return Err(Status::invalid_argument(
                "from_wallet_id, to_wallet_id and reference_id are required",
            ));
        }

        let payload = format!(
            "transfer|{}|{}|{}|{}",
            req.from_wallet_id, req.to_wallet_id, req.amount, req.reference_id
        );
        if !self.verify_hmac(&payload, &req.signature) {
            return Err(Status::permission_denied("invalid signature"));
        }

        let from_wallet_id = Uuid::parse_str(&req.from_wallet_id)
            .map_err(|_| Status::invalid_argument("invalid from_wallet_id"))?;
        let to_wallet_id = Uuid::parse_str(&req.to_wallet_id)
            .map_err(|_| Status::invalid_argument("invalid to_wallet_id"))?;
        let amount = Self::parse_amount(&req.amount)?;

        let tx_id = self
            .handler
            .transfer(from_wallet_id, to_wallet_id, amount, req.reference_id)
            .await
            .map_err(map_app_error_to_status)?;

        Ok(Response::new(TransferResponse {
            success: true,
            tx_id: tx_id.to_string(),
            message: "success".to_string(),
        }))
    }
}

fn map_app_error_to_status(err: AppError) -> Status {
    match err {
        AppError::Validation(msg) => Status::invalid_argument(msg),
        AppError::NotFound(msg) => Status::not_found(msg),
        AppError::Unauthorized => Status::permission_denied("unauthorized"),
        AppError::Conflict(msg) => Status::already_exists(msg),
        AppError::InsufficientFunds => Status::failed_precondition("insufficient funds"),
        AppError::ServiceUnavailable(msg) => Status::unavailable(msg),
        AppError::Infra(msg) => Status::internal(msg),
        AppError::Internal => Status::internal("internal error"),
    }
}
