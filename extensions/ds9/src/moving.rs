use std::rc::Rc;

use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_agent::ProviderState;
use mozaic_attention::{Action, Clear, Raise, Severity};
use mozaic_wit_json::Fact;
use serde_json::json;

use crate::boxes::{named, side_word};
use crate::jobs::{self, Ended, Launch};
use crate::limits;
use crate::make::CONFIRM_WITHIN;
use crate::making::ttl_fits;
use crate::moves::{
    self, MOVE, Outcome, SIGN_IN, active, ask_key, cost_question, going, picking, there,
};
use crate::mozaic_ds9::{
    CopyChosen, Jobs, MoveAsked, MoveCanceled, MoveFailed, MoveFinished, MoveFromRow, MovePlanned,
    MoveSandbox, MoveStage, MoveStarted, MoveState, MoveTrouble, Moves, PACKAGE, Sandbox,
    Sandboxes, Side, SignInChecked,
};
use crate::reactor::pick;
use crate::reactor::{
    ACT_WITHIN_MS, NO_NODE, Shared, ensure_listed, list, node_path, refusal, reoffer, run,
    say_provider, settings, short, write_state,
};

const ATTENTION: &str = mozaic_attention::PACKAGE;
const MOVE_WITHIN_MINUTES: u32 = 60;
const SIGN_IN_WITHIN_MINUTES: u32 = 5;
const MOST_SAID: usize = 64 * 1024;
const NOT_BEGUN: &str = "Mozaic restarted before the move began";
const NOT_HEARD: &str = "Mozaic restarted and couldn't tell how the move went";
const CHECK_CUT: &str = "Mozaic restarted before the check said how it went";

pub fn ours(kind: &str) -> bool {
    kind == MOVE || kind == SIGN_IN
}

fn record<F: Fact>(fact: &F) {
    if let Err(reason) = mozaic_reactor::emit(PACKAGE, fact, None) {
        eprintln!("couldn't record a move: {reason}");
    }
}

fn all_moves() -> Vec<MoveState> {
    mozaic_reactor::query(PACKAGE, &Moves {}).unwrap_or_default()
}

fn move_of(name: &str) -> Option<MoveState> {
    all_moves().into_iter().find(|each| each.sandbox == name)
}

fn row_move(name: &str, to: Side, backup: bool, asked: Option<&str>) -> String {
    json!({
        "name": name, "to": to, "now": false, "backup": backup, "asked": asked
    })
    .to_string()
}

async fn raise_ask(name: &str, asked: &str) {
    let answer = |label: &str, request: &str, payload: String| Action {
        label: label.to_owned(),
        strm: PACKAGE.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload,
    };
    let raise = Raise {
        key: ask_key(name),
        severity: Severity::Warn,
        title: cost_question(name),
        panel: None,
        workspace: None,
        actions: vec![
            answer(
                "Move to the cloud",
                "move-from-row",
                row_move(name, Side::Cloud, true, Some(asked)),
            ),
            answer(
                "Don't move",
                "cancel-move",
                json!({ "name": name }).to_string(),
            ),
        ],
    };
    drop(mozaic_reactor::request(ATTENTION, &raise).await);
}

async fn clear_ask(name: &str) {
    let clear = Clear { key: ask_key(name) };
    drop(mozaic_reactor::request(ATTENTION, &clear).await);
}

async fn listed_box(shared: &Rc<Shared>, name: &str) -> Result<Sandbox, String> {
    if !named(name) {
        return Err(format!("“{}” isn't a DS9 sandbox's name", short(name)));
    }
    let sandboxes = ensure_listed(shared)
        .await
        .ok_or("ds9 couldn't list your sandboxes")?;
    if sandboxes.iter().filter(|each| each.name == name).count() > 1 {
        return Err(format!(
            "{name} has a copy on the laptop and one in the cloud: pick the one to use first"
        ));
    }
    pick(&sandboxes, name)
        .cloned()
        .ok_or_else(|| format!("{name} isn't one of your sandboxes"))
}

fn free(
    shared: &Shared,
    name: &str,
    state: Option<&MoveState>,
    from_row: bool,
) -> Result<(), String> {
    if shared.moving.borrow().contains(name) {
        return Err(format!("{name} is already moving"));
    }
    if shared.bringing.borrow().contains(name) || shared.removing.borrow().contains(name) {
        return Err(format!(
            "{name} is being brought back or removed: wait for it, then move it"
        ));
    }
    let Some(state) = state else {
        return Ok(());
    };
    match state.stage {
        MoveStage::Moving | MoveStage::Checking => Err(format!("{name} is already moving")),
        MoveStage::Asked | MoveStage::Planned if !from_row => Err(format!(
            "A move of {name} already waits: answer it on its row in Sandboxes"
        )),
        MoveStage::Failed if picking(state.trouble) => Err(format!(
            "{name}'s last move didn't finish: pick the copy to use in Sandboxes first"
        )),
        _ => Ok(()),
    }
}

