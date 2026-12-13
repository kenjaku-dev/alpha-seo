use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

use crate::models::SeoReport;

#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub active_scans: Arc<RwLock<HashMap<String, CancellationToken>>>,
    pub reports: Arc<RwLock<HashMap<String, SeoReport>>>,
}
