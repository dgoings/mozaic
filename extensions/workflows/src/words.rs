use mozaic_ui::{RunState, Tone};

use crate::mozaic_workflows::{Outcome, Run, ScheduleTrigger, Trigger, Weekday};

pub fn last_words(last: Option<&Run>) -> (Tone, String) {
    match last.map(|run| (&run.outcome, run)) {
        None => (Tone::Idle, "hasn't run yet".to_owned()),
        Some((None, _)) => (Tone::Info, "running".to_owned()),
        Some((Some(Outcome::Finished), _)) => (Tone::Ok, "finished".to_owned()),
        Some((Some(Outcome::Failed { value }), _)) => (Tone::Bad, format!("failed, {value}")),
        Some((Some(Outcome::Interrupted), _)) => (Tone::Warn, "interrupted".to_owned()),
        Some((Some(Outcome::Skipped { value }), _)) => (Tone::Idle, format!("skipped, {value}")),
    }
}

pub fn mark_of(run: Option<&Run>) -> Option<RunState> {
    run.map(|run| match &run.outcome {
        None => RunState::Working,
        Some(Outcome::Finished) => RunState::Done,
        Some(Outcome::Failed { .. }) => RunState::Failed,
        Some(Outcome::Interrupted) => RunState::Stopped,
        Some(Outcome::Skipped { .. }) => RunState::Idle,
    })
}

pub fn day_words(days: &[Weekday]) -> String {
    let weekdays = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ];
    if days.is_empty() || days.len() == 7 {
        return "Every day".to_owned();
    }
    if days.len() == 5 && weekdays.iter().all(|day| days.contains(day)) {
        return "Weekdays".to_owned();
    }
    let short = |day: &Weekday| match day {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    };
    days.iter().map(short).collect::<Vec<_>>().join(", ")
}

pub fn fact_words(kind: &str) -> String {
    kind.rsplit('/').next().unwrap_or(kind).replace('-', " ")
}

pub fn trigger_words(when: &Trigger) -> String {
    match when {
        Trigger::Manual => "By hand".to_owned(),
        Trigger::Schedule {
            value: ScheduleTrigger::Daily(rule),
        } => format!("{} {}", day_words(&rule.days), rule.time),
        Trigger::Schedule {
            value: ScheduleTrigger::Every { value },
        } => format!("Every {value} minutes"),
        Trigger::Fact(fact) => format!("When {}", fact_words(&fact.r#type)),
    }
}

pub fn started_by(trigger: Option<&str>) -> String {
    match trigger {
        None => "you".to_owned(),
        Some("schedule") => "a schedule".to_owned(),
        Some(kind) => format!("{} (a fact)", fact_words(kind)),
    }
}

pub fn first_sentence(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let sentence = flat
        .split_once(". ")
        .map_or(flat.trim_end_matches('.'), |(first, _)| first);
    if sentence.chars().count() <= most {
        return sentence.to_owned();
    }
    let cut: String = sentence.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

pub fn took(started: u64, last: Option<u64>) -> Option<String> {
    let last = last?;
    let ms = last.saturating_sub(started);
    Some(if ms < 1_000 {
        "took under a second".to_owned()
    } else if ms < 60_000 {
        format!("took {} s", ms / 1_000)
    } else {
        format!("took {} min {} s", ms / 60_000, ms % 60_000 / 1_000)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_trigger_is_put_in_words_for_the_row() {
        assert_eq!(trigger_words(&Trigger::Manual), "By hand");
        let every: Trigger = serde_json::from_value(
            json!({"_tag": "schedule", "value": {"_tag": "every", "value": 30}}),
        )
        .unwrap();
        assert_eq!(trigger_words(&every), "Every 30 minutes");
        let fact: Trigger = serde_json::from_value(
            json!({"_tag": "fact", "type": "mozaic:workbook-board/task-moved", "conditions": []}),
        )
        .unwrap();
        assert_eq!(trigger_words(&fact), "When task moved");
        assert_eq!(day_words(&[Weekday::Monday, Weekday::Friday]), "Mon, Fri");
        assert_eq!(day_words(&[]), "Every day");
    }

    #[test]
    fn what_started_a_run_and_how_long_it_took_are_put_in_words() {
        assert_eq!(started_by(None), "you");
        assert_eq!(started_by(Some("schedule")), "a schedule");
        assert_eq!(
            started_by(Some("mozaic:terminal/block-finished")),
            "block finished (a fact)"
        );
        assert_eq!(
            took(1_000, Some(1_400)).as_deref(),
            Some("took under a second")
        );
        assert_eq!(took(1_000, Some(5_400)).as_deref(), Some("took 4 s"));
        assert_eq!(took(0, Some(125_000)).as_deref(), Some("took 2 min 5 s"));
        assert_eq!(took(0, None), None);
    }

    #[test]
    fn a_doc_comment_is_cut_to_its_first_sentence_and_to_a_length() {
        assert_eq!(
            first_sentence("A command ended.\n  More words.", 80),
            "A command ended"
        );
        assert_eq!(first_sentence("No full stop here", 80), "No full stop here");
        assert_eq!(first_sentence("abcdefghij klmnop", 8), "abcdefg…");
    }
}
