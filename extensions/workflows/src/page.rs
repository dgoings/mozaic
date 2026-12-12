use mozaic_ui::{
    Action, Badge, Block, ChoiceOption, Does, EmptyState, Entry, Form, FormField, FormInput,
    Grouping, Header, Item, ListEntry, Listing, PickOption, Picks, Row, SectionHeading, Sent,
    Split, Tone,
};
use serde_json::{Value, json};

use crate::folds::Held;
use crate::limits::{MOST_CONDITIONS, MOST_STEPS};
use crate::mozaic_workflows::{
    Condition, Draft, DraftStep, Op, PACKAGE, Run, ScheduleTrigger, Severity, Step, StepKind,
    Trigger, TriggerDoc, Weekday, WhenKind, Workflow,
};
use crate::time::moment;
use crate::triggers::CURATED;
use crate::words::{
    fact_words, first_sentence, last_words, mark_of, started_by, took, trigger_words,
};

const SHOWN_RUNS: usize = 5;
const SHOWN_VERSIONS: usize = 10;
const FACT_LABEL: usize = 90;

pub struct View<'a> {
    pub held: &'a [Held],
    pub opened: Option<&'a str>,
    pub draft: &'a Draft,
    pub triggers: &'a [TriggerDoc],
    pub offset: i32,
    pub folder: Option<String>,
}

enum Target<'a> {
    Fresh,
    Saved(&'a Held),
}

fn action(label: &str, request: &str, payload: Value, confirm: Option<&str>) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: payload.to_string(),
        strm: None,
        confirm: confirm.map(str::to_owned),
    }
}

fn sent(request: &str, payload: Value) -> Sent {
    Sent {
        request: request.to_owned(),
        payload: payload.to_string(),
    }
}

fn entry(row: Row, actions: Vec<Action>, key: &str) -> ListEntry {
    ListEntry {
        row,
        actions,
        key: Some(key.to_owned()),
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

fn listing(entries: Vec<ListEntry>, empty: &str) -> Block {
    Block::Listing(Listing {
        entries,
        grouping: Grouping::AsGiven,
        fold_in_front: false,
        empty: Some(empty.to_owned()),
        reorder: None,
        stacked: Some(true),
    })
}

fn heading(title: &str, count: String, actions: Vec<Action>) -> Block {
    Block::Section(SectionHeading {
        title: title.to_owned(),
        count: Some(count),
        folds: None,
        closed: None,
        sort: None,
        actions,
    })
}

fn badge(text: &str, tone: Tone) -> Badge {
    Badge {
        text: text.to_owned(),
        tone: Some(tone),
        color: None,
    }
}

fn plain_row(label: String, detail: Option<String>, tone: Option<Tone>) -> Row {
    Row {
        tone,
        label,
        detail,
        panel: None,
        at: None,
    }
}

fn prompted<'a>(held: &'a Held, run: &Run) -> Option<&'a String> {
    held.prompted
        .iter()
        .find(|(kept, _)| *kept == run.id)
        .map(|(_, panel)| panel)
}

fn last_step_at(run: &Run) -> Option<u64> {
    run.steps.last().map(|step| step.at.0)
}

fn switch_action(held: &Held) -> Action {
    let workflow = held.latest();
    match (&held.paused, workflow.on) {
        (Some(_), _) => action(
            "Resume",
            "switch",
            json!({"id": workflow.id, "on": true}),
            None,
        ),
        (None, true) => action(
            "Turn off",
            "switch",
            json!({"id": workflow.id, "on": false}),
            None,
        ),
        (None, false) => action(
            "Turn on",
            "switch",
            json!({"id": workflow.id, "on": true}),
            None,
        ),
    }
}

fn menu_entry(action: &Action) -> Entry {
    Entry {
        label: action.label.clone(),
        description: None,
        current: false,
        does: Does::Request(Sent {
            request: action
                .request
                .rsplit_once('/')
                .map_or(action.request.clone(), |(_, name)| name.to_owned()),
            payload: action.payload.clone(),
        }),
        fold: None,
    }
}

fn state_badge(held: &Held) -> Badge {
    match (&held.paused, held.latest().on) {
        (Some(_), _) => badge("Paused", Tone::Warn),
        (None, true) => badge("On", Tone::Ok),
        (None, false) => badge("Off", Tone::Idle),
    }
}

