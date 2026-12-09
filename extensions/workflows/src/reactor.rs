use std::collections::HashMap;

use mozaic_agent::TurnFinished;
use mozaic_attention::{Clear, Raise, Severity, SignalRaised};
use mozaic_catalog::{Extension, ExtensionsLoaded, Installed, ReadWit, ReadWitReply};
use mozaic_git::BranchChanged;
use mozaic_reactor::Restarted;
use mozaic_schedules::ScheduleFired;
use mozaic_terminal::BlockFinished;
use mozaic_todo::{TodoAdded, TodoDone};
use mozaic_wit_json::{Answer, Event};
use mozaic_workbook_board::TaskMoved;
use serde::Serialize;
use serde_json::Value;

use crate::cap::Verdict;
use crate::guard::Admit;
use crate::limits::{MOST_ALL_STARTS, MOST_STARTS, MOST_WORKFLOWS};
use crate::mozaic_workflows::{
    AddStep, AddStepReply, Clock, ClockNoted, Draft, DraftChanged, DraftDropped, DraftWhen,
    DraftWhenReply, Drafted, Edit, EditReply, Held, Import, ImportReply, Listed, NotedTriggers,
    Open, OpenReply, OpenRuns, Opened, Outcome, PACKAGE, Reactor, Remove, RemoveReply, RemoveStep,
    RemoveStepReply, RequestChoices, RequestChoicesReply, Restore, RestoreReply, RunNow,
    RunNowReply, RunStarted, Save, SaveReply, StepKind, Switch, SwitchReply, Triggers,
    TriggersNoted, TriggersReply, Version, WhenKind, Workflow, WorkflowOpened, WorkflowRemoved,
    WorkflowSaved, WorkflowSwitched, Workflows,
};
use crate::routes::Routes;
use crate::run::{self, Queued};
use crate::time::now_ms;
use crate::triggers::{
    BLOCK_FINISHED, BRANCH_CHANGED, SIGNAL_RAISED, TASK_MOVED, TODO_ADDED, TODO_DONE, TURN_FINISHED,
};
use crate::{backup, choices, clean, clock, draft, drafting, prompting, scheduling, triggers};

const ATTENTION: &str = mozaic_attention::PACKAGE;
const SCHEDULE: &str = "schedule";

#[derive(Default)]
pub struct Keeper {
    routes: Routes,
    last_due: HashMap<String, u64>,
}

pub struct Starter {
    trigger: Option<String>,
    fact: Option<Value>,
    event: Option<(String, i64)>,
    unattended: bool,
}

impl Starter {
    fn by_hand(source: &str) -> Self {
        Starter {
            trigger: None,
            fact: None,
            event: None,
            unattended: source == PACKAGE,
        }
    }
}

impl Restarted for Keeper {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        match mozaic_reactor::query(PACKAGE, &OpenRuns {}) {
            Ok(open) => {
                for run in open {
                    run::finish(&run.id, Outcome::Interrupted);
                }
            }
            Err(reason) => eprintln!("couldn't find the runs a restart interrupted: {reason}"),
        }
        match listed() {
            Ok(held) => {
                for held in held.iter().filter(|held| !held.removed) {
                    self.applied(None, Some(&held.workflow));
                }
            }
            Err(reason) => {
                eprintln!("couldn't read the workflows to hear their triggers: {reason}")
            }
        }
        match mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {}) {
            Ok(installed) => note_triggers(&installed, None),
            Err(reason) => {
                eprintln!("couldn't read which facts a workflow can start from: {reason}")
            }
        }
        refresh_clock();
        Ok(())
    }
}

impl Keeper {
    fn applied(&mut self, before: Option<&Workflow>, after: Option<&Workflow>) {
        match (after, before) {
            (Some(workflow), _) => self.routes.set(workflow, true),
            (None, Some(workflow)) => self.routes.forget(&workflow.id),
            (None, None) => {}
        }
        let kept: Vec<String> = self
            .last_due
            .keys()
            .filter(|id| {
                self.routes
                    .scheduled(&crate::routes::schedule_id(id))
                    .is_some()
            })
            .cloned()
            .collect();
        self.last_due.retain(|id, _| kept.contains(id));
        scheduling::apply(scheduling::change(before, after));
    }

