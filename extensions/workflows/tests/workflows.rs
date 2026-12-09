#[allow(dead_code)]
mod mozaic_workflows {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use mozaic_attention::{Severity, SignalRaised, Signals};
use mozaic_schedules::{Fire, ScheduleFired, Schedules};
use mozaic_terminal::BlockFinished;
use mozaic_test::Rig;
use mozaic_wit_json::{U64, WitResult};
use mozaic_workflows::{
    AddStep, Clock, DraftWhen, Drafted, Edit, Open, Opened, Outcome, PACKAGE, Remove, RemoveStep,
    RequestChoices, Restore, RunFinished, RunNow, RunStarted, Runs, Save, StepKind, Switch,
    WhenKind, Workflow, WorkflowPaused, Workflows,
};
use serde_json::{Value, json};
use std::time::Duration;

const A: &str = "terminal:a";
const ATTENTION: &str = mozaic_attention::PACKAGE;
const SCHEDULES: &str = mozaic_schedules::PACKAGE;

fn rig() -> Rig {
    Rig::new(&[
        "extensions/workflows",
        "extensions/attention",
        "extensions/catalog",
        "extensions/schedules",
        "extensions/terminal",
    ])
}

fn workflow(id: &str, name: &str, steps: Value) -> Workflow {
    serde_json::from_value(json!({
        "id": id, "name": name, "version": 0, "when": {"_tag": "manual"},
        "steps": steps, "on": false
    }))
    .unwrap()
}

#[track_caller]
fn ok<T>(reply: WitResult<T, String>) -> T {
    match reply {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("refused: {value}"),
    }
}

#[track_caller]
fn refused<T>(reply: WitResult<T, String>) -> String {
    match reply {
        WitResult::Ok { .. } => panic!("it was accepted"),
        WitResult::Err { value } => value,
    }
}

fn saved(rig: &Rig, workflow: Workflow) -> String {
    ok(rig.request(A, &Save { workflow }))
}

fn raise_step() -> Value {
    json!({
        "_tag": "request", "stream": ATTENTION, "type": "mozaic:attention/raise",
        "args": r#"{"key":"from-workflow","severity":"info","title":"Sent by {{workflow.name}}","panel":null,"workspace":null,"actions":[]}"#
    })
}

fn signal_step() -> Value {
    json!({"_tag": "signal", "severity": "warn", "title": "Finished at {{now}}"})
}

fn offering(pkg: &str, requests: &[&str], facts: &[&str]) -> mozaic_catalog::Extension {
    let named = |names: &[&str]| -> Vec<Value> {
        names
            .iter()
            .map(|name| json!({"name": name, "doc": null}))
            .collect()
    };
    let (requests, facts) = (named(requests), named(facts));
    serde_json::from_value(json!({
        "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
        "replacesShipped": false, "folder": "/x", "reactor": true, "facts": facts,
        "requests": requests, "queries": [], "hears": [], "settings": false,
        "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
    }))
    .unwrap()
}

fn wait_installed(rig: &Rig) {
    rig.log(
        mozaic_catalog::PACKAGE,
        &mozaic_catalog::ExtensionsLoaded {
            extensions: vec![
                offering(
                    PACKAGE,
                    &["save", "switch", "remove", "restore", "run-now"],
                    &[],
                ),
                offering(
                    ATTENTION,
                    &["raise", "clear", "dismiss"],
                    &["signal-raised"],
                ),
                offering("mozaic:terminal", &["run"], &["block-finished"]),
                offering("mozaic:todo", &["add"], &["todo-added"]),
                offering(SCHEDULES, &["set", "remove"], &["schedule-fired"]),
            ],
        },
    );
    mozaic_test::until("catalog listing workflows", || {
        let installed = rig.query(mozaic_catalog::PACKAGE, &mozaic_catalog::Installed {});
        installed
            .iter()
            .any(|extension| extension.pkg == PACKAGE)
            .then_some(())
    });
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_manual_workflow_runs_from_run_now_sends_its_request_and_raises_its_signal() {
    let rig = rig();
    wait_installed(&rig);
    let id = saved(
        &rig,
        workflow(
            "brief",
            "Morning brief",
            json!([raise_step(), signal_step()]),
        ),
    );
    let run = ok(rig.request(A, &RunNow { id: id.clone() }));
    let finished = rig.wait_for::<RunFinished>(PACKAGE, |finished| finished.run == run);
    assert_eq!(finished.outcome, Outcome::Finished);
    let runs = rig.query(PACKAGE, &Runs { id: id.clone() });
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].steps.len(), 2);
    assert!(runs[0].steps.iter().all(|step| step.ok));
    assert!(runs[0].trigger.is_none() && runs[0].version == 1);
    let signals = rig.query(ATTENTION, &Signals {});
    let titles: Vec<&str> = signals.iter().map(|signal| signal.title.as_str()).collect();
    assert!(titles.contains(&"Sent by Morning brief"), "{titles:?}");
    assert!(
        titles
            .iter()
            .any(|title| title.starts_with("Finished at 2")),
        "{titles:?}"
    );
    assert!(
        signals
            .iter()
            .any(|signal| matches!(signal.severity, Severity::Warn))
    );
    let backup = rig.dir().join("config/workflows/brief.json");
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&backup).unwrap()).unwrap();
    assert_eq!(on_disk["name"], "Morning brief");
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn removing_keeps_every_version_and_restore_brings_a_workflow_and_each_version_back() {
    let rig = rig();
    wait_installed(&rig);
    let id = saved(&rig, workflow("w", "First name", json!([signal_step()])));
    assert_eq!(
        saved(&rig, workflow("w", "Second name", json!([signal_step()]))),
        id
    );
    assert_eq!(
        saved(&rig, workflow("w", "Second name", json!([signal_step()]))),
        id
    );
    ok(rig.request(A, &Remove { id: id.clone() }));
    let listed = rig.query(PACKAGE, &Workflows {});
    assert!(listed[0].removed && listed[0].versions == [1, 2]);
    assert!(refused(rig.request(A, &RunNow { id: id.clone() })).contains("no workflow has the id"));
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: workflow("w", "x", json!([signal_step()]))
            }
        ))
        .contains("was removed")
    );
    assert_eq!(
        ok(rig.request(
            A,
            &Restore {
                id: id.clone(),
                version: 1
            }
        )),
        3
    );
    let listed = rig.query(PACKAGE, &Workflows {});
    assert!(!listed[0].removed);
    assert_eq!(listed[0].workflow.name, "First name");
    assert_eq!(listed[0].versions, [1, 2, 3]);
    assert!(refused(rig.request(A, &Restore { id, version: 9 })).contains("isn't kept"));
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn save_refuses_a_request_nobody_offers_an_unattended_request_and_a_reply_in_a_title() {
    let rig = rig();
    wait_installed(&rig);
    let nobody = json!({"_tag": "request", "stream": "mozaic:x", "type": "mozaic:nobody/does", "args": "{}"});
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: workflow("a", "A", json!([nobody]))
            }
        ))
        .contains("no installed extension offers")
    );
    let clear = json!({"_tag": "request", "stream": ATTENTION, "type": "mozaic:attention/clear", "args": "{}"});
    let every = json!({"_tag": "schedule", "value": {"_tag": "every", "value": 30}});
    let mut unattended = workflow("a", "A", json!([clear]));
    unattended.when = serde_json::from_value(every).unwrap();
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: unattended
            }
        ))
        .contains("only Run now")
    );
    let reply_title =
        json!({"_tag": "signal", "severity": "info", "title": "Said {{steps.1.reply}}"});
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: workflow("a", "A", json!([reply_title]))
            }
        ))
        .contains("can't hold")
    );
    let six = json!([
        signal_step(),
        signal_step(),
        signal_step(),
        signal_step(),
        signal_step(),
        signal_step()
    ]);
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: workflow("a", "A", six)
            }
        ))
        .contains("at most 5")
    );
    assert!(rig.query(PACKAGE, &Workflows {}).is_empty());
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_workflow_that_triggers_itself_is_paused_after_six_starts_and_resumes_when_switched_on() {
    let rig = rig();
    wait_installed(&rig);
    let again = json!({
        "_tag": "request", "stream": PACKAGE, "type": "mozaic:workflows/run-now",
        "args": r#"{"id":"loop"}"#
    });
    let id = saved(&rig, workflow("loop", "Loop", json!([again])));
    ok(rig.request(A, &RunNow { id: id.clone() }));
    let paused = rig.wait_for::<WorkflowPaused>(PACKAGE, |paused| paused.id == id);
    assert!(paused.why.contains("more than 6 times in a minute"));
    let started = rig.facts::<RunStarted>(PACKAGE);
    assert!(started.len() <= 6, "{} runs started", started.len());
    let listed = rig.query(PACKAGE, &Workflows {});
    assert!(listed[0].paused.is_some());
    let signal = mozaic_test::until("the Resume signal", || {
        rig.query(ATTENTION, &Signals {})
            .into_iter()
            .find(|signal| signal.title.contains("was paused"))
    });
    assert!(signal.actions.iter().any(|action| action.label == "Resume"));
    assert!(refused(rig.request(A, &RunNow { id: id.clone() })).contains("is paused"));
    ok(rig.request(
        A,
        &Switch {
            id: id.clone(),
            on: true,
        },
    ));
    assert!(rig.query(PACKAGE, &Workflows {})[0].paused.is_none());
}