fn live_row(view: &View, held: &Held) -> ListEntry {
    let workflow = held.latest();
    let (tone, last) = last_words(held.runs.last());
    let at = held
        .runs
        .last()
        .map(|run| {
            format!(
                ", {}",
                moment(i64::try_from(run.started.0).unwrap_or(0), view.offset)
            )
        })
        .unwrap_or_default();
    let why = held
        .paused
        .as_ref()
        .map(|why| format!("Paused, {why} · "))
        .unwrap_or_default();
    let detail = format!(
        "{why}{} · Last run: {last}{at}",
        trigger_words(&workflow.when)
    );
    let mut row = entry(
        Row {
            tone: Some(if held.paused.is_some() {
                Tone::Warn
            } else {
                tone
            }),
            label: workflow.name.clone(),
            detail: Some(detail),
            panel: held
                .runs
                .last()
                .and_then(|run| prompted(held, run))
                .cloned(),
            at: None,
        },
        held.paused
            .as_ref()
            .map(|_| vec![switch_action(held)])
            .unwrap_or_default(),
        &workflow.id,
    );
    row.menu = vec![
        menu_entry(&action(
            "Run now",
            "run-now",
            json!({"id": workflow.id}),
            None,
        )),
        menu_entry(&switch_action(held)),
    ];
    row.open = Some(action("Open", "open", json!({"id": workflow.id}), None));
    row.current = view.opened == Some(workflow.id.as_str());
    row.mark = mark_of(held.runs.last());
    row.badges = vec![state_badge(held)];
    row
}

fn removed_row(held: &Held) -> ListEntry {
    let workflow = held.latest();
    entry(
        plain_row(
            workflow.name.clone(),
            Some(format!(
                "{} version{} kept",
                held.versions.len(),
                if held.versions.len() == 1 { "" } else { "s" }
            )),
            Some(Tone::Idle),
        ),
        vec![action(
            "Restore",
            "restore",
            json!({"id": workflow.id, "version": workflow.version}),
            None,
        )],
        &workflow.id,
    )
}

fn list_side(view: &View) -> Vec<Block> {
    let live: Vec<ListEntry> = view
        .held
        .iter()
        .filter(|held| !held.removed())
        .map(|held| live_row(view, held))
        .collect();
    let removed: Vec<ListEntry> = view
        .held
        .iter()
        .filter(|held| held.removed())
        .map(removed_row)
        .collect();
    vec![
        heading(
            "Workflows",
            live.len().to_string(),
            vec![action("New workflow", "open", json!({"id": ""}), None)],
        ),
        listing(live, "No workflows yet"),
        heading("Removed", removed.len().to_string(), Vec::new()),
        listing(removed, "Nothing removed"),
    ]
}

fn target<'a>(view: &View<'a>) -> Option<Target<'a>> {
    match view.opened? {
        "" => Some(Target::Fresh),
        id => view
            .held
            .iter()
            .find(|held| !held.removed() && held.id() == id)
            .map(Target::Saved),
    }
}

fn kind_text(kind: WhenKind) -> &'static str {
    match kind {
        WhenKind::Schedule => "Schedule",
        WhenKind::Event => "Event",
        WhenKind::Manual => "Manual",
    }
}

fn when_name(kind: WhenKind) -> &'static str {
    match kind {
        WhenKind::Schedule => "schedule",
        WhenKind::Event => "event",
        WhenKind::Manual => "manual",
    }
}

fn when_hint(kind: WhenKind) -> &'static str {
    match kind {
        WhenKind::Schedule => "At a time on some days, or every so many minutes",
        WhenKind::Event => "When a fact is recorded, such as a command finishing",
        WhenKind::Manual => "Only when you run it",
    }
}

fn when_menu(draft: &Draft) -> Vec<Entry> {
    [WhenKind::Schedule, WhenKind::Event, WhenKind::Manual]
        .into_iter()
        .map(|kind| Entry {
            label: kind_text(kind).to_owned(),
            description: Some(when_hint(kind).to_owned()),
            current: draft.when == kind,
            does: Does::Request(sent("draft-when", json!({"when": when_name(kind)}))),
            fold: None,
        })
        .collect()
}