    fn heard<F: Serialize>(&mut self, kind: &str, event: &Event<F>) -> Result<(), String> {
        if !self.routes.uses(kind) {
            return Ok(());
        }
        let fact = serde_json::to_value(&event.payload).map_err(|error| error.to_string())?;
        if kind == SIGNAL_RAISED && fact.get("source").and_then(Value::as_str) == Some(PACKAGE) {
            return Ok(());
        }
        for id in self.routes.matching(kind, &fact, &event.stream) {
            let run = format!("{}~{id}", event.id);
            let starter = Starter {
                trigger: Some(kind.to_owned()),
                fact: Some(fact.clone()),
                event: Some((event.stream.clone(), i64::try_from(event.ts).unwrap_or(0))),
                unattended: true,
            };
            if running(&id, run, starter).is_err() {
                eprintln!("a workflow wasn't started by its trigger");
            }
        }
        Ok(())
    }
}

fn listed() -> Result<Vec<Listed>, String> {
    mozaic_reactor::query(PACKAGE, &Workflows {})
}

fn held(id: &str) -> Result<Listed, String> {
    mozaic_reactor::query(PACKAGE, &Held { id: id.to_owned() })?
        .filter(|held: &Listed| !held.removed)
        .ok_or_else(|| format!("no workflow has the id {id}; read the workflows to see theirs"))
}

fn installed(workflow: &Workflow) -> Result<Vec<Extension>, String> {
    if !clean::has_request(workflow) {
        return Ok(Vec::new());
    }
    mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {})
        .map_err(|reason| format!("couldn't tell which extensions are installed: {reason}"))
}

fn keep(workflow: &Workflow, caused_by: &str) {
    run::record(
        &WorkflowSaved {
            workflow: workflow.clone(),
        },
        caused_by,
    );
    if let Err(reason) = backup::write(workflow) {
        eprintln!("couldn't write the backup of a workflow: {reason}");
    }
}

struct Stored {
    id: String,
    before: Option<Workflow>,
    after: Option<Workflow>,
}

fn store(given: Workflow, caused_by: &str) -> Result<Stored, String> {
    let given_id = clean::id(&given.id)?;
    let mut workflow = clean::workflow(given.clone(), &installed(&given)?)?;
    workflow.id = given_id.unwrap_or_else(|| caused_by.to_lowercase());
    let held = listed()?;
    let before = match held.iter().find(|held| held.workflow.id == workflow.id) {
        Some(held) if held.removed => {
            return Err(format!(
                "{} was removed; restore it from the Removed list, or save it under another id",
                held.workflow.name
            ));
        }
        Some(held) => {
            let same = Workflow {
                version: held.workflow.version,
                ..workflow.clone()
            };
            if same == held.workflow {
                return Ok(Stored {
                    id: workflow.id,
                    before: None,
                    after: None,
                });
            }
            workflow.version = held.workflow.version.saturating_add(1);
            Some(held.workflow.clone())
        }
        None if held.iter().filter(|held| !held.removed).count() >= MOST_WORKFLOWS => {
            return Err(format!(
                "{MOST_WORKFLOWS} workflows are saved already; remove one first"
            ));
        }
        None => {
            workflow.version = 1;
            None
        }
    };
    keep(&workflow, caused_by);
    Ok(Stored {
        id: workflow.id.clone(),
        before,
        after: Some(workflow),
    })
}

fn editing(edit: &Edit, caused_by: &str) -> Result<Stored, String> {
    let drafted = mozaic_reactor::query(
        PACKAGE,
        &Drafted {
            id: edit.id.clone(),
        },
    )?;
    let saved = if edit.id.is_empty() {
        None
    } else {
        Some(held(&edit.id)?.workflow)
    };
    let workflow = drafting::build(edit, &drafted, saved.as_ref())?;
    store(workflow, caused_by)
}

