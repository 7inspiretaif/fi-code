use crate::error::{AppError, AppResult};
use regex::Regex;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

fn build_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub async fn tool_web_search(args: &Value) -> AppResult<Value> {
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Validation("web_search requires non-empty 'query'".into()))?;

    let max_results = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(6)
        .clamp(1, 10) as usize;

    let client = build_client();

    // Primary: DuckDuckGo HTML search
    let ddg_res = client
        .post("https://html.duckduckgo.com/html/")
        .form(&[("q", query), ("kl", "wt-wt")])
        .send()
        .await;

    let mut results = Vec::new();
    let mut source = "duckduckgo";

    if let Ok(resp) = ddg_res {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                results = parse_ddg_html(&html, max_results);
            }
        }
    }

    // Fallback: Wikipedia / DuckDuckGo Instant Answer if HTML returned nothing
    if results.is_empty() {
        source = "duckduckgo_instant";
        let encoded = url_encode(query);
        if let Ok(resp) = client
            .get(format!(
                "https://api.duckduckgo.com/?q={encoded}&format=json&no_html=1&skip_disambig=1"
            ))
            .send()
            .await
        {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(abs) = val.get("AbstractText").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    results.push(json!({
                        "title": val.get("Heading").and_then(|v| v.as_str()).unwrap_or(query),
                        "url": val.get("AbstractURL").and_then(|v| v.as_str()).unwrap_or(""),
                        "snippet": abs
                    }));
                }
                if let Some(topics) = val.get("RelatedTopics").and_then(|v| v.as_array()) {
                    for t in topics {
                        if results.len() >= max_results {
                            break;
                        }
                        if let (Some(txt), Some(url)) = (
                            t.get("Text").and_then(|v| v.as_str()),
                            t.get("FirstURL").and_then(|v| v.as_str()),
                        ) {
                            results.push(json!({
                                "title": txt.split(" - ").next().unwrap_or(txt),
                                "url": url,
                                "snippet": txt
                            }));
                        }
                    }
                }
            }
        }
    }

    Ok(json!({
        "query": query,
        "source": source,
        "count": results.len(),
        "results": results
    }))
}

pub async fn tool_fetch_webpage(args: &Value) -> AppResult<Value> {
    let raw_url = args
        .get("url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Validation("fetch_webpage requires 'url'".into()))?;

    validate_fetch_url(raw_url)?;

    let start_offset = args
        .get("start_offset")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let max_chars = args
        .get("max_chars")
        .and_then(|v| v.as_u64())
        .unwrap_or(14_000)
        .clamp(500, 30_000) as usize;

    let client = build_client();
    let resp = client
        .get(raw_url)
        .send()
        .await
        .map_err(|e| AppError::Other(format!("Failed to fetch '{raw_url}': {e}")))?;

    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/html")
        .to_lowercase();

    let bytes = resp.bytes().await?;
    let capped = if bytes.len() > 2 * 1024 * 1024 {
        &bytes[..2 * 1024 * 1024]
    } else {
        &bytes[..]
    };
    let body = String::from_utf8_lossy(capped).to_string();

    let (title, readable, links) = if content_type.contains("html") || body.trim_start().starts_with('<') {
        extract_readable_html(&body)
    } else {
        (String::new(), body, vec![])
    };

    let total_chars = readable.chars().count();
    let slice: String = readable
        .chars()
        .skip(start_offset)
        .take(max_chars)
        .collect();
    let truncated = start_offset + slice.chars().count() < total_chars;

    Ok(json!({
        "url": final_url,
        "status": status,
        "content_type": content_type,
        "title": title,
        "total_chars": total_chars,
        "start_offset": start_offset,
        "truncated": truncated,
        "content": slice,
        "links": links
    }))
}

pub fn validate_fetch_url(url: &str) -> AppResult<()> {
    let parsed = reqwest::Url::parse(url)
        .map_err(|e| AppError::Validation(format!("Invalid URL '{url}': {e}")))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::Security(format!(
                "Unsupported URL scheme '{other}'. Only http and https are allowed."
            )));
        }
    }
    if let Some(host) = parsed.host_str() {
        let lower = host.to_lowercase();
        if lower == "169.254.169.254" || lower == "metadata.google.internal" {
            return Err(AppError::Security(
                "Access to cloud metadata endpoints is blocked.".to_string(),
            ));
        }
    }
    Ok(())
}

