//! What the driver hands the app by value that the SDK's own types cannot
//! carry: what a restore found.

use std::sync::Arc;

use anyswap_sdk::driver::RestoreReport as SdkRestoreReport;

use super::error::DriverError;

/// What `restoreAll` found among the swaps the server lists and the store
/// lacks.
#[derive(uniffi::Record)]
pub struct RestoreReport {
    /// The ids of the swaps now in the store.
    pub restored: Vec<String>,
    /// Each swap that failed a check, with the check; `Unsigned` for one the
    /// server holds no signed request for.
    pub failed: Vec<RestoreFailure>,
}

impl From<SdkRestoreReport> for RestoreReport {
    fn from(report: SdkRestoreReport) -> Self {
        Self {
            restored: report.restored.iter().map(ToString::to_string).collect(),
            failed: report
                .failed
                .iter()
                .map(|(swap_id, error)| RestoreFailure {
                    swap_id: swap_id.to_string(),
                    error: Arc::new(error.into()),
                })
                .collect(),
        }
    }
}

/// One swap `restoreAll` could not restore, with why.
#[derive(uniffi::Record)]
pub struct RestoreFailure {
    pub swap_id: String,
    pub error: Arc<DriverError>,
}
