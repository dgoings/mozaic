use std::rc::Rc;

use futures::channel::oneshot;
use futures::future;
use futures::pin_mut;
use mozaic_reactor::FolderWatch;
use serde::Deserialize;

use crate::link;
use crate::mozaic_ds9::{Job, JobEnded, JobStarted, PACKAGE};
use crate::reactor::{Shared, folder, now_ms, run, short};

const LAUNCH_WITHIN_MS: u32 = 30_000;
const GRACE_MS: i64 = 60_000;
const MOST_WAIT_MS: i64 = 10 * 60_000;
const MOST_LAUNCH_SAID: usize = 64 * 1024;
const NEVER_STARTED: &str = "Mozaic restarted before it started";
const NO_FILE: &str = "its job file is gone, so Mozaic can't tell how it went";
const UNREADABLE: &str =
    "its job file couldn't be read for longer than the job may run, so Mozaic counts it as failed";

pub struct Ended {
    pub ok: bool,
    pub said: String,
    pub out: String,
    pub ran: bool,
}

impl Ended {
    pub fn failed(said: impl Into<String>) -> Self {
        Self {
            ok: false,
            said: said.into(),
            out: String::new(),
            ran: true,
        }
    }

    pub fn not_run(said: impl Into<String>) -> Self {
        Self {
            ran: false,
            ..Self::failed(said)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Written {
    state: String,
    until: Option<i64>,
    exit_code: Option<i32>,
    stdout: Option<String>,
    stderr_tail: Option<String>,
}

pub fn jobs_folder() -> Result<String, String> {
    Ok(format!("{}/jobs", folder("MOZAIC_EXTENSION_DATA")?))
}

fn job_file(id: &str) -> Result<String, String> {
    Ok(format!("{}/{id}.json", jobs_folder()?))
}

fn job_id(shared: &Shared, kind: &str, sandbox: &str) -> String {
    format!("{kind}-{sandbox}-{:x}-{}", now_ms(), shared.attempt())
}

fn error_in(stdout: &str) -> Option<String> {
    stdout.lines().rev().find_map(|line| {
        serde_json::from_str::<serde_json::Value>(line.trim())
            .ok()?
            .get("error")?
            .as_str()
            .map(str::to_owned)
    })
}

fn last_line(text: &str) -> Option<&str> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
}

fn ended_from(written: &Written, ok_said: &str) -> Ended {
    let ok = written.state == "ended" && written.exit_code == Some(0);
    let stdout = written.stdout.as_deref().unwrap_or_default();
    if ok {
        return Ended {
            ok,
            said: ok_said.to_owned(),
            out: stdout.to_owned(),
            ran: true,
        };
    }
    let stderr = written.stderr_tail.as_deref().unwrap_or_default();
    let said = error_in(stdout)
        .or_else(|| last_line(stderr).map(str::to_owned))
        .unwrap_or_else(|| match (written.state.as_str(), written.exit_code) {
            ("timed-out", _) => "it didn't finish within its time, so Mozaic stopped it".to_owned(),
            (_, Some(code)) => format!("it exited with {code}"),
            (_, None) => "it was stopped".to_owned(),
        });
    Ended {
        ok,
        said: short(&said),
        out: stdout.to_owned(),
        ran: true,
    }
}

enum Found {
    Running(Option<i64>),
    Done(Written),
    Missing,
    Unreadable,
}

fn read_as(text: &str) -> Found {
    match serde_json::from_str::<Written>(text) {
        Ok(written) if written.state == "running" => Found::Running(written.until),
        Ok(written) => Found::Done(written),
        Err(_) => Found::Unreadable,
    }
}

fn gave_up(unreadable_since: i64, now: i64, within_ms: i64) -> bool {
    now > unreadable_since + within_ms + GRACE_MS
}

fn found(id: &str) -> Found {
    let Ok(path) = job_file(id) else {
        return Found::Missing;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Found::Missing;
    };
    read_as(&text)
}

fn record_end(shared: &Shared, id: &str, ended: &Ended) {
    let fact = JobEnded {
        id: id.to_owned(),
        ok: ended.ok,
        said: ended.said.clone(),
    };
    if let Err(reason) = mozaic_reactor::emit(PACKAGE, &fact, None) {
        eprintln!("couldn't record how job {id} ended: {reason}");
    }
    if let Ok(path) = job_file(id) {
        drop(std::fs::remove_file(path));
    }
    let left = shared.jobs_pending.get().saturating_sub(1);
    shared.jobs_pending.set(left);
    if left == 0 {
        stop_watch(shared);
    }
}

fn stop_watch(shared: &Shared) {
    if let Some(watch) = shared.job_watch.take() {
        watch.stop();
    }
    wake(shared);
}

fn wake(shared: &Shared) {
    for waiter in shared.job_waiters.borrow_mut().drain(..) {
        waiter.send(()).unwrap_or_default();
    }
}

fn ensure_watch(shared: &Rc<Shared>) {
    if shared.job_watch.get().is_some() {
        return;
    }
    let Ok(jobs) = jobs_folder() else {
        return;
    };
    if !std::path::Path::new(&jobs).is_dir() {
        return;
    }
    let watch = FolderWatch::start(&jobs);
    shared.job_watch.set(Some(watch));
    let shared = Rc::clone(shared);
    mozaic_reactor::spawn(async move {
        while watch.changes().await.is_some() {
            wake(&shared);
        }
        if shared.job_watch.get() == Some(watch) {
            shared.job_watch.set(None);
        }
    });
}

fn wait_ms(until: Option<i64>) -> u32 {
    let left = until.map_or(MOST_WAIT_MS, |until| until + GRACE_MS - now_ms());
    u32::try_from(left.clamp(0, MOST_WAIT_MS)).unwrap_or(0)
}

pub async fn wait(shared: Rc<Shared>, id: String, ok_said: String, within_minutes: u32) -> Ended {
    shared.jobs_pending.set(shared.jobs_pending.get() + 1);
    ensure_watch(&shared);
    let within_ms = i64::from(within_minutes) * 60_000;
    let mut unreadable_since = None;
    loop {
        let (sender, changed) = oneshot::channel();
        shared.job_waiters.borrow_mut().push(sender);
        let until = match found(&id) {
            Found::Done(written) => {
                let ended = ended_from(&written, &ok_said);
                record_end(&shared, &id, &ended);
                return ended;
            }
            Found::Missing => {
                let ended = Ended::failed(NO_FILE);
                record_end(&shared, &id, &ended);
                return ended;
            }
            Found::Unreadable => {
                let since = *unreadable_since.get_or_insert_with(now_ms);
                if gave_up(since, now_ms(), within_ms) {
                    let ended = Ended::failed(UNREADABLE);
                    record_end(&shared, &id, &ended);
                    return ended;
                }
                Some(since + within_ms)
            }
            Found::Running(until) => {
                unreadable_since = None;
                until
            }
        };
        if unreadable_since.is_none() && until.is_some_and(|until| now_ms() > until + GRACE_MS) {
            let ended = Ended::failed("it stopped without saying how it went");
            record_end(&shared, &id, &ended);
            return ended;
        }
        ensure_watch(&shared);
        let limit = mozaic_reactor::sleep(wait_ms(until).max(1));
        pin_mut!(limit);
        drop(future::select(changed, limit).await);
    }
}

pub struct Launch<'a> {
    pub kind: &'a str,
    pub sandbox: &'a str,
    pub node: &'a str,
    pub argv: Vec<String>,
    pub within_minutes: u32,
    pub ok_said: String,
}

pub async fn run_job(shared: Rc<Shared>, launch: Launch<'_>) -> Ended {
    let id = job_id(&shared, launch.kind, launch.sandbox);
    let started = JobStarted {
        job: Job {
            id: id.clone(),
            kind: launch.kind.to_owned(),
            sandbox: launch.sandbox.to_owned(),
        },
    };
    if let Err(reason) = mozaic_reactor::emit(PACKAGE, &started, None) {
        return Ended::failed(format!("couldn't record the job: {reason}"));
    }
    match launched(&id, &launch).await {
        Ok(()) => wait(shared, id, launch.ok_said, launch.within_minutes).await,
        Err(unlaunched) => {
            shared.jobs_pending.set(shared.jobs_pending.get() + 1);
            let ended = unlaunched.ended();
            record_end(&shared, &id, &ended);
            ended
        }
    }
}

enum Unlaunched {
    Before(String),
    Maybe(String),
}

impl Unlaunched {
    fn ended(self) -> Ended {
        match self {
            Self::Before(said) => Ended::not_run(said),
            Self::Maybe(said) => Ended::failed(said),
        }
    }
}

async fn launched(id: &str, launch: &Launch<'_>) -> Result<(), Unlaunched> {
    let cache = folder("MOZAIC_EXTENSION_CACHE").map_err(Unlaunched::Before)?;
    link::ensure(&cache, 0).map_err(Unlaunched::Before)?;
    let carrier = link::carrier(&cache);
    let file = job_file(id).map_err(Unlaunched::Before)?;
    let within = (launch.within_minutes * 60).to_string();
    let mut args: Vec<&str> = vec![&carrier, "job", &file, "--within", &within, "--"];
    args.extend(launch.argv.iter().map(String::as_str));
    let ran = run(launch.node, &args, LAUNCH_WITHIN_MS, MOST_LAUNCH_SAID)
        .await
        .map_err(|said| Unlaunched::Maybe(short(&format!("it may have started: {said}"))))?;
    if ran.code == Some(0) {
        Ok(())
    } else {
        Err(Unlaunched::Maybe(short(&format!(
            "it may have started: {}",
            last_line(&ran.said).unwrap_or("node exited")
        ))))
    }
}

pub async fn adopt(shared: Rc<Shared>, id: String, within_minutes: u32) -> Ended {
    if matches!(found(&id), Found::Missing) {
        shared.jobs_pending.set(shared.jobs_pending.get() + 1);
        let ended = Ended::not_run(NEVER_STARTED);
        record_end(&shared, &id, &ended);
        return ended;
    }
    wait(shared, id, String::new(), within_minutes).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(state: &str, code: Option<i32>, stdout: &str, stderr: &str) -> Written {
        Written {
            state: state.to_owned(),
            until: None,
            exit_code: code,
            stdout: Some(stdout.to_owned()),
            stderr_tail: Some(stderr.to_owned()),
        }
    }

    #[test]
    fn only_a_launch_that_failed_before_node_ran_counts_as_never_run() {
        let before = Unlaunched::Before("no cache folder".to_owned()).ended();
        assert!(!before.ran && !before.ok);
        let timed_out =
            Unlaunched::Maybe("`node` didn't finish within 30 seconds".to_owned()).ended();
        assert!(timed_out.ran && !timed_out.ok);
        let to = crate::mozaic_ds9::Side::Cloud;
        assert!(matches!(
            crate::moves::outcome(before.ran, before.ok, &before.out, &before.said, to),
            crate::moves::Outcome::Failed(crate::mozaic_ds9::MoveTrouble::Refused, _)
        ));
        assert!(matches!(
            crate::moves::outcome(
                timed_out.ran,
                timed_out.ok,
                &timed_out.out,
                &timed_out.said,
                to
            ),
            crate::moves::Outcome::Failed(crate::mozaic_ds9::MoveTrouble::Unsure, _)
        ));
    }

    #[test]
    fn a_job_says_ok_or_the_error_ds9_gave_never_its_whole_output() {
        let ok = ended_from(
            &written("ended", Some(0), "{\"name\":\"ds9-a\"}\n", ""),
            "ds9-a",
        );
        assert!(ok.ok);
        assert_eq!(ok.said, "ds9-a");
        let refused = ended_from(
            &written(
                "ended",
                Some(1),
                "{\"error\":\"sbx create failed\"}\n",
                "trace\n",
            ),
            "",
        );
        assert!(!refused.ok);
        assert_eq!(refused.said, "sbx create failed");
        let noisy = ended_from(
            &written("ended", Some(2), &"x".repeat(5000), "a\nthe last line\n\n"),
            "",
        );
        assert_eq!(noisy.said, "the last line");
        let stopped = ended_from(&written("timed-out", None, "", ""), "");
        assert!(stopped.said.contains("didn't finish"));
        let long = ended_from(&written("ended", Some(1), "", &"y".repeat(2000)), "");
        assert!(long.said.chars().count() <= 401);
        let removed = ended_from(&written("ended", Some(0), "{\"removed\":true}\n", ""), "");
        assert_eq!(removed.out, "{\"removed\":true}\n");
    }

    #[test]
    fn an_unreadable_job_file_is_given_the_jobs_own_time_and_then_counts_as_failed() {
        assert!(matches!(read_as("{\"state\":\"runn"), Found::Unreadable));
        assert!(matches!(
            read_as("{\"state\":\"running\"}"),
            Found::Running(None)
        ));
        let minute = 60_000;
        assert!(!gave_up(0, 15 * minute, 15 * minute));
        assert!(!gave_up(0, 15 * minute + GRACE_MS, 15 * minute));
        assert!(gave_up(0, 15 * minute + GRACE_MS + 1, 15 * minute));
    }
}
