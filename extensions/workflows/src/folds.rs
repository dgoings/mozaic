use mozaic_ui::Block;
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::draft;
use crate::limits::{MOST_REMOVED, MOST_RUNS, MOST_STEPS, MOST_VERSIONS, MOST_WORKFLOWS};
use crate::mozaic_workflows::{
    AppReply, ClockNoted, ClockReply, Draft, DraftChanged, DraftDropped, DraftedReply, Fold,
    HeldReply, Here, Listed, NotedTriggersReply, OpenRunsReply, OpenedReply, PanelReply, Run,
    RunFinished, RunPrompted, RunStarted, RunTerminalReply, RunsReply, StepFinished, StepResult,
    TerminalReply, TriggerDoc, TriggersNoted, Upcasters, VersionReply, Workflow, WorkflowOpened,
    WorkflowPaused, WorkflowRemoved, WorkflowSaved, WorkflowSwitched, WorkflowTerminal,
    WorkflowsReply,
};
use crate::page::{self, View};

#[derive(Clone, Serialize, Deserialize)]
pub struct Held {
    pub versions: Vec<Workflow>,
    pub removed_at: Option<u64>,
    pub paused: Option<String>,
    pub runs: Vec<Run>,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub prompted: Vec<(String, String)>,
}

impl Held {
    pub fn latest(&self) -> &Workflow {
        &self.versions[self.versions.len() - 1]
    }

    pub fn id(&self) -> &str {
        &self.latest().id
    }

