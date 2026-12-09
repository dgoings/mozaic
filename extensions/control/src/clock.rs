const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

struct Local {
    day: i64,
    minute_of_day: i64,
}

fn local(ms: u64, offset_minutes: i32) -> Local {
    let shifted = i64::try_from(ms).unwrap_or(i64::MAX) / MINUTE_MS * MINUTE_MS
        + i64::from(offset_minutes) * MINUTE_MS;
    Local {
        day: shifted.div_euclid(DAY_MS),
        minute_of_day: shifted.rem_euclid(DAY_MS) / MINUTE_MS,
    }
}

fn civil(days: i64) -> (i64, usize, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, usize::try_from(month - 1).unwrap_or(0), day)
}

pub fn since(then: u64, now: u64, offset_minutes: i32) -> String {
    let (then, now) = (local(then, offset_minutes), local(now, offset_minutes));
    let clock = format!(
        "{:02}:{:02}",
        then.minute_of_day / 60,
        then.minute_of_day % 60
    );
    if then.day == now.day {
        return clock;
    }
    let (_, month, day) = civil(then.day);
    format!("{} {day} {clock}", MONTHS[month % 12])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEC_8_14_02_UTC: u64 = 1_796_738_520_000;

    #[test]
    fn a_time_today_is_said_as_the_clock_and_another_day_with_its_date() {
        let now = DEC_8_14_02_UTC + 5 * 3_600_000;
        assert_eq!(since(DEC_8_14_02_UTC, now, 0), "14:02");
        assert_eq!(since(DEC_8_14_02_UTC, now, -300), "09:02");
        assert_eq!(
            since(DEC_8_14_02_UTC - 24 * 3_600_000, now, 0),
            "Dec 7 14:02"
        );
    }

    #[test]
    fn the_zone_moves_a_time_across_midnight() {
        let late = DEC_8_14_02_UTC + 11 * 3_600_000;
        assert_eq!(since(late, late, 0), "01:02");
        assert_eq!(since(late, late + 3_600_000, 0), "01:02");
        assert_eq!(since(DEC_8_14_02_UTC, late, 0), "Dec 8 14:02");
        assert_eq!(since(DEC_8_14_02_UTC, late, 600), "00:02");
    }
}
