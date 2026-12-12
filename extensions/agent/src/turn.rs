use std::time::{Duration, Instant};

use crate::excerpt::excerpt_label;
use crate::mozaic_agent::{
    AnswerAsk, AnswerQuestion, Ask, Attachment, ConfigChoice, ConfigOption, ConfigSelect,
    ConfigSet, ConfigValue, ContentRef, Cost, Excerpt, Picture, PlanEntry, PlanStatus, Prompted,
    Provider, ProviderState, ProviderStatus, Question, QuestionAnswer, QuestionOption,
    QuestionReply, Said, SubagentPart, SubagentState, ToolPart, Usage, WhenShellMoves,
};
use crate::pictures::phrases;
use crate::questions;
use mozaic_quote::Place;
use mozaic_ui::{ChoiceOption, Does, Entry, Selection, Sent};
use mozaic_workspace::{Link, Workspace};

use mozaic_attention::{Action, Outcome, Raise, RunFinished, Severity};
use mozaic_wit_json::{F64, U64};
use serde_json::{Value, json};

const CLAIM_WITHIN: Duration = Duration::from_secs(60);
const UNSAID: &str = "its work ended without saying how";
const FAILED: &str = "it failed";
const LAST_TOOL: usize = 60;
const NO_REPLY_YET: &str = "It hasn't replied yet.";
const NO_TOOLS: &str = "It hasn't called a tool yet.";
const NEW_CONVERSATION: &str = "Starts a new conversation";

pub enum Ended {
    Finished(String),
    Interrupted(String),
}

pub struct Reported {
    pub state: SubagentState,
    pub reason: Option<String>,
    pub ended: Option<Ended>,
}

pub fn reported(state: &Value) -> Reported {
    let going = |state| Reported {
        state,
        reason: None,
        ended: None,
    };
    match (state["state"].as_str(), state["stopReason"].as_str()) {
        (Some("running"), _) => going(SubagentState::Running),
        (Some("requires_action"), _) => going(SubagentState::Waiting),
        (Some("idle"), Some(stop @ ("end_turn" | "cancelled"))) => Reported {
            state: if stop == "end_turn" {
                SubagentState::Done
            } else {
                SubagentState::Stopped
            },
            reason: None,
            ended: Some(Ended::Finished(stop.to_owned())),
        },
        (Some("idle"), Some("error")) => {
            let why = state["error"]["message"]
                .as_str()
                .filter(|why| !why.trim().is_empty())
                .unwrap_or(FAILED)
                .to_owned();
            Reported {
                state: SubagentState::Failed,
                reason: Some(why.clone()),
                ended: Some(Ended::Interrupted(why)),
            }
        }
        (Some("idle"), Some(stop)) => Reported {
            state: SubagentState::Failed,
            reason: Some(stop.replace('_', " ")),
            ended: Some(Ended::Finished(stop.to_owned())),
        },
        _ => Reported {
            state: SubagentState::Unknown,
            reason: None,
            ended: Some(Ended::Interrupted(UNSAID.to_owned())),
        },
    }
}

fn clipped(text: &str, most: usize) -> String {
    let kept: String = text.chars().take(most).collect();
    if kept.len() < text.len() {
        format!("{kept}…")
    } else {
        kept
    }
}

pub fn last_tool(update: &Value) -> Option<String> {
    let title = update["title"].as_str()?.lines().next()?.trim();
    if title.is_empty() {
        return None;
    }
    let name = update["_meta"]["claudeCode"]["toolName"]
        .as_str()
        .or_else(|| update["name"].as_str())
        .filter(|name| !title.starts_with(name));
    let said = match name {
        Some(name) => format!("{name}: {title}"),
        None => title.to_owned(),
    };
    Some(clipped(&said, LAST_TOOL))
}

pub fn own_tool_title(update: &Value, servers: &[&str]) -> Option<String> {
    let named = update["_meta"]["claudeCode"]["toolName"]
        .as_str()
        .or_else(|| update["title"].as_str())?;
    let tool = servers
        .iter()
        .find_map(|server| named.strip_prefix(&format!("mcp__{server}__")))?;
    let mut words = tool.replace('_', " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    Some(words)
}

pub fn sending_title(update: &Value, done: bool) -> Option<Option<String>> {
    let named = update["_meta"]["claudeCode"]["toolName"]
        .as_str()
        .or_else(|| update["title"].as_str())?;
    named.ends_with("__agent_send_to").then_some(())?;
    Some(
        update["rawInput"]["to"]
            .as_str()
            .map(|to| crate::names::sent_to_title(to, done)),
    )
}

pub fn said_text(content: &Value) -> String {
    let texts: Vec<&str> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    texts.join("\n")
}

pub fn subagent_title(title: Option<&str>, role: Option<&str>) -> String {
    match (title.map(str::trim).filter(|title| !title.is_empty()), role) {
        (Some(title), _) => title.to_owned(),
        (None, Some(role)) => format!("A {role} subagent"),
        (None, None) => "A subagent".to_owned(),
    }
}

pub fn subagent_said(said: Option<&Said>, tools: &[String], part: SubagentPart) -> String {
    match part {
        SubagentPart::Prompt => said.map(|said| said.prompt.clone()).unwrap_or_default(),
        SubagentPart::Reply => said
            .map(|said| reply_text(&said.texts))
            .filter(|reply| !reply.trim().is_empty())
            .unwrap_or_else(|| NO_REPLY_YET.to_owned()),
        SubagentPart::Tools if tools.is_empty() => NO_TOOLS.to_owned(),
        SubagentPart::Tools => tools.join("\n"),
    }
}

pub fn allowing(tools: &[String], path: &[String]) -> Option<serde_json::Map<String, Value>> {
    if tools.is_empty() || path.is_empty() {
        return None;
    }
    let nested = path
        .iter()
        .rev()
        .fold(json!(tools), |inner, key| json!({ key: inner }));
    nested.as_object().cloned()
}

pub fn session_meta(
    allowed: Option<serde_json::Map<String, Value>>,
) -> serde_json::Map<String, Value> {
    let mut meta = Value::Object(serde_json::Map::new());
    merge(
        &mut meta,
        json!({"claudeCode": {"options": {"promptSuggestions": false}}}),
    );
    if let Some(allowed) = allowed {
        merge(&mut meta, Value::Object(allowed));
    }
    meta.as_object().cloned().unwrap_or_default()
}

fn merge(into: &mut Value, from: Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from,
    }
}

pub fn meta_at<'a>(meta: &'a Value, path: &[String]) -> &'a Value {
    path.iter().fold(meta, |inner, key| &inner[key])
}

pub struct Run {
    pub call: String,
    pub terminal: String,
    pub command: String,
    pub turn: Option<u32>,
    pub seen: Instant,
    pub claimed: bool,
}

pub fn ran_in_terminal(update: &Value, tool: &str, own: &str) -> Option<(String, String)> {
    let named = update["_meta"]["claudeCode"]["toolName"]
        .as_str()
        .or_else(|| update["name"].as_str());
    if named != Some(tool) {
        return None;
    }
    let input = &update["rawInput"];
    let command = input["command"]
        .as_str()
        .map(str::trim)
        .filter(|command| !command.is_empty())?;
    let terminal = input["terminal"].as_str().unwrap_or(own);
    Some((terminal.to_owned(), command.to_owned()))
}

pub fn remembered(runs: &mut Vec<Run>, run: Run) {
    match runs.iter_mut().find(|each| each.call == run.call) {
        Some(each) if !each.claimed => {
            each.terminal = run.terminal;
            each.command = run.command;
        }
        Some(_) => {}
        None => runs.push(run),
    }
}

pub fn claimed<'a>(
    runs: &'a mut Vec<Run>,
    terminal: &str,
    command: &str,
    now: Instant,
) -> Option<&'a Run> {
    runs.retain(|run| now.saturating_duration_since(run.seen) < CLAIM_WITHIN);
    let run = runs
        .iter_mut()
        .find(|run| !run.claimed && run.terminal == terminal && run.command == command.trim())?;
    run.claimed = true;
    Some(run)
}

pub fn told(outcome: Prompted, folder: &str, name: &str) -> String {
    match outcome {
        Prompted::Queued => format!("Queued for {folder}: {name} reads it when this turn ends."),
        Prompted::Started | Prompted::Steered => {
            format!("Sent to {folder}. {name} answers in that terminal.")
        }
    }
}

pub fn steered_text(text: &str, excerpts: &[Excerpt], pictures: &[Picture]) -> String {
    let shown: Vec<String> = excerpts
        .iter()
        .map(excerpt_label)
        .chain(phrases(pictures))
        .collect();
    if shown.is_empty() {
        return text.to_owned();
    }
    format!("{text} · showed the agent: {}", shown.join(", "))
}

pub fn prompted(ready: bool, running: bool, steering: bool) -> Prompted {
    match (ready, running, steering) {
        (true, false, _) => Prompted::Started,
        (true, true, true) => Prompted::Steered,
        _ => Prompted::Queued,
    }
}

const ANSWER_ASK: &str = "mozaic:agent/answer-ask";
const ANSWER_QUESTION: &str = "mozaic:agent/answer-question";
const QUESTION_FIELD: &str = "question_";
const OTHER_FIELD: &str = "_custom";

pub const TERMINAL: &str = mozaic_terminal::PACKAGE;

pub fn unavailable(wanted: &str, statuses: &[ProviderStatus]) -> Option<String> {
    let mine: Vec<&ProviderStatus> = statuses
        .iter()
        .filter(|status| wanted.is_empty() || status.provider == wanted)
        .collect();
    if mine
        .iter()
        .any(|status| status.state != ProviderState::Unavailable)
    {
        return None;
    }
    let down = mine.first()?;
    Some(format!("{} isn't available: {}", down.name, why(down)))
}

fn why(status: &ProviderStatus) -> &str {
    status.detail.as_deref().unwrap_or("it didn't say why")
}

fn how(status: &ProviderStatus) -> String {
    let state = match status.state {
        ProviderState::Ready => "ready".to_owned(),
        ProviderState::Preparing => "getting ready".to_owned(),
        ProviderState::Unavailable => format!("unavailable: {}", why(status)),
    };
    format!("{} · {state}", status.name)
}

pub fn provider_choices(
    current: Option<&Provider>,
    offered: &[Provider],
    statuses: &[ProviderStatus],
) -> Vec<ChoiceOption> {
    let latest = current
        .and_then(|provider| {
            statuses
                .iter()
                .find(|status| status.provider == provider.provider)
        })
        .or_else(|| statuses.first());
    let Some(latest) = latest else {
        return Vec::new();
    };
    let mut choices = vec![ChoiceOption {
        value: String::new(),
        label: format!("Automatic: {}", how(latest)),
    }];
    choices.extend(statuses.iter().map(|status| ChoiceOption {
        value: status.provider.clone(),
        label: how(status),
    }));
    for provider in offered {
        if !choices
            .iter()
            .any(|choice| choice.value == provider.provider)
        {
            choices.push(ChoiceOption {
                value: provider.provider.clone(),
                label: provider.name.clone(),
            });
        }
    }
    choices
}

pub fn provider_picks(in_use: &str, choices: Vec<ChoiceOption>) -> Vec<Entry> {
    choices
        .into_iter()
        .map(|choice| {
            let current = choice.value == in_use;
            Entry {
                label: choice.label,
                description: (!current).then(|| NEW_CONVERSATION.to_owned()),
                current,
                does: Does::Request(Sent {
                    request: "choose-provider".to_owned(),
                    payload: json!({ "provider": choice.value }).to_string(),
                }),
                fold: None,
            }
        })
        .collect()
}

pub fn holding(workspaces: Vec<Workspace>, panel: &str) -> Option<Workspace> {
    workspaces.into_iter().find(|workspace| {
        workspace.workspace == panel || workspace.panels.iter().any(|each| each.panel == panel)
    })
}

