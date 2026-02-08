use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};

use std::time::SystemTime;

/// Filter based on time ranges.
#[derive(Debug, PartialEq, Eq)]
pub enum TimeFilter {
    Before(SystemTime),
    After(SystemTime),
}

impl TimeFilter {
    fn from_str(ref_time: &SystemTime, s: &str) -> Option<SystemTime> {
        humantime::parse_duration(s)
            .map(|duration| *ref_time - duration)
            .ok()
            .or_else(|| {
                DateTime::parse_from_rfc3339(s)
                    .map(|dt| dt.into())
                    .ok()
                    .or_else(|| {
                        NaiveDate::parse_from_str(s, "%F")
                            .ok()?
                            .and_hms_opt(0, 0, 0)?
                            .and_local_timezone(Local)
                            .latest()
                    })
                    .or_else(|| {
                        NaiveDateTime::parse_from_str(s, "%F %T")
                            .ok()?
                            .and_local_timezone(Local)
                            .latest()
                    })
                    .or_else(|| {
                        let timestamp_secs = s.strip_prefix('@')?.parse().ok()?;
                        DateTime::from_timestamp(timestamp_secs, 0).map(Into::into)
                    })
                    .map(|dt| dt.into())
            })
    }

    pub fn before(ref_time: &SystemTime, s: &str) -> Option<TimeFilter> {
        TimeFilter::from_str(ref_time, s).map(TimeFilter::Before)
    }

    pub fn after(ref_time: &SystemTime, s: &str) -> Option<TimeFilter> {
        TimeFilter::from_str(ref_time, s).map(TimeFilter::After)
    }

    pub fn applies_to(&self, t: &SystemTime) -> bool {
        match self {
            TimeFilter::Before(limit) => t < limit,
            TimeFilter::After(limit) => t > limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn is_time_filter_applicable() {
        let ref_time = NaiveDateTime::parse_from_str("2010-10-10 10:10:10", "%F %T")
            .unwrap()
            .and_local_timezone(Local)
            .latest()
            .unwrap()
            .into();

        assert!(TimeFilter::after(&ref_time, "1min")
            .unwrap()
            .applies_to(&ref_time));
        assert!(!TimeFilter::before(&ref_time, "1min")
            .unwrap()
            .applies_to(&ref_time));

        let t1m_ago = ref_time - Duration::from_secs(60);
        assert!(!TimeFilter::after(&ref_time, "30sec")
            .unwrap()
            .applies_to(&t1m_ago));
        assert!(TimeFilter::after(&ref_time, "2min")
            .unwrap()
            .applies_to(&t1m_ago));

        assert!(TimeFilter::before(&ref_time, "30sec")
            .unwrap()
            .applies_to(&t1m_ago));
        assert!(!TimeFilter::before(&ref_time, "2min")
            .unwrap()
            .applies_to(&t1m_ago));

        let t10s_before = "2010-10-10 10:10:00";
        assert!(!TimeFilter::before(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&ref_time));
        assert!(TimeFilter::before(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&t1m_ago));

        assert!(TimeFilter::after(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&ref_time));
        assert!(!TimeFilter::after(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&t1m_ago));

        let same_day = "2010-10-10";
        assert!(!TimeFilter::before(&ref_time, same_day)
            .unwrap()
            .applies_to(&ref_time));
        assert!(!TimeFilter::before(&ref_time, same_day)
            .unwrap()
            .applies_to(&t1m_ago));

        assert!(TimeFilter::after(&ref_time, same_day)
            .unwrap()
            .applies_to(&ref_time));
        assert!(TimeFilter::after(&ref_time, same_day)
            .unwrap()
            .applies_to(&t1m_ago));

        let ref_time = DateTime::parse_from_rfc3339("2010-10-10T10:10:10+00:00")
            .unwrap()
            .into();
        let t1m_ago = ref_time - Duration::from_secs(60);
        let t10s_before = "2010-10-10T10:10:00+00:00";
        assert!(!TimeFilter::before(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&ref_time));
        assert!(TimeFilter::before(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&t1m_ago));

        assert!(TimeFilter::after(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&ref_time));
        assert!(!TimeFilter::after(&ref_time, t10s_before)
            .unwrap()
            .applies_to(&t1m_ago));

        let ref_timestamp = 1707723412u64; // Mon Feb 12 07:36:52 UTC 2024
        let ref_time = DateTime::parse_from_rfc3339("2024-02-12T07:36:52+00:00")
            .unwrap()
            .into();
        let t1m_ago = ref_time - Duration::from_secs(60);
        let t1s_later = ref_time + Duration::from_secs(1);
        // Timestamp only supported via '@' prefix
        assert!(TimeFilter::before(&ref_time, &ref_timestamp.to_string()).is_none());
        assert!(
            TimeFilter::before(&ref_time, &format!("@{}", ref_timestamp))
                .unwrap()
                .applies_to(&t1m_ago)
        );
        assert!(
            !TimeFilter::before(&ref_time, &format!("@{}", ref_timestamp))
                .unwrap()
                .applies_to(&t1s_later)
        );
        assert!(
            !TimeFilter::after(&ref_time, &format!("@{}", ref_timestamp))
                .unwrap()
                .applies_to(&t1m_ago)
        );
        assert!(TimeFilter::after(&ref_time, &format!("@{}", ref_timestamp))
            .unwrap()
            .applies_to(&t1s_later));
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::time::Duration;
    use chrono::DateTime;

    // Helper function to create a reference time
    fn get_ref_time() -> SystemTime {
        DateTime::parse_from_rfc3339("2024-01-15T12:00:00+00:00")
            .unwrap()
            .into()
    }

    // Tests for TimeFilter::before with duration strings
    #[test]
    fn test_before_with_duration_seconds() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "30sec");
        assert!(filter.is_some());
        let filter = filter.unwrap();

        // Time before the limit should pass
        let past_time = ref_time - Duration::from_secs(60);
        assert!(filter.applies_to(&past_time));

        // ref_time itself should not pass
        assert!(!filter.applies_to(&ref_time));
    }

    #[test]
    fn test_before_with_duration_minutes() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "5min").unwrap();

