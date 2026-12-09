use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::draw;
use crate::mozaic_control::{
    ActionsKnown, ControlSeen, Fold, KnownReply, NeedsReply, SectionReply, SeenReply, Upcasters,
};

#[derive(Default, Serialize, Deserialize)]
pub struct Control {
    seen: Option<ControlSeen>,
    known: Option<ActionsKnown>,
}

impl Fold for Control {
    fn control_seen(&mut self, event: Event<ControlSeen>) -> Result<(), String> {
        self.seen = Some(event.payload);
        Ok(())
    }

    fn actions_known(&mut self, event: Event<ActionsKnown>) -> Result<(), String> {
        self.known = Some(event.payload);
        Ok(())
    }

    fn seen(&self) -> SeenReply {
        self.seen.clone()
    }

    fn known(&self) -> KnownReply {
        self.known.clone()
    }

    fn needs(&self) -> NeedsReply {
        let waiting = self.seen.as_ref().map_or(0, |seen| seen.needs.len());
        u32::try_from(waiting).unwrap_or(u32::MAX)
    }

    fn section(&self) -> SectionReply {
        let known = self.known.clone().unwrap_or(ActionsKnown {
            stop: false,
            resume: false,
            end: false,
            r#move: false,
        });
        let nothing = ControlSeen {
            needs: Vec::new(),
            threads: Vec::new(),
        };
        draw::blocks(self.seen.as_ref().unwrap_or(&nothing), &known)
    }
}

impl Upcasters for Control {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<Control> {
        mozaic_fold::folded!(Control, crate::mozaic_control)
    }

    fn need(severity: &str, title: &str, actions: Value) -> Value {
        json!({
            "source": "mozaic:agent", "key": title, "severity": severity, "title": title,
            "panel": "terminal:a", "workspace": null, "actions": actions
        })
    }

    fn thread(strm: &str, workspace: Option<&str>, state: &str, place: Option<&str>) -> Value {
        json!({
            "strm": strm, "panel": "home", "workspace": workspace, "provider": "ds9/box",
            "providerName": "Claude", "place": place, "state": state, "since": "1",
            "sinceText": "09:02", "reason": null, "waiting": false
        })
    }

    fn known(stop: bool, resume: bool, end: bool, move_: bool) -> Value {
        json!({"stop": stop, "resume": resume, "end": end, "move": move_})
    }

    fn seen(folded: &mut Folded<Control>, needs: Value, threads: Value) {
        folded.fold("control-seen", json!({"needs": needs, "threads": threads}));
    }