pub fn asked_terminal(
    panel: &str,
    workspace: &Workspace,
    links: &[Link],
    last_asked: Option<&str>,
) -> Option<String> {
    let terminals: Vec<&str> = workspace
        .panels
        .iter()
        .filter(|each| each.kind == TERMINAL)
        .map(|each| each.panel.as_str())
        .collect();
    let here = |terminal: Option<&str>| {
        terminal
            .filter(|terminal| terminals.contains(terminal))
            .map(ToOwned::to_owned)
    };
    let linked = links
        .iter()
        .find(|link| link.panel == panel)
        .map(|link| link.terminal.as_str());
    let grouped = workspace
        .groups
        .iter()
        .find(|group| group.panels.iter().any(|member| member == panel))
        .and_then(|group| {
            group
                .panels
                .iter()
                .find(|member| terminals.contains(&member.as_str()))
                .cloned()
        });
    here(Some(panel))
        .or_else(|| here(linked))
        .or(grouped)
        .or_else(|| here(last_asked))
        .or_else(|| terminals.first().map(|first| (*first).to_owned()))
}

pub fn folder_name(cwd: &str, home: &str) -> String {
    if !home.is_empty() && cwd == home {
        return "~".to_owned();
    }
    cwd.split('/')
        .rfind(|segment| !segment.is_empty())
        .unwrap_or("/")
        .to_owned()
}

pub enum Pointed {
    Here(Option<String>),
    Command(U64),
    Reply(u64),
    Clicked(String),
    Nothing,
}

pub fn pointed_at(selection: &Selection) -> Pointed {
    let entry = selection
        .entry
        .as_deref()
        .and_then(|entry| entry.parse().ok());
    match (entry, selection.about.as_deref()) {
        (Some(command), Some(TERMINAL)) => Pointed::Command(U64(command)),
        (Some(seq), Some(crate::mozaic_agent::PACKAGE)) => Pointed::Reply(seq),
        _ => match Place::of(selection) {
            Some(place @ Place::Block { .. }) if selection.entry.is_none() => {
                Pointed::Clicked(mozaic_quote::named(&place))
            }
            Some(place @ (Place::Page { .. } | Place::Block { .. })) => {
                Pointed::Here(Some(mozaic_quote::named(&place)))
            }
            Some(_) => Pointed::Here(None),
            None => Pointed::Nothing,
        },
    }
}

pub fn looking_at(source: &str) -> String {
    mozaic_quote::excerpt(&Place::Named(source), None)
}

pub fn reply_source(name: &str, prompt: &str) -> String {
    format!("{name}'s reply to “{}”", said(prompt))
}

pub fn reply_text(texts: &[String]) -> String {
    let written: Vec<&str> = texts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect();
    written.join("\n\n")
}

pub fn selected(
    selection: &Selection,
    source: Option<String>,
    text: Option<ContentRef>,
) -> Excerpt {
    match source {
        Some(source) => Excerpt {
            path: String::new(),
            first_line: None,
            last_line: None,
            text,
            source: Some(source),
        },
        None => Excerpt {
            path: selection.path.clone().unwrap_or_default(),
            first_line: selection.first_line,
            last_line: selection.last_line,
            text,
            source: None,
        },
    }
}

pub fn attached_key(excerpt: &Excerpt) -> String {
    let text = excerpt.text.as_ref().map_or("", |text| text.hash.as_str());
    let place = excerpt.source.as_deref().unwrap_or(&excerpt.path);
    format!(
        "{place}:{:?}:{:?}:{text}",
        excerpt.first_line, excerpt.last_line
    )
}

pub fn signal_key(stream: &str, ask: &str) -> String {
    format!("{stream}/{ask}")
}

fn said(prompt: &str) -> String {
    let first = prompt.lines().next().unwrap_or(prompt).trim();
    let said: String = first.chars().take(60).collect();
    if said.len() < first.len() {
        format!("{said}…")
    } else {
        said
    }
}

pub fn turn_done(stream: &str, name: &str, turn: u32, prompt: &str, took_ms: U64) -> RunFinished {
    RunFinished {
        key: format!("{stream}/turn/{turn}"),
        what: format!("{name} on “{}”", said(prompt)),
        outcome: Outcome::Finished,
        took_ms,
        panel: Some(stream.to_owned()),
    }
}

pub fn approval(stream: &str, name: &str, asked: &Ask) -> Raise {
    let action = |id: &str, label: &str| Action {
        label: label.to_owned(),
        strm: stream.to_owned(),
        request: ANSWER_ASK.to_owned(),
        payload: json!(AnswerAsk {
            ask: asked.ask.clone(),
            chosen: Some(id.to_owned()),
        })
        .to_string(),
    };
    Raise {
        key: signal_key(stream, &asked.ask),
        severity: Severity::Warn,
        title: format!("{name} needs your approval: {}", asked.title),
        panel: Some(stream.to_owned()),
        workspace: None,
        actions: asked
            .options
            .iter()
            .map(|option| action(&option.id, &option.name))
            .collect(),
    }
}

pub fn question_signal(stream: &str, question: &Question) -> Raise {
    let action = |option: &QuestionOption| Action {
        label: option.label.clone(),
        strm: stream.to_owned(),
        request: ANSWER_QUESTION.to_owned(),
        payload: json!(AnswerQuestion {
            question: question.question.clone(),
            picked: vec![option.label.clone()],
            other: String::new(),
            skip: false,
        })
        .to_string(),
    };
    let actions = if question.many {
        Vec::new()
    } else {
        question.options.iter().map(action).collect()
    };
    Raise {
        key: signal_key(stream, &question.question),
        severity: Severity::Warn,
        title: question.text.clone(),
        panel: Some(stream.to_owned()),
        workspace: None,
        actions,
    }
}

pub struct Field {
    pub name: String,
    pub question: Question,
}

fn question_field(request: &Value, ask: &str, index: usize, single: bool) -> Option<Field> {
    let name = format!("{QUESTION_FIELD}{index}");
    let property = &request["requestedSchema"]["properties"][&name];
    let (many, offered) = match property["type"].as_str()? {
        "string" => (false, &property["oneOf"]),
        "array" => (true, &property["items"]["anyOf"]),
        _ => return None,
    };
    let options = offered
        .as_array()?
        .iter()
        .map(|option| {
            Some(QuestionOption {
                label: option["const"].as_str()?.to_owned(),
                description: option["description"].as_str().map(ToOwned::to_owned),
            })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|options| !options.is_empty())?;
    let text = property["description"]
        .as_str()
        .or_else(|| single.then(|| request["message"].as_str()).flatten())?;
    Some(Field {
        name,
        question: Question {
            question: format!("{ask}-{index}"),
            tool: request["toolCallId"].as_str()?.to_owned(),
            header: property["title"].as_str().unwrap_or_default().to_owned(),
            text: text.to_owned(),
            many,
            options,
        },
    })
}

pub fn asked_questions(request: &Value, ask: &str) -> Option<Vec<Field>> {
    if request["mode"] != "form" || !request["toolCallId"].is_string() {
        return None;
    }
    let mut indexes = Vec::new();
    for name in request["requestedSchema"]["properties"].as_object()?.keys() {
        let named = name.strip_prefix(QUESTION_FIELD)?;
        let index: usize = named
            .strip_suffix(OTHER_FIELD)
            .unwrap_or(named)
            .parse()
            .ok()?;
        if !name.ends_with(OTHER_FIELD) {
            indexes.push(index);
        }
    }
    indexes.sort_unstable();
    let single = indexes.len() == 1;
    indexes
        .into_iter()
        .map(|index| question_field(request, ask, index, single))
        .collect::<Option<Vec<_>>>()
        .filter(|fields| !fields.is_empty())
}

pub fn replied(
    question: &Question,
    picked: Vec<String>,
    other: &str,
    skip: bool,
) -> Result<QuestionAnswer, String> {
    if skip {
        return Ok(QuestionAnswer::Skipped);
    }
    if let Some(unknown) = picked.iter().find(|label| {
        question
            .options
            .iter()
            .all(|option| &option.label != *label)
    }) {
        return Err(format!("“{unknown}” isn't one of its options"));
    }
    if !question.many && picked.len() > 1 {
        return Err("Pick only one option".to_owned());
    }
    let other = Some(other.trim())
        .filter(|other| !other.is_empty())
        .map(ToOwned::to_owned);
    if picked.is_empty() && other.is_none() {
        return Err("Pick an option or write your own answer, or skip it".to_owned());
    }
    Ok(QuestionAnswer::Answered(QuestionReply { picked, other }))
}

pub fn changed_note(question: &Question, was: &QuestionAnswer, now: &QuestionReply) -> String {
    let named = if question.header.is_empty() {
        &question.text
    } else {
        &question.header
    };
    let now = questions::said(now);
    match was {
        QuestionAnswer::Answered(reply) => format!(
            "I changed my answer to “{named}”: {now} instead of {}",
            questions::said(reply)
        ),
        QuestionAnswer::Skipped => {
            format!("I changed my answer to “{named}”: {now} instead of skipping it")
        }
        QuestionAnswer::Cancelled => format!("I answered “{named}” after all: {now}"),
    }
}

pub fn accepted<'a>(
    answers: impl IntoIterator<Item = (&'a Field, &'a QuestionAnswer)>,
) -> serde_json::Map<String, Value> {
    let mut content = serde_json::Map::new();
    for (field, answer) in answers {
        let QuestionAnswer::Answered(reply) = answer else {
            continue;
        };
        let picked = match (field.question.many, reply.picked.first()) {
            (true, Some(_)) => Some(json!(reply.picked)),
            (false, Some(first)) => Some(json!(first)),
            (_, None) => None,
        };
        if let Some(picked) = picked {
            content.insert(field.name.clone(), picked);
        }
        if let Some(other) = &reply.other {
            content.insert(format!("{}{OTHER_FIELD}", field.name), json!(other));
        }
    }
    content
}

pub fn context_note(moves: WhenShellMoves, previous: &str, cwd: &str) -> Option<String> {
    (moves != WhenShellMoves::StayPut && previous != cwd)
        .then(|| format!("The shell is now in {cwd}."))
}

pub fn renews(moves: WhenShellMoves, session_cwd: &str, cwd: &str, running: bool) -> bool {
    moves == WhenShellMoves::NewSession && !running && session_cwd != cwd
}

pub fn with_note(note: Option<&str>, prompt: &str) -> String {
    match note {
        Some(note) => format!("{note}\n\n{prompt}"),
        None => prompt.to_owned(),
    }
}

pub fn with_attachment(
    prompt: &str,
    attachment: &Attachment,
    cwd: &str,
    output: Result<String, String>,
) -> String {
    let shown = mozaic_quote::ran(
        &attachment.command,
        cwd,
        attachment.exit_code,
        output.as_deref().map_err(String::as_str),
        attachment.cut,
    );
    if prompt.is_empty() {
        shown
    } else {
        format!("{prompt}\n\n{shown}")
    }
}

fn place_of(excerpt: &Excerpt) -> Place<'_> {
    match &excerpt.source {
        Some(source) => Place::Named(source),
        None if excerpt.path.is_empty() => Place::Selected,
        None => Place::File {
            path: &excerpt.path,
            first_line: excerpt.first_line,
            last_line: excerpt.last_line,
        },
    }
}

fn excerpted(excerpt: &Excerpt, read: &impl Fn(&ContentRef) -> Result<String, String>) -> String {
    let text = excerpt.text.as_ref().map(read);
    let text = text
        .as_ref()
        .map(|text| text.as_deref().map_err(String::as_str));
    mozaic_quote::excerpt(&place_of(excerpt), text)
}

pub fn copied(excerpt: &Excerpt, text: &str) -> String {
    if text.is_empty() {
        return excerpt
            .source
            .clone()
            .unwrap_or_else(|| excerpt.path.clone());
    }
    mozaic_quote::excerpt(&place_of(excerpt), Some(Ok(text)))
}

pub fn with_excerpts(
    prompt: &str,
    excerpts: &[Excerpt],
    read: impl Fn(&ContentRef) -> Result<String, String>,
) -> String {
    let shown: Vec<String> = excerpts
        .iter()
        .map(|excerpt| excerpted(excerpt, &read))
        .collect();
    if shown.is_empty() {
        return prompt.to_owned();
    }
    let shown = shown.join("\n\n");
    if prompt.is_empty() {
        shown
    } else {
        format!("{prompt}\n\n{shown}")
    }
}

pub fn config_options(value: &Value) -> Vec<ConfigOption> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(config_option)
        .collect()
}

