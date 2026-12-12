use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::checks::{change_text, yours};
use crate::counting::{self, KEPT_COMMANDS, KEPT_PAIRS, KEPT_PANELS};
use crate::mozaic_tune::{
    AppReply, CommandTyped, Counter, CounterKind, DigestReply, Fold, Held, Kept, Known,
    LastReviewReply, MomentKind, MomentNoted, OpenReply, PanelsOpened, ReviewFailed,
    ReviewFinished, ReviewNote, ReviewStarted, Revision, SentForYou, TuneUpApplied, TuneUpDenied,
    TuneUpReply, TuneUpRevised, TuneUpState, TuneUpUndone, TuneUpWatched, Upcasters,
};
use crate::page::{self, View};

pub const KEPT_MOMENTS: usize = 400;
pub const KEPT_CHARS: usize = 60_000;
const KEPT_CLAUDES: usize = 6;
const KEPT_TUNE_UPS: usize = 60;
const RELABEL_WITHIN_MS: u64 = 120_000;

#[derive(Default, Serialize, Deserialize)]
pub struct Tuning {
    next: u32,
    moments: Vec<Kept>,
    chars: usize,
    held: Vec<Held>,
    reviews: u32,
    last: Option<ReviewNote>,
    reviewing: bool,
    clock: u64,
    #[serde(default)]
    commands: Vec<Counter>,
    #[serde(default)]
    pairs: Vec<Counter>,
    #[serde(default)]
    panels: Vec<Counter>,
}

fn weight(kept: &Kept) -> usize {
    kept.moment.words.chars().count()
        + kept
            .moment
            .before
            .as_ref()
            .map_or(0, |before| before.chars().count())
}

impl Tuning {
    fn tick(&mut self, ts: u64) {
        self.clock = self.clock.max(ts);
    }

    fn drop_oldest_moments(&mut self) {
        let mut cut = 0;
        while self.moments.len() - cut > KEPT_MOMENTS
            || (self.chars > KEPT_CHARS && self.moments.len() - cut > 1)
        {
            self.chars = self.chars.saturating_sub(weight(&self.moments[cut]));
            cut += 1;
        }
        self.moments.drain(..cut);
    }

    fn drop_oldest_tune_ups(&mut self) {
        while self.held.len() > KEPT_TUNE_UPS {
            let closed = self
                .held
                .iter()
                .position(|held| !matches!(held.state, TuneUpState::Open | TuneUpState::Applied(_)))
                .unwrap_or(0);
            self.held.remove(closed);
        }
    }

    fn deciding(&mut self, id: &str, state: TuneUpState) -> Result<(), String> {
        let held = self
            .held
            .iter_mut()
            .find(|held| held.proposal.id == id)
            .ok_or_else(|| format!("no tune-up {id}"))?;
        held.state = state;
        Ok(())
    }

    fn claudes(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for kept in self.moments.iter().rev() {
            let moment = &kept.moment;
            if !yours(moment.kind)
                || found
                    .iter()
                    .any(|(terminal, _)| *terminal == moment.terminal)
            {
                continue;
            }
            let place = moment
                .folder
                .as_deref()
                .and_then(|folder| folder.rsplit('/').next())
                .filter(|name| !name.is_empty())
                .unwrap_or("a terminal");
            let same = found
                .iter()
                .filter(|(_, label)| label.starts_with(&format!("Claude in {place}")))
                .count();
            let label = match same {
                0 => format!("Claude in {place}"),
                again => format!("Claude in {place} ({})", again + 1),
            };
            found.push((moment.terminal.clone(), label));
            if found.len() == KEPT_CLAUDES {
                break;
            }
        }
        found
    }

