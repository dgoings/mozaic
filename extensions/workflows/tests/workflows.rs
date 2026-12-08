#[allow(dead_code)]
mod mozaic_workflows {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use mozaic_attention::{Severity, Signals};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;
use mozaic_workflows::{
    Outcome, PACKAGE, Remove, Restore, RunFinished, RunNow, RunStarted, Runs, Save, Switch,
    Workflow, WorkflowPaused, Workflows,
};
use serde_json::{Value, json};

const A: &str = "terminal:a";
const ATTENTION: &str = mozaic_attention::PACKAGE;

fn rig() -> Rig {
    Rig::new(&[
        "extensions/workflows",
        "extensions/attention",
        "extensions/catalog",
    ])
}

fn workflow(id: &str, name: &str, steps: Value) -> Workflow {
    serde_json::from_value(json!({
        "id": id, "name": name, "version": 0, "when": {"_tag": "manual"},
        "steps": steps, "on": false
    }))
    .unwrap()
}

fn ok<T>(reply: WitResult<T, String>) -> T {
    match reply {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("refused: {value}"),
    }
}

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
    json!({"_tag": "signal", "severity": "warn", "title": "Finished, step one said {{steps.1.reply}}"})
}

fn offering(pkg: &str, requests: &[&str]) -> mozaic_catalog::Extension {
    let requests: Vec<Value> = requests
        .iter()
        .map(|name| json!({"name": name, "doc": null}))
        .collect();
    serde_json::from_value(json!({
        "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
        "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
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
                offering(PACKAGE, &["save", "switch", "remove", "restore", "run-now"]),
                offering(ATTENTION, &["raise", "clear", "dismiss"]),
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
            .any(|title| title.starts_with("Finished, step one said {")),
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
fn save_refuses_what_cannot_run_yet_and_a_request_nobody_offers() {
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
    let prompt = json!({"_tag": "prompt", "text": "x", "folder": "/", "provider": null});
    assert!(
        refused(rig.request(
            A,
            &Save {
                workflow: workflow("a", "A", json!([prompt]))
            }
        ))
        .contains("prompts an agent")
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
