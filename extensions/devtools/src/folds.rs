use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use mozaic_ui::{Mark, Tone};

use crate::deploys::Deploys;
use crate::mozaic_devtools::{
    BuildFinished, BuildStarted, BuildingReply, ChangeWithClaude, ChangesSeen, ClaudeTerminal,
    CopyReset, CopyRetired, Customized, DeployAskedReply, DeployDropped, DeployFailed,
    DeployForcing, DeployHeld, DeployLanded, DeployLandedSeen, ExtensionBuilding, ExtensionBuilt,
    ExtensionMade, ExtensionTested, FeedbackAdded, FeedbackKeyReply, FeedbackOpened, FeedbackReply,
    FeedbackSent, Fold, LastBuildReply, MarksReply, OfferSuggested, Offered, PullRequestSeen,
    SendFeedback, ShippedSeen, StartFeedback, Upcasters, UpdateReply, UpdateStatusReply,
    YourExtension, YoursReply, v0_1_0, v0_2_0, v0_3_0,
};
use crate::page;

const FEEDBACK: &str = "feedback";

#[derive(Default, Serialize, Deserialize)]
pub struct Builds {
    running: Option<String>,
    last: Option<BuildFinished>,
    #[serde(default)]
    yours: Vec<YourExtension>,
    #[serde(default)]
    feedback: Option<FeedbackOpened>,
    #[serde(default)]
    sent: Vec<FeedbackSent>,
    #[serde(default)]
    deploys: Deploys,
}

impl Builds {
    fn yours_in(&mut self, folder: &str) -> &mut YourExtension {
        let at = match self.yours.iter().position(|yours| yours.folder == folder) {
            Some(at) => at,
            None => {
                self.yours.push(YourExtension {
                    name: crate::names::folder_name(folder),
                    folder: folder.to_owned(),
                    building: false,
                    last: None,
                    tested: None,
                    offered: None,
                    pull_request: None,
                    changes: None,
                    newer: None,
                    kept_since: None,
                    suggested: None,
                });
                self.yours.len() - 1
            }
        };
        &mut self.yours[at]
    }
}

impl Fold for Builds {
    fn build_started(&mut self, event: Event<BuildStarted>) -> Result<(), String> {
        self.running = Some(event.payload.command);
        Ok(())
    }

    fn build_finished(&mut self, event: Event<BuildFinished>) -> Result<(), String> {
        self.running = None;
        self.last = Some(event.payload);
        Ok(())
    }

    fn customized(&mut self, event: Event<Customized>) -> Result<(), String> {
        let Customized { name, folder } = event.payload;
        self.yours_in(&folder).name = name;
        Ok(())
    }

    fn extension_made(&mut self, event: Event<ExtensionMade>) -> Result<(), String> {
        let ExtensionMade { name, folder } = event.payload;
        self.yours_in(&folder).name = name;
        Ok(())
    }

    fn extension_building(&mut self, event: Event<ExtensionBuilding>) -> Result<(), String> {
        self.yours_in(&event.payload.folder).building = true;
        Ok(())
    }

    fn extension_tested(&mut self, event: Event<ExtensionTested>) -> Result<(), String> {
        let ExtensionTested { folder, run } = event.payload;
        self.yours_in(&folder).tested = Some(run);
        Ok(())
    }

    fn offered(&mut self, event: Event<Offered>) -> Result<(), String> {
        let Offered { folder, url, .. } = event.payload;
        let yours = self.yours_in(&folder);
        yours.offered = Some(url);
        yours.pull_request = None;
        Ok(())
    }

    fn pull_request_seen(&mut self, event: Event<PullRequestSeen>) -> Result<(), String> {
        let PullRequestSeen {
            folder,
            pull_request,
        } = event.payload;
        self.yours_in(&folder).pull_request = Some(pull_request);
        Ok(())
    }

    fn copy_retired(&mut self, event: Event<CopyRetired>) -> Result<(), String> {
        let folder = event.payload.folder;
        self.yours.retain(|yours| yours.folder != folder);
        Ok(())
    }

    fn changes_seen(&mut self, event: Event<ChangesSeen>) -> Result<(), String> {
        let ChangesSeen { folder, files } = event.payload;
        let yours = self.yours_in(&folder);
        if !files.is_empty() && yours.kept_since.is_none() {
            yours.kept_since = Some(U64(event.ts));
        }
        yours.changes = Some(files);
        Ok(())
    }

