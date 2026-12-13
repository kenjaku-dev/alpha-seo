use std::path::Path;

use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;
use tracing::error;
use uuid::Uuid;

use crate::error::AlphaError;
use crate::events::{
    ScanCompletedPayload, ScanErrorPayload, ScanPageDonePayload, ScanProgressPayload,
    ScanStartedPayload, EVENT_SCAN_COMPLETED, EVENT_SCAN_ERROR, EVENT_SCAN_PAGE_DONE,
    EVENT_SCAN_PROGRESS, EVENT_SCAN_STARTED,
};
use crate::models::{CrawlConfig, ExportFormat, SeoReport};
use crate::orchestrator;
use crate::report;
use crate::state::AppState;
use crate::utils::url_utils::parse_and_normalize_root;

#[tauri::command]
pub fn ping_backend() -> Result<String, String> {
    Ok("Alpha SEO Rust backend ready".to_string())
}

#[tauri::command]
pub async fn start_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    config: Option<CrawlConfig>,
) -> Result<String, String> {
    let root_url = parse_and_normalize_root(&url).map_err(|e| e.to_string())?;
    let sanitized_config = config.unwrap_or_default().sanitized();

    let scan_id = Uuid::new_v4().to_string();
    let cancel_token = CancellationToken::new();

    {
        let mut active = state.active_scans.write().await;
        active.insert(scan_id.clone(), cancel_token.clone());
    }

    let _ = app.emit(
        EVENT_SCAN_STARTED,
        ScanStartedPayload {
            scan_id: scan_id.clone(),
            root_url: root_url.to_string(),
        },
    );

    let app_handle = app.clone();
    let app_state = state.inner().clone();
    let task_scan_id = scan_id.clone();

    tauri::async_runtime::spawn(async move {
        let progress_app = app_handle.clone();
        let progress_scan_id = task_scan_id.clone();

        let audit_outcome = orchestrator::run_audit(
            task_scan_id.clone(),
            &root_url,
            sanitized_config,
            cancel_token,
            move |progress| {
                let _ = progress_app.emit(
                    EVENT_SCAN_PROGRESS,
                    ScanProgressPayload {
                        scan_id: progress_scan_id.clone(),
                        crawled: progress.crawled,
                        discovered: progress.discovered,
                        total: progress.max_pages,
                        current_url: progress.current_url.clone(),
                    },
                );

                let _ = progress_app.emit(
                    EVENT_SCAN_PAGE_DONE,
                    ScanPageDonePayload {
                        scan_id: progress_scan_id.clone(),
                        url: progress.current_url,
                        status: progress.status,
                        depth: progress.depth,
                        issues_count: 0,
                    },
                );
            },
        )
        .await;

        {
            let mut active = app_state.active_scans.write().await;
            active.remove(&task_scan_id);
        }

        match audit_outcome {
            Ok(report) => {
                let summary = report.summary.clone();
                {
                    let mut reports = app_state.reports.write().await;
                    reports.insert(task_scan_id.clone(), report);
                }

                let _ = app_handle.emit(
                    EVENT_SCAN_COMPLETED,
                    ScanCompletedPayload {
                        scan_id: task_scan_id,
                        summary,
                    },
                );
            }
            Err(AlphaError::ScanCancelled) => {
                let _ = app_handle.emit(
                    EVENT_SCAN_ERROR,
                    ScanErrorPayload {
                        scan_id: task_scan_id,
                        message: "Scan cancelled by user".to_string(),
                        cancelled: true,
                    },
                );
            }
            Err(err) => {
                error!("Scan {} failed: {}", task_scan_id, err);
                let _ = app_handle.emit(
                    EVENT_SCAN_ERROR,
                    ScanErrorPayload {
                        scan_id: task_scan_id,
                        message: err.to_string(),
                        cancelled: false,
                    },
                );
            }
        }
    });

    Ok(scan_id)
}

#[tauri::command]
pub async fn cancel_scan(state: State<'_, AppState>, scan_id: String) -> Result<(), String> {
    let active = state.active_scans.read().await;
    if let Some(token) = active.get(&scan_id) {
        token.cancel();
        Ok(())
    } else {
        Err(AlphaError::ScanNotFound(scan_id).to_string())
    }
}

#[tauri::command]
pub async fn get_report(state: State<'_, AppState>, scan_id: String) -> Result<SeoReport, String> {
    let reports = state.reports.read().await;
    reports
        .get(&scan_id)
        .cloned()
        .ok_or_else(|| AlphaError::ScanNotFound(scan_id).to_string())
}

#[tauri::command]
pub async fn export_report(
    state: State<'_, AppState>,
    scan_id: String,
    format: ExportFormat,
    path: String,
) -> Result<(), String> {
    let trimmed_path = path.trim();
    if trimmed_path.is_empty() {
        return Err("Export path cannot be empty".to_string());
    }

    let report_data = {
        let reports = state.reports.read().await;
        reports
            .get(&scan_id)
            .cloned()
            .ok_or_else(|| AlphaError::ScanNotFound(scan_id).to_string())?
    };

    report::export_to_file(&report_data, format, Path::new(trimmed_path)).map_err(|e| e.to_string())
}
