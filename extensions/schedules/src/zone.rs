use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, Process};

const DATE: &str = "/bin/date";
const FORMAT: &str = "+%z";
const WITHIN_MS: u32 = 5_000;
const MOST_OUTPUT: usize = 64;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

pub fn offset_minutes(text: &str) -> Option<i32> {
    let zone = text.trim();
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = zone.get(1..)?;
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (hours, minutes) = (
        digits[..2].parse::<i32>().ok()?,
        digits[2..].parse::<i32>().ok()?,
    );
    (hours < 24 && minutes < 60).then_some(sign * (hours * 60 + minutes))
}

async fn collected(process: Process) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = process.read().await {
        if bytes.len() + chunk.len() > MOST_OUTPUT {
            return None;
        }
        bytes.extend(chunk);
    }
    process.exited().await;
    Some(bytes)
}

async fn drained(process: Process) {
    while process.read().await.is_some() {}
}

pub async fn read() -> Option<i32> {
    let process = Process::start(&Command::new(DATE, &[FORMAT], "/"));
    let collecting = collected(process);
    let limit = mozaic_reactor::sleep(WITHIN_MS);
    pin_mut!(collecting, limit);
    match future::select(collecting, limit).await {
        Either::Left((Some(bytes), _)) => offset_minutes(&String::from_utf8_lossy(&bytes)),
        Either::Left((None, _)) | Either::Right(_) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_comes_from_dates_zone_word() {
        assert_eq!(offset_minutes("-0500\n"), Some(-300));
        assert_eq!(offset_minutes("+0530"), Some(330));
        assert_eq!(offset_minutes("+0000"), Some(0));
        for not in ["", "UTC", "+05", "0500", "+2500", "+0560", "-05:00"] {
            assert_eq!(offset_minutes(not), None, "{not}");
        }
    }
}
