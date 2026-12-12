use serde::{Deserialize, Serialize};

use mozaic_ui::{Action, Banner, Block, Item, Row, Tone};

use crate::mozaic_devtools::{DeployFailed, DeployHeld, DeployLanded, MergedChange};

const DEPLOY_NOW: &str = "mozaic:devtools/deploy-now";
const CONFIRM: &str = "Install it now? Every Claude restarts and the helpers they started stop.";
const NOTHING: &str = "Nothing is waiting. A merge to main deploys itself.";

#[derive(Default, Serialize, Deserialize)]
pub struct Deploys {
    held: Option<DeployHeld>,
    landed: Option<DeployLanded>,
    fresh: bool,
    failed: Option<String>,
    asked: bool,
}

fn listed(names: &[String]) -> String {
    names.join(", ")
}

fn item(text: &str, tone: Tone, detail: String) -> Item {
    Item {
        text: text.to_owned(),
        detail: Some(detail),
        tone: Some(tone),
        menu: Vec::new(),
        more: None,
        placing: None,
    }
}

fn heading(value: &str) -> Block {
    Block::Heading {
        value: value.to_owned(),
    }
}

fn deploy_now() -> Action {
    Action {
        label: "Deploy now".to_owned(),
        request: DEPLOY_NOW.to_owned(),
        payload: "{}".to_owned(),
        strm: None,
        confirm: Some(CONFIRM.to_owned()),
    }
}

fn merged_row(merged: &MergedChange) -> Block {
    let detail = match &merged.decision {
        Some(decision) => format!("{decision} · {}", merged.commit),
        None => merged.commit.clone(),
    };
    Block::Row(Row {
        tone: None,
        label: merged.title.clone(),
        detail: Some(detail),
        panel: None,
        at: None,
    })
}

fn landed_rows(landed: &DeployLanded) -> Vec<Block> {
    let mut blocks = vec![heading("Landed")];
    blocks.extend(landed.landed.iter().map(|name| {
        Block::Row(Row {
            tone: Some(Tone::Ok),
            label: name.clone(),
            detail: None,
            panel: None,
            at: None,
        })
    }));
    if !landed.merged.is_empty() {
        blocks.push(heading("Merged"));
        blocks.extend(landed.merged.iter().map(merged_row));
    }
    blocks
}

impl Deploys {
    pub fn held(&mut self, held: DeployHeld) {
        self.held = Some(held);
        self.failed = None;
    }

    pub fn landed(&mut self, landed: DeployLanded) {
        self.held = None;
        self.failed = None;
        self.asked = false;
        if !landed.landed.is_empty() {
            self.landed = Some(landed);
            self.fresh = true;
        }
    }

    pub fn failed(&mut self, failed: DeployFailed) {
        self.held = None;
        self.asked = false;
        self.failed = Some(failed.problem);
    }

    pub fn dropped(&mut self) {
        self.held = None;
        self.asked = false;
    }

    pub fn asked(&mut self, asked: bool) {
        self.asked = asked;
    }

    pub fn seen(&mut self, commits: &[String]) {
        let landed: Vec<&String> = self
            .landed
            .iter()
            .flat_map(|landed| landed.merged.iter().map(|merged| &merged.commit))
            .collect();
        if landed.iter().copied().eq(commits.iter()) {
            self.fresh = false;
        }
    }

    pub fn wants_deploy_now(&self) -> bool {
        self.asked
    }

    pub fn status(&self) -> Option<Item> {
        if let Some(held) = &self.held {
            let detail = format!(
                "Mozaic update waiting: installs {} once no Claude is mid-work",
                listed(&held.held)
            );
            return Some(item("Update waiting", Tone::Warn, detail));
        }
        if let Some(problem) = &self.failed {
            let detail = format!("The last update failed: {problem}");
            return Some(item("Update failed", Tone::Bad, detail));
        }
        let landed = self.landed.as_ref().filter(|_| self.fresh)?;
        let detail = format!("Updated: {}", listed(&landed.landed));
        Some(item("Updated", Tone::Ok, detail))
    }

    pub fn blocks(&self) -> Vec<Block> {
        let mut blocks = Vec::new();
        if let Some(held) = &self.held {
            blocks.push(self.waiting(held));
        }
        if let Some(problem) = &self.failed {
            blocks.push(Block::Banner(Banner {
                tone: Tone::Bad,
                title: "The last update failed".to_owned(),
                detail: Some("Everything running is as it was.".to_owned()),
                output: Some(problem.clone()),
                primary: None,
                actions: Vec::new(),
            }));
        }
        if let Some(landed) = &self.landed {
            blocks.extend(landed_rows(landed));
        }
        if blocks.is_empty() {
            blocks.push(Block::Text {
                value: NOTHING.to_owned(),
            });
        }
        blocks
    }

    fn waiting(&self, held: &DeployHeld) -> Block {
        let detail = if self.asked {
            "Deploy now was asked for: it installs at the next check.".to_owned()
        } else {
            format!(
                "Installing {} restarts every Claude, so it waits until none is running a tool, has a subagent working, or waits on you.",
                listed(&held.held)
            )
        };
        Block::Banner(Banner {
            tone: Tone::Warn,
            title: "Update waiting".to_owned(),
            detail: Some(detail),
            output: Some(held.why.clone()).filter(|why| !why.trim().is_empty()),
            primary: (!self.asked).then(deploy_now),
            actions: Vec::new(),
        })
    }
}
