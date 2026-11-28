use std::collections::HashSet;

use scraper::{ElementRef, Html, Selector};

use crate::http::resolve_relative_url;

pub const MAX_HTML_INPUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_SELECTOR_CHAIN_SEGMENTS: usize = 16;
pub const MAX_SELECTOR_CANDIDATE_NODES: usize = 16_384;

fn strip_css_prefix(rule: &str) -> &str {
    if rule
        .as_bytes()
        .get(..5)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"@css:"))
    {
        rule[5..].trim()
    } else {
        rule.trim()
    }
}

/// Evaluates a CSS/HTML selector rule against `html_str`, returning outer HTML strings for matched elements.
pub fn select_list(html_str: &str, rule: &str) -> Vec<String> {
    select_list_bounded(html_str, rule, || false).unwrap_or_default()
}

/// Bounded variant of [`select_list`] enforcing input size, chain depth, node deduplication, and abort checks.
pub fn select_list_bounded<F>(
    html_str: &str,
    rule: &str,
    should_abort: F,
) -> Result<Vec<String>, String>
where
    F: Fn() -> bool,
{
    if html_str.len() > MAX_HTML_INPUT_BYTES {
        return Err(format!(
            "ctx.html 输入 HTML 超过体积上限 ({MAX_HTML_INPUT_BYTES} bytes)"
        ));
    }
    if should_abort() {
        return Err("ctx.html 已中断：超过操作超时或已取消".into());
    }
    let clean = strip_css_prefix(rule);
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let doc = Html::parse_fragment(html_str);
    let elements = select_elements_chained_bounded(&doc, clean, &should_abort)?;
    let mut out = Vec::with_capacity(elements.len());
    for (idx, el) in elements.into_iter().enumerate() {
        if idx % 128 == 0 && should_abort() {
            return Err("ctx.html 已中断：超过操作超时或已取消".into());
        }
        out.push(el.html());
    }
    Ok(out)
}

/// Evaluates a CSS/HTML selector rule with optional `@attr` / `@text` / `@html` extraction against `html_str`.
pub fn select_text(html_str: &str, rule: &str, base_url: &str) -> String {
    select_text_bounded(html_str, rule, base_url, || false).unwrap_or_default()
}

/// Bounded variant of [`select_text`] enforcing input size, chain depth, node deduplication, and abort checks.
pub fn select_text_bounded<F>(
    html_str: &str,
    rule: &str,
    base_url: &str,
    should_abort: F,
) -> Result<String, String>
where
    F: Fn() -> bool,
{
    if html_str.len() > MAX_HTML_INPUT_BYTES {
        return Err(format!(
            "ctx.html 输入 HTML 超过体积上限 ({MAX_HTML_INPUT_BYTES} bytes)"
        ));
    }
    if should_abort() {
        return Err("ctx.html 已中断：超过操作超时或已取消".into());
    }
    let clean = strip_css_prefix(rule);
    if clean.is_empty() {
        return Ok(String::new());
    }
    let doc = Html::parse_fragment(html_str);

    let (selector_part, attr_part) = if let Some((left, right)) = clean.rsplit_once('@') {
        if is_attr_extractor(right.trim()) {
            (left.trim(), right.trim())
        } else {
            (clean, "text")
        }
    } else if is_attr_extractor(clean) {
        ("", clean)
    } else {
        (clean, "text")
    };

    let elements: Vec<ElementRef<'_>> = if selector_part.is_empty() {
        doc.root_element()
            .children()
            .filter_map(ElementRef::wrap)
            .take(MAX_SELECTOR_CANDIDATE_NODES)
            .collect()
    } else {
        select_elements_chained_bounded(&doc, selector_part, &should_abort)?
    };

    if elements.is_empty() {
        return Ok(String::new());
    }

    let mut values = Vec::with_capacity(elements.len());
    for (idx, el) in elements.into_iter().enumerate() {
        if idx % 128 == 0 && should_abort() {
            return Err("ctx.html 已中断：超过操作超时或已取消".into());
        }
        if let Some(val) = extract_attr_from_element(el, attr_part, base_url)
            && !val.is_empty()
        {
            values.push(val);
        }
    }

    Ok(values.join("\n"))
}

fn is_attr_extractor(s: &str) -> bool {
    if s.is_empty() || s.contains(' ') || s.contains('.') || s.contains('#') || s.contains('>') {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "text"
            | "textnodes"
            | "owntext"
            | "html"
            | "all"
            | "href"
            | "src"
            | "srcset"
            | "content"
            | "title"
            | "alt"
            | "value"
            | "id"
            | "class"
            | "name"
            | "rel"
            | "type"
            | "style"
            | "poster"
            | "action"
            | "target"
            | "placeholder"
            | "datetime"
            | "lang"
            | "property"
    ) || lower.starts_with("data-")
        || lower.starts_with("aria-")
}