pub fn parse_ddg_html(html: &str, max_results: usize) -> Vec<Value> {
    let block_re = Regex::new(r#"(?s)<div[^>]*class="[^"]*result[^"]*"[^>]*>(.*?)</div>\s*</div>"#).unwrap();
    let title_re = Regex::new(r#"(?s)<a[^>]*class="[^"]*result__a[^"]*"[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#).unwrap();
    let snip_re = Regex::new(r#"(?s)<a[^>]*class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</a>|<div[^>]*class="[^"]*result__snippet[^"]*"[^>]*>(.*?)</div>"#).unwrap();
    let tag_re = Regex::new(r#"(?s)<[^>]+>"#).unwrap();

    let mut out = Vec::new();
    for cap in block_re.captures_iter(html) {
        if out.len() >= max_results {
            break;
        }
        let block = &cap[1];
        let Some(t_cap) = title_re.captures(block) else {
            continue;
        };
        let raw_href = decode_html_entities(t_cap[1].trim());
        let url = unwrap_ddg_redirect(&raw_href);
        let title = collapse_ws(&decode_html_entities(&tag_re.replace_all(&t_cap[2], "")));
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let snippet = snip_re
            .captures(block)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .map(|m| collapse_ws(&decode_html_entities(&tag_re.replace_all(m.as_str(), ""))))
            .unwrap_or_default();

        out.push(json!({
            "title": title,
            "url": url,
            "snippet": snippet
        }));
    }

    // Simpler fallback regex directly matching result__a links if outer div structure differs
    if out.is_empty() {
        for t_cap in title_re.captures_iter(html) {
            if out.len() >= max_results {
                break;
            }
            let url = unwrap_ddg_redirect(&decode_html_entities(t_cap[1].trim()));
            let title = collapse_ws(&decode_html_entities(&tag_re.replace_all(&t_cap[2], "")));
            if !title.is_empty() && url.starts_with("http") {
                out.push(json!({
                    "title": title,
                    "url": url,
                    "snippet": ""
                }));
            }
        }
    }

    out
}

fn unwrap_ddg_redirect(href: &str) -> String {
    if let Some(idx) = href.find("uddg=") {
        let rest = &href[idx + 5..];
        let encoded = rest.split('&').next().unwrap_or(rest);
        return percent_decode(encoded);
    }
    if href.starts_with("//") {
        return format!("https:{href}");
    }
    href.to_string()
}

pub fn extract_readable_html(html: &str) -> (String, String, Vec<Value>) {
    let title_re = Regex::new(r#"(?is)<title[^>]*>(.*?)</title>"#).unwrap();
    let strip_blocks_re = Regex::new(
        r#"(?is)<script[^>]*>.*?</script>|<style[^>]*>.*?</style>|<noscript[^>]*>.*?</noscript>|<svg[^>]*>.*?</svg>|<head[^>]*>.*?</head>"#,
    )
    .unwrap();
    let block_break_re =
        Regex::new(r#"(?is)</?(?:p|div|section|article|li|tr|h[1-6]|br|pre|blockquote)[^>]*>"#)
            .unwrap();
    let link_re = Regex::new(r#"(?is)<a[^>]*href="(https?://[^"]+)"[^>]*>(.*?)</a>"#).unwrap();
    let tag_re = Regex::new(r#"(?s)<[^>]+>"#).unwrap();

    let title = title_re
        .captures(html)
        .map(|c| collapse_ws(&decode_html_entities(&tag_re.replace_all(&c[1], ""))))
        .unwrap_or_default();

    let mut links = Vec::new();
    for c in link_re.captures_iter(html) {
        let url = decode_html_entities(c[1].trim());
        let label = collapse_ws(&decode_html_entities(&tag_re.replace_all(&c[2], "")));
        if !label.is_empty() && !links.iter().any(|l: &Value| l["url"] == url) {
            links.push(json!({ "text": label, "url": url }));
            if links.len() >= 15 {
                break;
            }
        }
    }

    let cleaned = strip_blocks_re.replace_all(html, "");
    let with_breaks = block_break_re.replace_all(&cleaned, "\n");
    let plain = tag_re.replace_all(&with_breaks, "");
    let decoded = decode_html_entities(&plain);

    let mut lines = Vec::new();
    let mut prev_empty = false;
    for raw_line in decoded.lines() {
        let line = raw_line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            if !prev_empty {
                lines.push(String::new());
                prev_empty = true;
            }
        } else {
            lines.push(line);
            prev_empty = false;
        }
    }

    (title, lines.join("\n").trim().to_string(), links)
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(hex) = std::str::from_utf8(&raw[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if raw[i] == b'+' {
            bytes.push(b' ');
            i += 1;
            continue;
        }
        bytes.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}
