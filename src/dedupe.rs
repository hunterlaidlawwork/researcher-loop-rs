//! URL/DOI canonicalisation, hashing and global dedupe.

use sha2::{Digest, Sha256};
use std::collections::HashSet;

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Lowercase host, drop fragment and tracking query params, drop trailing slash.
pub fn canonical_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(mut u) = url::Url::parse(trimmed) else {
        return trimmed.trim_end_matches('/').to_string();
    };
    u.set_fragment(None);
    if let Some(host) = u.host_str().map(str::to_lowercase) {
        let _ = u.set_host(Some(&host));
    }
    let filtered: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| !(k.starts_with("utm_") || k == "ref" || k == "fbclid" || k == "gclid"))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    if filtered.is_empty() {
        u.set_query(None);
    } else {
        let q: String = filtered.iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("&");
        u.set_query(Some(&q));
    }
    let path = u.path().trim_end_matches('/').to_string();
    u.set_path(if path.is_empty() { "/" } else { &path });
    let mut s = u.to_string();
    while s.ends_with('/') {
        s.pop();
    }
    s
}

/// Normalise a DOI: trim, lowercase, strip `https://doi.org/` prefix.
pub fn normalize_doi(raw: &str) -> String {
    let s = raw.trim().to_lowercase();
    let s = s
        .strip_prefix("https://doi.org/")
        .or_else(|| s.strip_prefix("http://doi.org/"))
        .or_else(|| s.strip_prefix("doi:"))
        .unwrap_or(&s);
    s.trim().trim_end_matches('.').to_string()
}

/// Dedupe key: `doi:<doi>` when a DOI exists, else `url:<canonical url>`, else `title:<lower>`.
pub fn dedupe_key(doi: Option<&str>, url: &str, title: &str) -> String {
    if let Some(d) = doi.map(normalize_doi).filter(|d| !d.is_empty()) {
        return format!("doi:{d}");
    }
    let c = canonical_url(url);
    if !c.is_empty() {
        return format!("url:{c}");
    }
    format!("title:{}", title.trim().to_lowercase())
}

/// Stable short id from a dedupe key.
pub fn short_id(key: &str) -> String {
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    hex(&h.finalize())[..12].to_string()
}

/// Fill `dedupe_key` and `id` on an item if missing.
pub fn stamp(item: &mut crate::models::Item) {
    if item.dedupe_key.is_empty() {
        item.dedupe_key = dedupe_key(item.doi.as_deref(), &item.url, &item.title);
    }
    if item.id.is_empty() {
        item.id = short_id(&item.dedupe_key);
    }
}

/// Track seen dedupe keys.
#[derive(Default)]
pub struct Dedupe {
    seen: HashSet<String>,
}

impl Dedupe {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert an existing key (e.g. from a dataset already on disk).
    pub fn remember(&mut self, key: &str) {
        self.seen.insert(key.to_string());
    }

    /// Returns true when the key is new and records it.
    pub fn admit(&mut self, key: &str) -> bool {
        self.seen.insert(key.to_string())
    }

    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doi_wins_over_url_and_case() {
        let a = dedupe_key(Some("https://doi.org/10.1000/ABC"), "https://x.org/1", "T");
        let b = dedupe_key(Some("doi:10.1000/abc"), "https://y.org/2", "Other");
        assert_eq!(a, "doi:10.1000/abc");
        assert_eq!(a, b);
        assert_eq!(short_id(&a), short_id(&b));
        assert_eq!(short_id(&a).len(), 12);
    }

    #[test]
    fn url_canonical_strips_tracking_and_slash() {
        let u = canonical_url("HTTPS://Example.org/Paper/?utm_source=x&id=2#frag");
        assert_eq!(u, "https://example.org/Paper?id=2");
        assert_eq!(dedupe_key(None, "https://example.org/Paper?id=2", "t"), "url:https://example.org/Paper?id=2");
    }

    #[test]
    fn dedupe_admits_once() {
        let mut d = Dedupe::new();
        assert!(d.admit("k1"));
        assert!(!d.admit("k1"));
        assert!(d.admit("k2"));
        assert_eq!(d.len(), 2);
    }
}
