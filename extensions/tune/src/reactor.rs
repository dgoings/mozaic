use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt;
use futures::future::{Either, select};
use mozaic_agent::{
    AnswerChanged, CarryOnSent, PermissionAnswered, PermissionAsked, QuestionAnswered, Steered,
    TextAdded, ToolCalled, ToolUpdated, TurnFinished, TurnInterrupted, TurnStarted,
};
use mozaic_agent::{Prompt, PromptReply, UsageLimits};
use mozaic_attention::{Clear, Raise, Severity};
use mozaic_reactor::{Command, Output, Process, Restarted};
use mozaic_sketch::PicksSent;
use mozaic_terminal::BlockStarted;
use mozaic_wit_json::{Answer, Event, U64};
use mozaic_workspace::PanelAdded;

use crate::checks::{self, Leaf, can_undo, yours};
use crate::cli;
use crate::daily::{self, Conditions};
use crate::files::{self, Taken, Written};
use crate::habits::Typing;
use crate::mozaic_tune::{
    Accept, AcceptIn, AcceptInReply, AcceptReply, AcceptWithComments, AcceptWithCommentsReply,
    Applied, Change, CommandTyped, Deny, DenyReply, Digest, FileWritten, Held, LastReview, Moment,
    MomentNoted, NotYet, NotYetReply, Proposal, Reactor, RequestChanges, RequestChangesReply,
    ReviewFailed, ReviewFinished, ReviewNow, ReviewNowReply, ReviewStarted, SentForYou,
    SettingEdit, Settings, TuneUp, TuneUpApplied, TuneUpDenied, TuneUpRevised, TuneUpState,
    TuneUpUndone, TuneUpWatched, Undo, UndoReply,
};
use crate::noticing::{Noticer, Said};
use crate::review::{self, Material};
use crate::words::{fingerprint, redact};

const STREAM: &str = crate::mozaic_tune::PACKAGE;
const WITHIN: Duration = Duration::from_secs(1500);
const REVIEW_TIMEOUT_MS: u32 = 1_200_000;
const REVISION_TIMEOUT_MS: u32 = 300_000;
const ATTENTION: &str = mozaic_attention::PACKAGE;
const COMMENT_LIMIT: usize = 1_000;
const FILE_KIND: &str = "tune-file";
const PROMPT_KIND: &str = "tune-prompt";
const ANSWER_KIND: &str = "tune-answer";
const REMEMBERED_FOLDERS: usize = 5;
const FAILED: &str = "failed";

#[derive(Default)]
pub struct Tuner {
    noticer: Noticer,
    typing: Typing,
    reviewing: Rc<Cell<bool>>,
    active: Rc<Cell<u64>>,
}

impl Restarted for Tuner {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        self.active.set(daily::now());
        mozaic_reactor::spawn(follow_daily(
            Rc::clone(&self.reviewing),
            Rc::clone(&self.active),
        ));
        Ok(())
    }
}

fn enabled() -> bool {
    mozaic_reactor::settings_or(Settings::defaults).enabled
}

fn note(moments: impl IntoIterator<Item = Moment>, caused_by: &str) -> Result<(), String> {
    for moment in moments {
        mozaic_reactor::emit(STREAM, &MomentNoted { moment }, Some(caused_by))?;
    }
    Ok(())
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME isn't set".to_owned())
}

fn data_folder() -> Result<PathBuf, String> {
    std::env::var_os("MOZAIC_EXTENSION_DATA")
        .map(PathBuf::from)
        .ok_or_else(|| "the daemon gave this extension no data folder".to_owned())
}

fn reply_later<R, T>(id: &str, result: Result<T, String>)
where
    R: mozaic_wit_json::Request,
    R::Reply: From<Result<T, String>>,
{
    if let Err(reason) = mozaic_reactor::reply::<R>(id, &R::Reply::from(result)) {
        eprintln!("couldn't answer {id}: {reason}");
    }
}