fn config_option(option: &Value) -> Option<ConfigOption> {
    let value = match option["type"].as_str()? {
        "select" => ConfigValue::Select(ConfigSelect {
            current: option["currentValue"].as_str()?.to_owned(),
            choices: choices(&option["options"]),
        }),
        "boolean" => ConfigValue::Boolean {
            value: option["currentValue"].as_bool()?,
        },
        _ => return None,
    };
    Some(ConfigOption {
        id: option["id"].as_str()?.to_owned(),
        name: option["name"].as_str()?.to_owned(),
        description: option["description"].as_str().map(ToOwned::to_owned),
        category: option["category"].as_str().map(ToOwned::to_owned),
        value,
    })
}

fn choices(options: &Value) -> Vec<ConfigChoice> {
    options
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| match entry["options"].as_array() {
            Some(grouped) => grouped
                .iter()
                .filter_map(|choice| config_choice(choice, entry["name"].as_str()))
                .collect(),
            None => config_choice(entry, None).into_iter().collect::<Vec<_>>(),
        })
        .collect()
}

fn config_choice(choice: &Value, group: Option<&str>) -> Option<ConfigChoice> {
    Some(ConfigChoice {
        value: choice["value"].as_str()?.to_owned(),
        name: choice["name"].as_str()?.to_owned(),
        description: choice["description"].as_str().map(ToOwned::to_owned),
        group: group.map(ToOwned::to_owned),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub patch: String,
    pub added: u32,
    pub removed: u32,
    pub exact: bool,
}

pub fn changes(content: &Value) -> Vec<Change> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "diff")
        .filter_map(change)
        .collect()
}

pub fn previewed(input: &Value, read: impl Fn(&str) -> Option<String>) -> Option<Change> {
    let path = input["file_path"]
        .as_str()
        .or_else(|| input["path"].as_str())?;
    if let Some(old) = input["old_string"].as_str() {
        let new = input["new_string"].as_str().unwrap_or_default();
        let before = read(path)?;
        if old.is_empty() || !before.contains(old) {
            return None;
        }
        let after = if input["replace_all"] == true {
            before.replace(old, new)
        } else {
            before.replacen(old, new, 1)
        };
        return exact(path, &before, &after);
    }
    let written = ["content", "file_text", "file_content"]
        .iter()
        .find_map(|key| input[key].as_str())?;
    exact(path, &read(path).unwrap_or_default(), written)
}

pub fn patched(response: &Value) -> Option<Change> {
    let path = response["filePath"].as_str()?;
    let hunks = response["structuredPatch"]
        .as_array()
        .filter(|hunks| !hunks.is_empty());
    let Some(hunks) = hunks else {
        let created = response["content"]
            .as_str()
            .filter(|_| response["type"] == "create")?;
        return exact(path, "", created);
    };
    let mut patch = format!("--- a/{path}\n+++ b/{path}\n");
    for hunk in hunks {
        let range = |start: &str, lines: &str| {
            format!(
                "{},{}",
                hunk[start].as_u64().unwrap_or(0),
                hunk[lines].as_u64().unwrap_or(0)
            )
        };
        patch.push_str(&format!(
            "@@ -{} +{} @@\n",
            range("oldStart", "oldLines"),
            range("newStart", "newLines")
        ));
        for line in hunk["lines"].as_array().into_iter().flatten() {
            patch.push_str(line.as_str()?);
            patch.push('\n');
        }
    }
    let (added, removed) = counted(&patch);
    Some(Change {
        path: path.to_owned(),
        patch,
        added,
        removed,
        exact: true,
    })
}

fn exact(path: &str, before: &str, after: &str) -> Option<Change> {
    let patch = unified(path, before, after);
    let (added, removed) = counted(&patch);
    (added + removed > 0).then(|| Change {
        path: path.to_owned(),
        patch,
        added,
        removed,
        exact: true,
    })
}

fn change(item: &Value) -> Option<Change> {
    let path = item["path"].as_str()?.to_owned();
    let offered = &item["_meta"]["jetbrains"]["air"]["diffPatch"];
    let (patch, exact) = match offered["text"].as_str() {
        Some(text) if offered["format"] == "git_patch" => (text.to_owned(), true),
        _ => {
            let old = item["oldText"].as_str();
            let new = item["newText"].as_str()?;
            (unified(&path, old.unwrap_or_default(), new), old.is_none())
        }
    };
    let (added, removed) = counted(&patch);
    (added + removed > 0).then_some(Change {
        path,
        patch,
        added,
        removed,
        exact,
    })
}

fn unified(path: &str, old: &str, new: &str) -> String {
    similar::TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string()
}

fn counted(patch: &str) -> (u32, u32) {
    let mut in_hunk = false;
    let (mut added, mut removed) = (0, 0);
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            in_hunk = false;
        } else if line.starts_with("@@") {
            in_hunk = true;
        } else if in_hunk && line.starts_with('+') {
            added += 1;
        } else if in_hunk && line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

pub fn usage(update: &Value) -> Option<Usage> {
    let cost = &update["cost"];
    Some(Usage {
        used: U64(update["used"].as_u64()?),
        size: U64(update["size"].as_u64()?),
        cost: cost["amount"].as_f64().map(|amount| Cost {
            amount: F64(amount),
            currency: cost["currency"].as_str().unwrap_or("USD").to_owned(),
        }),
    })
}

pub fn setting(id: &str, value: &ConfigSet) -> Value {
    match value {
        ConfigSet::Choice { value } => json!({"configId": id, "value": value}),
        ConfigSet::Boolean { value } => json!({"configId": id, "type": "boolean", "value": value}),
    }
}

pub fn start_mode(wanted: Option<&str>, current: &str, offered: &[String]) -> Option<String> {
    let wanted = wanted?;
    let switch =
        current == "default" && wanted != current && offered.iter().any(|mode| mode == wanted);
    switch.then(|| wanted.to_owned())
}

pub fn steering(initialized: &Value) -> bool {
    initialized["_meta"]["steering"]["supported"].as_bool() == Some(true)
}

pub fn takes_pictures(initialized: &Value) -> bool {
    initialized["agentCapabilities"]["promptCapabilities"]["image"].as_bool() == Some(true)
}

pub fn resumes(initialized: &Value) -> bool {
    !initialized["agentCapabilities"]["sessionCapabilities"]["resume"].is_null()
}

pub fn loads(initialized: &Value) -> bool {
    initialized["agentCapabilities"]["loadSession"].as_bool() == Some(true)
}

pub fn closes(initialized: &Value) -> bool {
    !initialized["agentCapabilities"]["sessionCapabilities"]["close"].is_null()
}

pub fn resumed_mode(
    was: Option<&str>,
    current: Option<&str>,
    offered: &[String],
) -> Option<String> {
    let was = was?;
    (Some(was) != current && offered.iter().any(|mode| mode == was)).then(|| was.to_owned())
}

pub fn restored(before: &[ConfigOption], now: &[ConfigOption]) -> Vec<(String, ConfigSet)> {
    before
        .iter()
        .filter(|option| option.category.as_deref() != Some("mode"))
        .filter_map(|option| {
            let offered = now.iter().find(|offered| offered.id == option.id)?;
            let value = match (&option.value, &offered.value) {
                (ConfigValue::Select(was), ConfigValue::Select(is))
                    if was.current != is.current
                        && is.choices.iter().any(|choice| choice.value == was.current) =>
                {
                    ConfigSet::Choice {
                        value: was.current.clone(),
                    }
                }
                (ConfigValue::Boolean { value: was }, ConfigValue::Boolean { value: is })
                    if was != is =>
                {
                    ConfigSet::Boolean { value: *was }
                }
                _ => return None,
            };
            Some((option.id.clone(), value))
        })
        .collect()
}

pub fn text(update: &Value) -> Option<&str> {
    let content = &update["content"];
    (content["type"] == "text")
        .then(|| content["text"].as_str())
        .flatten()
}

pub fn locations(update: &Value) -> Vec<String> {
    update["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|location| location["path"].as_str().map(ToOwned::to_owned))
        .collect()
}

fn pretty(value: &Value) -> String {
    value.as_str().map_or_else(
        || serde_json::to_string_pretty(value).unwrap_or_default(),
        ToOwned::to_owned,
    )
}

fn input_text(input: &Value) -> String {
    input["command"]
        .as_str()
        .map_or_else(|| pretty(input), ToOwned::to_owned)
}

fn output_text(output: &Value) -> String {
    let entries = |key: &str| output[key].as_array().into_iter().flatten();
    let terminal: Vec<&str> = entries("meta")
        .filter_map(|entry| entry["terminal_output"]["data"].as_str())
        .collect();
    if !terminal.is_empty() {
        return terminal.concat();
    }
    let raw = &output["rawOutput"];
    if let Some(raw) = raw.as_str().filter(|raw| !raw.trim().is_empty()) {
        return raw.to_owned();
    }
    let texts: Vec<&str> = entries("content")
        .filter(|item| item["content"]["type"] == "text")
        .filter_map(|item| item["content"]["text"].as_str())
        .collect();
    if !texts.is_empty() {
        return texts.join("\n");
    }
    if raw.is_null() {
        String::new()
    } else {
        pretty(raw)
    }
}

pub fn tool_text(stored: &Value, part: ToolPart) -> String {
    match part {
        ToolPart::Input => input_text(stored),
        ToolPart::Output => output_text(stored),
    }
}

pub fn given(value: &Value) -> Option<&Value> {
    let empty = value.is_null() || value.as_object().is_some_and(serde_json::Map::is_empty);
    (!empty).then_some(value)
}

fn shorten(path: &str, cwd: &str) -> String {
    path.strip_prefix(&format!("{cwd}/"))
        .unwrap_or(path)
        .to_owned()
}

fn quoted(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let clipped: String = line.chars().take(60).collect();
    if clipped.len() < text.len() {
        format!("“{clipped}…”")
    } else {
        format!("“{clipped}”")
    }
}

pub fn explain(raw: &Value, kind: &str, title: &str, cwd: &str) -> String {
    let field = |name: &str| raw[name].as_str().filter(|text| !text.trim().is_empty());
    if let Some(description) = field("description") {
        return description.to_owned();
    }
    if let Some(path) = field("file_path").or_else(|| field("notebook_path")) {
        let short = shorten(path, cwd);
        return match (
            kind,
            field("content").map(|content| content.lines().count()),
        ) {
            ("read", _) => format!("Read {short}"),
            (_, Some(lines)) => format!("Write {short} ({lines} lines)"),
            _ => format!("Edit {short}"),
        };
    }
    if let Some(pattern) = field("pattern") {
        let place = field("path")
            .map(|path| format!(" in {}", shorten(path, cwd)))
            .unwrap_or_default();
        return format!("Search for {}{place}", quoted(pattern));
    }
    if let Some(url) = field("url") {
        return format!("Fetch {url}");
    }
    if let Some(query) = field("query") {
        return format!("Search the web for {}", quoted(query));
    }
    if raw["todos"].is_array() {
        return "Update the to-do list".to_owned();
    }
    title
        .lines()
        .next()
        .unwrap_or(title)
        .chars()
        .take(80)
        .collect()
}

pub fn finished(status: &str) -> bool {
    matches!(status, "completed" | "failed")
}

#[derive(Default)]
pub struct Pending {
    text: String,
}

impl Pending {
    pub fn push(&mut self, piece: &str) -> bool {
        let first = self.text.is_empty();
        self.text.push_str(piece);
        first && !piece.is_empty()
    }

    pub fn take(&mut self) -> Option<String> {
        (!self.text.is_empty()).then(|| std::mem::take(&mut self.text))
    }
}

pub fn plan_entries(list: &Value) -> Option<Vec<PlanEntry>> {
    let steps = list.as_array()?;
    Some(
        steps
            .iter()
            .filter_map(|step| {
                let content = step["content"].as_str().filter(|text| !text.is_empty())?;
                let status = match step["status"].as_str() {
                    Some("completed") => PlanStatus::Completed,
                    Some("in_progress") => PlanStatus::InProgress,
                    _ => PlanStatus::Pending,
                };
                Some(PlanEntry {
                    content: content.to_owned(),
                    status,
                })
            })
            .collect(),
    )
}

const MURMUR: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Murmur {
    logged: Option<Instant>,
}

impl Murmur {
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .logged
            .is_none_or(|logged| now.duration_since(logged) >= MURMUR);
        if due {
            self.logged = Some(now);
        }
        due
    }
}