fn add_menu() -> Vec<Entry> {
    let step = |label: &str, description: &str, kind: &str| Entry {
        label: label.to_owned(),
        description: Some(description.to_owned()),
        current: false,
        does: Does::Request(sent("add-step", json!({"kind": kind, "request": null}))),
        fold: None,
    };
    vec![
        step(
            "Prompt an agent",
            "Asks your agent in a terminal the workflow keeps",
            "prompt",
        ),
        step("Raise a signal", "Puts a line in your Inbox", "signal"),
        Entry {
            label: "Send a request".to_owned(),
            description: None,
            current: false,
            does: Does::Heading,
            fold: None,
        },
    ]
}

fn step_words(step: &DraftStep) -> String {
    match (step.kind, &step.request) {
        (StepKind::Prompt, _) => "Prompt an agent".to_owned(),
        (StepKind::Signal, _) => "Raise a signal".to_owned(),
        (StepKind::Request, Some(kind)) => format!("Send {kind}"),
        (StepKind::Request, None) => "Send a request".to_owned(),
    }
}

fn shape_block(view: &View) -> Block {
    let draft = view.draft;
    let mut when = entry(
        plain_row(
            "When".to_owned(),
            Some(when_hint(draft.when).to_owned()),
            None,
        ),
        Vec::new(),
        "when",
    );
    when.controls = vec![Item {
        text: kind_text(draft.when).to_owned(),
        detail: None,
        tone: None,
        menu: when_menu(draft),
        more: None,
        placing: None,
    }];
    let mut rows = vec![when];
    let last = draft.steps.len();
    for (at, step) in draft.steps.iter().enumerate() {
        let mut row = entry(
            plain_row(format!("Step {}", at + 1), Some(step_words(step)), None),
            Vec::new(),
            &format!("step-{}", at + 1),
        );
        if at + 1 == last {
            row.actions = vec![action("Remove", "remove-step", json!({}), None)];
        }
        rows.push(row);
    }
    let mut steps = entry(
        plain_row(
            "Steps".to_owned(),
            Some(format!("{} of {MOST_STEPS}", draft.steps.len())),
            None,
        ),
        Vec::new(),
        "steps",
    );
    if draft.steps.len() < MOST_STEPS {
        steps.controls = vec![Item {
            text: "Add a step".to_owned(),
            detail: None,
            tone: None,
            menu: add_menu(),
            more: Some("request-choices".to_owned()),
            placing: None,
        }];
    }
    rows.push(steps);
    Block::Listing(Listing {
        entries: rows,
        grouping: Grouping::AsGiven,
        fold_in_front: false,
        empty: None,
        reorder: None,
        stacked: Some(false),
    })
}

fn line(name: &str, label: &str, placeholder: &str, value: &str) -> FormField {
    FormField {
        name: name.to_owned(),
        label: label.to_owned(),
        input: FormInput::Line {
            value: placeholder.to_owned(),
        },
        value: value.to_owned(),
        segmented: None,
    }
}

fn lines(name: &str, label: &str, placeholder: &str, value: &str) -> FormField {
    FormField {
        name: name.to_owned(),
        label: label.to_owned(),
        input: FormInput::Lines {
            value: placeholder.to_owned(),
        },
        value: value.to_owned(),
        segmented: None,
    }
}

fn choice(name: &str, label: &str, options: Vec<ChoiceOption>, value: &str) -> FormField {
    FormField {
        name: name.to_owned(),
        label: label.to_owned(),
        input: FormInput::Choice { value: options },
        value: value.to_owned(),
        segmented: None,
    }
}

fn days_field(days: &[Weekday]) -> FormField {
    let option = |value: &str, label: &str| PickOption {
        value: value.to_owned(),
        label: label.to_owned(),
        description: None,
    };
    FormField {
        name: "days".to_owned(),
        label: "Days (none means every day)".to_owned(),
        input: FormInput::Picks(Picks {
            options: vec![
                option("monday", "Mon"),
                option("tuesday", "Tue"),
                option("wednesday", "Wed"),
                option("thursday", "Thu"),
                option("friday", "Fri"),
                option("saturday", "Sat"),
                option("sunday", "Sun"),
            ],
            many: true,
        }),
        value: serde_json::to_string(days).unwrap_or_else(|_| "[]".to_owned()),
        segmented: None,
    }
}