fn now(ts: u64) -> U64 {
    U64(ts)
}

macro_rules! said {
    ($event:expr, $turn:expr) => {
        Said {
            terminal: &$event.stream,
            ts: $event.ts,
            turn: $turn,
        }
    };
}

impl Reactor for Tuner {
    fn turn_started(&mut self, event: Event<TurnStarted>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let started = &event.payload;
        let sources: Vec<Option<String>> = started
            .excerpts
            .iter()
            .map(|each| each.source.clone())
            .collect();
        let moments = self.noticer.turn_started(
            &said!(event, started.turn),
            &started.prompt,
            &started.cwd,
            &sources,
        );
        note(moments, &event.id)
    }

    fn text_added(&mut self, event: Event<TextAdded>) -> Result<(), String> {
        self.noticer.text_added(&event.stream, &event.payload.text);
        Ok(())
    }

    fn steered(&mut self, event: Event<Steered>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let moment = self
            .noticer
            .steered(&said!(event, event.payload.turn), &event.payload.text);
        note([moment], &event.id)
    }

    fn turn_interrupted(&mut self, event: Event<TurnInterrupted>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let moment = self
            .noticer
            .interrupted(&said!(event, event.payload.turn), &event.payload.reason);
        note([moment], &event.id)
    }

    fn turn_finished(&mut self, event: Event<TurnFinished>) -> Result<(), String> {
        if !enabled() {
            return Ok(());
        }
        let moment = self
            .noticer
            .turn_finished(&said!(event, event.payload.turn));
        note(moment, &event.id)
    }

    fn permission_asked(&mut self, event: Event<PermissionAsked>) -> Result<(), String> {
        let ask = &event.payload.ask;
        let options = ask
            .options
            .iter()
            .map(|option| (option.id.clone(), option.kind.clone()))
            .collect();
        self.noticer
            .permission_asked(&event.stream, &ask.ask, &ask.title, options);
        Ok(())
    }

    fn permission_answered(&mut self, event: Event<PermissionAnswered>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let moment = self.noticer.permission_answered(
            &said!(event, event.payload.turn),
            &event.payload.ask,
            event.payload.chosen.as_deref(),
        );
        note(moment, &event.id)
    }

    fn question_answered(&mut self, event: Event<QuestionAnswered>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let moment = self
            .noticer
            .question_answered(&said!(event, event.payload.turn), &event.payload.answer);
        note(moment, &event.id)
    }

    fn answer_changed(&mut self, event: Event<AnswerChanged>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let moment = self
            .noticer
            .answer_changed(&said!(event, event.payload.turn), &event.payload.answer);
        note([moment], &event.id)
    }

    fn tool_called(&mut self, event: Event<ToolCalled>) -> Result<(), String> {
        self.noticer
            .tool_called(&event.stream, &event.payload.tool.title);
        Ok(())
    }

    fn tool_updated(&mut self, event: Event<ToolUpdated>) -> Result<(), String> {
        if !enabled() || event.payload.status.as_deref() != Some(FAILED) {
            return Ok(());
        }
        let moment = self.noticer.tool_failed(
            &said!(event, event.payload.turn),
            event.payload.title.as_deref(),
        );
        note(moment, &event.id)
    }

    fn carry_on_sent(&mut self, event: Event<CarryOnSent>) -> Result<(), String> {
        self.noticer.carry_on(&event.stream);
        Ok(())
    }

    fn block_started(&mut self, event: Event<BlockStarted>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let started = &event.payload;
        let Some(typed) = self.typing.typed(&event.stream, event.ts, &started.command) else {
            return Ok(());
        };
        let fact = CommandTyped {
            line: typed.line,
            folder: started.cwd.clone(),
            after: typed.after,
        };
        mozaic_reactor::emit(STREAM, &fact, Some(&event.id))
    }

