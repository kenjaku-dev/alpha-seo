use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageData {
    pub url: Url,
    pub final_url: Url,
    pub status: u16,
    pub content_type: Option<String>,
    pub html: Option<String>,
    pub response_time_ms: u64,
    pub content_length_bytes: usize,
    pub redirect_count: u8,
    pub fetched_at: DateTime<Utc>,
    pub depth: u8,
    pub outgoing_links: Vec<Url>,
}