fn switching(id: &str, on: bool, caused_by: &str) -> Result<Option<(Workflow, Workflow)>, String> {
    let held = held(id)?;
    let paused = held.paused.is_some();
    if held.workflow.on == on && !(on && paused) {
        return Ok(None);
    }
    run::record(
        &WorkflowSwitched {
            id: id.to_owned(),
            on,
        },
        caused_by,
    );
    if on {
        run::resume(id);
        let clear = Clear {
            key: run::paused_key(id),
        };
        mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(ATTENTION, &clear).await);
        });
    }
    let after = Workflow {
        on,
        ..held.workflow.clone()
    };
    Ok(Some((held.workflow, after)))
}

fn capped() {
    let raise = Raise {
        key: "workflows-capped".to_owned(),
        severity: Severity::Warn,
        title: format!(
            "Workflows paused starts by schedules and facts: more than {MOST_ALL_STARTS} workflows started in a minute"
        ),
        panel: None,
        workspace: None,
        actions: Vec::new(),
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raise).await);
    });
}

fn running(id: &str, run: String, starter: Starter) -> Result<String, String> {
    let held = held(id)?;
    let workflow = held.workflow.clone();
    if let Some(why) = &held.paused {
        return Err(format!(
            "{} is paused because {why}; switch it on to run it again",
            workflow.name
        ));
    }
    if starter.trigger.is_none() && starter.unattended {
        clean::unattended(&workflow)?;
    }
    let now = now_ms();
    if let Verdict::Refused { first } = run::cap(now, starter.unattended) {
        if first {
            capped();
        }
        return Err(format!(
            "more than {MOST_ALL_STARTS} workflows started in a minute, so starts by schedules, facts and other workflows wait"
        ));
    }
    let by_others = starter.unattended && starter.trigger.as_deref() != Some(SCHEDULE);
    if by_others && !run::prompts_allowed(id, now, clean::prompt_steps(&workflow)) {
        let why = run::too_many_prompts();
        run::pause(&workflow, &why, &run);
        return Err(format!(
            "{} was paused because {why}; switch it on to run it again",
            workflow.name
        ));
    }
    let queued = Queued {
        run: run.clone(),
        workflow: workflow.clone(),
        fact: starter.fact,
        event: starter.event,
        trigger: starter.trigger.clone(),
        unattended: starter.unattended,
    };
    let started = || {
        run::record(
            &RunStarted {
                run: run.clone(),
                workflow: workflow.id.clone(),
                version: workflow.version,
                trigger: starter.trigger.clone(),
            },
            &run,
        );
    };
    match run::admit(id, now, queued) {
        Admit::Start(queued) => {
            started();
            mozaic_reactor::spawn(run::drive(queued));
            Ok(run)
        }
        Admit::Waiting => {
            started();
            Ok(run)
        }
        Admit::Skipped => {
            started();
            run::finish(
                &run,
                Outcome::Skipped {
                    value: "busy".to_owned(),
                },
            );
            Err(format!(
                "{} is busy and 3 runs are already waiting, so this one was skipped",
                workflow.name
            ))
        }
        Admit::Paused => {
            let why = format!("it started more than {MOST_STARTS} times in a minute");
            run::pause(&workflow, &why, &run);
            Err(format!(
                "{} was paused because it started more than {MOST_STARTS} times in a minute; switch it on to run it again",
                workflow.name
            ))
        }
    }
}

fn restoring(
    id: &str,
    version: u32,
    caused_by: &str,
) -> Result<(u32, Option<Workflow>, Workflow), String> {
    let held = listed()?;
    let current = held
        .iter()
        .find(|held| held.workflow.id == id)
        .ok_or_else(|| format!("no workflow has the id {id}; read the workflows to see theirs"))?;
    let kept: Workflow = mozaic_reactor::query(
        PACKAGE,
        &Version {
            id: id.to_owned(),
            version,
        },
    )?
    .ok_or_else(|| {
        let versions: Vec<String> = current.versions.iter().map(u32::to_string).collect();
        format!(
            "version {version} isn't kept; the versions kept are {}",
            versions.join(", ")
        )
    })?;
    if current.removed && held.iter().filter(|held| !held.removed).count() >= MOST_WORKFLOWS {
        return Err(format!(
            "{MOST_WORKFLOWS} workflows are saved already; remove one first"
        ));
    }
    let restored = Workflow {
        version: current.workflow.version.saturating_add(1),
        on: current.workflow.on,
        ..kept
    };
    let same = Workflow {
        version: current.workflow.version,
        ..restored.clone()
    };
    let before = (!current.removed).then(|| current.workflow.clone());
    if !current.removed && same == current.workflow {
        return Ok((current.workflow.version, before, current.workflow.clone()));
    }
    keep(&restored, caused_by);
    Ok((restored.version, before, restored))
}

