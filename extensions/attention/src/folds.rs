use mozaic_ui::{
    Action, Block, Does, EmptyState, Entry, Grouping, Here, Item, ListEntry, Listing, Row, Sent,
    Tone,
};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::kept::collected;
use crate::mozaic_attention::{
    Fold, InboxReply, PACKAGE, Severity, Signal, SignalCleared, SignalRaised, SignalsReply,
    Upcasters, WaitingInReply, WaitingReply,
};

const NOTHING_NEEDS_YOU: &str = "Nothing needs you";
const INBOX_DETAIL: &str =
    "A question from Claude, or a build or test that failed, waits here until you answer it.";
const INBOX_ICON: &str = "bell";

fn rank(signal: &&Signal) -> u8 {
    match signal.severity {
        Severity::Bad => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
        Severity::Ok => 3,
    }
}

fn tone(severity: &Severity) -> Tone {
    match severity {
        Severity::Bad => Tone::Bad,
        Severity::Warn => Tone::Warn,
        Severity::Info => Tone::Info,
        Severity::Ok => Tone::Ok,
    }
}

fn button(label: &str, request: &str, payload: String, strm: Option<String>) -> Action {
    Action {
        label: label.to_owned(),
        request: request.to_owned(),
        payload,
        strm,
        confirm: None,
    }
}

