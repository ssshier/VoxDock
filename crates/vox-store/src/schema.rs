use crate::map_sql_err;
use rusqlite::Connection;
use vox_core::VoxResult;

pub const LATEST_SCHEMA_VERSION: i64 = 2;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS dictation_history (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    model_id TEXT NOT NULL,
    duration_ms INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_dictation_created_at ON dictation_history(created_at DESC);

CREATE TABLE IF NOT EXISTS hotwords (
    id TEXT PRIMARY KEY,
    phrase TEXT NOT NULL UNIQUE,
    weight INTEGER NOT NULL DEFAULT 0,
    category TEXT
);

CREATE TABLE IF NOT EXISTS voice_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    tags_json TEXT NOT NULL DEFAULT '[]',
    embedding_path TEXT,
    sample_audio_path TEXT,
    is_default INTEGER NOT NULL DEFAULT 0,
    consent_confirmed INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_rules (
    app_id TEXT PRIMARY KEY,
    strategy TEXT NOT NULL,
    restore_delay_ms INTEGER NOT NULL DEFAULT 150
);
"#;

pub fn migrate(conn: &Connection) -> VoxResult<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY)",
        [],
    )
    .map_err(map_sql_err)?;

    let current: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(map_sql_err)?;

    if current < 1 {
        conn.execute_batch(MIGRATION_V1).map_err(map_sql_err)?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])
            .map_err(map_sql_err)?;
    }

    if current < 2 {
        let has_tone: bool = conn
            .prepare("PRAGMA table_info(app_rules)")
            .map_err(map_sql_err)?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(map_sql_err)?
            .filter_map(Result::ok)
            .any(|col| col == "tone");
        if !has_tone {
            conn.execute("ALTER TABLE app_rules ADD COLUMN tone TEXT", [])
                .map_err(map_sql_err)?;
        }
        conn.execute("INSERT INTO schema_migrations (version) VALUES (2)", [])
            .map_err(map_sql_err)?;
    }

    Ok(())
}
