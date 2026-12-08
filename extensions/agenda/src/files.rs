use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use futures::FutureExt;
use mozaic_reactor::Watch;

use crate::day;
use crate::draw::Notice;
use crate::drawing;
use crate::ics::{Found, Reader, Window};
use crate::limits::{MOST_EVENTS, MOST_FILE_BYTES, MOST_FILES, SLICE_UNITS};
use crate::mozaic_agenda::{
    AgendaEvent, DaySet, DaySource, EventsOf, FilesKept, PACKAGE, Settings,
};
use crate::time::{date_text, day_of};
use crate::zones::OsZones;

const TICK_MS: u32 = 60_000;
const DEBOUNCE_MS: u32 = 200;
const PAUSE_MS: u32 = 500;
const SETTING: &str = "ics-files";

struct Followed {
    watch: Watch,
    generation: u64,
    missing: bool,
}

#[derive(Default)]
struct Files {
    followed: BTreeMap<String, Followed>,
    notices: BTreeMap<String, Notice>,
    next_generation: u64,
    day: Option<i64>,
}

thread_local! {
    static FILES: RefCell<Files> = RefCell::new(Files::default());
    static TICK: Cell<u64> = const { Cell::new(0) };
}

fn with<R>(work: impl FnOnce(&mut Files) -> R) -> R {
    FILES.with(|files| work(&mut files.borrow_mut()))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}

pub fn notices() -> Vec<Notice> {
    with(|files| files.notices.values().cloned().collect())
}

fn name_of(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

struct Wanted {
    paths: Vec<String>,
    notice: Option<Notice>,
}

fn expanded(entry: &str) -> Option<String> {
    let entry = entry.trim();
    if entry.contains("://") || entry.contains('\0') {
        return None;
    }
    if let Some(rest) = entry.strip_prefix("~/") {
        let home = std::env::var("HOME")
            .ok()
            .filter(|home| home.starts_with('/'))?;
        return Some(format!("{}/{rest}", home.trim_end_matches('/')));
    }
    entry.starts_with('/').then(|| entry.to_owned())
}

fn wanted_files() -> Wanted {
    let entries = mozaic_reactor::settings_or(Settings::defaults).ics_files;
    let mut paths: Vec<String> = Vec::new();
    let (mut refused, mut extra) = (0, 0);
    for entry in entries.iter().filter(|entry| !entry.trim().is_empty()) {
        match expanded(entry) {
            None => refused += 1,
            Some(path) if paths.contains(&path) => {}
            Some(_) if paths.len() >= MOST_FILES => extra += 1,
            Some(path) => paths.push(path),
        }
    }
    let mut said = Vec::new();
    if refused > 0 {
        said.push(format!(
            "{refused} entries aren't a full path, such as ~/Calendars/work.ics; a web address isn't allowed here."
        ));
    }
    if extra > 0 {
        said.push(format!(
            "Only the first {MOST_FILES} files are read; {extra} more are ignored."
        ));
    }
    let notice = (!said.is_empty()).then(|| Notice {
        title: format!("Check the calendar files in Settings → Agenda → {SETTING}"),
        detail: said.join(" "),
    });
    Wanted { paths, notice }
}

fn fixed(path: &str, generation: u64) -> bool {
    with(|files| {
        files
            .followed
            .get(path)
            .is_some_and(|followed| followed.generation == generation)
    })
}

fn set_notice(key: &str, notice: Option<Notice>) -> bool {
    with(|files| match notice {
        Some(notice) => files.notices.insert(key.to_owned(), notice.clone()) != Some(notice),
        None => files.notices.remove(key).is_some(),
    })
}

fn file_notice(path: &str, detail: &str) -> Notice {
    Notice {
        title: format!("{} isn't shown", name_of(path)),
        detail: detail.to_owned(),
    }
}

fn read(path: &str) -> Result<Vec<u8>, (bool, String)> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            (
                true,
                "It isn't there yet; it shows as soon as it is.".to_owned(),
            )
        } else {
            (false, "It can't be read.".to_owned())
        }
    })?;
    let too_big = || {
        (
            false,
            format!("It is over {} MB, so it isn't read.", MOST_FILE_BYTES >> 20),
        )
    };
    if !metadata.is_file() {
        return Err((false, "It isn't a file.".to_owned()));
    }
    if metadata.len() > MOST_FILE_BYTES {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MOST_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| (false, "It can't be read.".to_owned()))?;
    if bytes.len() as u64 > MOST_FILE_BYTES {
        return Err(too_big());
    }
    Ok(bytes)
}

fn found_notice(path: &str, found: &Found) -> Option<Notice> {
    let mut said = Vec::new();
    if !found.calendar {
        said.push("It doesn't look like a calendar file.".to_owned());
    }
    if let Some(number) = found.first_skipped {
        said.push(format!(
            "{} lines couldn't be read, the first on line {number}.",
            found.skipped
        ));
    }
    if found.ignored > 0 {
        said.push(format!(
            "{} events past the first {} weren't read.",
            found.ignored,
            crate::limits::MOST_DRAFTS
        ));
    }
    if found.unknown_zone > 0 {
        said.push(format!(
            "{} events are in a time zone this computer doesn't know, so they show as all-day with their own time in the title.",
            found.unknown_zone
        ));
    }
    if found.crowded_days > 0 {
        said.push(format!(
            "{} days have more than {MOST_EVENTS} events; only the first {MOST_EVENTS} show.",
            found.crowded_days
        ));
    }
    (!said.is_empty()).then(|| Notice {
        title: format!("{} has problems", name_of(path)),
        detail: said.join(" "),
    })
}

fn kept_dates(path: &str) -> Vec<String> {
    mozaic_reactor::query(PACKAGE, &FilesKept {})
        .unwrap_or_default()
        .into_iter()
        .find(|kept| kept.path == path)
        .map(|kept| kept.dates)
        .unwrap_or_default()
}

