use crate::due::{WEEK, minute_of_day, weekday_index};
use crate::limits::{LEAST_EVERY, MOST_EVERY, MOST_ID, MOST_NAME};
use crate::mozaic_schedules::{DailyRule, Rule};

fn one_line(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|char| !char.is_control())
        .collect()
}

pub fn name(text: &str) -> Result<String, String> {
    let line = one_line(text);
    if line.is_empty() {
        return Err("a schedule needs a name, a few words".to_owned());
    }
    if line.chars().count() <= MOST_NAME {
        return Ok(line);
    }
    let kept: String = line.chars().take(MOST_NAME - 1).collect();
    Ok(format!("{}…", kept.trim_end()))
}

pub fn id(id: Option<String>) -> Result<Option<String>, String> {
    let Some(id) = id else { return Ok(None) };
    let id = id.trim();
    if id.is_empty() {
        return Ok(None);
    }
    let plain = id.chars().all(|char| char.is_ascii_graphic());
    if id.len() > MOST_ID || !plain {
        return Err(format!(
            "an id is at most {MOST_ID} characters with no spaces; leave it out to add a new schedule"
        ));
    }
    Ok(Some(id.to_owned()))
}

pub fn rule(rule: Rule) -> Result<Rule, String> {
    match rule {
        Rule::Every { value } if (LEAST_EVERY..=MOST_EVERY).contains(&value) => {
            Ok(Rule::Every { value })
        }
        Rule::Every { .. } => Err(format!(
            "every is a number of minutes from {LEAST_EVERY} to {MOST_EVERY}"
        )),
        Rule::Daily(daily) => {
            let time = daily.time.trim().to_owned();
            if minute_of_day(&time).is_none() {
                return Err("a time is written HH:MM in 24 hours, such as 07:00".to_owned());
            }
            let mut chosen: Vec<usize> = daily.days.iter().map(|day| weekday_index(*day)).collect();
            chosen.sort_unstable();
            chosen.dedup();
            let days = if chosen.len() == WEEK.len() {
                Vec::new()
            } else {
                chosen.into_iter().map(|day| WEEK[day]).collect()
            };
            Ok(Rule::Daily(DailyRule { time, days }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_schedules::Weekday;

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(name("  Morning \n brief ").unwrap(), "Morning brief");
        assert!(name("  ").is_err());
        let long = name(&"x".repeat(200)).unwrap();
        assert_eq!(long.chars().count(), MOST_NAME);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn an_id_has_no_spaces_and_is_short() {
        assert_eq!(id(None), Ok(None));
        assert_eq!(id(Some(" ".to_owned())), Ok(None));
        assert_eq!(
            id(Some("morning-brief".to_owned())),
            Ok(Some("morning-brief".to_owned()))
        );
        assert!(id(Some("two words".to_owned())).is_err());
        assert!(id(Some("x".repeat(65))).is_err());
    }

    #[test]
    fn a_rule_is_checked_and_its_days_put_in_order() {
        assert!(rule(Rule::Every { value: 4 }).is_err());
        assert!(rule(Rule::Every { value: 10_081 }).is_err());
        assert!(rule(Rule::Every { value: 5 }).is_ok());
        assert!(
            rule(Rule::Daily(DailyRule {
                time: "7:00".to_owned(),
                days: Vec::new()
            }))
            .is_err()
        );
        let ordered = rule(Rule::Daily(DailyRule {
            time: " 07:00 ".to_owned(),
            days: vec![Weekday::Friday, Weekday::Monday, Weekday::Friday],
        }))
        .unwrap();
        assert_eq!(
            ordered,
            Rule::Daily(DailyRule {
                time: "07:00".to_owned(),
                days: vec![Weekday::Monday, Weekday::Friday]
            })
        );
        let all = rule(Rule::Daily(DailyRule {
            time: "07:00".to_owned(),
            days: WEEK.to_vec(),
        }))
        .unwrap();
        assert_eq!(
            all,
            Rule::Daily(DailyRule {
                time: "07:00".to_owned(),
                days: Vec::new()
            })
        );
    }
}