    fn panel_added(&mut self, event: Event<PanelAdded>) -> Result<(), String> {
        self.active.set(event.ts);
        if !enabled() {
            return Ok(());
        }
        let fact = crate::mozaic_tune::PanelsOpened {
            workspace: event.payload.workspace,
            kind: event.payload.panel.kind,
        };
        mozaic_reactor::emit(STREAM, &fact, Some(&event.id))
    }

    fn picks_sent(&mut self, event: Event<PicksSent>) -> Result<(), String> {
        if !enabled() {
            return Ok(());
        }
        let sent = SentForYou {
            terminal: event.payload.sent.terminal,
            at: now(event.ts),
        };
        mozaic_reactor::emit(STREAM, &sent, Some(&event.id))
    }

    fn review_now(&mut self, event: Event<ReviewNow>) -> Result<Answer<ReviewNowReply>, String> {
        if self.reviewing.get() {
            let value = "A review is already running".to_owned();
            return Ok(Answer::Now(ReviewNowReply::Err { value }));
        }
        self.reviewing.set(true);
        mozaic_reactor::spawn(reviewed(event.id, Rc::clone(&self.reviewing)));
        Ok(Answer::Later(WITHIN))
    }

    fn accept(&mut self, event: Event<Accept>) -> Result<Answer<AcceptReply>, String> {
        mozaic_reactor::spawn(accepted(event.id, event.payload.id, None, event.ts));
        Ok(Answer::Later(WITHIN))
    }

    fn accept_in(&mut self, event: Event<AcceptIn>) -> Result<Answer<AcceptInReply>, String> {
        let Event {
            id, payload, ts, ..
        } = event;
        let terminal = Some(payload.terminal).filter(|terminal| !terminal.is_empty());
        mozaic_reactor::spawn(accepted_in(id, payload.id, terminal, ts));
        Ok(Answer::Later(WITHIN))
    }

    fn accept_with_comments(
        &mut self,
        event: Event<AcceptWithComments>,
    ) -> Result<Answer<AcceptWithCommentsReply>, String> {
        let Event {
            id, payload, ts, ..
        } = event;
        mozaic_reactor::spawn(accepted_with_comments(id, payload.id, payload.comment, ts));
        Ok(Answer::Later(WITHIN))
    }

    fn not_yet(&mut self, event: Event<NotYet>) -> Result<Answer<NotYetReply>, String> {
        mozaic_reactor::spawn(watched(event.id, event.payload.id));
        Ok(Answer::Later(WITHIN))
    }

    fn request_changes(
        &mut self,
        event: Event<RequestChanges>,
    ) -> Result<Answer<RequestChangesReply>, String> {
        let Event { id, payload, .. } = event;
        mozaic_reactor::spawn(changes_requested(id, payload.id, payload.comment));
        Ok(Answer::Later(WITHIN))
    }

    fn deny(&mut self, event: Event<Deny>) -> Result<Answer<DenyReply>, String> {
        let Event { id, payload, .. } = event;
        mozaic_reactor::spawn(denied(id, payload.id, payload.reason));
        Ok(Answer::Later(WITHIN))
    }

    fn undo(&mut self, event: Event<Undo>) -> Result<Answer<UndoReply>, String> {
        mozaic_reactor::spawn(undone(event.id, event.payload.id, event.ts));
        Ok(Answer::Later(WITHIN))
    }
}

fn open_held(id: &str) -> Result<Held, String> {
    let found = held(id)?;
    match found.state {
        TuneUpState::Open => Ok(found),
        _ => Err("That tune-up was already decided".to_owned()),
    }
}

async fn denied(request: String, id: String, reason: String) {
    let reason = Some(reason.trim().to_owned()).filter(|reason| !reason.is_empty());
    let result = open_held(&id).and_then(|found| {
        mozaic_reactor::emit(
            STREAM,
            &TuneUpDenied {
                id: id.clone(),
                reason,
            },
            Some(&request),
        )?;
        Ok(found)
    });
    if let Ok(found) = &result {
        settle(&found.proposal).await;
    }
    reply_later::<Deny, ()>(&request, result.map(|_| ()));
}

