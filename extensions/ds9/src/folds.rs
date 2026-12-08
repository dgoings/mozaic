use std::collections::BTreeMap;

use mozaic_ui::Here;
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::boxes::{pick, sandbox_of};
use crate::mozaic_ds9::{
    Fold, InUseReply, ListedState, ListingFailed, ListingReply, ProviderSandboxReply, Sandbox,
    SandboxFailed, SandboxLeft, SandboxUsed, SandboxesListed, SandboxesReply, SectionReply,
    TerminalUse, TerminalWorking, Upcasters,
};
use crate::view::{self, Shown};

#[derive(Default, Serialize, Deserialize)]
pub struct Sandboxes {
    listed: Option<Vec<Sandbox>>,
    failed: Option<String>,
    in_use: BTreeMap<String, TerminalUse>,
    failures: BTreeMap<String, String>,
}

impl Fold for Sandboxes {
    fn sandboxes_listed(&mut self, event: Event<SandboxesListed>) -> Result<(), String> {
        let sandboxes = event.payload.sandboxes;
        self.failures
            .retain(|name, _| sandboxes.iter().any(|sandbox| &sandbox.name == name));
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

    fn sandboxes(&self) -> SandboxesReply {
        self.listed.clone().unwrap_or_default()
    }

    fn provider_sandbox(&self, provider: String) -> ProviderSandboxReply {
        let name = sandbox_of(&provider)?;
        pick(self.listed.as_deref()?, name).cloned()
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
        let shown = Shown {
            sandboxes: self.listed.as_deref(),
            failed: self.failed.as_deref(),
            in_use: &in_use,
            failures: &self.failures,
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
            ["Use in this terminal", "Open a terminal for it", "Stop"]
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
        assert_eq!(buttons(3), ["Start"]);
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
}
