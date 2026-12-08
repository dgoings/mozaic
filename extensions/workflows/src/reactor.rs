use mozaic_attention::{Action, Clear, Raise, Severity};
use mozaic_catalog::{Extension, Installed};
use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event};

use crate::guard::Admit;
use crate::limits::{MOST_STARTS, MOST_WORKFLOWS};
use crate::mozaic_workflows::{
    Import, ImportReply, Listed, OpenRuns, Outcome, PACKAGE, Reactor, Remove, RemoveReply, Restore,
    RestoreReply, RunNow, RunNowReply, RunStarted, Save, SaveReply, Switch, SwitchReply, Version,
    Workflow, WorkflowPaused, WorkflowRemoved, WorkflowSaved, WorkflowSwitched, Workflows,
};
use crate::run::{self, Queued};
use crate::time::now_ms;
use crate::{backup, clean};

const ATTENTION: &str = mozaic_attention::PACKAGE;

#[derive(Default)]
pub struct Keeper;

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
        Ok(())
    }
}

fn listed() -> Result<Vec<Listed>, String> {
    mozaic_reactor::query(PACKAGE, &Workflows {})
}

fn live(listed: &[Listed], id: &str) -> Result<usize, String> {
    listed
        .iter()
        .position(|held| held.workflow.id == id && !held.removed)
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

fn store(given: Workflow, caused_by: &str) -> Result<String, String> {
    let given_id = clean::id(&given.id)?;
    let mut workflow = clean::workflow(given.clone(), &installed(&given)?)?;
    workflow.id = given_id.unwrap_or_else(|| caused_by.to_lowercase());
    let held = listed()?;
    match held.iter().find(|held| held.workflow.id == workflow.id) {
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
                return Ok(workflow.id);
            }
            workflow.version = held.workflow.version.saturating_add(1);
        }
        None if held.iter().filter(|held| !held.removed).count() >= MOST_WORKFLOWS => {
            return Err(format!(
                "{MOST_WORKFLOWS} workflows are saved already; remove one first"
            ));
        }
        None => workflow.version = 1,
    }
    keep(&workflow, caused_by);
    Ok(workflow.id)
}

fn switching(id: &str, on: bool, caused_by: &str) -> Result<(), String> {
    let held = listed()?;
    let held = &held[live(&held, id)?];
    let paused = held.paused.is_some();
    if held.workflow.on == on && !(on && paused) {
        return Ok(());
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
            key: paused_key(id),
        };
        mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(ATTENTION, &clear).await);
        });
    }
    Ok(())
}

fn paused_key(id: &str) -> String {
    format!("paused-{id}")
}

fn pause(workflow: &Workflow, caused_by: &str) {
    let why = format!("it started more than {MOST_STARTS} times in a minute");
    run::record(
        &WorkflowPaused {
            id: workflow.id.clone(),
            why: why.clone(),
        },
        caused_by,
    );
    for waiting in run::take_waiting(&workflow.id) {
        run::finish(
            &waiting.run,
            Outcome::Skipped {
                value: "paused".to_owned(),
            },
        );
    }
    let raise = Raise {
        key: paused_key(&workflow.id),
        severity: Severity::Warn,
        title: format!("{} was paused: {why}", workflow.name),
        panel: None,
        workspace: None,
        actions: vec![Action {
            label: "Resume".to_owned(),
            strm: PACKAGE.to_owned(),
            request: format!("{PACKAGE}/switch"),
            payload: serde_json::json!({"id": workflow.id, "on": true}).to_string(),
        }],
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raise).await);
    });
}

fn running(id: &str, run: String) -> Result<String, String> {
    let held = listed()?;
    let held = &held[live(&held, id)?];
    let workflow = held.workflow.clone();
    if let Some(why) = &held.paused {
        return Err(format!(
            "{} is paused because {why}; switch it on to run it again",
            workflow.name
        ));
    }
    let queued = Queued {
        run: run.clone(),
        workflow: workflow.clone(),
        fact: None,
        event: None,
    };
    let started = || {
        run::record(
            &RunStarted {
                run: run.clone(),
                workflow: workflow.id.clone(),
                version: workflow.version,
                trigger: None,
            },
            &run,
        );
    };
    match run::admit(id, now_ms(), queued) {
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
            pause(&workflow, &run);
            Err(format!(
                "{} was paused because it started more than {MOST_STARTS} times in a minute; switch it on to run it again",
                workflow.name
            ))
        }
    }
}

fn restoring(id: &str, version: u32, caused_by: &str) -> Result<u32, String> {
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
    if !current.removed && same == current.workflow {
        return Ok(current.workflow.version);
    }
    keep(&restored, caused_by);
    Ok(restored.version)
}

fn answer<T: Send>(result: Result<T, String>) -> Answer<mozaic_wit_json::WitResult<T, String>> {
    Answer::Now(result.into())
}

impl Reactor for Keeper {
    fn save(&mut self, event: Event<Save>) -> Result<Answer<SaveReply>, String> {
        Ok(answer(store(event.payload.workflow, &event.id)))
    }

    fn switch(&mut self, event: Event<Switch>) -> Result<Answer<SwitchReply>, String> {
        let Switch { id, on } = event.payload;
        Ok(answer(switching(&id, on, &event.id)))
    }

    fn remove(&mut self, event: Event<Remove>) -> Result<Answer<RemoveReply>, String> {
        let id = event.payload.id;
        let done = listed().and_then(|held| {
            live(&held, &id)?;
            run::record(&WorkflowRemoved { id }, &event.id);
            Ok(())
        });
        Ok(answer(done))
    }

    fn restore(&mut self, event: Event<Restore>) -> Result<Answer<RestoreReply>, String> {
        let Restore { id, version } = event.payload;
        Ok(answer(restoring(&id, version, &event.id)))
    }

    fn run_now(&mut self, event: Event<RunNow>) -> Result<Answer<RunNowReply>, String> {
        Ok(answer(running(&event.payload.id, event.id)))
    }

    fn import(&mut self, event: Event<Import>) -> Result<Answer<ImportReply>, String> {
        let done =
            backup::read(&event.payload.file).and_then(|workflow| store(workflow, &event.id));
        Ok(answer(done))
    }
}
