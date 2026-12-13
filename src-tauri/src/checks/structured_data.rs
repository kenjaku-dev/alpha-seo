use std::collections::BTreeSet;

use scraper::{Html, Selector};
use serde_json::{Map, Value};

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};

#[derive(Debug, Default)]
pub struct StructuredDataCheck;

impl StructuredDataCheck {
    fn collect_schema_nodes<'a>(value: &'a Value, out: &mut Vec<&'a Map<String, Value>>) {
        match value {
            Value::Array(items) => {
                for item in items {
                    Self::collect_schema_nodes(item, out);
                }
            }
            Value::Object(map) => {
                if map.contains_key("@type") {
                    out.push(map);
                }
                if let Some(graph) = map.get("@graph") {
                    Self::collect_schema_nodes(graph, out);
                }
            }
            _ => {}
        }
    }

    fn extract_types(node: &Map<String, Value>) -> Vec<String> {
        match node.get("@type") {
            Some(Value::String(s)) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    Vec::new()
                } else {
                    vec![trimmed.to_string()]
                }
            }
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn is_non_empty_value(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::String(s) => !s.trim().is_empty(),
            Value::Array(items) => !items.is_empty(),
            Value::Object(map) => !map.is_empty(),
            Value::Bool(_) | Value::Number(_) => true,
        }
    }

    fn has_non_empty_field(node: &Map<String, Value>, field: &str) -> bool {
        node.get(field).is_some_and(Self::is_non_empty_value)
    }

    fn has_non_empty_array(node: &Map<String, Value>, field: &str) -> bool {
        matches!(node.get(field), Some(Value::Array(items)) if !items.is_empty())
    }

    fn missing_fields_for_type(node: &Map<String, Value>, schema_type: &str) -> Vec<&'static str> {
        let local_type = schema_type.rsplit('/').next().unwrap_or(schema_type);
        let mut missing = Vec::new();

        match local_type {
            "Article" | "NewsArticle" | "BlogPosting" => {
                if !Self::has_non_empty_field(node, "headline")
                    && !Self::has_non_empty_field(node, "name")
                {
                    missing.push("headline");
                }
                if !Self::has_non_empty_field(node, "author") {
                    missing.push("author");
                }
                if !Self::has_non_empty_field(node, "datePublished") {
                    missing.push("datePublished");
                }
            }
            "Product" => {
                if !Self::has_non_empty_field(node, "name") {
                    missing.push("name");
                }
                if !Self::has_non_empty_field(node, "offers") {
                    missing.push("offers");
                }
            }
            "Organization" => {
                if !Self::has_non_empty_field(node, "name") {
                    missing.push("name");
                }
                if !Self::has_non_empty_field(node, "url") {
                    missing.push("url");
                }
            }
            "BreadcrumbList" if !Self::has_non_empty_array(node, "itemListElement") => {
                missing.push("itemListElement");
            }
            "FAQPage" if !Self::has_non_empty_array(node, "mainEntity") => {
                missing.push("mainEntity");
            }
            _ => {}
        }

        missing
    }
}

