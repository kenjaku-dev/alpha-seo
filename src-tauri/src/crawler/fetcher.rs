use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::{header, redirect::Policy, Client};
use url::Url;

use crate::crawler::parser;
use crate::error::Result;
use crate::models::PageData;
use crate::utils::url_utils::normalize_url;

const MAX_REDIRECT_HOPS: u8 = 10;

/// Asynchronous HTTP fetcher built on `reqwest` with `rustls-tls` (no OpenSSL dependency).
#[derive(Debug, Clone)]
pub struct HttpFetcher {
    client: Client,
}

impl HttpFetcher {
    pub fn new(timeout_secs: u64, user_agent: &str) -> Result<Self> {
        let client = Client::builder()
            .use_rustls_tls()
            .timeout(Duration::from_secs(timeout_secs))
            .user_agent(user_agent)
            // Manage redirects manually per request to accurately track hop counts safely across concurrent tasks.
            .redirect(Policy::none())
            .build()?;

        Ok(Self { client })
    }

    /// Fetches a page, following up to `MAX_REDIRECT_HOPS` redirects and extracting HTML links.
    pub async fn fetch_page(&self, url: &Url, depth: u8) -> Result<PageData> {
        let started = Instant::now();
        let requested_url = normalize_url(url);
        let mut current_url = requested_url.clone();
        let mut redirect_count: u8 = 0;

        let response = loop {
            let resp = self.client.get(current_url.clone()).send().await?;
            if resp.status().is_redirection() && redirect_count < MAX_REDIRECT_HOPS {
                if let Some(loc) = resp.headers().get(header::LOCATION) {
                    if let Ok(loc_str) = loc.to_str() {
                        if let Ok(next_url) = current_url.join(loc_str.trim()) {
                            if matches!(next_url.scheme(), "http" | "https") {
                                current_url = normalize_url(&next_url);
                                redirect_count = redirect_count.saturating_add(1);
                                continue;
                            }
                        }
                    }
                }
            }
            break resp;
        };

        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let bytes = response.bytes().await?;
        let content_length_bytes = bytes.len();
        let response_time_ms = started.elapsed().as_millis() as u64;

        let is_html = is_html_content(content_type.as_deref(), &bytes);
        let html = if is_html {
            Some(String::from_utf8_lossy(&bytes).into_owned())
        } else {
            None
        };

        let outgoing_links = match html.as_deref() {
            Some(body) => parser::extract_links(&current_url, body),
            None => Vec::new(),
        };

        Ok(PageData {
            url: requested_url,
            final_url: current_url,
            status,
            content_type,
            html,
            response_time_ms,
            content_length_bytes,
            redirect_count,
            fetched_at: Utc::now(),
            depth,
            outgoing_links,
        })
    }

    /// Fetches a plain text / XML resource such as `robots.txt` or `sitemap.xml`.
    pub async fn fetch_raw_text(&self, url: &Url) -> Result<(u16, Option<String>)> {
        let mut current_url = normalize_url(url);
        let mut hops: u8 = 0;

        let response = loop {
            let resp = self.client.get(current_url.clone()).send().await?;
            if resp.status().is_redirection() && hops < 5 {
                if let Some(loc) = resp.headers().get(header::LOCATION) {
                    if let Ok(loc_str) = loc.to_str() {
                        if let Ok(next_url) = current_url.join(loc_str.trim()) {
                            if matches!(next_url.scheme(), "http" | "https") {
                                current_url = normalize_url(&next_url);
                                hops = hops.saturating_add(1);
                                continue;
                            }
                        }
                    }
                }
            }
            break resp;
        };

        let status = response.status().as_u16();
        if !response.status().is_success() {
            return Ok((status, None));
        }

        let bytes = response.bytes().await?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Ok((status, Some(text)))
    }
}

fn is_html_content(content_type: Option<&str>, bytes: &[u8]) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        return lower.contains("text/html") || lower.contains("application/xhtml+xml");
    }

    let trimmed = bytes
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(15)
        .collect::<Vec<_>>();
    let prefix = String::from_utf8_lossy(&trimmed).to_ascii_lowercase();
    prefix.starts_with("<!doctype html") || prefix.starts_with("<html")
}
