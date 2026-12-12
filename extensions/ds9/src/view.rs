use std::collections::BTreeMap;

use mozaic_ui::{
    Action, Badge, Block, Check, Checklist, EmptyState, Grouping, Here, ListEntry, Listing, Row,
    RunState, SectionHeading, Tone,
};
use serde_json::json;

use crate::back::{BRANCH, NOTHING, PATCH};
use crate::boxes::{CLAUDE, side_label, side_name};
use crate::folds::Refused;
use crate::making;
use crate::moves::{active, cost_question, no_backup_question, picking, there};
use crate::mozaic_ds9::{
    BroughtBack, MakeFailure, Making, MoveStage, MoveState, MoveTrouble, PACKAGE, Sandbox, Side,
    TerminalUse,
};

pub struct Work<'a> {
    pub brought: Option<&'a BroughtBack>,
    pub refused: Option<&'a Refused>,
    pub bringing: bool,
    pub removing: bool,
    pub folder: Option<&'a str>,
    pub moved: Option<&'a MoveState>,
}

pub struct Shown<'a> {
    pub work: &'a dyn Fn(&str) -> Work<'a>,
    pub sandboxes: Option<&'a [Sandbox]>,
    pub failed: Option<&'a str>,
    pub in_use: &'a [TerminalUse],
    pub failures: &'a BTreeMap<String, String>,
    pub makes: &'a [Making],
    pub make_failures: &'a [MakeFailure],
    pub moves: &'a BTreeMap<String, MoveState>,
}

const NEW_SANDBOX: &str = "New sandbox from this folder…";

fn action(label: &str, request: &str, name: Option<&str>) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: name.map_or_else(
            || "{}".to_owned(),
            |name| json!({ "name": name }).to_string(),
        ),
        strm: None,
        confirm: None,
    }
}

fn sent(label: &str, request: &str, payload: serde_json::Value) -> Action {
    Action {
        payload: payload.to_string(),
        ..action(label, request, None)
    }
}

fn move_button(label: &str, name: &str, to: Side, now: bool, backup: bool) -> Action {
    Action {
        confirm: (to == Side::Laptop && !backup).then(|| no_backup_question(name)),
        ..sent(
            label,
            "move-from-row",
            json!({ "name": name, "to": to, "now": now, "backup": backup, "asked": null }),
        )
    }
}

fn use_copy(label: &str, name: &str, side: Side) -> Action {
    Action {
        confirm: (side == Side::Cloud).then(|| {
            format!("Use the cloud copy of {name}? A cloud sandbox costs money while it runs.")
        }),
        ..sent(label, "use-copy", json!({ "name": name, "side": side }))
    }
}

fn refresh() -> Action {
    action("Refresh", "refresh", None)
}

fn new_sandbox(front: Option<&str>) -> Option<Action> {
    front.map(|terminal| Action {
        strm: Some(terminal.to_owned()),
        ..action(NEW_SANDBOX, "new-sandbox", None)
    })
}

fn step_said(making: &Making) -> String {
    let how = if making.source == crate::making::UPLOAD {
        format!("uploading {}", making.folder)
    } else {
        format!("cloning {}", making.source)
    };
    let step = match making.step.as_deref() {
        Some(crate::making::BASELINE_STEP) => "making its baseline commit".to_owned(),
        Some(crate::making::RUNTIME) => "installing Node and Claude's adapter".to_owned(),
        _ => how,
    };
    format!("{} · {step}", side_label(making.side))
}

fn makes(shown: &Shown) -> Vec<Block> {
    let mut rows: Vec<Block> = shown
        .makes
        .iter()
        .map(|making| {
            Block::Row(Row {
                tone: Some(Tone::Info),
                label: format!("Making {}", making.name),
                detail: Some(step_said(making)),
                panel: None,
                at: None,
            })
        })
        .collect();
    rows.extend(shown.make_failures.iter().map(|failure| {
        Block::Row(Row {
            tone: Some(Tone::Bad),
            label: format!("Couldn't make {}", failure.name),
            detail: Some(failure.reason.clone()),
            panel: None,
            at: None,
        })
    }));
    rows
}