impl SeoCheck for StructuredDataCheck {
    fn name(&self) -> &'static str {
        "Structured Data (JSON-LD) Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_page(&self, page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        if !(200..300).contains(&page.status) {
            return Vec::new();
        }
        let Some(html) = page.html.as_deref() else {
            return Vec::new();
        };

        let document = Html::parse_document(html);
        let Ok(selector) = Selector::parse("script[type]") else {
            return Vec::new();
        };

        let json_ld_blocks: Vec<String> = document
            .select(&selector)
            .filter(|el| {
                el.value()
                    .attr("type")
                    .is_some_and(|t| t.trim().to_ascii_lowercase().contains("application/ld+json"))
            })
            .map(|el| el.text().collect::<String>())
            .collect();

        if json_ld_blocks.is_empty() {
            return vec![Issue::new(
                "NO_STRUCTURED_DATA",
                Severity::Medium,
                IssueCategory::Technical,
                "No structured data (JSON-LD) found",
                "The page does not contain any <script type=\"application/ld+json\"> structured data blocks.",
                "Add Schema.org JSON-LD markup (such as Organization, Article, Product, or BreadcrumbList) to enable rich search results.",
                Some(page.url.clone()),
                2,
            )];
        }

        let mut issues = Vec::new();
        let mut discovered_types = BTreeSet::new();

        for raw_block in json_ld_blocks {
            let trimmed = raw_block.trim();
            if trimmed.is_empty() {
                issues.push(Issue::new(
                    "INVALID_JSON_LD",
                    Severity::High,
                    IssueCategory::Technical,
                    "Invalid or empty JSON-LD block",
                    "Found an empty <script type=\"application/ld+json\"> block.",
                    "Populate the JSON-LD script block with valid JSON-LD data or remove the empty tag.",
                    Some(page.url.clone()),
                    4,
                ));
                continue;
            }

            let parsed: Value = match serde_json::from_str(trimmed) {
                Ok(val) => val,
                Err(err) => {
                    issues.push(
                        Issue::new(
                            "INVALID_JSON_LD",
                            Severity::High,
                            IssueCategory::Technical,
                            "Invalid JSON-LD syntax",
                            format!("Failed to parse JSON-LD script block: {err}"),
                            "Fix JSON syntax errors (e.g., trailing commas, unquoted keys, or unescaped quotes) and validate with a JSON-LD linter.",
                            Some(page.url.clone()),
                            4,
                        )
                        .with_meta("parseError", err.to_string()),
                    );
                    continue;
                }
            };

            let mut nodes = Vec::new();
            Self::collect_schema_nodes(&parsed, &mut nodes);

            for node in nodes {
                for schema_type in Self::extract_types(node) {
                    for missing_field in Self::missing_fields_for_type(node, &schema_type) {
                        issues.push(
                            Issue::new(
                                "MISSING_REQUIRED_FIELD",
                                Severity::Medium,
                                IssueCategory::Technical,
                                format!("Missing required '{missing_field}' in {schema_type} schema"),
                                format!(
                                    "JSON-LD node of type '{schema_type}' is missing required field '{missing_field}'."
                                ),
                                format!(
                                    "Add a non-empty '{missing_field}' property to the {schema_type} JSON-LD object."
                                ),
                                Some(page.url.clone()),
                                3,
                            )
                            .with_meta("schemaType", schema_type.clone())
                            .with_meta("missingField", missing_field),
                        );
                    }
                    discovered_types.insert(schema_type);
                }
            }
        }

        if !discovered_types.is_empty() {
            let types = discovered_types.into_iter().collect::<Vec<_>>().join(", ");
            issues.push(
                Issue::new(
                    "SCHEMA_TYPES_FOUND",
                    Severity::Info,
                    IssueCategory::Technical,
                    "Structured data schema types detected",
                    format!("Detected JSON-LD schema types: {types}."),
                    "Verify the structured data markup in a rich results testing tool.",
                    Some(page.url.clone()),
                    0,
                )
                .with_meta("types", types),
            );
        }

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CrawlConfig, Severity};
    use chrono::Utc;
    use url::Url;

    fn make_page(html: &str) -> PageData {
        let url = Url::parse("https://example.com/article").unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status: 200,
            content_type: Some("text/html".to_string()),
            html: Some(html.to_string()),
            response_time_ms: 10,
            content_length_bytes: html.len(),
            redirect_count: 0,
            fetched_at: Utc::now(),
            depth: 0,
            outgoing_links: Vec::new(),
        }
    }

    fn make_ctx<'a>(root: &'a Url, pages: &'a [PageData], cfg: &'a CrawlConfig) -> SiteContext<'a> {
        SiteContext {
            root_url: root,
            pages,
            robots_txt: None,
            robots_status: None,
            sitemap_xml: None,
            sitemap_urls: &[],
            config: cfg,
        }
    }

    #[test]
    fn flags_missing_structured_data() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let pages = vec![make_page("<html><head><title>Plain</title></head><body>Hello</body></html>")];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = StructuredDataCheck.check_page(&pages[0], &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "NO_STRUCTURED_DATA");
        assert_eq!(issues[0].severity, Severity::Medium);
        assert_eq!(issues[0].impact_weight, 2);
    }

    #[test]
    fn flags_invalid_and_empty_json_ld() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <script type="application/ld+json">{ invalid json </script>
            <script type="APPLICATION/LD+JSON; charset=utf-8">   </script>
        </head></html>"#;
        let pages = vec![make_page(html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = StructuredDataCheck.check_page(&pages[0], &ctx);
        let invalid_count = issues.iter().filter(|i| i.code == "INVALID_JSON_LD").count();
        assert_eq!(invalid_count, 2);
        assert!(issues
            .iter()
            .all(|i| i.severity == Severity::High && i.impact_weight == 4));
    }

    #[test]
    fn validates_graph_nodes_and_flags_missing_required_fields() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <script type="application/ld+json">
            {
                "@context": "https://schema.org",
                "@graph": [
                    {
                        "@type": "Article",
                        "headline": "Missing Author and Date"
                    },
                    {
                        "@type": "BreadcrumbList",
                        "itemListElement": []
                    },
                    {
                        "@type": "FAQPage"
                    }
                ]
            }
            </script>
        </head></html>"#;
        let pages = vec![make_page(html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = StructuredDataCheck.check_page(&pages[0], &ctx);
        let missing: Vec<(&str, &str)> = issues
            .iter()
            .filter(|i| i.code == "MISSING_REQUIRED_FIELD")
            .map(|i| {
                assert_eq!(i.severity, Severity::Medium);
                assert_eq!(i.impact_weight, 3);
                (
                    i.metadata.get("schemaType").map(String::as_str).unwrap_or(""),
                    i.metadata.get("missingField").map(String::as_str).unwrap_or(""),
                )
            })
            .collect();

        assert!(missing.contains(&("Article", "author")));
        assert!(missing.contains(&("Article", "datePublished")));
        assert!(!missing.contains(&("Article", "headline")));
        assert!(missing.contains(&("BreadcrumbList", "itemListElement")));
        assert!(missing.contains(&("FAQPage", "mainEntity")));

        let found = issues
            .iter()
            .find(|i| i.code == "SCHEMA_TYPES_FOUND")
            .unwrap();
        assert_eq!(found.severity, Severity::Info);
        assert_eq!(found.impact_weight, 0);
        assert_eq!(
            found.metadata.get("types").map(String::as_str),
            Some("Article, BreadcrumbList, FAQPage")
        );
    }

    #[test]
    fn accepts_valid_article_product_and_organization() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <script type="application/ld+json">
            [
                {
                    "@type": "BlogPosting",
                    "name": "Valid via name fallback",
                    "author": { "@type": "Person", "name": "Alice" },
                    "datePublished": "2026-01-15"
                },
                {
                    "@type": "Product",
                    "name": "Alpha Widget",
                    "offers": { "@type": "Offer", "price": "19.99" }
                },
                {
                    "@type": "Organization",
                    "name": "Alpha Corp",
                    "url": "https://example.com"
                }
            ]
            </script>
        </head></html>"#;
        let pages = vec![make_page(html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = StructuredDataCheck.check_page(&pages[0], &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "SCHEMA_TYPES_FOUND");
        assert_eq!(
            issues[0].metadata.get("types").map(String::as_str),
            Some("BlogPosting, Organization, Product")
        );
    }

    #[test]
    fn skips_non_2xx_pages() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let mut page = make_page("<html></html>");
        page.status = 404;
        let pages = vec![page];
        let ctx = make_ctx(&root, &pages, &cfg);

        assert!(StructuredDataCheck.check_page(&pages[0], &ctx).is_empty());
    }
}