async fn ready_to_move(
    shared: &Rc<Shared>,
    name: &str,
    to: Side,
    from_row: bool,
) -> Result<Sandbox, String> {
    let sandbox = listed_box(shared, name).await?;
    if sandbox.side == to {
        return Err(format!("{name} is already on {}", there(to)));
    }
    free(shared, name, move_of(name).as_ref(), from_row)?;
    Ok(sandbox)
}

async fn confirmed(shared: &Rc<Shared>, name: &str, asked: &str) -> Result<(), String> {
    moves::room_to_ask(shared.move_asks.borrow().len())?;
    let (sender, answered) = oneshot::channel();
    shared
        .move_asks
        .borrow_mut()
        .insert(asked.to_owned(), sender);
    record(&MoveAsked {
        sandbox: name.to_owned(),
        to: Side::Cloud,
        asked: asked.to_owned(),
    });
    raise_ask(name, asked).await;
    let limit =
        mozaic_reactor::sleep(u32::try_from(CONFIRM_WITHIN.as_millis()).unwrap_or(u32::MAX));
    pin_mut!(limit);
    match future::select(answered, limit).await {
        Either::Left((Ok(true), _)) => Ok(()),
        Either::Left(_) => Err(format!("You didn't move {name} to the cloud")),
        Either::Right(_) => {
            shared.move_asks.borrow_mut().remove(asked);
            record(&MoveCanceled {
                sandbox: name.to_owned(),
            });
            clear_ask(name).await;
            Err(format!("Nobody confirmed moving {name} to the cloud"))
        }
    }
}

pub async fn move_sandbox(
    shared: Rc<Shared>,
    asked: String,
    request: MoveSandbox,
) -> Result<(), String> {
    let MoveSandbox { name, to, now } = request;
    ready_to_move(&shared, &name, to, false).await?;
    if to == Side::Cloud {
        confirmed(&shared, &name, &asked).await?;
    }
    go(&shared, &name, to, now, true).await
}

pub async fn move_from_row(
    shared: Rc<Shared>,
    id: String,
    request: MoveFromRow,
) -> Result<(), String> {
    let MoveFromRow {
        name,
        to,
        now,
        backup,
        asked,
    } = request;
    if let Some(asked) = asked {
        clear_ask(&name).await;
        if let Some(waiting) = shared.move_asks.borrow_mut().remove(&asked) {
            waiting.send(true).unwrap_or_default();
            return Ok(());
        }
    }
    ready_to_move(&shared, &name, to, true).await?;
    if moves::needs_confirm(to, move_of(&name).as_ref()) {
        moves::room_to_ask(shared.move_asks.borrow().len())?;
        mozaic_reactor::spawn(async move {
            let moved = match confirmed(&shared, &name, &id).await {
                Ok(()) => go(&shared, &name, to, now, true).await,
                Err(reason) => Err(reason),
            };
            if let Err(reason) = moved {
                eprintln!("{reason}");
            }
        });
        return Ok(());
    }
    go(&shared, &name, to, now, backup || to == Side::Cloud).await
}

async fn go(
    shared: &Rc<Shared>,
    name: &str,
    to: Side,
    now: bool,
    backup: bool,
) -> Result<(), String> {
    if !now && shared.working_in(name) {
        record(&MovePlanned {
            sandbox: name.to_owned(),
            to,
            backup,
        });
        return Ok(());
    }
    let sandbox = listed_box(shared, name).await?;
    start(shared, sandbox, to, backup).inspect_err(|reason| {
        record(&MoveFailed {
            sandbox: name.to_owned(),
            to,
            reason: reason.clone(),
            state: MoveTrouble::Refused,
        });
    })
}

fn start(shared: &Rc<Shared>, sandbox: Sandbox, to: Side, backup: bool) -> Result<(), String> {
    moves::room_to_move(shared.moving.borrow().len())?;
    if !shared.moving.borrow_mut().insert(sandbox.name.clone()) {
        return Err(format!("{} is already moving", sandbox.name));
    }
    mozaic_reactor::spawn(drive(Rc::clone(shared), sandbox, to, backup, None));
    Ok(())
}

pub async fn cancel(shared: Rc<Shared>, name: String) -> Result<(), String> {
    let state = move_of(&name)
        .filter(|state| matches!(state.stage, MoveStage::Asked | MoveStage::Planned))
        .ok_or_else(|| format!("{name} has no move waiting"))?;
    if let Some(asked) = &state.asked
        && let Some(waiting) = shared.move_asks.borrow_mut().remove(asked)
    {
        waiting.send(false).unwrap_or_default();
    }
    record(&MoveCanceled {
        sandbox: name.clone(),
    });
    clear_ask(&name).await;
    Ok(())
}

