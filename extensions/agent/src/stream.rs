use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;

use crate::mozaic_agent::{
    Answer, Ask, Attachment, ContentRef, PACKAGE, Part, Question, QuestionAnswer, Subagent,
    SubagentState, Tool, Turn, TurnQuestion, TurnStatus,
};

use crate::excerpt::excerpt_label;
use crate::marks::{Failure, Mark, Restarts};
use crate::names;
use crate::opened::Notes;
use crate::pictures;
use crate::questions;
use crate::restart;
use crate::runs::{Counts, Kept, Run};
use mozaic_ui::{
    Action, Banner, Block, Diff, Does, Entry, Fact, Facts, FoldedRun, FoldedText, Form, FormField,
    FormInput, Image, Opening, Pages, PickOption, Picks, Prose, Sent, Step, StepButton, StepText,
    StepTuning, Steps, StreamDivider, StreamEntry, StreamItem, Streaming, Tone,
};
use mozaic_wit_json::U64;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const SIGN: &str = "@";
const ON_ITS_OWN: &str = "On its own";
const TEXT_STREAMED: &str = "text-streamed";
const ANSWER_QUESTION: &str = "answer-question";
const CHANGE_ANSWER: &str = "change-answer";
const QUESTION: &str = "Question";
const SUBAGENT_TEXT: &str = "subagent-text";
const RUN_STEPS: &str = "run-steps";
const RESOLVE_PATH: &str = "resolve-path";
const SHOWN_STEPS: usize = 100;
const MOZAIC_SIGN: &str = "Mozaic";
const CARRY_TITLE: &str = "Carry on where you left off";
const TOLD_ABOUT: &str = "told the agent why it stopped and what didn't finish";
const CARRY_ON_NOW: &str = "carry-on-now";
const CANCEL_CARRY_ON: &str = "cancel-carry-on";
const START_FRESH: &str = "start-fresh";
const RETRY_START: &str = "retry-start";

pub type Changed = HashMap<String, QuestionAnswer>;

enum Section<'a> {
    Text(&'a str),
    Steered(&'a str),
    Run(usize, &'a Run),
    Subagent(&'a str),
}

fn sent(request: &str, payload: &Value) -> Sent {
    Sent {
        request: request.to_owned(),
        payload: payload.to_string(),
    }
}

fn sections<'a>(parts: &'a [Part], runs: &'a [Run]) -> Vec<Section<'a>> {
    let mut out: Vec<Section<'a>> = Vec::new();
    let mut runs = runs.iter().enumerate().peekable();
    let mut at = 0;
    while let Some(part) = parts.get(at) {
        if let Some((index, run)) = runs.next_if(|(_, run)| run.start == at) {
            out.push(Section::Run(index, run));
            at = run.end.max(at + 1);
            continue;
        }
        match part {
            Part::Steered { value } => out.push(Section::Steered(value)),
            Part::Subagent { value } => out.push(Section::Subagent(value)),
            Part::Text { value } if !value.trim().is_empty() => out.push(Section::Text(value)),
            Part::Text { .. } | Part::Tool { .. } => {}
        }
        at += 1;
    }
    out
}

fn asking<'a>(turn: &'a Turn, id: &str) -> Option<&'a Ask> {
    turn.asking.iter().find(|ask| ask.tool == id)
}

fn questioning(turn: &Turn, tool: &str) -> bool {
    turn.questions
        .iter()
        .any(|asked| asked.answer.is_none() && asked.question.tool == tool)
}

pub fn waits(turn: &Turn) -> bool {
    !turn.asking.is_empty() || turn.questions.iter().any(|asked| asked.answer.is_none())
}

fn status(turn: &Turn) -> (Tone, String) {
    match turn.status {
        TurnStatus::Running if !waits(turn) => (Tone::Idle, "working".to_owned()),
        TurnStatus::Running => (Tone::Idle, "waiting".to_owned()),
        TurnStatus::Interrupted => (Tone::Warn, "stopped".to_owned()),
        TurnStatus::Finished => match turn.stop_reason.as_deref() {
            Some("end_turn") => (Tone::Ok, "✓".to_owned()),
            reason => (Tone::Warn, reason.unwrap_or("stopped").replace('_', " ")),
        },
    }
}

fn note(turn: &Turn) -> Option<String> {
    match turn.status {
        TurnStatus::Interrupted => Some(
            turn.stop_reason
                .clone()
                .unwrap_or_else(|| "stopped".to_owned()),
        ),
        TurnStatus::Running | TurnStatus::Finished => None,
    }
}

fn grouped(count: u32) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn counted(count: u32, one: &str, many: &str) -> String {
    format!("{} {}", grouped(count), if count == 1 { one } else { many })
}

fn attachment_note(attachment: &Attachment) -> String {
    let exit = attachment
        .exit_code
        .map_or_else(|| "no exit code".to_owned(), |code| format!("exit {code}"));
    let cut = if attachment.cut > 0 {
        format!(", {} cut", grouped(attachment.cut))
    } else {
        String::new()
    };
    format!(
        "the output of `{}` ({exit}, {}{cut})",
        attachment.command,
        counted(attachment.lines, "line", "lines")
    )
}

fn about(turn: &Turn) -> Vec<String> {
    let mut about = Vec::new();
    if let Some(note) = &turn.context_note {
        about.push(format!("told the agent: {note}"));
    }
    if let Some(attachment) = &turn.attachment {
        about.push(format!("told the agent: {}", attachment_note(attachment)));
    }
    let shown: Vec<String> = turn
        .excerpts
        .iter()
        .map(excerpt_label)
        .chain(pictures::phrases(&turn.pictures))
        .collect();
    if !shown.is_empty() {
        about.push(format!("showed the agent: {}", shown.join(", ")));
    }
    about
}

fn picture_blocks(turn: &Turn) -> Vec<Block> {
    turn.pictures
        .iter()
        .map(|picture| {
            Block::Image(Image {
                alt: picture.name.clone(),
                caption: None,
                width: Some(pictures::THUMBNAIL_WIDTH),
                content: Some(picture.image.hash.clone()),
                format: pictures::format_of(&picture.mime),
                path: None,
                load: None,
            })
        })
        .collect()
}

fn most_common(names: impl Iterator<Item = String>) -> Option<String> {
    let mut order: Vec<String> = Vec::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for name in names {
        let count = counts.entry(name.clone()).or_insert(0);
        if *count == 0 {
            order.push(name);
        }
        *count += 1;
    }
    let most = order.iter().map(|name| counts[name]).max()?;
    order.into_iter().find(|name| counts[name] == most)
}

fn fenced(text: &str) -> impl Iterator<Item = &str> {
    text.split("```").skip(1).filter_map(|after| {
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '+' || c == '-'))
            .unwrap_or(after.len());
        (end > 0).then(|| &after[..end])
    })
}

