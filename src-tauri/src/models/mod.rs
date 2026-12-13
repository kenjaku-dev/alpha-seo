pub mod config;
pub mod issue;
pub mod page;
pub mod report;

pub use config::CrawlConfig;
pub use issue::{Issue, IssueCategory, Severity};
pub use page::PageData;
pub use report::{ExportFormat, PageSummary, ReportSummary, SeoReport};
