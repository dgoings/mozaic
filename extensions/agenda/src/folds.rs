use std::collections::{BTreeMap, VecDeque};

use mozaic_common::ContentRef;
use mozaic_ui::{Block, Stored};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::limits::{KEPT_DATES, KEPT_SETTLED, KEPT_SOURCES};
use crate::mozaic_agenda::{
    AcceptKind, AgendaDrawn, AgendaEvent, DaySet, DaySource, DrawnReply, EventsOfReply,
    FindSuggestionReply, Fold, FoundSuggestion, PanelReply, SameSuggestionReply, Standing,
    StandingAfterReply, SuggestionAccepted, SuggestionDismissed, SuggestionMade, SuggestionState,
    SuggestionsReply, Upcasters, Waiting,
};

const NOTHING_SET: &str = "Nothing is set for today. Your agent reads your calendar with its own tools and sets the day here.";

fn source_key(source: &DaySource) -> String {
    match source {
        DaySource::Agent => "agent".to_owned(),
        DaySource::File { value } => format!("file:{value}"),
    }
}

pub fn sorted(events: &mut [AgendaEvent]) {
    events.sort_by(|one, other| {
        (!one.all_day, one.starts.0, one.ends.0, &one.id).cmp(&(
            !other.all_day,
            other.starts.0,
            other.ends.0,
            &other.id,
        ))
    });
}

#[derive(Default, Serialize, Deserialize)]
pub struct Agenda {
    days: BTreeMap<String, BTreeMap<String, Vec<AgendaEvent>>>,
    open: Vec<Waiting>,
    settled: VecDeque<(String, SuggestionState)>,
    drawn: Option<ContentRef>,
}

impl Agenda {
    fn known(&self, id: &str) -> bool {
        self.open.iter().any(|waiting| waiting.suggestion.id == id)
            || self.settled.iter().any(|(settled, _)| settled == id)
    }

    fn settle(&mut self, id: &str, state: SuggestionState) {
        let before = self.open.len();
        self.open.retain(|waiting| waiting.suggestion.id != id);
        if self.open.len() == before {
            return;
        }
        self.settled.push_back((id.to_owned(), state));
        while self.settled.len() > KEPT_SETTLED {
            self.settled.pop_front();
        }
    }

    fn trimmed(&mut self) {
        while self.days.len() > KEPT_DATES {
            self.days.pop_first();
        }
        for sources in self.days.values_mut() {
            while sources.len() > KEPT_SOURCES {
                let Some(extra) = sources.keys().find(|key| *key != "agent").cloned() else {
                    break;
                };
                sources.remove(&extra);
            }
        }
    }
}

impl Fold for Agenda {
    fn day_set(&mut self, event: Event<DaySet>) -> Result<(), String> {
        let DaySet {
            date, events, from, ..
        } = event.payload;
        let key = source_key(&from);
        if events.is_empty() {
            if let Some(sources) = self.days.get_mut(&date) {
                sources.remove(&key);
                if sources.is_empty() {
                    self.days.remove(&date);
                }
            }
            return Ok(());
        }
        let mut events = events;
        sorted(&mut events);
        self.days.entry(date).or_default().insert(key, events);
        self.trimmed();
        Ok(())
    }

    fn suggestion_made(&mut self, event: Event<SuggestionMade>) -> Result<(), String> {
        let at = U64(event.ts);
        let SuggestionMade { suggestion, by } = event.payload;
        if !self.known(&suggestion.id) {
            self.open.push(Waiting { suggestion, by, at });
        }
        Ok(())
    }

    fn suggestion_accepted(&mut self, event: Event<SuggestionAccepted>) -> Result<(), String> {
        self.settle(&event.payload.id, SuggestionState::Accepted);
        Ok(())
    }

    fn suggestion_dismissed(&mut self, event: Event<SuggestionDismissed>) -> Result<(), String> {
        self.settle(&event.payload.id, SuggestionState::Dismissed);
        Ok(())
    }

    fn agenda_drawn(&mut self, event: Event<AgendaDrawn>) -> Result<(), String> {
        self.drawn = Some(event.payload.blocks);
        Ok(())
    }

