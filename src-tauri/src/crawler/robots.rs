use quick_xml::events::Event;
use quick_xml::Reader;

use crate::error::{AlphaError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
struct RobotsRule {
    allow: bool,
    pattern: String,
}

#[derive(Debug, Clone, Default)]
struct AgentGroup {
    agents: Vec<String>,
    rules: Vec<RobotsRule>,
    crawl_delay: Option<f64>,
}

/// RFC 9309 compliant robots.txt policy for a target host.
#[derive(Debug, Clone, Default)]
pub struct RobotsPolicy {
    rules: Vec<RobotsRule>,
    sitemaps: Vec<String>,
    crawl_delay: Option<f64>,
    raw: String,
}

impl RobotsPolicy {
    /// Parses a `robots.txt` document and selects rules for `agent_token` (e.g. `"alphaseo"`),
    /// falling back to the wildcard `*` group when no specific agent group matches.
    pub fn parse(content: &str, agent_token: &str) -> Self {
        let mut groups: Vec<AgentGroup> = Vec::new();
        let mut current = AgentGroup::default();
        let mut seen_rule_in_group = false;
        let mut sitemaps = Vec::new();

        for raw_line in content.lines() {
            let line = raw_line
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }

            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            let key = field.trim().to_ascii_lowercase();
            let val = value.trim();

            match key.as_str() {
                "user-agent" => {
                    if seen_rule_in_group && !current.agents.is_empty() {
                        groups.push(current);
                        current = AgentGroup::default();
                        seen_rule_in_group = false;
                    }
                    if !val.is_empty() {
                        current.agents.push(val.to_ascii_lowercase());
                    }
                }
                "allow" => {
                    seen_rule_in_group = true;
                    if !val.is_empty() {
                        current.rules.push(RobotsRule {
                            allow: true,
                            pattern: val.to_string(),
                        });
                    }
                }
                "disallow" => {
                    seen_rule_in_group = true;
                    // RFC 9309: an empty Disallow value allows all paths and adds no restriction.
                    if !val.is_empty() {
                        current.rules.push(RobotsRule {
                            allow: false,
                            pattern: val.to_string(),
                        });
                    }
                }
                "crawl-delay" => {
                    seen_rule_in_group = true;
                    if let Ok(delay) = val.parse::<f64>() {
                        if delay.is_finite() && delay >= 0.0 {
                            current.crawl_delay = Some(delay);
                        }
                    }
                }
                "sitemap" if !val.is_empty() => {
                    sitemaps.push(val.to_string());
                }
                _ => {}
            }
        }

        if !current.agents.is_empty() {
            groups.push(current);
        }

        let target = agent_token.to_ascii_lowercase();
        let mut matched_specific: Vec<RobotsRule> = Vec::new();
        let mut specific_delay: Option<f64> = None;
        let mut matched_wildcard: Vec<RobotsRule> = Vec::new();
        let mut wildcard_delay: Option<f64> = None;
        let mut has_specific = false;

        for group in groups {
            let matches_specific = group
                .agents
                .iter()
                .any(|ua| ua != "*" && (ua == &target || target.contains(ua.as_str())));
            let matches_wildcard = group.agents.iter().any(|ua| ua == "*");

            if matches_specific {
                has_specific = true;
                matched_specific.extend(group.rules);
                if specific_delay.is_none() {
                    specific_delay = group.crawl_delay;
                }
            } else if matches_wildcard {
                matched_wildcard.extend(group.rules);
                if wildcard_delay.is_none() {
                    wildcard_delay = group.crawl_delay;
                }
            }
        }

        let (rules, crawl_delay) = if has_specific {
            (matched_specific, specific_delay)
        } else {
            (matched_wildcard, wildcard_delay)
        };

        Self {
            rules,
            sitemaps,
            crawl_delay,
            raw: content.to_string(),
        }
    }

    /// Evaluates whether `path_and_query` (e.g. `"/docs?page=1"`) is permitted.
    /// Longest matching rule wins; `Allow` breaks ties in its favor per RFC 9309.
    pub fn is_allowed(&self, path_and_query: &str) -> bool {
        let candidate = if path_and_query.is_empty() {
            "/"
        } else {
            path_and_query
        };

        let mut best_match: Option<(usize, bool)> = None;

        for rule in &self.rules {
            if pattern_matches(&rule.pattern, candidate) {
                let specificity = rule.pattern.len();
                best_match = match best_match {
                    None => Some((specificity, rule.allow)),
                    Some((best_len, best_allow)) => {
                        if specificity > best_len || (specificity == best_len && rule.allow && !best_allow) {
                            Some((specificity, rule.allow))
                        } else {
                            Some((best_len, best_allow))
                        }
                    }
                };
            }
        }

        best_match.map(|(_, allow)| allow).unwrap_or(true)
    }

    pub fn sitemaps(&self) -> &[String] {
        &self.sitemaps
    }

    pub fn crawl_delay(&self) -> Option<f64> {
        self.crawl_delay
    }

    pub fn raw_content(&self) -> &str {
        &self.raw
    }
}

