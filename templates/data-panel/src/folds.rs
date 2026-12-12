use mozaic_ui::{Action, Block, Row};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::me_word_count::{Counted, CountsReply, Fold, PACKAGE, PanelNameReply, Upcasters};

const TITLE: &str = "Word count";

#[derive(Default, Serialize, Deserialize)]
pub struct Counts {
    counted: Option<Counted>,
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn count(label: &str, value: u32) -> Block {
    Block::Row(Row {
        tone: None,
        label: label.to_owned(),
        detail: Some(value.to_string()),
        panel: None,
        at: None,
    })
}

impl Fold for Counts {
    fn counted(&mut self, event: Event<Counted>) -> Result<(), String> {
        self.counted = Some(event.payload);
        Ok(())
    }

    fn counts(&self) -> CountsReply {
        let Some(counted) = &self.counted else {
            return vec![Block::Text {
                value: "Counting…".to_owned(),
            }];
        };
        vec![
            Block::Heading {
                value: counted.path.clone(),
            },
            count("Lines", counted.lines),
            count("Words", counted.words),
            count("Characters", counted.characters),
            Block::Action(Action {
                label: "Count again".to_owned(),
                request: format!("{PACKAGE}/count-file"),
                payload: serde_json::json!({ "path": counted.path }).to_string(),
                strm: None,
                confirm: None,
            }),
        ]
    }

    fn panel_name(&self) -> PanelNameReply {
        self.counted
            .as_ref()
            .map_or(TITLE, |counted| file_name(&counted.path))
            .to_owned()
    }
}

impl Upcasters for Counts {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_panel_shows_its_files_counts_and_counts_again_on_its_own_stream() {
        let mut folded = mozaic_fold::folded!(Counts, crate::me_word_count);
        assert_eq!(folded.ask("panel-name", json!({})), TITLE);
        assert_eq!(folded.ask("counts", json!({}))[0]["value"], "Counting…");
        folded.fold(
            "counted",
            json!({"path": "/notes/plan.md", "lines": 2, "words": 5, "characters": 25}),
        );
        assert_eq!(folded.ask("panel-name", json!({})), "plan.md");
        let counts = folded.ask("counts", json!({}));
        assert_eq!(counts[2]["label"], "Words");
        assert_eq!(counts[2]["detail"], "5");
        assert_eq!(counts[4]["request"], "me:word-count/count-file");
        assert_eq!(counts[4]["payload"], r#"{"path":"/notes/plan.md"}"#);
        assert_eq!(counts[4]["strm"], serde_json::Value::Null);
    }
}
