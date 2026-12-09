use std::rc::Rc;

use mozaic_agent::{EndSession, SessionState, Sessions};
use mozaic_wit_json::WitResult;
use serde::Deserialize;

use crate::back::{self, BRING_BACK, REMOVE, Removal};
use crate::boxes::{provider_id, side_word};
use crate::jobs::{self, Ended, Launch};
use crate::link;
use crate::making::within_minutes;
use crate::mozaic_ds9::{
    BringBackFailed, BroughtBack, Job, PACKAGE, RemoveRefused, Sandbox, SandboxRemoved,
    WorkBroughtBack, WorkState,
};
use crate::reactor::pick;
use crate::reactor::{NO_NODE, Shared, ensure_listed, folder, list, node_path, settings, short};

const AGENT: &str = mozaic_agent::PACKAGE;

#[derive(Deserialize)]
struct Written {
    ok: bool,
    kind: Option<String>,
    r#where: Option<String>,
    said: String,
    turns: Option<u32>,
}

fn result_file(name: &str) -> Result<String, String> {
    Ok(format!(
        "{}/bring-back/{name}.json",
        folder("MOZAIC_EXTENSION_DATA")?
    ))
}

fn out_folder() -> Result<String, String> {
    Ok(format!("{}/brought-back", folder("MOZAIC_EXTENSION_DATA")?))
}

async fn listed_sandbox(shared: &Rc<Shared>, name: &str) -> Result<Sandbox, String> {
    if !crate::boxes::named(name) {
        return Err(format!("“{}” isn't a DS9 sandbox's name", short(name)));
    }
    let sandboxes = ensure_listed(shared)
        .await
        .ok_or("ds9 couldn't list your sandboxes")?;
    pick(&sandboxes, name)
        .cloned()
        .ok_or_else(|| format!("{name} isn't one of your sandboxes"))
}

fn work_state(name: &str) -> Result<WorkState, String> {
    mozaic_reactor::query(
        PACKAGE,
        &crate::mozaic_ds9::WorkOf {
            name: name.to_owned(),
        },
    )
}

fn emit_failed(name: &str, reason: &str) {
    let fact = BringBackFailed {
        sandbox: name.to_owned(),
        reason: short(reason),
    };
    if let Err(why) = mozaic_reactor::emit(PACKAGE, &fact, None) {
        eprintln!("couldn't record that {name}'s work didn't come back: {why}");
    }
}

pub fn bring_back_argv(
    carrier: &str,
    sandbox: &Sandbox,
    state: &WorkState,
    files: (&str, &str),
) -> Vec<String> {
    let (out, result) = files;
    let mut argv: Vec<String> = [
        carrier,
        BRING_BACK,
        "--box",
        &sandbox.name,
        "--side",
        side_word(sandbox.side),
    ]
    .map(str::to_owned)
    .to_vec();
    if let Some(folder) = state.folder.as_ref().filter(|_| !back::is_upload(state)) {
        argv.extend(["--folder".to_owned(), folder.clone()]);
    }
    argv.extend(
        [
            "--out",
            out,
            "--result",
            result,
            "--ds9",
            &settings().ds9_command,
            "--turns",
            &state.turns.to_string(),
        ]
        .map(str::to_owned),
    );
    argv
}

async fn brought(shared: &Rc<Shared>, sandbox: &Sandbox) -> Result<String, String> {
    let state = work_state(&sandbox.name)?;
    let node = node_path(shared).await.ok_or(NO_NODE)?;
    let cache = folder("MOZAIC_EXTENSION_CACHE")?;
    link::ensure(&cache, 0)?;
    let carrier = link::carrier(&cache);
    let result = result_file(&sandbox.name)?;
    drop(std::fs::remove_file(&result));
    let mut argv = vec![node.clone()];
    argv.extend(bring_back_argv(
        &carrier,
        sandbox,
        &state,
        (&out_folder()?, &result),
    ));
    let launch = Launch {
        kind: BRING_BACK,
        sandbox: &sandbox.name,
        node: &node,
        argv,
        within_minutes: within_minutes(BRING_BACK),
        ok_said: String::new(),
    };
    let ended = jobs::run_job(Rc::clone(shared), launch).await;
    finish_bring_back(&sandbox.name, &ended)
}

pub fn finish_bring_back(name: &str, ended: &Ended) -> Result<String, String> {
    let file = result_file(name)?;
    let written = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Written>(&text).ok());
    drop(std::fs::remove_file(&file));
    let Some(written) = written else {
        emit_failed(name, &ended.said);
        return Err(short(&ended.said));
    };
    if !(written.ok && ended.ok) {
        let reason = if written.said.is_empty() {
            ended.said.clone()
        } else {
            written.said
        };
        emit_failed(name, &reason);
        return Err(short(&reason));
    };
    let kind = written.kind.unwrap_or_else(|| back::NOTHING.to_owned());
    let place = written.r#where.unwrap_or_default();
    let fact = WorkBroughtBack {
        sandbox: name.to_owned(),
        brought_back: BroughtBack {
            kind,
            r#where: place.clone(),
            turns: written.turns.unwrap_or_default(),
        },
    };
    mozaic_reactor::emit(PACKAGE, &fact, None)?;
    Ok(if place.is_empty() {
        short(&written.said)
    } else {
        place
    })
}

