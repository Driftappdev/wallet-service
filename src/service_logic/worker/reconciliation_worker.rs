use std::sync::Arc;

use chrono::Utc;
use tokio::time::{sleep, Duration};

use crate::interface::wallet_repository::WalletRepository;

pub fn start_reconciliation_worker(
    repo: Arc<dyn WalletRepository>,
    interval_seconds: u64,
    reserved_timeout_seconds: i64,
) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(interval_seconds.max(5));
        loop {
            let before = Utc::now() - chrono::Duration::seconds(reserved_timeout_seconds.max(30));
            match repo
                .find_reserved_transactions_older_than(before, 100)
                .await
            {
                Ok(candidates) => {
                    for tx in candidates {
                        if let Err(e) = repo.reconcile_reserved_transaction(tx.id).await {
                            tracing::error!(
                                transaction_id = %tx.id,
                                error = %e,
                                "failed to reconcile reserved transaction"
                            );
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(error = %e, "failed to scan reserved transactions");
                }
            }

            sleep(interval).await;
        }
    });
}
