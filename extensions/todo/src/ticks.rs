use std::collections::HashSet;

use crate::mozaic_todo::State;

#[derive(Debug, PartialEq)]
pub enum Tick {
    Done(String),
    Reopen(String),
}

pub fn ticks(
    done: bool,
    values: &[String],
    state_of: impl Fn(&str) -> Option<State>,
    shown_done: &[String],
) -> Vec<Tick> {
    let mut seen = HashSet::new();
    if !done {
        return values
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .filter(|id| state_of(id) == Some(State::Open))
            .map(|id| Tick::Done(id.clone()))
            .collect();
    }
    let kept: HashSet<&str> = values.iter().map(String::as_str).collect();
    shown_done
        .iter()
        .filter(|id| !kept.contains(id.as_str()) && seen.insert(id.as_str()))
        .filter(|id| state_of(id) == Some(State::Done))
        .map(|id| Tick::Reopen(id.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn ticking_in_the_open_list_finishes_open_todos_once_and_unticking_in_done_reopens() {
        let states: HashMap<&str, State> = HashMap::from([
            ("a", State::Open),
            ("b", State::Open),
            ("c", State::Done),
            ("d", State::Done),
        ]);
        let state_of = |id: &str| states.get(id).copied();
        assert_eq!(
            ticks(false, &ids(&["b", "c", "b", "ghost", "a"]), state_of, &[]),
            [Tick::Done("b".to_owned()), Tick::Done("a".to_owned())]
        );
        assert_eq!(
            ticks(true, &ids(&["d"]), state_of, &ids(&["c", "d"])),
            [Tick::Reopen("c".to_owned())]
        );
        assert_eq!(
            ticks(true, &ids(&["c", "d"]), state_of, &ids(&["c", "d"])),
            []
        );
        assert_eq!(ticks(false, &[], state_of, &[]), []);
    }
}
