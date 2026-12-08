use mozaic_ui::{
    Action, Block, EmptyState, Grouping, ListEntry, Listing, Row, SectionHeading, Tone,
};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::limits::{MOST_REMOVED, MOST_RUNS, MOST_STEPS, MOST_VERSIONS, MOST_WORKFLOWS};
use crate::mozaic_workflows::{
    Fold, HeldReply, Listed, OpenRunsReply, Outcome, PACKAGE, PanelReply, Run, RunFinished,
    RunPrompted, RunStarted, RunTerminalReply, RunsReply, ScheduleTrigger, StepFinished,
    StepResult, TerminalReply, Trigger, Upcasters, VersionReply, Weekday, Workflow, WorkflowPaused,
    WorkflowRemoved, WorkflowSaved, WorkflowSwitched, WorkflowTerminal, WorkflowsReply,
};

const NOTHING_SAVED: &str = "Ask your agent to save one with the workflows tool. Run now sends each step in order, and a run is recorded as it goes.";

#[derive(Clone, Serialize, Deserialize)]
struct Held {
    versions: Vec<Workflow>,
    removed_at: Option<u64>,
    paused: Option<String>,
    runs: Vec<Run>,
    #[serde(default)]
    terminal: Option<String>,
    #[serde(default)]
    prompted: Vec<(String, String)>,
}

impl Held {
    fn latest(&self) -> &Workflow {
        &self.versions[self.versions.len() - 1]
    }

    fn id(&self) -> &str {
        &self.latest().id
    }

    fn removed(&self) -> bool {
        self.removed_at.is_some()
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Workflows {
    held: Vec<Held>,
}

fn button(label: &str, request: &str, payload: serde_json::Value, confirm: Option<&str>) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: payload.to_string(),
        strm: None,
        confirm: confirm.map(str::to_owned),
    }
}

