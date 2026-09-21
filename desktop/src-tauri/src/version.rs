use serde::Serialize;

/// What build this is.
///
/// A version number alone does not answer the question an operator actually
/// has, which is "is the copy on this machine the one with the fix in it".
/// Between two builds of `0.1.0` only the date and the commit tell them apart.
#[derive(Debug, Clone, Serialize)]
pub struct VersionInfo {
    pub version: &'static str,
    /// UTC, to the minute: `2026-09-20 21:25`.
    pub built_at: String,
    /// Short commit hash, with a `+` if the working tree had uncommitted
    /// changes when it was built, or `unknown` outside a checkout.
    pub commit: &'static str,
}

pub fn version_info() -> VersionInfo {
    VersionInfo {
        version: env!("CARGO_PKG_VERSION"),
        built_at: format_timestamp(env!("KIWI_BUILT_AT").parse().unwrap_or(0)),
        commit: env!("KIWI_COMMIT"),
    }
}

/// Seconds since the epoch as `YYYY-MM-DD HH:MM` UTC.
///
/// Hand-rolled rather than pulled in with a date library: this is the only
/// date the app formats, and it is formatted once, on a value that came from
/// the build machine's clock.
pub fn format_timestamp(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let time_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}", time_of_day / 3_600, (time_of_day % 3_600) / 60)
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's `civil_from_days`).
///
/// The shifted era arithmetic is what makes leap years fall out for free
/// instead of needing a table.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    // Move the epoch to 0000-03-01, so a leap day lands at the end of a year.
    let shifted = days + 719_468;
    let era = if shifted >= 0 { shifted } else { shifted - 146_096 } / 146_097;
    let day_of_era = shifted - era * 146_097; // [0, 146096]
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let shifted_month = (5 * day_of_year + 2) / 153; // [0, 11], March = 0
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_epoch_itself_formats() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00");
    }

    #[test]
    fn a_known_moment_formats() {
        // 2026-09-20 21:25:00 UTC.
        assert_eq!(format_timestamp(1_789_939_500), "2026-09-20 21:25");
    }

    #[test]
    fn a_leap_day_is_a_day() {
        // 2024-02-29 12:00:00 UTC — the case a naive 365-day calculation gets
        // wrong, and the reason the era arithmetic is here at all.
        assert_eq!(format_timestamp(1_709_208_000), "2024-02-29 12:00");
    }

    #[test]
    fn the_day_after_a_leap_day_is_march() {
        assert_eq!(format_timestamp(1_709_294_400), "2024-03-01 12:00");
    }

    #[test]
    fn the_end_of_a_century_that_is_not_a_leap_year() {
        // 2100 is divisible by 4 but not a leap year, so this is March 1st.
        assert_eq!(format_timestamp(4_107_542_400), "2100-03-01 00:00");
    }

    #[test]
    fn this_build_knows_when_it_was_built() {
        let info = version_info();
        assert!(!info.version.is_empty());
        assert!(info.built_at.starts_with("20"), "built_at looks wrong: {}", info.built_at);
        assert!(!info.commit.is_empty());
    }
}
