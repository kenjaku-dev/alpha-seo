use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{CrawlConfig, Issue, PageData};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ReportSummary {
    pub total_pages: usize,
    pub total_issues: usize,
    pub critical_count: usize,
    pub high_count: usize,
    pub medium_count: usize,
    pub low_count: usize,
    pub info_count: usize,
    pub technical_count: usize,
    pub content_count: usize,
    pub performance_count: usize,
    pub links_count: usize,
    pub health_score: u8,
    pub top_issues: Vec<Issue>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSummary {
    pub url: Url,
    pub final_url: Url,
    pub status: u16,
    pub content_type: Option<String>,
    pub depth: u8,
    pub response_time_ms: u64,
    pub content_length_bytes: usize,
    pub redirect_count: u8,
    pub outgoing_links_count: usize,
}

impl From<&PageData> for PageSummary {
    fn from(page: &PageData) -> Self {
        Self {
            url: page.url.clone(),
            final_url: page.final_url.clone(),
            status: page.status,
            content_type: page.content_type.clone(),
            depth: page.depth,
            response_time_ms: page.response_time_ms,
            content_length_bytes: page.content_length_bytes,
            redirect_count: page.redirect_count,
            outgoing_links_count: page.outgoing_links.len(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeoReport {
    pub scan_id: String,
    pub root_url: Url,
    pub config: CrawlConfig,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub summary: ReportSummary,
    pub issues: Vec<Issue>,
    pub pages: Vec<PageSummary>,
    pub robots_txt_present: bool,
    pub sitemap_urls_found: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Html,
    Markdown,
    Json,
}
