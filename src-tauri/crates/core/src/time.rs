//! 시각. 이 PC의 시간대를 쓴다.

use jiff::{Timestamp, Zoned, tz::TimeZone};

/// 지금 시각. `format`은 "%Y-%m-%d %H:%M"처럼 적는다.
pub fn now(format: &str) -> String {
    Zoned::now().strftime(format).to_string()
}

/// "2026-12-24T17:39:23+09:00" (RFC 3339)
pub fn now_rfc3339() -> String {
    now("%Y-%m-%dT%H:%M:%S%:z")
}

/// RFC 3339로 적은 시각을 읽는다.
pub fn parse(time: &str) -> Option<Timestamp> {
    time.parse().ok()
}

/// 이 PC의 시간대로 바꾼다. 읽을 수 없으면 그대로 둔다.
pub fn local(time: &str, format: &str) -> String {
    parse(time).map_or_else(|| time.into(), |t| t.to_zoned(TimeZone::system()).strftime(format).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 프로필에 남는 모양이라 바뀌면 안 된다.
    #[test]
    fn writes_seconds_and_a_numeric_offset() {
        let seoul = parse("2026-12-24T17:39:23+09:00").unwrap().to_zoned(TimeZone::fixed(jiff::tz::offset(9)));
        assert_eq!(seoul.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(), "2026-12-24T17:39:23+09:00");
        let utc = seoul.with_time_zone(TimeZone::UTC);
        assert_eq!(utc.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(), "2026-12-24T08:39:23+00:00");
        let now = now_rfc3339();
        assert_eq!(now.len(), 25, "{now}");
        assert!(parse(&now).is_some());
    }

    /// `jiff`의 `tzdb-zoneinfo` 기능이 빠지면 시간대를 찾지 못해 모두 UTC로 적힌다.
    #[test]
    fn knows_the_time_zones_of_this_pc() {
        assert!(TimeZone::get("Asia/Seoul").is_ok());
    }

    #[test]
    fn reads_only_full_times() {
        for time in ["", "어제", "2026-12-24", "2026-12-24T17:39:23", "2026-13-24T17:39:23+09:00"] {
            assert_eq!(parse(time), None, "{time}");
        }
        assert_eq!(local("어제", "%H:%M"), "어제");
        assert!(parse("2026-12-24T17:39:23+09:00") > parse("2026-12-24T08:39:22Z"));
    }
}
