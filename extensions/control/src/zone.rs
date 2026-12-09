use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, Process};

const DATE: &str = "/bin/date";
const FORMAT: &str = "+%z";
const WITHIN_MS: u32 = 5_000;
const MOST_OUTPUT: usize = 64;
const KEPT_MS: u64 = 3_600_000;

thread_local! {
    static KNOWN: Cell<Option<(i32, u64)>> = const { Cell::new(None) };
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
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

async fn read() -> Option<i32> {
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

fn fresh(known: Option<(i32, u64)>, now: u64) -> Option<i32> {
    known
        .filter(|(_, read_at)| now.saturating_sub(*read_at) < KEPT_MS)
        .map(|(offset, _)| offset)
}

pub async fn offset() -> i32 {
    let now = now_ms();
    if let Some(offset) = fresh(KNOWN.get(), now) {
        return offset;
    }
    match read().await {
        Some(offset) => {
            KNOWN.set(Some((offset, now)));
            offset
        }
        None => KNOWN.get().map_or(0, |(offset, _)| offset),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_comes_from_dates_zone_word() {
        assert_eq!(offset_minutes("-0500\n"), Some(-300));
        assert_eq!(offset_minutes("+0530"), Some(330));
        for not in ["", "UTC", "+05", "0500", "+2500", "+0560", "-05:00"] {
            assert_eq!(offset_minutes(not), None, "{not}");
        }
    }

    #[test]
    fn a_read_zone_is_kept_for_an_hour() {
        assert_eq!(fresh(None, 10), None);
        assert_eq!(fresh(Some((-300, 0)), KEPT_MS - 1), Some(-300));
        assert_eq!(fresh(Some((-300, 0)), KEPT_MS), None);
    }
}