    fn counts(&self) -> Vec<(MomentKind, u32)> {
        const KINDS: [MomentKind; 10] = [
            MomentKind::Prompt,
            MomentKind::SentForYou,
            MomentKind::Steered,
            MomentKind::Stopped,
            MomentKind::Denied,
            MomentKind::Answered,
            MomentKind::AnswerChanged,
            MomentKind::ToolFailed,
            MomentKind::OlderReply,
            MomentKind::SkillOutput,
        ];
        KINDS
            .iter()
            .map(|kind| {
                let count = self
                    .moments
                    .iter()
                    .filter(|kept| kept.moment.kind == *kind)
                    .count();
                (*kind, count as u32)
            })
            .collect()
    }
}

impl Fold for Tuning {
    fn moment_noted(&mut self, event: Event<MomentNoted>) -> Result<(), String> {
        self.tick(event.ts);
        let kept = Kept {
            id: self.next,
            moment: event.payload.moment,
        };
        self.next += 1;
        self.chars += weight(&kept);
        self.moments.push(kept);
        self.drop_oldest_moments();
        Ok(())
    }

    fn command_typed(&mut self, event: Event<CommandTyped>) -> Result<(), String> {
        self.tick(event.ts);
        let CommandTyped {
            line,
            folder,
            after,
        } = event.payload;
        if let Some(earlier) = after {
            counting::bump(
                &mut self.pairs,
                KEPT_PAIRS,
                CounterKind::Pair,
                vec![earlier, line.clone()],
                Some(folder.clone()),
                event.ts,
            );
        }
        counting::bump(
            &mut self.commands,
            KEPT_COMMANDS,
            CounterKind::Command,
            vec![line],
            Some(folder),
            event.ts,
        );
        Ok(())
    }

    fn panels_opened(&mut self, event: Event<PanelsOpened>) -> Result<(), String> {
        self.tick(event.ts);
        let PanelsOpened { workspace, kind } = event.payload;
        counting::bump(
            &mut self.panels,
            KEPT_PANELS,
            CounterKind::Panel,
            vec![kind],
            Some(workspace),
            event.ts,
        );
        Ok(())
    }

    fn sent_for_you(&mut self, event: Event<SentForYou>) -> Result<(), String> {
        self.tick(event.ts);
        let SentForYou { terminal, at } = event.payload;
        let found = self.moments.iter_mut().rev().find(|kept| {
            kept.moment.terminal == terminal
                && kept.moment.kind == MomentKind::Prompt
                && kept.moment.at.0 <= at.0
                && at.0 - kept.moment.at.0 <= RELABEL_WITHIN_MS
        });
        if let Some(kept) = found {
            self.chars = self.chars.saturating_sub(weight(kept));
            kept.moment.kind = MomentKind::SentForYou;
            kept.moment.words = "(a prompt an extension sent for you)".to_owned();
            kept.moment.marks.clear();
            self.chars += weight(kept);
        }
        Ok(())
    }

    fn review_started(&mut self, event: Event<ReviewStarted>) -> Result<(), String> {
        self.tick(event.ts);
        self.reviewing = true;
        self.reviews = self.reviews.max(event.payload.review);
        Ok(())
    }

    fn review_finished(&mut self, event: Event<ReviewFinished>) -> Result<(), String> {
        self.tick(event.ts);
        let finished = event.payload;
        self.reviewing = false;
        self.reviews = self.reviews.max(finished.review);
        self.last = Some(ReviewNote {
            review: finished.review,
            at: mozaic_wit_json::U64(event.ts),
            read: finished.read,
            found: finished.proposals.len() as u32,
            note: finished.note,
            prompt: Some(finished.prompt),
            answer: Some(finished.answer),
            failed: None,
        });
        for proposal in finished.proposals {
            if !self.held.iter().any(|held| held.proposal.id == proposal.id) {
                self.held.push(Held {
                    proposal,
                    state: TuneUpState::Open,
                    revision: None,
                });
            }
        }
        self.drop_oldest_tune_ups();
        Ok(())
    }

    fn review_failed(&mut self, event: Event<ReviewFailed>) -> Result<(), String> {
        self.tick(event.ts);
        self.reviewing = false;
        self.reviews = self.reviews.max(event.payload.review);
        self.last = Some(ReviewNote {
            review: event.payload.review,
            at: mozaic_wit_json::U64(event.ts),
            read: 0,
            found: 0,
            note: String::new(),
            prompt: None,
            answer: None,
            failed: Some(event.payload.reason),
        });
        Ok(())
    }