pub fn front_terminal(here: &Here) -> Option<&str> {
    making::front_terminal(here).map(|panel| panel.panel.as_str())
}

fn agent_named(agent: &str) -> String {
    match agent {
        "claude" => "Claude".to_owned(),
        "codex" => "Codex".to_owned(),
        "shell" => "a shell".to_owned(),
        other => other.to_owned(),
    }
}

fn detail(sandbox: &Sandbox) -> String {
    let mut said = vec![sandbox.state.clone()];
    said.push(match &sandbox.network {
        Some(network) => format!("network {network}"),
        None => "network unknown".to_owned(),
    });
    if sandbox.agent != CLAUDE {
        said.push(format!("made for {}", agent_named(&sandbox.agent)));
    }
    said.join(" · ")
}

fn badges(sandbox: &Sandbox) -> Vec<Badge> {
    let mut badges = vec![Badge {
        text: side_label(sandbox.side).to_owned(),
        tone: None,
        color: Some(
            match sandbox.side {
                Side::Laptop => "blue",
                Side::Cloud => "purple",
            }
            .to_owned(),
        ),
    }];
    if let Some(at) = &sandbox.stops_at {
        badges.push(Badge {
            text: format!("stops at {at}"),
            tone: Some(if sandbox.stops_soon {
                Tone::Warn
            } else {
                Tone::Idle
            }),
            color: None,
        });
    }
    badges
}

fn actions(sandbox: &Sandbox, front: Option<&str>, used: bool, movable: bool) -> Vec<Action> {
    let name = Some(sandbox.name.as_str());
    let mut actions = Vec::new();
    if sandbox.agent == CLAUDE {
        if let Some(terminal) = front {
            actions.push(Action {
                strm: Some(terminal.to_owned()),
                ..action("Use in this terminal", "use-sandbox", name)
            });
        }
        actions.push(action("Open a terminal for it", "open-in-sandbox", name));
    }
    if sandbox.state == "running" {
        actions.push(Action {
            confirm: used.then(|| {
                format!(
                    "Stop {}? Claude stops working in the terminals using it, and its files are kept.",
                    sandbox.name
                )
            }),
            ..action("Stop", "stop-sandbox", name)
        });
    } else {
        actions.push(action("Start", "start-sandbox", name));
    }
    if movable {
        actions.push(match sandbox.side {
            Side::Laptop => {
                move_button("Move to the cloud", &sandbox.name, Side::Cloud, false, true)
            }
            Side::Cloud => move_button(
                "Move to the laptop",
                &sandbox.name,
                Side::Laptop,
                false,
                true,
            ),
        });
    }
    actions.push(action("Bring back", "bring-back", name));
    actions.push(Action {
        confirm: Some(format!(
            "Remove {}? Claude's sessions in it end first. DS9 backs up its work by pushing it, and keeps the sandbox if it can't.",
            sandbox.name
        )),
        ..action("Remove…", "remove-sandbox", name)
    });
    actions
}