async fn watched(request: String, id: String) {
    let result = open_held(&id).and_then(|found| {
        mozaic_reactor::emit(STREAM, &TuneUpWatched { id: id.clone() }, Some(&request))?;
        Ok(found)
    });
    if let Ok(found) = &result {
        settle(&found.proposal).await;
    }
    reply_later::<NotYet, ()>(&request, result.map(|_| ()));
}

async fn changes_requested(request: String, id: String, comment: String) {
    let result = request_changes_run(&request, &id, &comment).await;
    reply_later::<RequestChanges, _>(&request, result);
}

async fn request_changes_run(request: &str, id: &str, comment: &str) -> Result<String, String> {
    let held = open_held(id)?;
    let (revised, said) = revise(&held.proposal, comment).await?;
    let revision = TuneUpRevised {
        id: id.to_owned(),
        comment: redact(comment, COMMENT_LIMIT),
        proposal: revised,
        said: said.clone(),
    };
    mozaic_reactor::emit(STREAM, &revision, Some(request))?;
    Ok(if said.is_empty() {
        "Revised. The card shows the new change.".to_owned()
    } else {
        format!("Revised: {said}")
    })
}

fn review_key(review: u32) -> String {
    format!("review-{review}")
}

async fn raise_for(review: u32, found: usize) {
    let title = match found {
        1 => "1 tune-up from today's review".to_owned(),
        found => format!("{found} tune-ups from today's review"),
    };
    let raise = Raise {
        key: review_key(review),
        severity: Severity::Info,
        title,
        panel: None,
        workspace: None,
        actions: Vec::new(),
    };
    if let Err(reason) = mozaic_reactor::request(ATTENTION, &raise).await {
        eprintln!("couldn't raise the review's Inbox line: {reason}");
    }
}

async fn settle(decided: &Proposal) {
    let Ok(reading) = mozaic_reactor::query(STREAM, &Digest {}) else {
        return;
    };
    let prefix = format!("r{}-", decided.review);
    let waiting = reading.known.iter().any(|known| {
        known.id != decided.id
            && known.id.starts_with(&prefix)
            && matches!(known.state, TuneUpState::Open)
    });
    if !waiting {
        let clear = Clear {
            key: review_key(decided.review),
        };
        drop(mozaic_reactor::request(ATTENTION, &clear).await);
    }
}

fn held(id: &str) -> Result<Held, String> {
    mozaic_reactor::query(STREAM, &TuneUp { id: id.to_owned() })?
        .ok_or_else(|| format!("There's no tune-up {id}"))
}

async fn cli_output(args: &[&str]) -> Result<Output, String> {
    let command = cli::command(args)?;
    Ok(Process::run(&command).await)
}

async fn setting_value(extension: &str, key: &[String]) -> Result<String, String> {
    let key = key.join(".");
    let output = cli_output(&["setting", extension, &key]).await?;
    if output.succeeded() {
        Ok(output.text().trim().to_owned())
    } else {
        Err(format!(
            "couldn't read {extension} {key}: {}",
            output.tail(1)
        ))
    }
}

async fn all_settings() -> Vec<Leaf> {
    match cli_output(&["setting"]).await {
        Ok(output) if output.succeeded() => cli::leaves(&output.text()),
        _ => Vec::new(),
    }
}

async fn reviewed(id: String, reviewing: Rc<Cell<bool>>) {
    let result = review_run(false).await;
    reviewing.set(false);
    reply_later::<ReviewNow, _>(&id, result);
}

fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