fn language(turn: &Turn, kept: &Kept) -> Option<String> {
    kept.language().map(ToOwned::to_owned).or_else(|| {
        most_common(sections(&turn.parts, &kept.runs).into_iter().flat_map(
            |section| match section {
                Section::Text(text) => fenced(text).map(str::to_lowercase).collect(),
                _ => Vec::new(),
            },
        ))
    })
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn summary(counts: Counts) -> String {
    let mut said: Vec<String> = [
        ("read", counts.read, "file", "files"),
        ("ran", counts.ran, "command", "commands"),
        ("edited", counts.edited, "file", "files"),
        ("searched", counts.searched, "time", "times"),
        ("fetched", counts.fetched, "page", "pages"),
    ]
    .into_iter()
    .filter(|(_, count, ..)| *count > 0)
    .map(|(did, count, one, many)| format!("{did} {}", counted(count, one, many)))
    .collect();
    if counts.other > 0 {
        said.push(if said.is_empty() {
            counted(counts.other, "tool call", "tool calls")
        } else {
            counted(counts.other, "other tool call", "other tool calls")
        });
    }
    if counts.failed > 0 {
        said.push(format!("{} failed", grouped(counts.failed)));
    }
    capitalized(&said.join(" · "))
}

fn tool_status(tool: &Tool, asking: bool, questioning: bool, running: bool) -> (Tone, String) {
    if asking {
        return (Tone::Warn, "needs approval".to_owned());
    }
    if questioning {
        return (Tone::Warn, "needs your answer".to_owned());
    }
    match tool.status.as_str() {
        "failed" => (Tone::Bad, "failed".to_owned()),
        "completed" => (Tone::Ok, "✓".to_owned()),
        _ if !running => (Tone::Idle, "stopped".to_owned()),
        status => (Tone::Idle, status.replacen('_', " ", 1)),
    }
}

fn answer_note(answer: Answer) -> String {
    match answer {
        Answer::Allowed => "Allowed",
        Answer::Rejected => "Rejected",
        Answer::Cancelled => "Cancelled",
    }
    .to_owned()
}

fn tool_text(label: &str, text: &ContentRef, part: &str) -> StepText {
    StepText {
        label: label.to_owned(),
        sent: sent("tool-text", &json!({ "text": text, "part": part })),
    }
}

fn texts(tool: &Tool) -> Vec<StepText> {
    let input = if tool.changes.is_empty() {
        let label = if tool.kind == "execute" {
            "Command"
        } else {
            "Input"
        };
        tool.input
            .as_ref()
            .map(|input| tool_text(label, input, "input"))
    } else {
        None
    };
    let output = tool
        .output
        .as_ref()
        .map(|output| tool_text("Output", output, "output"));
    input.into_iter().chain(output).collect()
}

fn answers(ask: &Ask) -> Vec<StepButton> {
    ask.options
        .iter()
        .map(|option| StepButton {
            label: option.name.clone(),
            tone: if option.kind == "allow_once" {
                Tone::Ok
            } else if option.kind.starts_with("allow") {
                Tone::Idle
            } else {
                Tone::Bad
            },
            sent: sent(
                "answer-ask",
                &json!({ "ask": ask.ask, "chosen": option.id }),
            ),
        })
        .collect()
}

pub fn tool_line(tool: &Tool) -> String {
    let mark = match tool.status.as_str() {
        "completed" => "✓",
        "failed" => "✕",
        _ => "·",
    };
    format!(
        "{mark} {}",
        tool.title.split('\n').next().unwrap_or_default()
    )
}

fn subagent_status(subagent: &Subagent, asking: bool, questioning: bool) -> (Tone, String) {
    if asking {
        return (Tone::Warn, "needs approval".to_owned());
    }
    if questioning {
        return (Tone::Warn, "needs your answer".to_owned());
    }
    let (tone, chip) = match subagent.state {
        SubagentState::Running => (Tone::Idle, "working"),
        SubagentState::Waiting => (Tone::Warn, "waiting"),
        SubagentState::Done => (Tone::Ok, "✓"),
        SubagentState::Failed => (Tone::Bad, "failed"),
        SubagentState::Stopped => (Tone::Warn, "stopped"),
        SubagentState::Unknown => (Tone::Idle, "ended"),
    };
    (tone, chip.to_owned())
}

fn subagent_named(subagent: &Subagent) -> String {
    match &subagent.role {
        Some(role) => format!("{} · {role}", subagent.title),
        None => subagent.title.clone(),
    }
}

pub fn subagent_note(subagent: &Subagent) -> Option<String> {
    let until = subagent.ended_at.unwrap_or(subagent.active_at).0;
    let ran = Duration::from_millis(until.saturating_sub(subagent.started_at.0));
    let doing = subagent
        .reason
        .clone()
        .or_else(|| subagent.last_tool.clone());
    let said: Vec<String> = [
        doing,
        (subagent.tools > 0).then(|| counted(subagent.tools, "tool call", "tool calls")),
        (ran.as_secs() > 0).then(|| mozaic_quote::took(ran)),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!said.is_empty()).then(|| said.join(" · "))
}

fn subagent_texts(subagent: &Subagent) -> Vec<StepText> {
    let text = |label: &str, part: &str| StepText {
        label: label.to_owned(),
        sent: sent(
            SUBAGENT_TEXT,
            &json!({ "strm": subagent.strm, "part": part }),
        ),
    };
    let mut texts = vec![text("Prompt", "prompt"), text("Reply", "reply")];
    if subagent.tools > 0 {
        texts.push(text("Tool calls", "tools"));
    }
    texts
}

fn subagent_step(turn: &Turn, subagent: &Subagent, ask: Option<&Ask>) -> Step {
    let (tone, chip) = subagent_status(
        subagent,
        ask.is_some(),
        questioning(turn, &subagent.session_id),
    );
    Step {
        id: subagent.session_id.clone(),
        tone,
        chip,
        title: subagent.title.clone(),
        explained: Some(subagent_named(subagent)),
        note: subagent_note(subagent),
        files: Vec::new(),
        diffs: Vec::new(),
        texts: subagent_texts(subagent),
        answers: ask.map(answers).unwrap_or_default(),
        open: false,
        opened: None,
        agent_name: None,
    }
}

fn step(turn: &Turn, tool: &Tool, ask: Option<&Ask>) -> Step {
    let running = turn.status == TurnStatus::Running;
    let (tone, chip) = tool_status(tool, ask.is_some(), questioning(turn, &tool.id), running);
    let mut files: Vec<String> = Vec::new();
    for path in tool
        .locations
        .iter()
        .chain(tool.changes.iter().map(|change| &change.path))
    {
        if !files.contains(path) {
            files.push(path.clone());
        }
    }
    Step {
        id: tool.id.clone(),
        tone,
        chip,
        title: tool.title.split('\n').next().unwrap_or_default().to_owned(),
        explained: tool.explanation.clone(),
        note: tool.answered.map(answer_note),
        files,
        diffs: tool
            .changes
            .iter()
            .map(|change| Diff {
                path: change.path.clone(),
                patch: change.patch.hash.clone(),
                added: change.added,
                removed: change.removed,
                exact: change.exact,
                folder: Some(turn.cwd.clone()),
            })
            .collect(),
        texts: texts(tool),
        answers: ask.map(answers).unwrap_or_default(),
        open: false,
        opened: None,
        agent_name: None,
    }
}

fn asked(ask: &Ask) -> Step {
    Step {
        id: ask.ask.clone(),
        tone: Tone::Warn,
        chip: "needs approval".to_owned(),
        title: ask.title.clone(),
        explained: None,
        note: None,
        files: Vec::new(),
        diffs: Vec::new(),
        texts: Vec::new(),
        answers: answers(ask),
        open: false,
        opened: None,
        agent_name: None,
    }
}

fn settled(answer: &QuestionAnswer) -> String {
    match answer {
        QuestionAnswer::Answered(reply) => questions::said(reply),
        QuestionAnswer::Skipped => "Skipped".to_owned(),
        QuestionAnswer::Cancelled => "Not answered".to_owned(),
    }
}

fn answered(label: String, answer: &QuestionAnswer) -> Fact {
    let (tone, quoted) = match answer {
        QuestionAnswer::Answered(reply) => {
            let own = reply.picked.is_empty() && reply.other.is_some();
            (None, own.then_some(true))
        }
        QuestionAnswer::Skipped => (Some(Tone::Idle), None),
        QuestionAnswer::Cancelled => (Some(Tone::Warn), None),
    };
    Fact {
        label,
        value: settled(answer),
        tone,
        quoted,
        detail: None,
        was: None,
        change: None,
    }
}

fn question_button(label: &str, request: &str, payload: &Value) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: payload.to_string(),
        strm: None,
        confirm: None,
    }
}

fn answer_button(label: &str, question: &Question, skip: bool) -> Action {
    question_button(
        label,
        ANSWER_QUESTION,
        &json!({ "question": question.question, "skip": skip }),
    )
}

fn header(question: &Question, at: usize, of: usize) -> String {
    if !question.header.is_empty() {
        question.header.clone()
    } else if of == 1 {
        QUESTION.to_owned()
    } else {
        format!("{QUESTION} {}", at + 1)
    }
}