    fn tune_up_revised(&mut self, event: Event<TuneUpRevised>) -> Result<(), String> {
        self.tick(event.ts);
        let TuneUpRevised {
            id,
            comment,
            proposal,
            said,
        } = event.payload;
        let held = self
            .held
            .iter_mut()
            .find(|held| held.proposal.id == id)
            .ok_or_else(|| format!("no tune-up {id}"))?;
        let was = std::mem::replace(&mut held.proposal, proposal).change;
        held.revision = Some(Revision { comment, was, said });
        Ok(())
    }

    fn tune_up_applied(&mut self, event: Event<TuneUpApplied>) -> Result<(), String> {
        self.tick(event.ts);
        let TuneUpApplied { id, applied } = event.payload;
        self.deciding(&id, TuneUpState::Applied(applied))
    }

    fn tune_up_denied(&mut self, event: Event<TuneUpDenied>) -> Result<(), String> {
        self.tick(event.ts);
        let TuneUpDenied { id, reason } = event.payload;
        self.deciding(&id, TuneUpState::Denied { value: reason })
    }

    fn tune_up_watched(&mut self, event: Event<TuneUpWatched>) -> Result<(), String> {
        self.tick(event.ts);
        self.deciding(&event.payload.id, TuneUpState::Watching)
    }

    fn tune_up_undone(&mut self, event: Event<TuneUpUndone>) -> Result<(), String> {
        self.tick(event.ts);
        self.deciding(&event.payload.id, TuneUpState::Undone)
    }

    fn app(&self) -> AppReply {
        let noticed = self.counts();
        page::app(&View {
            held: &self.held,
            last: self.last.as_ref(),
            reviewing: self.reviewing,
            clock: self.clock,
            noticed: &noticed,
            claudes: &self.claudes(),
        })
    }

    fn open(&self) -> OpenReply {
        self.held
            .iter()
            .filter(|held| matches!(held.state, TuneUpState::Open))
            .count() as u32
    }

    fn digest(&self) -> DigestReply {
        crate::mozaic_tune::Reading {
            moments: self.moments.clone(),
            known: self
                .held
                .iter()
                .map(|held| Known {
                    id: held.proposal.id.clone(),
                    title: held.proposal.title.clone(),
                    text: change_text(&held.proposal.change),
                    state: held.state.clone(),
                })
                .collect(),
            counters: counting::shown(&self.commands, &self.pairs, &self.panels, &self.moments),
            next_review: self.reviews + 1,
        }
    }

    fn tune_up(&self, id: String) -> TuneUpReply {
        self.held
            .iter()
            .find(|held| held.proposal.id == id)
            .cloned()
    }

    fn last_review(&self) -> LastReviewReply {
        self.last.clone()
    }
}

