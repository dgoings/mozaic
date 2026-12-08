use std::cell::Cell;

use mozaic_wit_json::U64;

use crate::mozaic_schedules::{
    Armed, Fire, PACKAGE, ScheduleFired, Scheduled, Schedules, SchedulesArmed,
};
use crate::plan::{plan, wake_in_ms};
use crate::{timer, zone};

const RETRY_MS: u32 = 60_000;

thread_local! {
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
}

fn held() -> Option<Vec<Scheduled>> {
    match mozaic_reactor::query(PACKAGE, &Schedules {}) {
        Ok(held) => Some(held),
        Err(reason) => {
            eprintln!("schedules: reading the schedules failed: {reason}");
            None
        }
    }
}

fn armed() -> Option<SchedulesArmed> {
    mozaic_reactor::query(PACKAGE, &Armed {}).unwrap_or_else(|reason| {
        eprintln!("schedules: reading what was armed failed: {reason}");
        None
    })
}

fn emit<F: mozaic_wit_json::Fact>(fact: &F) {
    if let Err(reason) = mozaic_reactor::emit(PACKAGE, fact, None) {
        eprintln!("schedules: recording a fact failed: {reason}");
    }
}

fn retire_armed() {
    if let Some(armed) = armed().filter(|armed| !armed.next.is_empty()) {
        emit(&SchedulesArmed {
            next: Vec::new(),
            offset_minutes: armed.offset_minutes,
        });
    }
}

async fn once() {
    let Some(before) = held() else { return };
    if before.is_empty() {
        timer::disarm();
        retire_armed();
        return;
    }
    let Some(offset) = zone::read().await else {
        eprintln!("schedules: reading the time zone failed; trying again in a minute");
        timer::arm(zone::now_ms(), RETRY_MS);
        return;
    };
    let now = zone::now_ms();
    let Some(held) = held() else { return };
    let planned = plan(&held, now, offset);
    let at = U64(u64::try_from(now).unwrap_or(0));
    for fired in &planned.fires {
        emit(&ScheduleFired {
            id: fired.id.clone(),
            fire: Fire {
                due: U64(u64::try_from(fired.run.due).unwrap_or(0)),
                at,
                late: fired.run.late,
            },
        });
    }
    let changed =
        armed().is_none_or(|armed| armed.next != planned.next || armed.offset_minutes != offset);
    if changed {
        emit(&SchedulesArmed {
            next: planned.next.clone(),
            offset_minutes: offset,
        });
    }
    if planned.next.is_empty() {
        timer::disarm();
    } else {
        timer::arm(now, wake_in_ms(&planned.next, now));
    }
}

pub async fn run() {
    if RUNNING.replace(true) {
        AGAIN.set(true);
        return;
    }
    loop {
        AGAIN.set(false);
        once().await;
        if !AGAIN.get() {
            break;
        }
    }
    RUNNING.set(false);
}