fn answer_fields(question: &Question, answer: Option<&QuestionAnswer>) -> Vec<FormField> {
    let reply = match answer {
        Some(QuestionAnswer::Answered(reply)) => Some(reply),
        _ => None,
    };
    let picked: &[String] = reply.map_or(&[], |reply| &reply.picked);
    let picks = FormField {
        name: "picked".to_owned(),
        label: question.text.clone(),
        input: FormInput::Picks(Picks {
            options: question
                .options
                .iter()
                .map(|option| PickOption {
                    value: option.label.clone(),
                    label: option.label.clone(),
                    description: option.description.clone(),
                })
                .collect(),
            many: question.many,
        }),
        value: json!(picked).to_string(),
        segmented: None,
    };
    let placeholder = if question.many {
        "Your own answer, added to what you picked"
    } else {
        "Your own answer, or a note on what you picked"
    };
    let other = FormField {
        name: "other".to_owned(),
        label: "Other".to_owned(),
        input: FormInput::Line {
            value: placeholder.to_owned(),
        },
        value: reply
            .and_then(|reply| reply.other.clone())
            .unwrap_or_default(),
        segmented: None,
    };
    vec![picks, other]
}

fn change_form(question: &Question, answer: &QuestionAnswer) -> Form {
    Form {
        fields: answer_fields(question, Some(answer)),
        buttons: vec![question_button(
            "Change",
            CHANGE_ANSWER,
            &json!({ "question": question.question }),
        )],
        off: None,
        preview: None,
    }
}

fn answered_card(together: &[&TurnQuestion], changed: &Changed) -> Block {
    let of = together.len();
    let facts = together
        .iter()
        .enumerate()
        .filter_map(|(at, asked)| {
            let answer = asked.answer.as_ref()?;
            Some(Fact {
                detail: Some(FoldedText {
                    label: QUESTION.to_owned(),
                    text: asked.question.text.clone(),
                }),
                was: changed.get(&asked.question.question).map(settled),
                change: Some(change_form(&asked.question, answer)),
                ..answered(header(&asked.question, at, of), answer)
            })
        })
        .collect();
    let count = u32::try_from(of).unwrap_or(u32::MAX);
    Block::Facts(Facts {
        title: format!("Answered · {}", counted(count, "question", "questions")),
        facts,
        rows: Some(true),
    })
}

fn question_card(asked: &TurnQuestion) -> Block {
    Block::Form(Form {
        fields: answer_fields(&asked.question, asked.answer.as_ref()),
        buttons: vec![
            answer_button("Answer", &asked.question, false),
            answer_button("Skip", &asked.question, true),
        ],
        off: None,
        preview: None,
    })
}

fn steps(items: Vec<Step>, cwd: &str) -> Block {
    run(items, cwd, "tool call", "tool calls", None)
}

fn run(items: Vec<Step>, cwd: &str, one: &str, many: &str, folded: Option<FoldedRun>) -> Block {
    Block::Steps(Steps {
        items,
        folder: Some(cwd.to_owned()),
        one: one.to_owned(),
        many: many.to_owned(),
        tuning: StepTuning {
            shown: Some("tool-calls".to_owned()),
            explain: Some("explain-tools".to_owned()),
            expand: Some("expand-edits".to_owned()),
            files: Some("tool-files".to_owned()),
        },
        folded,
    })
}

fn held(turn: &Turn, found: &Run, tools: &[Tool]) -> Vec<usize> {
    let waiting = turn.asking.iter().map(|ask| ask.tool.as_str()).chain(
        turn.questions
            .iter()
            .filter(|asked| asked.answer.is_none())
            .map(|asked| asked.question.tool.as_str()),
    );
    let mut held: Vec<usize> = waiting
        .filter_map(|id| tools.iter().position(|tool| tool.id == id))
        .collect();
    if turn.status == TurnStatus::Running {
        held.extend(
            found
                .running
                .iter()
                .filter_map(|at| at.checked_sub(found.first)),
        );
    }
    held.sort_unstable();
    held.dedup();
    held
}

fn tool_run(turn: &Turn, index: usize, found: &Run, notes: &Notes) -> Block {
    let tools = found.tools(turn);
    if let [only] = tools {
        let mut shown = vec![step(turn, only, asking(turn, &only.id))];
        notes.mark(&mut shown);
        return steps(shown, &turn.cwd);
    }
    let mut shown: Vec<Step> = held(turn, found, tools)
        .into_iter()
        .filter_map(|at| tools.get(at))
        .map(|tool| step(turn, tool, asking(turn, &tool.id)))
        .collect();
    notes.mark(&mut shown);
    let folded = FoldedRun {
        summary: summary(found.counts()),
        count: u32::try_from(found.calls).unwrap_or(u32::MAX),
        query: RUN_STEPS.to_owned(),
        args: json!({ "seq": turn.seq, "run": index }).to_string(),
    };
    run(shown, &turn.cwd, "tool call", "tool calls", Some(folded))
}

pub fn run_steps(turn: &Turn, found: &Run, notes: &Notes) -> Vec<Step> {
    let tools = found.tools(turn);
    let skip = tools.len().saturating_sub(SHOWN_STEPS);
    let mut shown: Vec<Step> = tools[skip..]
        .iter()
        .map(|tool| step(turn, tool, asking(turn, &tool.id)))
        .collect();
    notes.mark(&mut shown);
    shown
}

fn prose(turn: &Turn, text: &str, language: Option<&String>) -> Prose {
    Prose {
        text: text.to_owned(),
        folder: Some(turn.cwd.clone()),
        language: language.cloned(),
        streaming: None,
        opens: Some(sent(RESOLVE_PATH, &json!({ "turn": turn.turn }))),
    }
}

fn asked_together(together: &[&TurnQuestion], changed: &Changed) -> Vec<Block> {
    let Some(start) = together.iter().position(|asked| asked.answer.is_none()) else {
        return vec![answered_card(together, changed)];
    };
    let pages = Block::Pages(Pages {
        titles: together
            .iter()
            .map(|asked| asked.question.header.clone())
            .collect(),
        start: u32::try_from(start).unwrap_or(0),
    });
    std::iter::once(pages)
        .chain(together.iter().map(|asked| question_card(asked)))
        .collect()
}

fn cards(turn: &Turn, changed: &Changed, asked_by: impl Fn(&str) -> bool) -> Vec<Block> {
    let asked: Vec<&TurnQuestion> = turn
        .questions
        .iter()
        .filter(|asked| asked_by(&asked.question.tool))
        .collect();
    asked
        .chunk_by(|one, next| one.question.tool == next.question.tool)
        .flat_map(|together| asked_together(together, changed))
        .collect()
}

fn body(turn: &Turn, kept: &Kept, changed: &Changed, notes: &Notes) -> Vec<Block> {
    let running = turn.status == TurnStatus::Running;
    let language = language(turn, kept);
    let called = |id: &str| turn.tools.iter().any(|tool| tool.id == id);
    let subagents: HashMap<&str, &Subagent> = turn
        .subagents
        .iter()
        .map(|subagent| (subagent.session_id.as_str(), subagent))
        .collect();
    let mut blocks = picture_blocks(turn);
    blocks.extend(
        sections(&turn.parts, &kept.runs)
            .into_iter()
            .flat_map(|section| match section {
                Section::Text(text) => vec![Block::Prose(prose(turn, text, language.as_ref()))],
                Section::Steered(text) => vec![Block::Text {
                    value: format!("{SIGN} {text}"),
                }],
                Section::Run(index, found) => {
                    let tools = found.tools(turn);
                    let holds = |id: &str| tools.iter().any(|tool| tool.id == id);
                    std::iter::once(tool_run(turn, index, found, notes))
                        .chain(cards(turn, changed, holds))
                        .chain(notes.anchored(holds))
                        .collect()
                }
                Section::Subagent(id) => subagents
                    .get(id)
                    .map(|subagent| {
                        run(
                            vec![subagent_step(turn, subagent, asking(turn, id))],
                            &turn.cwd,
                            "subagent",
                            "subagents",
                            None,
                        )
                    })
                    .into_iter()
                    .collect(),
            }),
    );
    if running {
        let streaming = Streaming {
            update: TEXT_STREAMED.to_owned(),
            key: turn.turn.to_string(),
            since: kept.written(),
        };
        let ends_in_text =
            matches!(turn.parts.last(), Some(Part::Text { value }) if !value.trim().is_empty());
        match blocks.last_mut() {
            Some(Block::Prose(last)) if ends_in_text => last.streaming = Some(streaming),
            _ => blocks.push(Block::Prose(Prose {
                streaming: Some(streaming),
                ..prose(turn, "", language.as_ref())
            })),
        }
    }
    let placed = |id: &str| called(id) || subagents.contains_key(id);
    let loose: Vec<Step> = turn
        .asking
        .iter()
        .filter(|ask| !placed(&ask.tool))
        .map(asked)
        .collect();
    if !loose.is_empty() {
        blocks.push(steps(loose, &turn.cwd));
    }
    blocks.extend(cards(turn, changed, |tool| !called(tool)));
    blocks.extend(notes.trailing());
    blocks
}

