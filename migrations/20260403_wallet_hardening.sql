ALTER TABLE wallets
    ADD CONSTRAINT chk_wallet_balance_non_negative CHECK (balance >= 0);

ALTER TABLE transactions
    ADD CONSTRAINT chk_transactions_type_non_empty CHECK (char_length(tx_type) > 0);

CREATE INDEX IF NOT EXISTS idx_wallets_user_id ON wallets(user_id);
CREATE INDEX IF NOT EXISTS idx_transactions_created_at ON transactions(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_ledger_created_at ON ledger_entries(created_at DESC);
