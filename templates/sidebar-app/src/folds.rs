use mozaic_ui::{Block, Row, Tone};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::me_branch_notes::{Fold, SectionReply, SwitchNoted, Upcasters};

const KEPT: usize = 20;

#[derive(Default, Serialize, Deserialize)]
pub struct Notes {
    switches: Vec<SwitchNoted>,
}

fn repo_name(root: &str) -> &str {
    root.rsplit('/').next().unwrap_or(root)
}

impl Fold for Notes {
    fn switch_noted(&mut self, event: Event<SwitchNoted>) -> Result<(), String> {
        self.switches.insert(0, event.payload);
        self.switches.truncate(KEPT);
        Ok(())
    }

    fn section(&self) -> SectionReply {
        let mut blocks = vec![Block::Heading {
            value: "Branch switches".to_owned(),
        }];
        if self.switches.is_empty() {
            blocks.push(Block::Text {
                value: "Switch a branch in any terminal and it shows here.".to_owned(),
            });
        }
        blocks.extend(self.switches.iter().map(|switch| {
            Block::Row(Row {
                tone: Some(Tone::Info),
                label: format!("{} → {}", switch.previous, switch.current),
                detail: Some(repo_name(&switch.root).to_owned()),
                panel: None,
                at: None,
            })
        }));
        blocks
    }
}

impl Upcasters for Notes {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn section(folded: &Folded<Notes>) -> Value {
        serde_json::to_value(folded.state.section()).unwrap()
    }

    #[test]
    fn the_app_lists_branch_switches_newest_first() {
        let mut folded = mozaic_fold::folded!(Notes, crate::me_branch_notes);
        assert_eq!(
            section(&folded)[1]["value"],
            "Switch a branch in any terminal and it shows here."
        );
        for (previous, current) in [("main", "notes"), ("notes", "main")] {
            folded.fold(
                "switch-noted",
                json!({"root": "/source/app", "previous": previous, "current": current}),
            );
        }
        assert_eq!(section(&folded)[1]["label"], "notes → main");
        assert_eq!(section(&folded)[1]["detail"], "app");
        assert_eq!(section(&folded)[2]["label"], "main → notes");
    }
}
