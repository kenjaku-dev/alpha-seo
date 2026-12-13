use scraper::{ElementRef, Html, Node};

/// Collapses runs of whitespace into single spaces and trims ends.
pub fn clean_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extracts visible text from HTML while skipping `<head>`, `<script>`, `<style>`,
/// `<noscript>`, and `<template>` subtrees.
pub fn extract_visible_text(html: &str) -> String {
    let document = Html::parse_document(html);
    let mut buffer = String::new();
    collect_visible_text(document.root_element(), &mut buffer);
    clean_whitespace(&buffer)
}

fn collect_visible_text(el: ElementRef<'_>, out: &mut String) {
    let tag = el.value().name();
    if tag.eq_ignore_ascii_case("head")
        || tag.eq_ignore_ascii_case("script")
        || tag.eq_ignore_ascii_case("style")
        || tag.eq_ignore_ascii_case("noscript")
        || tag.eq_ignore_ascii_case("template")
    {
        return;
    }

    for child in el.children() {
        match child.value() {
            Node::Text(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(trimmed);
                }
            }
            Node::Element(_) => {
                if let Some(child_el) = ElementRef::wrap(child) {
                    collect_visible_text(child_el, out);
                }
            }
            _ => {}
        }
    }
}

/// Counts whitespace-separated non-empty tokens (supports Latin and Arabic scripts).
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_visible_text_skipping_scripts_and_styles() {
        let html = r#"
            <html>
                <head>
                    <title>Ignored Head</title>
                    <style>.hidden { display: none; }</style>
                    <script>console.log("secret");</script>
                </head>
                <body>
                    <h1>مرحبا بكم في Alpha SEO</h1>
                    <p>Fast   local   audit</p>
                    <noscript>Enable JS</noscript>
                </body>
            </html>
        "#;
        let visible = extract_visible_text(html);
        assert!(visible.contains("مرحبا بكم في Alpha SEO"));
        assert!(visible.contains("Fast local audit"));
        assert!(!visible.contains("Ignored Head"));
        assert!(!visible.contains("secret"));
        assert!(!visible.contains("display: none"));
        assert!(!visible.contains("Enable JS"));
        assert_eq!(word_count(&visible), 8);
    }
}