fn answer<T: Send>(result: Result<T, String>) -> Answer<mozaic_wit_json::WitResult<T, String>> {
    Answer::Now(result.into())
}

fn note_triggers(installed: &[Extension], caused_by: Option<&str>) {
    let docs = triggers::docs(installed);
    let noted = mozaic_reactor::query(PACKAGE, &NotedTriggers {}).unwrap_or_default();
    if noted == docs {
        return;
    }
    if let Err(reason) = mozaic_reactor::emit(
        PACKAGE,
        &TriggersNoted { triggers: docs },
        caused_by.map(run::cause),
    ) {
        eprintln!("couldn't note the facts a workflow can start from: {reason}");
    }
}

fn refresh_clock() {
    mozaic_reactor::spawn(async {
        let Some(offset) = clock::read().await else {
            return;
        };
        let noted = mozaic_reactor::query(PACKAGE, &Clock {}).ok().flatten();
        if noted != Some(offset) {
            let fact = ClockNoted {
                offset_minutes: offset,
            };
            if let Err(reason) = mozaic_reactor::emit(PACKAGE, &fact, None) {
                eprintln!("couldn't note the time zone: {reason}");
            }
        }
    });
}

fn opened_draft() -> Result<(String, Draft), String> {
    let id = mozaic_reactor::query(PACKAGE, &Opened {})?.ok_or_else(|| {
        "pick a workflow from the list, or New workflow, before changing its steps".to_owned()
    })?;
    let drafted = mozaic_reactor::query(PACKAGE, &Drafted { id: id.clone() })?;
    Ok((id, drafted))
}

fn drafted(id: &str, before: &Draft, after: Draft, caused_by: &str) {
    if after != *before {
        run::record(
            &DraftChanged {
                id: id.to_owned(),
                draft: after,
            },
            caused_by,
        );
    }
}

fn refused_when(draft: &Draft, when: WhenKind) -> Result<(), String> {
    if when == WhenKind::Manual {
        return Ok(());
    }
    let sent = draft
        .steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.kind == StepKind::Request);
    for (at, step) in sent {
        let request = step.request.as_deref().unwrap_or_default();
        if !clean::allowed_unattended(request) {
            return Err(clean::unattended_refusal(at + 1, request));
        }
    }
    Ok(())
}

fn offered_step(request: &str, draft: &Draft) -> Result<(), String> {
    clean::sendable(request)?;
    if draft.when != WhenKind::Manual && !clean::allowed_unattended(request) {
        return Err(clean::unattended_refusal(draft.steps.len() + 1, request));
    }
    let installed = mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {})
        .map_err(|reason| format!("couldn't tell which extensions are installed: {reason}"))?;
    if clean::offers(&installed, request) {
        Ok(())
    } else {
        Err(format!(
            "{request} isn't a request an installed extension offers"
        ))
    }
}

async fn sample_for(request: &str) -> Option<String> {
    let (package, name) = request.split_once('/')?;
    let installed = mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {}).ok()?;
    let folder = installed
        .iter()
        .find(|extension| extension.pkg == package)?
        .folder
        .clone();
    let reply = mozaic_reactor::request(mozaic_catalog::PACKAGE, &ReadWit { folder })
        .await
        .ok()?;
    let ReadWitReply::Ok { value } = reply else {
        return None;
    };
    let bytes = mozaic_reactor::content::read(&value.content).ok()?;
    draft::sample_args(&String::from_utf8_lossy(&bytes), name)
}

