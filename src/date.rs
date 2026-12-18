//! Local date helpers (YYYY-MM-DD).

use time::{Date, Month, OffsetDateTime};

/// Today's local date as `YYYY-MM-DD`.
pub fn today() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let (year, month, day) = now.date().to_calendar_date();
    format!("{year:04}-{:02}-{day:02}", month as u8)
}

/// Parse and validate a `YYYY-MM-DD` date string.
pub fn parse_ymd(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b[..4].iter().all(u8::is_ascii_digit)
        || !b[5..7].iter().all(u8::is_ascii_digit)
        || !b[8..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let year: i32 = s[..4].parse().ok()?;
    let month: u8 = s[5..7].parse().ok()?;
    let day: u8 = s[8..].parse().ok()?;
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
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
    let epoch = Date::from_calendar_date(1970, Month::January, 1).ok()?;
    let days = d.to_julian_day() - epoch.to_julian_day();
    if days < 0 {
        None
    } else {
        u32::try_from(days).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_rotates_dates() {
        assert!(parse_ymd("2026-12-18").is_some());
        assert!(parse_ymd("2026-02-30").is_none());
        assert!(parse_ymd("2026/12/18").is_none());
        assert!(parse_ymd("26-12-18").is_none());
        assert_eq!(resolve_date(Some("today")).unwrap().len(), 10);
        assert!(resolve_date(Some("nope")).is_err());
        assert_eq!(day_index("1970-01-01"), Some(0));
        assert_eq!(day_index("1970-01-02"), Some(1));
        assert_eq!(day_index("1969-12-31"), None);
    }
}
