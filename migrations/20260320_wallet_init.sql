-- 1. ตารางกระเป๋าเงิน (เก็บ Snapshot Balance เพื่อความเร็วในการอ่าน)
CREATE TABLE wallets (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    balance NUMERIC(20, 4) NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL DEFAULT 'THB',
    version INT NOT NULL DEFAULT 0, -- Optimistic Lock Version
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. ตาราง Transaction (Head)
CREATE TABLE transactions (
    id UUID PRIMARY KEY,
    reference_id VARCHAR(255) UNIQUE NOT NULL, -- Idempotency Key (กันซ้ำ)
    tx_type VARCHAR(50) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'COMPLETED',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 3. ตารางบัญชีแยกประเภท (Ledger) - หัวใจสำคัญ
-- ทุก Transaction ต้องมีอย่างน้อย 2 record ในนี้ (Debit 1, Credit 1)
CREATE TABLE ledger_entries (
    id UUID PRIMARY KEY,
    transaction_id UUID NOT NULL REFERENCES transactions(id),
    wallet_id UUID NOT NULL REFERENCES wallets(id), -- หรือ System Account ID
    amount NUMERIC(20, 4) NOT NULL, -- บวกคือ Debit (Asset เพิ่ม), ลบคือ Credit (Liability เพิ่ม)
    entry_type VARCHAR(20) NOT NULL, -- 'DEPOSIT', 'WITHDRAW', 'SYSTEM_DEPOSIT'
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Index เพื่อความเร็ว
CREATE INDEX idx_ledger_wallet ON ledger_entries(wallet_id);
CREATE INDEX idx_tx_ref ON transactions(reference_id);