    fn shipped_seen(&mut self, event: Event<ShippedSeen>) -> Result<(), String> {
        let ShippedSeen { folder, files } = event.payload;
        self.yours_in(&folder).newer = Some(files);
        Ok(())
    }

    fn offer_suggested(&mut self, event: Event<OfferSuggested>) -> Result<(), String> {
        let OfferSuggested { folder, days } = event.payload;
        self.yours_in(&folder).suggested = Some(days);
        Ok(())
    }

    fn copy_reset(&mut self, event: Event<CopyReset>) -> Result<(), String> {
        let folder = event.payload.folder;
        self.yours.retain(|yours| yours.folder != folder);
        Ok(())
    }

    fn extension_built(&mut self, event: Event<ExtensionBuilt>) -> Result<(), String> {
        let ExtensionBuilt { folder, build } = event.payload;
        let yours = self.yours_in(&folder);
        yours.building = false;
        yours.last = Some(build);
        Ok(())
    }

    fn feedback_opened(&mut self, event: Event<FeedbackOpened>) -> Result<(), String> {
        self.feedback = Some(event.payload);
        Ok(())
    }

    fn feedback_added(&mut self, _event: Event<FeedbackAdded>) -> Result<(), String> {
        Ok(())
    }

    fn feedback_sent(&mut self, event: Event<FeedbackSent>) -> Result<(), String> {
        self.sent.push(event.payload);
        Ok(())
    }

    fn deploy_held(&mut self, event: Event<DeployHeld>) -> Result<(), String> {
        self.deploys.held(event.payload);
        Ok(())
    }

    fn deploy_landed(&mut self, event: Event<DeployLanded>) -> Result<(), String> {
        self.deploys.landed(event.payload);
        Ok(())
    }

    fn deploy_failed(&mut self, event: Event<DeployFailed>) -> Result<(), String> {
        self.deploys.failed(event.payload);
        Ok(())
    }

    fn deploy_dropped(&mut self, _event: Event<DeployDropped>) -> Result<(), String> {
        self.deploys.dropped();
        Ok(())
    }

    fn deploy_forcing(&mut self, event: Event<DeployForcing>) -> Result<(), String> {
        self.deploys.asked(event.payload.asked);
        Ok(())
    }

    fn deploy_landed_seen(&mut self, event: Event<DeployLandedSeen>) -> Result<(), String> {
        self.deploys.seen(&event.payload.commits);
        Ok(())
    }

    fn update_status(&self) -> UpdateStatusReply {
        self.deploys.status()
    }

    fn update(&self) -> UpdateReply {
        self.deploys.blocks()
    }

    fn deploy_asked(&self) -> DeployAskedReply {
        self.deploys.wants_deploy_now()
    }

    fn feedback(&self) -> FeedbackReply {
        page::feedback(self.feedback.as_ref(), &self.sent)
    }

    fn feedback_key(&self) -> FeedbackKeyReply {
        self.feedback.as_ref().map(|_| FEEDBACK.to_owned())
    }

    fn building(&self) -> BuildingReply {
        self.running.is_some()
    }

    fn last_build(&self) -> LastBuildReply {
        self.last.clone()
    }

    fn yours(&self) -> YoursReply {
        self.yours.clone()
    }

    fn marks(&self, path: String) -> MarksReply {
        self.yours
            .iter()
            .filter_map(|yours| yours.last.as_ref())
            .flat_map(|build| {
                let tone = if build.succeeded {
                    Tone::Warn
                } else {
                    Tone::Bad
                };
                build.problems.iter().map(move |problem| (problem, tone))
            })
            .filter_map(|(problem, tone)| {
                let at = problem.at.as_ref().filter(|at| at.file == path)?;
                Some(Mark {
                    line: at.line,
                    column: Some(at.column),
                    tone,
                    message: problem.message.clone(),
                })
            })
            .collect()
    }
}

impl Upcasters for Builds {
    fn change_with_claude_0_1_0(old: v0_1_0::ChangeWithClaude) -> v0_2_0::ChangeWithClaude {
        v0_2_0::ChangeWithClaude {
            text: old.text,
            about: old.about,
            context: None,
        }
    }