fn waiting(queued: &[&str]) -> impl Iterator<Item = Block> {
    queued.iter().map(|text| Block::Text {
        value: format!("{SIGN} {text} · queued until this turn ends"),
    })
}

fn ask_again(turn: &Turn) -> Entry {
    Entry {
        label: "Ask again".to_owned(),
        description: None,
        current: false,
        does: Does::Request(sent(
            "prompt",
            &json!({ "text": turn.prompt, "cwd": turn.cwd, "excerpts": [] }),
        )),
        fold: None,
    }
}

fn turn_button(label: &str, request: &str, turn: u32) -> Entry {
    Entry {
        label: label.to_owned(),
        description: None,
        current: false,
        does: Does::Request(sent(request, &json!({ "turn": turn }))),
        fold: None,
    }
}

fn turn_action(label: &str, request: &str, turn: u32) -> Action {
    question_button(label, request, &json!({ "turn": turn }))
}

fn restart_banner(mark: &Mark, failure: &Failure, agent: &str) -> Block {
    let (title, detail, output) = match failure {
        Failure::Lost(reason) => (
            format!("{agent}'s conversation couldn't be resumed"),
            "It didn't survive the restart. Continue starts a new one and tells it what you asked and what the cut-off turn did; Start fresh leaves it told nothing.".to_owned(),
            reason,
        ),
        Failure::Adapter(reason) => (
            format!("{agent} couldn't start again"),
            format!("The {agent} adapter stopped as it started. Continue tries again and carries on if it comes back; Start fresh tries a new conversation instead."),
            reason,
        ),
    };
    Block::Banner(Banner {
        tone: Tone::Bad,
        title,
        detail: Some(detail),
        output: Some(output.clone()),
        primary: Some(turn_action("Continue", CARRY_ON_NOW, mark.turn)),
        actions: vec![turn_action("Start fresh", START_FRESH, mark.turn)],
    })
}

#[derive(Clone, Serialize, Deserialize)]
pub struct StartFailure {
    pub name: String,
    pub reason: String,
    pub at: u64,
}

pub fn start_failed(failure: &StartFailure) -> StreamItem {
    StreamItem::Entry(StreamEntry {
        id: format!("start-failed-{}", failure.at),
        started_at: U64(failure.at),
        duration_ms: None,
        folder: None,
        title: format!("{} couldn't start: {}", failure.name, failure.reason),
        styled_title: None,
        sign: Some(MOZAIC_SIGN.to_owned()),
        about: Vec::new(),
        tone: Tone::Bad,
        chip: "failed".to_owned(),
        note: None,
        body: Vec::new(),
        buttons: vec![Entry {
            label: "Retry".to_owned(),
            description: None,
            current: false,
            does: Does::Request(sent(RETRY_START, &json!({}))),
            fold: None,
        }],
        menu: Vec::new(),
        opens: Opening::AsLeft,
        stop: None,
        counts_to: None,
    })
}

fn restart_divider(mark: &Mark, agent: &str) -> StreamItem {
    let cause = restart::cause(&mark.reason);
    let (glyph, tone, then) = match &mark.failure {
        None => ("↻", Tone::Warn, String::new()),
        Some(Failure::Lost(_)) => ("✕", Tone::Bad, ", and its conversation was lost".to_owned()),
        Some(Failure::Adapter(_)) => (
            "✕",
            Tone::Bad,
            format!(", and {agent} couldn't start again"),
        ),
    };
    StreamItem::Divider(StreamDivider {
        started_at: U64(mark.at),
        label: format!("{glyph} {agent} restarted: {}{then}", cause.said),
        clears: false,
        tone: Some(tone),
        hover: Some(cause.hover),
    })
}

fn carry_on_card(mark: &Mark, until: u64, queued: &[&str]) -> StreamItem {
    let mut body = vec![Block::Text {
        value: mark.prompt(),
    }];
    body.extend(waiting(queued));
    StreamItem::Entry(StreamEntry {
        id: format!("carry-on-{}", mark.turn),
        started_at: U64(mark.at + 1),
        duration_ms: None,
        folder: None,
        title: CARRY_TITLE.to_owned(),
        styled_title: None,
        sign: Some(MOZAIC_SIGN.to_owned()),
        about: vec![TOLD_ABOUT.to_owned()],
        tone: Tone::Info,
        chip: "soon".to_owned(),
        note: Some("sends by itself".to_owned()),
        body,
        buttons: vec![
            turn_button("Send now", CARRY_ON_NOW, mark.turn),
            turn_button("Cancel", CANCEL_CARRY_ON, mark.turn),
        ],
        menu: Vec::new(),
        opens: Opening::AsLeft,
        stop: None,
        counts_to: Some(U64(until)),
    })
}

fn restarted_items(mark: &Mark, queued: &[&str], agent: &str) -> Vec<StreamItem> {
    let mut items = vec![restart_divider(mark, agent)];
    if let Some(until) = mark.counting() {
        items.push(carry_on_card(mark, until, queued));
    }
    items
}

fn cut_off_note(mark: &Mark) -> String {
    format!(
        "cut off by the restart after {}",
        restart::duration(mark.told.took_ms)
    )
}

fn entry(
    turn: &Turn,
    kept: &Kept,
    own: bool,
    queued: &[&str],
    changed: &Changed,
    notes: &Notes,
    restarts: &Restarts,
) -> StreamEntry {
    let running = turn.status == TurnStatus::Running;
    let mut body = body(turn, kept, changed, notes);
    if running {
        body.extend(waiting(queued));
    }
    let (mut tone, mut chip) = status(turn);
    let mut note = note(turn);
    let mut buttons = Vec::new();
    let mut opens = if waits(turn) {
        Opening::Held
    } else if running {
        Opening::AtFirst
    } else {
        Opening::AsLeft
    };
    let (mut title, mut sign, mut about, mut menu) = (
        if own {
            ON_ITS_OWN.to_owned()
        } else {
            turn.prompt.clone()
        },
        (!own).then(|| SIGN.to_owned()),
        about(turn),
        if own {
            Vec::new()
        } else {
            vec![ask_again(turn)]
        },
    );
    if restarts.carried_from(turn.turn).is_some() {
        body.insert(
            0,
            Block::Text {
                value: turn.prompt.clone(),
            },
        );
        title = CARRY_TITLE.to_owned();
        sign = Some(MOZAIC_SIGN.to_owned());
        about = vec![TOLD_ABOUT.to_owned()];
        menu = Vec::new();
    }
    if let Some(sender) = &turn.sent_by {
        sign = Some(names::signed(sender).to_owned());
        about.insert(0, format!("from {sender}"));
        menu = Vec::new();
    }
    if let Some(mark) = restarts.of(turn.turn)
        && turn.status == TurnStatus::Interrupted
    {
        chip = "cut off".to_owned();
        tone = Tone::Warn;
        note = Some(cut_off_note(mark));
        if !mark.settled {
            match &mark.failure {
                Some(failure) => {
                    body.push(restart_banner(mark, failure, notes.agent()));
                    opens = Opening::Held;
                }
                None if mark.counting().is_none() => {
                    buttons.push(turn_button("Continue", CARRY_ON_NOW, mark.turn));
                }
                None => {}
            }
        }
    }
    StreamEntry {
        id: turn.seq.0.to_string(),
        started_at: turn.started_at,
        duration_ms: turn.duration_ms,
        folder: Some(turn.cwd.clone()),
        title,
        styled_title: None,
        sign,
        about,
        tone,
        chip,
        note,
        body,
        buttons,
        menu,
        opens,
        stop: None,
        counts_to: None,
    }
}

