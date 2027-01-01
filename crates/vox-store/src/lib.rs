pub mod app_rules;
pub mod dictation_history;
pub mod hotwords;
pub mod schema;

pub use dictation_history::DictationRecord;

use rusqlite::Connection;
use std::path::Path;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

pub struct VoxStore {
    conn: Connection,
}

impl VoxStore {
    pub fn open(path: &Path) -> VoxResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(map_sql_err)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> VoxResult<Self> {
        let conn = Connection::open_in_memory().map_err(map_sql_err)?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> VoxResult<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(map_sql_err)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(map_sql_err)?;
        schema::migrate(&conn)?;
        Ok(Self { conn })
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

pub(crate) fn map_sql_err(err: rusqlite::Error) -> VoxError {
    VoxError::new(VoxErrorKind::Io, format!("sqlite error: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{AppRule, HotwordEntry, InjectionStrategy};

    #[test]
    fn migrations_are_idempotent_and_crud_round_trips() {
        let store = VoxStore::open_in_memory().unwrap();
        schema::migrate(store.conn()).unwrap();

        let rec = store
            .insert_dictation("你好 VoxDock", "tinyasr-zh", 1200)
            .unwrap();
        assert_eq!(store.list_dictation_history(10).unwrap().len(), 1);
        assert!(store.delete_dictation(&rec.id).unwrap());

        let hw = HotwordEntry {
            id: "hw-1".into(),
            phrase: "VoxDock".into(),
            weight: 10,
            category: Some("product".into()),
        };
        store.upsert_hotword(&hw).unwrap();
        assert_eq!(store.list_hotwords().unwrap().len(), 1);

        let rule = AppRule {
            app_id: "com.apple.Terminal".into(),
            strategy: InjectionStrategy::ClipboardSnapshot,
            restore_delay_ms: 200,
            tone: Some(vox_core::PolishTone::CodePrompt),
        };
        store.upsert_app_rule(&rule).unwrap();
        assert_eq!(
            store.get_app_rule("com.apple.Terminal").unwrap(),
            Some(rule.clone())
        );
        assert_eq!(store.list_app_rules().unwrap(), vec![rule]);
    }
}
