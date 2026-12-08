use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Instant;

use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_reactor::{Command, Process};

use crate::pressure::{Level, armed, level, reached};
use crate::reactor::{Shared, stop_under_pressure};
use crate::stopping::{Live, under_pressure};

const SYSCTL: &str = "/usr/sbin/sysctl";
const SYSCTL_ARGS: [&str; 2] = ["-n", "kern.memorystatus_vm_pressure_level"];
const EVERY_MS: u32 = 60_000;
const READ_WITHIN_MS: u32 = 5_000;

#[derive(Default)]
struct Watching {
    running: bool,
    sessions: Vec<(String, Weak<RefCell<Shared>>)>,
}

impl Watching {
    fn live(&mut self) -> Vec<(String, Rc<RefCell<Shared>>)> {
        self.sessions.retain(|(_, shared)| {
            shared
                .upgrade()
                .is_some_and(|shared| shared.borrow().live())
        });
        self.sessions
            .iter()
            .filter_map(|(strm, shared)| Some((strm.clone(), shared.upgrade()?)))
            .collect()
    }
}

#[derive(Clone, Default)]
pub struct Guard(Rc<RefCell<Watching>>);

impl Guard {
    pub fn watch(&self, strm: &str, shared: &Rc<RefCell<Shared>>) {
        {
            let mut watching = self.0.borrow_mut();
            watching.sessions.retain(|(watched, _)| watched != strm);
            watching
                .sessions
                .push((strm.to_owned(), Rc::downgrade(shared)));
        }
        self.arm();
    }

    pub fn arm(&self) {
        {
            let mut watching = self.0.borrow_mut();
            if watching.running || !armed(stop_under_pressure(), watching.live().len()) {
                return;
            }
            watching.running = true;
        }
        mozaic_reactor::spawn(keep_watch(self.clone()));
    }

    fn still_armed(&self) -> Option<Vec<(String, Rc<RefCell<Shared>>)>> {
        let mut watching = self.0.borrow_mut();
        let live = watching.live();
        if armed(stop_under_pressure(), live.len()) {
            return Some(live);
        }
        watching.running = false;
        None
    }
}

async fn keep_watch(guard: Guard) {
    loop {
        mozaic_reactor::sleep(EVERY_MS).await;
        if guard.still_armed().is_none() {
            return;
        }
        let Some(read) = read_level().await else {
            continue;
        };
        let Some(live) = guard.still_armed() else {
            return;
        };
        if reached(stop_under_pressure(), read) {
            press(&live);
        }
    }
}

fn press(live: &[(String, Rc<RefCell<Shared>>)]) {
    let now = Instant::now();
    let sessions: Vec<Live> = live
        .iter()
        .map(|(strm, shared)| {
            let shared = shared.borrow();
            Live {
                strm: strm.clone(),
                idle: shared.idle,
                quiet_ms: shared.quiet_ms(now),
            }
        })
        .collect();
    for strm in under_pressure(&sessions) {
        let pressed = live
            .iter()
            .find(|(each, _)| each == strm)
            .and_then(|(_, shared)| shared.borrow().press.clone());
        if let Some(pressed) = pressed {
            drop(pressed.unbounded_send(()));
        }
    }
}

async fn read_level() -> Option<Level> {
    let process = Process::start(&Command::new(SYSCTL, &SYSCTL_ARGS, "/"));
    let lines = process.lines().collect::<Vec<String>>();
    let limit = mozaic_reactor::sleep(READ_WITHIN_MS);
    pin_mut!(lines, limit);
    match future::select(lines, limit).await {
        Either::Left((lines, _)) => lines.first().and_then(|line| level(line)),
        Either::Right(_) => {
            process.kill();
            None
        }
    }
}