async fn material(reading: &crate::mozaic_tune::Reading, home: &Path) -> Material {
    let mut folders: Vec<String> = Vec::new();
    for kept in reading.moments.iter().rev() {
        if let Some(folder) = &kept.moment.folder
            && !folders.contains(folder)
            && folders.len() < REMEMBERED_FOLDERS
        {
            folders.push(folder.clone());
        }
    }
    Material {
        rules: read_text(&checks::rules_path(home)),
        memories: folders
            .into_iter()
            .map(|folder| {
                let index = read_text(&checks::memory_dir(home, &folder).join("MEMORY.md"));
                (folder, index)
            })
            .collect(),
        settings: all_settings().await,
    }
}

async fn run_claude(command: &Command, timeout_ms: u32) -> Result<Output, String> {
    let process = Process::start(command);
    let finished = Box::pin(async move {
        let lines: Vec<String> = process.lines().collect().await;
        let code = process.exited().await;
        Output { code, lines }
    });
    match select(finished, Box::pin(mozaic_reactor::sleep(timeout_ms))).await {
        Either::Left((output, _)) => Ok(output),
        Either::Right(_) => {
            process.kill();
            Err(format!(
                "Claude took more than {} minutes",
                timeout_ms / 60_000
            ))
        }
    }
}

async fn review_run(daily: bool) -> Result<String, String> {
    let settings = mozaic_reactor::settings_or(Settings::defaults);
    if !settings.enabled {
        return Err("Tune-ups is switched off in Settings".to_owned());
    }
    let reading = mozaic_reactor::query(STREAM, &Digest {})?;
    if !reading.moments.iter().any(|kept| yours(kept.moment.kind)) {
        return Err("Nothing noted yet: work with Claude for a while, then review".to_owned());
    }
    let review = reading.next_review;
    let started = ReviewStarted {
        review,
        model: settings.model.clone(),
        read: reading.moments.len() as u32,
    };
    mozaic_reactor::emit(STREAM, &started, None)?;
    match run_review(&reading, &settings).await {
        Ok(finished) => {
            let found = finished.proposals.len();
            let said = finished.note.clone();
            mozaic_reactor::emit(STREAM, &finished, None)?;
            if daily && found > 0 {
                raise_for(review, found).await;
            }
            Ok(match found {
                0 => format!("Nothing to change. {said}").trim().to_owned(),
                1 => "Found 1 tune-up".to_owned(),
                found => format!("Found {found} tune-ups"),
            })
        }
        Err(reason) => {
            mozaic_reactor::emit(
                STREAM,
                &ReviewFailed {
                    review,
                    reason: reason.clone(),
                },
                None,
            )?;
            Err(reason)
        }
    }
}

fn review_folder() -> Result<PathBuf, String> {
    let folder = data_folder()?.join("review");
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("couldn't make {}: {error}", folder.display()))?;
    Ok(folder)
}

type Arguments = fn(&str, &str, &str) -> Vec<String>;

async fn confined(
    folder: &Path,
    file: &str,
    prompt: &str,
    arguments: Arguments,
    settings: &Settings,
    timeout_ms: u32,
) -> Result<Output, String> {
    let prompt_file = folder.join(file);
    std::fs::write(&prompt_file, prompt)
        .map_err(|error| format!("couldn't write the prompt: {error}"))?;
    let arguments = arguments(
        &prompt_file.display().to_string(),
        &settings.model,
        &settings.effort,
    );
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let command = Command::new("/bin/sh", &arguments, &folder.display().to_string());
    run_claude(&command, timeout_ms).await
}