    pub fn removed(&self) -> bool {
        self.removed_at.is_some()
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Workflows {
    held: Vec<Held>,
    #[serde(default)]
    opened: Option<String>,
    #[serde(default)]
    drafts: Vec<(String, Draft)>,
    #[serde(default)]
    triggers: Vec<TriggerDoc>,
    #[serde(default)]
    offset: Option<i32>,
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

fn folder_of(here: &Here) -> Option<String> {
    here.folders
        .as_ref()
        .and_then(|folders| folders.first().cloned())
        .or_else(|| {
            here.panels
                .iter()
                .filter_map(|panel| panel.folder.clone())
                .next()
        })
}

impl Workflows {
    fn draft_for(&self, id: &str) -> Draft {
        if let Some((_, draft)) = self.drafts.iter().find(|(kept, _)| kept == id) {
            return draft.clone();
        }
        match self
            .held
            .iter()
            .find(|held| !held.removed() && held.id() == id)
        {
            Some(held) => draft::of(held.latest()),
            None => draft::fresh(),
        }
    }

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

    fn drop_draft(&mut self, id: &str) {
        self.drafts.retain(|(kept, _)| kept != id);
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
            let id = workflow.id.clone();
            held.versions.push(workflow);
            if held.versions.len() > MOST_VERSIONS {
                held.versions.remove(0);
            }
            held.removed_at = None;
            self.drop_draft(&id);
        } else if self.live() < MOST_WORKFLOWS {
            self.drop_draft(&workflow.id);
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

    fn workflow_opened(&mut self, event: Event<WorkflowOpened>) -> Result<(), String> {
        self.opened = event.payload.id;
        Ok(())
    }

    fn draft_changed(&mut self, event: Event<DraftChanged>) -> Result<(), String> {
        let DraftChanged { id, draft } = event.payload;
        self.drop_draft(&id);
        self.drafts.push((id, draft));
        if self.drafts.len() > MOST_WORKFLOWS + 1 {
            self.drafts.remove(0);
        }
        Ok(())
    }

    fn draft_dropped(&mut self, event: Event<DraftDropped>) -> Result<(), String> {
        self.drop_draft(&event.payload.id);
        Ok(())
    }

    fn triggers_noted(&mut self, event: Event<TriggersNoted>) -> Result<(), String> {
        self.triggers = event.payload.triggers;
        Ok(())
    }

    fn clock_noted(&mut self, event: Event<ClockNoted>) -> Result<(), String> {
        self.offset = Some(event.payload.offset_minutes);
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

    fn opened(&self) -> OpenedReply {
        self.opened.clone()
    }

    fn drafted(&self, id: String) -> DraftedReply {
        self.draft_for(&id)
    }

    fn noted_triggers(&self) -> NotedTriggersReply {
        self.triggers.clone()
    }

    fn clock(&self) -> ClockReply {
        self.offset
    }

    fn panel(&self) -> PanelReply {
        self.app(Here {
            workspace: None,
            panels: Vec::new(),
            chosen: None,
            home: String::new(),
            folders: None,
        })
    }

    fn app(&self, here: Here) -> AppReply {
        let opened = self.opened.as_deref();
        let draft = self.draft_for(opened.unwrap_or_default());
        let view = View {
            held: &self.held,
            opened,
            draft: &draft,
            triggers: &self.triggers,
            offset: self.offset.unwrap_or(0),
            folder: folder_of(&here),
        };
        let blocks: Vec<Block> = page::blocks(&view);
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

    fn here() -> Here {
        serde_json::from_value(json!({
            "workspace": null, "panels": [], "chosen": null, "home": "/Users/me",
            "folders": ["/Users/me/work"]
        }))
        .unwrap()
    }

    fn panel_of(folded: &Folded<Workflows>) -> Vec<Block> {
        folded.state.app(here())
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
        let panel = serde_json::to_value(panel_of(&folded)).unwrap().to_string();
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
        let panel = serde_json::to_value(panel_of(&folded)).unwrap().to_string();
        assert!(panel.contains("Removed") && panel.contains("Restore"));
        assert!(panel.contains("Wrap up") && panel.contains("Run now"));
        save(&mut folded, "a", "Morning", 2);
        let now = listed(&folded);
        assert_eq!(now[0]["removed"], false);
        assert_eq!(now[0]["versions"], json!([1, 2]));
        let panel = serde_json::to_value(panel_of(&folded)).unwrap().to_string();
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
            serde_json::to_string(&panel_of(&folded))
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
        let panel = serde_json::to_value(panel_of(&folded)).unwrap().to_string();
        assert!(panel.contains("Paused, it started too often") && panel.contains("Resume"));
        folded.fold("workflow-switched", json!({"id": "a", "on": true}));
        assert_eq!(listed(&folded)[0]["paused"], Value::Null);
        assert_eq!(listed(&folded)[0]["workflow"]["on"], true);
    }

    fn blocks(folded: &Folded<Workflows>) -> Vec<Value> {
        serde_json::to_value(panel_of(folded))
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
    }

    fn tag_at(blocks: &[Value], tag: &str) -> Option<usize> {
        blocks.iter().position(|block| block["_tag"] == tag)
    }

    fn form_fields(blocks: &[Value]) -> Vec<String> {
        blocks[tag_at(blocks, "form").unwrap()]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field["name"].as_str().unwrap().to_owned())
            .collect()
    }

    fn field<'a>(blocks: &'a [Value], name: &str) -> &'a Value {
        blocks[tag_at(blocks, "form").unwrap()]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|field| field["name"] == name)
            .unwrap()
    }

    fn open(folded: &mut Folded<Workflows>, id: Value) {
        folded.fold("workflow-opened", json!({"id": id}));
    }

    fn morning(folded: &mut Folded<Workflows>) {
        let mut triage = workflow("morning", "Morning triage", 1);
        triage["when"] = json!({"_tag": "schedule", "value": {"_tag": "daily",
            "time": "07:00", "days": ["monday", "tuesday", "wednesday", "thursday", "friday"]}});
        triage["steps"] = json!([{"_tag": "prompt", "text": "Triage my day",
            "folder": "/Users/me/work", "provider": null}]);
        folded.fold("workflow-saved", json!({"workflow": triage}));
    }

    fn listing_rows(blocks: &[Value], after: &str) -> Vec<Value> {
        let at = blocks
            .iter()
            .position(|block| block["_tag"] == "section" && block["title"] == after)
            .unwrap();
        blocks[at + 1]["entries"].as_array().unwrap().clone()
    }

    #[test]
    fn the_list_says_when_each_workflow_starts_and_how_its_last_run_went_and_removed_ones_wait_to_be_restored()
     {
        let mut folded = folded();
        morning(&mut folded);
        save(&mut folded, "b", "Wrap up", 1);
        folded.fold("clock-noted", json!({"offsetMinutes": -300}));
        folded.fold("workflow-removed", json!({"id": "b"}));
        start(&mut folded, "morning", "r1");
        end(&mut folded, "r1", json!({"_tag": "finished"}));
        let blocks = blocks(&folded);
        let live = listing_rows(&blocks, "Workflows");
        assert_eq!(live.len(), 1);
        assert_eq!(live[0]["row"]["label"], "Morning triage");
        let detail = live[0]["row"]["detail"].as_str().unwrap();
        assert!(
            detail.contains("Weekdays 07:00") && detail.contains("Last run: finished"),
            "{detail}"
        );
        assert_eq!(live[0]["mark"], "done");
        assert_eq!(live[0]["badges"][0]["text"], "Off");
        let removed = listing_rows(&blocks, "Removed");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0]["row"]["label"], "Wrap up");
        assert_eq!(removed[0]["actions"][0]["label"], "Restore");
    }

