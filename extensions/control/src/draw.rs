use mozaic_ui::{
    Action, Badge, Block, EmptyState, Grouping, ListEntry, Listing, Row, RunState, Tone,
};

use crate::mozaic_control::{ActionsKnown, ControlSeen, NeedRow, Severity, ThreadRow, ThreadState};

const AGENT: &str = mozaic_agent::PACKAGE;
const ATTENTION: &str = mozaic_attention::PACKAGE;
const DS9: &str = "mozaic:ds9";
const LAPTOP: &str = "Laptop";
const CLOUD: &str = "Cloud";
const SANDBOX: &str = "sandbox ";
const SIDE: &str = " · ";
const END_QUESTION: &str = "End this session? It will not resume; your next prompt starts a new conversation. To keep the conversation, use Stop.";

fn tone(severity: Severity) -> Tone {
    match severity {
        Severity::Bad => Tone::Bad,
        Severity::Warn => Tone::Warn,
        Severity::Info => Tone::Info,
        Severity::Ok => Tone::Ok,
    }
}

fn button(label: &str, request: String, strm: &str, payload: &str) -> Action {
    Action {
        label: label.to_owned(),
        request,
        payload: payload.to_owned(),
        strm: Some(strm.to_owned()),
        confirm: None,
    }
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

fn need(need: &NeedRow) -> ListEntry {
    let answers = need.actions.iter().map(|action| Action {
        label: action.label.clone(),
        request: action.request.clone(),
        payload: action.payload.clone(),
        strm: Some(action.strm.clone()),
        confirm: None,
    });
    let dismiss = button(
        "Dismiss",
        format!("{ATTENTION}/dismiss"),
        ATTENTION,
        &serde_json::json!({ "source": need.source, "key": need.key }).to_string(),
    );
    ListEntry {
        actions: answers.chain([dismiss]).collect(),
        ..entry(Row {
            tone: Some(tone(need.severity)),
            label: need.title.clone(),
            detail: None,
            panel: need.panel.clone(),
            at: None,
        })
    }
}

fn badge(text: &str, color: &str) -> Badge {
    Badge {
        text: text.to_owned(),
        tone: None,
        color: Some(color.to_owned()),
    }
}

struct Place<'a> {
    badge: String,
    sandbox: Option<&'a str>,
}

fn place(thread: &ThreadRow) -> Place<'_> {
    let Some(said) = thread.place.as_deref() else {
        return Place {
            badge: LAPTOP.to_owned(),
            sandbox: None,
        };
    };
    let Some(rest) = said.strip_prefix(SANDBOX) else {
        return Place {
            badge: said.to_owned(),
            sandbox: None,
        };
    };
    match rest.rsplit_once(SIDE) {
        Some((_, "cloud")) => Place {
            badge: CLOUD.to_owned(),
            sandbox: None,
        },
        Some((name, _)) => Place {
            badge: name.to_owned(),
            sandbox: Some(name),
        },
        None => Place {
            badge: rest.to_owned(),
            sandbox: None,
        },
    }
}

fn label(thread: &ThreadRow) -> &'static str {
    match (thread.state, thread.waiting) {
        (ThreadState::Live, true) => "Waiting on you",
        (ThreadState::Live, false) => "Running",
        (ThreadState::Stopped, _) => "Stopped",
        (ThreadState::Ended, _) => "Ended",
        (ThreadState::Failed, _) => "Failed",
    }
}

fn mark(thread: &ThreadRow) -> RunState {
    match (thread.state, thread.waiting) {
        (ThreadState::Live, true) => RunState::Waiting,
        (ThreadState::Live, false) => RunState::Working,
        (ThreadState::Stopped, _) => RunState::Idle,
        (ThreadState::Ended, _) => RunState::Done,
        (ThreadState::Failed, _) => RunState::Failed,
    }
}

fn detail(thread: &ThreadRow) -> String {
    let since = format!("since {}", thread.since_text);
    match thread.reason.as_deref().filter(|reason| !reason.is_empty()) {
        Some(reason) => format!("{reason} · {since}"),
        None => since,
    }
}