#[derive(Default)]
pub struct Output {
    content: Value,
    raw: Value,
    meta: Vec<Value>,
}

impl Output {
    pub fn update(&mut self, update: &Value) {
        if !update["content"].is_null() {
            self.content = update["content"].clone();
        }
        if !update["rawOutput"].is_null() {
            self.raw = update["rawOutput"].clone();
        }
        if !update["_meta"].is_null() {
            self.meta.push(update["_meta"].clone());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.content.is_null() && self.raw.is_null() && self.meta.is_empty()
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({"content": self.content, "rawOutput": self.raw, "meta": self.meta})
    }
}

pub fn offered_options(options: impl IntoIterator<Item = ConfigOption>) -> Vec<ChoiceOption> {
    let mut offered: Vec<ChoiceOption> = Vec::new();
    for option in options {
        if !offered.iter().any(|known| known.value == option.id) {
            offered.push(ChoiceOption {
                value: option.id,
                label: option.name,
            });
        }
    }
    offered
}

const AGAIN: usize = 8;

pub fn again<'a>(prompts: impl IntoIterator<Item = &'a str>, cwd: &str) -> Vec<Entry> {
    let mut seen: Vec<&str> = Vec::new();
    for prompt in prompts.into_iter().map(str::trim) {
        if !prompt.is_empty() && !seen.contains(&prompt) {
            seen.push(prompt);
        }
        if seen.len() == AGAIN {
            break;
        }
    }
    seen.into_iter()
        .map(|prompt| Entry {
            label: prompt.lines().next().unwrap_or(prompt).to_owned(),
            description: Some("Ask Claude again".to_owned()),
            current: false,
            does: Does::Request(Sent {
                request: "prompt".to_owned(),
                payload: serde_json::json!({
                    "text": prompt,
                    "cwd": cwd,
                    "attachment": null,
                    "excerpts": [],
                })
                .to_string(),
            }),
            fold: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::mozaic_agent::AskOption;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_subagents_reported_state_says_how_it_stands_and_how_its_turn_ends() {
        let read = |state: Value| {
            let reported = reported(&state);
            let ended = match reported.ended {
                Some(Ended::Finished(stop)) => format!("finished: {stop}"),
                Some(Ended::Interrupted(why)) => format!("interrupted: {why}"),
                None => "open".to_owned(),
            };
            (reported.state, reported.reason, ended)
        };
        assert_eq!(
            read(json!({"state": "running"})),
            (SubagentState::Running, None, "open".to_owned())
        );
        assert_eq!(
            read(json!({"state": "requires_action"})),
            (SubagentState::Waiting, None, "open".to_owned())
        );
        assert_eq!(
            read(json!({"state": "idle", "stopReason": "end_turn"})),
            (SubagentState::Done, None, "finished: end_turn".to_owned())
        );
        assert_eq!(
            read(json!({"state": "idle", "stopReason": "cancelled"})),
            (
                SubagentState::Stopped,
                None,
                "finished: cancelled".to_owned()
            )
        );
        assert_eq!(
            read(json!({"state": "idle", "stopReason": "error",
                        "error": {"code": -32603, "message": "API Error: 529"}})),
            (
                SubagentState::Failed,
                Some("API Error: 529".to_owned()),
                "interrupted: API Error: 529".to_owned()
            )
        );
        assert_eq!(
            read(json!({"state": "idle", "stopReason": "max_tokens"})),
            (
                SubagentState::Failed,
                Some("max tokens".to_owned()),
                "finished: max_tokens".to_owned()
            )
        );
        assert_eq!(
            read(json!({"state": "idle"})),
            (
                SubagentState::Unknown,
                None,
                "interrupted: its work ended without saying how".to_owned()
            )
        );
    }

    #[test]
    fn a_subagents_last_tool_is_named_by_its_tool_and_title_on_one_short_line() {
        let meta = json!({"claudeCode": {"toolName": "Bash"}});
        assert_eq!(
            last_tool(&json!({"title": "cargo test\n--workspace", "_meta": meta})),
            Some("Bash: cargo test".to_owned())
        );
        assert_eq!(
            last_tool(&json!({"title": "Read notes.txt", "name": "Read"})),
            Some("Read notes.txt".to_owned())
        );
        assert_eq!(last_tool(&json!({"_meta": meta})), None);
        let long = "x".repeat(80);
        assert_eq!(
            last_tool(&json!({"title": long})).map(|said| said.chars().count()),
            Some(61)
        );
    }

    #[test]
    fn what_a_subagent_is_called_asked_and_answered_reads_as_text() {
        assert_eq!(
            said_text(&json!([{"type": "text", "text": "first"},
                              {"type": "image", "data": ""},
                              {"type": "text", "text": "second"}])),
            "first\nsecond"
        );
        assert_eq!(
            subagent_title(Some("Read notes.txt"), Some("general-purpose")),
            "Read notes.txt"
        );
        assert_eq!(
            subagent_title(Some(" "), Some("Explore")),
            "A Explore subagent"
        );
        assert_eq!(subagent_title(None, None), "A subagent");
        let said = Said {
            turn: 1,
            seq: U64(4),
            prompt: "Count the notes".to_owned(),
            texts: vec!["2".to_owned()],
            status: crate::mozaic_agent::TurnStatus::Finished,
        };
        let lines = ["✓ Read notes.txt".to_owned(), "· Bash".to_owned()];
        assert_eq!(
            subagent_said(Some(&said), &[], SubagentPart::Prompt),
            "Count the notes"
        );
        assert_eq!(subagent_said(Some(&said), &[], SubagentPart::Reply), "2");
        assert_eq!(
            subagent_said(None, &[], SubagentPart::Reply),
            "It hasn't replied yet."
        );
        assert_eq!(
            subagent_said(None, &lines, SubagentPart::Tools),
            "✓ Read notes.txt\n· Bash"
        );
        assert_eq!(
            subagent_said(None, &[], SubagentPart::Tools),
            "It hasn't called a tool yet."
        );
    }

    fn workspace() -> Workspace {
        let panel = |panel: &str, kind: &str| mozaic_workspace::Panel {
            panel: panel.to_owned(),
            kind: kind.to_owned(),
        };
        Workspace {
            workspace: "workspace:a".to_owned(),
            name: "Finance UI".to_owned(),
            glyph: "◆".to_owned(),
            color: "peach".to_owned(),
            panels: vec![
                panel("terminal:work", TERMINAL),
                panel("terminal:api", TERMINAL),
                panel("file:app", "mozaic:file"),
                panel("file:plan", "mozaic:file"),
            ],
            groups: vec![mozaic_workspace::Group {
                group: "group:1".to_owned(),
                name: "API".to_owned(),
                color: "teal".to_owned(),
                panels: vec!["terminal:api".to_owned(), "file:app".to_owned()],
            }],
            folders: Vec::new(),
        }
    }

    fn link(panel: &str, terminal: &str) -> Link {
        Link {
            panel: panel.to_owned(),
            terminal: terminal.to_owned(),
        }
    }

    #[test]
    fn a_selection_goes_to_its_own_terminal_then_the_linked_then_its_groups_then_the_last_asked_then_the_first()
     {
        let here = workspace();
        let asked = |panel: &str, links: &[Link], last: Option<&str>| {
            asked_terminal(panel, &here, links, last)
        };
        assert_eq!(
            asked("terminal:api", &[], Some("terminal:work")).as_deref(),
            Some("terminal:api")
        );
        let opened = [link("file:app", "terminal:work")];
        assert_eq!(
            asked("file:app", &opened, None).as_deref(),
            Some("terminal:work")
        );
        assert_eq!(
            asked("file:app", &[], Some("terminal:work")).as_deref(),
            Some("terminal:api")
        );
        assert_eq!(
            asked("file:plan", &[], Some("terminal:api")).as_deref(),
            Some("terminal:api")
        );
        assert_eq!(
            asked("file:plan", &[link("file:plan", "terminal:gone")], None).as_deref(),
            Some("terminal:work")
        );
        let empty = Workspace {
            panels: Vec::new(),
            ..workspace()
        };
        assert_eq!(asked_terminal("file:plan", &empty, &[], None), None);
    }

    #[test]
    fn what_is_in_no_panel_is_asked_on_its_workspace_and_goes_to_the_last_asked_terminal_there() {
        let found = |panel: &str| holding(vec![workspace()], panel).map(|each| each.workspace);
        assert_eq!(found("file:plan").as_deref(), Some("workspace:a"));
        assert_eq!(found("workspace:a").as_deref(), Some("workspace:a"));
        assert_eq!(found("workspace:b"), None);
        assert_eq!(
            asked_terminal("workspace:a", &workspace(), &[], Some("terminal:api")).as_deref(),
            Some("terminal:api")
        );
    }

    fn offered(provider: &str) -> Provider {
        Provider {
            provider: provider.to_owned(),
            name: provider.to_uppercase(),
            program: "node".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            agent_version: "1".to_owned(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        }
    }

    #[test]
    fn a_prompt_is_refused_only_when_the_wanted_provider_says_its_unavailable() {
        let status = |provider: &str, state: ProviderState, detail: Option<&str>| ProviderStatus {
            provider: provider.to_owned(),
            name: provider.to_uppercase(),
            state,
            detail: detail.map(ToOwned::to_owned),
        };
        let down = status(
            "claude",
            ProviderState::Unavailable,
            Some("claude isn't on your login shell's PATH"),
        );
        assert_eq!(
            unavailable("", std::slice::from_ref(&down)).as_deref(),
            Some("CLAUDE isn't available: claude isn't on your login shell's PATH")
        );
        let coming = status("codex", ProviderState::Preparing, None);
        assert_eq!(unavailable("", &[down.clone(), coming.clone()]), None);
        assert!(unavailable("claude", &[down.clone(), coming]).is_some());
        assert_eq!(unavailable("claude", &[]), None);
        let silent = ProviderStatus {
            detail: None,
            ..down
        };
        assert_eq!(
            unavailable("claude", &[silent]).as_deref(),
            Some("CLAUDE isn't available: it didn't say why")
        );
    }

    #[test]
    fn the_provider_choices_say_how_each_is_and_automatic_names_the_latest() {
        let status = |provider: &str, state: ProviderState, detail: Option<&str>| ProviderStatus {
            provider: provider.to_owned(),
            name: provider.to_uppercase(),
            state,
            detail: detail.map(ToOwned::to_owned),
        };
        let statuses = [
            status(
                "claude",
                ProviderState::Unavailable,
                Some("claude isn't signed in"),
            ),
            status("codex", ProviderState::Ready, None),
        ];
        let offered = [offered("codex"), offered("gemini")];
        let labels = |current: Option<&Provider>| {
            provider_choices(current, &offered, &statuses)
                .into_iter()
                .map(|choice| format!("{}={}", choice.value, choice.label))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(Some(&offered[0])),
            [
                "=Automatic: CODEX · ready",
                "claude=CLAUDE · unavailable: claude isn't signed in",
                "codex=CODEX · ready",
                "gemini=GEMINI",
            ]
        );
        assert_eq!(
            labels(None)[0],
            "=Automatic: CLAUDE · unavailable: claude isn't signed in"
        );
        assert!(provider_choices(None, &offered, &[]).is_empty());
    }

    #[test]
    fn each_provider_pick_chooses_it_and_all_but_the_one_in_use_start_a_new_conversation() {
        let choices = vec![
            ChoiceOption {
                value: String::new(),
                label: "Automatic: CLAUDE · ready".to_owned(),
            },
            ChoiceOption {
                value: "claude".to_owned(),
                label: "CLAUDE · ready".to_owned(),
            },
            ChoiceOption {
                value: "codex".to_owned(),
                label: "CODEX · getting ready".to_owned(),
            },
        ];
        let picks = provider_picks("claude", choices);
        let seen: Vec<(&str, bool, Option<&str>)> = picks
            .iter()
            .map(|pick| {
                (
                    pick.label.as_str(),
                    pick.current,
                    pick.description.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (
                    "Automatic: CLAUDE · ready",
                    false,
                    Some("Starts a new conversation")
                ),
                ("CLAUDE · ready", true, None),
                (
                    "CODEX · getting ready",
                    false,
                    Some("Starts a new conversation")
                ),
            ]
        );
        let Does::Request(sent) = &picks[2].does else {
            panic!("chooses it, got {:?}", picks[2].does)
        };
        assert_eq!(
            (sent.request.as_str(), sent.payload.as_str()),
            ("choose-provider", r#"{"provider":"codex"}"#)
        );
        let Does::Request(automatic) = &picks[0].does else {
            panic!("goes back to the default")
        };
        assert_eq!(automatic.payload, r#"{"provider":""}"#);
    }

    #[test]
    fn a_terminal_is_named_by_its_folder_and_home_by_a_tilde() {
        assert_eq!(folder_name("/Users/a/web", "/Users/a"), "web");
        assert_eq!(folder_name("/Users/a", "/Users/a"), "~");
        assert_eq!(folder_name("/", ""), "/");
    }

    #[test]
    fn a_selection_becomes_an_excerpt_keyed_by_where_it_is_and_what_it_says() {
        let lines = Selection {
            panel: "file:app".to_owned(),
            path: Some("/repo/app.rs".to_owned()),
            first_line: Some(3),
            last_line: Some(5),
            text: "fn load()".to_owned(),
            url: None,
            title: None,
            entry: None,
            about: None,
            key: None,
            picture: None,
        };
        let text = ContentRef {
            hash: "abc".to_owned(),
            bytes: U64(9),
        };
        let excerpt = selected(&lines, None, Some(text));
        assert_eq!(attached_key(&excerpt), "/repo/app.rs:Some(3):Some(5):abc");
        let loose = Selection {
            path: None,
            first_line: None,
            last_line: None,
            ..lines
        };
        let read = |_: &ContentRef| Ok("hello".to_owned());
        assert_eq!(
            with_excerpts(
                "why?",
                &[selected(&loose, None, excerpt.text.clone())],
                read
            ),
            "why?\n\nFrom the text I selected:\n```\nhello\n```"
        );
        let page = selected(
            &loose,
            Some("Docs (http://localhost/docs)".to_owned()),
            None,
        );
        assert_eq!(page.path, "");
        assert_eq!(
            attached_key(&page),
            "Docs (http://localhost/docs):None:None:"
        );
        assert_eq!(
            with_excerpts("why?", &[page], read),
            "why?\n\nI'm looking at Docs (http://localhost/docs)."
        );
    }

    fn right_clicked(about: &str) -> Selection {
        Selection {
            panel: "terminal:1".to_owned(),
            path: None,
            first_line: None,
            last_line: None,
            text: String::new(),
            url: None,
            title: Some("npm test".to_owned()),
            entry: Some("17".to_owned()),
            about: Some(about.to_owned()),
            key: None,
            picture: None,
        }
    }

    #[test]
    fn what_you_right_clicked_is_a_command_one_of_claudes_replies_or_named_where_it_is() {
        assert!(matches!(
            pointed_at(&right_clicked(TERMINAL)),
            Pointed::Command(U64(17))
        ));
        assert!(matches!(
            pointed_at(&right_clicked(crate::mozaic_agent::PACKAGE)),
            Pointed::Reply(17)
        ));
        assert!(matches!(
            pointed_at(&right_clicked("me:notes")),
            Pointed::Here(Some(source)) if source == "“npm test”"
        ));
        let page = Selection {
            url: Some("http://localhost:4201/docs".to_owned()),
            title: Some("Docs".to_owned()),
            entry: None,
            ..right_clicked("mozaic:web")
        };
        assert!(matches!(
            pointed_at(&page),
            Pointed::Here(Some(source)) if source == "Docs (http://localhost:4201/docs)"
        ));
        let file = Selection {
            path: Some("/repo/app.rs".to_owned()),
            title: None,
            entry: None,
            ..right_clicked("mozaic:file")
        };
        assert!(matches!(pointed_at(&file), Pointed::Here(None)));
    }

    #[test]
    fn a_label_you_right_clicked_is_quoted_as_send_feedback_quotes_it_or_is_nothing() {
        let inbox = Selection {
            panel: "workspace:a".to_owned(),
            path: None,
            first_line: None,
            last_line: None,
            text: String::new(),
            url: None,
            title: Some("Inbox".to_owned()),
            entry: None,
            about: Some("mozaic:attention".to_owned()),
            key: None,
            picture: None,
        };
        let Pointed::Clicked(source) = pointed_at(&inbox) else {
            panic!("a label is what was clicked");
        };
        assert_eq!(source, "“Inbox”");
        let excerpt = selected(&inbox, Some(source.clone()), None);
        assert_eq!(excerpt_label(&excerpt), "“Inbox”");
        let read = |_: &ContentRef| Ok(String::new());
        assert_eq!(
            with_excerpts("what's waiting?", &[excerpt], read),
            "what's waiting?\n\nI'm looking at “Inbox”."
        );
        assert_eq!(looking_at(&source), "I'm looking at “Inbox”.");
        assert_eq!(mozaic_quote::quoted(&inbox), Some(looking_at(&source)));
        let unlabelled = Selection {
            title: None,
            ..inbox.clone()
        };
        assert!(matches!(pointed_at(&unlabelled), Pointed::Nothing));
        let selected_there = Selection {
            text: "Approve the plan?".to_owned(),
            ..inbox
        };
        assert!(matches!(pointed_at(&selected_there), Pointed::Here(None)));
    }

    #[test]
    fn copy_as_context_says_where_it_is_from_then_its_text_or_only_where_it_is() {
        let lines = Selection {
            path: Some("/repo/app.rs".to_owned()),
            first_line: Some(3),
            last_line: Some(5),
            title: None,
            entry: None,
            ..right_clicked("mozaic:file")
        };
        assert_eq!(
            copied(&selected(&lines, None, None), "fn load()"),
            "From `/repo/app.rs`, lines 3–5:\n```\nfn load()\n```"
        );
        let file = Selection {
            first_line: None,
            last_line: None,
            ..lines
        };
        assert_eq!(copied(&selected(&file, None, None), ""), "/repo/app.rs");
        let docs = || Some("Docs (http://localhost:4201/docs)".to_owned());
        assert_eq!(
            copied(&selected(&file, docs(), None), "Sign in"),
            "From Docs (http://localhost:4201/docs):\n```\nSign in\n```"
        );
        assert_eq!(
            copied(&selected(&file, docs(), None), ""),
            "Docs (http://localhost:4201/docs)"
        );
        let ran = Some(mozaic_quote::command("npm test", "/repo", Some(1)));
        assert_eq!(
            copied(&selected(&right_clicked(TERMINAL), ran, None), "nope"),
            "From `npm test` in /repo (exit 1):\n```\nnope\n```"
        );
    }

    #[test]
    fn claudes_reply_is_each_text_it_wrote_trimmed_leaving_out_blank_ones() {
        let texts = ["It fails because:", "  ", "the path is wrong.\n"].map(ToOwned::to_owned);
        assert_eq!(
            reply_text(&texts),
            "It fails because:\n\nthe path is wrong."
        );
        assert_eq!(
            reply_source("Claude", "why does it fail?\nsee the log"),
            "Claude's reply to “why does it fail?”"
        );
    }

    #[test]
    fn a_tool_input_reads_as_its_command_or_as_json() {
        let input = |value: Value| tool_text(&value, ToolPart::Input);
        assert_eq!(
            input(json!({"command": "npm test", "description": "Run"})),
            "npm test"
        );
        assert_eq!(
            input(json!({"file_path": "/a"})),
            "{\n  \"file_path\": \"/a\"\n}"
        );
    }

    #[test]
    fn a_tool_output_reads_from_its_raw_output_then_its_text_content() {
        let output = |value: Value| tool_text(&value, ToolPart::Output);
        assert_eq!(
            output(json!({"rawOutput": "ok\n", "content": [], "meta": []})),
            "ok\n"
        );
        assert_eq!(
            output(json!({
                "rawOutput": null,
                "content": [{"type": "content", "content": {"type": "text", "text": "hello"}}, {"type": "diff"}],
                "meta": [],
            })),
            "hello"
        );
        assert_eq!(
            output(json!({"rawOutput": {"exitCode": 1}, "content": [], "meta": []})),
            "{\n  \"exitCode\": 1\n}"
        );
        assert_eq!(output(json!({"content": [], "meta": []})), "");
    }

    #[test]
    fn a_command_output_reads_from_the_terminal_output_the_agent_streamed() {
        let streamed = json!({
            "content": [{"type": "terminal", "terminalId": "toolu_1"}],
            "rawOutput": "summary",
            "meta": [
                {"terminal_info": {"terminal_id": "toolu_1"}},
                {"terminal_output": {"terminal_id": "toolu_1", "data": "line 1\n"}},
                {"terminal_output": {"terminal_id": "toolu_1", "data": "line 2\n"}},
                {"terminal_exit": {"terminal_id": "toolu_1", "exit_code": 0}},
            ],
        });
        assert_eq!(tool_text(&streamed, ToolPart::Output), "line 1\nline 2\n");
    }

    #[test]
    fn session_options_are_offered_once_each_by_id_in_the_order_first_seen() {
        let option = |id: &str, name: &str| ConfigOption {
            id: id.to_owned(),
            name: name.to_owned(),
            description: None,
            category: None,
            value: ConfigValue::Boolean { value: false },
        };
        let offered = offered_options([
            option("mode", "Mode"),
            option("effort", "Effort"),
            option("mode", "Mode, again"),
        ]);
        let pairs: Vec<(&str, &str)> = offered
            .iter()
            .map(|choice| (choice.value.as_str(), choice.label.as_str()))
            .collect();
        assert_eq!(pairs, [("mode", "Mode"), ("effort", "Effort")]);
    }

    #[test]
    fn the_latest_distinct_prompts_come_newest_first_each_asked_again_in_the_folder() {
        let prompts = [
            "  ",
            "fix the build",
            "why is it slow?\nsee the log",
            "fix the build",
        ];
        let entries = again(prompts, "/Users/me/app");
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["fix the build", "why is it slow?"]);
        let Does::Request(sent) = &entries[1].does else {
            panic!("asks again with a request")
        };
        assert_eq!(sent.request, "prompt");
        let payload: serde_json::Value = serde_json::from_str(&sent.payload).unwrap();
        assert_eq!(payload["text"], "why is it slow?\nsee the log");
        assert_eq!(payload["cwd"], "/Users/me/app");
    }

    #[test]
    fn quiet_tools_go_where_the_provider_says_and_none_means_no_meta() {
        let path: Vec<String> = ["claudeCode", "options", "allowedTools"]
            .map(ToOwned::to_owned)
            .to_vec();
        assert_eq!(
            allowing(&["mcp__mozaic".to_owned()], &path).map(Value::Object),
            Some(json!({"claudeCode": {"options": {"allowedTools": ["mcp__mozaic"]}}}))
        );
        assert_eq!(allowing(&[], &path), None);
        assert_eq!(allowing(&["mcp__mozaic".to_owned()], &[]), None);
        let meta = json!({"claudeCode": {"toolResponse": {"filePath": "/a"}}});
        let response = ["claudeCode", "toolResponse"].map(ToOwned::to_owned);
        assert_eq!(meta_at(&meta, &response)["filePath"], "/a");
        assert!(meta_at(&meta, &["gone".to_owned()]).is_null());
    }

    #[test]
    fn every_session_asks_the_adapter_not_to_write_prompt_suggestions() {
        let path: Vec<String> = ["claudeCode", "options", "allowedTools"]
            .map(ToOwned::to_owned)
            .to_vec();
        assert_eq!(
            Value::Object(session_meta(None)),
            json!({"claudeCode": {"options": {"promptSuggestions": false}}})
        );
        assert_eq!(
            Value::Object(session_meta(allowing(&["mcp__mozaic".to_owned()], &path))),
            json!({"claudeCode": {"options": {
                "promptSuggestions": false,
                "allowedTools": ["mcp__mozaic"],
            }}})
        );
    }

    #[test]
    fn a_long_turn_is_announced_as_a_run_named_by_its_prompt() {
        let finished = turn_done(
            "terminal:a",
            "Claude",
            4,
            "refactor the parser\nand add tests",
            U64(95_000),
        );
        assert_eq!(finished.key, "terminal:a/turn/4");
        assert_eq!(finished.what, "Claude on “refactor the parser”");
        assert_eq!(finished.outcome, Outcome::Finished);
        assert_eq!(finished.panel.as_deref(), Some("terminal:a"));
        let long = turn_done("terminal:a", "Codex", 5, &"x".repeat(80), U64(31_000));
        assert_eq!(long.what, format!("Codex on “{}…”", "x".repeat(60)));
    }

    #[test]
    fn an_ask_becomes_a_signal_whose_buttons_answer_it() {
        let asked = Ask {
            ask: "3-1".into(),
            tool: "tool-1".into(),
            title: "Run npm test".into(),
            options: vec![
                AskOption {
                    id: "allow".into(),
                    name: "Allow once".into(),
                    kind: "allow_once".into(),
                },
                AskOption {
                    id: "reject".into(),
                    name: "Reject".into(),
                    kind: "reject_once".into(),
                },
            ],
        };
        let raise = approval("terminal:a", "Claude", &asked);
        assert_eq!(raise.key, "terminal:a/3-1");
        assert_eq!(raise.title, "Claude needs your approval: Run npm test");
        assert_eq!(raise.panel.as_deref(), Some("terminal:a"));
        let buttons: Vec<(&str, &str, Value)> = raise
            .actions
            .iter()
            .map(|action| {
                (
                    action.label.as_str(),
                    action.request.as_str(),
                    serde_json::from_str(&action.payload).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            buttons,
            [
                (
                    "Allow once",
                    "mozaic:agent/answer-ask",
                    json!({"ask": "3-1", "chosen": "allow"})
                ),
                (
                    "Reject",
                    "mozaic:agent/answer-ask",
                    json!({"ask": "3-1", "chosen": "reject"})
                ),
            ]
        );
    }

    #[test]
    fn an_agents_options_read_as_selects_and_booleans_with_groups_kept() {
        let offered = json!([
            {"id": "model", "name": "Model", "category": "model", "type": "select",
             "currentValue": "opus",
             "options": [{"value": "opus", "name": "Opus 5.5", "description": "Everyday"}]},
            {"id": "voice", "name": "Voice", "type": "select", "currentValue": "plain",
             "options": [{"group": "calm", "name": "Calm",
                          "options": [{"value": "plain", "name": "Plain"}]}]},
            {"id": "fast", "name": "Fast mode", "type": "boolean", "currentValue": false},
            {"id": "dial", "name": "Dial", "type": "slider", "currentValue": 3},
        ]);
        let options = config_options(&offered);
        assert_eq!(
            serde_json::to_value(&options).unwrap(),
            json!([
                {"id": "model", "name": "Model", "description": null, "category": "model",
                 "value": {"_tag": "select", "current": "opus", "choices": [
                     {"value": "opus", "name": "Opus 5.5", "description": "Everyday", "group": null}]}},
                {"id": "voice", "name": "Voice", "description": null, "category": null,
                 "value": {"_tag": "select", "current": "plain", "choices": [
                     {"value": "plain", "name": "Plain", "description": null, "group": "Calm"}]}},
                {"id": "fast", "name": "Fast mode", "description": null, "category": null,
                 "value": {"_tag": "boolean", "value": false}},
            ])
        );
        assert_eq!(
            setting("fast", &ConfigSet::Boolean { value: true }),
            json!({"configId": "fast", "type": "boolean", "value": true})
        );
        assert_eq!(
            setting(
                "model",
                &ConfigSet::Choice {
                    value: "haiku".into()
                }
            ),
            json!({"configId": "model", "value": "haiku"})
        );
    }

    #[test]
    fn an_exact_patch_is_taken_as_sent_and_counted_inside_its_hunks() {
        let patch = "diff --git a/src/app.rs b/src/app.rs\n--- a/src/app.rs\n+++ b/src/app.rs\n@@ -40,3 +40,4 @@ impl App {\n     pub fn new() -> Self {\n---- a removed line that looks like a header\n+    let path = Path::new(\"app.toml\");\n+    let cfg = load(path);\n";
        let content = json!([
            {"type": "content", "content": {"type": "text", "text": "ok"}},
            {"type": "diff", "path": "/repo/src/app.rs", "oldText": null, "newText": "",
             "_meta": {"jetbrains": {"air": {"version": 1, "diffPatch": {
                 "version": 1, "format": "git_patch", "text": patch}}}}},
        ]);
        assert_eq!(
            changes(&content),
            [Change {
                path: "/repo/src/app.rs".into(),
                patch: patch.into(),
                added: 2,
                removed: 1,
                exact: true,
            }]
        );
    }

    #[test]
    fn a_standard_diff_becomes_a_patch_marked_exact_only_for_a_new_file() {
        let edited = changes(&json!([{"type": "diff", "path": "a.rs",
            "oldText": "let x = 1;\nlet y = 2;\n", "newText": "let x = 1;\nlet y = 3;\n"}]));
        assert_eq!(
            (edited[0].added, edited[0].removed, edited[0].exact),
            (1, 1, false)
        );
        assert!(
            edited[0].patch.contains("-let y = 2;\n+let y = 3;"),
            "{}",
            edited[0].patch
        );
        let created = changes(&json!([{"type": "diff", "path": "new.rs",
            "oldText": null, "newText": "fn main() {}\n"}]));
        assert_eq!(
            (created[0].added, created[0].removed, created[0].exact),
            (1, 0, true)
        );
        let unchanged = changes(&json!([{"type": "diff", "path": "same.rs",
            "oldText": "a\n", "newText": "a\n"}]));
        assert!(unchanged.is_empty());
    }

    fn file(text: &'static str) -> impl Fn(&str) -> Option<String> {
        move |path: &str| (path == "/repo/app.rs").then(|| text.to_owned())
    }

    #[test]
    fn an_edit_is_previewed_against_the_file_with_real_line_numbers() {
        let before = "fn main() {\n    let x = 1;\n    let y = 1;\n}\n";
        let edit = json!({"file_path": "/repo/app.rs", "old_string": "= 1", "new_string": "= 2"});
        let once = previewed(&edit, file(before)).unwrap();
        assert!(once.exact);
        assert_eq!((once.added, once.removed), (1, 1));
        assert!(once.patch.contains("@@ -1,4 +1,4 @@"), "{}", once.patch);
        assert!(
            once.patch.contains("-    let x = 1;\n+    let x = 2;\n"),
            "{}",
            once.patch
        );
        let mut all = edit.clone();
        all["replace_all"] = json!(true);
        assert_eq!(previewed(&all, file(before)).unwrap().added, 2);
        let missing = json!({"file_path": "/repo/app.rs", "old_string": "nope", "new_string": "x"});
        assert_eq!(previewed(&missing, file(before)), None);
        let elsewhere =
            json!({"file_path": "/repo/other.rs", "old_string": "= 1", "new_string": "= 2"});
        assert_eq!(previewed(&elsewhere, file(before)), None);
    }

    #[test]
    fn a_write_is_previewed_over_the_file_or_as_a_new_one() {
        let over = json!({"file_path": "/repo/app.rs", "content": "fn main() {}\n"});
        let replaced = previewed(&over, file("fn old() {}\n")).unwrap();
        assert_eq!((replaced.added, replaced.removed), (1, 1));
        let new = json!({"file_path": "/repo/new.rs", "file_text": "a\nb\n"});
        let created = previewed(&new, file("")).unwrap();
        assert_eq!(
            (created.added, created.removed, created.exact),
            (2, 0, true)
        );
    }

    #[test]
    fn a_finished_edit_takes_claudes_own_patch() {
        let response = json!({
            "filePath": "/repo/app.rs",
            "structuredPatch": [{"oldStart": 40, "oldLines": 2, "newStart": 40, "newLines": 3,
                "lines": ["     pub fn new() -> Self {", "-        let cfg = load();", "+        let path = here();", "+        let cfg = load(path);"]}],
        });
        let done = patched(&response).unwrap();
        assert_eq!(
            done.patch,
            "--- a//repo/app.rs\n+++ b//repo/app.rs\n@@ -40,2 +40,3 @@\n     pub fn new() -> Self {\n-        let cfg = load();\n+        let path = here();\n+        let cfg = load(path);\n"
        );
        assert_eq!((done.added, done.removed, done.exact), (2, 1, true));
        let created = patched(&json!({"filePath": "/repo/new.rs", "type": "create",
            "content": "x\n", "structuredPatch": []}))
        .unwrap();
        assert_eq!((created.added, created.removed), (1, 0));
        assert_eq!(patched(&json!({"filePath": "/repo/app.rs"})), None);
    }

    #[test]
    fn usage_reads_the_context_and_any_cost() {
        let read = |update: Value| serde_json::to_value(usage(&update)).unwrap();
        assert_eq!(
            read(json!({"sessionUpdate": "usage_update", "used": 15, "size": 1_000_000})),
            json!({"used": "15", "size": "1000000", "cost": null})
        );
        assert_eq!(
            read(
                json!({"used": 15, "size": 1_000_000, "cost": {"amount": 0.5, "currency": "USD"}})
            ),
            json!({"used": "15", "size": "1000000", "cost": {"amount": 0.5, "currency": "USD"}})
        );
        assert_eq!(read(json!({"used": "lots"})), Value::Null);
    }

    const RUN: &str = "mcp__mozaic-act__terminal_run";

    fn run_called(input: &Value) -> Value {
        json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "toolu_1",
            "rawInput": input,
            "_meta": {"claudeCode": {"toolName": RUN}},
        })
    }

    #[test]
    fn a_command_claude_runs_in_a_terminal_is_its_tool_and_input() {
        assert_eq!(
            ran_in_terminal(
                &run_called(&json!({"command": " scripts/build-wasm\n"})),
                RUN,
                "terminal:a"
            ),
            Some(("terminal:a".to_owned(), "scripts/build-wasm".to_owned()))
        );
        assert_eq!(
            ran_in_terminal(
                &run_called(&json!({"command": "make", "terminal": "terminal:b"})),
                RUN,
                "terminal:a"
            ),
            Some(("terminal:b".to_owned(), "make".to_owned()))
        );
        assert_eq!(
            ran_in_terminal(&run_called(&json!({})), RUN, "terminal:a"),
            None
        );
        let bash = json!({
            "rawInput": {"command": "make"},
            "_meta": {"claudeCode": {"toolName": "Bash"}},
        });
        assert_eq!(ran_in_terminal(&bash, RUN, "terminal:a"), None);
    }

    #[test]
    fn a_command_claude_ran_is_claimed_once_by_the_terminal_it_starts_in_within_a_minute() {
        let start = Instant::now();
        let run = |call: &str, command: &str, seen: Instant| Run {
            call: call.to_owned(),
            terminal: "terminal:b".to_owned(),
            command: command.to_owned(),
            turn: Some(3),
            seen,
            claimed: false,
        };
        let mut runs = Vec::new();
        remembered(&mut runs, run("toolu_1", "mak", start));
        remembered(&mut runs, run("toolu_1", "make", start));
        remembered(
            &mut runs,
            run("toolu_2", "make test", start + Duration::from_secs(30)),
        );
        assert_eq!(runs.len(), 2);
        assert!(claimed(&mut runs, "terminal:a", "make", start).is_none());
        assert_eq!(
            claimed(&mut runs, "terminal:b", "make ", start).map(|run| run.turn),
            Some(Some(3))
        );
        remembered(&mut runs, run("toolu_1", "make", start));
        assert!(claimed(&mut runs, "terminal:b", "make", start).is_none());
        let later = start + Duration::from_secs(95);
        assert!(claimed(&mut runs, "terminal:b", "make test", later).is_none());
        assert!(runs.is_empty());
    }

    #[test]
    fn a_prompt_sent_from_a_panel_says_whether_it_waits_for_the_turn() {
        assert_eq!(
            told(Prompted::Steered, "mozaic", "Claude"),
            "Sent to mozaic. Claude answers in that terminal."
        );
        assert_eq!(
            told(Prompted::Queued, "mozaic", "Claude"),
            "Queued for mozaic: Claude reads it when this turn ends."
        );
    }

    #[test]
    fn a_steer_names_what_it_showed_the_agent() {
        let excerpt = Excerpt {
            path: "/work/src/app.rs".to_owned(),
            first_line: Some(3),
            last_line: Some(5),
            text: None,
            source: None,
        };
        assert_eq!(steered_text("use pnpm", &[], &[]), "use pnpm");
        assert_eq!(
            steered_text("Make this return a Result", &[excerpt], &[]),
            "Make this return a Result · showed the agent: lines 3–5 of app.rs"
        );
    }

    #[test]
    fn a_steer_names_the_pictures_it_carried() {
        let picture = Picture {
            name: "Screenshot of Extensions".to_owned(),
            mime: "image/png".to_owned(),
            image: ContentRef {
                hash: "h".to_owned(),
                bytes: U64(1),
            },
        };
        assert_eq!(
            steered_text("what broke?", &[], &[picture]),
            "what broke? · showed the agent: a screenshot of Extensions"
        );
    }

    #[test]
    fn pictures_are_offered_only_when_the_adapter_takes_them() {
        assert!(takes_pictures(
            &json!({"agentCapabilities": {"promptCapabilities": {"image": true}}})
        ));
        assert!(!takes_pictures(
            &json!({"agentCapabilities": {"promptCapabilities": {"image": false}}})
        ));
        assert!(!takes_pictures(&json!({"agentCapabilities": {}})));
    }

    #[test]
    fn a_prompt_starts_a_turn_steers_a_running_one_or_waits() {
        assert_eq!(prompted(true, false, false), Prompted::Started);
        assert_eq!(prompted(true, true, true), Prompted::Steered);
        assert_eq!(prompted(true, true, false), Prompted::Queued);
        assert_eq!(prompted(false, false, true), Prompted::Queued);
    }

    fn attachment(exit_code: Option<i32>, cut: u32) -> Attachment {
        Attachment {
            command: "cargo test".into(),
            exit_code,
            lines: 3_412,
            cut,
            output: crate::mozaic_agent::ContentRef {
                hash: "abc".into(),
                bytes: mozaic_wit_json::U64(10),
            },
        }
    }

    #[test]
    fn a_piped_command_reaches_the_agent_after_the_question_in_a_fence_its_output_cant_close() {
        assert_eq!(
            with_attachment(
                "why?",
                &attachment(Some(101), 3_120),
                "/repo",
                Ok("```rust\nfn main() {}\n```".into())
            ),
            "why?\n\nI ran `cargo test` in /repo (exit 101). Its output, with 3120 lines cut:\n````\n```rust\nfn main() {}\n```\n````"
        );
        assert_eq!(
            with_attachment("", &attachment(None, 0), "/repo", Ok("ok".into())),
            "I ran `cargo test` in /repo (no exit code). Its output:\n```\nok\n```"
        );
        assert_eq!(
            with_attachment("why?", &attachment(Some(0), 0), "/repo", Ok(String::new())),
            "why?\n\nI ran `cargo test` in /repo (exit 0). It printed nothing."
        );
        assert_eq!(
            with_attachment(
                "why?",
                &attachment(Some(1), 0),
                "/repo",
                Err("content `abc` is gone".into())
            ),
            "why?\n\nI ran `cargo test` in /repo (exit 1). Its output couldn't be read: content `abc` is gone."
        );
    }

    fn excerpt(first: Option<u32>, last: Option<u32>, text: Option<&str>) -> Excerpt {
        Excerpt {
            path: "/repo/src/app.rs".into(),
            first_line: first,
            last_line: last,
            text: text.map(|hash| ContentRef {
                hash: hash.into(),
                bytes: mozaic_wit_json::U64(10),
            }),
            source: None,
        }
    }

    #[test]
    fn a_panel_tells_the_agent_where_it_is_looking_after_the_question() {
        let read = |content: &ContentRef| match content.hash.as_str() {
            "gone" => Err("content `gone` is gone".to_owned()),
            hash => Ok(hash.to_owned()),
        };
        assert_eq!(with_excerpts("why?", &[], read), "why?");
        assert_eq!(
            with_excerpts(
                "make this return a Result",
                &[
                    excerpt(Some(3), Some(5), Some("fn load() {\n```\n}")),
                    excerpt(Some(9), Some(9), Some("x")),
                ],
                read
            ),
            "make this return a Result\n\nFrom `/repo/src/app.rs`, lines 3–5:\n````\nfn load() {\n```\n}\n````\n\nFrom `/repo/src/app.rs`, line 9:\n```\nx\n```"
        );
        assert_eq!(
            with_excerpts("", &[excerpt(None, None, None)], read),
            "I'm looking at `/repo/src/app.rs`."
        );
        assert_eq!(
            with_excerpts("hm", &[excerpt(None, None, Some("gone"))], read),
            "hm\n\nI'm looking at `/repo/src/app.rs`, but its text couldn't be read: content `gone` is gone."
        );
    }

    #[test]
    fn a_note_tells_the_agent_only_when_the_shell_moved_unless_it_should_stay_put() {
        assert_eq!(context_note(WhenShellMoves::Note, "/repo", "/repo"), None);
        assert_eq!(
            context_note(WhenShellMoves::StayPut, "/repo", "/repo/app"),
            None
        );
        let note = context_note(WhenShellMoves::Note, "/repo", "/repo/app");
        assert_eq!(note.as_deref(), Some("The shell is now in /repo/app."));
        assert_eq!(
            with_note(note.as_deref(), "run the tests"),
            "The shell is now in /repo/app.\n\nrun the tests"
        );
        assert_eq!(with_note(None, "run the tests"), "run the tests");
    }

    #[test]
    fn a_new_session_starts_only_when_set_and_the_shell_moved_while_idle() {
        let moves = WhenShellMoves::NewSession;
        assert!(renews(moves, "/repo", "/repo/app", false));
        assert!(!renews(moves, "/repo", "/repo", false));
        assert!(!renews(moves, "/repo", "/repo/app", true));
        assert!(!renews(WhenShellMoves::Note, "/repo", "/repo/app", false));
    }

    #[test]
    fn the_start_mode_replaces_only_the_default_and_only_when_offered() {
        let offered = ["default".to_owned(), "auto".to_owned()];
        assert_eq!(
            start_mode(Some("auto"), "default", &offered).as_deref(),
            Some("auto")
        );
        assert_eq!(start_mode(Some("auto"), "plan", &offered), None);
        assert_eq!(start_mode(Some("auto"), "default", &offered[..1]), None);
        assert_eq!(start_mode(None, "default", &offered), None);
    }

    #[test]
    fn steering_is_what_the_agent_advertises() {
        assert!(steering(
            &json!({"_meta": {"steering": {"supported": true}}})
        ));
        assert!(!steering(&json!({"protocolVersion": 1})));
    }

    #[test]
    fn resuming_is_what_the_agent_advertises() {
        assert!(resumes(
            &json!({"agentCapabilities": {"sessionCapabilities": {"resume": {}}}})
        ));
        assert!(!resumes(
            &json!({"agentCapabilities": {"sessionCapabilities": {}}})
        ));
    }

    #[test]
    fn loading_and_closing_are_what_the_agent_advertises() {
        assert!(loads(&json!({"agentCapabilities": {"loadSession": true}})));
        assert!(!loads(
            &json!({"agentCapabilities": {"loadSession": false}})
        ));
        assert!(!loads(&json!({"agentCapabilities": {}})));
        assert!(closes(
            &json!({"agentCapabilities": {"sessionCapabilities": {"close": {}}}})
        ));
        assert!(!closes(
            &json!({"agentCapabilities": {"sessionCapabilities": {"resume": {}}}})
        ));
    }

    #[test]
    fn a_resumed_session_gets_back_the_mode_it_had_when_still_offered() {
        let offered = ["default".to_owned(), "plan".to_owned()];
        assert_eq!(
            resumed_mode(Some("plan"), Some("default"), &offered).as_deref(),
            Some("plan")
        );
        assert_eq!(resumed_mode(Some("plan"), Some("plan"), &offered), None);
        assert_eq!(resumed_mode(Some("auto"), Some("default"), &offered), None);
        assert_eq!(resumed_mode(None, Some("default"), &offered), None);
    }

    #[test]
    fn a_resumed_session_sets_back_the_options_that_changed_except_its_mode() {
        let options = |model: &str, fast: bool, mode: &str| {
            config_options(&json!([
                {"id": "model", "name": "Model", "type": "select", "currentValue": model,
                 "options": [{"value": "opus", "name": "Opus"}, {"value": "sonnet", "name": "Sonnet"}]},
                {"id": "fast", "name": "Fast", "type": "boolean", "currentValue": fast},
                {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": mode,
                 "options": [{"value": "default", "name": "Default"}, {"value": "plan", "name": "Plan"}]},
            ]))
        };
        assert_eq!(
            restored(
                &options("sonnet", true, "plan"),
                &options("opus", false, "default")
            ),
            [
                (
                    "model".to_owned(),
                    ConfigSet::Choice {
                        value: "sonnet".into()
                    }
                ),
                ("fast".to_owned(), ConfigSet::Boolean { value: true }),
            ]
        );
        assert!(
            restored(
                &options("opus", false, "plan"),
                &options("opus", false, "default")
            )
            .is_empty()
        );
        let unoffered = config_options(&json!([
            {"id": "model", "name": "Model", "type": "select", "currentValue": "haiku",
             "options": [{"value": "haiku", "name": "Haiku"}]},
        ]));
        assert!(restored(&unoffered, &options("opus", false, "default")).is_empty());
    }

    #[test]
    fn pending_text_says_when_a_flush_should_be_scheduled() {
        let mut pending = Pending::default();
        assert_eq!(pending.take(), None);
        assert!(pending.push("Let "));
        assert!(!pending.push("me look."));
        assert_eq!(pending.take().as_deref(), Some("Let me look."));
        assert!(!pending.push(""));
        assert!(pending.push("Next."));
    }

    #[test]
    fn a_tools_output_keeps_the_latest_content_and_every_meta() {
        let mut output = Output::default();
        assert!(output.is_empty());
        output.update(&json!({"status": "in_progress", "_meta": {"terminal_output": "a"}}));
        output
            .update(&json!({"content": [{"type": "content"}], "_meta": {"terminal_output": "b"}}));
        output.update(&json!({"status": "completed", "rawOutput": "done"}));
        assert_eq!(
            output.to_json(),
            json!({
                "content": [{"type": "content"}],
                "rawOutput": "done",
                "meta": [{"terminal_output": "a"}, {"terminal_output": "b"}],
            })
        );
    }

    #[test]
    fn updates_are_read_by_their_wire_names() {
        let chunk = json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hi"}});
        assert_eq!(text(&chunk), Some("hi"));
        assert_eq!(text(&json!({"content": {"type": "image"}})), None);
        assert_eq!(
            locations(&json!({"locations": [{"path": "/a.rs", "line": 3}, {"line": 4}]})),
            ["/a.rs"]
        );
        assert!(finished("failed") && !finished("in_progress"));
        assert_eq!(given(&json!({})), None);
        assert_eq!(given(&Value::Null), None);
        assert_eq!(
            given(&json!({"command": "ls"})),
            Some(&json!({"command": "ls"}))
        );
    }

    #[test]
    fn the_send_to_tool_is_titled_by_who_it_sent_to_and_never_by_its_name() {
        let call = |input: Value| {
            json!({"title": "mcp__mozaic-act__agent_send_to", "rawInput": input,
                   "_meta": {"claudeCode": {"toolName": "mcp__mozaic-act__agent_send_to"}}})
        };
        assert_eq!(
            sending_title(&call(json!({"to": "explorer", "text": "go"})), false),
            Some(Some("Send to Claude in explorer".to_owned()))
        );
        assert_eq!(
            sending_title(&call(json!({"to": "explorer"})), true),
            Some(Some("Sent to Claude in explorer".to_owned()))
        );
        assert_eq!(sending_title(&call(json!({})), true), Some(None));
        assert_eq!(
            sending_title(&json!({"title": "mcp__mozaic__git_branches"}), true),
            None
        );
    }

    #[test]
    fn a_mozaic_tool_is_titled_in_plain_words_from_its_name() {
        let servers = ["mozaic", "mozaic-act"];
        let called = |name: &str| json!({"title": name, "rawInput": {}, "_meta": {"claudeCode": {"toolName": name}}});
        assert_eq!(
            own_tool_title(&called("mcp__mozaic__terminal_command_output"), &servers).as_deref(),
            Some("Terminal command output")
        );
        assert_eq!(
            own_tool_title(&called("mcp__mozaic-act__file_open_at"), &servers).as_deref(),
            Some("File open at")
        );
        assert_eq!(
            own_tool_title(&json!({"title": "mcp__mozaic__git_branches"}), &servers).as_deref(),
            Some("Git branches")
        );
        assert_eq!(own_tool_title(&called("Bash"), &servers), None);
        assert_eq!(own_tool_title(&called("mcp__other__thing"), &servers), None);
    }

    #[test]
    fn a_tool_is_explained_by_its_own_description_or_by_its_input() {
        let cwd = "/repo";
        let explained = |raw: Value, kind: &str| explain(&raw, kind, "Bash: npm test", cwd);
        assert_eq!(
            explained(
                json!({"command": "npm test", "description": "Run the tests"}),
                "execute"
            ),
            "Run the tests"
        );
        assert_eq!(
            explained(json!({"file_path": "/repo/wit/blocks.wit"}), "read"),
            "Read wit/blocks.wit"
        );
        assert_eq!(
            explained(
                json!({"file_path": "/repo/docs/sizes.md", "content": "a\nb\nc"}),
                "edit"
            ),
            "Write docs/sizes.md (3 lines)"
        );
        assert_eq!(
            explained(json!({"file_path": "/elsewhere/a.rs"}), "edit"),
            "Edit /elsewhere/a.rs"
        );
        assert_eq!(
            explained(
                json!({"pattern": "renderAgentBody", "path": "/repo/app"}),
                "search"
            ),
            "Search for “renderAgentBody” in app"
        );
        assert_eq!(
            explained(json!({"url": "https://x.y"}), "fetch"),
            "Fetch https://x.y"
        );
        assert_eq!(
            explained(json!({"todos": []}), "other"),
            "Update the to-do list"
        );
        assert_eq!(
            explained(json!({"command": "npm test"}), "execute"),
            "Bash: npm test"
        );
        let long = "x".repeat(70);
        assert_eq!(
            explained(json!({"query": long}), "fetch"),
            format!("Search the web for “{}…”", "x".repeat(60))
        );
    }

    fn questions_asked() -> Value {
        json!({
            "mode": "form",
            "sessionId": "s-1",
            "toolCallId": "toolu_ask",
            "message": "Please answer the following questions.",
            "requestedSchema": {
                "type": "object",
                "properties": {
                    "question_0": {
                        "type": "string",
                        "title": "Database",
                        "description": "Which database?",
                        "oneOf": [
                            {"const": "Postgres", "title": "Postgres", "description": "Relational"},
                            {"const": "SQLite", "title": "SQLite"},
                        ],
                    },
                    "question_0_custom": {"type": "string", "title": "Other"},
                    "question_1": {
                        "type": "array",
                        "description": "Which checks should run?",
                        "items": {"anyOf": [
                            {"const": "Lint", "title": "Lint"},
                            {"const": "Tests", "title": "Tests"},
                        ]},
                    },
                    "question_1_custom": {"type": "string", "title": "Other"},
                },
            },
        })
    }

    #[test]
    fn claudes_questions_form_becomes_one_question_each_keyed_by_its_ask() {
        let fields = asked_questions(&questions_asked(), "3-1").unwrap();
        let read: Vec<(&str, &str, &str, &str, bool)> = fields
            .iter()
            .map(|field| {
                let question = &field.question;
                (
                    field.name.as_str(),
                    question.question.as_str(),
                    question.header.as_str(),
                    question.text.as_str(),
                    question.many,
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("question_0", "3-1-0", "Database", "Which database?", false),
                ("question_1", "3-1-1", "", "Which checks should run?", true),
            ]
        );
        let labels: Vec<Vec<&str>> = fields
            .iter()
            .map(|field| {
                field
                    .question
                    .options
                    .iter()
                    .map(|option| option.label.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(labels, [["Postgres", "SQLite"], ["Lint", "Tests"]]);
        assert_eq!(fields[0].question.tool, "toolu_ask");
        assert_eq!(
            fields[0].question.options[0].description.as_deref(),
            Some("Relational")
        );
        let mut one = questions_asked();
        let properties = one["requestedSchema"]["properties"]
            .as_object_mut()
            .unwrap();
        properties.retain(|name, _| name.starts_with("question_0"));
        properties["question_0"]
            .as_object_mut()
            .unwrap()
            .remove("description");
        one["message"] = json!("Which database should we use?");
        let alone = asked_questions(&one, "3-2").unwrap();
        assert_eq!(alone[0].question.text, "Which database should we use?");
    }

    #[test]
    fn other_forms_are_not_claudes_questions() {
        let refusal = json!({
            "mode": "form",
            "sessionId": "s-1",
            "message": "Opus declined this request. Retry with Sonnet?",
            "requestedSchema": {"type": "object", "properties": {"choice": {
                "type": "string",
                "oneOf": [{"const": "retry_fallback", "title": "Retry with Sonnet"}],
            }}},
        });
        assert!(asked_questions(&refusal, "1-1").is_none());
        let mut mcp = questions_asked();
        mcp["requestedSchema"]["properties"]["token"] = json!({"type": "string"});
        assert!(asked_questions(&mcp, "1-1").is_none());
        let mut untied = questions_asked();
        untied.as_object_mut().unwrap().remove("toolCallId");
        assert!(asked_questions(&untied, "1-1").is_none());
        let mut url = questions_asked();
        url["mode"] = json!("url");
        assert!(asked_questions(&url, "1-1").is_none());
    }

    #[test]
    fn an_answer_picks_its_own_options_once_unless_many_or_skips() {
        let fields = asked_questions(&questions_asked(), "3-1").unwrap();
        let (one, many) = (&fields[0].question, &fields[1].question);
        let labels = |labels: &[&str]| labels.iter().map(|label| (*label).to_owned()).collect();
        assert_eq!(
            replied(one, labels(&["SQLite"]), "  ", false),
            Ok(QuestionAnswer::Answered(QuestionReply {
                picked: labels(&["SQLite"]),
                other: None,
            }))
        );
        assert_eq!(
            replied(one, Vec::new(), " MySQL ", false),
            Ok(QuestionAnswer::Answered(QuestionReply {
                picked: Vec::new(),
                other: Some("MySQL".to_owned()),
            }))
        );
        assert_eq!(
            replied(one, labels(&["Postgres", "SQLite"]), "", false),
            Err("Pick only one option".to_owned())
        );
        assert!(replied(many, labels(&["Lint", "Tests"]), "", false).is_ok());
        assert_eq!(
            replied(one, labels(&["Oracle"]), "", false),
            Err("“Oracle” isn't one of its options".to_owned())
        );
        assert_eq!(
            replied(one, Vec::new(), "", false),
            Err("Pick an option or write your own answer, or skip it".to_owned())
        );
        assert_eq!(
            replied(one, labels(&["Oracle"]), "", true),
            Ok(QuestionAnswer::Skipped)
        );
    }

    #[test]
    fn answers_go_back_as_one_form_by_field_leaving_skipped_ones_out() {
        let fields = asked_questions(&questions_asked(), "3-1").unwrap();
        let single = QuestionAnswer::Answered(QuestionReply {
            picked: vec!["Postgres".to_owned()],
            other: Some("with pgvector".to_owned()),
        });
        let several = QuestionAnswer::Answered(QuestionReply {
            picked: vec!["Lint".to_owned(), "Tests".to_owned()],
            other: None,
        });
        assert_eq!(
            Value::Object(accepted([(&fields[0], &single), (&fields[1], &several)])),
            json!({
                "question_0": "Postgres",
                "question_0_custom": "with pgvector",
                "question_1": ["Lint", "Tests"],
            })
        );
        assert_eq!(
            Value::Object(accepted([
                (&fields[0], &QuestionAnswer::Skipped),
                (&fields[1], &several)
            ])),
            json!({"question_1": ["Lint", "Tests"]})
        );
    }

    #[test]
    fn a_changed_answer_tells_claude_what_it_was_by_the_questions_header_or_its_text() {
        let fields = asked_questions(&questions_asked(), "3-1").unwrap();
        let reply = |picked: &[&str], other: Option<&str>| QuestionReply {
            picked: picked.iter().map(|&pick| pick.to_owned()).collect(),
            other: other.map(ToOwned::to_owned),
        };
        let was = QuestionAnswer::Answered(reply(&["Postgres"], None));
        assert_eq!(
            changed_note(
                &fields[0].question,
                &was,
                &reply(&["SQLite"], Some("in one file"))
            ),
            "I changed my answer to “Database”: SQLite, “in one file” instead of Postgres"
        );
        assert_eq!(
            changed_note(
                &fields[1].question,
                &QuestionAnswer::Skipped,
                &reply(&["Lint"], None)
            ),
            "I changed my answer to “Which checks should run?”: Lint instead of skipping it"
        );
        assert_eq!(
            changed_note(
                &fields[0].question,
                &QuestionAnswer::Cancelled,
                &reply(&[], Some("Neither"))
            ),
            "I answered “Database” after all: “Neither”"
        );
    }

    #[test]
    fn a_question_becomes_a_signal_titled_by_it_with_a_button_for_each_option() {
        let fields = asked_questions(&questions_asked(), "3-1").unwrap();
        let raise = question_signal("terminal:a", &fields[0].question);
        assert_eq!(raise.key, "terminal:a/3-1-0");
        assert_eq!(raise.title, "Which database?");
        assert_eq!(raise.severity, Severity::Warn);
        assert_eq!(raise.panel.as_deref(), Some("terminal:a"));
        let buttons: Vec<(&str, &str, &str, Value)> = raise
            .actions
            .iter()
            .map(|action| {
                (
                    action.label.as_str(),
                    action.strm.as_str(),
                    action.request.as_str(),
                    serde_json::from_str(&action.payload).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            buttons,
            [
                (
                    "Postgres",
                    "terminal:a",
                    "mozaic:agent/answer-question",
                    json!({"question": "3-1-0", "picked": ["Postgres"], "other": "", "skip": false})
                ),
                (
                    "SQLite",
                    "terminal:a",
                    "mozaic:agent/answer-question",
                    json!({"question": "3-1-0", "picked": ["SQLite"], "other": "", "skip": false})
                ),
            ]
        );
        let several = question_signal("terminal:a", &fields[1].question);
        assert_eq!(several.title, "Which checks should run?");
        assert!(several.actions.is_empty());
    }

    #[test]
    fn a_plan_or_a_todo_list_reads_as_steps_with_their_status() {
        let list = json!([
            {"content": "Read it", "status": "completed", "priority": "high"},
            {"content": "Run the tests", "status": "in_progress", "activeForm": "Running the tests"},
            {"content": "Fix it", "status": "pending"},
            {"content": "", "status": "pending"},
            {"content": "Odd", "status": "later"}
        ]);
        let found = plan_entries(&list).unwrap();
        let said: Vec<(&str, PlanStatus)> = found
            .iter()
            .map(|step| (step.content.as_str(), step.status))
            .collect();
        assert_eq!(
            said,
            [
                ("Read it", PlanStatus::Completed),
                ("Run the tests", PlanStatus::InProgress),
                ("Fix it", PlanStatus::Pending),
                ("Odd", PlanStatus::Pending)
            ]
        );
        assert_eq!(plan_entries(&json!([])), Some(Vec::new()));
        assert_eq!(plan_entries(&json!(null)), None);
    }

    #[test]
    fn thinking_is_logged_at_most_every_ten_seconds() {
        let start = Instant::now();
        let mut murmur = Murmur::default();
        assert!(murmur.due(start));
        assert!(!murmur.due(start + Duration::from_secs(9)));
        assert!(murmur.due(start + Duration::from_secs(10)));
        assert!(!murmur.due(start + Duration::from_secs(11)));
    }
}
