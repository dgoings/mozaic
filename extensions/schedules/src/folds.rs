use mozaic_ui::{Action, Block, Card, EmptyState};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::limits::MOST_SCHEDULES;
use crate::mozaic_schedules::{
    ArmedReply, Fire, Fold, PACKAGE, PanelReply, Schedule, ScheduleFired, ScheduleRemoved,
    ScheduleSet, Scheduled, SchedulesArmed, SchedulesReply, Upcasters,
};
use crate::time::moment_text;
use crate::words::rule_words;

const NOTHING_SET: &str = "Ask your agent to set one with the schedules tool. A schedule only records that its time came; other extensions, such as Workflows, act on it.";

#[derive(Clone, Serialize, Deserialize)]
struct Held {
    schedule: Schedule,
    since: u64,
    last: Option<Fire>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Schedules {
    held: Vec<Held>,
    armed: Option<SchedulesArmed>,
}

fn remove_button(id: &str) -> Action {
    Action {
        label: "Remove".to_owned(),
        request: format!("{PACKAGE}/remove"),
        payload: serde_json::json!({ "id": id }).to_string(),
        strm: None,
        confirm: Some("Remove this schedule? Its past runs stay in the log.".to_owned()),
    }
}

fn text(value: String) -> Block {
    Block::Text { value }
}

impl Schedules {
    fn offset(&self) -> i32 {
        self.armed.as_ref().map_or(0, |armed| armed.offset_minutes)
    }

    fn next_of(&self, id: &str) -> Option<u64> {
        self.armed
            .as_ref()?
            .next
            .iter()
            .find(|next| next.id == id)
            .map(|next| next.due.0)
    }

    fn at(&self, ms: u64) -> String {
        moment_text(i64::try_from(ms).unwrap_or(i64::MAX), self.offset())
    }

    fn card(&self, held: &Held) -> Vec<Block> {
        let next = self.next_of(&held.schedule.id).map_or_else(
            || "Next: not worked out yet".to_owned(),
            |due| format!("Next: {}", self.at(due)),
        );
        let last = held.last.as_ref().map_or_else(
            || "Hasn't run yet".to_owned(),
            |fire| {
                let late = if fire.late { ", late" } else { "" };
                format!("Last: {}{late}", self.at(fire.due.0))
            },
        );
        vec![
            Block::Card(Card {
                holds: 3,
                person: None,
                title: Some(held.schedule.name.clone()),
                path: None,
                said: None,
                badges: Vec::new(),
                label: None,
                color: None,
                actions: vec![remove_button(&held.schedule.id)],
                rail: false,
            }),
            text(rule_words(&held.schedule.rule)),
            text(next),
            text(last),
        ]
    }
}

impl Fold for Schedules {
    fn schedule_set(&mut self, event: Event<ScheduleSet>) -> Result<(), String> {
        let schedule = event.payload.schedule;
        if let Some(held) = self
            .held
            .iter_mut()
            .find(|held| held.schedule.id == schedule.id)
        {
            if held.schedule.rule != schedule.rule {
                held.since = event.ts;
            }
            held.schedule = schedule;
        } else if self.held.len() < MOST_SCHEDULES {
            self.held.push(Held {
                schedule,
                since: event.ts,
                last: None,
            });
        }
        Ok(())
    }

    fn schedule_removed(&mut self, event: Event<ScheduleRemoved>) -> Result<(), String> {
        self.held
            .retain(|held| held.schedule.id != event.payload.id);
        Ok(())
    }

    fn schedule_fired(&mut self, event: Event<ScheduleFired>) -> Result<(), String> {
        let ScheduleFired { id, fire } = event.payload;
        if let Some(held) = self.held.iter_mut().find(|held| held.schedule.id == id) {
            held.last = Some(fire);
        }
        Ok(())
    }

    fn schedules_armed(&mut self, event: Event<SchedulesArmed>) -> Result<(), String> {
        self.armed = Some(event.payload);
        Ok(())
    }