    #[test]
    fn nothing_shows_beside_the_list_until_a_workflow_or_a_new_one_is_picked() {
        let mut folded = folded();
        morning(&mut folded);
        let closed = blocks(&folded);
        let split = tag_at(&closed, "split").unwrap();
        assert_eq!(closed[split]["chosen"], false);
        assert_eq!(closed[split + 1]["_tag"], "empty");
        open(&mut folded, json!("morning"));
        let picked = blocks(&folded);
        assert_eq!(picked[tag_at(&picked, "split").unwrap()]["chosen"], true);
        assert_eq!(field(&picked, "name")["value"], "Morning triage");
        open(&mut folded, json!(""));
        let fresh = blocks(&folded);
        let header = &fresh[tag_at(&fresh, "header").unwrap()];
        assert_eq!(header["title"], "New workflow");
        assert_eq!(field(&fresh, "name")["value"], "");
        open(&mut folded, json!("gone"));
        let missing = blocks(&folded);
        assert_eq!(missing[tag_at(&missing, "split").unwrap()]["chosen"], false);
    }

    #[test]
    fn the_form_keeps_its_place_and_its_save_button_while_the_list_and_the_steps_change() {
        let mut folded = folded();
        morning(&mut folded);
        save(&mut folded, "b", "Wrap up", 1);
        open(&mut folded, json!("morning"));
        let before = blocks(&folded);
        let place = tag_at(&before, "form").unwrap();
        let button = before[place]["buttons"].clone();
        folded.fold("workflow-removed", json!({"id": "b"}));
        let draft = |when: &str, steps: Value| json!({"id": "morning", "draft": {"when": when, "steps": steps}});
        folded.fold(
            "draft-changed",
            draft(
                "event",
                json!([{"kind": "prompt", "request": null, "args": null},
                {"kind": "signal", "request": null, "args": null}]),
            ),
        );
        folded.fold("clock-noted", json!({"offsetMinutes": 60}));
        let after = blocks(&folded);
        assert_eq!(tag_at(&after, "form"), Some(place));
        assert_eq!(after[place]["buttons"], button);
        open(&mut folded, json!(""));
        assert_eq!(tag_at(&blocks(&folded), "form"), Some(place));
    }