fn entry(signal: &Signal) -> ListEntry {
    let row = Row {
        tone: Some(tone(&signal.severity)),
        label: signal.title.clone(),
        detail: None,
        panel: signal.panel.clone(),
        at: None,
    };
    let actions = signal.actions.iter().map(|action| {
        button(
            &action.label,
            &action.request,
            action.payload.clone(),
            Some(action.strm.clone()),
        )
    });
    let dismiss = button(
        "Dismiss",
        &format!("{PACKAGE}/dismiss"),
        serde_json::json!({ "source": signal.source, "key": signal.key }).to_string(),
        None,
    );
    ListEntry {
        row,
        actions: actions.chain([dismiss]).collect(),
        key: None,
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

fn opening(signal: &Signal) -> Entry {
    let (label, does) = match &signal.panel {
        Some(panel) => (
            signal.title.clone(),
            Does::Panel {
                value: panel.clone(),
            },
        ),
        None => (
            format!("Dismiss: {}", signal.title),
            Does::Request(Sent {
                request: "dismiss".to_owned(),
                payload: serde_json::json!({ "source": signal.source, "key": signal.key })
                    .to_string(),
            }),
        ),
    };
    Entry {
        label,
        description: None,
        current: false,
        does,
        fold: None,
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Signals {
    signals: Vec<Signal>,
}

impl Signals {
    fn forget(&mut self, source: &str, key: &str) {
        self.signals
            .retain(|signal| !(signal.source == source && signal.key == key));
    }
}

impl Fold for Signals {
    fn signal_raised(&mut self, event: Event<SignalRaised>) -> Result<(), String> {
        let raised = event.payload;
        self.forget(&raised.source, &raised.key);
        if !collected(&raised.severity) {
            return Ok(());
        }
        self.signals.push(Signal {
            source: raised.source,
            key: raised.key,
            severity: raised.severity,
            title: raised.title,
            panel: raised.panel,
            workspace: raised.workspace,
            actions: raised.actions,
            raised_at: U64(event.ts),
        });
        Ok(())
    }

    fn signal_cleared(&mut self, event: Event<SignalCleared>) -> Result<(), String> {
        self.forget(&event.payload.source, &event.payload.key);
        Ok(())
    }

    fn signals(&self) -> SignalsReply {
        self.signals.clone()
    }

    fn inbox(&self) -> InboxReply {
        let mut waiting: Vec<&Signal> = self.signals.iter().collect();
        waiting.sort_by_key(rank);
        if waiting.is_empty() {
            return vec![Block::Empty(EmptyState {
                icon: Some(INBOX_ICON.to_owned()),
                title: NOTHING_NEEDS_YOU.to_owned(),
                detail: Some(INBOX_DETAIL.to_owned()),
                action: None,
            })];
        }
        vec![Block::Listing(Listing {
            entries: waiting.into_iter().map(entry).collect(),
            grouping: Grouping::ByWorkspace,
            fold_in_front: true,
            empty: Some(NOTHING_NEEDS_YOU.to_owned()),
            reorder: None,
            stacked: Some(true),
        })]
    }

    fn waiting(&self) -> WaitingReply {
        let waiting = self.signals.len();
        u32::try_from(waiting).unwrap_or(u32::MAX)
    }

    fn waiting_in(&self, here: Here) -> WaitingInReply {
        let inside = |signal: &&Signal| {
            signal
                .panel
                .as_ref()
                .is_some_and(|panel| here.panels.iter().any(|held| &held.panel == panel))
                || (signal.workspace.is_some() && signal.workspace == here.workspace)
        };
        let mut waiting: Vec<&Signal> = self.signals.iter().filter(inside).collect();
        waiting.sort_by_key(rank);
        let worst = waiting.first()?;
        Some(Item {
            text: waiting.len().to_string(),
            detail: Some(format!("{} waiting", waiting.len())),
            tone: Some(tone(&worst.severity)),
            menu: waiting.iter().map(|signal| opening(signal)).collect(),
            more: None,
            placing: None,
        })
    }
}

impl Upcasters for Signals {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<Signals> {
        mozaic_fold::folded!(Signals, crate::mozaic_attention)
    }

    trait Raised {
        fn raise(&mut self, source: &str, key: &str, title: &str);
        fn titles(&self) -> Vec<String>;
    }

    impl Raised for Folded<Signals> {
        fn raise(&mut self, source: &str, key: &str, title: &str) {
            self.fold(
                "signal-raised",
                json!({
                    "source": source,
                    "key": key,
                    "severity": "warn",
                    "title": title,
                    "panel": "terminal:1",
                    "workspace": null,
                    "actions": [],
                }),
            );
        }

        fn titles(&self) -> Vec<String> {
            self.ask("signals", json!({}))
                .as_array()
                .unwrap()
                .iter()
                .map(|signal| signal["title"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    #[test]
    fn the_inbox_lists_what_needs_you_worst_first_by_workspace_and_counts_it() {
        let mut folded = folded();
        let nothing = &folded.ask("inbox", json!({}));
        assert_eq!(nothing.as_array().unwrap().len(), 1);
        assert_eq!(
            (
                &nothing[0]["_tag"],
                &nothing[0]["icon"],
                &nothing[0]["title"],
                &nothing[0]["detail"],
                &nothing[0]["action"]
            ),
            (
                &json!("empty"),
                &json!("bell"),
                &json!(NOTHING_NEEDS_YOU),
                &json!(INBOX_DETAIL),
                &Value::Null
            )
        );
        assert_eq!(folded.ask("waiting", json!({})), 0);
        for (key, severity) in [("info", "info"), ("passed", "ok"), ("failed", "bad")] {
            folded.fold(
                "signal-raised",
                json!({
                    "source": "mozaic:terminal",
                    "key": key,
                    "severity": severity,
                    "title": key,
                    "panel": "terminal:1",
                    "workspace": null,
                    "actions": [],
                }),
            );
        }
        folded.raise("mozaic:agent", "ask", "ask");
        let inbox = &folded.ask("inbox", json!({}))[0];
        assert_eq!(inbox["grouping"], "byWorkspace");
        assert_eq!(inbox["foldInFront"], true);
        let titles: Vec<&str> = inbox["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["row"]["label"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["failed", "ask", "info"]);
        assert_eq!(folded.ask("waiting", json!({})), 3);
    }

    #[test]
    fn a_workspace_row_counts_what_needs_you_there_and_each_opens_its_panel() {
        let mut folded = folded();
        let here = |panels: &[&str]| {
            let panels: Vec<_> = panels
                .iter()
                .map(|panel| json!({"panel": panel, "kind": "mozaic:terminal", "title": panel, "folder": null, "front": false}))
                .collect();
            json!({"here": {"workspace": "main", "panels": panels, "chosen": null, "home": "/Users/me"}})
        };
        assert_eq!(folded.ask("waiting-in", here(&["terminal:1"])), Value::Null);
        folded.raise("mozaic:agent", "ask", "Claude needs your approval");
        folded.fold(
            "signal-raised",
            json!({
                "source": "mozaic:terminal",
                "key": "build",
                "severity": "bad",
                "title": "make failed",
                "panel": "terminal:1",
                "workspace": null,
                "actions": [],
            }),
        );
        let row = folded.ask("waiting-in", here(&["terminal:1"]));
        assert_eq!(row["text"], "2");
        assert_eq!(row["detail"], "2 waiting");
        assert_eq!(row["tone"], "bad");
        assert_eq!(row["menu"][0]["label"], "make failed");
        assert_eq!(
            row["menu"][0]["does"],
            json!({"_tag": "panel", "value": "terminal:1"})
        );
        assert_eq!(folded.ask("waiting-in", here(&["terminal:2"])), Value::Null);
    }

    #[test]
    fn a_plain_success_is_not_kept_and_takes_its_keys_earlier_signal_with_it() {
        let mut folded = folded();
        folded.raise("mozaic:terminal", "build", "make is running");
        folded.fold(
            "signal-raised",
            json!({
                "source": "mozaic:terminal",
                "key": "build",
                "severity": "ok",
                "title": "make finished in 48s",
                "panel": "terminal:1",
                "workspace": null,
                "actions": [],
            }),
        );
        folded.fold(
            "signal-raised",
            json!({
                "source": "mozaic:terminal",
                "key": "tests",
                "severity": "ok",
                "title": "npm test finished in 1m 02s",
                "panel": "terminal:1",
                "workspace": null,
                "actions": [],
            }),
        );
        assert_eq!(folded.titles(), Vec::<String>::new());
        assert_eq!(folded.ask("waiting", json!({})), 0);
    }

    #[test]
    fn a_signal_is_keyed_by_its_source_and_key_so_raising_it_again_replaces_it() {
        let mut folded = folded();
        folded.raise("mozaic:agent", "ask-1", "Claude needs your approval");
        folded.raise("mozaic:terminal", "ask-1", "A different source, same key");
        folded.raise("mozaic:agent", "ask-1", "Claude needs your approval again");
        assert_eq!(
            folded.titles(),
            [
                "A different source, same key",
                "Claude needs your approval again"
            ]
        );
        folded.fold(
            "signal-cleared",
            json!({"source": "mozaic:agent", "key": "ask-1"}),
        );
        assert_eq!(folded.titles(), ["A different source, same key"]);
    }
}
