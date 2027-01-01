use crate::{VoxStore, map_sql_err};
use rusqlite::params;
use vox_core::{HotwordEntry, VoxResult};

impl VoxStore {
    pub fn upsert_hotword(&self, entry: &HotwordEntry) -> VoxResult<()> {
        self.conn()
            .execute(
                "INSERT INTO hotwords (id, phrase, weight, category)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(phrase) DO UPDATE SET weight = excluded.weight, category = excluded.category",
                params![entry.id, entry.phrase, entry.weight, entry.category],
            )
            .map_err(map_sql_err)?;
        Ok(())
    }

    pub fn list_hotwords(&self) -> VoxResult<Vec<HotwordEntry>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT id, phrase, weight, category FROM hotwords ORDER BY weight DESC, phrase ASC")
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(HotwordEntry {
                    id: row.get(0)?,
                    phrase: row.get(1)?,
                    weight: row.get(2)?,
                    category: row.get(3)?,
                })
            })
            .map_err(map_sql_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)
    }

    pub fn delete_hotword(&self, id: &str) -> VoxResult<bool> {
        let affected = self
            .conn()
            .execute("DELETE FROM hotwords WHERE id = ?1", params![id])
            .map_err(map_sql_err)?;
        Ok(affected > 0)
    }
}
