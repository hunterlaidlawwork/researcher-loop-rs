//! Local date helpers (YYYY-MM-DD).

use chrono::{Local, NaiveDate};

/// Today's local date as `YYYY-MM-DD`.
pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// Validate a `YYYY-MM-DD` date string.
pub fn parse_ymd(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Validate or resolve "today".
pub fn resolve_date(arg: Option<&str>) -> Result<String, String> {
    match arg {
        None => Ok(today()),
        Some("today") => Ok(today()),
        Some(d) => {
            if parse_ymd(d).is_some() {
                Ok(d.to_string())
            } else {
                Err(format!("invalid date {d:?}: expected YYYY-MM-DD"))
            }
        }
    }
}

/// Zero-based day index (days since 1970-01-01), used for deterministic topic rotation.
pub fn day_index(ymd: &str) -> Option<u32> {
    let d = parse_ymd(ymd)?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)?;
    let days = d.signed_duration_since(epoch).num_days();
    if days < 0 {
        None
    } else {
        u32::try_from(days).ok()
    }
}
