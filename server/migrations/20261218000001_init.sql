-- Skema awal Nada. Kolom berjenis pilihan memakai TEXT + CHECK (bukan ENUM Postgres) agar
-- menambah nilai baru cukup dengan mengganti constraint.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    -- Selalu disimpan huruf kecil oleh aplikasi.
    email text NOT NULL CHECK (email = lower(email) AND char_length(email) BETWEEN 3 AND 254),
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    -- NULL untuk akun yang hanya masuk lewat Google atau Apple.
    password_hash text,
    role text NOT NULL DEFAULT 'listener' CHECK (role IN ('listener', 'artist', 'admin')),
    plan text NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'premium')),
    locale text NOT NULL DEFAULT 'id' CHECK (locale IN ('id', 'en')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX users_email_key ON users (email);

CREATE TABLE user_identities (
    provider text NOT NULL CHECK (provider IN ('google', 'apple')),
    subject text NOT NULL,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, subject)
);
CREATE INDEX user_identities_user_idx ON user_identities (user_id);

-- Refresh token dirotasi setiap dipakai. Satu "family" mewakili satu sesi login; memakai ulang
-- token lama mencabut seluruh family (indikasi token dicuri).
CREATE TABLE refresh_tokens (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    family_id uuid NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    replaced_by uuid
);
CREATE INDEX refresh_tokens_user_idx ON refresh_tokens (user_id);
CREATE INDEX refresh_tokens_family_idx ON refresh_tokens (family_id);

CREATE TABLE artists (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL UNIQUE REFERENCES users (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    bio text NOT NULL DEFAULT '' CHECK (char_length(bio) <= 2000),
    avatar_key text,
    verified boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX artists_name_trgm ON artists USING gin (name gin_trgm_ops);

CREATE TABLE albums (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    artist_id uuid NOT NULL REFERENCES artists (id) ON DELETE CASCADE,
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    album_type text NOT NULL CHECK (album_type IN ('single', 'ep', 'album')),
    cover_key text,
    -- Rilis terjadwal: album dan lagunya baru tampil untuk pendengar setelah waktu ini.
    release_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX albums_artist_idx ON albums (artist_id);
CREATE INDEX albums_release_idx ON albums (release_at DESC);
CREATE INDEX albums_title_trgm ON albums USING gin (title gin_trgm_ops);

-- Unggahan langsung ke object storage lewat URL presigned. Baris ini mencatat siapa pemiliknya
-- sampai unggahan dipakai oleh sebuah rilis.
CREATE TABLE uploads (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('audio', 'artwork')),
    storage_key text NOT NULL UNIQUE,
    content_type text NOT NULL,
    file_name text NOT NULL,
    declared_size bigint NOT NULL CHECK (declared_size > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    consumed_at timestamptz
);
CREATE INDEX uploads_user_idx ON uploads (user_id);

CREATE TABLE tracks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    album_id uuid NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    artist_id uuid NOT NULL REFERENCES artists (id) ON DELETE CASCADE,
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    track_number integer NOT NULL CHECK (track_number > 0),
    duration_ms integer CHECK (duration_ms >= 0),
    isrc text CHECK (isrc ~ '^[A-Z]{2}[A-Z0-9]{3}[0-9]{7}$'),
    explicit boolean NOT NULL DEFAULT false,
    status text NOT NULL DEFAULT 'processing'
        CHECK (status IN ('draft', 'processing', 'live', 'failed', 'blocked')),
    source_key text,
    hls_master_key text,
    -- Sidik jari Chromaprint untuk mendeteksi unggahan ulang lagu yang sama.
    fingerprint text,
    failure_reason text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (album_id, track_number)
);
CREATE INDEX tracks_album_idx ON tracks (album_id);
CREATE INDEX tracks_artist_idx ON tracks (artist_id);
CREATE INDEX tracks_status_idx ON tracks (status);
CREATE INDEX tracks_title_trgm ON tracks USING gin (title gin_trgm_ops);
CREATE INDEX tracks_fingerprint_idx ON tracks (md5(fingerprint)) WHERE fingerprint IS NOT NULL;

CREATE TABLE track_assets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    track_id uuid NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    quality text NOT NULL CHECK (quality IN ('low', 'normal', 'high', 'lossless')),
    codec text NOT NULL,
    bitrate_kbps integer NOT NULL CHECK (bitrate_kbps > 0),
    storage_key text NOT NULL,
    hls_manifest_key text NOT NULL,
    size_bytes bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (track_id, quality)
);

CREATE TABLE playlists (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 100),
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 500),
    is_public boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX playlists_owner_idx ON playlists (owner_id);
CREATE INDEX playlists_title_trgm ON playlists USING gin (title gin_trgm_ops);

-- Entri berurutan. Lagu yang sama boleh muncul lebih dari sekali, jadi setiap entri punya id.
CREATE TABLE playlist_tracks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    playlist_id uuid NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    track_id uuid NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    position integer NOT NULL CHECK (position >= 0),
    added_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT playlist_tracks_position_key UNIQUE (playlist_id, position) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX playlist_tracks_track_idx ON playlist_tracks (track_id);

CREATE TABLE likes (
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id uuid NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, track_id)
);
CREATE INDEX likes_user_created_idx ON likes (user_id, created_at DESC);

CREATE TABLE saved_albums (
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    album_id uuid NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, album_id)
);
CREATE INDEX saved_albums_user_created_idx ON saved_albums (user_id, created_at DESC);

-- Riwayat putar untuk statistik musisi dan perhitungan royalti. Saat akun dihapus, user_id
-- dikosongkan sehingga angka agregat tetap ada tanpa data pribadi.
CREATE TABLE plays (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id uuid REFERENCES users (id) ON DELETE SET NULL,
    track_id uuid NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    platform text NOT NULL CHECK (platform IN ('web', 'windows', 'macos', 'linux', 'android', 'ios')),
    country char(2),
    started_at timestamptz NOT NULL,
    played_ms integer NOT NULL CHECK (played_ms >= 0),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX plays_track_time_idx ON plays (track_id, started_at);
CREATE INDEX plays_user_time_idx ON plays (user_id, started_at DESC);

CREATE TABLE devices (
    id uuid NOT NULL,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    platform text NOT NULL CHECK (platform IN ('web', 'windows', 'macos', 'linux', 'android', 'ios')),
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    push_token text,
    last_seen timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, id)
);

CREATE TABLE reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    reporter_id uuid REFERENCES users (id) ON DELETE SET NULL,
    target_type text NOT NULL CHECK (target_type IN ('track', 'album', 'artist', 'playlist')),
    target_id uuid NOT NULL,
    reason text NOT NULL CHECK (reason IN ('copyright', 'explicit_unlabeled', 'abuse', 'other')),
    details text NOT NULL CHECK (char_length(details) BETWEEN 1 AND 4000),
    contact_email text,
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'dismissed', 'actioned')),
    resolved_by uuid REFERENCES users (id) ON DELETE SET NULL,
    resolution_note text,
    created_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz
);
CREATE INDEX reports_status_idx ON reports (status, created_at);
