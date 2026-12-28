-- Conventions
--   * Timestamps are INTEGER Unix seconds (UTC). Calendar dates are TEXT 'YYYY-MM-DD'.
--   * AUTOINCREMENT where an ID is part of an address in the browser. An old tab must never show or
--     change another record that has got the same ID.
--   * STRICT tables, so SQLite rejects values of the wrong type.

CREATE TABLE users (
    id           INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    entra_oid    TEXT    NOT NULL UNIQUE,
    email        TEXT    NOT NULL,
    display_name TEXT    NOT NULL,
    created_at   INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

-- Catalog shared by all users.
CREATE TABLE releases (
    id                     INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    discogs_release_id     INTEGER UNIQUE,
    discogs_master_id      INTEGER,
    musicbrainz_release_id TEXT    UNIQUE,
    artist                 TEXT    NOT NULL,
    title                  TEXT    NOT NULL,
    year                   INTEGER,
    country                TEXT,
    label                  TEXT,
    catalog_number         TEXT,
    barcode                TEXT,
    format                 TEXT,
    genres                 TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(genres) AND json_type(genres) = 'array'),
    styles                 TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(styles) AND json_type(styles) = 'array'),
    description            TEXT,
    description_source     TEXT    CHECK (description_source IN ('lastfm', 'wikipedia', 'ai', 'manual')),
    cover_path             TEXT,
    raw_source             TEXT    CHECK (raw_source IS NULL OR json_valid(raw_source)),
    fetched_at             INTEGER,
    CHECK ((description IS NULL) = (description_source IS NULL))
) STRICT;

-- The playing order is the insertion order (id).
CREATE TABLE tracks (
    id         INTEGER NOT NULL PRIMARY KEY,
    release_id INTEGER NOT NULL REFERENCES releases (id) ON DELETE CASCADE,
    position   TEXT    NOT NULL DEFAULT '',
    title      TEXT    NOT NULL,
    duration   TEXT
) STRICT;

CREATE INDEX tracks_release_id ON tracks (release_id);

-- A user can own several copies of the same release, so there is no unique constraint.
CREATE TABLE collection_items (
    id               INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    user_id          INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    release_id       INTEGER NOT NULL REFERENCES releases (id) ON DELETE RESTRICT,
    purchase_date    TEXT    CHECK (purchase_date IS date(purchase_date)),
    shop             TEXT,
    price_cents      INTEGER CHECK (price_cents >= 0),
    currency         TEXT    NOT NULL DEFAULT 'CHF' CHECK (currency GLOB '[A-Z][A-Z][A-Z]'),
    media_condition  TEXT    CHECK (media_condition IN ('M', 'NM', 'VG+', 'VG', 'G+', 'G', 'F', 'P')),
    sleeve_condition TEXT    CHECK (sleeve_condition IN ('M', 'NM', 'VG+', 'VG', 'G+', 'G', 'F', 'P')),
    notes            TEXT,
    created_at       INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE INDEX collection_items_user_release ON collection_items (user_id, release_id);
CREATE INDEX collection_items_release_id ON collection_items (release_id);

CREATE TABLE wishlist_items (
    id         INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    release_id INTEGER NOT NULL REFERENCES releases (id) ON DELETE RESTRICT,
    notes      TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (user_id, release_id)
) STRICT;

CREATE INDEX wishlist_items_release_id ON wishlist_items (release_id);

CREATE TABLE api_cache (
    key        TEXT    NOT NULL,
    source     TEXT    NOT NULL,
    payload    TEXT    NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (source, key)
) STRICT;

CREATE INDEX api_cache_expires_at ON api_cache (expires_at);

CREATE TABLE ai_usage (
    id                INTEGER NOT NULL PRIMARY KEY,
    user_id           INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    model             TEXT    NOT NULL,
    created_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    prompt_tokens     INTEGER NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens INTEGER NOT NULL DEFAULT 0 CHECK (completion_tokens >= 0)
) STRICT;

CREATE INDEX ai_usage_user_created ON ai_usage (user_id, created_at);