fn thread_actions(thread: &ThreadRow, known: &ActionsKnown, sandbox: Option<&str>) -> Vec<Action> {
    let strm = thread.strm.as_str();
    let live = thread.state == ThreadState::Live;
    let down = matches!(thread.state, ThreadState::Stopped | ThreadState::Failed);
    let mut actions = Vec::new();
    if live && !thread.waiting && known.stop {
        actions.push(button("Stop", format!("{AGENT}/stop-session"), strm, "{}"));
    }
    if down && known.resume {
        actions.push(button(
            "Resume",
            format!("{AGENT}/resume-wanted"),
            strm,
            "{}",
        ));
    }
    let box_name = thread.provider.strip_prefix("ds9/").zip(sandbox);
    if let Some((name, _)) = box_name.filter(|_| known.r#move && (live || down)) {
        actions.push(button(
            "Move to the cloud",
            format!("{DS9}/move-sandbox"),
            DS9,
            &serde_json::json!({ "name": name, "to": "cloud", "now": false }).to_string(),
        ));
    }
    if (live || down) && known.end {
        actions.push(Action {
            confirm: Some(END_QUESTION.to_owned()),
            ..button("End", format!("{AGENT}/end-session"), strm, "{}")
        });
    }
    actions
}

fn thread(thread: &ThreadRow, known: &ActionsKnown) -> ListEntry {
    let place = place(thread);
    ListEntry {
        actions: thread_actions(thread, known, place.sandbox),
        badges: vec![
            badge(&thread.provider_name, "purple"),
            badge(&place.badge, "cyan"),
        ],
        mark: Some(mark(thread)),
        edge: thread.waiting.then_some(Tone::Warn),
        ..entry(Row {
            tone: None,
            label: label(thread).to_owned(),
            detail: Some(detail(thread)),
            panel: Some(thread.strm.clone()),
            at: None,
        })
    }
}

fn counts(threads: &[ThreadRow]) -> Option<String> {
    let waiting = threads.iter().filter(|each| each.waiting).count();
    let running = threads
        .iter()
        .filter(|each| each.state == ThreadState::Live && !each.waiting)
        .count();
    let stopped = threads
        .iter()
        .filter(|each| each.state == ThreadState::Stopped)
        .count();
    let parts: Vec<String> = [
        (running, "running"),
        (stopped, "stopped"),
        (waiting, "waiting on you"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("{count} {what}"))
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn listing(entries: Vec<ListEntry>, grouping: Grouping, stacked: bool) -> Block {
    Block::Listing(Listing {
        entries,
        grouping,
        fold_in_front: false,
        empty: None,
        reorder: None,
        stacked: stacked.then_some(true),
    })
}

fn nothing(icon: &str, title: &str, detail: &str) -> Block {
    Block::Empty(EmptyState {
        icon: Some(icon.to_owned()),
        title: title.to_owned(),
        detail: Some(detail.to_owned()),
        action: None,
    })
}

pub fn blocks(seen: &ControlSeen, known: &ActionsKnown) -> Vec<Block> {
    let mut blocks = vec![Block::Heading {
        value: "Needs you".to_owned(),
    }];
    if seen.needs.is_empty() {
        blocks.push(nothing(
            "bell",
            "Nothing needs you",
            "A question from Claude, or a build or test that failed, waits here until you answer it.",
        ));
    } else {
        let entries = seen.needs.iter().map(need).collect();
        blocks.push(listing(entries, Grouping::AsGiven, true));
    }
    blocks.push(Block::Heading {
        value: "Sessions".to_owned(),
    });
    if seen.threads.is_empty() {
        blocks.push(nothing(
            "claude",
            "No agent sessions",
            "Ask an agent something in a terminal and its session shows here.",
        ));
        return blocks;
    }
    let entries = seen
        .threads
        .iter()
        .map(|each| thread(each, known))
        .collect();
    blocks.push(listing(entries, Grouping::ByWorkspace, true));
    if let Some(counts) = counts(&seen.threads) {
        blocks.push(Block::Text { value: counts });
    }
    blocks
}
