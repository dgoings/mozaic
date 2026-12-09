use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Instant;

use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_reactor::{Command, Process, Watch};

use crate::pressure::{Level, armed, level, reached};
use crate::reactor::{Nudge, Shared, live_sessions, stop_under_pressure};
use crate::stopping::{Live, give_way, room, under_pressure};

const SYSCTL: &str = "/usr/sbin/sysctl";
const SYSCTL_ARGS: [&str; 2] = ["-n", "kern.memorystatus_vm_pressure_level"];
const EVERY_MS: u32 = 60_000;
const READ_WITHIN_MS: u32 = 5_000;
const SETTLE_MS: u32 = 2_000;
const SETTINGS: &str = "settings.toml";

#[derive(Default)]
struct Watching {
    running: bool,
    sessions: Vec<(String, Weak<RefCell<Shared>>)>,
    following: bool,
    generation: u64,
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
        self.follow_settings();
        self.arm();
    }

    fn follow_settings(&self) {
        {
            let mut watching = self.0.borrow_mut();
            if watching.following {
                return;
            }
            watching.following = true;
        }
        let Ok(config) = std::env::var("MOZAIC_CONFIG_DIR") else {
            return;
        };
        let file = std::path::Path::new(&config).join(SETTINGS);
        mozaic_reactor::spawn(follow(self.clone(), file.display().to_string()));
    }

    fn changed(&self) -> u64 {
        let mut watching = self.0.borrow_mut();
        watching.generation += 1;
        watching.generation
    }

    fn latest(&self, generation: u64) -> bool {
        self.0.borrow().generation == generation
    }

    fn reread(&self) {
        let live = self.0.borrow_mut().live();
        for (_, shared) in &live {
            nudge(shared, Nudge::Settings);
        }
        let cap = live_sessions();
        if let Some(keep) = room(cap, false) {
            let sessions = described(&live);
            for strm in give_way(&sessions, keep) {
                if let Some((_, shared)) = live.iter().find(|(each, _)| each == strm) {
                    nudge(shared, Nudge::GiveWay(cap));
                }
            }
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

async fn follow(guard: Guard, file: String) {
    let watch = Watch::start(&file);
    while watch.changed().await {
        mozaic_reactor::spawn(settle(guard.clone(), guard.changed()));
    }
}

async fn settle(guard: Guard, generation: u64) {
    mozaic_reactor::sleep(SETTLE_MS).await;
    if guard.latest(generation) {
        guard.reread();
    }
}

fn described(live: &[(String, Rc<RefCell<Shared>>)]) -> Vec<Live> {
    let now = Instant::now();
    live.iter()
        .map(|(strm, shared)| {
            let shared = shared.borrow();
            Live {
                strm: strm.clone(),
                idle: shared.idle,
                quiet_ms: shared.quiet_ms(now),
            }
        })
        .collect()
}

fn nudge(shared: &Rc<RefCell<Shared>>, nudge: Nudge) {
    let press = shared.borrow().press.clone();
    if let Some(press) = press {
        drop(press.unbounded_send(nudge));
    }
}

fn press(live: &[(String, Rc<RefCell<Shared>>)]) {
    let sessions = described(live);
    for strm in under_pressure(&sessions) {
        if let Some((_, shared)) = live.iter().find(|(each, _)| each == strm) {
            nudge(shared, Nudge::Pressure);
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
