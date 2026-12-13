use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn weight(self) -> u32 {
        match self {
            Severity::Critical => 4,
            Severity::High => 3,
            Severity::Medium => 2,
            Severity::Low => 1,
            Severity::Info => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum IssueCategory {
    Technical,
    Content,
    Performance,
    Links,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: String,
    pub severity: Severity,
    pub category: IssueCategory,
    pub title: String,
    pub message: String,
    pub recommendation: String,
    pub url: Option<Url>,
    pub impact_weight: u32,
    pub priority_score: u32,
    pub metadata: HashMap<String, String>,
}

impl Issue {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        category: IssueCategory,
        title: impl Into<String>,
        message: impl Into<String>,
        recommendation: impl Into<String>,
        url: Option<Url>,
        impact_weight: u32,
    ) -> Self {
        let priority_score = severity.weight().saturating_mul(impact_weight);
        Self {
            code: code.into(),
            severity,
            category,
            title: title.into(),
            message: message.into(),
            recommendation: recommendation.into(),
            url,
            impact_weight,
            priority_score,
            metadata: HashMap::new(),
        }
    }

    pub fn with_meta(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }
}
