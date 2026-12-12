use mozaic_ui::{Does, Entry, FieldInput, Sheet, SheetInput};

use crate::mozaic_ask_and_run::Scratch;

pub const ASKED: &str = "mozaic:agent/ask";
pub const RAN: &str = "mozaic:terminal/shell";
pub const KEPT_MS: u64 = 10 * 60 * 1000;

const TERMINAL: &str = mozaic_terminal::PACKAGE;
const FIELD: &str = "@";
const MINUTE_MS: u64 = 60 * 1000;

pub fn expired(at: u64, now: u64) -> bool {
    now.saturating_sub(at) >= KEPT_MS
}

fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) / MINUTE_MS {
        0 => "just now".to_owned(),
        minutes => format!("{minutes} min ago"),
    }
}

pub fn latest(open: &[Scratch], now: u64) -> Option<&Scratch> {
    open.iter()
        .filter(|scratch| scratch.dismissed.is_some_and(|at| !expired(at.0, now)))
        .max_by_key(|scratch| scratch.dismissed.map(|at| at.0))
}

fn title(kind: &str) -> &'static str {
    if kind == ASKED { "Your agent" } else { "Shell" }
}

fn bringing_back(scratch: &Scratch) -> Does {
    let asked = scratch.kind == ASKED;
    Does::Sheet(Sheet {
        title: title(&scratch.kind).to_owned(),
        request: "bring-back".to_owned(),
        payload: serde_json::json!({ "panel": scratch.panel }).to_string(),
        panel: TERMINAL.to_owned(),
        keep: Some("keep-scratch".to_owned()),
        dismiss: Some("dismiss-scratch".to_owned()),
        input: asked.then(|| {
            SheetInput::Field(FieldInput {
                prefix: FIELD.to_owned(),
                text: String::new(),
            })
        }),
    })
}

pub fn just_dismissed(open: &[Scratch], now: u64) -> Vec<Entry> {
    latest(open, now)
        .map(|scratch| Entry {
            label: scratch.text.clone(),
            description: Some(format!(
                "{} · {}",
                title(&scratch.kind),
                ago(scratch.dismissed.map_or(now, |at| at.0), now)
            )),
            current: false,
            does: bringing_back(scratch),
            fold: None,
        })
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;

    use super::*;

    const NOW: u64 = 100 * MINUTE_MS;

    fn scratch(panel: &str, kind: &str, text: &str, dismissed: Option<u64>) -> Scratch {
        Scratch {
            panel: panel.to_owned(),
            kind: kind.to_owned(),
            cwd: "/tmp".to_owned(),
            used: true,
            text: text.to_owned(),
            dismissed: dismissed.map(U64),
        }
    }

    #[test]
    fn the_last_answer_dismissed_within_ten_minutes_is_the_one_row_that_brings_it_back() {
        let open = [
            scratch("terminal:1", RAN, "ls", Some(NOW - 5 * MINUTE_MS)),
            scratch("terminal:2", ASKED, "why?", Some(NOW - 2 * MINUTE_MS - 5)),
            scratch("terminal:3", ASKED, "still here", None),
        ];
        let entries = just_dismissed(&open, NOW);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "why?");
        assert_eq!(
            entries[0].description.as_deref(),
            Some("Your agent · 2 min ago")
        );
        let Does::Sheet(sheet) = &entries[0].does else {
            panic!("bringing it back opens a sheet")
        };
        assert_eq!(
            (
                sheet.request.as_str(),
                sheet.payload.as_str(),
                sheet.keep.as_deref(),
                sheet.dismiss.as_deref()
            ),
            (
                "bring-back",
                r#"{"panel":"terminal:2"}"#,
                Some("keep-scratch"),
                Some("dismiss-scratch")
            )
        );
        assert!(
            matches!(&sheet.input, Some(SheetInput::Field(field)) if field.prefix == "@" && field.text.is_empty())
        );
    }

    #[test]
    fn a_shell_comes_back_with_no_field_and_nothing_older_than_ten_minutes_is_offered() {
        let open = [scratch("terminal:1", RAN, "ls", Some(NOW - 30 * 1000))];
        let entries = just_dismissed(&open, NOW);
        assert_eq!(entries[0].description.as_deref(), Some("Shell · just now"));
        let Does::Sheet(sheet) = &entries[0].does else {
            panic!("bringing it back opens a sheet")
        };
        assert!(sheet.input.is_none());
        let old = [scratch("terminal:1", RAN, "ls", Some(NOW - KEPT_MS))];
        assert!(just_dismissed(&old, NOW).is_empty());
    }
}