    fn panel(&self) -> PanelReply {
        match &self.drawn {
            Some(blocks) => vec![Block::Stored(Stored {
                content: blocks.hash.clone(),
            })],
            None => vec![Block::Text {
                value: NOTHING_SET.to_owned(),
            }],
        }
    }

    fn drawn(&self) -> DrawnReply {
        self.drawn.clone()
    }

    fn events_of(&self, date: String, source: Option<DaySource>) -> EventsOfReply {
        let Some(sources) = self.days.get(&date) else {
            return Vec::new();
        };
        match source {
            Some(source) => sources
                .get(&source_key(&source))
                .cloned()
                .unwrap_or_default(),
            None => {
                let mut all: Vec<AgendaEvent> = sources.values().flatten().cloned().collect();
                sorted(&mut all);
                all
            }
        }
    }

    fn suggestions(&self) -> SuggestionsReply {
        self.open.clone()
    }

    fn find_suggestion(&self, id: String) -> FindSuggestionReply {
        if let Some(waiting) = self.open.iter().find(|waiting| waiting.suggestion.id == id) {
            return Some(FoundSuggestion {
                state: SuggestionState::Open,
                waiting: Some(waiting.clone()),
            });
        }
        self.settled
            .iter()
            .find(|(settled, _)| *settled == id)
            .map(|(_, state)| FoundSuggestion {
                state: *state,
                waiting: None,
            })
    }

    fn same_suggestion(&self, text: String, accept: AcceptKind) -> SameSuggestionReply {
        self.open
            .iter()
            .find(|waiting| waiting.suggestion.text == text && waiting.suggestion.accept == accept)
            .map(|waiting| waiting.suggestion.id.clone())
    }

    fn standing_after(&self, today: String) -> StandingAfterReply {
        let later = self
            .days
            .range(today.clone()..)
            .filter(|(date, _)| **date != today);
        Standing {
            open_suggestions: u32::try_from(self.open.len()).unwrap_or(u32::MAX),
            later_days: u32::try_from(later.count()).unwrap_or(u32::MAX),
        }
    }
}

impl Upcasters for Agenda {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn event(id: &str, starts: u64) -> Value {
        json!({
            "id": id, "title": "Design review", "starts": starts.to_string(),
            "ends": (starts + 1).to_string(), "allDay": false, "location": null,
            "notes": null, "link": null, "prep": null
        })
    }

    fn day_set(date: &str, from: Value, events: Vec<Value>) -> Value {
        json!({ "date": date, "events": events, "from": from, "by": "terminal:a" })
    }

