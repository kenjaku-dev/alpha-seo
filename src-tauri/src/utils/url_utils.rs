use url::Url;

use crate::error::{AlphaError, Result};

/// Parses a user-supplied URL string, defaulting to `https://` when no scheme is present.
/// Rejects empty values, non-HTTP(S) schemes, and URLs without a host.
pub fn parse_and_normalize_root(raw: &str) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AlphaError::InvalidUrl("URL cannot be empty".to_string()));
    }

    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        format!("https://{trimmed}")
    };

    let parsed = Url::parse(&candidate)
        .map_err(|err| AlphaError::InvalidUrl(format!("{trimmed}: {err}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AlphaError::InvalidUrl(format!(
                "Unsupported scheme '{other}': only http and https are allowed"
            )));
        }
    }

    if parsed.host_str().is_none() {
        return Err(AlphaError::InvalidUrl(
            "URL must contain a valid host".to_string(),
        ));
    }

    Ok(normalize_url(&parsed))
}

/// Normalizes an HTTP(S) URL by removing fragments, dropping default ports,
/// ensuring a non-empty path (`"/"`), and lowercasing scheme + host (handled by `Url`).
pub fn normalize_url(url: &Url) -> Url {
    let mut normalized = url.clone();
    normalized.set_fragment(None);

    let is_default_port = matches!(
        (normalized.scheme(), normalized.port()),
        ("http", Some(80)) | ("https", Some(443))
    );
    if is_default_port {
        let _ = normalized.set_port(None);
    }

    if normalized.path().is_empty() {
        normalized.set_path("/");
    }

    normalized
}

/// Resolves an anchor `href` against `base`, ignoring non-navigable schemes
/// (`mailto:`, `tel:`, `javascript:`, `data:`) and pure fragment links.
pub fn resolve_link(base: &Url, href: &str) -> Option<Url> {
    let trimmed = href.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return None;
    }

    let resolved = base.join(trimmed).ok()?;
    match resolved.scheme() {
        "http" | "https" if resolved.host_str().is_some() => Some(normalize_url(&resolved)),
        _ => None,
    }
}

/// Compares two URLs by host (case-insensitive) and scheme/port-agnostic host equality.
pub fn is_same_host(root: &Url, candidate: &Url) -> bool {
    match (root.host_str(), candidate.host_str()) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_root_without_scheme_and_strips_fragment_and_default_port() {
        let parsed = parse_and_normalize_root("Example.com:443#top").unwrap();
        assert_eq!(parsed.as_str(), "https://example.com/");
    }

    #[test]
    fn rejects_non_http_schemes() {
        assert!(parse_and_normalize_root("ftp://example.com").is_err());
        assert!(parse_and_normalize_root("   ").is_err());
    }

    #[test]
    fn resolves_relative_and_filters_non_navigable_links() {
        let base = Url::parse("https://example.com/docs/intro").unwrap();
        assert_eq!(
            resolve_link(&base, "../about#team").unwrap().as_str(),
            "https://example.com/about"
        );
        assert!(resolve_link(&base, "#section").is_none());
        assert!(resolve_link(&base, "mailto:hi@example.com").is_none());
        assert!(resolve_link(&base, "javascript:void(0)").is_none());
        assert!(resolve_link(&base, "tel:+123456").is_none());
    }

    #[test]
    fn same_host_is_case_insensitive() {
        let root = Url::parse("https://Example.COM/").unwrap();
        let same = Url::parse("http://example.com/page").unwrap();
        let other = Url::parse("https://sub.example.com/page").unwrap();
        assert!(is_same_host(&root, &same));
        assert!(!is_same_host(&root, &other));
    }
}
