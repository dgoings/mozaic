use std::cell::RefCell;

use crate::tick;

#[derive(Default)]
pub struct Gate {
    generation: u64,
    planned: Option<i64>,
}

impl Gate {
    pub fn arm(&mut self, now: i64, wait_ms: u32) -> Option<u64> {
        let wake = now + i64::from(wait_ms);
        if self.planned.is_some_and(|planned| planned <= wake) {
            return None;
        }
        self.generation += 1;
        self.planned = Some(wake);
        Some(self.generation)
    }

    pub fn disarm(&mut self) {
        self.generation += 1;
        self.planned = None;
    }

    pub fn woke(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.planned = None;
        true
    }
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::new(Gate::default());
}

async fn ticking(generation: u64, wait_ms: u32) {
    mozaic_reactor::sleep(wait_ms).await;
    if GATE.with(|gate| gate.borrow_mut().woke(generation)) {
        tick::run().await;
    }
}

pub fn arm(now: i64, wait_ms: u32) {
    if let Some(generation) = GATE.with(|gate| gate.borrow_mut().arm(now, wait_ms)) {
        mozaic_reactor::spawn(ticking(generation, wait_ms));
    }
}

pub fn disarm() {
    GATE.with(|gate| gate.borrow_mut().disarm());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_timer_may_wake_and_a_later_wake_starts_none() {
        let mut gate = Gate::default();
        let first = gate.arm(0, 60_000).unwrap();
        assert_eq!(gate.arm(1_000, 60_000), None);
        assert_eq!(gate.arm(0, 90_000), None);
        let sooner = gate.arm(0, 20_000).unwrap();
        assert!(!gate.woke(first));
        assert!(gate.woke(sooner));
    }

    #[test]
    fn disarming_leaves_no_timer_that_may_wake_and_a_restart_arms_exactly_one() {
        let mut gate = Gate::default();
        let before = gate.arm(0, 5_000).unwrap();
        gate.disarm();
        assert!(!gate.woke(before));
        let mut restarted = Gate::default();
        let one = restarted.arm(0, 5_000).unwrap();
        assert_eq!(restarted.arm(0, 5_000), None);
        assert!(restarted.woke(one));
    }
}