fn extract_attr_from_element(el: ElementRef<'_>, attr: &str, base_url: &str) -> Option<String> {
    let lower = attr.to_ascii_lowercase();
    match lower.as_str() {
        "text" => {
            let txt = el.text().collect::<Vec<_>>().join("");
            Some(txt.trim().to_string())
        }
        "textnodes" => {
            let lines: Vec<String> = el
                .text()
                .map(|t| t.trim())
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect();
            Some(lines.join("\n"))
        }
        "owntext" => {
            let txt: String = el
                .children()
                .filter_map(|c| c.value().as_text().map(|t| t.text.as_ref()))
                .collect::<Vec<_>>()
                .join("");
            Some(txt.trim().to_string())
        }
        "html" => Some(el.inner_html()),
        "all" => Some(el.html()),
        "href" | "src" | "data-src" | "data-original" | "data-url" => el
            .value()
            .attr(lower.as_str())
            .map(|v| resolve_relative_url(v, base_url)),
        other => el.value().attr(other).map(|v| v.trim().to_string()),
    }
}

fn select_elements_chained_bounded<'a, F>(
    doc: &'a Html,
    chain: &str,
    should_abort: &F,
) -> Result<Vec<ElementRef<'a>>, String>
where
    F: Fn() -> bool,
{
    let segments: Vec<&str> = chain
        .split('@')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Ok(Vec::new());
    }
    if segments.len() > MAX_SELECTOR_CHAIN_SEGMENTS {
        return Err(format!(
            "ctx.html 链式选择器段数超过上限 ({MAX_SELECTOR_CHAIN_SEGMENTS})"
        ));
    }

    let mut current: Vec<ElementRef<'a>> = vec![doc.root_element()];
    let mut iter_ticks: usize = 0;

    for seg in segments {
        if should_abort() {
            return Err("ctx.html 已中断：超过操作超时或已取消".into());
        }
        let mut next = Vec::new();
        let mut seen = HashSet::new();
        let (css_expr, index_filter) = parse_html_segment(seg);
        if css_expr == "__children__" {
            for parent in &current {
                for child in parent.children().filter_map(ElementRef::wrap) {
                    iter_ticks = iter_ticks.wrapping_add(1);
                    if iter_ticks.is_multiple_of(128) && should_abort() {
                        return Err("ctx.html 已中断：超过操作超时或已取消".into());
                    }
                    if seen.insert(child.id()) {
                        if next.len() >= MAX_SELECTOR_CANDIDATE_NODES {
                            return Err(format!(
                                "ctx.html 匹配节点数超过上限 ({MAX_SELECTOR_CANDIDATE_NODES})"
                            ));
                        }
                        next.push(child);
                    }
                }
            }
        } else if let Ok(selector) = Selector::parse(&css_expr) {
            for parent in &current {
                for matched in parent.select(&selector) {
                    iter_ticks = iter_ticks.wrapping_add(1);
                    if iter_ticks.is_multiple_of(128) && should_abort() {
                        return Err("ctx.html 已中断：超过操作超时或已取消".into());
                    }
                    if seen.insert(matched.id()) {
                        if next.len() >= MAX_SELECTOR_CANDIDATE_NODES {
                            return Err(format!(
                                "ctx.html 匹配节点数超过上限 ({MAX_SELECTOR_CANDIDATE_NODES})"
                            ));
                        }
                        next.push(matched);
                    }
                }
            }
        }
        current = apply_index_filter(next, index_filter);
        if current.is_empty() {
            break;
        }
    }

    Ok(current)
}

#[derive(Debug, Clone)]
enum IndexFilter {
    None,
    Single(isize),
    Exclude(Vec<isize>),
    Slice(Option<isize>, Option<isize>),
}

fn parse_html_segment(seg: &str) -> (String, IndexFilter) {
    let mut s = seg.trim();
    let mut filter = IndexFilter::None;

    if let Some(open) = s.rfind('[')
        && s.ends_with(']')
    {
        let inside = s[open + 1..s.len() - 1].trim();
        if let Ok(idx) = inside.parse::<isize>() {
            filter = IndexFilter::Single(idx);
            s = s[..open].trim();
        } else if let Some(excl) = inside.strip_prefix('!')
            && !excl.trim().is_empty()
            && excl.split(',').all(|p| p.trim().parse::<isize>().is_ok())
        {
            let ids = excl
                .split(',')
                .filter_map(|p| p.trim().parse::<isize>().ok())
                .collect();
            filter = IndexFilter::Exclude(ids);
            s = s[..open].trim();
        } else if !inside.contains('=')
            && !inside.contains('"')
            && !inside.contains('\'')
            && let Some((a, b)) = inside.split_once(':')
            && (a.trim().is_empty() || a.trim().parse::<isize>().is_ok())
            && (b.trim().is_empty() || b.trim().parse::<isize>().is_ok())
        {
            filter = IndexFilter::Slice(
                a.trim().parse::<isize>().ok(),
                b.trim().parse::<isize>().ok(),
            );
            s = s[..open].trim();
        }
    }

    if s.eq_ignore_ascii_case("children") {
        return ("__children__".to_string(), filter);
    }

    if let Some(rest) = s.strip_prefix("class.") {
        let (name, idx_opt) = split_trailing_dot_index(rest);
        if let Some(idx) = idx_opt {
            filter = IndexFilter::Single(idx);
        }
        let css = name
            .split_whitespace()
            .filter(|c| !c.is_empty())
            .map(|c| format!(".{c}"))
            .collect::<String>();
        return (css, filter);
    }

    if let Some(rest) = s.strip_prefix("id.") {
        let (name, idx_opt) = split_trailing_dot_index(rest);
        if let Some(idx) = idx_opt {
            filter = IndexFilter::Single(idx);
        }
        return (format!("#{name}"), filter);
    }

    if let Some(rest) = s.strip_prefix("tag.") {
        let (name, idx_opt) = split_trailing_dot_index(rest);
        if let Some(idx) = idx_opt {
            filter = IndexFilter::Single(idx);
        }
        return (name.to_string(), filter);
    }

    let (clean_css, idx_opt) = split_trailing_dot_index(s);
    if let Some(idx) = idx_opt {
        filter = IndexFilter::Single(idx);
    }
    (clean_css.to_string(), filter)
}