fn failing_command(rig: &Rig, stream: &str, exit_code: i32) {
    rig.log(
        stream,
        &BlockFinished {
            block: None,
            exit_code: Some(exit_code),
            duration_ms: U64(40),
            lines: 3,
            dropped: 0,
            pages: Vec::new(),
        },
    );
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_failing_command_in_a_terminal_starts_the_workflow_that_raises_a_signal_and_a_passing_one_does_not()
 {
    let rig = rig();
    wait_installed(&rig);
    let mut failing = workflow(
        "when-it-fails",
        "When a command fails",
        json!([{"_tag": "signal", "severity": "bad", "title": "A command failed with exit code {{fact.exitCode}} in {{event.stream}}"}]),
    );
    failing.on = true;
    failing.when = serde_json::from_value(json!({
        "_tag": "fact", "type": "mozaic:terminal/block-finished",
        "conditions": [{"path": "exitCode", "op": "notEquals", "value": "0"}]
    }))
    .unwrap();
    let id = saved(&rig, failing);
    failing_command(&rig, "terminal:ok", 0);
    failing_command(&rig, "terminal:build", 2);
    let started = rig.wait_for::<RunStarted>(PACKAGE, |started| started.workflow == id);
    assert_eq!(
        started.trigger.as_deref(),
        Some("mozaic:terminal/block-finished")
    );
    rig.wait_for::<RunFinished>(PACKAGE, |finished| finished.run == started.run);
    let signals = rig.query(ATTENTION, &Signals {});
    let titles: Vec<&str> = signals.iter().map(|signal| signal.title.as_str()).collect();
    assert!(
        titles.contains(&"A command failed with exit code 2 in terminal:build"),
        "{titles:?}"
    );
    assert_eq!(rig.facts::<RunStarted>(PACKAGE).len(), 1);
    assert!(titles.iter().all(|title| !title.contains("exit code 0")));
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_schedule_trigger_sets_its_schedule_one_fire_starts_it_once_and_turning_it_off_removes_it() {
    let rig = rig();
    wait_installed(&rig);
    let mut morning = workflow("morning", "Morning", json!([signal_step()]));
    morning.on = true;
    morning.when = serde_json::from_value(json!({
        "_tag": "schedule", "value": {"_tag": "every", "value": 30}
    }))
    .unwrap();
    let id = saved(&rig, morning);
    let set = mozaic_test::until("the schedule set for the workflow", || {
        let schedules = rig.query(SCHEDULES, &Schedules {});
        schedules
            .into_iter()
            .find(|scheduled| scheduled.schedule.id == "workflow-morning")
    });
    assert_eq!(set.schedule.name, "Morning");
    let fired = |due: u64| {
        rig.log(
            SCHEDULES,
            &ScheduleFired {
                id: "workflow-morning".to_owned(),
                fire: Fire {
                    due: U64(due),
                    at: U64(due),
                    late: false,
                },
            },
        )
    };
    fired(1_000);
    fired(1_000);
    fired(2_000);
    let first = rig.wait_for::<RunStarted>(PACKAGE, |started| started.workflow == id);
    assert_eq!(first.trigger.as_deref(), Some("schedule"));
    rig.wait_for::<RunFinished>(PACKAGE, |finished| finished.run == first.run);
    mozaic_test::until("the second due time's run", || {
        (rig.facts::<RunStarted>(PACKAGE).len() == 2).then_some(())
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(rig.facts::<RunStarted>(PACKAGE).len(), 2);
    ok(rig.request(
        A,
        &Switch {
            id: id.clone(),
            on: false,
        },
    ));
    mozaic_test::until("the schedule removed", || {
        rig.query(SCHEDULES, &Schedules {}).is_empty().then_some(())
    });
    let before = rig.facts::<RunStarted>(PACKAGE).len();
    fired(3_000);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(rig.facts::<RunStarted>(PACKAGE).len(), before);
}

fn on_failure(id: &str, steps: Value) -> Workflow {
    let mut triggered = workflow(id, id, steps);
    triggered.on = true;
    triggered.when = serde_json::from_value(json!({
        "_tag": "fact", "type": "mozaic:terminal/block-finished", "conditions": []
    }))
    .unwrap();
    triggered
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn twenty_starts_a_minute_across_workflows_pause_the_triggered_ones_with_one_signal() {
    let rig = rig();
    wait_installed(&rig);
    for name in ["a", "b", "c", "d"] {
        saved(&rig, on_failure(name, json!([signal_step()])));
    }
    for _ in 0..6 {
        failing_command(&rig, "terminal:t", 1);
    }
    let signal = mozaic_test::until("the cap's signal", || {
        rig.query(ATTENTION, &Signals {})
            .into_iter()
            .find(|signal| {
                signal
                    .title
                    .contains("paused starts by schedules and facts")
            })
    });
    assert!(matches!(signal.severity, Severity::Warn));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let started = rig.facts::<RunStarted>(PACKAGE).len();
    assert!(started <= 20, "{started} runs started");
    let capped: Vec<_> = rig
        .query(ATTENTION, &Signals {})
        .into_iter()
        .filter(|signal| {
            signal
                .title
                .contains("paused starts by schedules and facts")
        })
        .collect();
    assert_eq!(capped.len(), 1);
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_signal_a_workflow_raised_never_starts_a_workflow_but_one_from_elsewhere_does() {
    let rig = rig();
    wait_installed(&rig);
    let mut hears = workflow(
        "hears",
        "Hears signals",
        json!([{"_tag": "request", "stream": "mozaic:todo", "type": "mozaic:todo/add", "args": "{}"}]),
    );
    hears.on = true;
    hears.when = serde_json::from_value(json!({
        "_tag": "fact", "type": "mozaic:attention/signal-raised", "conditions": []
    }))
    .unwrap();
    saved(&rig, hears);
    let raiser = saved(&rig, workflow("raiser", "Raiser", json!([signal_step()])));
    let run = ok(rig.request(A, &RunNow { id: raiser }));
    rig.wait_for::<RunFinished>(PACKAGE, |finished| finished.run == run);
    mozaic_test::until("the raised signal", || {
        (!rig.query(ATTENTION, &Signals {}).is_empty()).then_some(())
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        rig.facts::<RunStarted>(PACKAGE)
            .iter()
            .all(|started| started.workflow != "hears")
    );
    rig.log(
        ATTENTION,
        &SignalRaised {
            source: "mozaic:agent".to_owned(),
            key: "k".to_owned(),
            severity: Severity::Info,
            title: "From the agent".to_owned(),
            panel: None,
            workspace: None,
            actions: Vec::new(),
        },
    );
    rig.wait_for::<RunStarted>(PACKAGE, |started| started.workflow == "hears");
}

fn edit(fields: Value) -> Edit {
    let mut all = json!({"id": ""});
    all.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    serde_json::from_value(all).unwrap()
}

fn morning_form() -> Edit {
    edit(json!({
        "name": "Morning triage", "time": "07:00",
        "days": ["monday", "tuesday", "wednesday", "thursday", "friday"],
        "prompt1": "Triage my day", "folder1": "/Users/me/work", "provider1": ""
    }))
}

fn add(kind: StepKind) -> AddStep {
    AddStep {
        kind,
        request: None,
    }
}

fn add_request(request: &str) -> AddStep {
    AddStep {
        kind: StepKind::Request,
        request: Some(request.to_owned()),
    }
}

fn open(id: Option<&str>) -> Open {
    Open {
        id: id.map(str::to_owned),
    }
}

fn steps_in_draft(rig: &Rig) -> usize {
    rig.query(PACKAGE, &Drafted { id: String::new() })
        .steps
        .len()
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn the_forms_make_the_morning_triage_workflow_and_save_changes_as_new_versions() {
    let rig = rig();
    wait_installed(&rig);
    ok(rig.request(A, &open(Some(""))));
    assert_eq!(rig.query(PACKAGE, &Opened {}), Some(String::new()));
    ok(rig.request(
        A,
        &DraftWhen {
            when: WhenKind::Schedule,
        },
    ));
    ok(rig.request(A, &add(StepKind::Prompt)));
    let draft = rig.query(PACKAGE, &Drafted { id: String::new() });
    assert_eq!(draft.when, WhenKind::Schedule);
    assert_eq!(draft.steps.len(), 1);
    let id = ok(rig.request(A, &morning_form()));
    assert_eq!(rig.query(PACKAGE, &Opened {}), Some(id.clone()));
    let listed = rig.query(PACKAGE, &Workflows {});
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].workflow.name, "Morning triage");
    assert_eq!(listed[0].workflow.version, 1);
    assert!(!listed[0].workflow.on);
    assert_eq!(steps_in_draft(&rig), 0);
    let again = Edit {
        id: id.clone(),
        ..morning_form()
    };
    assert_eq!(ok(rig.request(A, &again)), id);
    assert_eq!(rig.query(PACKAGE, &Workflows {})[0].workflow.version, 1);
    let renamed = Edit {
        id: id.clone(),
        name: Some("Morning triage v2".to_owned()),
        ..morning_form()
    };
    assert_eq!(ok(rig.request(A, &renamed)), id);
    assert_eq!(rig.query(PACKAGE, &Workflows {})[0].versions, [1, 2]);
    ok(rig.request(
        A,
        &Restore {
            id: id.clone(),
            version: 1,
        },
    ));
    let listed = rig.query(PACKAGE, &Workflows {});
    assert_eq!(listed[0].workflow.name, "Morning triage");
    assert_eq!(listed[0].versions, [1, 2, 3]);
    ok(rig.request(A, &open(None)));
    assert_eq!(rig.query(PACKAGE, &Opened {}), None);
    assert!(refused(rig.request(A, &open(Some("gone")))).contains("no workflow has the id"));
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn the_forms_say_what_save_refuses_and_do_not_offer_it() {
    let rig = rig();
    wait_installed(&rig);
    assert!(refused(rig.request(A, &add(StepKind::Signal))).contains("pick a workflow"));
    ok(rig.request(A, &open(Some(""))));
    let names = |rig: &Rig| -> Vec<String> {
        let entries = ok(rig.request(A, &RequestChoices {}));
        entries.iter().map(|entry| entry.label.clone()).collect()
    };
    assert_eq!(
        names(&rig),
        ["attention", "schedules", "terminal", "todo", "workflows"]
    );
    ok(rig.request(
        A,
        &DraftWhen {
            when: WhenKind::Event,
        },
    ));
    assert_eq!(names(&rig), ["attention", "todo", "workflows"]);
    assert!(
        refused(rig.request(A, &add_request("mozaic:terminal/run")))
            .contains("only Run now can start")
    );
    assert!(
        refused(rig.request(A, &add_request("mozaic:workflows/save")))
            .contains("only you can save")
    );
    for _ in 0..5 {
        ok(rig.request(A, &add(StepKind::Signal)));
    }
    assert!(refused(rig.request(A, &add(StepKind::Signal))).contains("at most 5"));
    for _ in 0..5 {
        ok(rig.request(A, &RemoveStep {}));
    }
    assert!(refused(rig.request(A, &RemoveStep {})).contains("no step to remove"));
    ok(rig.request(
        A,
        &DraftWhen {
            when: WhenKind::Manual,
        },
    ));
    let nothing = edit(json!({"name": "Nothing"}));
    assert!(refused(rig.request(A, &nothing)).contains("at least one step"));
    ok(rig.request(A, &add_request("mozaic:terminal/run")));
    mozaic_test::until("the request step added", || {
        (steps_in_draft(&rig) == 1).then_some(())
    });
    assert!(
        refused(rig.request(
            A,
            &DraftWhen {
                when: WhenKind::Schedule
            }
        ))
        .contains("only Run now can start")
    );
    ok(rig.request(A, &RemoveStep {}));
    ok(rig.request(
        A,
        &DraftWhen {
            when: WhenKind::Schedule,
        },
    ));
    ok(rig.request(A, &add(StepKind::Prompt)));
    let both = edit(json!({
        "name": "x", "time": "07:00", "every": "30", "prompt1": "p", "folder1": "/a"
    }));
    assert!(refused(rig.request(A, &both)).contains("not both"));
    assert!(rig.query(PACKAGE, &Workflows {}).is_empty());
}

#[test]
#[ignore = "loads the built workflows extension, which the real tier builds"]
fn a_request_step_starts_with_its_requests_parameter_names_read_from_its_wit_and_the_zone_is_noted()
{
    let rig = rig();
    let mut todo = offering("mozaic:todo", &["add"], &["todo-added"]);
    todo.folder = format!("{}/../todo", env!("CARGO_MANIFEST_DIR"));
    rig.log(
        mozaic_catalog::PACKAGE,
        &mozaic_catalog::ExtensionsLoaded {
            extensions: vec![
                offering(PACKAGE, &["run-now"], &[]),
                offering(SCHEDULES, &["set", "remove"], &["schedule-fired"]),
                todo,
            ],
        },
    );
    mozaic_test::until("catalog listing todo", || {
        rig.query(mozaic_catalog::PACKAGE, &mozaic_catalog::Installed {})
            .iter()
            .any(|extension| extension.pkg == "mozaic:todo")
            .then_some(())
    });
    ok(rig.request(A, &open(Some(""))));
    ok(rig.request(A, &add_request("mozaic:todo/add")));
    let draft = mozaic_test::until("the request's parameters read", || {
        let draft = rig.query(PACKAGE, &Drafted { id: String::new() });
        (draft.steps.len() == 1).then_some(draft)
    });
    let args: Value = serde_json::from_str(draft.steps[0].args.as_deref().unwrap()).unwrap();
    assert!(args.as_object().unwrap().contains_key("text"), "{args}");
    let offset = mozaic_test::until("the time zone noted", || {
        if let Some(process) = rig.spawned_within(Duration::from_millis(200)) {
            assert_eq!(process.program, "/bin/date");
            process.send_line("-0500");
            process.exit(Some(0));
        }
        rig.query(PACKAGE, &Clock {})
    });
    assert_eq!(offset, -300);
}
