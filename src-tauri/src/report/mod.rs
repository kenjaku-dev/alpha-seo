pub mod aggregator;
pub mod html_export;
pub mod json_export;
pub mod markdown_export;
pub mod prioritizer;

use std::path::Path;

use crate::error::Result;
use crate::models::{ExportFormat, SeoReport};

/// Renders an `SeoReport` into a formatted string in the requested export format.
pub fn export_to_string(report: &SeoReport, format: ExportFormat) -> Result<String> {
    match format {
        ExportFormat::Html => html_export::render_html(report),
        ExportFormat::Markdown => Ok(markdown_export::render_markdown(report)),
        ExportFormat::Json => json_export::render_json(report),
    }
}

/// Renders an `SeoReport` and writes it atomically to `path` (creating parent directories if needed).
pub fn export_to_file(report: &SeoReport, format: ExportFormat, path: &Path) -> Result<()> {
    let contents = export_to_string(report, format)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, contents.as_bytes())?;
    Ok(())
}