pub async fn bring_back(shared: Rc<Shared>, name: String) -> Result<String, String> {
    let sandbox = listed_sandbox(&shared, &name).await?;
    if crate::moving::busy(&shared, &name) {
        return Err(format!(
            "{name} is moving, or waiting for you to pick a copy: bring its work back after"
        ));
    }
    if shared.bringing.borrow().contains(&name) {
        return Err(format!("{name}'s work is already being brought back"));
    }
    back::room_to_bring(shared.bringing.borrow().len())?;
    shared.bringing.borrow_mut().insert(name.clone());
    let result = brought(&shared, &sandbox).await;
    shared.bringing.borrow_mut().remove(&name);
    result
}

async fn end_sessions(name: &str) {
    let provider = provider_id(name);
    let rows = mozaic_reactor::query(AGENT, &Sessions {}).unwrap_or_default();
    for row in rows.into_iter().filter(|row| {
        row.provider == provider && matches!(row.state, SessionState::Live | SessionState::Stopped)
    }) {
        match mozaic_reactor::request(&row.strm, &EndSession {}).await {
            Ok(WitResult::Ok { .. }) => {}
            Ok(WitResult::Err { value }) => {
                eprintln!("couldn't end {}'s session: {value}", row.strm)
            }
            Err(why) => eprintln!("couldn't end {}'s session: {why}", row.strm),
        }
    }
}

fn refused(name: &str, reason: &str) -> String {
    let reason = short(reason);
    let fact = RemoveRefused {
        sandbox: name.to_owned(),
        reason: reason.clone(),
    };
    if let Err(why) = mozaic_reactor::emit(PACKAGE, &fact, None) {
        eprintln!("couldn't record that {name} wasn't removed: {why}");
    }
    reason
}

pub async fn finish_remove(
    shared: &Rc<Shared>,
    sandbox: &Sandbox,
    ended: &Ended,
) -> Result<(), String> {
    let result = if ended.ok && back::removed(&ended.out) {
        let fact = SandboxRemoved {
            name: sandbox.name.clone(),
            side: sandbox.side,
        };
        mozaic_reactor::emit(PACKAGE, &fact, None)
    } else {
        let said = if ended.ok {
            "DS9 didn't say it removed it"
        } else {
            ended.said.as_str()
        };
        Err(refused(
            &sandbox.name,
            &format!("DS9 didn't remove {}: {said}", sandbox.name),
        ))
    };
    list(Rc::clone(shared)).await;
    result
}

async fn removed_with_rm(
    shared: &Rc<Shared>,
    sandbox: &Sandbox,
    args: Vec<String>,
) -> Result<(), String> {
    let mut argv = vec![settings().ds9_command];
    argv.extend(args);
    back::without_force(&argv)?;
    let node = node_path(shared).await.ok_or(NO_NODE)?;
    end_sessions(&sandbox.name).await;
    let launch = Launch {
        kind: REMOVE,
        sandbox: &sandbox.name,
        node: &node,
        argv,
        within_minutes: within_minutes(REMOVE),
        ok_said: String::new(),
    };
    let ended = jobs::run_job(Rc::clone(shared), launch).await;
    finish_remove(shared, sandbox, &ended).await
}

pub async fn remove(shared: Rc<Shared>, name: String) -> Result<(), String> {
    let sandbox = listed_sandbox(&shared, &name).await?;
    let state = work_state(&name)?;
    if shared.bringing.borrow().contains(&name) {
        return Err(refused(
            &name,
            &format!("{name}'s work is being brought back: wait for it, then remove it"),
        ));
    }
    if crate::moving::busy(&shared, &name) {
        return Err(refused(
            &name,
            &format!("{name} is moving, or waiting for you to pick a copy: remove it after"),
        ));
    }
    match back::removal(&name, sandbox.side, &state) {
        Removal::Refused(reason) => Err(refused(&name, &reason)),
        Removal::Rm(args) => {
            if !shared.removing.borrow_mut().insert(name.clone()) {
                return Err(format!("{name} is already being removed"));
            }
            let result = removed_with_rm(&shared, &sandbox, args).await;
            shared.removing.borrow_mut().remove(&name);
            result
        }
    }
}

pub async fn adopted(shared: Rc<Shared>, job: Job) {
    let tracked = match job.kind.as_str() {
        BRING_BACK => Some(&shared.bringing),
        REMOVE => Some(&shared.removing),
        _ => None,
    };
    if let Some(set) = tracked {
        set.borrow_mut().insert(job.sandbox.clone());
    }
    let ended = jobs::adopt(
        Rc::clone(&shared),
        job.id.clone(),
        within_minutes(&job.kind),
    )
    .await;
    match job.kind.as_str() {
        BRING_BACK => drop(finish_bring_back(&job.sandbox, &ended)),
        REMOVE => {
            let listed = ensure_listed(&shared).await.unwrap_or_default();
            match pick(&listed, &job.sandbox).cloned() {
                Some(sandbox) => drop(finish_remove(&shared, &sandbox, &ended).await),
                None => list(Rc::clone(&shared)).await,
            }
        }
        _ => {}
    }
    if let Some(set) = tracked {
        set.borrow_mut().remove(&job.sandbox);
    }
}