    fn ids(events: &Value) -> Vec<&str> {
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["id"].as_str().unwrap())
            .collect()
    }

    fn suggested(id: &str, text: &str) -> Value {
        json!({
            "suggestion": {
                "id": id, "text": text, "why": null,
                "accept": { "_tag": "addTodo", "value": text }
            },
            "by": "terminal:a"
        })
    }

    #[test]
    fn a_second_day_for_the_same_date_and_source_replaces_the_first_and_other_sources_stay() {
        let mut folded = mozaic_fold::folded!(Agenda, crate::mozaic_agenda);
        let agent = json!({ "_tag": "agent" });
        let file = json!({ "_tag": "file", "value": "/cal/work.ics" });
        folded.fold(
            "day-set",
            day_set(
                "2026-12-08",
                agent.clone(),
                vec![event("a", 2), event("b", 1)],
            ),
        );
        folded.fold(
            "day-set",
            day_set("2026-12-08", file.clone(), vec![event("f", 3)]),
        );
        let both = folded.ask("events-of", json!({ "date": "2026-12-08", "source": null }));
        assert_eq!(ids(&both), ["b", "a", "f"]);
        folded.fold(
            "day-set",
            day_set("2026-12-08", agent.clone(), vec![event("c", 9)]),
        );
        let both = folded.ask("events-of", json!({ "date": "2026-12-08", "source": null }));
        assert_eq!(ids(&both), ["f", "c"]);
        let only_file = folded.ask("events-of", json!({ "date": "2026-12-08", "source": file }));
        assert_eq!(ids(&only_file), ["f"]);
        folded.fold("day-set", day_set("2026-12-08", agent.clone(), vec![]));
        let after = folded.ask("events-of", json!({ "date": "2026-12-08", "source": null }));
        assert_eq!(ids(&after), ["f"]);
        let other_day = folded.ask("events-of", json!({ "date": "2026-12-09", "source": null }));
        assert_eq!(ids(&other_day), Vec::<&str>::new());
    }

    #[test]
    fn dates_and_sources_are_bounded_and_later_days_are_counted() {
        let mut folded = mozaic_fold::folded!(Agenda, crate::mozaic_agenda);
        for day in 1..=20 {
            folded.fold(
                "day-set",
                day_set(
                    &format!("2026-12-{day:02}"),
                    json!({ "_tag": "agent" }),
                    vec![event("a", 1)],
                ),
            );
        }
        let first = folded.ask("events-of", json!({ "date": "2026-12-01", "source": null }));
        assert_eq!(ids(&first), Vec::<&str>::new());
        let last = folded.ask("events-of", json!({ "date": "2026-12-20", "source": null }));
        assert_eq!(ids(&last), ["a"]);
        let standing = folded.ask("standing-after", json!({ "today": "2026-12-18" }));
        assert_eq!(standing["laterDays"], 2);
        for number in 0..12 {
            let file = json!({ "_tag": "file", "value": format!("/cal/{number:02}.ics") });
            folded.fold("day-set", day_set("2026-12-20", file, vec![event("f", 3)]));
        }
        let all = folded.ask("events-of", json!({ "date": "2026-12-20", "source": null }));
        assert!(all.as_array().unwrap().len() <= 8);
        assert!(ids(&all).contains(&"a"));
    }

    #[test]
    fn dismissed_and_accepted_suggestions_leave_the_list_and_stay_settled() {
        let mut folded = mozaic_fold::folded!(Agenda, crate::mozaic_agenda);
        folded.fold("suggestion-made", suggested("s1", "Book a room"));
        folded.fold("suggestion-made", suggested("s2", "Reply to Sam"));
        folded.fold("suggestion-made", suggested("s1", "Book a room"));
        let open = folded.ask("suggestions", json!({}));
        assert_eq!(open.as_array().unwrap().len(), 2);
        folded.fold("suggestion-dismissed", json!({ "id": "s1" }));
        folded.fold("suggestion-accepted", json!({ "id": "s1" }));
        folded.fold("suggestion-accepted", json!({ "id": "nope" }));
        let open = folded.ask("suggestions", json!({}));
        assert_eq!(open[0]["suggestion"]["id"], "s2");
        assert_eq!(open.as_array().unwrap().len(), 1);
        let s1 = folded.ask("find-suggestion", json!({ "id": "s1" }));
        assert_eq!(s1["state"], "dismissed");
        assert_eq!(
            folded.ask("find-suggestion", json!({ "id": "nope" })),
            json!(null)
        );
        folded.fold("suggestion-made", suggested("s1", "Book a room"));
        assert_eq!(
            folded
                .ask("suggestions", json!({}))
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let same = folded.ask(
            "same-suggestion",
            json!({ "text": "Reply to Sam", "accept": { "_tag": "addTodo", "value": "Reply to Sam" } }),
        );
        assert_eq!(same, "s2");
        let standing = folded.ask("standing-after", json!({ "today": "2026-12-08" }));
        assert_eq!(standing["openSuggestions"], 1);
    }

    #[test]
    fn the_app_shows_the_page_last_drawn() {
        let mut folded = mozaic_fold::folded!(Agenda, crate::mozaic_agenda);
        assert_eq!(folded.ask("panel", json!({}))[0]["_tag"], "text");
        folded.fold(
            "agenda-drawn",
            json!({ "date": "2026-12-08", "blocks": { "hash": "b1", "bytes": "10" } }),
        );
        assert_eq!(
            folded.ask("panel", json!({}))[0],
            json!({ "_tag": "stored", "content": "b1" })
        );
        assert_eq!(folded.ask("drawn", json!({}))["hash"], "b1");
    }
}
