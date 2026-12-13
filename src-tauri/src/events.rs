use serde::Serialize;

use crate::models::ReportSummary;

pub const EVENT_SCAN_STARTED: &str = "scan://started";
pub const EVENT_SCAN_PROGRESS: &str = "scan://progress";
pub const EVENT_SCAN_PAGE_DONE: &str = "scan://page_done";
pub const EVENT_SCAN_COMPLETED: &str = "scan://completed";
pub const EVENT_SCAN_ERROR: &str = "scan://error";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStartedPayload {
    pub scan_id: String,
    pub root_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressPayload {
    pub scan_id: String,
    pub crawled: usize,
    pub discovered: usize,
    pub total: usize,
    pub current_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanPageDonePayload {
    pub scan_id: String,
    pub url: String,
    pub status: u16,
    pub depth: u8,
    pub issues_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanCompletedPayload {
    pub scan_id: String,
    pub summary: ReportSummary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanErrorPayload {
    pub scan_id: String,
    pub message: String,
    pub cancelled: bool,
}
