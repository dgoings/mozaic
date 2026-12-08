pub const MOST_TEXT: usize = 300;
pub const MOST_WHY: usize = 160;
pub const MOST_DIGEST: usize = 600;
pub const MOST_DIGEST_LINES: usize = 5;
pub const MOST_OPEN: usize = 2_000;
pub const MOST_RANKED: usize = MOST_OPEN;
pub const MOST_TICKED: usize = 200;
pub const KEPT_DONE: usize = 50;
pub const KEPT_REMOVED: usize = 20;
pub const SHOWN: usize = 100;

pub fn dated(due: &str) -> bool {
    let bytes = due.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |from: usize, to: usize| due[from..to].parse::<u32>().ok();
    let digits = |from: usize, to: usize| bytes[from..to].iter().all(u8::is_ascii_digit);
    if !(digits(0, 4) && digits(5, 7) && digits(8, 10)) {
        return false;
    }
    matches!((number(5, 7), number(8, 10)), (Some(1..=12), Some(1..=31)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_looking_day_is_a_date() {
        assert!(dated("2026-12-08"));
        for not in [
            "",
            "2026-12-8",
            "2026-13-01",
            "2026-12-32",
            "20261208",
            "next week",
            "2026-1é-08",
        ] {
            assert!(!dated(not), "{not}");
        }
    }
}
