use crate::{VoxStore, map_sql_err};
use rusqlite::{OptionalExtension, params};
use vox_core::{AppRule, InjectionStrategy, PolishTone, VoxResult};

fn parse_tone(raw: Option<String>) -> Option<PolishTone> {
    raw.and_then(|s| serde_json::from_str(&s).ok())
}

impl VoxStore {
    pub fn upsert_app_rule(&self, rule: &AppRule) -> VoxResult<()> {
        let strategy = serde_json::to_string(&rule.strategy)
            .unwrap_or_else(|_| "\"clipboard_snapshot\"".into());
        let tone = rule
            .tone
            .and_then(|t| serde_json::to_string(&t).ok());
        self.conn()
            .execute(
                "INSERT INTO app_rules (app_id, strategy, restore_delay_ms, tone)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(app_id) DO UPDATE SET
                   strategy = excluded.strategy,
                   restore_delay_ms = excluded.restore_delay_ms,
                   tone = excluded.tone",
                params![rule.app_id, strategy, rule.restore_delay_ms as i64, tone],
            )
            .map_err(map_sql_err)?;
        Ok(())
    }

    pub fn get_app_rule(&self, app_id: &str) -> VoxResult<Option<AppRule>> {
        let row = self
            .conn()
            .query_row(
                "SELECT app_id, strategy, restore_delay_ms, tone FROM app_rules WHERE app_id = ?1",
                params![app_id],
                |row| {
                    let strat_raw: String = row.get(1)?;
                    let tone_raw: Option<String> = row.get(3)?;
                    Ok(AppRule {
                        app_id: row.get(0)?,
                        strategy: serde_json::from_str(&strat_raw)
                            .unwrap_or(InjectionStrategy::ClipboardSnapshot),
                        restore_delay_ms: row.get::<_, i64>(2)?.max(0) as u64,
                        tone: parse_tone(tone_raw),
                    })
                },
            )
            .optional()
            .map_err(map_sql_err)?;
        Ok(row)
    }

    pub fn list_app_rules(&self) -> VoxResult<Vec<AppRule>> {
        let mut stmt = self
            .conn()
            .prepare(
                "SELECT app_id, strategy, restore_delay_ms, tone FROM app_rules ORDER BY app_id ASC",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map([], |row| {
                let strat_raw: String = row.get(1)?;
                let tone_raw: Option<String> = row.get(3)?;
                Ok(AppRule {
                    app_id: row.get(0)?,
                    strategy: serde_json::from_str(&strat_raw)
                        .unwrap_or(InjectionStrategy::ClipboardSnapshot),
                    restore_delay_ms: row.get::<_, i64>(2)?.max(0) as u64,
                    tone: parse_tone(tone_raw),
                })
            })
            .map_err(map_sql_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(map_sql_err)
    }

    pub fn delete_app_rule(&self, app_id: &str) -> VoxResult<bool> {
        let affected = self
            .conn()
            .execute("DELETE FROM app_rules WHERE app_id = ?1", params![app_id])
            .map_err(map_sql_err)?;
        Ok(affected > 0)
    }
}