async fn run_review(
    reading: &crate::mozaic_tune::Reading,
    settings: &Settings,
) -> Result<ReviewFinished, String> {
    let home = home()?;
    let folder = review_folder()?;
    let material = material(reading, &home).await;
    let prompt = review::prompt(reading, &material);
    let output = confined(
        &folder,
        "prompt.txt",
        &prompt,
        review::arguments,
        settings,
        REVIEW_TIMEOUT_MS,
    )
    .await?;
    let text = output.text();
    let answer_ref = mozaic_reactor::content::put(ANSWER_KIND, text.as_bytes())?;
    if !output.succeeded() {
        return Err(format!(
            "Claude didn't finish the review (exit {}): {}",
            output
                .code
                .map_or("none".to_owned(), |code| code.to_string()),
            output.tail(2)
        ));
    }
    let answer = review::parse(&text)?;
    let prompt_ref = mozaic_reactor::content::put(PROMPT_KIND, prompt.as_bytes())?;
    let review = reading.next_review;
    let context = checks::Context {
        home: &home,
        moments: &reading.moments,
        known: &reading.known,
        settings: &material.settings,
        counters: &reading.counters,
    };
    let (proposals, dropped) = checks::checked(&answer, review, &context);
    Ok(ReviewFinished {
        review,
        read: reading.moments.len() as u32,
        proposals,
        note: answer.note,
        dropped,
        prompt: prompt_ref,
        answer: answer_ref,
    })
}

fn kept(written: &Written) -> Result<FileWritten, String> {
    let before = written
        .before
        .as_ref()
        .map(|text| mozaic_reactor::content::put(FILE_KIND, text.as_bytes()))
        .transpose()?;
    Ok(FileWritten {
        path: written.path.display().to_string(),
        before,
        after: mozaic_reactor::content::put(FILE_KIND, written.after.as_bytes())?,
        after_hash: fingerprint(&written.after),
    })
}

const ALREADY_IN_PLACE: &str = "Already in place";

async fn accepted(request: String, id: String, terminal: Option<String>, ts: u64) {
    reply_later::<Accept, _>(&request, accept_run(&request, &id, terminal, ts).await);
}

async fn accepted_in(request: String, id: String, terminal: Option<String>, ts: u64) {
    reply_later::<AcceptIn, _>(&request, accept_run(&request, &id, terminal, ts).await);
}

async fn accept_run(
    request: &str,
    id: &str,
    terminal: Option<String>,
    ts: u64,
) -> Result<String, String> {
    let held = held(id)?;
    if !matches!(held.state, TuneUpState::Open) {
        return Err("That tune-up was already decided".to_owned());
    }
    let proposal = &held.proposal;
    if files::already_in_place(&home()?, proposal)? {
        let cleared = TuneUpDenied {
            id: id.to_owned(),
            reason: Some(ALREADY_IN_PLACE.to_owned()),
        };
        mozaic_reactor::emit(STREAM, &cleared, Some(request))?;
        return Ok("That's already in place, so this card is cleared.".to_owned());
    }
    let applied = write_change(proposal, ts, terminal).await?;
    let said = record_applied(request, proposal, applied)?;
    settle(proposal).await;
    Ok(said)
}

async fn send_task(
    task: &crate::mozaic_tune::Task,
    ts: u64,
    terminal: Option<String>,
) -> Result<Applied, String> {
    let reading = mozaic_reactor::query(STREAM, &Digest {})?;
    let latest = reading
        .moments
        .iter()
        .rev()
        .find(|kept| {
            yours(kept.moment.kind)
                && kept.moment.folder.is_some()
                && terminal
                    .as_deref()
                    .is_none_or(|wanted| wanted == kept.moment.terminal)
        })
        .ok_or_else(|| "No terminal with Claude noted yet to send this to".to_owned())?;
    let prompt = Prompt {
        text: task.prompt.clone(),
        cwd: latest.moment.folder.clone().unwrap_or_default(),
        attachment: None,
        excerpts: Vec::new(),
    };
    match mozaic_reactor::request(&latest.moment.terminal, &prompt).await? {
        PromptReply::Ok { .. } => Ok(Applied {
            at: now(ts),
            files: Vec::new(),
            setting: None,
        }),
        PromptReply::Err { value } => Err(value),
    }
}

