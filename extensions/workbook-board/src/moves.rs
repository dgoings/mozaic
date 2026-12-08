use std::collections::BTreeMap;

pub const MOST_MOVED: usize = 50;

pub type StatusMap = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub id: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

pub fn read(bytes: &[u8]) -> Option<StatusMap> {
    serde_json::from_slice(bytes).ok()
}

pub fn changes(before: &StatusMap, after: &StatusMap) -> Result<Vec<Moved>, usize> {
    let now = after
        .iter()
        .filter(|(id, status)| before.get(*id) != Some(*status))
        .map(|(id, status)| Moved {
            id: id.clone(),
            from: before.get(id).cloned(),
            to: Some(status.clone()),
        });
    let gone = before
        .iter()
        .filter(|(id, _)| !after.contains_key(*id))
        .map(|(id, status)| Moved {
            id: id.clone(),
            from: Some(status.clone()),
            to: None,
        });
    let mut moved: Vec<Moved> = now.chain(gone).collect();
    if moved.len() > MOST_MOVED {
        return Err(moved.len());
    }
    moved.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> StatusMap {
        pairs
            .iter()
            .map(|(id, status)| ((*id).to_owned(), (*status).to_owned()))
            .collect()
    }

    fn moved(id: &str, from: Option<&str>, to: Option<&str>) -> Moved {
        Moved {
            id: id.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        }
    }

    #[test]
    fn a_changed_added_or_removed_task_is_one_move_and_the_rest_are_none() {
        let before = map(&[
            ("a", "backlog"),
            ("b", "ready"),
            ("c", "ready"),
            ("d", "done"),
        ]);
        let after = map(&[
            ("a", "ready"),
            ("b", "ready"),
            ("c", "done"),
            ("e", "backlog"),
        ]);
        assert_eq!(
            changes(&before, &after),
            Ok(vec![
                moved("a", Some("backlog"), Some("ready")),
                moved("c", Some("ready"), Some("done")),
                moved("d", Some("done"), None),
                moved("e", None, Some("backlog")),
            ])
        );
        assert_eq!(changes(&before, &before), Ok(Vec::new()));
    }

    #[test]
    fn more_than_fifty_changes_record_none_and_report_how_many() {
        let before: StatusMap = (0..80)
            .map(|at| (format!("T-{at:03}"), "backlog".to_owned()))
            .collect();
        let mut after = before.clone();
        for status in after.values_mut().take(MOST_MOVED) {
            *status = "ready".to_owned();
        }
        assert_eq!(
            changes(&before, &after).map(|moved| moved.len()),
            Ok(MOST_MOVED)
        );
        for status in after.values_mut().skip(MOST_MOVED).take(5) {
            *status = "ready".to_owned();
        }
        assert_eq!(changes(&before, &after), Err(MOST_MOVED + 5));
    }

    #[test]
    fn a_map_that_isnt_ids_and_statuses_reads_as_none() {
        assert_eq!(read(br#"{"a":"ready"}"#), Some(map(&[("a", "ready")])));
        assert_eq!(read(br#"{"a":5}"#), None);
        assert_eq!(read(b"SECRET"), None);
    }
}
