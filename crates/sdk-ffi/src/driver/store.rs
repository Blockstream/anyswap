use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;

use super::interfaces::{CallbackError, SwapStore};

/// Records kept in memory, for tests and short-lived tools: a `SwapStore`.
#[uniffi::export]
pub fn memory_store() -> Arc<dyn SwapStore> {
    Arc::new(MemoryStore::default())
}

#[derive(Default)]
struct MemoryStore(Mutex<BTreeMap<String, String>>);

#[async_trait]
impl SwapStore for MemoryStore {
    async fn save(&self, swap_id: String, record: String) -> Result<(), CallbackError> {
        self.0.lock().unwrap().insert(swap_id, record);
        Ok(())
    }

    async fn load(&self, swap_id: String) -> Result<Option<String>, CallbackError> {
        Ok(self.0.lock().unwrap().get(&swap_id).cloned())
    }

    async fn list(&self) -> Result<Vec<String>, CallbackError> {
        Ok(self.0.lock().unwrap().keys().cloned().collect())
    }
}