    fn feedback_opened_0_1_0(old: v0_1_0::FeedbackOpened) -> v0_2_0::FeedbackOpened {
        v0_2_0::FeedbackOpened {
            about: old.about,
            extensions: old.extensions,
            context: None,
        }
    }

    fn send_feedback_0_1_0(old: v0_1_0::SendFeedback) -> v0_2_0::SendFeedback {
        v0_2_0::SendFeedback {
            text: old.text,
            about: old.about,
            context: None,
        }
    }

    fn start_feedback_0_1_0(old: v0_1_0::StartFeedback) -> StartFeedback {
        StartFeedback {
            about: old.about,
            here: old.here,
            context: None,
        }
    }

    fn change_with_claude_0_2_0(old: v0_2_0::ChangeWithClaude) -> ChangeWithClaude {
        ChangeWithClaude {
            text: old.text,
            about: old.about,
            context: old.context,
            terminal: None,
        }
    }

    fn feedback_opened_0_2_0(old: v0_2_0::FeedbackOpened) -> FeedbackOpened {
        FeedbackOpened {
            about: old.about,
            extensions: old.extensions,
            context: old.context,
            terminals: Vec::new(),
        }
    }

    fn feedback_sent_0_2_0(old: v0_2_0::FeedbackSent) -> v0_3_0::FeedbackSent {
        v0_3_0::FeedbackSent {
            url: old.url,
            title: old.title,
            changing: old.changing,
            terminal: old.terminal,
            picked: None,
        }
    }

    fn send_feedback_0_2_0(old: v0_2_0::SendFeedback) -> SendFeedback {
        SendFeedback {
            text: old.text,
            about: old.about,
            context: old.context,
            terminal: None,
        }
    }