async fn add_request_step(id: String, request: String, caused_by: String) {
    let args = sample_for(&request).await;
    let Ok(current) = mozaic_reactor::query(PACKAGE, &Drafted { id: id.clone() }) else {
        return;
    };
    let step = crate::mozaic_workflows::DraftStep {
        kind: StepKind::Request,
        request: Some(request),
        args: Some(args.unwrap_or_else(|| "{}".to_owned())),
    };
    if let Ok(next) = draft::with_step(&current, step) {
        drafted(&id, &current, next, &caused_by);
    }
}

fn trigger_docs() -> Result<Vec<crate::mozaic_workflows::TriggerDoc>, String> {
    let installed =
        mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {}).unwrap_or_default();
    Ok(triggers::docs(&installed))
}

impl Reactor for Keeper {
    fn save(&mut self, event: Event<Save>) -> Result<Answer<SaveReply>, String> {
        let done = store(event.payload.workflow, &event.id).map(|stored| {
            if let Some(after) = &stored.after {
                self.applied(stored.before.as_ref(), Some(after));
            }
            stored.id
        });
        Ok(answer(done))
    }

    fn switch(&mut self, event: Event<Switch>) -> Result<Answer<SwitchReply>, String> {
        let Switch { id, on } = event.payload;
        let done = switching(&id, on, &event.id).map(|changed| {
            if let Some((before, after)) = changed {
                self.applied(Some(&before), Some(&after));
            }
        });
        Ok(answer(done))
    }

    fn remove(&mut self, event: Event<Remove>) -> Result<Answer<RemoveReply>, String> {
        let id = event.payload.id;
        let done = held(&id).map(|held| {
            run::record(&WorkflowRemoved { id }, &event.id);
            self.applied(Some(&held.workflow), None);
        });
        Ok(answer(done))
    }

    fn restore(&mut self, event: Event<Restore>) -> Result<Answer<RestoreReply>, String> {
        let Restore { id, version } = event.payload;
        let done = restoring(&id, version, &event.id).map(|(version, before, after)| {
            self.applied(before.as_ref(), Some(&after));
            version
        });
        Ok(answer(done))
    }

    fn run_now(&mut self, event: Event<RunNow>) -> Result<Answer<RunNowReply>, String> {
        let starter = Starter::by_hand(&event.source);
        Ok(answer(running(&event.payload.id, event.id, starter)))
    }

    fn import(&mut self, event: Event<Import>) -> Result<Answer<ImportReply>, String> {
        let done = backup::read(&event.payload.file)
            .and_then(|workflow| store(workflow, &event.id))
            .map(|stored| {
                if let Some(after) = &stored.after {
                    self.applied(stored.before.as_ref(), Some(after));
                }
                stored.id
            });
        Ok(answer(done))
    }

    fn extensions_loaded(&mut self, event: Event<ExtensionsLoaded>) -> Result<(), String> {
        note_triggers(&event.payload.extensions, Some(&event.id));
        Ok(())
    }

    fn open(&mut self, event: Event<Open>) -> Result<Answer<OpenReply>, String> {
        let id = event.payload.id;
        let done = (|| {
            if let Some(id) = id.as_deref().filter(|id| !id.is_empty()) {
                held(id)?;
            }
            let current = mozaic_reactor::query(PACKAGE, &Opened {})?;
            if current != id {
                run::record(&WorkflowOpened { id }, &event.id);
            }
            Ok(())
        })();
        refresh_clock();
        Ok(answer(done))
    }

    fn draft_when(&mut self, event: Event<DraftWhen>) -> Result<Answer<DraftWhenReply>, String> {
        let when = event.payload.when;
        let done = opened_draft().and_then(|(id, current)| {
            refused_when(&current, when)?;
            drafted(&id, &current, draft::with_when(&current, when), &event.id);
            Ok(())
        });
        Ok(answer(done))
    }

    fn add_step(&mut self, event: Event<AddStep>) -> Result<Answer<AddStepReply>, String> {
        let AddStep { kind, request } = event.payload;
        let done = opened_draft().and_then(|(id, current)| {
            draft::with_step(&current, draft::bare(kind))?;
            match kind {
                StepKind::Request => {
                    let request = request
                        .ok_or_else(|| "name the request the step sends".to_owned())?
                        .trim()
                        .to_owned();
                    offered_step(&request, &current)?;
                    mozaic_reactor::spawn(add_request_step(id, request, event.id.clone()));
                }
                other => {
                    let step = draft::bare(other);
                    drafted(&id, &current, draft::with_step(&current, step)?, &event.id);
                }
            }
            Ok(())
        });
        Ok(answer(done))
    }