fn last_words(last: Option<&Run>) -> (Tone, String) {
    match last.map(|run| (&run.outcome, run)) {
        None => (Tone::Idle, "hasn't run yet".to_owned()),
        Some((None, _)) => (Tone::Info, "running".to_owned()),
        Some((Some(Outcome::Finished), _)) => (Tone::Ok, "finished".to_owned()),
        Some((Some(Outcome::Failed { value }), _)) => (Tone::Bad, format!("failed, {value}")),
        Some((Some(Outcome::Interrupted), _)) => (Tone::Warn, "interrupted".to_owned()),
        Some((Some(Outcome::Skipped { value }), _)) => (Tone::Idle, format!("skipped, {value}")),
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

fn listing(entries: Vec<ListEntry>) -> Block {
    Block::Listing(Listing {
        entries,
        grouping: Grouping::AsGiven,
        fold_in_front: false,
        empty: None,
        reorder: None,
        stacked: Some(true),
    })
}

fn heading(title: &str, count: usize) -> Block {
    Block::Section(SectionHeading {
        title: title.to_owned(),
        count: Some(count.to_string()),
        folds: None,
        closed: None,
        sort: None,
        actions: Vec::new(),
    })
}

fn day_words(days: &[Weekday]) -> String {
    let weekdays = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ];
    if days.is_empty() || days.len() == 7 {
        return "Every day".to_owned();
    }
    if days.len() == 5 && weekdays.iter().all(|day| days.contains(day)) {
        return "Weekdays".to_owned();
    }
    let short = |day: &Weekday| match day {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    };
    days.iter().map(short).collect::<Vec<_>>().join(", ")
}

fn trigger_words(when: &Trigger) -> String {
    match when {
        Trigger::Manual => "By hand".to_owned(),
        Trigger::Schedule {
            value: ScheduleTrigger::Daily(rule),
        } => format!("{} {}", day_words(&rule.days), rule.time),
        Trigger::Schedule {
            value: ScheduleTrigger::Every { value },
        } => format!("Every {value} minutes"),
        Trigger::Fact(fact) => format!(
            "When {}",
            fact.r#type
                .rsplit('/')
                .next()
                .unwrap_or(&fact.r#type)
                .replace('-', " ")
        ),
    }
}

fn live_row(held: &Held) -> ListEntry {
    let workflow = held.latest();
    let (mut tone, last) = last_words(held.runs.last());
    let state = match &held.paused {
        Some(why) => {
            tone = Tone::Warn;
            format!("Paused, {why}")
        }
        None if workflow.on => "On".to_owned(),
        None => "Off".to_owned(),
    };
    let steps = workflow.steps.len();
    let detail = format!(
        "{state} · {} · {steps} step{} · Last run: {last}",
        trigger_words(&workflow.when),
        if steps == 1 { "" } else { "s" }
    );
    let switch = match (&held.paused, workflow.on) {
        (Some(_), _) => button(
            "Resume",
            "switch",
            serde_json::json!({"id": workflow.id, "on": true}),
            None,
        ),
        (None, true) => button(
            "Turn off",
            "switch",
            serde_json::json!({"id": workflow.id, "on": false}),
            None,
        ),
        (None, false) => button(
            "Turn on",
            "switch",
            serde_json::json!({"id": workflow.id, "on": true}),
            None,
        ),
    };
    let actions = vec![
        button(
            "Run now",
            "run-now",
            serde_json::json!({"id": workflow.id}),
            None,
        ),
        switch,
        button(
            "Remove",
            "remove",
            serde_json::json!({"id": workflow.id}),
            Some("Remove this workflow? It stays under Removed, with every version."),
        ),
    ];
    entry(
        Row {
            tone: Some(tone),
            label: workflow.name.clone(),
            detail: Some(detail),
            panel: held
                .runs
                .last()
                .and_then(|run| held.prompted.iter().find(|(kept, _)| *kept == run.id))
                .map(|(_, panel)| panel.clone()),
        },
        actions,
        &workflow.id,
    )
}

fn removed_row(held: &Held) -> ListEntry {
    let workflow = held.latest();
    entry(
        Row {
            tone: Some(Tone::Idle),
            label: workflow.name.clone(),
            detail: Some(format!(
                "{} version{} kept",
                held.versions.len(),
                if held.versions.len() == 1 { "" } else { "s" }
            )),
            panel: None,
        },
        vec![button(
            "Restore",
            "restore",
            serde_json::json!({"id": workflow.id, "version": workflow.version}),
            None,
        )],
        &workflow.id,
    )
}

fn listed_of(held: &Held) -> Listed {
    Listed {
        workflow: held.latest().clone(),
        removed: held.removed(),
        versions: held.versions.iter().map(|kept| kept.version).collect(),
        paused: held.paused.clone(),
        last: held.runs.last().cloned(),
    }
}

impl Workflows {
    fn find_mut(&mut self, id: &str) -> Option<&mut Held> {
        self.held.iter_mut().find(|held| held.id() == id)
    }

    fn live(&self) -> usize {
        self.held.iter().filter(|held| !held.removed()).count()
    }

    fn forget_oldest_removed(&mut self) {
        while self.held.iter().filter(|held| held.removed()).count() > MOST_REMOVED {
            let oldest = self
                .held
                .iter()
                .enumerate()
                .filter_map(|(at, held)| held.removed_at.map(|when| (when, at)))
                .min();
            match oldest {
                Some((_, at)) => drop(self.held.remove(at)),
                None => break,
            }
        }
    }

    fn run_mut(&mut self, run: &str) -> Option<&mut Run> {
        self.held
            .iter_mut()
            .flat_map(|held| held.runs.iter_mut())
            .find(|held| held.id == run)
    }
}

impl Fold for Workflows {
    fn workflow_saved(&mut self, event: Event<WorkflowSaved>) -> Result<(), String> {
        let workflow = event.payload.workflow;
        if let Some(held) = self.find_mut(&workflow.id) {
            if held.latest().version >= workflow.version {
                return Ok(());
            }
            held.versions.push(workflow);
            if held.versions.len() > MOST_VERSIONS {
                held.versions.remove(0);
            }
            held.removed_at = None;
        } else if self.live() < MOST_WORKFLOWS {
            self.held.push(Held {
                versions: vec![workflow],
                removed_at: None,
                paused: None,
                runs: Vec::new(),
                terminal: None,
                prompted: Vec::new(),
            });
        }
        Ok(())
    }

    fn workflow_switched(&mut self, event: Event<WorkflowSwitched>) -> Result<(), String> {
        let WorkflowSwitched { id, on } = event.payload;
        if let Some(held) = self.find_mut(&id) {
            if let Some(latest) = held.versions.last_mut() {
                latest.on = on;
            }
            if on {
                held.paused = None;
            }
        }
        Ok(())
    }

    fn workflow_removed(&mut self, event: Event<WorkflowRemoved>) -> Result<(), String> {
        let ts = event.ts;
        if let Some(held) = self.find_mut(&event.payload.id) {
            held.removed_at = Some(ts);
        }
        self.forget_oldest_removed();
        Ok(())
    }

    fn workflow_paused(&mut self, event: Event<WorkflowPaused>) -> Result<(), String> {
        let WorkflowPaused { id, why } = event.payload;
        if let Some(held) = self.find_mut(&id) {
            held.paused = Some(why);
        }
        Ok(())
    }

    fn run_started(&mut self, event: Event<RunStarted>) -> Result<(), String> {
        let ts = event.ts;
        let RunStarted {
            run,
            workflow,
            version,
            trigger,
        } = event.payload;
        if let Some(held) = self.find_mut(&workflow) {
            held.runs.push(Run {
                id: run,
                workflow,
                version,
                trigger,
                started: U64(ts),
                steps: Vec::new(),
                outcome: None,
            });
            if held.runs.len() > MOST_RUNS {
                let at = held
                    .runs
                    .iter()
                    .position(|run| run.outcome.is_some())
                    .unwrap_or(0);
                held.runs.remove(at);
            }
        }
        Ok(())
    }

    fn step_finished(&mut self, event: Event<StepFinished>) -> Result<(), String> {
        let at = event.ts;
        let StepFinished {
            run,
            step,
            ok,
            reply,
        } = event.payload;
        if let Some(held) = self.run_mut(&run)
            && held.steps.len() < MOST_STEPS
        {
            held.steps.push(StepResult {
                step,
                ok,
                reply,
                at: U64(at),
            });
        }
        Ok(())
    }

    fn workflow_terminal(&mut self, event: Event<WorkflowTerminal>) -> Result<(), String> {
        let WorkflowTerminal { id, panel } = event.payload;
        if let Some(held) = self.find_mut(&id) {
            held.terminal = Some(panel);
        }
        Ok(())
    }

    fn run_prompted(&mut self, event: Event<RunPrompted>) -> Result<(), String> {
        let RunPrompted { run, panel } = event.payload;
        if let Some(held) = self
            .held
            .iter_mut()
            .find(|held| held.runs.iter().any(|kept| kept.id == run))
        {
            held.prompted.retain(|(kept, _)| *kept != run);
            held.prompted.push((run, panel));
            if held.prompted.len() > MOST_RUNS {
                held.prompted.remove(0);
            }
        }
        Ok(())
    }

    fn run_finished(&mut self, event: Event<RunFinished>) -> Result<(), String> {
        let RunFinished { run, outcome } = event.payload;
        if let Some(held) = self.run_mut(&run) {
            held.outcome = Some(outcome);
        }
        Ok(())
    }

    fn workflows(&self) -> WorkflowsReply {
        self.held.iter().map(listed_of).collect()
    }

    fn held(&self, id: String) -> HeldReply {
        self.held.iter().find(|held| held.id() == id).map(listed_of)
    }

    fn terminal(&self, id: String) -> TerminalReply {
        self.held
            .iter()
            .find(|held| held.id() == id)?
            .terminal
            .clone()
    }

    fn run_terminal(&self, run: String) -> RunTerminalReply {
        self.held
            .iter()
            .flat_map(|held| held.prompted.iter())
            .find(|(kept, _)| *kept == run)
            .map(|(_, panel)| panel.clone())
    }

    fn version(&self, id: String, version: u32) -> VersionReply {
        self.held
            .iter()
            .find(|held| held.id() == id)?
            .versions
            .iter()
            .find(|kept| kept.version == version)
            .cloned()
    }

    fn runs(&self, id: String) -> RunsReply {
        self.held
            .iter()
            .find(|held| held.id() == id)
            .map(|held| held.runs.clone())
            .unwrap_or_default()
    }

    fn open_runs(&self) -> OpenRunsReply {
        self.held
            .iter()
            .flat_map(|held| held.runs.iter())
            .filter(|run| run.outcome.is_none())
            .cloned()
            .collect()
    }

    fn panel(&self) -> PanelReply {
        let live: Vec<ListEntry> = self
            .held
            .iter()
            .filter(|held| !held.removed())
            .map(live_row)
            .collect();
        let removed: Vec<ListEntry> = self
            .held
            .iter()
            .filter(|held| held.removed())
            .map(removed_row)
            .collect();
        let mut blocks = Vec::new();
        if live.is_empty() {
            blocks.push(Block::Empty(EmptyState {
                icon: None,
                title: "No workflows".to_owned(),
                detail: Some(NOTHING_SAVED.to_owned()),
                action: None,
            }));
        } else {
            blocks.push(listing(live));
        }
        if !removed.is_empty() {
            blocks.push(heading("Removed", removed.len()));
            blocks.push(listing(removed));
        }
        blocks
    }
}

impl Upcasters for Workflows {}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Workflows> {
        mozaic_fold::folded!(Workflows, crate::mozaic_workflows)
    }

    fn workflow(id: &str, name: &str, version: u32) -> Value {
        json!({
            "id": id, "name": name, "version": version, "when": {"_tag": "manual"},
            "steps": [{"_tag": "signal", "severity": "info", "title": "Hi"}], "on": false
        })
    }

    fn save(folded: &mut Folded<Workflows>, id: &str, name: &str, version: u32) {
        folded.fold(
            "workflow-saved",
            json!({"workflow": workflow(id, name, version)}),
        );
    }

    fn listed(folded: &Folded<Workflows>) -> Value {
        serde_json::to_value(folded.state.workflows()).unwrap()
    }

    fn start(folded: &mut Folded<Workflows>, workflow: &str, run: &str) {
        folded.fold(
            "run-started",
            json!({"run": run, "workflow": workflow, "version": 1, "trigger": null}),
        );
    }

    fn end(folded: &mut Folded<Workflows>, run: &str, outcome: Value) {
        folded.fold("run-finished", json!({"run": run, "outcome": outcome}));
    }

    #[test]
    fn a_row_says_what_starts_the_workflow_and_a_prompted_run_opens_its_terminal() {
        let mut folded = folded();
        let mut saved_one = workflow("w", "Triage", 1);
        saved_one["when"] = json!({"_tag": "schedule", "value": {"_tag": "daily",
            "time": "07:00", "days": ["monday", "tuesday", "wednesday", "thursday", "friday"]}});
        folded.fold("workflow-saved", json!({"workflow": saved_one}));
        start(&mut folded, "w", "01R");
        folded.fold("run-prompted", json!({"run": "01R", "panel": "terminal:z"}));
        folded.fold(
            "workflow-terminal",
            json!({"id": "w", "panel": "terminal:z"}),
        );
        let panel = serde_json::to_value(folded.state.panel())
            .unwrap()
            .to_string();
        assert!(panel.contains("Weekdays 07:00"), "{panel}");
        assert!(panel.contains("terminal:z"), "{panel}");
        assert_eq!(
            folded.state.terminal("w".to_owned()),
            Some("terminal:z".to_owned())
        );
        assert_eq!(folded.state.terminal("other".to_owned()), None);
        assert!(folded.state.held("w".to_owned()).is_some());
        assert_eq!(
            folded.state.run_terminal("01R".to_owned()),
            Some("terminal:z".to_owned())
        );
        assert_eq!(folded.state.run_terminal("01X".to_owned()), None);
    }

    #[test]
    fn a_trigger_is_put_in_words_for_the_row() {
        assert_eq!(trigger_words(&Trigger::Manual), "By hand");
        let every: Trigger = serde_json::from_value(
            json!({"_tag": "schedule", "value": {"_tag": "every", "value": 30}}),
        )
        .unwrap();
        assert_eq!(trigger_words(&every), "Every 30 minutes");
        let fact: Trigger = serde_json::from_value(
            json!({"_tag": "fact", "type": "mozaic:workbook-board/task-moved", "conditions": []}),
        )
        .unwrap();
        assert_eq!(trigger_words(&fact), "When task moved");
        assert_eq!(day_words(&[Weekday::Monday, Weekday::Friday]), "Mon, Fri");
        assert_eq!(day_words(&[]), "Every day");
    }

    #[test]
    fn every_saved_version_is_kept_and_the_latest_is_the_workflow() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        save(&mut folded, "a", "Morning brief", 2);
        save(&mut folded, "a", "Morning brief", 2);
        save(&mut folded, "a", "Old", 1);
        let now = listed(&folded);
        assert_eq!(now.as_array().unwrap().len(), 1);
        assert_eq!(now[0]["workflow"]["name"], "Morning brief");
        assert_eq!(now[0]["versions"], json!([1, 2]));
        let first = serde_json::to_value(folded.state.version("a".to_owned(), 1)).unwrap();
        assert_eq!(first["name"], "Morning");
        assert!(folded.state.version("a".to_owned(), 3).is_none());
    }

    #[test]
    fn restoring_a_version_saves_it_again_as_a_new_one() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        save(&mut folded, "a", "Morning brief", 2);
        save(&mut folded, "a", "Morning", 3);
        let now = listed(&folded);
        assert_eq!(now[0]["workflow"]["name"], "Morning");
        assert_eq!(now[0]["versions"], json!([1, 2, 3]));
    }

    #[test]
    fn at_most_thirty_versions_are_kept_and_the_oldest_go_first() {
        let mut folded = folded();
        for version in 1..=35 {
            save(&mut folded, "a", "Morning", version);
        }
        let versions = listed(&folded)[0]["versions"].clone();
        assert_eq!(versions.as_array().unwrap().len(), 30);
        assert_eq!(versions[0], 6);
        assert_eq!(versions[29], 35);
    }

    #[test]
    fn a_removed_workflow_moves_to_removed_and_saving_it_again_brings_it_back() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        save(&mut folded, "b", "Wrap up", 1);
        folded.fold("workflow-removed", json!({"id": "a"}));
        assert_eq!(listed(&folded)[0]["removed"], true);
        let panel = serde_json::to_value(folded.state.panel())
            .unwrap()
            .to_string();
        assert!(panel.contains("Removed") && panel.contains("Restore"));
        assert!(panel.contains("Wrap up") && panel.contains("Run now"));
        save(&mut folded, "a", "Morning", 2);
        let now = listed(&folded);
        assert_eq!(now[0]["removed"], false);
        assert_eq!(now[0]["versions"], json!([1, 2]));
        let panel = serde_json::to_value(folded.state.panel())
            .unwrap()
            .to_string();
        assert!(!panel.contains("Restore"));
    }

    #[test]
    fn no_more_than_twenty_removed_are_remembered_and_fifty_workflows_kept() {
        let mut folded = folded();
        for number in 0..55 {
            save(&mut folded, &format!("w{number}"), "x", 1);
        }
        assert_eq!(listed(&folded).as_array().unwrap().len(), 50);
        for number in 0..25 {
            folded.fold("workflow-removed", json!({"id": format!("w{number}")}));
        }
        let now = listed(&folded);
        assert_eq!(now.as_array().unwrap().len(), 45);
        assert_eq!(
            now.as_array()
                .unwrap()
                .iter()
                .filter(|held| held["removed"] == true)
                .count(),
            20
        );
    }

    #[test]
    fn only_the_latest_twenty_runs_are_kept_and_an_open_one_is_not_dropped_for_them() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        start(&mut folded, "a", "open");
        for number in 0..25 {
            let run = format!("r{number}");
            start(&mut folded, "a", &run);
            end(
                &mut folded,
                &run,
                json!({"_tag": "skipped", "value": "busy"}),
            );
        }
        let runs = serde_json::to_value(folded.state.runs("a".to_owned())).unwrap();
        assert_eq!(runs.as_array().unwrap().len(), 20);
        assert_eq!(runs[0]["id"], "open");
        assert_eq!(runs[19]["id"], "r24");
    }

    #[test]
    fn open_runs_are_listed_until_an_interruption_ends_them() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        save(&mut folded, "b", "Wrap up", 1);
        start(&mut folded, "a", "r1");
        start(&mut folded, "b", "r2");
        end(&mut folded, "r2", json!({"_tag": "finished"}));
        let open = serde_json::to_value(folded.state.open_runs()).unwrap();
        assert_eq!(open.as_array().unwrap().len(), 1);
        assert_eq!(open[0]["id"], "r1");
        end(&mut folded, "r1", json!({"_tag": "interrupted"}));
        assert!(folded.state.open_runs().is_empty());
        let now = listed(&folded);
        assert_eq!(now[0]["last"]["outcome"]["_tag"], "interrupted");
        assert!(
            serde_json::to_string(&folded.state.panel())
                .unwrap()
                .contains("interrupted")
        );
    }

    #[test]
    fn steps_are_kept_on_their_run_and_a_pause_ends_when_the_workflow_is_switched_on() {
        let mut folded = folded();
        save(&mut folded, "a", "Morning", 1);
        start(&mut folded, "a", "r1");
        folded.fold(
            "step-finished",
            json!({"run": "r1", "step": 1, "ok": true, "reply": "raised"}),
        );
        folded.fold(
            "workflow-paused",
            json!({"id": "a", "why": "it started too often"}),
        );
        let runs = serde_json::to_value(folded.state.runs("a".to_owned())).unwrap();
        assert_eq!(runs[0]["steps"][0]["reply"], "raised");
        assert_eq!(listed(&folded)[0]["paused"], "it started too often");
        let panel = serde_json::to_value(folded.state.panel())
            .unwrap()
            .to_string();
        assert!(panel.contains("Paused, it started too often") && panel.contains("Resume"));
        folded.fold("workflow-switched", json!({"id": "a", "on": true}));
        assert_eq!(listed(&folded)[0]["paused"], Value::Null);
        assert_eq!(listed(&folded)[0]["workflow"]["on"], true);
    }
}