fn schedule_fields(saved: Option<&Workflow>) -> Vec<FormField> {
    let (time, days, every) = match saved.map(|workflow| &workflow.when) {
        Some(Trigger::Schedule {
            value: ScheduleTrigger::Daily(rule),
        }) => (rule.time.clone(), rule.days.clone(), String::new()),
        Some(Trigger::Schedule {
            value: ScheduleTrigger::Every { value },
        }) => (String::new(), Vec::new(), value.to_string()),
        _ => (String::new(), Vec::new(), String::new()),
    };
    vec![
        days_field(&days),
        line(
            "time",
            "Time (this computer's, such as 07:00)",
            "07:00",
            &time,
        ),
        line(
            "every",
            "Or every so many minutes (5 to 10080), with no time",
            "30",
            &every,
        ),
    ]
}

fn op_word(op: Op) -> &'static str {
    match op {
        Op::Equals => "equals",
        Op::NotEquals => "not-equals",
        Op::Contains => "contains",
        Op::StartsWith => "starts-with",
    }
}

fn condition_line(condition: &Condition) -> String {
    format!(
        "{} {} {}",
        condition.path,
        op_word(condition.op),
        condition.value
    )
}

fn fact_options(view: &View, saved: Option<&str>) -> Vec<ChoiceOption> {
    let docs: Vec<TriggerDoc> = if view.triggers.is_empty() {
        CURATED
            .iter()
            .map(|curated| TriggerDoc {
                r#type: curated.kind(),
                doc: None,
                fields: Vec::new(),
                text: Vec::new(),
                offered: true,
            })
            .collect()
    } else {
        view.triggers.to_vec()
    };
    docs.into_iter()
        .filter(|doc| doc.offered || saved == Some(doc.r#type.as_str()))
        .map(|doc| ChoiceOption {
            label: match &doc.doc {
                Some(text) => first_sentence(text, FACT_LABEL),
                None => fact_words(&doc.r#type),
            },
            value: doc.r#type,
        })
        .collect()
}

fn event_fields(view: &View, saved: Option<&Workflow>) -> Vec<FormField> {
    let (fact, conditions) = match saved.map(|workflow| &workflow.when) {
        Some(Trigger::Fact(fact)) => (Some(fact.r#type.as_str()), fact.conditions.as_slice()),
        _ => (None, [].as_slice()),
    };
    let options = fact_options(view, fact);
    let value = fact
        .map(str::to_owned)
        .or_else(|| options.first().map(|option| option.value.clone()))
        .unwrap_or_default();
    let mut fields = vec![choice("fact", "Starts when", options, &value)];
    for number in 1..=MOST_CONDITIONS {
        fields.push(line(
            &format!("condition{number}"),
            &format!("Only when {number} (field test value)"),
            "exitCode not-equals 0",
            conditions
                .get(number - 1)
                .map(condition_line)
                .as_deref()
                .unwrap_or_default(),
        ));
    }
    fields
}

fn severity_options() -> Vec<ChoiceOption> {
    [
        ("bad", "Needs you"),
        ("warn", "Heads up"),
        ("info", "Info"),
        ("ok", "All good"),
    ]
    .into_iter()
    .map(|(value, label)| ChoiceOption {
        value: value.to_owned(),
        label: label.to_owned(),
    })
    .collect()
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Bad => "bad",
        Severity::Warn => "warn",
        Severity::Info => "info",
        Severity::Ok => "ok",
    }
}

fn step_fields(
    view: &View,
    saved: Option<&Step>,
    number: usize,
    step: &DraftStep,
) -> Vec<FormField> {
    let label = |what: &str| format!("Step {number} · {what}");
    match step.kind {
        StepKind::Prompt => {
            let (text, folder, provider) = match saved {
                Some(Step::Prompt(prompt)) => (
                    prompt.text.as_str(),
                    prompt.folder.as_str(),
                    prompt.provider.as_deref().unwrap_or_default(),
                ),
                _ => ("", "", ""),
            };
            let folder = if folder.is_empty() {
                view.folder.as_deref().unwrap_or_default()
            } else {
                folder
            };
            vec![
                lines(
                    &format!("prompt{number}"),
                    &label("Ask your agent"),
                    "What to ask, such as: Triage my day: what needs me first?",
                    text,
                ),
                line(
                    &format!("folder{number}"),
                    &label("Folder its terminal works in"),
                    "/Users/you/project",
                    folder,
                ),
                line(
                    &format!("provider{number}"),
                    &label("Provider (leave empty to keep the terminal's)"),
                    "claude",
                    provider,
                ),
            ]
        }
        StepKind::Request => {
            let kind = step.request.as_deref().unwrap_or_default();
            let kept = match saved {
                Some(Step::Request(request)) if request.r#type == kind => Some(request),
                _ => None,
            };
            let args = step
                .args
                .as_deref()
                .or(kept.map(|request| request.args.as_str()))
                .unwrap_or("{}");
            let mut fields = vec![lines(
                &format!("args{number}"),
                &label(&format!("{kind} args, JSON")),
                "{}",
                args,
            )];
            if let Some(request) = kept {
                let own = kind.split_once('/').map_or(kind, |(package, _)| package);
                if request.r#stream != own {
                    fields.push(line(
                        &format!("stream{number}"),
                        &label("Stream it is sent to"),
                        own,
                        &request.r#stream,
                    ));
                }
            }
            fields
        }
        StepKind::Signal => {
            let (severity, title) = match saved {
                Some(Step::Signal(signal)) => {
                    (severity_word(signal.severity), signal.title.as_str())
                }
                _ => ("info", ""),
            };
            vec![
                choice(
                    &format!("severity{number}"),
                    &label("Signal"),
                    severity_options(),
                    severity,
                ),
                line(
                    &format!("title{number}"),
                    &label("Signal title"),
                    "What happened",
                    title,
                ),
            ]
        }
    }
}

fn form_block(view: &View, held: Option<&Held>) -> Block {
    let saved = held.map(|held| held.latest());
    let mut fields = vec![line(
        "name",
        "Name",
        "Morning triage",
        saved
            .map(|workflow| workflow.name.as_str())
            .unwrap_or_default(),
    )];
    match view.draft.when {
        WhenKind::Manual => {}
        WhenKind::Schedule => fields.extend(schedule_fields(saved)),
        WhenKind::Event => fields.extend(event_fields(view, saved)),
    }
    for (at, step) in view.draft.steps.iter().enumerate() {
        let kept = saved.and_then(|workflow| workflow.steps.get(at));
        let same = kept.is_some_and(|kept| matches_kind(kept, step));
        fields.extend(step_fields(
            view,
            if same { kept } else { None },
            at + 1,
            step,
        ));
    }
    let id = saved
        .map(|workflow| workflow.id.clone())
        .unwrap_or_default();
    Block::Form(Form {
        fields,
        buttons: vec![action("Save", "edit", json!({"id": id}), None)],
        off: None,
        preview: None,
    })
}

fn matches_kind(step: &Step, draft: &DraftStep) -> bool {
    match (step, draft.kind) {
        (Step::Prompt(_), StepKind::Prompt) | (Step::Signal(_), StepKind::Signal) => true,
        (Step::Request(request), StepKind::Request) => {
            draft.request.as_deref() == Some(request.r#type.as_str())
        }
        _ => false,
    }
}

fn header_block(view: &View, held: Option<&Held>) -> Block {
    let Some(held) = held else {
        return Block::Header(Header {
            title: "New workflow".to_owned(),
            subtitle: Some("Not saved yet".to_owned()),
            description: Some(
                "Say when it starts, add its steps, and Save. Nothing runs until you save it and run it."
                    .to_owned(),
            ),
            glyph: Some("+".to_owned()),
            color: Some("teal".to_owned()),
            icon: None,
            badges: Vec::new(),
            primary: None,
            actions: Vec::new(),
            menu: Vec::new(),
        });
    };
    let workflow = held.latest();
    let primary = match &held.paused {
        Some(_) => switch_action(held),
        None => action("Run now", "run-now", json!({"id": workflow.id}), None),
    };
    let mut actions = Vec::new();
    if held.paused.is_none() {
        actions.push(switch_action(held));
    }
    actions.push(action(
        "Remove",
        "remove",
        json!({"id": workflow.id}),
        Some("Remove this workflow? It stays under Removed, with every version."),
    ));
    let _ = view;
    Block::Header(Header {
        title: workflow.name.clone(),
        subtitle: Some(format!(
            "{} · version {}",
            trigger_words(&workflow.when),
            workflow.version
        )),
        description: held
            .paused
            .as_ref()
            .map(|why| format!("Paused, {why}. Nothing starts it until you resume it.")),
        glyph: Some("⚡".to_owned()),
        color: Some("teal".to_owned()),
        icon: None,
        badges: vec![state_badge(held)],
        primary: Some(primary),
        actions,
        menu: Vec::new(),
    })
}

fn run_row(view: &View, held: &Held, run: &Run) -> ListEntry {
    let (tone, words) = last_words(Some(run));
    let started = moment(i64::try_from(run.started.0).unwrap_or(0), view.offset);
    let mut parts = vec![
        format!("Started {started}"),
        format!("by {}", started_by(run.trigger.as_deref())),
    ];
    if run.outcome.is_some()
        && let Some(taken) = took(run.started.0, last_step_at(run))
    {
        parts.push(taken);
    }
    let mut row = entry(
        Row {
            tone: Some(tone),
            label: capitalised(&words),
            detail: Some(parts.join(" · ")),
            panel: prompted(held, run).cloned(),
            at: None,
        },
        Vec::new(),
        &run.id,
    );
    row.mark = mark_of(Some(run));
    row
}

fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), letters.as_str())
    })
}

