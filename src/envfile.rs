//! Read `KEY=value` lines from `.env` files without ever printing values.

use std::path::{Path, PathBuf};

/// Parse a single `.env` line into `(key, value)`.
pub fn parse_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let body = t.strip_prefix("export ").map(str::trim_start).unwrap_or(t);
    let (k, v) = body.split_once('=')?;
    let k = k.trim();
    if k.is_empty() {
        return None;
    }
    let v = v.trim().trim_matches('"').trim_matches('\'').trim();
    Some((k, v))
}

/// Look up one key in a file, returning the value without logging anything else.
pub fn lookup_in_file(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some((k, v)) = parse_line(line) {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Candidate env files: process env first, then the shared `.env`, the default profile and the
/// requested profile.
pub fn candidate_files(hermes_home: &Path, profile: &str) -> Vec<PathBuf> {
    let mut out = vec![
        hermes_home.join(".env"),
        hermes_home.join("profiles").join("default").join(".env"),
        hermes_home.join("profiles").join(profile).join(".env"),
    ];
    out.dedup();
    out
}

/// Resolve a key from the environment or Hermes env files.
pub fn resolve_key(key: &str, hermes_home: &Path, profile: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    for p in candidate_files(hermes_home, profile) {
        if let Some(v) = lookup_in_file(&p, key) {
            return Some(v);
        }
    }
    None
}

/// Default Hermes home: `$HERMES_HOME` or `~/.hermes`.
pub fn default_hermes_home() -> PathBuf {
    if let Ok(h) = std::env::var("HERMES_HOME") {
        if !h.trim().is_empty() {
            return PathBuf::from(h);
        }
    }
    home_dir().join(".hermes")
}

/// Home directory from `$HOME`.
pub fn home_dir() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_export_and_quotes() {
        assert_eq!(parse_line("export FOO='bar'"), Some(("FOO", "bar")));
        assert_eq!(parse_line("  # comment"), None);
        assert_eq!(parse_line("A=b=c"), Some(("A", "b=c")));
        assert_eq!(parse_line(""), None);
    }

    #[test]
    fn lookup_reads_value_only() {
        let dir = std::env::temp_dir().join(format!("rw-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(".env");
        std::fs::write(&f, "# KEY=nope\nOTHER=1\nOPENROUTER_API_KEY=\"sk-or-test\"\n").unwrap();
        assert_eq!(lookup_in_file(&f, "OPENROUTER_API_KEY").as_deref(), Some("sk-or-test"));
        assert_eq!(lookup_in_file(&f, "KEY"), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