    fn remove_step(&mut self, event: Event<RemoveStep>) -> Result<Answer<RemoveStepReply>, String> {
        let done = opened_draft().and_then(|(id, current)| {
            drafted(&id, &current, draft::without_last(&current)?, &event.id);
            Ok(())
        });
        Ok(answer(done))
    }

    fn request_choices(
        &mut self,
        _event: Event<RequestChoices>,
    ) -> Result<Answer<RequestChoicesReply>, String> {
        let done = mozaic_reactor::query(mozaic_catalog::PACKAGE, &Installed {})
            .map_err(|reason| format!("couldn't tell which extensions are installed: {reason}"))
            .map(|installed| {
                let when = opened_draft().map_or(WhenKind::Manual, |(_, draft)| draft.when);
                let only = |kind: &str| {
                    clean::sendable(kind).is_ok()
                        && (when == WhenKind::Manual || clean::allowed_unattended(kind))
                };
                choices::request_entries(&installed, &only)
            });
        Ok(answer(done))
    }

    fn edit(&mut self, event: Event<Edit>) -> Result<Answer<EditReply>, String> {
        let edit = event.payload;
        let done = editing(&edit, &event.id).map(|stored| {
            if let Some(after) = &stored.after {
                self.applied(stored.before.as_ref(), Some(after));
            }
            if edit.id.is_empty() {
                run::record(
                    &WorkflowOpened {
                        id: Some(stored.id.clone()),
                    },
                    &event.id,
                );
                run::record(&DraftDropped { id: String::new() }, &event.id);
            }
            stored.id
        });
        Ok(answer(done))
    }

    fn triggers(&mut self, _event: Event<Triggers>) -> Result<Answer<TriggersReply>, String> {
        Ok(answer(trigger_docs()))
    }

    fn schedule_fired(&mut self, event: Event<ScheduleFired>) -> Result<(), String> {
        let Some(id) = self.routes.scheduled(&event.payload.id) else {
            return Ok(());
        };
        let due = event.payload.fire.due.0;
        if self.last_due.get(&id).is_some_and(|last| *last >= due) {
            return Ok(());
        }
        self.last_due.insert(id.clone(), due);
        let fact = serde_json::to_value(&event.payload).map_err(|error| error.to_string())?;
        let starter = Starter {
            trigger: Some(SCHEDULE.to_owned()),
            fact: Some(fact),
            event: Some((event.stream.clone(), i64::try_from(event.ts).unwrap_or(0))),
            unattended: true,
        };
        if running(&id, format!("{}~{id}", event.id), starter).is_err() {
            eprintln!("a workflow wasn't started by its schedule");
        }
        Ok(())
    }

    fn turn_finished(&mut self, event: Event<TurnFinished>) -> Result<(), String> {
        prompting::hear(&event.stream);
        self.heard(TURN_FINISHED, &event)
    }

    fn block_finished(&mut self, event: Event<BlockFinished>) -> Result<(), String> {
        self.heard(BLOCK_FINISHED, &event)
    }

    fn branch_changed(&mut self, event: Event<BranchChanged>) -> Result<(), String> {
        self.heard(BRANCH_CHANGED, &event)
    }

    fn signal_raised(&mut self, event: Event<SignalRaised>) -> Result<(), String> {
        self.heard(SIGNAL_RAISED, &event)
    }

    fn todo_added(&mut self, event: Event<TodoAdded>) -> Result<(), String> {
        self.heard(TODO_ADDED, &event)
    }

    fn todo_done(&mut self, event: Event<TodoDone>) -> Result<(), String> {
        self.heard(TODO_DONE, &event)
    }

    fn task_moved(&mut self, event: Event<TaskMoved>) -> Result<(), String> {
        self.heard(TASK_MOVED, &event)
    }
}
