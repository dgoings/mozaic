use mozaic_attention::{Action, Clear, Raise, Severity, Signal, Signals};
use serde_json::json;

use crate::steps::Asking;

const ATTENTION: &str = mozaic_attention::PACKAGE;
const SOURCE: &str = crate::mozaic_sketch::PACKAGE;
const OPEN: &str = "mozaic:sketch/show-unanswered";

fn waiting(total: usize) -> String {
    match total {
        1 => "1 question waiting".to_owned(),
        many => format!("{many} questions waiting"),
    }
}

pub fn title(sketch: &str, asking: &Asking) -> String {
    let Asking { total, answered } = asking;
    let waiting = waiting(*total);
    if *answered == 0 {
        format!("{sketch} · {waiting}")
    } else {
        format!("{sketch} · {waiting} · {answered} of {total} answered")
    }
}

pub fn raise(path: &str, maker: &str, title: String) -> Raise {
    Raise {
        key: path.to_owned(),
        severity: Severity::Warn,
        title,
        panel: Some(maker.to_owned()),
        workspace: None,
        actions: vec![Action {
            label: "Open".to_owned(),
            strm: maker.to_owned(),
            request: OPEN.to_owned(),
            payload: json!({ "path": path }).to_string(),
        }],
    }
}

pub fn showing(path: &str) -> Option<Signal> {
    mozaic_reactor::query(ATTENTION, &Signals {})
        .ok()?
        .into_iter()
        .find(|signal| signal.source == SOURCE && signal.key == path)
}

pub fn send(raise: Raise) {
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raise).await);
    });
}

pub async fn clear(path: &str) {
    let clear = Clear {
        key: path.to_owned(),
    };
    drop(mozaic_reactor::request(ATTENTION, &clear).await);
}

pub fn clear_later(path: &str) {
    let path = path.to_owned();
    mozaic_reactor::spawn(async move { clear(&path).await });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_counts_the_questions_waiting_and_how_many_are_answered() {
        let said = |total, answered| title("Sidebar", &Asking { total, answered });
        assert_eq!(said(5, 0), "Sidebar · 5 questions waiting");
        assert_eq!(said(1, 0), "Sidebar · 1 question waiting");
        assert_eq!(
            said(5, 2),
            "Sidebar · 5 questions waiting · 2 of 5 answered"
        );
    }

    #[test]
    fn the_signal_is_keyed_by_the_file_names_the_terminal_and_opens_the_sketch_there() {
        let raised = raise("/s/a.sketch.json", "panel:claude", "Sidebar".to_owned());
        assert_eq!(raised.key, "/s/a.sketch.json");
        assert_eq!(raised.severity, Severity::Warn);
        assert_eq!(raised.panel.as_deref(), Some("panel:claude"));
        let [open] = raised.actions.as_slice() else {
            panic!("expected one action");
        };
        assert_eq!(open.label, "Open");
        assert_eq!(open.strm, "panel:claude");
        assert_eq!(open.request, "mozaic:sketch/show-unanswered");
        assert_eq!(open.payload, r#"{"path":"/s/a.sketch.json"}"#);
    }
}
