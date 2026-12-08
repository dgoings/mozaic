pub const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
const WEEKDAYS: [&str; 7] = [
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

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

pub fn parse_date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |from: usize, to: usize| {
        bytes[from..to]
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| text[from..to].parse::<u32>().ok())
            .flatten()
    };
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let days = days_from_civil(i64::from(year), month, day);
    (civil_from_days(days) == (i64::from(year), month, day)).then_some(days)
}

pub fn date_text(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn long_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    let weekday = WEEKDAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)];
    format!(
        "{weekday} {day} {} {year}",
        MONTHS[usize::try_from(month - 1).unwrap_or(0)]
    )
}

pub fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

pub fn day_of(utc_ms: i64, offset_minutes: i32) -> i64 {
    (utc_ms + i64::from(offset_minutes) * MINUTE_MS).div_euclid(DAY_MS)
}

pub fn day_start(days: i64, offset_minutes: i32) -> i64 {
    days * DAY_MS - i64::from(offset_minutes) * MINUTE_MS
}

pub fn clock_text(utc_ms: i64, offset_minutes: i32) -> String {
    let into_day = (utc_ms + i64::from(offset_minutes) * MINUTE_MS).rem_euclid(DAY_MS);
    let minutes = into_day / MINUTE_MS;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_convert_both_ways_and_only_real_days_parse() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        let days = parse_date("2026-12-08").unwrap();
        assert_eq!(date_text(days), "2026-12-08");
        assert_eq!(long_date(days), "Tuesday 8 December 2026");
        assert_eq!(long_date(0), "Thursday 1 January 1970");
        assert_eq!(
            parse_date("2024-02-29").map(date_text).unwrap(),
            "2024-02-29"
        );
        for not in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-12-8",
            "20261208",
            "2026-1é-08",
        ] {
            assert_eq!(parse_date(not), None, "{not}");
        }
    }

    #[test]
    fn local_days_and_times_follow_the_offset() {
        let midnight_utc = parse_date("2026-12-08").unwrap() * DAY_MS;
        let start = day_start(parse_date("2026-12-08").unwrap(), -300);
        assert_eq!(start, midnight_utc + 5 * 3_600_000);
        assert_eq!(day_of(start, -300), parse_date("2026-12-08").unwrap());
        assert_eq!(day_of(start - 1, -300), parse_date("2026-12-07").unwrap());
        assert_eq!(
            clock_text(start + 9 * 3_600_000 + 30 * 60_000, -300),
            "09:30"
        );
        assert_eq!(clock_text(start, -300), "00:00");
    }
}