pub fn items<'a>(
    turns: &'a [Turn],
    kept: impl Fn(&'a Turn) -> Cow<'a, Kept>,
    own: impl Fn(&Turn) -> bool,
    queued: &[&str],
    changed: &Changed,
    notes: impl Fn(&Turn) -> Notes,
    restarts: &Restarts,
) -> Vec<StreamItem> {
    let last = turns.len().saturating_sub(1);
    turns
        .iter()
        .enumerate()
        .flat_map(|(at, turn)| {
            let queued = if at == last { queued } else { &[] };
            let noted = notes(turn);
            let shown = StreamItem::Entry(entry(
                turn,
                &kept(turn),
                own(turn),
                queued,
                changed,
                &noted,
                restarts,
            ));
            let after = restarts
                .of(turn.turn)
                .map(|mark| restarted_items(mark, queued, noted.agent()))
                .unwrap_or_default();
            std::iter::once(shown).chain(after)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::mozaic_agent::{AskOption, Excerpt, QuestionOption, QuestionReply};
    use mozaic_wit_json::U64;
    use serde_json::Value;

    use super::*;

    fn turn() -> Turn {
        Turn {
            turn: 1,
            seq: U64(7),
            prompt: "why?".to_owned(),
            cwd: "/Users/a/repo".to_owned(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            sent_by: None,
            parts: Vec::new(),
            tools: Vec::new(),
            asking: Vec::new(),
            questions: Vec::new(),
            subagents: Vec::new(),
            status: TurnStatus::Finished,
            stop_reason: Some("end_turn".to_owned()),
            duration_ms: Some(U64(1200)),
            started_at: U64(10),
        }
    }

    fn tool(id: &str) -> Tool {
        Tool {
            id: id.to_owned(),
            title: "Bash: npm test\nmore".to_owned(),
            kind: "execute".to_owned(),
            status: "pending".to_owned(),
            locations: Vec::new(),
            input: None,
            output: None,
            explanation: Some("Run the tests".to_owned()),
            answered: None,
            changes: Vec::new(),
        }
    }

    fn ask(tool: &str) -> Ask {
        let option = |id: &str, kind: &str| AskOption {
            id: id.to_owned(),
            name: id.to_owned(),
            kind: kind.to_owned(),
        };
        Ask {
            ask: "1-1".to_owned(),
            tool: tool.to_owned(),
            title: "Run npm test".to_owned(),
            options: vec![
                option("once", "allow_once"),
                option("always", "allow_always"),
                option("no", "reject_once"),
            ],
        }
    }

    fn text(value: &str) -> Part {
        Part::Text {
            value: value.to_owned(),
        }
    }

    fn called(id: &str) -> Part {
        Part::Tool {
            value: id.to_owned(),
        }
    }

    fn worked_out(turn: &Turn) -> Cow<'_, Kept> {
        Cow::Owned(Kept::of(turn))
    }

    fn entry_of(turn: &Turn) -> StreamEntry {
        entry_changed(turn, &Changed::new())
    }

    fn entry_changed(turn: &Turn, changed: &Changed) -> StreamEntry {
        match items(
            std::slice::from_ref(turn),
            worked_out,
            |_| false,
            &[],
            changed,
            |_| Notes::default(),
            &Restarts::default(),
        )
        .pop()
        {
            Some(StreamItem::Entry(entry)) => entry,
            other => panic!("a turn is an entry, got {other:?}"),
        }
    }

    fn steps_in(block: &Block) -> &Steps {
        let Block::Steps(steps) = block else {
            panic!("expected steps, got {block:?}")
        };
        steps
    }

    fn subagent(id: &str, state: SubagentState) -> Subagent {
        Subagent {
            session_id: id.to_owned(),
            strm: format!("subagent:{id}"),
            title: "Count the notes".to_owned(),
            role: Some("general-purpose".to_owned()),
            state,
            reason: None,
            last_tool: Some("Bash: wc -l notes.txt".to_owned()),
            tools: 18,
            started_at: U64(10_000),
            active_at: U64(262_000),
            ended_at: None,
        }
    }

    fn with_subagent(subagent: Subagent) -> Turn {
        Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![Part::Subagent {
                value: subagent.session_id.clone(),
            }],
            subagents: vec![subagent],
            ..turn()
        }
    }

    fn row_of(turn: &Turn) -> Step {
        let body = entry_of(turn).body;
        let row = steps_in(&body[0]);
        assert_eq!(
            (row.items.len(), row.one.as_str(), row.many.as_str()),
            (1, "subagent", "subagents")
        );
        row.items[0].clone()
    }

    #[test]
    fn a_subagent_is_a_row_of_its_own_chipped_by_how_its_work_stands() {
        let chip = |state: SubagentState| {
            let row = row_of(&with_subagent(subagent("a1", state)));
            (row.tone, row.chip)
        };
        assert_eq!(
            [
                SubagentState::Running,
                SubagentState::Waiting,
                SubagentState::Done,
                SubagentState::Failed,
                SubagentState::Stopped,
                SubagentState::Unknown,
            ]
            .map(chip),
            [
                (Tone::Idle, "working".to_owned()),
                (Tone::Warn, "waiting".to_owned()),
                (Tone::Ok, "✓".to_owned()),
                (Tone::Bad, "failed".to_owned()),
                (Tone::Warn, "stopped".to_owned()),
                (Tone::Idle, "ended".to_owned()),
            ]
        );
        let running = row_of(&with_subagent(subagent("a1", SubagentState::Running)));
        assert_eq!(
            (
                running.id.as_str(),
                running.title.as_str(),
                running.explained.as_deref()
            ),
            (
                "a1",
                "Count the notes",
                Some("Count the notes · general-purpose")
            )
        );
        assert_eq!(
            running.note.as_deref(),
            Some("Bash: wc -l notes.txt · 18 tool calls · 4m 12s")
        );
        let texts: Vec<(&str, Value)> = running
            .texts
            .iter()
            .map(|text| {
                (
                    text.label.as_str(),
                    serde_json::from_str(&text.sent.payload).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            texts,
            [
                ("Prompt", json!({"strm": "subagent:a1", "part": "prompt"})),
                ("Reply", json!({"strm": "subagent:a1", "part": "reply"})),
                (
                    "Tool calls",
                    json!({"strm": "subagent:a1", "part": "tools"})
                ),
            ]
        );
        assert!(
            running
                .texts
                .iter()
                .all(|text| text.sent.request == "subagent-text")
        );
        let stopped = Subagent {
            reason: Some("its agent session stopped before the turn finished".to_owned()),
            role: None,
            ended_at: Some(U64(10_400)),
            ..subagent("a1", SubagentState::Stopped)
        };
        let row = row_of(&with_subagent(stopped));
        assert_eq!(
            (row.explained.as_deref(), row.note.as_deref()),
            (
                Some("Count the notes"),
                Some("its agent session stopped before the turn finished · 18 tool calls")
            )
        );
        let quiet = Subagent {
            tools: 0,
            last_tool: None,
            ended_at: Some(U64(10_400)),
            ..subagent("a1", SubagentState::Done)
        };
        let row = row_of(&with_subagent(quiet));
        assert_eq!((row.note, row.texts.len()), (None, 2));
        assert!(!row_of(&with_subagent(subagent("a1", SubagentState::Failed))).open);
    }

    #[test]
    fn a_subagents_ask_waits_on_its_row_and_not_at_the_turns_end() {
        let asking = Turn {
            asking: vec![ask("a1")],
            ..with_subagent(subagent("a1", SubagentState::Waiting))
        };
        let entry = entry_of(&asking);
        assert_eq!(
            (entry.chip.as_str(), entry.opens),
            ("waiting", Opening::Held)
        );
        assert_eq!(
            entry
                .body
                .iter()
                .filter(|block| matches!(block, Block::Steps(_)))
                .count(),
            1
        );
        let row = row_of(&asking);
        assert_eq!(row.chip, "needs approval");
        assert_eq!(
            row.answers
                .iter()
                .map(|answer| answer.label.as_str())
                .collect::<Vec<_>>(),
            ["once", "always", "no"]
        );
    }

    fn folded_in(block: &Block) -> &FoldedRun {
        steps_in(block)
            .folded
            .as_ref()
            .unwrap_or_else(|| panic!("expected a folded run, got {block:?}"))
    }

    fn with(id: &str, kind: &str, status: &str) -> Tool {
        Tool {
            title: format!("{kind} {id}"),
            kind: kind.to_owned(),
            status: status.to_owned(),
            ..tool(id)
        }
    }

    #[test]
    fn a_run_of_tool_calls_is_one_line_saying_what_it_did_that_opens_to_its_latest_100() {
        let ids: Vec<String> = (0..600).map(|at| format!("t{at}")).collect();
        let many = Turn {
            parts: ids.iter().map(|id| called(id)).collect(),
            tools: ids
                .iter()
                .map(|id| Tool {
                    title: format!("Read {id}.rs"),
                    kind: "read".to_owned(),
                    status: "completed".to_owned(),
                    locations: vec![format!("/repo/{id}.rs")],
                    ..tool(id)
                })
                .collect(),
            ..turn()
        };
        let body = entry_of(&many).body;
        assert_eq!(body.len(), 1);
        assert!(steps_in(&body[0]).items.is_empty());
        let folded = folded_in(&body[0]);
        assert_eq!(
            (folded.summary.as_str(), folded.count, folded.query.as_str()),
            ("Read 600 files", 600, "run-steps")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&folded.args).unwrap(),
            json!({"seq": "7", "run": 0})
        );
        let kept = Kept::of(&many);
        let opened = run_steps(&many, &kept.runs[0], &Notes::default());
        assert_eq!(opened.len(), 100);
        assert_eq!(
            (opened[0].title.as_str(), opened[99].title.as_str()),
            ("Read t500.rs", "Read t599.rs")
        );
        assert_eq!(tool_line(&many.tools[0]), "✓ Read t0.rs");
    }

    #[test]
    fn a_folded_run_shows_what_waits_on_you_and_the_calls_still_running_under_its_line() {
        let running = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![called("a"), called("b"), called("c"), called("d")],
            tools: vec![
                with("a", "read", "completed"),
                with("b", "execute", "pending"),
                with("c", "edit", "completed"),
                with("d", "execute", "in_progress"),
            ],
            asking: vec![ask("b")],
            ..turn()
        };
        let body = entry_of(&running).body;
        let shown: Vec<(&str, &str, usize)> = steps_in(&body[0])
            .items
            .iter()
            .map(|step| (step.id.as_str(), step.chip.as_str(), step.answers.len()))
            .collect();
        assert_eq!(shown, [("b", "needs approval", 3), ("d", "in progress", 0)]);
        assert_eq!(
            folded_in(&body[0]).summary,
            "Read 1 file · ran 2 commands · edited 1 file"
        );
        let finished = Turn {
            status: TurnStatus::Finished,
            asking: Vec::new(),
            ..running
        };
        assert!(steps_in(&entry_of(&finished).body[0]).items.is_empty());
    }

    #[test]
    fn a_run_of_one_tool_call_shows_the_call_itself() {
        let one = Turn {
            parts: vec![called("a")],
            tools: vec![tool("a")],
            ..turn()
        };
        let body = entry_of(&one).body;
        let run = steps_in(&body[0]);
        assert_eq!((run.items.len(), run.folded.as_ref()), (1, None));
    }

    #[test]
    fn a_runs_line_says_what_it_read_ran_edited_searched_fetched_and_the_rest() {
        let counts = Counts {
            read: 12,
            ran: 5,
            edited: 3,
            searched: 2,
            fetched: 1,
            other: 2,
            failed: 1,
        };
        assert_eq!(
            summary(counts),
            "Read 12 files · ran 5 commands · edited 3 files · searched 2 times · fetched 1 page · 2 other tool calls · 1 failed"
        );
        assert_eq!(
            summary(Counts {
                ran: 2_000,
                ..Counts::default()
            }),
            "Ran 2,000 commands"
        );
        assert_eq!(
            summary(Counts {
                other: 3,
                ..Counts::default()
            }),
            "3 tool calls"
        );
    }

    #[test]
    fn a_turn_says_what_its_doing_and_how_it_ended() {
        let chip = |turn: Turn| {
            let entry = entry_of(&turn);
            (entry.tone, entry.chip, entry.note)
        };
        assert_eq!(chip(turn()), (Tone::Ok, "✓".to_owned(), None));
        let running = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            ..turn()
        };
        assert_eq!(
            chip(running.clone()),
            (Tone::Idle, "working".to_owned(), None)
        );
        let waiting = Turn {
            asking: vec![ask("t")],
            ..running
        };
        assert_eq!(chip(waiting).1, "waiting");
        let cut = Turn {
            stop_reason: Some("max_tokens".to_owned()),
            ..turn()
        };
        assert_eq!(chip(cut), (Tone::Warn, "max tokens".to_owned(), None));
        let stopped = Turn {
            status: TurnStatus::Interrupted,
            stop_reason: Some("mozaicd stopped".to_owned()),
            duration_ms: None,
            ..turn()
        };
        assert_eq!(
            chip(stopped),
            (
                Tone::Warn,
                "stopped".to_owned(),
                Some("mozaicd stopped".to_owned())
            )
        );
    }

    #[test]
    fn a_running_turn_opens_holds_while_it_asks_and_leaves_stop_to_the_session_bar() {
        let running = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            ..turn()
        };
        let entry = entry_of(&running);
        assert_eq!(entry.opens, Opening::AtFirst);
        assert_eq!(entry.stop, None);
        assert_eq!(entry.sign.as_deref(), Some("@"));
        let asking = Turn {
            asking: vec![ask("t")],
            ..running
        };
        assert_eq!(entry_of(&asking).opens, Opening::Held);
        let done = entry_of(&turn());
        assert_eq!((done.opens, done.stop), (Opening::AsLeft, None));
    }

    #[test]
    fn a_turn_says_what_the_agent_was_told_and_shown() {
        let told = Turn {
            context_note: Some("the shell moved to ~/web".to_owned()),
            attachment: Some(Attachment {
                command: "cargo test".to_owned(),
                exit_code: Some(101),
                lines: 3412,
                cut: 3120,
                output: ContentRef {
                    hash: "abc".to_owned(),
                    bytes: U64(10),
                },
            }),
            excerpts: vec![
                Excerpt {
                    path: "/repo/src/app.rs".to_owned(),
                    first_line: Some(3),
                    last_line: Some(9),
                    text: None,
                    source: None,
                },
                Excerpt {
                    path: "/repo/README.md".to_owned(),
                    first_line: None,
                    last_line: None,
                    text: None,
                    source: None,
                },
                Excerpt {
                    path: String::new(),
                    first_line: None,
                    last_line: None,
                    text: None,
                    source: Some("Docs (http://localhost:4201/docs)".to_owned()),
                },
            ],
            ..turn()
        };
        assert_eq!(
            entry_of(&told).about,
            [
                "told the agent: the shell moved to ~/web",
                "told the agent: the output of `cargo test` (exit 101, 3,412 lines, 3,120 cut)",
                "showed the agent: lines 3–9 of app.rs, README.md, Docs (http://localhost:4201/docs)",
            ]
        );
        let quiet = Attachment {
            exit_code: None,
            lines: 1,
            cut: 0,
            ..told.attachment.clone().unwrap()
        };
        assert_eq!(
            attachment_note(&quiet),
            "the output of `cargo test` (no exit code, 1 line)"
        );
    }

    #[test]
    fn a_turns_body_runs_its_tool_calls_together_and_drops_empty_text() {
        let busy = Turn {
            parts: vec![
                text("Looking."),
                called("a"),
                called("b"),
                text("  "),
                Part::Steered {
                    value: "use pnpm".to_owned(),
                },
                called("c"),
            ],
            tools: vec![tool("a"), tool("b"), tool("c")],
            ..turn()
        };
        let body = entry_of(&busy).body;
        assert_eq!(body.len(), 4);
        assert!(
            matches!(&body[0], Block::Prose(prose) if prose.text == "Looking." && prose.streaming.is_none())
        );
        let first = steps_in(&body[1]);
        assert_eq!(first.tuning.shown.as_deref(), Some("tool-calls"));
        assert_eq!(folded_in(&body[1]).summary, "Ran 2 commands");
        assert!(matches!(&body[2], Block::Text { value } if value == "@ use pnpm"));
        assert_eq!(steps_in(&body[3]).items.len(), 1);
    }

    #[test]
    fn a_replys_paths_are_looked_for_by_the_turn_that_wrote_them() {
        let said = Turn {
            parts: vec![text("See `src/a.rs:3`.")],
            ..turn()
        };
        let body = entry_of(&said).body;
        let [Block::Prose(prose)] = body.as_slice() else {
            panic!("one prose block, got {body:?}")
        };
        let opens = prose.opens.as_ref().unwrap();
        assert_eq!(
            (opens.request.as_str(), opens.payload.as_str()),
            ("resolve-path", r#"{"turn":1}"#)
        );
    }

    #[test]
    fn text_still_being_written_streams_into_the_last_prose_or_new_prose_after_a_tool() {
        let writing = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![text("Let me ")],
            ..turn()
        };
        let body = entry_of(&writing).body;
        let [Block::Prose(prose)] = body.as_slice() else {
            panic!("one prose block, got {body:?}")
        };
        let streaming = prose.streaming.as_ref().unwrap();
        assert_eq!(
            (
                prose.text.as_str(),
                streaming.update.as_str(),
                streaming.key.as_str(),
                streaming.since
            ),
            ("Let me ", "text-streamed", "1", 7)
        );
        let after = Turn {
            parts: vec![text("Let me ✓"), called("a")],
            tools: vec![tool("a")],
            ..writing
        };
        let body = entry_of(&after).body;
        let Some(Block::Prose(tail)) = body.last() else {
            panic!("ends in prose, got {body:?}")
        };
        assert_eq!(tail.text, "");
        assert_eq!(
            tail.streaming.as_ref().map(|streaming| streaming.since),
            Some(8)
        );
    }

    #[test]
    fn a_tool_call_is_chipped_by_its_ask_then_its_status() {
        let chip =
            |tool: &Tool, asking: bool, running: bool| tool_status(tool, asking, false, running);
        let with = |status: &str| Tool {
            status: status.to_owned(),
            ..tool("a")
        };
        assert_eq!(
            chip(&tool("a"), true, true),
            (Tone::Warn, "needs approval".to_owned())
        );
        assert_eq!(
            tool_status(&tool("a"), false, true, true),
            (Tone::Warn, "needs your answer".to_owned())
        );
        assert_eq!(
            chip(&with("completed"), false, true),
            (Tone::Ok, "✓".to_owned())
        );
        assert_eq!(
            chip(&with("failed"), false, true),
            (Tone::Bad, "failed".to_owned())
        );
        assert_eq!(
            chip(&with("in_progress"), false, true),
            (Tone::Idle, "in progress".to_owned())
        );
        assert_eq!(
            chip(&with("pending"), false, false),
            (Tone::Idle, "stopped".to_owned())
        );
    }

    #[test]
    fn a_tool_call_titles_by_its_first_line_and_answers_its_ask() {
        let asking = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![called("a")],
            tools: vec![Tool {
                locations: vec!["/repo/a.ts:3".to_owned()],
                input: Some(ContentRef {
                    hash: "in".to_owned(),
                    bytes: U64(2),
                }),
                ..tool("a")
            }],
            asking: vec![ask("a")],
            ..turn()
        };
        let body = entry_of(&asking).body;
        let step = &steps_in(&body[0]).items[0];
        assert_eq!(step.title, "Bash: npm test");
        assert_eq!(step.explained.as_deref(), Some("Run the tests"));
        assert_eq!(step.files, ["/repo/a.ts:3"]);
        assert_eq!(step.texts[0].label, "Command");
        assert_eq!(step.texts[0].sent.request, "tool-text");
        let tones: Vec<Tone> = step.answers.iter().map(|answer| answer.tone).collect();
        assert_eq!(tones, [Tone::Ok, Tone::Idle, Tone::Bad]);
        assert_eq!(
            step.answers[0].sent.payload,
            json!({"ask": "1-1", "chosen": "once"}).to_string()
        );
    }

    #[test]
    fn an_ask_with_no_tool_call_shows_as_a_step_of_its_own() {
        let asking = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            asking: vec![ask("gone")],
            ..turn()
        };
        let body = entry_of(&asking).body;
        let Some(last) = body.last() else {
            panic!("a body")
        };
        let step = &steps_in(last).items[0];
        assert_eq!(
            (step.title.as_str(), step.chip.as_str()),
            ("Run npm test", "needs approval")
        );
        assert_eq!(step.answers.len(), 3);
    }

    #[test]
    fn a_turns_language_comes_from_the_files_it_touched_then_its_code_blocks() {
        let touched = Turn {
            parts: vec![called("a"), called("b")],
            tools: vec![
                Tool {
                    locations: vec![
                        "/repo/src/app.ts:12".to_owned(),
                        "/repo/README.md".to_owned(),
                    ],
                    ..tool("a")
                },
                Tool {
                    locations: vec!["/repo/src/b.ts".to_owned()],
                    ..tool("b")
                },
            ],
            ..turn()
        };
        assert_eq!(
            language(&touched, &Kept::of(&touched)).as_deref(),
            Some("ts")
        );
        let fenced = Turn {
            parts: vec![text("Try:\n\n```rust\nfn main() {}\n```")],
            ..turn()
        };
        assert_eq!(
            language(&fenced, &Kept::of(&fenced)).as_deref(),
            Some("rust")
        );
        assert_eq!(language(&turn(), &Kept::default()), None);
    }

    fn question(key: &str, tool: &str, many: bool) -> TurnQuestion {
        let option = |label: &str, description: Option<&str>| QuestionOption {
            label: label.to_owned(),
            description: description.map(ToOwned::to_owned),
        };
        TurnQuestion {
            question: Question {
                question: key.to_owned(),
                tool: tool.to_owned(),
                header: if many {
                    String::new()
                } else {
                    "Database".to_owned()
                },
                text: "Which database?".to_owned(),
                many,
                options: vec![
                    option("Postgres", Some("Relational, already in the stack")),
                    option("SQLite", None),
                ],
            },
            answer: None,
        }
    }

    fn form_in(block: &Block) -> &Form {
        let Block::Form(form) = block else {
            panic!("expected a form, got {block:?}")
        };
        form
    }

    fn reply(picked: &[&str], other: Option<&str>) -> QuestionAnswer {
        QuestionAnswer::Answered(QuestionReply {
            picked: picked.iter().map(|&pick| pick.to_owned()).collect(),
            other: other.map(ToOwned::to_owned),
        })
    }

    fn values(form: &Form) -> Vec<(&str, &str)> {
        form.fields
            .iter()
            .map(|field| (field.name.as_str(), field.value.as_str()))
            .collect()
    }

    fn sends(form: &Form) -> Vec<(&str, &str, Value)> {
        form.buttons
            .iter()
            .map(|button| {
                (
                    button.label.as_str(),
                    button.request.as_str(),
                    serde_json::from_str(&button.payload).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn a_question_waits_as_a_card_of_its_own_after_the_tool_call_that_asked_it() {
        let asking = Turn {
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![called("ask"), text("Thanks.")],
            tools: vec![tool("ask")],
            questions: vec![
                question("1-1-0", "ask", false),
                question("1-1-1", "ask", true),
            ],
            ..turn()
        };
        let entry = entry_of(&asking);
        assert_eq!(
            (entry.chip.as_str(), entry.opens),
            ("waiting", Opening::Held)
        );
        let body = entry.body;
        assert_eq!(steps_in(&body[0]).items[0].chip, "needs your answer");
        assert!(
            matches!(&body[1], Block::Pages(pages) if pages.titles == ["Database", ""] && pages.start == 0)
        );
        let one = form_in(&body[2]);
        let FormInput::Picks(picks) = &one.fields[0].input else {
            panic!("the first field picks, got {:?}", one.fields[0].input)
        };
        assert_eq!(
            (one.fields[0].label.as_str(), picks.many),
            ("Which database?", false)
        );
        assert_eq!(
            picks.options[0].description.as_deref(),
            Some("Relational, already in the stack")
        );
        assert_eq!(values(one), [("picked", "[]"), ("other", "")]);
        assert_eq!(
            sends(one),
            [
                (
                    "Answer",
                    "mozaic:agent/answer-question",
                    json!({"question": "1-1-0", "skip": false})
                ),
                (
                    "Skip",
                    "mozaic:agent/answer-question",
                    json!({"question": "1-1-0", "skip": true})
                ),
            ]
        );
        let FormInput::Picks(many) = &form_in(&body[3]).fields[0].input else {
            panic!("the second card picks too")
        };
        assert!(many.many);
        assert!(matches!(&body[4], Block::Prose(prose) if prose.text == "Thanks."));
    }

    #[test]
    fn questions_asked_together_page_from_the_first_still_waiting_and_an_answered_one_shows_its_answer_picked()
     {
        let answered = TurnQuestion {
            answer: Some(reply(&["SQLite"], Some("in one file"))),
            ..question("1-1-0", "ask", false)
        };
        let asking = Turn {
            parts: vec![called("ask"), called("later")],
            tools: vec![tool("ask"), tool("later")],
            questions: vec![
                answered,
                question("1-1-1", "ask", true),
                question("2-1-0", "later", false),
            ],
            ..turn()
        };
        let pages: Vec<(Vec<String>, u32)> = entry_of(&asking)
            .body
            .iter()
            .filter_map(|block| match block {
                Block::Pages(pages) => Some((pages.titles.clone(), pages.start)),
                _ => None,
            })
            .collect();
        assert_eq!(
            pages,
            [
                (vec!["Database".to_owned(), String::new()], 1),
                (vec!["Database".to_owned()], 0),
            ]
        );
        let body = entry_of(&asking).body;
        assert!(!body.iter().any(|block| matches!(block, Block::Facts(_))));
        let again = form_in(&body[2]);
        assert_eq!(
            values(again),
            [("picked", r#"["SQLite"]"#), ("other", "in one file")]
        );
        assert_eq!(
            sends(again),
            [
                (
                    "Answer",
                    "mozaic:agent/answer-question",
                    json!({"question": "1-1-0", "skip": false})
                ),
                (
                    "Skip",
                    "mozaic:agent/answer-question",
                    json!({"question": "1-1-0", "skip": true})
                ),
            ]
        );
        let skipped = Turn {
            questions: vec![
                TurnQuestion {
                    answer: Some(QuestionAnswer::Skipped),
                    ..question("1-1-0", "ask", false)
                },
                question("1-1-1", "ask", true),
            ],
            ..asking
        };
        assert_eq!(
            values(form_in(&entry_of(&skipped).body[2])),
            [("picked", "[]"), ("other", "")]
        );
    }

    #[test]
    fn prompts_queued_behind_the_running_turn_wait_at_its_end() {
        let finished = Turn {
            parts: vec![text("Done.")],
            ..turn()
        };
        let running = Turn {
            turn: 2,
            status: TurnStatus::Running,
            duration_ms: None,
            parts: vec![text("Working on it.")],
            ..turn()
        };
        let waiting = |turns: &[Turn]| -> Vec<Vec<String>> {
            items(
                turns,
                worked_out,
                |_| false,
                &["check the README too"],
                &Changed::new(),
                |_| Notes::default(),
                &Restarts::default(),
            )
            .into_iter()
            .map(|item| match item {
                StreamItem::Entry(entry) => entry
                    .body
                    .into_iter()
                    .filter_map(|block| match block {
                        Block::Text { value } => Some(value),
                        _ => None,
                    })
                    .collect(),
                other => panic!("a turn is an entry, got {other:?}"),
            })
            .collect()
        };
        assert_eq!(
            waiting(&[finished.clone(), running]),
            [
                Vec::<String>::new(),
                vec!["@ check the README too · queued until this turn ends".to_owned()],
            ]
        );
        assert_eq!(waiting(&[finished]), [Vec::<String>::new()]);
    }

    #[test]
    fn questions_settled_together_show_as_one_card_a_row_each_and_ones_with_no_tool_call_come_last()
    {
        let answer = |key: &str, answer: QuestionAnswer| TurnQuestion {
            answer: Some(answer),
            ..question(key, "gone", key.ends_with('1'))
        };
        let settled = Turn {
            questions: vec![
                answer("1-1-0", reply(&["Postgres"], Some("with pgvector"))),
                answer("1-1-1", QuestionAnswer::Skipped),
                answer("1-1-2", QuestionAnswer::Cancelled),
                answer("1-1-3", reply(&[], Some("SQLite, in a file"))),
            ],
            ..turn()
        };
        let entry = entry_of(&settled);
        assert_eq!(entry.opens, Opening::AsLeft);
        let [Block::Facts(card)] = entry.body.as_slice() else {
            panic!("expected one facts card, got {:?}", entry.body)
        };
        assert_eq!(
            (card.title.as_str(), card.rows),
            ("Answered · 4 questions", Some(true))
        );
        let rows: Vec<(&str, &str, Option<Tone>, Option<bool>)> = card
            .facts
            .iter()
            .map(|fact| {
                (
                    fact.label.as_str(),
                    fact.value.as_str(),
                    fact.tone,
                    fact.quoted,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("Database", "Postgres, “with pgvector”", None, None),
                ("Question 2", "Skipped", Some(Tone::Idle), None),
                ("Database", "Not answered", Some(Tone::Warn), None),
                ("Database", "“SQLite, in a file”", None, Some(true)),
            ]
        );
        assert!(card.facts.iter().all(|fact| fact.detail
            == Some(FoldedText {
                label: "Question".to_owned(),
                text: "Which database?".to_owned(),
            })));
        assert!(card.facts.iter().all(|fact| fact.was.is_none()));
    }

    #[test]
    fn each_answer_on_the_answered_card_can_be_changed_and_a_changed_one_shows_what_it_replaced() {
        let settled = Turn {
            questions: vec![
                TurnQuestion {
                    answer: Some(reply(&["SQLite"], None)),
                    ..question("1-1-0", "gone", false)
                },
                TurnQuestion {
                    answer: Some(QuestionAnswer::Skipped),
                    ..question("1-1-1", "gone", true)
                },
            ],
            ..turn()
        };
        let changed = Changed::from([("1-1-0".to_owned(), reply(&["Postgres"], None))]);
        let body = entry_changed(&settled, &changed).body;
        let [Block::Facts(card)] = body.as_slice() else {
            panic!("expected one facts card, got {body:?}")
        };
        let rows: Vec<(&str, Option<&str>)> = card
            .facts
            .iter()
            .map(|fact| (fact.value.as_str(), fact.was.as_deref()))
            .collect();
        assert_eq!(rows, [("SQLite", Some("Postgres")), ("Skipped", None)]);
        let change = |at: usize| card.facts[at].change.as_ref().expect("each row changes");
        assert_eq!(
            values(change(0)),
            [("picked", r#"["SQLite"]"#), ("other", "")]
        );
        assert_eq!(
            sends(change(0)),
            [(
                "Change",
                "mozaic:agent/change-answer",
                json!({"question": "1-1-0"})
            )]
        );
        assert_eq!(values(change(1)), [("picked", "[]"), ("other", "")]);
        let FormInput::Picks(picks) = &change(1).fields[0].input else {
            panic!("a change picks from the question's options")
        };
        assert!(picks.many);
    }

    #[test]
    fn a_question_settled_on_its_own_is_one_row_named_question_when_it_has_no_header() {
        let settled = Turn {
            questions: vec![TurnQuestion {
                answer: Some(QuestionAnswer::Skipped),
                ..question("1-1-1", "gone", true)
            }],
            ..turn()
        };
        let body = entry_of(&settled).body;
        let [Block::Facts(card)] = body.as_slice() else {
            panic!("expected one facts card, got {body:?}")
        };
        assert_eq!(card.title, "Answered · 1 question");
        assert_eq!(card.facts[0].label, "Question");
    }
}
