use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct CrawlConfig {
    pub max_pages: usize,
    pub max_depth: u8,
    pub timeout_secs: u64,
    pub respect_robots_txt: bool,
    pub use_sitemap: bool,
    pub enable_performance_check: bool,
    pub check_external_links: bool,
    pub concurrency: usize,
    pub user_agent: String,
}

impl Default for CrawlConfig {
    fn default() -> Self {
        Self {
            max_pages: 100,
            max_depth: 3,
            timeout_secs: 15,
            respect_robots_txt: true,
            use_sitemap: true,
            enable_performance_check: false,
            check_external_links: true,
            concurrency: 5,
            user_agent: "AlphaSEO/0.1 (+https://github.com/alpha-seo)".to_string(),
        }
    }
}

impl CrawlConfig {
    /// Clamps numeric bounds and falls back to the default User-Agent if blank.
    pub fn sanitized(&self) -> Self {
        let user_agent = if self.user_agent.trim().is_empty() {
            Self::default().user_agent
        } else {
            self.user_agent.trim().to_string()
        };

        Self {
            max_pages: self.max_pages.clamp(1, 5000),
            max_depth: self.max_depth,
            timeout_secs: self.timeout_secs.clamp(1, 120),
            respect_robots_txt: self.respect_robots_txt,
            use_sitemap: self.use_sitemap,
            enable_performance_check: self.enable_performance_check,
            check_external_links: self.check_external_links,
            concurrency: self.concurrency.clamp(1, 20),
            user_agent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CrawlConfig;

    #[test]
    fn sanitized_clamps_bounds_and_blank_user_agent() {
        let cfg = CrawlConfig {
            max_pages: 0,
            max_depth: 4,
            timeout_secs: 999,
            concurrency: 50,
            user_agent: "   ".to_string(),
            ..CrawlConfig::default()
        };

        let s = cfg.sanitized();
        assert_eq!(s.max_pages, 1);
        assert_eq!(s.timeout_secs, 120);
        assert_eq!(s.concurrency, 20);
        assert_eq!(s.user_agent, CrawlConfig::default().user_agent);
    }
}
