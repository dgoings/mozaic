pub const DAY_MS: i64 = 86_400_000;
pub const MINUTE_MS: i64 = 60_000;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[cfg(test)]
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * month_part + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    })
    .unwrap_or(1);
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub fn weekday_of(days: i64) -> usize {
    usize::try_from((days + 3).rem_euclid(7)).unwrap_or(0)
}

pub fn day_of(utc_ms: i64, offset_minutes: i32) -> i64 {
    (utc_ms + i64::from(offset_minutes) * MINUTE_MS).div_euclid(DAY_MS)
}

pub fn day_start(days: i64, offset_minutes: i32) -> i64 {
    days * DAY_MS - i64::from(offset_minutes) * MINUTE_MS
}

pub fn moment_text(utc_ms: i64, offset_minutes: i32) -> String {
    let local = utc_ms + i64::from(offset_minutes) * MINUTE_MS;
    let days = local.div_euclid(DAY_MS);
    let minutes = local.rem_euclid(DAY_MS) / MINUTE_MS;
    let (_, month, day) = civil_from_days(days);
    format!(
        "{} {day} {} {:02}:{:02}",
        WEEKDAYS[weekday_of(days)],
        MONTHS[usize::try_from(month - 1).unwrap_or(0)],
        minutes / 60,
        minutes % 60
    )
}

pub fn weekday_name(index: usize) -> &'static str {
    WEEKDAYS[index % 7]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_reads_in_the_offsets_local_time() {
        let midnight = days_from_civil(2026, 12, 8) * DAY_MS;
        assert_eq!(weekday_of(days_from_civil(2026, 12, 8)), 1);
        assert_eq!(
            moment_text(midnight + 12 * 3_600_000, -300),
            "Tue 8 Dec 07:00"
        );
        assert_eq!(
            moment_text(midnight + 3 * 3_600_000, -300),
            "Mon 7 Dec 22:00"
        );
    }

    #[test]
    fn local_days_follow_the_offset() {
        let start = day_start(days_from_civil(2026, 12, 8), -300);
        assert_eq!(day_of(start, -300), days_from_civil(2026, 12, 8));
        assert_eq!(day_of(start - 1, -300), days_from_civil(2026, 12, 7));
    }
}
