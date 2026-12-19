-- Kode sekali pakai yang diterima aplikasi setelah masuk lewat Google atau Apple. Terikat pada PKCE
-- milik aplikasi yang memulai, jadi kode yang bocor dari riwayat browser tidak bisa ditukar.
CREATE TABLE oauth_codes (
    code_hash bytea PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    code_challenge text NOT NULL,
    expires_at timestamptz NOT NULL
);