fn split_trailing_dot_index(s: &str) -> (&str, Option<isize>) {
    if let Some((head, tail)) = s.rsplit_once('.')
        && !head.is_empty()
        && let Ok(idx) = tail.parse::<isize>()
    {
        return (head, Some(idx));
    }
    (s, None)
}

fn apply_index_filter<T>(items: Vec<T>, filter: IndexFilter) -> Vec<T> {
    let len = items.len();
    match filter {
        IndexFilter::None => items,
        IndexFilter::Single(idx) => {
            let resolved = if idx < 0 {
                len.checked_sub(idx.unsigned_abs())
            } else {
                Some(idx as usize)
            };
            resolved
                .and_then(|i| items.into_iter().nth(i))
                .into_iter()
                .collect()
        }
        IndexFilter::Exclude(excluded) => {
            let mut bad = std::collections::HashSet::new();
            for idx in excluded {
                let resolved = if idx < 0 {
                    len.checked_sub(idx.unsigned_abs())
                } else {
                    Some(idx as usize)
                };
                if let Some(i) = resolved {
                    bad.insert(i);
                }
            }
            items
                .into_iter()
                .enumerate()
                .filter_map(|(i, v)| (!bad.contains(&i)).then_some(v))
                .collect()
        }
        IndexFilter::Slice(start, end) => {
            let ilen = len as isize;
            let s = start
                .map(|v| {
                    if v < 0 {
                        (ilen + v).max(0)
                    } else {
                        v.min(ilen)
                    }
                })
                .unwrap_or(0) as usize;
            let e = end
                .map(|v| {
                    if v < 0 {
                        (ilen + v).max(0)
                    } else {
                        v.min(ilen)
                    }
                })
                .unwrap_or(ilen) as usize;
            items
                .into_iter()
                .enumerate()
                .filter_map(|(i, v)| (i >= s && i < e).then_some(v))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_list_and_text_extract_css_and_relative_urls() {
        let html = r#"
        <ul class="items">
          <li><a href="/book/1"><span class="title">Alpha</span></a></li>
          <li><a href="/book/2"><span class="title">Beta</span></a></li>
        </ul>
        "#;
        let list = select_list(html, "ul.items li");
        assert_eq!(list.len(), 2);
        assert_eq!(select_text(&list[0], ".title@text", ""), "Alpha");
        assert_eq!(
            select_text(&list[1], "a@href", "https://example.com"),
            "https://example.com/book/2"
        );
    }

    #[test]
    fn deeply_nested_chained_selectors_deduplicate_nodes_and_enforce_caps() {
        let depth = 40usize;
        let mut nested = String::new();
        for _ in 0..depth {
            nested.push_str("<div>");
        }
        nested.push_str("<span class=\"leaf\">ok</span>");
        for _ in 0..depth {
            nested.push_str("</div>");
        }

        // 16 chained `div` steps on 40 nested divs used to blow up combinatorially (C(40, 16) > 6e10);
        // with per-step NodeId deduplication it runs in O(K * depth) and yields unique leaf descendants.
        let rule_16 = vec!["div"; MAX_SELECTOR_CHAIN_SEGMENTS].join("@");
        let matched = select_list_bounded(&nested, &rule_16, || false).expect("bounded 16 steps");
        assert_eq!(matched.len(), depth - MAX_SELECTOR_CHAIN_SEGMENTS + 1);
        let rule_15 = vec!["div"; MAX_SELECTOR_CHAIN_SEGMENTS - 1].join("@");
        assert_eq!(
            select_text_bounded(&nested, &format!("{rule_15}@.leaf@text"), "", || false).unwrap(),
            "ok"
        );

        // Exceeding MAX_SELECTOR_CHAIN_SEGMENTS is rejected cleanly.
        let rule_over = vec!["div"; MAX_SELECTOR_CHAIN_SEGMENTS + 1].join("@");
        assert!(select_list_bounded(&nested, &rule_over, || false).is_err());

        // Abort callback stops execution immediately.
        assert!(select_list_bounded(&nested, "div", || true).is_err());
    }
}
