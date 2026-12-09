use std::collections::BTreeMap;

use mozaic_ui::Here;
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::back::{BRING_BACK, REMOVE};
use crate::boxes::{pick_chosen, sandbox_of};
use crate::form::{self, Form};
use crate::making::form_key;
use crate::moves::{MOVE, SIGN_IN, active, other};
use crate::mozaic_ds9::{
    BringBackFailed, BroughtBack, ChosenCopyReply, CopyChosen, Fold, InUseReply, Job, JobEnded,
    JobStarted, JobsReply, ListedState, ListingFailed, ListingReply, MakeFailed, MakeFailure,
    MakeFailuresReply, MakeStarted, MakesReply, Making, MoveAsked, MoveCanceled, MoveFailed,
    MoveFinished, MovePlanned, MoveStage, MoveStarted, MoveState, MovesReply, NewSandboxConfirmed,
    NewSandboxFormReply, NewSandboxKeyReply, NewSandboxOpened, NewSandboxRefused,
    ProviderSandboxReply, RemoveRefused, Sandbox, SandboxFailed, SandboxLeft, SandboxMade,
    SandboxRemoved, SandboxUsed, SandboxesListed, SandboxesReply, SectionReply, Side,
    SignInChecked, TerminalUse, TerminalWorking, Upcasters, WorkBroughtBack, WorkOfReply,
    WorkState,
};
use crate::view::{self, Shown, Work};