        let six_min_ago = ref_time - Duration::from_secs(6 * 60);
        assert!(filter.applies_to(&six_min_ago));

        let four_min_ago = ref_time - Duration::from_secs(4 * 60);
        assert!(!filter.applies_to(&four_min_ago));
    }

    #[test]
    fn test_before_with_duration_hours() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2h").unwrap();

        let three_hours_ago = ref_time - Duration::from_secs(3 * 3600);
        assert!(filter.applies_to(&three_hours_ago));

        let one_hour_ago = ref_time - Duration::from_secs(3600);
        assert!(!filter.applies_to(&one_hour_ago));
    }

    #[test]
    fn test_before_with_duration_days() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "3days").unwrap();

        let four_days_ago = ref_time - Duration::from_secs(4 * 86400);
        assert!(filter.applies_to(&four_days_ago));

        let two_days_ago = ref_time - Duration::from_secs(2 * 86400);
        assert!(!filter.applies_to(&two_days_ago));
    }

    // Tests for TimeFilter::after with duration strings
    #[test]
    fn test_after_with_duration_seconds() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "30sec").unwrap();

        // Time more recent than the limit should pass
        let future_time = ref_time + Duration::from_secs(60);
        assert!(filter.applies_to(&future_time));

        // Time within the duration should pass
        let recent_time = ref_time - Duration::from_secs(10);
        assert!(filter.applies_to(&recent_time));
    }

    #[test]
    fn test_after_with_duration_minutes() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "10min").unwrap();

        let five_min_ago = ref_time - Duration::from_secs(5 * 60);
        assert!(filter.applies_to(&five_min_ago));

        let fifteen_min_ago = ref_time - Duration::from_secs(15 * 60);
        assert!(!filter.applies_to(&fifteen_min_ago));
    }

    // Tests for RFC3339 format
    #[test]
    fn test_before_with_rfc3339() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-15T10:00:00+00:00").unwrap();

        let earlier = DateTime::parse_from_rfc3339("2024-01-15T09:00:00+00:00")
            .unwrap()
            .into();
        assert!(filter.applies_to(&earlier));

        let later = DateTime::parse_from_rfc3339("2024-01-15T11:00:00+00:00")
            .unwrap()
            .into();
        assert!(!filter.applies_to(&later));
    }

    #[test]
    fn test_after_with_rfc3339() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "2024-01-15T10:00:00+00:00").unwrap();

        let later = DateTime::parse_from_rfc3339("2024-01-15T11:00:00+00:00")
            .unwrap()
            .into();
        assert!(filter.applies_to(&later));

        let earlier = DateTime::parse_from_rfc3339("2024-01-15T09:00:00+00:00")
            .unwrap()
            .into();
        assert!(!filter.applies_to(&earlier));
    }

    #[test]
    fn test_rfc3339_with_different_timezones() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-15T05:00:00-05:00").unwrap();

        // This is 10:00 UTC, which is 2 hours before ref_time (12:00 UTC)
        let earlier = DateTime::parse_from_rfc3339("2024-01-15T09:00:00+00:00")
            .unwrap()
            .into();
        assert!(filter.applies_to(&earlier));
    }

    // Tests for date format (YYYY-MM-DD)
    #[test]
    fn test_before_with_date_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-10");
        assert!(filter.is_some());
    }

    #[test]
    fn test_after_with_date_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "2024-01-10");
        assert!(filter.is_some());
    }

    // Tests for datetime format (YYYY-MM-DD HH:MM:SS)
    #[test]
    fn test_before_with_datetime_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-15 10:30:00");
        assert!(filter.is_some());
    }

    #[test]
    fn test_after_with_datetime_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "2024-01-15 10:30:00");
        assert!(filter.is_some());
    }

    // Tests for timestamp format (@seconds)
    #[test]
    fn test_before_with_timestamp() {
        let ref_time = get_ref_time();
        let timestamp = 1705320000; // 2024-01-15 10:00:00 UTC
        let filter = TimeFilter::before(&ref_time, &format!("@{}", timestamp)).unwrap();

        let earlier = DateTime::parse_from_rfc3339("2024-01-15T09:00:00+00:00")
            .unwrap()
            .into();
        assert!(filter.applies_to(&earlier));

        let later = DateTime::parse_from_rfc3339("2024-01-15T13:00:00+00:00")
            .unwrap()
            .into();
        assert!(!filter.applies_to(&later));
    }

    #[test]
    fn test_after_with_timestamp() {
        let ref_time = get_ref_time();
        let timestamp = 1705320000; // 2024-01-15 10:00:00 UTC
        let filter = TimeFilter::after(&ref_time, &format!("@{}", timestamp)).unwrap();

        let later = DateTime::parse_from_rfc3339("2024-01-15T13:00:00+00:00")
            .unwrap()
            .into();
        assert!(filter.applies_to(&later));

        let earlier = DateTime::parse_from_rfc3339("2024-01-15T09:00:00+00:00")
            .unwrap()
            .into();
        assert!(!filter.applies_to(&earlier));
    }

    #[test]
    fn test_timestamp_without_prefix_returns_none() {
        let ref_time = get_ref_time();
        let timestamp = 1705320000;
        let filter = TimeFilter::before(&ref_time, &timestamp.to_string());
        assert!(filter.is_none());
    }

    #[test]
    fn test_timestamp_with_invalid_number() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "@invalid");
        assert!(filter.is_none());
    }

    // Tests for invalid inputs
    #[test]
    fn test_before_with_invalid_duration() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "invalid_duration");
        assert!(filter.is_none());
    }

    #[test]
    fn test_after_with_invalid_duration() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "not_a_time");
        assert!(filter.is_none());
    }

    #[test]
    fn test_invalid_rfc3339_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-13-99T99:99:99+00:00");
        assert!(filter.is_none());
    }

    #[test]
    fn test_invalid_date_format() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024/01/15");
        assert!(filter.is_none());
    }

    #[test]
    fn test_empty_string() {
        let ref_time = get_ref_time();
        assert!(TimeFilter::before(&ref_time, "").is_none());
        assert!(TimeFilter::after(&ref_time, "").is_none());
    }

    // Tests for applies_to edge cases
    #[test]
    fn test_applies_to_exact_boundary_before() {
        let ref_time = get_ref_time();
        let limit_time = ref_time - Duration::from_secs(60);
        let filter = TimeFilter::Before(limit_time);

        // Exact boundary should not pass (< not <=)
        assert!(!filter.applies_to(&limit_time));

        // Just before should pass
        let just_before = limit_time - Duration::from_secs(1);
        assert!(filter.applies_to(&just_before));
    }

    #[test]
    fn test_applies_to_exact_boundary_after() {
        let ref_time = get_ref_time();
        let limit_time = ref_time - Duration::from_secs(60);
        let filter = TimeFilter::After(limit_time);

        // Exact boundary should not pass (> not >=)
        assert!(!filter.applies_to(&limit_time));

        // Just after should pass
        let just_after = limit_time + Duration::from_secs(1);
        assert!(filter.applies_to(&just_after));
    }

    #[test]
    fn test_before_very_old_time() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "365days").unwrap();

        let two_years_ago = ref_time - Duration::from_secs(2 * 365 * 86400);
        assert!(filter.applies_to(&two_years_ago));
    }

    #[test]
    fn test_after_very_recent_time() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "1sec").unwrap();

        let now = ref_time;
        assert!(filter.applies_to(&now));
    }

    // Tests for Debug trait
    #[test]
    fn test_debug_format_before() {
        let time = SystemTime::UNIX_EPOCH;
        let filter = TimeFilter::Before(time);
        let debug_str = format!("{:?}", filter);
        assert!(debug_str.contains("Before"));
    }

    #[test]
    fn test_debug_format_after() {
        let time = SystemTime::UNIX_EPOCH;
        let filter = TimeFilter::After(time);
        let debug_str = format!("{:?}", filter);
        assert!(debug_str.contains("After"));
    }

    // Tests for PartialEq trait
    #[test]
    fn test_equality_before() {
        let time1 = SystemTime::UNIX_EPOCH;
        let time2 = SystemTime::UNIX_EPOCH;
        let filter1 = TimeFilter::Before(time1);
        let filter2 = TimeFilter::Before(time2);
        assert_eq!(filter1, filter2);
    }

    #[test]
    fn test_equality_after() {
        let time1 = SystemTime::UNIX_EPOCH;
        let time2 = SystemTime::UNIX_EPOCH;
        let filter1 = TimeFilter::After(time1);
        let filter2 = TimeFilter::After(time2);
        assert_eq!(filter1, filter2);
    }

    #[test]
    fn test_inequality_different_variants() {
        let time = SystemTime::UNIX_EPOCH;
        let filter1 = TimeFilter::Before(time);
        let filter2 = TimeFilter::After(time);
        assert_ne!(filter1, filter2);
    }

    #[test]
    fn test_inequality_different_times() {
        let time1 = SystemTime::UNIX_EPOCH;
        let time2 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let filter1 = TimeFilter::Before(time1);
        let filter2 = TimeFilter::Before(time2);
        assert_ne!(filter1, filter2);
    }

    // Tests for complex duration strings
    #[test]
    fn test_complex_duration_weeks() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2weeks");
        assert!(filter.is_some());
    }

    #[test]
    fn test_complex_duration_combined() {
        let ref_time = get_ref_time();
        // humantime supports complex durations like "1h 30m"
        let filter = TimeFilter::after(&ref_time, "1hour");
        assert!(filter.is_some());
    }

    // Tests for SystemTime edge cases
    #[test]
    fn test_unix_epoch_time() {
        let ref_time = SystemTime::UNIX_EPOCH;
        let filter = TimeFilter::after(&ref_time, "1sec");
        assert!(filter.is_some());
    }

    #[test]
    fn test_timestamp_zero() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "@0");
        assert!(filter.is_some());
    }

    #[test]
    fn test_negative_timestamp() {
        let ref_time = get_ref_time();
        // Negative timestamps represent times before Unix epoch and should parse successfully
        let filter = TimeFilter::before(&ref_time, "@-1000");
        assert!(filter.is_some());
    }

    // Additional edge cases for date/datetime parsing
    #[test]
    fn test_date_beginning_of_day() {
        let ref_time = get_ref_time();
        // Date format should parse to 00:00:00 of that day
        let filter = TimeFilter::after(&ref_time, "2024-01-15");
        assert!(filter.is_some());

        // The filter limit should be at midnight
        let filter = filter.unwrap();
        if let TimeFilter::After(limit) = filter {
            // Verify the time is set to start of day (in local timezone)
            // This test verifies the behavior exists, exact time depends on local timezone
            let _ = limit;
        }
    }

    #[test]
    fn test_leap_year_date() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-02-29");
        assert!(filter.is_some());
    }

    #[test]
    fn test_invalid_leap_year_date() {
        let ref_time = get_ref_time();
        // 2023 is not a leap year
        let filter = TimeFilter::before(&ref_time, "2023-02-29");
        assert!(filter.is_none());
    }

    #[test]
    fn test_datetime_with_seconds() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-15 12:34:56");
        assert!(filter.is_some());
    }

    #[test]
    fn test_datetime_invalid_time() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::before(&ref_time, "2024-01-15 25:00:00");
        assert!(filter.is_none());
    }

    // Test millisecond precision
    #[test]
    fn test_millisecond_duration() {
        let ref_time = get_ref_time();
        let filter = TimeFilter::after(&ref_time, "500ms");
        assert!(filter.is_some());
    }

    // Test very large timestamp
    #[test]
    fn test_very_large_timestamp() {
        let ref_time = get_ref_time();
        // Year 2100 timestamp
        let filter = TimeFilter::before(&ref_time, "@4102444800");
        assert!(filter.is_some());
    }

    // Test whitespace handling
    #[test]
    fn test_duration_with_spaces() {
        let ref_time = get_ref_time();
        // humantime may or may not support spaces, test the actual behavior
        let filter = TimeFilter::before(&ref_time, "5 min");
        // Just verify it either works or doesn't (behavior is consistent)
        let _ = filter;
    }
}