async fn write_change(
    proposal: &Proposal,
    ts: u64,
    terminal: Option<String>,
) -> Result<Applied, String> {
    match &proposal.change {
        Change::Setting(setting) => apply_setting(setting, ts).await,
        Change::Task(task) => send_task(task, ts, terminal).await,
        _ => {
            let written = files::plan(&home()?, proposal)?;
            files::write_all(&written)?;
            let files = written.iter().map(kept).collect::<Result<Vec<_>, _>>()?;
            Ok(Applied {
                at: now(ts),
                files,
                setting: None,
            })
        }
    }
}

fn record_applied(request: &str, proposal: &Proposal, applied: Applied) -> Result<String, String> {
    let said = match &proposal.change {
        Change::Setting(_) => format!("Changed {}", proposal.scope),
        Change::Task(_) => "Asked your agent to make it".to_owned(),
        _ => format!("Wrote {}", proposal.scope),
    };
    mozaic_reactor::emit(
        STREAM,
        &TuneUpApplied {
            id: proposal.id.clone(),
            applied,
        },
        Some(request),
    )?;
    Ok(match &proposal.change {
        Change::Task(_) => said,
        _ => format!("{said}. Undo is on the card for 30 days."),
    })
}

async fn accepted_with_comments(request: String, id: String, comment: String, ts: u64) {
    reply_later::<AcceptWithComments, _>(
        &request,
        accept_with_comments_run(&request, &id, &comment, ts).await,
    );
}

async fn accept_with_comments_run(
    request: &str,
    id: &str,
    comment: &str,
    ts: u64,
) -> Result<String, String> {
    let held = held(id)?;
    if !matches!(held.state, TuneUpState::Open) {
        return Err("That tune-up was already decided".to_owned());
    }
    let (revised, said) = revise(&held.proposal, comment).await?;
    let applied = write_change(&revised, ts, None).await?;
    let revision = TuneUpRevised {
        id: id.to_owned(),
        comment: redact(comment, COMMENT_LIMIT),
        proposal: revised.clone(),
        said,
    };
    mozaic_reactor::emit(STREAM, &revision, Some(request))?;
    let said = record_applied(request, &revised, applied)?;
    settle(&revised).await;
    Ok(said)
}

async fn revise(proposal: &Proposal, comment: &str) -> Result<(Proposal, String), String> {
    let settings = mozaic_reactor::settings_or(Settings::defaults);
    if !settings.enabled {
        return Err("Tune-ups is switched off in Settings".to_owned());
    }
    let comment = redact(comment, COMMENT_LIMIT);
    if comment.trim().is_empty() {
        return Err("Write what should change, or press Accept".to_owned());
    }
    let reading = mozaic_reactor::query(STREAM, &Digest {})?;
    let home = home()?;
    let material = material(&reading, &home).await;
    let prompt = review::revision_prompt(proposal, &comment, &reading, &material);
    let output = confined(
        &review_folder()?,
        "revision.txt",
        &prompt,
        review::revision_arguments,
        &settings,
        REVISION_TIMEOUT_MS,
    )
    .await?;
    if !output.succeeded() {
        return Err(format!(
            "Claude didn't finish the revision (exit {}): {}",
            output
                .code
                .map_or("none".to_owned(), |code| code.to_string()),
            output.tail(2)
        ));
    }
    let answer = review::parse(&output.text())?;
    let context = checks::Context {
        home: &home,
        moments: &reading.moments,
        known: &reading.known,
        settings: &material.settings,
        counters: &reading.counters,
    };
    checks::revised(&answer, proposal, &context)
}

async fn apply_setting(setting: &SettingEdit, ts: u64) -> Result<Applied, String> {
    let current = setting_value(&setting.extension, &setting.key).await?;
    if json_of(&current) != json_of(&setting.was) {
        return Err(format!(
            "{} is {current} now, not {} as when this was proposed, so it's out of date",
            setting.key.join("."),
            setting.was
        ));
    }
    set_setting(&setting.extension, &setting.key, &setting.becomes).await?;
    Ok(Applied {
        at: now(ts),
        files: Vec::new(),
        setting: Some(setting.clone()),
    })
}

