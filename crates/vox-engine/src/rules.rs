use crate::VoxEngine;
use vox_core::{AppRule, HotwordEntry, VoxError, VoxErrorKind, VoxResult};

impl VoxEngine {
    pub fn list_hotwords(&self) -> VoxResult<Vec<HotwordEntry>> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.list_hotwords()
    }

    pub fn upsert_hotword(&self, entry: &HotwordEntry) -> VoxResult<()> {
        if entry.phrase.trim().is_empty() {
            return Err(VoxError::new(
                VoxErrorKind::InvalidInput,
                "hotword phrase cannot be empty",
            ));
        }
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.upsert_hotword(entry)
    }

    pub fn delete_hotword(&self, id: &str) -> VoxResult<bool> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.delete_hotword(id)
    }

    pub fn list_app_rules(&self) -> VoxResult<Vec<AppRule>> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.list_app_rules()
    }

    pub fn upsert_app_rule(&self, rule: &AppRule) -> VoxResult<()> {
        if rule.app_id.trim().is_empty() {
            return Err(VoxError::new(
                VoxErrorKind::InvalidInput,
                "app_id cannot be empty",
            ));
        }
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.upsert_app_rule(rule)
    }

    pub fn delete_app_rule(&self, app_id: &str) -> VoxResult<bool> {
        let store = self
            .store
            .lock()
            .map_err(|_| VoxError::new(VoxErrorKind::Io, "store mutex poisoned"))?;
        store.delete_app_rule(app_id)
    }
}
