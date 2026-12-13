use thiserror::Error;

#[derive(Debug, Error)]
pub enum AlphaError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("XML parse error: {0}")]
    XmlParse(String),

    #[error("Scan was cancelled")]
    ScanCancelled,

    #[error("Scan not found: {0}")]
    ScanNotFound(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, AlphaError>;
