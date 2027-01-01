use crate::{VoxStore, map_sql_err};
use chrono::{DateTime, Duration, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use vox_core::VoxResult;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictationRecord {
    pub id: String,
    pub text: String,
    pub model_id: String,
    pub duration_ms: u64,
    pub created_at: DateTime<Utc>,
}

impl VoxStore {
    pub fn insert_dictation(
        &self,
        text: &str,
        model_id: &str,
        duration_ms: u64,
    ) -> VoxResult<DictationRecord> {
        let record = DictationRecord {
            id: uuid::Uuid::new_v4().to_string(),
            text: text.to_string(),
            model_id: model_id.to_string(),
            duration_ms,
            created_at: Utc::now(),
        };
        self.conn()
            .execute(
                "INSERT INTO dictation_history (id, text, model_id, duration_ms, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    record.id,
                    record.text,
                    record.model_id,
                    record.duration_ms as i64,
                    record.created_at.to_rfc3339(),
                ],
            )
            .map_err(map_sql_err)?;
        Ok(record)
    }

    pub fn list_dictation_history(&self, limit: usize) -> VoxResult<Vec<DictationRecord>> {
        let mut stmt = self
            .conn()
            .prepare(
                "SELECT id, text, model_id, duration_ms, created_at
                 FROM dictation_history ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let ts: String = row.get(4)?;
                let created_at = DateTime::parse_from_rfc3339(&ts)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now());
                Ok(DictationRecord {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    model_id: row.get(2)?,
                    duration_ms: row.get::<_, i64>(3)?.max(0) as u64,
                    created_at,
                })
            })
            .map_err(map_sql_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)
    }

    pub fn delete_dictation(&self, id: &str) -> VoxResult<bool> {
        let affected = self
            .conn()
            .execute("DELETE FROM dictation_history WHERE id = ?1", params![id])
            .map_err(map_sql_err)?;
        Ok(affected > 0)
    }

    pub fn purge_dictation_older_than(&self, retention_days: u32) -> VoxResult<usize> {
        let cutoff = (Utc::now() - Duration::days(i64::from(retention_days))).to_rfc3339();
        let affected = self
            .conn()
            .execute(
                "DELETE FROM dictation_history WHERE created_at < ?1",
                params![cutoff],
            )
            .map_err(map_sql_err)?;
        Ok(affected)
    }
}
