use std::cell::RefCell;

use mozaic_agent::Sessions;
use mozaic_attention::Signals;
use mozaic_catalog::{Extension, Installed};

use crate::mozaic_control::{ActionsKnown, ControlSeen, Known, PACKAGE, Seen};
use crate::{buttons, rows, zone};

const GATHER_MS: u32 = 1_000;

#[derive(Default)]
struct Gate {
    generation: u64,
    waiting: bool,
}

impl Gate {
    fn hear(&mut self) -> Option<u64> {
        if self.waiting {
            return None;
        }
        self.generation += 1;
        self.waiting = true;
        Some(self.generation)
    }

    fn restart(&mut self) -> u64 {
        self.generation += 1;
        self.waiting = true;
        self.generation
    }

    fn woke(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.waiting = false;
        true
    }
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::new(Gate::default());
}

async fn gathering(generation: u64) {
    mozaic_reactor::sleep(GATHER_MS).await;
    if GATE.with(|gate| gate.borrow_mut().woke(generation)) {
        run().await;
    }
}

pub fn hear() {
    if let Some(generation) = GATE.with(|gate| gate.borrow_mut().hear()) {
        mozaic_reactor::spawn(gathering(generation));
    }
}

pub fn restart() {
    let generation = GATE.with(|gate| gate.borrow_mut().restart());
    mozaic_reactor::spawn(gathering(generation));
}

async fn run() {
    let Ok(signals) = mozaic_reactor::query(mozaic_attention::PACKAGE, &Signals {}) else {
        return;
    };
    let Ok(sessions) = mozaic_reactor::query(mozaic_agent::PACKAGE, &Sessions {}) else {
        return;
    };
    let offset = if sessions.is_empty() {
        0
    } else {
        zone::offset().await
    };
    let seen = rows::seen(&signals, &sessions, offset, zone::now_ms());
    record_seen(&seen);
}

fn record_seen(seen: &ControlSeen) {
    let Ok(last) = mozaic_reactor::query(PACKAGE, &Seen {}) else {
        return;
    };
    if last.as_ref() != Some(seen)
        && let Err(reason) = mozaic_reactor::emit(PACKAGE, seen, None)
    {
        eprintln!("couldn't record what needs you: {reason}");
    }
}

pub fn note_buttons(installed: &[Extension], caused_by: Option<&str>) {
    let known: ActionsKnown = buttons::known(installed);
    let Ok(last) = mozaic_reactor::query(PACKAGE, &Known {}) else {
        return;
    };
    if last.as_ref() != Some(&known)
        && let Err(reason) = mozaic_reactor::emit(PACKAGE, &known, caused_by)
    {
        eprintln!("couldn't record which buttons Control shows: {reason}");
    }
}

pub fn read_buttons() {
    match mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {}) {
        Ok(installed) => note_buttons(&installed, None),
        Err(reason) => eprintln!("couldn't read which extensions are installed: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_facts_in_a_second_start_one_timer_and_only_the_latest_may_wake() {
        let mut gate = Gate::default();
        let first = gate.hear().unwrap();
        assert_eq!(gate.hear(), None);
        assert_eq!(gate.hear(), None);
        let restarted = gate.restart();
        assert!(!gate.woke(first));
        assert!(gate.woke(restarted));
        assert!(gate.hear().is_some());
    }
}