fn json_of(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(text.trim()).ok()
}

async fn set_setting(extension: &str, key: &[String], value: &str) -> Result<(), String> {
    let joined = key.join(".");
    let output = cli_output(&["setting", extension, &joined, value]).await?;
    if output.succeeded() {
        Ok(())
    } else {
        Err(format!(
            "couldn't change {extension} {joined}: {}",
            output.tail(1)
        ))
    }
}

async fn undone(request: String, id: String, ts: u64) {
    reply_later::<Undo, _>(&request, undo_run(&request, &id, ts).await);
}

async fn undo_run(request: &str, id: &str, ts: u64) -> Result<String, String> {
    let held = held(id)?;
    let TuneUpState::Applied(applied) = &held.state else {
        return Err("That tune-up isn't applied".to_owned());
    };
    if !can_undo(applied, ts) {
        return Err("Undo lasts 30 days, and they're up".to_owned());
    }
    if applied.files.is_empty() && applied.setting.is_none() {
        return Err("This was sent to your agent, so there's nothing here to undo".to_owned());
    }
    if let Some(setting) = &applied.setting {
        let current = setting_value(&setting.extension, &setting.key).await?;
        if json_of(&current) != json_of(&setting.becomes) {
            return Err(format!(
                "{} has changed since, so nothing was undone",
                setting.key.join(".")
            ));
        }
        set_setting(&setting.extension, &setting.key, &setting.was).await?;
    } else {
        let taken = applied
            .files
            .iter()
            .map(|file| {
                let before = file.before.as_ref().map(text_of).transpose()?;
                Ok(Taken {
                    path: PathBuf::from(&file.path),
                    before,
                    after_hash: file.after_hash.clone(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        files::undo_all(&taken)?;
    }
    mozaic_reactor::emit(STREAM, &TuneUpUndone { id: id.to_owned() }, Some(request))?;
    Ok(format!("Put {} back", held.proposal.scope))
}

fn text_of(content: &mozaic_common::ContentRef) -> Result<String, String> {
    let bytes = mozaic_reactor::content::read(content)?;
    String::from_utf8(bytes).map_err(|_| "a file it kept isn't text".to_owned())
}

fn usage_now() -> Option<u8> {
    mozaic_reactor::query(mozaic_agent::PACKAGE, &UsageLimits {})
        .ok()
        .and_then(|limits| daily::peak_usage(&limits))
}

fn last_success(last_review: Option<u64>) -> Option<u64> {
    match mozaic_reactor::query(STREAM, &LastReview {}) {
        Ok(Some(note)) if note.failed.is_none() => Some(note.at.0),
        _ => last_review,
    }
}

async fn follow_daily(reviewing: Rc<Cell<bool>>, active: Rc<Cell<u64>>) {
    let mut last_review = None;
    let mut last_attempt = None;
    let mut failures = 0;
    loop {
        mozaic_reactor::sleep(daily::CHECK_EVERY_MS).await;
        if !mozaic_reactor::settings_or(Settings::defaults).daily_review || !enabled() {
            continue;
        }
        last_review = last_success(last_review);
        let Ok(reading) = mozaic_reactor::query(STREAM, &Digest {}) else {
            continue;
        };
        let now = daily::now();
        let conditions = Conditions {
            now,
            last_active: active.get(),
            last_review,
            last_attempt,
            failures,
            new_moments: daily::new_moments(&reading, last_review),
            usage: usage_now(),
            busy: reviewing.get(),
        };
        if !daily::due(&conditions) {
            continue;
        }
        reviewing.set(true);
        last_attempt = Some(now);
        match review_run(true).await {
            Ok(_) => failures = 0,
            Err(reason) => {
                failures += 1;
                eprintln!("the daily review didn't finish: {reason}");
            }
        }
        reviewing.set(false);
    }
}
