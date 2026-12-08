pub const DAY_MS: i64 = 86_400_000;

fn civil_from_days(days: i64) -> (i64, u32, u32) {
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

pub fn iso(utc_ms: i64) -> String {
    let (year, month, day) = civil_from_days(utc_ms.div_euclid(DAY_MS));
    let seconds = utc_ms.rem_euclid(DAY_MS) / 1_000;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    )
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn moment(utc_ms: i64, offset_minutes: i32) -> String {
    let local = utc_ms + i64::from(offset_minutes) * 60_000;
    let days = local.div_euclid(DAY_MS);
    let minutes = local.rem_euclid(DAY_MS) / 60_000;
    let (_, month, day) = civil_from_days(days);
    let weekday = usize::try_from((days + 3).rem_euclid(7)).unwrap_or(0);
    format!(
        "{} {day} {} {:02}:{:02}",
        WEEKDAYS[weekday],
        MONTHS[usize::try_from(month - 1).unwrap_or(0)],
        minutes / 60,
        minutes % 60
    )
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_written_in_the_offsets_time_with_its_weekday() {
        assert_eq!(moment(1_796_986_800_000, 0), "Fri 11 Dec 11:00");
        assert_eq!(moment(1_796_986_800_000, -300), "Fri 11 Dec 06:00");
        assert_eq!(moment(1_796_986_800_000, 780), "Sat 12 Dec 00:00");
    }

    #[test]
    fn a_moment_is_written_in_utc_to_the_second() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_796_986_800_000), "2026-12-11T11:00:00Z");
        assert_eq!(iso(951_782_399_999), "2000-02-28T23:59:59Z");
    }
}