fn version_row(held: &Held, version: &Workflow) -> ListEntry {
    let steps = version.steps.len();
    let mut row = entry(
        plain_row(
            format!("Version {}", version.version),
            Some(format!(
                "{} · {} · {steps} step{}",
                version.name,
                trigger_words(&version.when),
                if steps == 1 { "" } else { "s" }
            )),
            None,
        ),
        Vec::new(),
        &format!("v{}", version.version),
    );
    if version.version == held.latest().version {
        row.current = true;
        row.badges = vec![badge("Latest", Tone::Info)];
    } else {
        row.actions = vec![action(
            "Restore",
            "restore",
            json!({"id": version.id, "version": version.version}),
            Some("Restore this version? It is saved again as the newest, and nothing is lost."),
        )];
    }
    row
}

fn history(view: &View, held: &Held) -> Vec<Block> {
    let runs: Vec<ListEntry> = held
        .runs
        .iter()
        .rev()
        .take(SHOWN_RUNS)
        .map(|run| run_row(view, held, run))
        .collect();
    let versions: Vec<ListEntry> = held
        .versions
        .iter()
        .rev()
        .take(SHOWN_VERSIONS)
        .map(|version| version_row(held, version))
        .collect();
    let count = if held.versions.len() > SHOWN_VERSIONS {
        format!("{SHOWN_VERSIONS} of {}", held.versions.len())
    } else {
        held.versions.len().to_string()
    };
    vec![
        heading("Runs", format!("last {SHOWN_RUNS}"), Vec::new()),
        listing(runs, "Hasn't run yet"),
        heading("Versions", count, Vec::new()),
        listing(versions, "No versions kept"),
    ]
}

fn detail(view: &View, target: &Target) -> Vec<Block> {
    let held = match target {
        Target::Fresh => None,
        Target::Saved(held) => Some(*held),
    };
    let mut blocks = vec![
        Block::Back(action("Workflows", "open", json!({"id": null}), None)),
        header_block(view, held),
        shape_block(view),
        form_block(view, held),
    ];
    if let Some(held) = held {
        blocks.extend(history(view, held));
    }
    blocks
}

pub fn blocks(view: &View) -> Vec<Block> {
    let mut blocks = list_side(view);
    let target = target(view);
    blocks.push(Block::Split(Split {
        chosen: target.is_some(),
    }));
    match &target {
        Some(target) => blocks.extend(detail(view, target)),
        None => blocks.push(Block::Empty(EmptyState {
            icon: None,
            title: "Pick a workflow".to_owned(),
            detail: Some(
                "Pick one from the list to change it, run it, or see its runs, or make a new one."
                    .to_owned(),
            ),
            action: Some(action("New workflow", "open", json!({"id": ""}), None)),
        })),
    }
    blocks
}
