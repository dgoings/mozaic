use mozaic_ui::{Block, Row, Tone};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::me_command_log::{CommandNoted, Fold, SectionReply, Upcasters};

const KEPT: usize = 50;

#[derive(Default, Serialize, Deserialize)]
pub struct Log {
    commands: Vec<CommandNoted>,
}

fn row(logged: &CommandNoted) -> Block {
    let failed = logged.exit_code.is_some_and(|code| code != 0);
    Block::Row(Row {
        tone: Some(if failed { Tone::Bad } else { Tone::Ok }),
        label: logged.command.clone(),
        detail: Some(logged.folder.clone()),
        panel: None,
        at: None,
    })
}

impl Fold for Log {
    fn command_noted(&mut self, event: Event<CommandNoted>) -> Result<(), String> {
        self.commands.insert(0, event.payload);
        self.commands.truncate(KEPT);
        Ok(())
    }

    fn section(&self) -> SectionReply {
        let mut blocks = vec![Block::Heading {
            value: "Command log".to_owned(),
        }];
        if self.commands.is_empty() {
            blocks.push(Block::Text {
                value: "Run a command in any terminal and it shows here. Its presets in Settings choose which."
                    .to_owned(),
            });
        }
        blocks.extend(self.commands.iter().map(row));
        blocks
    }
}

impl Upcasters for Log {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_app_lists_commands_newest_first_and_marks_a_failure() {
        let mut folded = mozaic_fold::folded!(Log, crate::me_command_log);
        for (command, exit_code) in [("cargo test", 101), ("git status", 0)] {
            folded.fold(
                "command-noted",
                json!({"command": command, "folder": "/source/app", "exitCode": exit_code}),
            );
        }
        let section = folded.ask("section", json!({}));
        assert_eq!(section[1]["label"], "git status");
        assert_eq!(section[1]["tone"], "ok");
        assert_eq!(section[2]["label"], "cargo test");
        assert_eq!(section[2]["tone"], "bad");
    }
}