fn emit_day(path: &str, date: String, events: Vec<AgendaEvent>) -> bool {
    let set = DaySet {
        date,
        events,
        from: DaySource::File {
            value: path.to_owned(),
        },
        by: None,
    };
    match mozaic_reactor::emit(PACKAGE, &set, None) {
        Ok(_) => true,
        Err(reason) => {
            eprintln!("agenda: couldn't record a calendar file's day: {reason}");
            false
        }
    }
}

async fn record(path: &str, generation: u64, found: &Found, window: Window) -> bool {
    let source = DaySource::File {
        value: path.to_owned(),
    };
    let mut changed = false;
    for day in window.first..=window.last {
        let date = date_text(day);
        let events = found.events.get(&day).cloned().unwrap_or_default();
        let stored = mozaic_reactor::query(
            PACKAGE,
            &EventsOf {
                date: date.clone(),
                source: Some(source.clone()),
            },
        )
        .unwrap_or_default();
        if stored != events {
            changed |= emit_day(path, date, events);
        }
        mozaic_reactor::sleep(1).await;
        if !fixed(path, generation) {
            break;
        }
    }
    changed
}

fn clear(path: &str) -> bool {
    let mut changed = false;
    for date in kept_dates(path) {
        changed |= emit_day(path, date, Vec::new());
    }
    changed
}

async fn pass(path: &str, generation: u64) {
    let now = now_ms();
    let Some(offset) = day::offset(now).await else {
        eprintln!("agenda: couldn't read this computer's time zone for a calendar file");
        return;
    };
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err((missing, detail)) => {
            with(|files| {
                if let Some(followed) = files.followed.get_mut(path) {
                    followed.missing = missing;
                }
            });
            let cleared = clear(path);
            let noticed = set_notice(path, Some(file_notice(path, &detail)));
            if cleared || noticed {
                drawing::draw_at(now, offset);
            }
            return;
        }
    };
    with(|files| {
        if let Some(followed) = files.followed.get_mut(path) {
            followed.missing = false;
        }
    });
    let window = Window::around(day_of(now, offset), offset);
    let mut reader = Reader::new(bytes, window);
    let mut zones = OsZones::default();
    while !reader.step(&mut zones, SLICE_UNITS) {
        mozaic_reactor::sleep(1).await;
        if !fixed(path, generation) {
            return;
        }
    }
    let found = reader.found();
    let recorded = record(path, generation, &found, window).await;
    if !fixed(path, generation) {
        return;
    }
    let noticed = set_notice(path, found_notice(path, &found));
    if recorded || noticed {
        drawing::draw_at(now_ms(), offset);
    }
}

async fn following(path: String, watch: Watch, generation: u64) {
    loop {
        if !fixed(&path, generation) {
            return;
        }
        pass(&path, generation).await;
        mozaic_reactor::sleep(PAUSE_MS).await;
        if !watch.changed().await {
            return;
        }
        mozaic_reactor::sleep(DEBOUNCE_MS).await;
        let _ = watch.changed().now_or_never();
    }
}

fn follow(path: &str) {
    let watch = Watch::start(path);
    let generation = with(|files| {
        files.next_generation += 1;
        let generation = files.next_generation;
        files.followed.insert(
            path.to_owned(),
            Followed {
                watch,
                generation,
                missing: false,
            },
        );
        generation
    });
    mozaic_reactor::spawn(following(path.to_owned(), watch, generation));
}

fn forget(path: &str) -> bool {
    let followed = with(|files| {
        files.notices.remove(path);
        files.followed.remove(path)
    });
    if let Some(followed) = followed {
        followed.watch.stop();
    }
    clear(path)
}

fn follow_again(path: &str) {
    if let Some(followed) = with(|files| files.followed.remove(path)) {
        followed.watch.stop();
    }
    follow(path);
}

pub fn sync() -> bool {
    let wanted = wanted_files();
    let mut changed = set_notice(SETTING, wanted.notice);
    let leaving: Vec<String> = with(|files| {
        files
            .followed
            .keys()
            .filter(|path| !wanted.paths.contains(path))
            .cloned()
            .collect()
    });
    for path in leaving {
        changed |= forget(&path);
    }
    for path in &wanted.paths {
        if !with(|files| files.followed.contains_key(path)) {
            follow(path);
        }
    }
    let kept = mozaic_reactor::query(PACKAGE, &FilesKept {}).unwrap_or_default();
    for orphan in kept
        .into_iter()
        .filter(|kept| !wanted.paths.contains(&kept.path))
    {
        changed |= clear(&orphan.path);
    }
    changed
}

async fn tick() {
    let now = now_ms();
    let Some(offset) = day::offset(now).await else {
        return;
    };
    let today = day_of(now, offset);
    let turned = with(|files| {
        files
            .day
            .replace(today)
            .is_some_and(|before| before != today)
    });
    let changed = sync();
    let again: Vec<String> = with(|files| {
        files
            .followed
            .iter()
            .filter(|(_, followed)| turned || followed.missing)
            .map(|(path, _)| path.clone())
            .collect()
    });
    for path in again {
        follow_again(&path);
    }
    if changed {
        drawing::draw_at(now, offset);
    }
}

async fn ticking(generation: u64) {
    loop {
        mozaic_reactor::sleep(TICK_MS).await;
        if TICK.get() != generation {
            return;
        }
        tick().await;
    }
}

pub fn begin(now: i64, offset: i32) {
    with(|files| files.day = Some(day_of(now, offset)));
    sync();
    let generation = TICK.get() + 1;
    TICK.set(generation);
    mozaic_reactor::spawn(ticking(generation));
}