    fn schedules(&self) -> SchedulesReply {
        self.held
            .iter()
            .map(|held| Scheduled {
                schedule: held.schedule.clone(),
                since: U64(held.since),
                last: held.last.clone(),
                next_due: self.next_of(&held.schedule.id).map(U64),
            })
            .collect()
    }

    fn armed(&self) -> ArmedReply {
        self.armed.clone()
    }

    fn panel(&self) -> PanelReply {
        if self.held.is_empty() {
            return vec![Block::Empty(EmptyState {
                icon: None,
                title: "No schedules".to_owned(),
                detail: Some(NOTHING_SET.to_owned()),
                action: None,
            })];
        }
        self.held.iter().flat_map(|held| self.card(held)).collect()
    }
}

impl Upcasters for Schedules {}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Schedules> {
        mozaic_fold::folded!(Schedules, crate::mozaic_schedules)
    }

    fn set(folded: &mut Folded<Schedules>, id: &str, name: &str, time: &str) {
        folded.fold(
            "schedule-set",
            json!({"schedule": {
                "id": id,
                "name": name,
                "rule": {"_tag": "daily", "time": time, "days": []},
                "catchUp": "once"
            }}),
        );
    }

    fn listed(folded: &Folded<Schedules>) -> Value {
        serde_json::to_value(folded.state.schedules()).unwrap()
    }

    #[test]
    fn a_removed_schedule_leaves_the_list_and_the_panel() {
        let mut folded = folded();
        set(&mut folded, "a", "Morning brief", "07:00");
        set(&mut folded, "b", "Wrap up", "17:30");
        assert_eq!(listed(&folded).as_array().unwrap().len(), 2);
        folded.fold("schedule-removed", json!({"id": "a"}));
        let now = listed(&folded);
        assert_eq!(now.as_array().unwrap().len(), 1);
        assert_eq!(now[0]["schedule"]["id"], "b");
        let panel = serde_json::to_value(folded.state.panel()).unwrap();
        assert!(!panel.to_string().contains("Morning brief"));
        assert!(panel.to_string().contains("Wrap up"));
    }

    #[test]
    fn replacing_a_schedule_keeps_its_id_and_its_last_run() {
        let mut folded = folded();
        set(&mut folded, "a", "Morning brief", "07:00");
        folded.fold(
            "schedule-fired",
            json!({"id": "a", "fire": {"due": "1000", "at": "1500", "late": true}}),
        );
        set(&mut folded, "a", "Morning brief", "08:00");
        let now = listed(&folded);
        assert_eq!(now.as_array().unwrap().len(), 1);
        assert_eq!(now[0]["schedule"]["rule"]["time"], "08:00");
        assert_eq!(now[0]["last"]["due"], "1000");
        assert_eq!(now[0]["last"]["late"], true);
    }

    #[test]
    fn the_armed_times_give_each_schedule_its_next_and_show_in_the_offsets_time() {
        let mut folded = folded();
        set(&mut folded, "a", "Morning brief", "07:00");
        assert_eq!(listed(&folded)[0]["nextDue"], Value::Null);
        folded.fold(
            "schedules-armed",
            json!({"next": [{"id": "a", "due": "1796986800000"}], "offsetMinutes": -300}),
        );
        assert_eq!(listed(&folded)[0]["nextDue"], "1796986800000");
        let panel = serde_json::to_value(folded.state.panel())
            .unwrap()
            .to_string();
        assert!(panel.contains("Next: Fri 11 Dec 06:00"), "{panel}");
        assert!(panel.contains("Every day 07:00"));
        assert!(panel.contains("Hasn't run yet"));
    }

    #[test]
    fn no_more_than_twenty_schedules_are_kept() {
        let mut folded = folded();
        for number in 0..25 {
            set(&mut folded, &format!("s{number}"), "x", "07:00");
        }
        assert_eq!(listed(&folded).as_array().unwrap().len(), 20);
    }
}