    fn labels(entry: &Value) -> Vec<String> {
        entry["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|action| action["label"].as_str().unwrap().to_owned())
            .collect()
    }

    fn listings(folded: &Folded<Control>) -> Vec<Value> {
        folded
            .ask("section", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| block["_tag"] == "listing")
            .cloned()
            .collect()
    }

    #[test]
    fn needs_show_their_own_answers_then_dismiss_and_count_on_the_badge() {
        let mut folded = folded();
        assert_eq!(folded.ask("needs", json!({})), 0);
        let allow = json!([{"label": "Allow", "strm": "terminal:a", "request": "mozaic:agent/answer-ask", "payload": "{\"ask\":\"1\"}"}]);
        seen(
            &mut folded,
            json!([
                need("bad", "npm test failed", json!([])),
                need("warn", "Claude needs your approval", allow)
            ]),
            json!([]),
        );
        assert_eq!(folded.ask("needs", json!({})), 2);
        let needs = &listings(&folded)[0];
        assert_eq!(needs["stacked"], true);
        let approval = &needs["entries"][1];
        assert_eq!(labels(approval), ["Allow", "Dismiss"]);
        assert_eq!(approval["row"]["panel"], "terminal:a");
        assert_eq!(approval["actions"][0]["strm"], "terminal:a");
        assert_eq!(
            approval["actions"][1]["request"],
            "mozaic:attention/dismiss"
        );
        assert_eq!(approval["actions"][1]["strm"], "mozaic:attention");
    }

    #[test]
    fn threads_are_grouped_by_workspace_with_counts_in_the_footer() {
        let mut folded = folded();
        folded.fold("actions-known", known(true, true, true, false));
        let mut waiting = thread("terminal:b", Some("main"), "live", None);
        waiting["waiting"] = json!(true);
        seen(
            &mut folded,
            json!([]),
            json!([
                thread("terminal:a", Some("main"), "live", None),
                waiting,
                thread("terminal:c", Some("side"), "stopped", None),
            ]),
        );
        let blocks = folded.ask("section", json!({}));
        let threads = blocks
            .as_array()
            .unwrap()
            .iter()
            .find(|block| block["grouping"] == "byWorkspace")
            .unwrap();
        assert_eq!(threads["entries"].as_array().unwrap().len(), 3);
        let first = &threads["entries"][0];
        assert_eq!(first["row"]["panel"], "terminal:a");
        assert_eq!(first["badges"][0]["text"], "Claude");
        assert_eq!(first["badges"][1]["text"], "Laptop");
        assert_eq!(first["row"]["detail"], "since 09:02");
        assert_eq!(first["mark"], "working");
        assert_eq!(threads["entries"][1]["mark"], "waiting");
        assert_eq!(labels(&threads["entries"][1]), ["End"]);
        let footer = blocks.as_array().unwrap().last().unwrap();
        assert_eq!(footer["value"], "1 running · 1 stopped · 1 waiting on you");
    }

    #[test]
    fn a_button_shows_only_when_its_request_is_known_and_the_session_can_use_it() {
        let mut folded = folded();
        seen(
            &mut folded,
            json!([]),
            json!([
                thread(
                    "terminal:a",
                    Some("main"),
                    "live",
                    Some("sandbox box · laptop")
                ),
                thread(
                    "terminal:b",
                    Some("main"),
                    "stopped",
                    Some("sandbox box · cloud")
                ),
                thread("terminal:c", Some("main"), "ended", None),
            ]),
        );
        let none = &listings(&folded)[0];
        assert!(
            none["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| labels(entry).is_empty())
        );

        folded.fold("actions-known", known(true, true, true, false));
        let without_move = &listings(&folded)[0];
        assert_eq!(labels(&without_move["entries"][0]), ["Stop", "End"]);
        assert_eq!(labels(&without_move["entries"][1]), ["Resume", "End"]);
        assert!(labels(&without_move["entries"][2]).is_empty());
        let end = &without_move["entries"][0]["actions"][1];
        assert!(end["confirm"].as_str().unwrap().contains("will not resume"));

        folded.fold("actions-known", known(true, true, true, true));
        let with_move = &listings(&folded)[0];
        assert_eq!(
            labels(&with_move["entries"][0]),
            ["Stop", "Move to the cloud", "End"]
        );
        let moving = &with_move["entries"][0]["actions"][1];
        assert_eq!(moving["request"], "mozaic:ds9/move-sandbox");
        assert_eq!(moving["strm"], "mozaic:ds9");
        assert_eq!(
            moving["payload"],
            "{\"name\":\"box\",\"now\":false,\"to\":\"cloud\"}"
        );
        assert_eq!(with_move["entries"][0]["badges"][1]["text"], "box");
        assert_eq!(with_move["entries"][1]["badges"][1]["text"], "Cloud");
        assert_eq!(labels(&with_move["entries"][1]), ["Resume", "End"]);
    }

    #[test]
    fn stop_and_resume_are_asked_on_the_session_and_keep_its_conversation() {
        let mut folded = folded();
        folded.fold("actions-known", known(true, true, true, false));
        seen(
            &mut folded,
            json!([]),
            json!([
                thread("terminal:a", Some("main"), "live", None),
                thread("terminal:b", Some("main"), "failed", None),
            ]),
        );
        let entries = &listings(&folded)[0]["entries"];
        let stop = &entries[0]["actions"][0];
        assert_eq!(
            (&stop["request"], &stop["strm"], &stop["confirm"]),
            (
                &json!("mozaic:agent/stop-session"),
                &json!("terminal:a"),
                &Value::Null
            )
        );
        let resume = &entries[1]["actions"][0];
        assert_eq!(
            (&resume["request"], &resume["strm"]),
            (&json!("mozaic:agent/resume-wanted"), &json!("terminal:b"))
        );
    }
}