    fn feedback_sent_0_3_0(old: v0_3_0::FeedbackSent) -> FeedbackSent {
        FeedbackSent {
            url: old.url,
            title: old.title,
            changing: old.changing,
            terminal: old.terminal,
            picked: old.picked.map(|picked| ClaudeTerminal {
                terminal: picked.terminal,
                name: picked.name,
                workspace: picked.workspace,
            }),
            in_checkout: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<Builds> {
        mozaic_fold::folded!(Builds, crate::mozaic_devtools)
    }

    #[test]
    fn the_feedback_card_asks_what_and_about_what_then_shows_what_it_sent() {
        let mut folded = folded();
        assert_eq!(folded.ask("feedback-key", json!({})), Value::Null);
        folded.fold(
            "feedback-opened",
            json!({"about": "git", "extensions": ["git", "terminal"], "terminals": []}),
        );
        assert_eq!(folded.ask("feedback-key", json!({})), json!("feedback"));
        let blocks = folded.ask("feedback", json!({}));
        assert_eq!(blocks.as_array().map(Vec::len), Some(1));
        let form = &blocks[0];
        assert_eq!(form["fields"][0]["name"], "text");
        assert_eq!(form["fields"][0]["input"]["_tag"], "lines");
        assert_eq!(form["fields"][1]["value"], "git");
        let options: Vec<&Value> = form["fields"][1]["input"]["value"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| &option["label"])
            .collect();
        assert_eq!(options, ["Mozaic's window", "git", "terminal"]);
        let buttons: Vec<(&Value, &Value)> = form["buttons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|button| (&button["label"], &button["request"]))
            .collect();
        assert_eq!(
            buttons,
            [
                (
                    &json!("Send as an issue"),
                    &json!("mozaic:devtools/send-feedback")
                ),
                (
                    &json!("Change it with your agent"),
                    &json!("mozaic:devtools/change-with-claude")
                ),
            ]
        );
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        folded.fold(
            "feedback-sent",
            json!({"url": url, "title": "Show ahead counts", "changing": "git", "terminal": "terminal:1"}),
        );
        let blocks = folded.ask("feedback", json!({}));
        assert_eq!(blocks.as_array().map(Vec::len), Some(2));
        assert_eq!(
            blocks[0]["value"],
            format!("Sent [#42]({url}): Show ahead counts")
        );
        assert_eq!(blocks[1]["label"], "Claude is changing git");
        assert_eq!(
            blocks[1]["detail"],
            "In the Extension: git workspace. Try it as it rebuilds, then click Offer it back… on its page in Extensions: the pull request fixes #42."
        );
        assert_eq!(blocks[1]["panel"], "terminal:1");
    }

    #[test]
    fn an_issue_opened_in_the_browser_says_so_instead_of_giving_a_number() {
        let mut folded = folded();
        let url =
            "https://github.com/autumn-air/mozaic/issues/new?labels=feedback&title=Show&body=x";
        folded.fold(
            "feedback-sent",
            json!({"url": url, "title": "Show ahead counts", "changing": "git", "terminal": "terminal:1"}),
        );
        let blocks = folded.ask("feedback", json!({}));
        assert_eq!(
            blocks[0]["value"],
            format!(
                "Opened [your issue]({url}) in your browser, filled in: press Submit new issue there to send it. Show ahead counts"
            )
        );
        assert_eq!(
            blocks[1]["detail"],
            "In the Extension: git workspace. Try it as it rebuilds, then click Offer it back… on its page in Extensions."
        );
    }

    #[test]
    fn the_feedback_card_opens_to_exactly_what_sending_would_post() {
        let mut folded = folded();
        folded.fold(
            "feedback-opened",
            json!({"about": "git", "extensions": ["git"], "terminals": []}),
        );
        let blocks = folded.ask("feedback", json!({}));
        assert_eq!(blocks.as_array().unwrap().len(), 1);
        assert_eq!(
            blocks[0]["preview"],
            json!({
                "label": "What's sent (public on GitHub)",
                "request": "mozaic:devtools/preview-feedback",
                "payload": "{}",
                "strm": null,
                "confirm": null,
            })
        );
    }

    fn claude(terminal: &str, name: &str, workspace: &str) -> Value {
        json!({"terminal": terminal, "name": name, "workspace": workspace})
    }

    #[test]
    fn the_feedback_card_asks_which_claude_changes_it_only_when_claude_is_running() {
        let mut folded = folded();
        folded.fold(
            "feedback-opened",
            json!({"about": "git", "extensions": ["git"], "terminals": [
                claude("terminal:1", "mozaic", "Main"),
                claude("terminal:2", "~", "Main"),
                claude("terminal:3", "mozaic", "Worktree"),
            ]}),
        );
        let form = &folded.ask("feedback", json!({}))[0];
        let claude_in = &form["fields"][2];
        assert_eq!(
            (&claude_in["name"], &claude_in["label"], &claude_in["value"]),
            (&json!("terminal"), &json!("Claude in"), &json!(""))
        );
        let options: Vec<(&Value, &Value)> = claude_in["input"]["value"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| (&option["value"], &option["label"]))
            .collect();
        assert_eq!(
            options,
            [
                (&json!(""), &json!("its workspace")),
                (&json!("terminal:1"), &json!("mozaic · Main")),
                (&json!("terminal:2"), &json!("~")),
                (&json!("terminal:3"), &json!("mozaic · Worktree")),
            ]
        );
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        folded.fold(
            "feedback-sent",
            json!({"url": url, "title": "Show ahead counts", "changing": "git", "terminal": "terminal:3",
                "picked": claude("terminal:3", "mozaic", "Worktree")}),
        );
        let row = &folded.ask("feedback", json!({}))[1];
        assert_eq!(row["label"], "Claude is changing git");
        assert_eq!(
            row["detail"],
            "In mozaic in the Worktree workspace, working in your copy's folder. Try it as it rebuilds, then click Offer it back… on its page in Extensions: the pull request fixes #42."
        );
        assert_eq!(row["panel"], "terminal:3");
    }

    #[test]
    fn a_feedback_card_from_before_claude_could_be_picked_lists_no_terminals() {
        let mut folded = folded();
        folded.fold_at(
            "feedback-opened",
            "0.2.0",
            json!({"about": "git", "extensions": ["git"], "context": null}),
        );
        let opened = folded.state.feedback.as_ref().unwrap();
        assert!(opened.terminals.is_empty());
        let names: Vec<Value> = folded.ask("feedback", json!({}))[0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field["name"].clone())
            .collect();
        assert_eq!(names, [json!("text"), json!("about")]);
        folded.fold_at(
            "feedback-sent",
            "0.2.0",
            json!({"url": "https://github.com/autumn-air/mozaic/issues/42", "title": "Show ahead counts",
                "changing": "git", "terminal": "terminal:1"}),
        );
        assert_eq!(folded.state.sent[0].picked, None);
    }

    #[test]
    fn the_feedback_card_says_claude_is_changing_mozaics_checkout_when_it_is() {
        let folder = "/Users/me/source/mozaic/extensions/git";
        let detail = |picked: Value| {
            let mut folded = folded();
            folded.fold(
                "feedback-sent",
                json!({"url": "https://github.com/autumn-air/mozaic/issues/42", "title": "Show ahead counts",
                    "changing": "git", "terminal": "terminal:3", "picked": picked, "inCheckout": folder}),
            );
            folded.ask("feedback", json!({}))[1]["detail"].clone()
        };
        assert_eq!(
            detail(Value::Null),
            "Working in /Users/me/source/mozaic/extensions/git on a branch of Mozaic's checkout. Claude will say how to try it, and its commit fixes #42."
        );
        assert_eq!(
            detail(claude("terminal:3", "mozaic", "Main")),
            "In mozaic in the Main workspace, working in /Users/me/source/mozaic/extensions/git on a branch of Mozaic's checkout. Claude will say how to try it, and its commit fixes #42."
        );
    }

    #[test]
    fn feedback_sent_before_core_changes_was_changed_in_a_copy() {
        let mut folded = folded();
        folded.fold_at(
            "feedback-sent",
            "0.3.0",
            json!({"url": "https://github.com/autumn-air/mozaic/issues/42", "title": "Show ahead counts",
                "changing": "git", "terminal": "terminal:3", "picked": claude("terminal:3", "mozaic", "Main")}),
        );
        let sent = &folded.state.sent[0];
        assert_eq!(sent.in_checkout, None);
        assert_eq!(
            sent.picked.as_ref().map(|picked| picked.terminal.as_str()),
            Some("terminal:3")
        );
    }

    #[test]
    fn the_feedback_card_leaves_change_it_with_claude_on_for_mozaics_window() {
        let mut folded = folded();
        folded.fold(
            "feedback-opened",
            json!({"about": "window", "extensions": ["git"], "terminals": []}),
        );
        assert_eq!(folded.ask("feedback", json!({}))[0]["off"], Value::Null);
    }

    #[test]
    fn the_feedback_card_shows_what_you_right_clicked_above_your_note() {
        let mut folded = folded();
        let fields = |folded: &Folded<Builds>| -> Vec<(Value, Value)> {
            folded.ask("feedback", json!({}))[0]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|field| (field["name"].clone(), field["input"]["_tag"].clone()))
                .collect()
        };
        folded.fold_at(
            "feedback-opened",
            "0.1.0",
            json!({"about": "git", "extensions": ["git"]}),
        );
        assert_eq!(
            fields(&folded),
            [
                (json!("text"), json!("lines")),
                (json!("about"), json!("choice"))
            ]
        );
        let context = "From the text I selected:\n```\nhello\n```";
        folded.fold(
            "feedback-opened",
            json!({"about": "web", "extensions": ["web"], "context": context, "terminals": []}),
        );
        assert_eq!(
            fields(&folded),
            [
                (json!("context"), json!("removable")),
                (json!("text"), json!("lines")),
                (json!("about"), json!("choice")),
            ]
        );
        let form = &folded.ask("feedback", json!({}))[0];
        assert_eq!(form["fields"][0]["label"], "Context");
        assert_eq!(form["fields"][0]["value"], context);
    }

    #[test]
    fn your_extensions_follow_each_build_test_and_offer() {
        let mut folded = folded();
        assert!(folded.state.yours().is_empty());
        folded.fold("customized", json!({"name": "git", "folder": "/yours/git"}));
        folded.fold("extension-building", json!({"folder": "/yours/git"}));
        assert!(folded.state.yours()[0].building);
        folded.fold(
            "extension-built",
            json!({"folder": "/yours/git", "build": {"succeeded": false, "ms": "180", "problems": [
                {"message": "expected `;`", "at": {"file": "/yours/git/src/lib.rs", "line": 20, "column": 15}},
                {"message": "linking failed", "at": null},
            ]}}),
        );
        let git = &folded.state.yours()[0];
        assert!(!git.building);
        let last = git.last.as_ref().unwrap();
        assert_eq!((last.succeeded, last.problems.len()), (false, 2));
        folded.fold(
            "extension-tested",
            json!({"folder": "/yours/git", "run": {"passed": false, "summary": "test result: FAILED. 3 passed; 1 failed"}}),
        );
        let url = "https://github.com/autumn-air/mozaic/pull/7";
        folded.fold(
            "offered",
            json!({"name": "git", "folder": "/yours/git", "url": url}),
        );
        let git = &folded.state.yours()[0];
        assert_eq!(git.tested.as_ref().map(|run| run.passed), Some(false));
        assert_eq!(git.offered.as_deref(), Some(url));
        assert_eq!(folded.state.yours().len(), 1);
    }

    #[test]
    fn a_copy_keeps_how_it_differs_from_the_shipped_one_until_it_is_reset() {
        let mut folded = folded();
        folded.fold("customized", json!({"name": "git", "folder": "/yours/git"}));
        folded.fold(
            "extension-made",
            json!({"name": "notes", "folder": "/yours/notes"}),
        );
        let patch = |hash: &str| json!({"hash": hash, "bytes": "120"});
        folded.fold(
            "changes-seen",
            json!({"folder": "/yours/git", "files": [
                {"path": "src/folds.rs", "patch": patch("aa"), "added": 3, "removed": 1},
            ]}),
        );
        folded.fold(
            "shipped-seen",
            json!({"folder": "/yours/git", "files": [
                {"path": "src/reactor.rs", "patch": patch("cc"), "added": 7, "removed": 2},
            ]}),
        );
        let git = &folded.state.yours()[0];
        assert_eq!(git.changes.as_ref().unwrap()[0].patch.hash, "aa");
        assert_eq!(git.newer.as_ref().unwrap()[0].added, 7);
        assert_eq!(folded.state.yours()[1].changes, None);
        folded.fold("copy-reset", json!({"name": "git", "folder": "/yours/git"}));
        let names: Vec<String> = folded
            .state
            .yours()
            .into_iter()
            .map(|yours| yours.name)
            .collect();
        assert_eq!(names, ["notes"]);
    }

    #[test]
    fn a_copy_remembers_when_its_changes_were_first_seen_and_that_a_suggestion_was_made() {
        let mut folded = folded();
        folded.fold("customized", json!({"name": "git", "folder": "/yours/git"}));
        folded.fold("changes-seen", json!({"folder": "/yours/git", "files": []}));
        assert_eq!(folded.state.yours()[0].kept_since, None);
        let patch = json!({"hash": "aa", "bytes": "120"});
        let changed = json!({"folder": "/yours/git", "files": [
            {"path": "src/folds.rs", "patch": patch, "added": 3, "removed": 1},
        ]});
        folded.fold("changes-seen", changed.clone());
        let first = folded.state.yours()[0].kept_since;
        assert!(first.is_some());
        folded.fold("changes-seen", changed);
        folded.fold("changes-seen", json!({"folder": "/yours/git", "files": []}));
        assert_eq!(folded.state.yours()[0].kept_since, first);
        assert_eq!(folded.state.yours()[0].suggested, None);
        folded.fold(
            "offer-suggested",
            json!({"folder": "/yours/git", "days": 8}),
        );
        assert_eq!(folded.state.yours()[0].suggested, Some(8));
    }

    #[test]
    fn an_offered_copy_keeps_what_github_said_until_it_is_offered_again_or_retires() {
        let mut folded = folded();
        folded.fold("customized", json!({"name": "git", "folder": "/yours/git"}));
        let url = "https://github.com/autumn-air/mozaic/pull/7";
        folded.fold(
            "offered",
            json!({"name": "git", "folder": "/yours/git", "url": url}),
        );
        folded.fold(
            "pull-request-seen",
            json!({"folder": "/yours/git", "pullRequest": {"url": url, "title": "Show the stash count", "state": "open", "review": "changesRequested"}}),
        );
        let seen = folded.state.yours()[0].pull_request.clone().unwrap();
        assert_eq!(
            seen.review,
            crate::mozaic_devtools::Review::ChangesRequested
        );
        folded.fold(
            "offered",
            json!({"name": "git", "folder": "/yours/git", "url": url}),
        );
        assert_eq!(folded.state.yours()[0].pull_request, None);
        folded.fold(
            "copy-retired",
            json!({"name": "git", "folder": "/yours/git"}),
        );
        assert!(folded.state.yours().is_empty());
    }

    #[test]
    fn the_last_build_of_mozaic_is_kept_and_a_running_one_is_known() {
        let mut folded = folded();
        assert_eq!(folded.state.last_build(), None);
        folded.fold("build-started", json!({"command": "scripts/build-wasm"}));
        assert!(folded.state.building());
        folded.fold(
            "build-finished",
            json!({"succeeded": false, "summary": "Failed: error[E0425]: cannot find value", "ms": "900"}),
        );
        assert!(!folded.state.building());
        let last = folded.state.last_build().unwrap();
        assert_eq!(
            (last.succeeded, last.summary.as_str()),
            (false, "Failed: error[E0425]: cannot find value")
        );
    }

    #[test]
    fn a_file_is_marked_where_the_last_build_of_its_extension_found_problems() {
        let mut folded = folded();
        let problem = |file: &str, line: u32| json!({"message": "expected `;`", "at": {"file": file, "line": line, "column": 15}});
        folded
            .try_fold(
                "extension-built",
                json!({"folder": "/yours/git", "build": {"succeeded": false, "problems": [
                    problem("/yours/git/src/lib.rs", 20),
                    problem("/yours/git/src/other.rs", 4),
                    {"message": "linking failed", "at": null},
                ], "ms": "900"}}),
            )
            .unwrap();
        let marks = folded.ask("marks", json!({"path": "/yours/git/src/lib.rs"}));
        assert_eq!(
            marks,
            json!([{"line": 20, "column": 15, "tone": "bad", "message": "expected `;`"}])
        );
        folded
            .try_fold(
                "extension-built",
                json!({"folder": "/yours/git", "build": {"succeeded": true, "problems": [], "ms": "800"}}),
            )
            .unwrap();
        assert_eq!(
            folded.ask("marks", json!({"path": "/yours/git/src/lib.rs"})),
            json!([])
        );
        folded
            .try_fold(
                "extension-built",
                json!({"folder": "/yours/git", "build": {"succeeded": true, "problems": [
                    {"message": "`me:git/seen` has no doc comment (docs)", "at": {"file": "/yours/git/wit/git.wit", "line": 9, "column": 3}},
                ], "ms": "800"}}),
            )
            .unwrap();
        assert_eq!(
            folded.ask("marks", json!({"path": "/yours/git/wit/git.wit"})),
            json!([{"line": 9, "column": 3, "tone": "warn", "message": "`me:git/seen` has no doc comment (docs)"}])
        );
    }

    fn held(folded: &mut Folded<Builds>, held: &[&str], why: &str) {
        folded.fold("deploy-held", json!({"held": held, "why": why}));
    }

    fn landed(folded: &mut Folded<Builds>, landed: &[&str], merged: Value) {
        folded.fold("deploy-landed", json!({"landed": landed, "merged": merged}));
    }

    fn update_blocks(folded: &Folded<Builds>) -> Vec<Value> {
        folded.ask("update", json!({})).as_array().unwrap().clone()
    }

    fn banner(blocks: &[Value]) -> &Value {
        blocks
            .iter()
            .find_map(|block| block.get("title").map(|_| block))
            .expect("a banner")
    }

    #[test]
    fn the_update_chip_says_nothing_until_a_deploy_holds_something_or_lands() {
        let folded = folded();
        assert_eq!(folded.ask("update-status", json!({})), Value::Null);
        assert_eq!(folded.ask("deploy-asked", json!({})), json!(false));
        let blocks = update_blocks(&folded);
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            blocks[0]["value"],
            "Nothing is waiting. A merge to main deploys itself."
        );
    }

    #[test]
    fn a_held_update_says_what_waits_and_why_and_offers_deploy_now() {
        let mut folded = folded();
        held(
            &mut folded,
            &["extension agent", "the window"],
            "mozaic · mozaic: 2 subagents working",
        );
        let status = folded.ask("update-status", json!({}));
        assert_eq!(status["text"], "Update waiting");
        assert_eq!(status["tone"], "warn");
        assert_eq!(
            status["detail"],
            "Mozaic update waiting: installs extension agent, the window once no Claude is mid-work"
        );
        let blocks = update_blocks(&folded);
        let waiting = banner(&blocks);
        assert_eq!(waiting["title"], "Update waiting");
        assert_eq!(waiting["output"], "mozaic · mozaic: 2 subagents working");
        assert_eq!(waiting["primary"]["label"], "Deploy now");
        assert_eq!(waiting["primary"]["request"], "mozaic:devtools/deploy-now");
        assert_eq!(
            waiting["primary"]["confirm"],
            "Install it now? Every Claude restarts and the helpers they started stop."
        );
    }

    #[test]
    fn deploy_now_is_asked_once_and_the_banner_stops_offering_it() {
        let mut folded = folded();
        held(&mut folded, &["extension agent"], "");
        folded.fold("deploy-forcing", json!({"asked": true}));
        assert_eq!(folded.ask("deploy-asked", json!({})), json!(true));
        let blocks = update_blocks(&folded);
        let waiting = banner(&blocks);
        assert_eq!(waiting["primary"], Value::Null);
        assert_eq!(waiting["output"], Value::Null);
        assert_eq!(
            waiting["detail"],
            "Deploy now was asked for: it installs at the next check."
        );
        folded.fold("deploy-forcing", json!({"asked": false}));
        assert_eq!(folded.ask("deploy-asked", json!({})), json!(false));
    }

    #[test]
    fn a_landing_clears_the_hold_says_updated_and_lists_the_merges_with_their_decisions() {
        let mut folded = folded();
        held(&mut folded, &["extension agent"], "x");
        landed(
            &mut folded,
            &["extension agent", "the window"],
            json!([
                {"commit": "abc1234", "title": "Fewer reloads", "decision": "D332"},
                {"commit": "def5678", "title": "A quick fix"},
            ]),
        );
        let status = folded.ask("update-status", json!({}));
        assert_eq!(status["text"], "Updated");
        assert_eq!(status["tone"], "ok");
        assert_eq!(status["detail"], "Updated: extension agent, the window");
        assert_eq!(folded.ask("deploy-asked", json!({})), json!(false));
        let blocks = update_blocks(&folded);
        let labels: Vec<(&Value, &Value)> = blocks
            .iter()
            .filter_map(|block| Some((block.get("label")?, &block["detail"])))
            .collect();
        assert_eq!(
            labels,
            [
                (&json!("extension agent"), &Value::Null),
                (&json!("the window"), &Value::Null),
                (&json!("Fewer reloads"), &json!("D332 \u{b7} abc1234")),
                (&json!("A quick fix"), &json!("def5678")),
            ]
        );
        let headings: Vec<&Value> = blocks
            .iter()
            .filter(|block| block.get("value").is_some())
            .map(|block| &block["value"])
            .collect();
        assert_eq!(headings, ["Landed", "Merged"]);
    }

    #[test]
    fn updated_goes_after_its_minute_and_the_list_stays() {
        let mut folded = folded();
        landed(
            &mut folded,
            &["the window"],
            json!([{"commit": "abc1234", "title": "A change", "decision": "D340"}]),
        );
        folded.fold("deploy-landed-seen", json!({"commits": ["zzz9999"]}));
        assert_eq!(folded.ask("update-status", json!({}))["text"], "Updated");
        folded.fold("deploy-landed-seen", json!({"commits": ["abc1234"]}));
        assert_eq!(folded.ask("update-status", json!({})), Value::Null);
        assert_eq!(update_blocks(&folded).len(), 4);
    }

    #[test]
    fn a_landing_of_nothing_clears_a_hold_without_saying_updated() {
        let mut folded = folded();
        held(&mut folded, &["the window"], "");
        landed(&mut folded, &[], json!([]));
        assert_eq!(folded.ask("update-status", json!({})), Value::Null);
        assert_eq!(update_blocks(&folded).len(), 1);
    }

    #[test]
    fn a_failed_update_says_so_until_the_next_one_and_a_dropped_hold_clears() {
        let mut folded = folded();
        folded.fold("deploy-failed", json!({"problem": "window build failed"}));
        let status = folded.ask("update-status", json!({}));
        assert_eq!(status["text"], "Update failed");
        assert_eq!(status["tone"], "bad");
        let blocks = update_blocks(&folded);
        let failed = banner(&blocks);
        assert_eq!(failed["title"], "The last update failed");
        assert_eq!(failed["output"], "window build failed");
        held(&mut folded, &["the window"], "");
        assert_eq!(
            folded.ask("update-status", json!({}))["text"],
            "Update waiting"
        );
        folded.fold("deploy-dropped", json!({"reason": "the watcher stopped"}));
        assert_eq!(folded.ask("update-status", json!({})), Value::Null);
    }
}