impl Upcasters for Tuning {}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn moment(kind: &str, words: &str, at: u64) -> Value {
        json!({"moment": {"kind": kind, "terminal": "terminal:a", "folder": "/work/jis", "turn": 1,
            "at": at.to_string(), "words": words, "before": null, "marks": []}})
    }

    fn digest(folded: &Folded<Tuning>) -> Value {
        serde_json::to_value(folded.state.digest()).unwrap()
    }

    fn proposal(id: &str) -> Value {
        json!({"id": id, "review": 1, "title": "t", "why": "w", "kind": "rule", "scope": "s", "quotes": [],
            "days": 0, "change": {"_tag": "edit", "path": "p", "old": "", "new": "n"},
            "targetHash": "", "size": null, "budget": null})
    }

    fn finished(proposals: Vec<Value>) -> Value {
        let content = json!({"hash": "h", "bytes": "1"});
        json!({"review": 1, "read": 2, "proposals": proposals, "note": "", "dropped": [],
            "prompt": content, "answer": content})
    }

    #[test]
    fn the_digest_keeps_at_most_four_hundred_moments_however_many_are_noted() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        for n in 0..(KEPT_MOMENTS + 50) {
            folded.fold(
                "moment-noted",
                moment("prompt", &format!("prompt {n}"), n as u64),
            );
        }
        let kept = digest(&folded)["moments"].as_array().unwrap().clone();
        assert_eq!(kept.len(), KEPT_MOMENTS);
        assert_eq!(kept[0]["id"], 50);
        assert_eq!(kept[KEPT_MOMENTS - 1]["id"], (KEPT_MOMENTS + 49) as u64);
    }

    #[test]
    fn the_digest_keeps_at_most_sixty_thousand_characters_dropping_the_oldest() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        let long = "x".repeat(1500);
        for n in 0..100 {
            folded.fold("moment-noted", moment("prompt", &long, n));
        }
        let kept = digest(&folded)["moments"].as_array().unwrap().len();
        assert_eq!(kept, KEPT_CHARS / 1500);
    }

    #[test]
    fn a_prompt_an_extension_sent_is_relabelled_and_loses_its_words() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold("moment-noted", moment("prompt", "here are my picks", 1_000));
        folded.fold(
            "moment-noted",
            moment("prompt", "a real prompt of mine", 500_000),
        );
        folded.fold(
            "sent-for-you",
            json!({"terminal": "terminal:a", "at": "2000"}),
        );
        let kept = digest(&folded)["moments"].clone();
        assert_eq!(kept[0]["moment"]["kind"], "sentForYou");
        assert_eq!(
            kept[0]["moment"]["words"],
            "(a prompt an extension sent for you)"
        );
        assert_eq!(kept[1]["moment"]["kind"], "prompt");
    }

    #[test]
    fn a_review_adds_its_proposals_and_decisions_move_them() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold(
            "review-finished",
            finished(vec![proposal("r1-1"), proposal("r1-2")]),
        );
        assert_eq!(folded.state.open(), 2);
        folded.fold("tune-up-denied", json!({"id": "r1-1", "reason": "no"}));
        assert_eq!(folded.state.open(), 1);
        let known = digest(&folded)["known"].clone();
        assert_eq!(known[0]["state"]["_tag"], "denied");
        assert_eq!(known[1]["state"]["_tag"], "open");
        assert_eq!(digest(&folded)["nextReview"], 2);
        assert_eq!(folded.state.last_review().unwrap().found, 2);
    }

    #[test]
    fn the_tune_ups_kept_stay_bounded_and_closed_ones_go_first() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold("review-finished", finished(vec![proposal("r1-1")]));
        folded.fold("tune-up-denied", json!({"id": "r1-1", "reason": null}));
        for n in 0..KEPT_TUNE_UPS {
            folded.fold(
                "review-finished",
                finished(vec![proposal(&format!("x-{n}"))]),
            );
        }
        let known = digest(&folded)["known"].as_array().unwrap().clone();
        assert_eq!(known.len(), KEPT_TUNE_UPS);
        assert!(known.iter().all(|each| each["id"] != "r1-1"));
    }

    #[test]
    fn a_failed_review_is_noted_and_stops_the_reviewing_state() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold(
            "review-started",
            json!({"review": 1, "model": "opus", "read": 3}),
        );
        assert!(folded.state.reviewing);
        folded.fold(
            "review-failed",
            json!({"review": 1, "reason": "no sign-in"}),
        );
        assert!(!folded.state.reviewing);
        assert_eq!(
            folded.state.last_review().unwrap().failed.as_deref(),
            Some("no sign-in")
        );
    }

    #[test]
    fn a_revision_replaces_the_proposal_and_keeps_what_it_was_and_the_comment() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold("review-finished", finished(vec![proposal("r1-1")]));
        let mut revised = proposal("r1-1");
        revised["change"]["new"] = json!("n, for sketches only");
        folded.fold(
            "tune-up-revised",
            json!({"id": "r1-1", "comment": "only for sketches", "proposal": revised, "said": "Limited it to sketches."}),
        );
        let held = folded.state.tune_up("r1-1".to_owned()).unwrap();
        assert_eq!(held.revision.as_ref().unwrap().comment, "only for sketches");
        assert_eq!(
            held.revision.as_ref().unwrap().said,
            "Limited it to sketches."
        );
        assert!(
            matches!(&held.revision.as_ref().unwrap().was, crate::mozaic_tune::Change::Edit(edit) if edit.new == "n")
        );
        assert!(
            matches!(&held.proposal.change, crate::mozaic_tune::Change::Edit(edit) if edit.new == "n, for sketches only")
        );
        assert!(matches!(held.state, TuneUpState::Open));
        assert!(
            folded
                .try_fold(
                    "tune-up-revised",
                    json!({"id": "nope", "comment": "c", "proposal": proposal("nope"), "said": ""}),
                )
                .is_err()
        );
    }

    #[test]
    fn commands_pairs_and_panels_are_counted_as_they_are_typed_and_opened() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        for _ in 0..3 {
            folded.fold(
                "command-typed",
                json!({"line": "scripts/heavy build", "folder": "/work", "after": "bun install"}),
            );
            folded.fold(
                "panels-opened",
                json!({"workspace": "jis", "kind": "mozaic:git"}),
            );
        }
        folded.fold(
            "command-typed",
            json!({"line": "bun install", "folder": "/work", "after": null}),
        );
        let state = &folded.state;
        assert_eq!(state.commands.len(), 2);
        assert_eq!(state.commands[0].runs, 3);
        assert_eq!(state.pairs.len(), 1);
        assert_eq!(state.pairs[0].what, ["bun install", "scripts/heavy build"]);
        assert_eq!(state.panels[0].what, ["mozaic:git"]);
        assert_eq!(state.panels[0].folder.as_deref(), Some("jis"));
        assert!(digest(&folded)["counters"].as_array().is_some());
    }

    #[test]
    fn the_claudes_a_task_can_go_to_are_the_terminals_you_used_newest_first_and_named_by_folder() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        let moment = |terminal: &str, folder: &str, kind: &str| {
            json!({"moment": {"kind": kind, "terminal": terminal, "folder": folder, "turn": 1,
                "at": "1", "words": "w", "before": null, "marks": []}})
        };
        folded.fold("moment-noted", moment("terminal:a", "/work/jis", "prompt"));
        folded.fold(
            "moment-noted",
            moment("terminal:b", "/work/mozaic", "prompt"),
        );
        folded.fold("moment-noted", moment("terminal:c", "/other/jis", "prompt"));
        folded.fold(
            "moment-noted",
            moment("terminal:c", "/other/jis", "stopped"),
        );
        folded.fold(
            "moment-noted",
            moment("terminal:b", "/work/mozaic", "steered"),
        );
        let claudes = folded.state.claudes();
        let terminals: Vec<&str> = claudes
            .iter()
            .map(|(terminal, _)| terminal.as_str())
            .collect();
        assert_eq!(terminals, ["terminal:b", "terminal:c", "terminal:a"]);
        assert_eq!(claudes[0].1, "Claude in mozaic");
        assert_eq!(claudes[1].1, "Claude in jis");
        assert_eq!(claudes[2].1, "Claude in jis (2)");
    }

    #[test]
    fn not_yet_takes_a_tune_up_off_the_open_list_and_a_review_may_propose_it_again() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        folded.fold("review-finished", finished(vec![proposal("r1-1")]));
        folded.fold("tune-up-watched", json!({"id": "r1-1"}));
        assert_eq!(folded.state.open(), 0);
        let known = digest(&folded)["known"].clone();
        assert_eq!(known[0]["state"]["_tag"], "watching");
    }

    #[test]
    fn deciding_a_tune_up_that_isnt_there_is_an_error() {
        let mut folded = mozaic_fold::folded!(Tuning, crate::mozaic_tune);
        assert!(folded.state.deciding("nope", TuneUpState::Undone).is_err());
    }
}
