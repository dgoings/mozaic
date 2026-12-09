use serde_json::Value;

use crate::mozaic_workflows::{Condition, Op};
use crate::template::lookup;

fn field<'a>(fact: &'a Value, path: &str) -> Option<&'a Value> {
    let path: Vec<String> = path.split('.').map(str::to_owned).collect();
    lookup(fact, &path)
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn holds(condition: &Condition, fact: &Value, stream: &str) -> bool {
    let found = if condition.path == "stream" {
        Some(Value::String(stream.to_owned()))
    } else {
        field(fact, &condition.path).cloned()
    };
    let Some(found) = found else {
        return false;
    };
    let found = text(&found);
    match condition.op {
        Op::Equals => found == condition.value,
        Op::NotEquals => found != condition.value,
        Op::Contains => found.contains(&condition.value),
        Op::StartsWith => found.starts_with(&condition.value),
    }
}

pub fn all_hold(conditions: &[Condition], fact: &Value, stream: &str) -> bool {
    conditions
        .iter()
        .all(|condition| holds(condition, fact, stream))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn condition(path: &str, op: Op, value: &str) -> Condition {
        Condition {
            path: path.to_owned(),
            op,
            value: value.to_owned(),
        }
    }

    fn fact() -> Value {
        json!({"exitCode": 2, "title": "cargo test failed", "todo": {"text": "Buy milk"}, "to": null})
    }

    #[test]
    fn each_operation_compares_a_string_field_as_text() {
        let fact = fact();
        let holds = |op, value| all_hold(&[condition("title", op, value)], &fact, "s");
        assert!(holds(Op::Equals, "cargo test failed"));
        assert!(!holds(Op::Equals, "cargo"));
        assert!(holds(Op::NotEquals, "cargo"));
        assert!(!holds(Op::NotEquals, "cargo test failed"));
        assert!(holds(Op::Contains, "test"));
        assert!(!holds(Op::Contains, "build"));
        assert!(holds(Op::StartsWith, "cargo"));
        assert!(!holds(Op::StartsWith, "test"));
    }

    #[test]
    fn a_number_is_compared_as_its_text_and_either_spelling_of_a_field_is_found() {
        let fact = fact();
        assert!(all_hold(
            &[condition("exitCode", Op::NotEquals, "0")],
            &fact,
            "s"
        ));
        assert!(all_hold(
            &[condition("exit-code", Op::Equals, "2")],
            &fact,
            "s"
        ));
    }

    #[test]
    fn a_nested_path_and_the_stream_can_be_tested() {
        let fact = fact();
        assert!(all_hold(
            &[condition("todo.text", Op::Contains, "milk")],
            &fact,
            "s"
        ));
        assert!(all_hold(
            &[condition("stream", Op::StartsWith, "terminal:")],
            &fact,
            "terminal:a"
        ));
        assert!(!all_hold(
            &[condition("stream", Op::Equals, "terminal:b")],
            &fact,
            "terminal:a"
        ));
    }

    #[test]
    fn a_missing_field_or_a_null_one_never_matches_even_not_equals() {
        let fact = fact();
        for op in [Op::Equals, Op::NotEquals, Op::Contains, Op::StartsWith] {
            assert!(!all_hold(&[condition("nope", op, "x")], &fact, "s"));
            assert!(!all_hold(&[condition("to", op, "x")], &fact, "s"));
            assert!(!all_hold(&[condition("todo.nope", op, "x")], &fact, "s"));
        }
    }

    #[test]
    fn every_condition_has_to_hold_and_none_means_always() {
        let fact = fact();
        let both = [
            condition("exitCode", Op::Equals, "2"),
            condition("title", Op::Contains, "build"),
        ];
        assert!(!all_hold(&both, &fact, "s"));
        assert!(all_hold(&[], &fact, "s"));
    }
}