    #[test]
    fn the_form_asks_for_what_the_draft_has_and_starts_from_the_saved_workflow() {
        let mut folded = folded();
        morning(&mut folded);
        open(&mut folded, json!("morning"));
        let saved = blocks(&folded);
        assert_eq!(
            form_fields(&saved),
            [
                "name",
                "days",
                "time",
                "every",
                "prompt1",
                "folder1",
                "provider1"
            ]
        );
        assert_eq!(field(&saved, "time")["value"], "07:00");
        assert_eq!(
            field(&saved, "days")["value"],
            "[\"monday\",\"tuesday\",\"wednesday\",\"thursday\",\"friday\"]"
        );
        assert_eq!(field(&saved, "prompt1")["value"], "Triage my day");
        assert_eq!(field(&saved, "folder1")["value"], "/Users/me/work");
        folded.fold(
            "triggers-noted",
            json!({"triggers": [
                {"type": "mozaic:terminal/block-finished", "doc": "A command finished in a terminal. More words.",
                 "fields": ["exitCode"], "text": [], "offered": true},
                {"type": "mozaic:git/branch-changed", "doc": null, "fields": [], "text": [], "offered": false}
            ]}),
        );
        folded.fold(
            "draft-changed",
            json!({"id": "morning", "draft": {"when": "event", "steps": [
                {"kind": "request", "request": "mozaic:todo/add", "args": "{\n  \"text\": \"\"\n}"},
                {"kind": "signal", "request": null, "args": null}]}}),
        );
        let event = blocks(&folded);
        assert_eq!(
            form_fields(&event),
            [
                "name",
                "fact",
                "condition1",
                "condition2",
                "condition3",
                "args1",
                "severity2",
                "title2"
            ]
        );
        let options = field(&event, "fact")["input"]["value"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(options.len(), 1);
        assert_eq!(options[0]["label"], "A command finished in a terminal");
        assert_eq!(field(&event, "args1")["value"], "{\n  \"text\": \"\"\n}");
        assert_eq!(field(&event, "severity2")["value"], "info");
        let shape = &event[tag_at(&event, "split").unwrap() + 3];
        let rows = shape["entries"].as_array().unwrap();
        assert_eq!(rows[0]["controls"][0]["text"], "Event");
        assert_eq!(rows[1]["row"]["detail"], "Send mozaic:todo/add");
        let steps = rows.last().unwrap();
        assert_eq!(steps["controls"][0]["more"], "request-choices");
        assert_eq!(rows[2]["actions"][0]["label"], "Remove");
        assert_eq!(rows[1]["actions"].as_array().unwrap().len(), 0);
        folded.fold(
            "workflow-saved",
            json!({"workflow": {
            "id": "morning", "name": "Morning triage", "version": 2, "when": {"_tag": "manual"},
            "steps": [{"_tag": "signal", "severity": "info", "title": "Hi"}], "on": false}}),
        );
        assert_eq!(folded.state.drafted("morning".to_owned()).steps.len(), 1);
        assert_eq!(
            form_fields(&blocks(&folded)),
            ["name", "severity1", "title1"]
        );
    }

    #[test]
    fn a_request_step_the_workflow_already_has_keeps_its_args_and_its_own_stream() {
        let mut folded = folded();
        let mut sends = workflow("sends", "Sends", 1);
        sends["steps"] = json!([{"_tag": "request", "stream": "terminal:a",
            "type": "mozaic:terminal/run", "args": "{\"command\": \"ls\"}"}]);
        folded.fold("workflow-saved", json!({"workflow": sends}));
        open(&mut folded, json!("sends"));
        let shown = blocks(&folded);
        assert_eq!(form_fields(&shown), ["name", "args1", "stream1"]);
        assert_eq!(field(&shown, "args1")["value"], "{\"command\": \"ls\"}");
        assert_eq!(field(&shown, "stream1")["value"], "terminal:a");
    }

    #[test]
    fn runs_show_the_last_five_newest_first_and_a_prompted_one_opens_its_terminal() {
        let mut folded = folded();
        morning(&mut folded);
        for number in 0..7 {
            let run = format!("r{number}");
            start(&mut folded, "morning", &run);
            end(&mut folded, &run, json!({"_tag": "finished"}));
        }
        folded.fold("run-prompted", json!({"run": "r6", "panel": "terminal:z"}));
        open(&mut folded, json!("morning"));
        let shown = blocks(&folded);
        let runs = listing_rows(&shown, "Runs");
        assert_eq!(runs.len(), 5);
        assert_eq!(runs[0]["row"]["panel"], "terminal:z");
        assert_eq!(runs[0]["key"], "r6");
        assert_eq!(runs[4]["key"], "r2");
        assert!(
            runs[0]["row"]["detail"]
                .as_str()
                .unwrap()
                .contains("by you")
        );
    }

    #[test]
    fn versions_list_the_newest_ten_and_each_but_the_latest_restores() {
        let mut folded = folded();
        for version in 1..=12 {
            save(&mut folded, "a", &format!("Morning {version}"), version);
        }
        open(&mut folded, json!("a"));
        let shown = blocks(&folded);
        let versions = listing_rows(&shown, "Versions");
        assert_eq!(versions.len(), 10);
        assert_eq!(versions[0]["row"]["label"], "Version 12");
        assert_eq!(versions[0]["actions"].as_array().unwrap().len(), 0);
        assert_eq!(versions[1]["actions"][0]["label"], "Restore");
        assert_eq!(
            serde_json::from_str::<Value>(versions[1]["actions"][0]["payload"].as_str().unwrap())
                .unwrap(),
            json!({"id": "a", "version": 11})
        );
    }

    #[test]
    fn a_paused_workflow_says_why_and_can_be_resumed_from_the_list_and_from_its_page() {
        let mut folded = folded();
        morning(&mut folded);
        folded.fold("workflow-switched", json!({"id": "morning", "on": true}));
        folded.fold(
            "workflow-paused",
            json!({"id": "morning", "why": "its agent didn't answer in 30 minutes"}),
        );
        open(&mut folded, json!("morning"));
        let shown = blocks(&folded);
        let row = &listing_rows(&shown, "Workflows")[0];
        assert_eq!(row["badges"][0]["text"], "Paused");
        assert!(
            row["row"]["detail"]
                .as_str()
                .unwrap()
                .contains("its agent didn't answer in 30 minutes")
        );
        assert_eq!(row["actions"][0]["label"], "Resume");
        assert_eq!(row["menu"][0]["label"], "Run now");
        let header = &shown[tag_at(&shown, "header").unwrap()];
        assert_eq!(header["primary"]["label"], "Resume");
        assert!(
            header["description"]
                .as_str()
                .unwrap()
                .contains("its agent didn't answer")
        );
        folded.fold("workflow-switched", json!({"id": "morning", "on": true}));
        let resumed = blocks(&folded);
        assert_eq!(
            resumed[tag_at(&resumed, "header").unwrap()]["primary"]["label"],
            "Run now"
        );
    }
}
