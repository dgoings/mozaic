use std::cell::Cell;

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, Process};

use crate::mozaic_todo::{DayTurned, PACKAGE, Standing};

const DATE: &str = "/bin/date";
const FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";
const WITHIN_MS: u32 = 5_000;
const MOST_OUTPUT: usize = 256;
const RECHECK_SECONDS: u32 = 60 * 60;
const SECONDS_A_DAY: u32 = 24 * 60 * 60;

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

#[derive(Debug, PartialEq)]
pub struct Clock {
    pub date: String,
    pub offset_minutes: i32,
    pub seconds_into_day: u32,
}

pub fn clock(text: &str) -> Option<Clock> {
    let mut parts = text.split_whitespace();
    let date = parts.next()?;
    let time = parts.next()?;
    let zone = parts.next()?;
    if parts.next().is_some() || !crate::limits::dated(date) {
        return None;
    }
    let mut fields = time.split(':').map(|field| field.parse::<u32>().ok());
    let (hours, minutes, seconds) = (fields.next()??, fields.next()??, fields.next()??);
    if fields.next().is_some() || hours > 23 || minutes > 59 || seconds > 60 {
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
    let offset = digits[..2].parse::<i32>().ok()? * 60 + digits[2..].parse::<i32>().ok()?;
    Some(Clock {
        date: date.to_owned(),
        offset_minutes: sign * offset,
        seconds_into_day: hours * 3600 + minutes * 60 + seconds,
    })
}

pub fn wake_in_seconds(seconds_into_day: u32) -> u32 {
    let to_midnight = SECONDS_A_DAY.saturating_sub(seconds_into_day) + 1;
    to_midnight.min(RECHECK_SECONDS)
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

async fn read_clock() -> Option<Clock> {
    let process = Process::start(&Command::new(DATE, &[FORMAT], "/"));
    let collecting = collected(process);
    let limit = mozaic_reactor::sleep(WITHIN_MS);
    pin_mut!(collecting, limit);
    match future::select(collecting, limit).await {
        Either::Left((Some(bytes), _)) => clock(&String::from_utf8_lossy(&bytes)),
        Either::Left((None, _)) | Either::Right(_) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            None
        }
    }
}

fn record(clock: &Clock) -> Result<(), String> {
    let standing = mozaic_reactor::query(PACKAGE, &Standing {})?;
    if standing.today.as_deref() == Some(clock.date.as_str()) {
        return Ok(());
    }
    let turned = DayTurned {
        date: clock.date.clone(),
        offset_minutes: Some(clock.offset_minutes),
    };
    mozaic_reactor::emit(PACKAGE, &turned, None)
}

async fn keeping(generation: u64) {
    while GENERATION.get() == generation {
        let wake = match read_clock().await {
            Some(clock) => {
                if let Err(reason) = record(&clock) {
                    eprintln!("recording the day: {reason}");
                }
                wake_in_seconds(clock.seconds_into_day)
            }
            None => {
                eprintln!("reading the date failed; trying again in an hour");
                RECHECK_SECONDS
            }
        };
        mozaic_reactor::sleep(wake * 1000).await;
    }
}

pub fn start() {
    let generation = GENERATION.get() + 1;
    GENERATION.set(generation);
    mozaic_reactor::spawn(keeping(generation));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_date_offset_and_second_come_from_dates_own_words() {
        assert_eq!(
            clock("2026-12-08 12:35:10 -0500\n"),
            Some(Clock {
                date: "2026-12-08".to_owned(),
                offset_minutes: -300,
                seconds_into_day: 45_310,
            })
        );
        assert_eq!(
            clock("2026-12-08 00:00:00 +0530").map(|clock| clock.offset_minutes),
            Some(330)
        );
        for not in [
            "",
            "2026-12-08",
            "tomorrow 12:00:00 +0000",
            "2026-12-08 25:00:00 +0000",
            "2026-12-08 12:00:00 UTC",
            "2026-12-08 12:00:00 +00",
        ] {
            assert_eq!(clock(not), None, "{not}");
        }
    }

    #[test]
    fn the_timer_wakes_at_the_next_midnight_but_at_most_an_hour_ahead() {
        assert_eq!(wake_in_seconds(0), 3600);
        assert_eq!(wake_in_seconds(SECONDS_A_DAY - 600), 601);
        assert_eq!(wake_in_seconds(SECONDS_A_DAY - 1), 2);
    }
}
