//! Human-readable relative and UTC timestamp formatting for commits and recent repositories.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current wall-clock Unix timestamp in seconds.
pub fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Current wall-clock Unix timestamp in milliseconds.
pub fn now_unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Format a Unix timestamp in seconds as a concise relative age (e.g. `2m ago`, `3d ago`, `2025-04-12`).
pub fn format_relative_seconds(timestamp_secs: i64, now_secs: i64) -> String {
    let delta = now_secs.saturating_sub(timestamp_secs);
    if delta < 60 {
        return "just now".to_string();
    }
    let mins = delta / 60;
    if mins < 60 {
        return format!("{mins}m ago");
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    if days < 30 {
        return format!("{days}d ago");
    }
    format_utc_date(timestamp_secs)
}

/// Format a Unix timestamp in milliseconds as a concise relative age.
pub fn format_relative_millis(timestamp_ms: i64, now_ms: i64) -> String {
    format_relative_seconds(timestamp_ms / 1_000, now_ms / 1_000)
}

/// Format a Unix timestamp in seconds as `YYYY-MM-DD HH:MM UTC`.
pub fn format_utc_datetime(timestamp_secs: i64) -> String {
    let days = timestamp_secs.div_euclid(86_400);
    let secs_of_day = timestamp_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

/// Alias used by the Commit Details Inspector for full UTC commit timestamps.
pub fn format_utc_timestamp(timestamp_secs: i64) -> String {
    format_utc_datetime(timestamp_secs)
}

/// Format a Unix timestamp in seconds as `YYYY-MM-DD`.
pub fn format_utc_date(timestamp_secs: i64) -> String {
    let days = timestamp_secs.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_relative_and_utc_dates() {
        let now = 1_744_502_400; // 2025-04-13 00:00:00 UTC
        assert_eq!(format_relative_seconds(now - 10, now), "just now");
        assert_eq!(format_relative_seconds(now - 59, now), "just now");
        assert_eq!(format_relative_seconds(now - 180, now), "3m ago");
        assert_eq!(format_relative_seconds(now - 7_200, now), "2h ago");
        assert_eq!(format_relative_seconds(now - 172_800, now), "2d ago");
        assert_eq!(format_utc_date(now), "2025-04-13");
        assert_eq!(format_utc_timestamp(now), "2025-04-13 00:00 UTC");
    }
}