fn pattern_matches(pattern: &str, path: &str) -> bool {
    let (core, anchored_end) = match pattern.strip_suffix('$') {
        Some(stripped) => (stripped, true),
        None => (pattern, false),
    };

    let segments: Vec<&str> = core.split('*').collect();
    if segments.is_empty() {
        return true;
    }

    // First segment must match at the start of `path` (prefix match).
    let Some(first) = segments.first() else {
        return true;
    };
    if !path.starts_with(first) {
        return false;
    }

    let mut cursor = first.len();
    for segment in &segments[1..] {
        if segment.is_empty() {
            continue;
        }
        match path[cursor..].find(segment) {
            Some(offset) => cursor += offset + segment.len(),
            None => return false,
        }
    }

    if anchored_end {
        if core.ends_with('*') {
            true
        } else if segments.len() > 1 {
            let last = segments[segments.len() - 1];
            path[cursor..].is_empty() || path.ends_with(last)
        } else {
            cursor == path.len()
        }
    } else {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SitemapParseResult {
    UrlSet(Vec<String>),
    SitemapIndex(Vec<String>),
}

/// Parses an XML sitemap (`<urlset>` or `<sitemapindex>`).
pub fn parse_sitemap_xml(xml: &str) -> Result<SitemapParseResult> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut is_urlset = false;
    let mut is_sitemap_index = false;
    let mut in_url = false;
    let mut in_sitemap = false;
    let mut in_loc = false;
    let mut urls = Vec::new();
    let mut sitemaps = Vec::new();
    let mut open_depth: usize = 0;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                open_depth = open_depth.saturating_add(1);
                let local = e.local_name();
                match local.as_ref() {
                    b"urlset" => is_urlset = true,
                    b"sitemapindex" => is_sitemap_index = true,
                    b"url" => in_url = true,
                    b"sitemap" => in_sitemap = true,
                    b"loc" => in_loc = true,
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                open_depth = open_depth.saturating_sub(1);
                let local = e.local_name();
                match local.as_ref() {
                    b"url" => in_url = false,
                    b"sitemap" => in_sitemap = false,
                    b"loc" => in_loc = false,
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) if in_loc => {
                let text = e
                    .unescape()
                    .map_err(|err| AlphaError::XmlParse(err.to_string()))?
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    if in_url {
                        urls.push(text);
                    } else if in_sitemap {
                        sitemaps.push(text);
                    }
                }
            }
            Ok(Event::CData(ref e)) if in_loc => {
                let text = String::from_utf8_lossy(e.as_ref()).trim().to_string();
                if !text.is_empty() {
                    if in_url {
                        urls.push(text);
                    } else if in_sitemap {
                        sitemaps.push(text);
                    }
                }
            }
            Ok(Event::Eof) => {
                if open_depth != 0 {
                    return Err(AlphaError::XmlParse(
                        "Unexpected EOF: unclosed XML tag".to_string(),
                    ));
                }
                break;
            }
            Err(err) => return Err(AlphaError::XmlParse(err.to_string())),
            _ => {}
        }
        buf.clear();
    }

    if is_sitemap_index {
        Ok(SitemapParseResult::SitemapIndex(sitemaps))
    } else if is_urlset {
        Ok(SitemapParseResult::UrlSet(urls))
    } else {
        Err(AlphaError::XmlParse(
            "Missing <urlset> or <sitemapindex> root element".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robots_longest_match_and_allow_tiebreak() {
        let robots = r#"
            User-agent: *
            Disallow: /private/
            Allow: /private/public-page
            Disallow: /*.pdf$
            Sitemap: https://example.com/sitemap.xml
        "#;
        let policy = RobotsPolicy::parse(robots, "alphaseo");
        assert!(!policy.is_allowed("/private/secret"));
        assert!(policy.is_allowed("/private/public-page"));
        assert!(!policy.is_allowed("/docs/guide.pdf"));
        assert!(policy.is_allowed("/docs/guide.pdf?download=1"));
        assert_eq!(policy.sitemaps(), ["https://example.com/sitemap.xml"]);
    }

    #[test]
    fn robots_prefers_specific_agent_over_wildcard() {
        let robots = r#"
            User-agent: *
            Disallow: /

            User-agent: AlphaSEO
            Disallow: /admin
            Crawl-delay: 1.5
        "#;
        let policy = RobotsPolicy::parse(robots, "alphaseo");
        assert!(policy.is_allowed("/blog"));
        assert!(!policy.is_allowed("/admin/users"));
        assert_eq!(policy.crawl_delay(), Some(1.5));
    }

    #[test]
    fn parses_urlset_and_sitemapindex_and_rejects_malformed_xml() {
        let urlset = r#"<?xml version="1.0" encoding="UTF-8"?>
            <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                <url><loc>https://example.com/</loc></url>
                <url><loc>https://example.com/about</loc></url>
            </urlset>"#;
        assert_eq!(
            parse_sitemap_xml(urlset).unwrap(),
            SitemapParseResult::UrlSet(vec![
                "https://example.com/".to_string(),
                "https://example.com/about".to_string(),
            ])
        );

        let index = r#"<?xml version="1.0" encoding="UTF-8"?>
            <sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                <sitemap><loc>https://example.com/sitemap-posts.xml</loc></sitemap>
            </sitemapindex>"#;
        assert_eq!(
            parse_sitemap_xml(index).unwrap(),
            SitemapParseResult::SitemapIndex(vec![
                "https://example.com/sitemap-posts.xml".to_string()
            ])
        );

        assert!(parse_sitemap_xml("<urlset><url><loc>unclosed").is_err());
        assert!(parse_sitemap_xml("<html><body>not xml sitemap</body></html>").is_err());
    }
}
