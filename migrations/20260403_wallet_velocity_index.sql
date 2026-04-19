CREATE INDEX IF NOT EXISTS idx_ledger_wallet_entry_created
    ON ledger_entries(wallet_id, entry_type, created_at DESC);