pub fn start_planned(shared: &Rc<Shared>) {
    for state in all_moves() {
        if state.stage != MoveStage::Planned
            || shared.working_in(&state.sandbox)
            || shared.moving.borrow().contains(&state.sandbox)
        {
            continue;
        }
        let shared = Rc::clone(shared);
        mozaic_reactor::spawn(async move {
            let Ok(sandbox) = listed_box(&shared, &state.sandbox).await else {
                return;
            };
            if sandbox.side == state.to {
                record(&MoveCanceled {
                    sandbox: state.sandbox,
                });
                return;
            }
            drop(start(&shared, sandbox, state.to, state.backup));
        });
    }
}

async fn drive(
    shared: Rc<Shared>,
    before: Sandbox,
    to: Side,
    backup: bool,
    adopted: Option<String>,
) {
    let ended = match adopted {
        Some(id) => jobs::adopt(Rc::clone(&shared), id, MOVE_WITHIN_MINUTES).await,
        None => launch(&shared, &before, to, backup).await,
    };
    finish(&shared, &before, to, &ended).await;
}

async fn launch(shared: &Rc<Shared>, before: &Sandbox, to: Side, backup: bool) -> Ended {
    let Some(node) = node_path(shared).await else {
        return Ended::not_run(NO_NODE);
    };
    let settings = settings();
    if to == Side::Cloud && !ttl_fits(&settings.cloud_ttl) {
        return Ended::not_run(format!(
            "Settings → DS9's cloud time limit “{}” isn't a time such as 8h",
            settings.cloud_ttl
        ));
    }
    let mut argv = vec![settings.ds9_command];
    argv.extend(moves::move_args(
        &before.name,
        to,
        &settings.cloud_ttl,
        backup,
    ));
    if let Err(reason) = moves::safe(&argv) {
        return Ended::not_run(reason);
    }
    if let Err(reason) = write_state(shared, &before.name, &moves::moving_file(before, to)) {
        return Ended::not_run(reason);
    }
    record(&MoveStarted {
        sandbox: before.name.clone(),
        from: before.side,
        to,
        backup,
    });
    say_provider(&before.name, ProviderState::Preparing, Some(going(to)));
    let launch = Launch {
        kind: MOVE,
        sandbox: &before.name,
        node: &node,
        argv,
        within_minutes: MOVE_WITHIN_MINUTES,
        ok_said: String::new(),
    };
    jobs::run_job(Rc::clone(shared), launch).await
}

fn leave_state(shared: &Shared, name: &str, text: &str) {
    if let Err(reason) = write_state(shared, name, text) {
        eprintln!("couldn't write {name}'s state: {reason}");
    }
}

async fn finish(shared: &Rc<Shared>, before: &Sandbox, to: Side, ended: &Ended) {
    let name = before.name.as_str();
    match moves::outcome(ended.ran, ended.ok, &ended.out, &ended.said, to) {
        Outcome::Moved(report) => {
            leave_state(
                shared,
                name,
                &moves::arrived_file(to, before.network.as_deref()),
            );
            record(&MoveFinished {
                sandbox: name.to_owned(),
                to,
                backed_up: report.backed_up,
                interrupted: report.interrupted,
                warnings: report.warnings,
            });
            shared.moving.borrow_mut().remove(name);
            list(Rc::clone(shared)).await;
            reoffer(shared, name);
            if to == Side::Laptop {
                limits::clear(name.to_owned()).await;
            }
            start_planned(shared);
            sign_in(shared, name, to).await;
        }
        Outcome::Failed(trouble, reason) => {
            let reason = short(&reason);
            match trouble {
                MoveTrouble::Refused | MoveTrouble::NoBackup => {
                    leave_state(shared, name, &crate::boxes::state_file(before));
                    say_provider(name, ProviderState::Ready, None);
                }
                MoveTrouble::BothKept | MoveTrouble::Unsure => {
                    leave_state(shared, name, &moves::unclear_file(before, to));
                    say_provider(
                        name,
                        ProviderState::Unavailable,
                        Some(format!(
                            "{name}'s move didn't finish: pick the copy to use in Sandboxes"
                        )),
                    );
                }
            }
            record(&MoveFailed {
                sandbox: name.to_owned(),
                to,
                reason,
                state: trouble,
            });
            shared.moving.borrow_mut().remove(name);
            list(Rc::clone(shared)).await;
            start_planned(shared);
        }
    }
}

fn checked(name: &str, ended: &Ended) {
    let (ok, said) = moves::signed_in(ended.ok, &ended.out, &ended.said);
    record(&SignInChecked {
        sandbox: name.to_owned(),
        ok,
        said,
    });
}

