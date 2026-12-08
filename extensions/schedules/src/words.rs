use crate::due::{WEEK, weekday_index};
use crate::mozaic_schedules::{Rule, Weekday};
use crate::time::weekday_name;

const WORKWEEK: [Weekday; 5] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
];
const WEEKEND: [Weekday; 2] = [Weekday::Saturday, Weekday::Sunday];

fn which_days(days: &[Weekday]) -> String {
    let mut chosen: Vec<usize> = days.iter().map(|day| weekday_index(*day)).collect();
    chosen.sort_unstable();
    chosen.dedup();
    let same = |set: &[Weekday]| {
        let mut wanted: Vec<usize> = set.iter().map(|day| weekday_index(*day)).collect();
        wanted.sort_unstable();
        wanted == chosen
    };
    if chosen.is_empty() || chosen.len() == WEEK.len() {
        "Every day".to_owned()
    } else if same(&WORKWEEK) {
        "Weekdays".to_owned()
    } else if same(&WEEKEND) {
        "Weekends".to_owned()
    } else {
        chosen
            .iter()
            .map(|day| weekday_name(*day))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn rule_words(rule: &Rule) -> String {
    match rule {
        Rule::Daily(daily) => format!("{} {}", which_days(&daily.days), daily.time),
        Rule::Every { value } if *value == 60 => "Every hour".to_owned(),
        Rule::Every { value } if value % 60 == 0 => format!("Every {} hours", value / 60),
        Rule::Every { value } => format!("Every {value} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_schedules::DailyRule;

    fn daily(days: &[Weekday]) -> Rule {
        Rule::Daily(DailyRule {
            time: "07:00".to_owned(),
            days: days.to_vec(),
        })
    }

    #[test]
    fn a_rule_reads_in_plain_words() {
        assert_eq!(rule_words(&daily(&WORKWEEK)), "Weekdays 07:00");
        assert_eq!(rule_words(&daily(&[])), "Every day 07:00");
        assert_eq!(rule_words(&daily(&WEEKEND)), "Weekends 07:00");
        assert_eq!(
            rule_words(&daily(&[Weekday::Wednesday, Weekday::Monday])),
            "Mon, Wed 07:00"
        );
        assert_eq!(rule_words(&Rule::Every { value: 30 }), "Every 30 minutes");
        assert_eq!(rule_words(&Rule::Every { value: 60 }), "Every hour");
        assert_eq!(rule_words(&Rule::Every { value: 180 }), "Every 3 hours");
    }
}
