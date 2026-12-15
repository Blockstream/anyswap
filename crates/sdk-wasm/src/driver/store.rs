use anyswap_sdk::driver::{MemoryStore as SdkMemoryStore, SwapRecord, SwapStore};
use tsify::Ts;
use wasm_bindgen::prelude::*;

use super::{DriverError, error::invalid, parse_uuid, rust, typed};

/// Records kept in memory, for tests and short-lived tools: a `SwapStore`.
#[wasm_bindgen]
#[derive(Default)]
pub struct MemoryStore {
    inner: SdkMemoryStore,
}

#[wasm_bindgen]
impl MemoryStore {
    #[wasm_bindgen(constructor)]
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    pub async fn save(&self, record: Ts<SwapRecord>) -> Result<(), DriverError> {
        let record = rust(record, "record")?;
        self.inner.save(&record).await.map_err(invalid)
    }

    pub async fn load(
        &self,
        #[wasm_bindgen(js_name = swapId)] swap_id: String,
    ) -> Result<Option<Ts<SwapRecord>>, DriverError> {
        let record = self
            .inner
            .load(&parse_uuid(&swap_id)?)
            .await
            .map_err(invalid)?;
        record.as_ref().map(typed).transpose()
    }

    pub async fn list(&self) -> Result<Vec<String>, DriverError> {
        let ids = self.inner.list().await.map_err(invalid)?;
        Ok(ids.iter().map(ToString::to_string).collect())
    }
}