fn open_patch(path: &str) -> Action {
    Action {
        label: "Open".to_owned(),
        request: "mozaic:file/open".to_owned(),
        payload: json!({ "path": path, "beside": null }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn brought_row(brought: &BroughtBack, folder: Option<&str>) -> ListEntry {
    let (detail, actions) = match brought.kind.as_str() {
        BRANCH => (
            match folder {
                Some(folder) => format!("on {} in {folder}", brought.r#where),
                None => format!("on {}", brought.r#where),
            },
            Vec::new(),
        ),
        PATCH => (brought.r#where.clone(), vec![open_patch(&brought.r#where)]),
        NOTHING => ("nothing new to bring back".to_owned(), Vec::new()),
        _ => (brought.r#where.clone(), Vec::new()),
    };
    ListEntry {
        actions,
        ..entry(Row {
            tone: Some(Tone::Ok),
            label: "Work brought back".to_owned(),
            detail: Some(detail),
            panel: None,
            at: None,
        })
    }
}

fn work_rows(work: &Work) -> Vec<ListEntry> {
    let mut rows = Vec::new();
    let busy = [
        (work.bringing, "Bringing its work back…"),
        (work.removing, "Removing…"),
    ];
    for (running, label) in busy {
        if running {
            rows.push(entry(Row {
                tone: Some(Tone::Info),
                label: label.to_owned(),
                detail: None,
                panel: None,
                at: None,
            }));
        }
    }
    if let Some(brought) = work.brought {
        rows.push(brought_row(brought, work.folder));
    }
    if let Some(refused) = work.refused {
        rows.push(entry(Row {
            tone: Some(Tone::Bad),
            label: refused.label.clone(),
            detail: Some(refused.reason.clone()),
            panel: None,
            at: None,
        }));
    }
    rows
}

fn noted(tone: Tone, label: String, detail: Option<String>, actions: Vec<Action>) -> ListEntry {
    ListEntry {
        actions,
        ..entry(Row {
            tone: Some(tone),
            label,
            detail,
            panel: None,
            at: None,
        })
    }
}

fn failed_rows(moved: &MoveState, reason: String) -> Vec<ListEntry> {
    let name = moved.sandbox.as_str();
    let to = there(moved.to);
    let retry = move_button("Retry", name, moved.to, false, true);
    let row = match moved.trouble {
        Some(MoveTrouble::NoBackup) => noted(
            Tone::Bad,
            "Couldn't back it up, so it didn't move".to_owned(),
            Some(reason),
            vec![
                move_button(
                    "Move without backup (its files travel with it)",
                    name,
                    moved.to,
                    false,
                    false,
                ),
                retry,
            ],
        ),
        Some(MoveTrouble::BothKept) => noted(
            Tone::Bad,
            format!("The move to {to} failed after copying: both copies are kept"),
            Some(reason),
            vec![use_copy(
                &format!("Use the {} copy", side_name(moved.from)),
                name,
                moved.from,
            )],
        ),
        Some(MoveTrouble::Unsure) => noted(
            Tone::Warn,
            "The move may have happened: pick the copy to use".to_owned(),
            Some(reason),
            Vec::new(),
        ),
        _ => noted(
            Tone::Bad,
            format!("Didn't move to {to}"),
            Some(reason),
            vec![retry],
        ),
    };
    vec![row]
}

fn move_rows(moved: &MoveState) -> Vec<ListEntry> {
    let name = moved.sandbox.as_str();
    let to = there(moved.to);
    match moved.stage {
        MoveStage::Asked => vec![noted(
            Tone::Warn,
            format!("Asked to move to {to}"),
            Some(cost_question(name)),
            vec![
                Action {
                    payload: json!({
                        "name": name, "to": moved.to, "now": false, "backup": true, "asked": moved.asked
                    })
                    .to_string(),
                    ..action("Move to the cloud", "move-from-row", None)
                },
                action("Don't move", "cancel-move", Some(name)),
            ],
        )],
        MoveStage::Planned => vec![noted(
            Tone::Info,
            "Moves when Claude finishes".to_owned(),
            Some(format!("to {to}")),
            vec![
                move_button("Move now", name, moved.to, true, moved.backup),
                action("Cancel", "cancel-move", Some(name)),
            ],
        )],
        MoveStage::Moving => vec![noted(
            Tone::Info,
            format!("Moving to {to}…"),
            None,
            Vec::new(),
        )],
        MoveStage::Checking => vec![noted(
            Tone::Info,
            format!("Moved to {to}"),
            Some("Checking Claude can sign in there".to_owned()),
            Vec::new(),
        )],
        MoveStage::Done => {
            let mut rows = Vec::new();
            if !moved.warnings.is_empty() {
                rows.push(noted(
                    Tone::Warn,
                    format!("DS9 warned when it moved to {to}"),
                    Some(moved.warnings.join(" · ")),
                    Vec::new(),
                ));
            }
            if moved.signed_in == Some(false) {
                let said = moved.said.as_deref().unwrap_or_default();
                rows.push(noted(
                    Tone::Warn,
                    format!("Claude isn't signed in for DS9 in {to}"),
                    Some(format!("ds9 login signs it in. It said: {said}")),
                    Vec::new(),
                ));
            }
            rows
        }
        MoveStage::Failed => failed_rows(moved, moved.reason.clone().unwrap_or_default()),
    }
}

fn check(tone: Tone, label: &str, detail: Option<String>) -> Check {
    Check {
        tone,
        label: label.to_owned(),
        detail,
        chips: Vec::new(),
    }
}

fn steps(moved: &MoveState) -> Vec<Check> {
    let moving = moved.stage == MoveStage::Moving;
    let done = |label: &str, detail: Option<String>| {
        check(if moving { Tone::Idle } else { Tone::Ok }, label, detail)
    };
    let backing = if !moved.backup {
        check(
            Tone::Idle,
            "Backing up",
            Some("skipped: its files travel with it".to_owned()),
        )
    } else if moving {
        check(Tone::Info, "Backing up", None)
    } else if moved.backed_up.is_empty() {
        check(Tone::Ok, "Backing up", Some("nothing needed it".to_owned()))
    } else {
        check(Tone::Ok, "Backing up", Some(moved.backed_up.join(", ")))
    };
    let moving_check = if moving {
        check(Tone::Info, "Moving", Some("ds9 move is running".to_owned()))
    } else {
        check(Tone::Ok, "Moving", None)
    };
    let reattaching = if moving {
        check(Tone::Idle, "Reattaching", None)
    } else {
        check(
            Tone::Info,
            "Reattaching",
            Some("Claude's sessions carry on there; checking Claude can sign in".to_owned()),
        )
    };
    vec![
        backing,
        moving_check,
        done(
            "Arriving",
            (!moving).then(|| format!("ready in {}", there(moved.to))),
        ),
        reattaching,
    ]
}

fn moving_blocks(shown: &Shown) -> Vec<Block> {
    shown
        .moves
        .values()
        .filter(|moved| matches!(moved.stage, MoveStage::Moving | MoveStage::Checking))
        .flat_map(|moved| {
            [
                Block::Row(Row {
                    tone: Some(Tone::Info),
                    label: format!("Moving {} to {}", moved.sandbox, there(moved.to)),
                    detail: None,
                    panel: None,
                    at: None,
                }),
                Block::Checklist(Checklist {
                    checks: steps(moved),
                }),
            ]
        })
        .collect()
}

fn entry(row: Row) -> ListEntry {
    ListEntry {
        row,
        actions: Vec::new(),
        key: None,
        glyph: None,
        color: None,
        current: false,
        open: None,
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: None,
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: Vec::new(),
        group: None,
        mark: None,
    }
}

fn tone(state: &str) -> Tone {
    match state {
        "running" => Tone::Ok,
        "stopped" => Tone::Idle,
        _ => Tone::Info,
    }
}

fn copies(shown: &Shown, name: &str) -> usize {
    shown
        .sandboxes
        .unwrap_or_default()
        .iter()
        .filter(|each| each.name == name)
        .count()
}

fn owns_move(sandbox: &Sandbox, shown: &Shown, moved: &MoveState) -> bool {
    sandbox.side == moved.from
        || !shown
            .sandboxes
            .unwrap_or_default()
            .iter()
            .any(|each| each.name == sandbox.name && each.side == moved.from)
}

fn rows(sandbox: &Sandbox, shown: &Shown, front: Option<&str>) -> Vec<ListEntry> {
    let users: Vec<&TerminalUse> = shown
        .in_use
        .iter()
        .filter(|used| used.sandbox == sandbox.name)
        .collect();
    let work = (shown.work)(&sandbox.name);
    let moved = work.moved;
    let settled = moved.is_none_or(|moved| !active(moved.stage) && !picking(moved.trouble));
    let movable = settled && !work.bringing && !work.removing && copies(shown, &sandbox.name) == 1;
    let mut actions = actions(sandbox, front, !users.is_empty(), movable);
    if moved.is_some_and(|moved| moved.stage == MoveStage::Failed && picking(moved.trouble)) {
        actions.insert(0, use_copy("Use this copy", &sandbox.name, sandbox.side));
    }
    let mut rows = vec![ListEntry {
        actions,
        key: Some(format!("{}:{}", sandbox.name, side_label(sandbox.side))),
        badges: badges(sandbox),
        ..entry(Row {
            tone: Some(tone(&sandbox.state)),
            label: sandbox.name.clone(),
            detail: Some(detail(sandbox)),
            panel: None,
            at: None,
        })
    }];
    rows.extend(users.into_iter().map(|used| ListEntry {
        mark: Some(if used.working {
            RunState::Working
        } else {
            RunState::Idle
        }),
        ..entry(Row {
            tone: None,
            label: "Terminal".to_owned(),
            detail: Some(if used.working {
                "Claude is working".to_owned()
            } else {
                "Claude is idle".to_owned()
            }),
            panel: Some(used.terminal.clone()),
            at: None,
        })
    }));
    rows.extend(work_rows(&work));
    if let Some(moved) = moved.filter(|moved| owns_move(sandbox, shown, moved)) {
        rows.extend(move_rows(moved));
    }
    if let Some(reason) = shown.failures.get(&sandbox.name) {
        rows.push(entry(Row {
            tone: Some(Tone::Bad),
            label: "Claude couldn't start".to_owned(),
            detail: Some(reason.clone()),
            panel: None,
            at: None,
        }));
    }
    rows
}

pub fn section(shown: &Shown, here: &Here) -> Vec<Block> {
    let front = front_terminal(here);
    let Some(sandboxes) = shown.sandboxes else {
        let mut blocks = makes(shown);
        blocks.extend(match shown.failed {
            Some(reason) => failed(reason),
            None => vec![Block::Text {
                value: "Listing your sandboxes…".to_owned(),
            }],
        });
        return blocks;
    };
    let mut blocks = Vec::new();
    if let Some(reason) = shown.failed {
        blocks.extend(failed(reason));
    }
    blocks.extend(makes(shown));
    blocks.extend(moving_blocks(shown));
    if sandboxes.is_empty() {
        let (detail, action) = match new_sandbox(front) {
            Some(new) => (
                "Make one from the folder of the terminal in front, or with ds9 create.",
                new,
            ),
            None => ("Make one with ds9 create, then refresh.", refresh()),
        };
        blocks.push(Block::Empty(EmptyState {
            icon: Some("box".to_owned()),
            title: "No sandboxes".to_owned(),
            detail: Some(detail.to_owned()),
            action: Some(action),
        }));
        return blocks;
    }
    blocks.push(Block::Section(SectionHeading {
        title: "Your sandboxes".to_owned(),
        count: Some(sandboxes.len().to_string()),
        folds: None,
        closed: None,
        sort: None,
        actions: new_sandbox(front).into_iter().chain([refresh()]).collect(),
    }));
    blocks.push(Block::Listing(Listing {
        entries: sandboxes
            .iter()
            .flat_map(|sandbox| rows(sandbox, shown, front))
            .collect(),
        grouping: Grouping::AsGiven,
        fold_in_front: false,
        empty: None,
        reorder: None,
        stacked: Some(true),
    }));
    blocks
}

fn failed(reason: &str) -> Vec<Block> {
    vec![
        Block::Row(Row {
            tone: Some(Tone::Bad),
            label: "Couldn't list your sandboxes".to_owned(),
            detail: Some(reason.to_owned()),
            panel: None,
            at: None,
        }),
        Block::Action(refresh()),
    ]
}