async fn sign_in(shared: &Rc<Shared>, name: &str, side: Side) {
    let Some(node) = node_path(shared).await else {
        checked(name, &Ended::not_run(NO_NODE));
        return;
    };
    let mut argv = vec![settings().ds9_command];
    argv.extend(moves::sign_in_args(name, side));
    if let Err(reason) = moves::safe(&argv) {
        checked(name, &Ended::not_run(reason));
        return;
    }
    let launch = Launch {
        kind: SIGN_IN,
        sandbox: name,
        node: &node,
        argv,
        within_minutes: SIGN_IN_WITHIN_MINUTES,
        ok_said: String::new(),
    };
    let ended = jobs::run_job(Rc::clone(shared), launch).await;
    checked(name, &ended);
}

pub async fn use_copy(shared: Rc<Shared>, name: String, side: Side) -> Result<(), String> {
    let state = move_of(&name)
        .filter(|state| state.stage == MoveStage::Failed && picking(state.trouble))
        .ok_or_else(|| format!("{name} has no copies waiting for you to pick one"))?;
    if shared.moving.borrow().contains(&name) {
        return Err(format!("{name} is already moving"));
    }
    let sandboxes = ensure_listed(&shared).await.unwrap_or_default();
    let copy = sandboxes
        .iter()
        .find(|each| each.name == name && each.side == side)
        .cloned()
        .ok_or_else(|| format!("ds9 doesn't list a copy of {name} on {}", there(side)))?;
    let ds9 = settings().ds9_command;
    let flag = format!("--{}", side_word(side));
    let ran = run(
        &ds9,
        &["start", &name, &flag, "--json"],
        ACT_WITHIN_MS,
        MOST_SAID,
    )
    .await?;
    if ran.code != Some(0) {
        list(Rc::clone(&shared)).await;
        return Err(format!(
            "ds9 couldn't start {name} on {}: {}",
            there(side),
            refusal(&ran)
        ));
    }
    write_state(
        &shared,
        &name,
        &moves::arrived_file(side, copy.network.as_deref()),
    )?;
    record(&CopyChosen {
        sandbox: state.sandbox,
        side,
    });
    list(Rc::clone(&shared)).await;
    reoffer(&shared, &name);
    Ok(())
}

fn before_of(state: &MoveState) -> Sandbox {
    let listed = mozaic_reactor::query(PACKAGE, &Sandboxes {}).unwrap_or_default();
    listed
        .into_iter()
        .find(|each| each.name == state.sandbox && each.side == state.from)
        .unwrap_or(Sandbox {
            name: state.sandbox.clone(),
            side: state.from,
            state: moves::RUNNING.to_owned(),
            network: None,
            agent: crate::boxes::CLAUDE.to_owned(),
            stops_at: None,
            stops_soon: false,
        })
}

pub fn resume(shared: &Rc<Shared>) {
    let jobs = mozaic_reactor::query(PACKAGE, &Jobs {}).unwrap_or_default();
    let running = |kind: &str, name: &str| {
        jobs.iter()
            .find(|job| job.kind == kind && job.sandbox == name)
            .map(|job| job.id.clone())
    };
    for state in all_moves() {
        let name = state.sandbox.clone();
        match state.stage {
            MoveStage::Moving => {
                if !shared.moving.borrow_mut().insert(name.clone()) {
                    continue;
                }
                let before = before_of(&state);
                let shared = Rc::clone(shared);
                match (running(MOVE, &name), state.job.is_some()) {
                    (Some(id), _) => mozaic_reactor::spawn(drive(
                        shared,
                        before,
                        state.to,
                        state.backup,
                        Some(id),
                    )),
                    (None, begun) => mozaic_reactor::spawn(async move {
                        let ended = if begun {
                            Ended::failed(NOT_HEARD)
                        } else {
                            Ended::not_run(NOT_BEGUN)
                        };
                        finish(&shared, &before, state.to, &ended).await;
                    }),
                }
            }
            MoveStage::Checking => {
                let shared = Rc::clone(shared);
                match (running(SIGN_IN, &name), state.check_started) {
                    (Some(id), _) => mozaic_reactor::spawn(async move {
                        let ended = jobs::adopt(shared, id, SIGN_IN_WITHIN_MINUTES).await;
                        checked(&name, &ended);
                    }),
                    (None, false) => mozaic_reactor::spawn(async move {
                        sign_in(&shared, &name, state.to).await;
                    }),
                    (None, true) => checked(&name, &Ended::failed(CHECK_CUT)),
                }
            }
            _ => {}
        }
    }
    start_planned(shared);
}

pub fn busy(shared: &Shared, name: &str) -> bool {
    shared.moving.borrow().contains(name)
        || move_of(name).is_some_and(|state| active(state.stage) || picking(state.trouble))
}