const KEPT_FAILURES: usize = 5;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sandboxes {
    listed: Option<Vec<Sandbox>>,
    failed: Option<String>,
    in_use: BTreeMap<String, TerminalUse>,
    failures: BTreeMap<String, String>,
    jobs: BTreeMap<String, Job>,
    makes: BTreeMap<String, Making>,
    make_failures: Vec<MakeFailure>,
    form: Form,
    origins: BTreeMap<String, Origin>,
    turns: BTreeMap<String, u32>,
    brought: BTreeMap<String, BroughtBack>,
    refused: BTreeMap<String, Refused>,
    moves: BTreeMap<String, MoveState>,
    chosen: BTreeMap<String, Side>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Origin {
    source: String,
    folder: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Refused {
    pub label: String,
    pub reason: String,
}

impl Sandboxes {
    fn working_in(&self, name: &str) -> bool {
        self.in_use
            .values()
            .any(|used| used.sandbox == name && used.working)
    }

    fn running(&self, kind: &str, name: &str) -> bool {
        self.jobs
            .values()
            .any(|job| job.kind == kind && job.sandbox == name)
    }

    fn forget(&mut self, name: &str) {
        self.turns.remove(name);
        self.brought.remove(name);
        self.refused.remove(name);
        self.moves.remove(name);
        self.chosen.remove(name);
    }

    fn begin_move(
        &mut self,
        sandbox: String,
        to: Side,
        stage: MoveStage,
        backup: bool,
    ) -> &mut MoveState {
        self.moves.insert(
            sandbox.clone(),
            MoveState {
                sandbox: sandbox.clone(),
                from: other(to),
                to,
                stage,
                backup,
                asked: None,
                job: None,
                check_started: false,
                trouble: None,
                reason: None,
                backed_up: Vec::new(),
                warnings: Vec::new(),
                signed_in: None,
                said: None,
            },
        );
        self.moves.get_mut(&sandbox).expect("just inserted")
    }

    fn move_for(&mut self, sandbox: String, to: Side) -> &mut MoveState {
        if self.moves.get(&sandbox).is_none_or(|state| state.to != to) {
            return self.begin_move(sandbox, to, MoveStage::Moving, true);
        }
        self.moves.get_mut(&sandbox).expect("just checked")
    }
}

impl Fold for Sandboxes {
    fn sandboxes_listed(&mut self, event: Event<SandboxesListed>) -> Result<(), String> {
        let sandboxes = event.payload.sandboxes;
        let listed = |name: &String| sandboxes.iter().any(|sandbox| &sandbox.name == name);
        self.failures.retain(|name, _| listed(name));
        self.turns.retain(|name, _| listed(name));
        self.brought.retain(|name, _| listed(name));
        self.refused.retain(|name, _| listed(name));
        self.moves
            .retain(|name, state| active(state.stage) || listed(name));
        let copies = |name: &String| sandboxes.iter().filter(|each| &each.name == name).count();
        self.chosen.retain(|name, _| copies(name) > 1);
        self.listed = Some(sandboxes);
        self.failed = None;
        Ok(())
    }

    fn listing_failed(&mut self, event: Event<ListingFailed>) -> Result<(), String> {
        self.failed = Some(event.payload.reason);
        Ok(())
    }

    fn sandbox_used(&mut self, event: Event<SandboxUsed>) -> Result<(), String> {
        let SandboxUsed { terminal, sandbox } = event.payload;
        self.failures.remove(&sandbox);
        self.in_use.insert(
            terminal.clone(),
            TerminalUse {
                terminal,
                sandbox,
                working: false,
            },
        );
        Ok(())
    }

    fn sandbox_left(&mut self, event: Event<SandboxLeft>) -> Result<(), String> {
        self.in_use.remove(&event.payload.terminal);
        Ok(())
    }

    fn terminal_working(&mut self, event: Event<TerminalWorking>) -> Result<(), String> {
        let TerminalWorking { terminal, working } = event.payload;
        if let Some(used) = self.in_use.get_mut(&terminal) {
            used.working = working;
            let turns = self.turns.entry(used.sandbox.clone()).or_default();
            *turns = turns.saturating_add(1);
        }
        Ok(())
    }

    fn sandbox_failed(&mut self, event: Event<SandboxFailed>) -> Result<(), String> {
        let SandboxFailed {
            sandbox, reason, ..
        } = event.payload;
        self.failures.insert(sandbox, reason);
        Ok(())
    }

    fn job_started(&mut self, event: Event<JobStarted>) -> Result<(), String> {
        let JobStarted { job } = event.payload;
        if let Some(making) = self.makes.get_mut(&job.sandbox) {
            making.step = Some(job.kind.clone());
            making.job = Some(job.id.clone());
            making.ok = None;
            making.said = None;
        }
        if let Some(state) = self.moves.get_mut(&job.sandbox) {
            match (job.kind.as_str(), state.stage) {
                (MOVE, MoveStage::Moving) => state.job = Some(job.id.clone()),
                (SIGN_IN, MoveStage::Checking) => state.check_started = true,
                _ => {}
            }
        }
        self.jobs.insert(job.id.clone(), job);
        Ok(())
    }

    fn job_ended(&mut self, event: Event<JobEnded>) -> Result<(), String> {
        let JobEnded { id, ok, said } = event.payload;
        let Some(job) = self.jobs.remove(&id) else {
            return Ok(());
        };
        if let Some(making) = self.makes.get_mut(&job.sandbox)
            && making.job.as_deref() == Some(id.as_str())
        {
            making.job = None;
            making.ok = Some(ok);
            making.said = Some(said);
        }
        Ok(())
    }

    fn make_started(&mut self, event: Event<MakeStarted>) -> Result<(), String> {
        let MakeStarted {
            name,
            side,
            source,
            folder,
            network,
        } = event.payload;
        self.make_failures.retain(|failure| failure.name != name);
        self.makes.insert(
            name.clone(),
            Making {
                name,
                side,
                source,
                folder,
                network,
                step: None,
                job: None,
                ok: None,
                said: None,
            },
        );
        Ok(())
    }

    fn sandbox_made(&mut self, event: Event<SandboxMade>) -> Result<(), String> {
        let SandboxMade {
            name,
            source,
            folder,
            ..
        } = event.payload;
        self.makes.remove(&name);
        self.form.made(&name);
        self.origins.insert(name, Origin { source, folder });
        Ok(())
    }

    fn work_brought_back(&mut self, event: Event<WorkBroughtBack>) -> Result<(), String> {
        let WorkBroughtBack {
            sandbox,
            brought_back,
        } = event.payload;
        self.refused.remove(&sandbox);
        self.brought.insert(sandbox, brought_back);
        Ok(())
    }

    fn bring_back_failed(&mut self, event: Event<BringBackFailed>) -> Result<(), String> {
        let BringBackFailed { sandbox, reason } = event.payload;
        let label = "Couldn't bring its work back".to_owned();
        self.refused.insert(sandbox, Refused { label, reason });
        Ok(())
    }

    fn remove_refused(&mut self, event: Event<RemoveRefused>) -> Result<(), String> {
        let RemoveRefused { sandbox, reason } = event.payload;
        let label = "Not removed".to_owned();
        self.refused.insert(sandbox, Refused { label, reason });
        Ok(())
    }

    fn sandbox_removed(&mut self, event: Event<SandboxRemoved>) -> Result<(), String> {
        let name = event.payload.name;
        self.forget(&name);
        self.origins.remove(&name);
        if let Some(listed) = &mut self.listed {
            listed.retain(|sandbox| sandbox.name != name);
        }
        Ok(())
    }

    fn move_asked(&mut self, event: Event<MoveAsked>) -> Result<(), String> {
        let MoveAsked { sandbox, to, asked } = event.payload;
        self.begin_move(sandbox, to, MoveStage::Asked, true).asked = Some(asked);
        Ok(())
    }

    fn move_planned(&mut self, event: Event<MovePlanned>) -> Result<(), String> {
        let MovePlanned {
            sandbox,
            to,
            backup,
        } = event.payload;
        self.begin_move(sandbox, to, MoveStage::Planned, backup);
        Ok(())
    }

    fn move_canceled(&mut self, event: Event<MoveCanceled>) -> Result<(), String> {
        let name = event.payload.sandbox;
        if self
            .moves
            .get(&name)
            .is_some_and(|state| matches!(state.stage, MoveStage::Asked | MoveStage::Planned))
        {
            self.moves.remove(&name);
        }
        Ok(())
    }

    fn move_started(&mut self, event: Event<MoveStarted>) -> Result<(), String> {
        let MoveStarted {
            sandbox,
            from,
            to,
            backup,
        } = event.payload;
        self.begin_move(sandbox, to, MoveStage::Moving, backup).from = from;
        Ok(())
    }

    fn move_finished(&mut self, event: Event<MoveFinished>) -> Result<(), String> {
        let MoveFinished {
            sandbox,
            to,
            backed_up,
            warnings,
            ..
        } = event.payload;
        let state = self.move_for(sandbox, to);
        state.stage = MoveStage::Checking;
        state.job = None;
        state.backed_up = backed_up;
        state.warnings = warnings;
        Ok(())
    }

    fn move_failed(&mut self, event: Event<MoveFailed>) -> Result<(), String> {
        let MoveFailed {
            sandbox,
            to,
            reason,
            state: trouble,
        } = event.payload;
        let state = self.move_for(sandbox, to);
        state.stage = MoveStage::Failed;
        state.job = None;
        state.asked = None;
        state.trouble = Some(trouble);
        state.reason = Some(reason);
        Ok(())
    }

    fn sign_in_checked(&mut self, event: Event<SignInChecked>) -> Result<(), String> {
        let SignInChecked { sandbox, ok, said } = event.payload;
        if let Some(state) = self.moves.get_mut(&sandbox) {
            state.stage = MoveStage::Done;
            state.signed_in = Some(ok);
            state.said = Some(said);
        }
        Ok(())
    }

    fn copy_chosen(&mut self, event: Event<CopyChosen>) -> Result<(), String> {
        let CopyChosen { sandbox, side } = event.payload;
        self.moves.remove(&sandbox);
        self.chosen.insert(sandbox, side);
        Ok(())
    }

    fn chosen_copy(&self, name: String) -> ChosenCopyReply {
        self.chosen.get(&name).copied()
    }

    fn moves(&self) -> MovesReply {
        self.moves.values().cloned().collect()
    }

    fn make_failed(&mut self, event: Event<MakeFailed>) -> Result<(), String> {
        let MakeFailed { make_failure } = event.payload;
        self.makes.remove(&make_failure.name);
        self.form.failed(&make_failure);
        self.make_failures
            .retain(|failure| failure.name != make_failure.name);
        self.make_failures.push(make_failure);
        let over = self.make_failures.len().saturating_sub(KEPT_FAILURES);
        self.make_failures.drain(..over);
        Ok(())
    }

    fn new_sandbox_opened(&mut self, event: Event<NewSandboxOpened>) -> Result<(), String> {
        self.form = Form {
            opened: Some(event.payload),
            ..Form::default()
        };
        Ok(())
    }

    fn new_sandbox_refused(&mut self, event: Event<NewSandboxRefused>) -> Result<(), String> {
        self.form = Form {
            refused: Some(event.payload),
            ..Form::default()
        };
        Ok(())
    }

    fn new_sandbox_confirmed(&mut self, event: Event<NewSandboxConfirmed>) -> Result<(), String> {
        self.form.confirmed = Some(event.payload.name);
        Ok(())
    }

    fn jobs(&self) -> JobsReply {
        self.jobs.values().cloned().collect()
    }

    fn makes(&self) -> MakesReply {
        self.makes.values().cloned().collect()
    }

    fn make_failures(&self) -> MakeFailuresReply {
        self.make_failures.clone()
    }

    fn new_sandbox_form(&self) -> NewSandboxFormReply {
        form::blocks(&self.form)
    }

    fn new_sandbox_key(&self) -> NewSandboxKeyReply {
        let opened = self.form.opened.as_ref()?;
        Some(form_key(&opened.folder, opened.asked.as_deref()))
    }

    fn work_of(&self, name: String) -> WorkOfReply {
        let origin = self.origins.get(&name);
        WorkState {
            source: origin.map(|origin| origin.source.clone()),
            folder: origin.map(|origin| origin.folder.clone()),
            turns: self.turns.get(&name).copied().unwrap_or_default(),
            working: self.working_in(&name),
            brought: self.brought.get(&name).cloned(),
        }
    }

    fn sandboxes(&self) -> SandboxesReply {
        self.listed.clone().unwrap_or_default()
    }

    fn provider_sandbox(&self, provider: String) -> ProviderSandboxReply {
        let name = sandbox_of(&provider)?;
        pick_chosen(
            self.listed.as_deref()?,
            name,
            self.chosen.get(name).copied(),
        )
        .cloned()
    }

    fn listing(&self) -> ListingReply {
        ListedState {
            sandboxes: self.listed.clone(),
            failed: self.failed.clone(),
        }
    }

    fn in_use(&self) -> InUseReply {
        self.in_use.values().cloned().collect()
    }

    fn section(&self, here: Here) -> SectionReply {
        let in_use: Vec<TerminalUse> = self.in_use.values().cloned().collect();
        let makes: Vec<Making> = self.makes.values().cloned().collect();
        let work = |name: &str| Work {
            brought: self.brought.get(name),
            refused: self.refused.get(name),
            bringing: self.running(BRING_BACK, name),
            removing: self.running(REMOVE, name),
            folder: self.origins.get(name).map(|origin| origin.folder.as_str()),
            moved: self.moves.get(name),
        };
        let shown = Shown {
            work: &work,
            sandboxes: self.listed.as_deref(),
            failed: self.failed.as_deref(),
            in_use: &in_use,
            failures: &self.failures,
            makes: &makes,
            make_failures: &self.make_failures,
            moves: &self.moves,
        };
        view::section(&shown, &here)
    }
}

impl Upcasters for Sandboxes {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    type Folded = mozaic_fold::testing::Folded<Sandboxes>;

    fn folded() -> Folded {
        mozaic_fold::folded!(Sandboxes, crate::mozaic_ds9)
    }

    fn sandbox(name: &str, side: &str, state: &str, agent: &str) -> Value {
        json!({
            "name": name, "side": side, "state": state, "network": "open", "agent": agent,
            "stopsAt": if side == "cloud" { json!("18:40") } else { Value::Null },
            "stopsSoon": side == "cloud",
        })
    }

    fn here(front: Option<&str>) -> Value {
        let panels: Vec<Value> = front
            .into_iter()
            .map(|panel| json!({"panel": panel, "kind": "mozaic:terminal", "title": "app", "folder": "/w", "front": true}))
            .collect();
        json!({"here": {"workspace": "w", "panels": panels, "chosen": null, "home": "/h", "folders": null}})
    }

    fn listed(folded: &mut Folded) {
        folded.fold(
            "sandboxes-listed",
            json!({"sandboxes": [
                sandbox("ds9-api-k3x9q", "laptop", "running", "claude"),
                sandbox("ds9-web-p2m7a", "cloud", "stopped", "codex"),
            ]}),
        );
    }

    fn labels(entries: &Value, key: &str) -> Vec<String> {
        entries
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["row"][key].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn the_listed_sandboxes_answer_by_name_and_by_provider_id() {
        let mut folded = folded();
        assert_eq!(folded.ask("sandboxes", json!({})), json!([]));
        listed(&mut folded);
        let all = folded.ask("sandboxes", json!({}));
        let names: Vec<&str> = all
            .as_array()
            .unwrap()
            .iter()
            .map(|each| each["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["ds9-api-k3x9q", "ds9-web-p2m7a"]);
        let found = folded.ask("provider-sandbox", json!({"provider": "ds9/ds9-web-p2m7a"}));
        assert_eq!(found["side"], "cloud");
        for other in ["claude", "ds9/ds9-gone-a1b2c", "ds9/../x"] {
            assert_eq!(
                folded.ask("provider-sandbox", json!({"provider": other})),
                Value::Null
            );
        }
        folded.fold("sandboxes-listed", json!({"sandboxes": []}));
        assert_eq!(
            folded.ask("provider-sandbox", json!({"provider": "ds9/ds9-web-p2m7a"})),
            Value::Null
        );
    }

    #[test]
    fn the_section_lists_each_sandbox_with_its_terminals_and_failures_and_offers_use_only_for_claude()
     {
        let mut folded = folded();
        listed(&mut folded);
        folded.fold(
            "sandbox-used",
            json!({"terminal": "panel:t1", "sandbox": "ds9-api-k3x9q"}),
        );
        folded.fold(
            "terminal-working",
            json!({"terminal": "panel:t1", "working": true}),
        );
        folded.fold(
            "sandbox-failed",
            json!({"sandbox": "ds9-api-k3x9q", "terminal": "panel:t2", "reason": "Lost it"}),
        );
        let blocks = folded.ask("section", here(Some("panel:t9")));
        assert_eq!(blocks[1]["stacked"], true);
        let listing = &blocks[1]["entries"];
        assert_eq!(
            labels(listing, "label"),
            [
                "ds9-api-k3x9q",
                "Terminal",
                "Claude couldn't start",
                "ds9-web-p2m7a"
            ]
        );
        assert_eq!(listing[1]["row"]["panel"], "panel:t1");
        assert_eq!(listing[1]["mark"], "working");
        assert_eq!(listing[2]["row"]["detail"], "Lost it");
        let buttons = |at: usize| -> Vec<String> {
            listing[at]["actions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|action| action["label"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            buttons(0),
            [
                "Use in this terminal",
                "Open a terminal for it",
                "Stop",
                "Move to the cloud",
                "Bring back",
                "Remove…"
            ]
        );
        assert_eq!(listing[0]["actions"][0]["strm"], "panel:t9");
        assert_eq!(
            listing[0]["actions"][0]["request"],
            "mozaic:ds9/use-sandbox"
        );
        assert_eq!(
            listing[3]["actions"][0]["request"],
            "mozaic:ds9/start-sandbox"
        );
        assert_eq!(
            listing[0]["actions"][0]["payload"],
            r#"{"name":"ds9-api-k3x9q"}"#
        );
        assert_eq!(
            buttons(3),
            ["Start", "Move to the laptop", "Bring back", "Remove…"]
        );
        assert_eq!(listing[0]["actions"][3]["confirm"], Value::Null);
        assert_eq!(listing[3]["actions"][1]["confirm"], Value::Null);
        assert_eq!(listing[3]["badges"][1]["text"], "stops at 18:40");
        assert_eq!(listing[3]["badges"][1]["tone"], "warn");
        let without_terminal = folded.ask("section", here(None));
        assert_eq!(
            without_terminal[1]["entries"][0]["actions"][0]["label"],
            "Open a terminal for it"
        );
        folded.fold("sandbox-left", json!({"terminal": "panel:t1"}));
        folded.fold(
            "sandbox-used",
            json!({"terminal": "panel:t2", "sandbox": "ds9-api-k3x9q"}),
        );
        let blocks = folded.ask("section", here(None));
        assert_eq!(
            labels(&blocks[1]["entries"], "label"),
            ["ds9-api-k3x9q", "Terminal", "ds9-web-p2m7a"]
        );
        assert_eq!(
            folded.ask("in-use", json!({})),
            json!([{"terminal": "panel:t2", "sandbox": "ds9-api-k3x9q", "working": false}])
        );
    }

    #[test]
    fn a_failed_listing_says_why_until_one_succeeds_and_none_yet_says_it_is_listing() {
        let mut folded = folded();
        assert_eq!(
            folded.ask("section", here(None))[0]["value"],
            "Listing your sandboxes…"
        );
        folded.fold(
            "listing-failed",
            json!({"reason": "ds9 isn't on your PATH"}),
        );
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[0]["detail"], "ds9 isn't on your PATH");
        folded.fold("sandboxes-listed", json!({"sandboxes": []}));
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[0]["title"], "No sandboxes");
    }

    #[test]
    fn a_make_shows_its_step_until_it_is_made_and_a_failure_stays_until_the_next_try() {
        let mut folded = folded();
        listed(&mut folded);
        let made = json!({"name": "ds9-new-a1b2c", "side": "laptop", "source": "upload", "folder": "/w/new", "network": "open"});
        folded.fold("make-started", made.clone());
        folded.fold(
            "job-started",
            json!({"job": {"id": "create-1", "kind": "create", "sandbox": "ds9-new-a1b2c"}}),
        );
        let blocks = folded.ask("section", here(Some("panel:t9")));
        assert_eq!(blocks[0]["label"], "Making ds9-new-a1b2c");
        assert_eq!(blocks[0]["detail"], "Laptop · uploading /w/new");
        assert_eq!(
            blocks[1]["actions"][0]["label"],
            "New sandbox from this folder…"
        );
        assert_eq!(blocks[1]["actions"][0]["strm"], "panel:t9");
        assert_eq!(folded.ask("jobs", json!({}))[0]["id"], "create-1");
        folded.fold(
            "job-ended",
            json!({"id": "create-1", "ok": true, "said": "ds9-new-a1b2c"}),
        );
        let makes = folded.ask("makes", json!({}));
        assert_eq!(makes[0]["step"], "create");
        assert_eq!(makes[0]["ok"], true);
        assert_eq!(makes[0]["job"], Value::Null);
        assert_eq!(folded.ask("jobs", json!({})), json!([]));
        folded.fold(
            "make-failed",
            json!({"makeFailure": {"name": "ds9-new-a1b2c", "reason": "Couldn't make it: no"}}),
        );
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[0]["label"], "Couldn't make ds9-new-a1b2c");
        assert_eq!(folded.ask("makes", json!({})), json!([]));
        folded.fold("make-started", made);
        assert_eq!(folded.ask("make-failures", json!({})), json!([]));
    }

    #[test]
    fn the_work_state_counts_turns_and_where_the_work_went_and_the_row_shows_it() {
        let mut folded = folded();
        listed(&mut folded);
        folded.fold(
            "sandbox-made",
            json!({"name": "ds9-api-k3x9q", "side": "laptop", "source": "upload", "folder": "/w/api", "network": "open"}),
        );
        folded.fold(
            "sandbox-used",
            json!({"terminal": "panel:t1", "sandbox": "ds9-api-k3x9q"}),
        );
        folded.fold(
            "terminal-working",
            json!({"terminal": "panel:t1", "working": true}),
        );
        let state = folded.ask("work-of", json!({"name": "ds9-api-k3x9q"}));
        assert_eq!(state["source"], "upload");
        assert_eq!(state["folder"], "/w/api");
        assert_eq!(state["turns"], 1);
        assert_eq!(state["working"], true);
        assert_eq!(state["brought"], Value::Null);
        folded.fold(
            "terminal-working",
            json!({"terminal": "panel:t1", "working": false}),
        );
        folded.fold(
            "work-brought-back",
            json!({"sandbox": "ds9-api-k3x9q", "broughtBack": {"kind": "patch", "where": "/d/ds9-api-k3x9q-1.patch", "turns": 2}}),
        );
        let state = folded.ask("work-of", json!({"name": "ds9-api-k3x9q"}));
        assert_eq!(state["turns"], 2);
        assert_eq!(state["working"], false);
        assert_eq!(state["brought"]["where"], "/d/ds9-api-k3x9q-1.patch");
        let blocks = folded.ask("section", here(None));
        let rows = &blocks[1]["entries"];
        assert_eq!(rows[2]["row"]["label"], "Work brought back");
        assert_eq!(rows[2]["actions"][0]["request"], "mozaic:file/open");
        folded.fold(
            "remove-refused",
            json!({"sandbox": "ds9-api-k3x9q", "reason": "DS9 removes an uploaded sandbox only with --force."}),
        );
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[1]["entries"][3]["row"]["label"], "Not removed");
        folded.fold(
            "sandbox-removed",
            json!({"name": "ds9-api-k3x9q", "side": "laptop"}),
        );
        let state = folded.ask("work-of", json!({"name": "ds9-api-k3x9q"}));
        assert_eq!(state["source"], Value::Null);
        assert_eq!(state["brought"], Value::Null);
        assert_eq!(
            labels(&folded.ask("section", here(None))[1]["entries"], "label"),
            ["ds9-web-p2m7a"]
        );
    }

    fn entries(folded: &Folded) -> Value {
        let blocks = folded.ask("section", here(None));
        blocks
            .as_array()
            .unwrap()
            .iter()
            .find(|block| block["entries"].is_array())
            .unwrap()["entries"]
            .clone()
    }

    fn action_labels(entry: &Value) -> Vec<String> {
        entry["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|action| action["label"].as_str().unwrap().to_owned())
            .collect()
    }

    const BOX: &str = "ds9-api-k3x9q";

    #[test]
    fn a_move_asked_for_by_request_waits_on_its_row_then_shows_its_steps_and_what_the_check_said() {
        let mut folded = folded();
        listed(&mut folded);
        folded.fold(
            "move-asked",
            json!({"sandbox": BOX, "to": "cloud", "asked": "req-1"}),
        );
        let rows = entries(&folded);
        assert!(!action_labels(&rows[0]).contains(&"Move to the cloud".to_owned()));
        assert_eq!(rows[1]["row"]["label"], "Asked to move to the cloud");
        assert_eq!(action_labels(&rows[1]), ["Move to the cloud", "Don't move"]);
        let confirm: Value =
            serde_json::from_str(rows[1]["actions"][0]["payload"].as_str().unwrap()).unwrap();
        assert_eq!(confirm["asked"], "req-1");
        assert_eq!(confirm["to"], "cloud");

        folded.fold(
            "move-started",
            json!({"sandbox": BOX, "from": "laptop", "to": "cloud", "backup": true}),
        );
        folded.fold(
            "job-started",
            json!({"job": {"id": "move-1", "kind": "move", "sandbox": BOX}}),
        );
        assert_eq!(folded.ask("moves", json!({}))[0]["job"], "move-1");
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[0]["label"], format!("Moving {BOX} to the cloud"));
        let checks = &blocks[1]["checks"];
        let steps: Vec<&str> = checks
            .as_array()
            .unwrap()
            .iter()
            .map(|check| check["label"].as_str().unwrap())
            .collect();
        assert_eq!(steps, ["Backing up", "Moving", "Arriving", "Reattaching"]);
        assert_eq!(checks[0]["tone"], "info");
        assert_eq!(checks[2]["tone"], "idle");
        assert_eq!(entries(&folded)[1]["row"]["label"], "Moving to the cloud…");

        folded.fold(
            "move-finished",
            json!({"sandbox": BOX, "to": "cloud", "backedUp": ["/home/agent/workspace"], "interrupted": 1, "warnings": ["No GitHub secret in the cloud"]}),
        );
        folded.fold(
            "job-started",
            json!({"job": {"id": "sign-in-1", "kind": "sign-in", "sandbox": BOX}}),
        );
        let moved = &folded.ask("moves", json!({}))[0];
        assert_eq!(moved["stage"], "checking");
        assert_eq!(moved["checkStarted"], true);
        let blocks = folded.ask("section", here(None));
        assert_eq!(blocks[1]["checks"][0]["detail"], "/home/agent/workspace");
        assert_eq!(blocks[1]["checks"][3]["tone"], "info");

        folded.fold(
            "sign-in-checked",
            json!({"sandbox": BOX, "ok": false, "said": "Invalid API key"}),
        );
        let blocks = folded.ask("section", here(None));
        assert!(
            blocks
                .as_array()
                .unwrap()
                .iter()
                .all(|block| block["checks"].is_null())
        );
        let rows = entries(&folded);
        assert_eq!(
            rows[1]["row"]["label"],
            "DS9 warned when it moved to the cloud"
        );
        assert_eq!(rows[1]["row"]["detail"], "No GitHub secret in the cloud");
        assert_eq!(
            rows[2]["row"]["label"],
            "Claude isn't signed in for DS9 in the cloud"
        );
        assert!(
            rows[2]["row"]["detail"]
                .as_str()
                .unwrap()
                .contains("ds9 login signs it in")
        );
    }

    #[test]
    fn the_copy_you_chose_is_kept_while_both_copies_are_listed() {
        let mut folded = folded();
        let both = json!({"sandboxes": [
            sandbox(BOX, "laptop", "running", "claude"),
            sandbox(BOX, "cloud", "running", "claude"),
        ]});
        folded.fold("sandboxes-listed", both.clone());
        assert_eq!(folded.ask("chosen-copy", json!({"name": BOX})), Value::Null);
        folded.fold("copy-chosen", json!({"sandbox": BOX, "side": "cloud"}));
        folded.fold("sandboxes-listed", both);
        assert_eq!(folded.ask("chosen-copy", json!({"name": BOX})), "cloud");
        let provider = format!("ds9/{BOX}");
        assert_eq!(
            folded.ask("provider-sandbox", json!({"provider": provider}))["side"],
            "cloud"
        );
        folded.fold(
            "sandboxes-listed",
            json!({"sandboxes": [sandbox(BOX, "laptop", "running", "claude")]}),
        );
        assert_eq!(folded.ask("chosen-copy", json!({"name": BOX})), Value::Null);
    }

    #[test]
    fn a_failed_move_leaves_a_state_on_the_row_with_what_you_can_do_and_never_offers_a_removal() {
        let mut folded = folded();
        let both = json!({"sandboxes": [
            sandbox(BOX, "cloud", "stopped", "claude"),
            sandbox(BOX, "laptop", "running", "claude"),
        ]});
        folded.fold("sandboxes-listed", both);
        folded.fold(
            "move-started",
            json!({"sandbox": BOX, "from": "laptop", "to": "cloud", "backup": true}),
        );
        folded.fold(
            "move-failed",
            json!({"sandbox": BOX, "to": "cloud", "reason": "The move may have happened. Check: ds9 ls", "state": "unsure"}),
        );
        let rows = entries(&folded);
        let copies: Vec<&Value> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["row"]["label"] == BOX)
            .collect();
        assert_eq!(copies.len(), 2);
        for copy in &copies {
            assert_eq!(copy["actions"][0]["label"], "Use this copy");
            assert!(
                !action_labels(copy)
                    .iter()
                    .any(|label| label.starts_with("Move"))
            );
        }
        assert!(
            copies[0]["actions"][0]["confirm"]
                .as_str()
                .unwrap()
                .contains("costs money")
        );
        let unsure = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["row"]["label"]
                    .as_str()
                    .unwrap()
                    .starts_with("The move may have happened")
            })
            .unwrap();
        assert_eq!(
            unsure["row"]["detail"],
            "The move may have happened. Check: ds9 ls"
        );

        folded.fold(
            "move-failed",
            json!({"sandbox": BOX, "to": "cloud", "reason": "Left behind: local sandbox, cloud sandbox", "state": "bothKept"}),
        );
        let rows = entries(&folded);
        let kept = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["row"]["label"]
                    .as_str()
                    .unwrap()
                    .contains("both copies are kept")
            })
            .unwrap();
        assert_eq!(action_labels(kept), ["Use the laptop copy"]);
        assert_eq!(kept["actions"][0]["request"], "mozaic:ds9/use-copy");

        folded.fold("copy-chosen", json!({"sandbox": BOX, "side": "laptop"}));
        assert_eq!(folded.ask("moves", json!({})), json!([]));

        folded.fold(
            "sandboxes-listed",
            json!({"sandboxes": [sandbox(BOX, "cloud", "running", "claude")]}),
        );
        folded.fold(
            "move-failed",
            json!({"sandbox": BOX, "to": "laptop", "reason": "Backing up /home/agent/workspace failed: push rejected. Nothing was moved.", "state": "noBackup"}),
        );
        let rows = entries(&folded);
        assert_eq!(
            rows[1]["row"]["label"],
            "Couldn't back it up, so it didn't move"
        );
        assert_eq!(
            action_labels(&rows[1]),
            ["Move without backup (its files travel with it)", "Retry"]
        );
        let without: Value =
            serde_json::from_str(rows[1]["actions"][0]["payload"].as_str().unwrap()).unwrap();
        assert_eq!(without["backup"], false);
        assert!(
            rows[1]["actions"][0]["confirm"]
                .as_str()
                .unwrap()
                .contains("without a backup")
        );
        assert!(
            rows[1]["actions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|action| action["request"] == "mozaic:ds9/move-from-row")
        );

        folded.fold(
            "move-planned",
            json!({"sandbox": BOX, "to": "laptop", "backup": true}),
        );
        let rows = entries(&folded);
        assert_eq!(rows[1]["row"]["label"], "Moves when Claude finishes");
        assert_eq!(action_labels(&rows[1]), ["Move now", "Cancel"]);
        folded.fold("move-canceled", json!({"sandbox": BOX}));
        assert_eq!(folded.ask("moves", json!({})), json!([]));
    }
}
