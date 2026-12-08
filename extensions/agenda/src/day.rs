use std::cell::Cell;

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, Process};

use crate::time::{DAY_MS, parse_date};

const DATE: &str = "/bin/date";
const FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";
const WITHIN_MS: u32 = 5_000;
const MOST_OUTPUT: usize = 256;
const RETRY_MS: u32 = 60 * 60 * 1_000;
const OFFSET_GOOD_FOR_MS: i64 = 60 * 60 * 1_000;

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static PLANNED: Cell<Option<i64>> = const { Cell::new(None) };
    static OFFSET: Cell<Option<(i32, i64)>> = const { Cell::new(None) };
}

#[derive(Debug, PartialEq)]
pub struct Clock {
    pub now: i64,
    pub offset_minutes: i32,
}

pub fn clock(text: &str) -> Option<Clock> {
    let mut parts = text.split_whitespace();
    let date = parse_date(parts.next()?)?;
    let time = parts.next()?;
    let zone = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let mut fields = time.split(':').map(|field| field.parse::<i64>().ok());
    let (hours, minutes, seconds) = (fields.next()??, fields.next()??, fields.next()??);
    if fields.next().is_some()
        || !(0..24).contains(&hours)
        || !(0..60).contains(&minutes)
        || !(0..=60).contains(&seconds)
    {
        return None;
    }
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = zone.get(1..)?;
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let offset =
        sign * (digits[..2].parse::<i32>().ok()? * 60 + digits[2..].parse::<i32>().ok()?);
    let local = date * DAY_MS + (hours * 3600 + minutes * 60 + seconds) * 1000;
    Some(Clock {
        now: local - i64::from(offset) * 60_000,
        offset_minutes: offset,
    })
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

pub async fn read_clock() -> Option<Clock> {
    let process = Process::start(&Command::new(DATE, &[FORMAT], "/"));
    let collecting = collected(process);
    let limit = mozaic_reactor::sleep(WITHIN_MS);
    pin_mut!(collecting, limit);
    let clock = match future::select(collecting, limit).await {
        Either::Left((Some(bytes), _)) => clock(&String::from_utf8_lossy(&bytes)),
        Either::Left((None, _)) | Either::Right(_) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            None
        }
    };
    if let Some(clock) = &clock {
        OFFSET.set(Some((clock.offset_minutes, clock.now)));
    }
    clock
}

pub async fn offset(now: i64) -> Option<i32> {
    match OFFSET.get() {
        Some((offset, read_at)) if (now - read_at).abs() < OFFSET_GOOD_FOR_MS => Some(offset),
        _ => read_clock().await.map(|clock| clock.offset_minutes),
    }
}

async fn ticking(generation: u64, wait_ms: u32) {
    mozaic_reactor::sleep(wait_ms).await;
    if GENERATION.get() != generation {
        return;
    }
    PLANNED.set(None);
    match read_clock().await {
        Some(clock) => crate::drawing::draw_at(clock.now, clock.offset_minutes),
        None => {
            eprintln!("reading the date failed; trying again in an hour");
            if GENERATION.get() == generation {
                start(RETRY_MS, None);
            }
        }
    }
}

fn start(wait_ms: u32, planned: Option<i64>) {
    let generation = GENERATION.get() + 1;
    GENERATION.set(generation);
    PLANNED.set(planned);
    mozaic_reactor::spawn(ticking(generation, wait_ms));
}

pub fn arm(now: i64, wait_ms: u32) {
    let wake = now + i64::from(wait_ms);
    if PLANNED.get().is_some_and(|planned| planned <= wake) {
        return;
    }
    start(wait_ms, Some(wake));
}

pub fn disarm() {
    GENERATION.set(GENERATION.get() + 1);
    PLANNED.set(None);
}

pub fn wanted(events_today: usize, later_days: u32) -> bool {
    events_today > 0 || later_days > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_moment_and_offset_come_from_dates_own_words() {
        let clock = clock("2026-12-08 12:35:10 -0500\n").unwrap();
        assert_eq!(clock.offset_minutes, -300);
        assert_eq!(
            clock.now,
            parse_date("2026-12-08").unwrap() * DAY_MS + (17 * 3600 + 35 * 60 + 10) * 1000
        );
        assert_eq!(
            self::clock("2026-12-08 00:00:00 +0530").map(|clock| clock.offset_minutes),
            Some(330)
        );
        for not in [
            "",
            "2026-12-08",
            "tomorrow 12:00:00 +0000",
            "2026-12-08 25:00:00 +0000",
            "2026-12-08 12:00:00 UTC",
            "2026-12-08 12:00:00 +00",
            "2026-12-08 12:00:00 +0000 extra",
        ] {
            assert_eq!(self::clock(not), None, "{not}");
        }
    }

    #[test]
    fn a_timer_is_wanted_only_while_there_are_events_today_or_on_later_days() {
        assert!(!wanted(0, 0));
        assert!(wanted(1, 0));
        assert!(wanted(0, 2));
    }
}
