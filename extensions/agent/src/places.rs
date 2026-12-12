const MOST: usize = 6;
const KNOWN: [&str; 21] = [
    "txt", "md", "ts", "tsx", "js", "jsx", "mjs", "json", "rs", "toml", "yml", "yaml", "py", "go",
    "sh", "zsh", "css", "html", "lock", "wit", "sql",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: u32,
}

pub fn normalized(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn looks_like_path(text: &str) -> bool {
    if text.contains(char::is_whitespace) || text.starts_with('~') {
        return false;
    }
    text.contains('/')
        || text
            .rsplit('.')
            .next()
            .is_some_and(|ext| KNOWN.contains(&ext))
}

fn place_in(code: &str) -> Option<Place> {
    let mut pieces = code.rsplitn(3, ':');
    let last = pieces.next()?;
    let (path, line) = match (pieces.next(), pieces.next()) {
        (Some(line), Some(path))
            if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() =>
        {
            (path, line)
        }
        (Some(path), None) => (path, last),
        _ => return None,
    };
    if !line.chars().all(|c| c.is_ascii_digit()) || line.is_empty() || !looks_like_path(path) {
        return None;
    }
    if path.contains("://") {
        return None;
    }
    Some(Place {
        path: path.to_owned(),
        line: line.parse().ok().filter(|line| *line > 0)?,
    })
}

pub fn places_in(text: &str) -> Vec<Place> {
    let mut found: Vec<Place> = Vec::new();
    for (index, code) in text.split('`').enumerate() {
        if index % 2 == 0 {
            continue;
        }
        if let Some(place) = place_in(code)
            && !found.contains(&place)
        {
            found.push(place);
        }
    }
    found
}

pub fn opened_when_finished(cancelled: bool, wanted: bool) -> bool {
    wanted && !cancelled
}

pub fn gathered(into: &mut Vec<Place>, more: Vec<Place>) {
    for place in more {
        if into.len() < MOST && !into.contains(&place) {
            into.push(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(path: &str, line: u32) -> Place {
        Place {
            path: path.to_owned(),
            line,
        }
    }

    #[test]
    fn it_finds_the_path_and_line_in_code_spans_as_written() {
        let text =
            "It is in `src/a.rs:12` and `/abs/b.ts:7:3`, not `plain` or `a.rs` or `x y.rs:3`.";
        assert_eq!(
            places_in(text),
            [place("src/a.rs", 12), place("/abs/b.ts", 7)]
        );
    }

    #[test]
    fn it_keeps_a_bare_name_and_leaves_out_repeats_and_links() {
        let text = "`./a.rs:1` `x.rs:2` `x.rs:2` `https://x.dev/a.rs:4`";
        assert_eq!(places_in(text), [place("./a.rs", 1), place("x.rs", 2)]);
    }

    #[test]
    fn places_open_when_a_turn_finishes_unless_cancelled_or_turned_off() {
        assert!(opened_when_finished(false, true));
        assert!(!opened_when_finished(true, true));
        assert!(!opened_when_finished(false, false));
    }

    #[test]
    fn it_keeps_at_most_six() {
        let mut into = Vec::new();
        let text: String = (1..=9).map(|n| format!("`f.rs:{n}` ")).collect();
        gathered(&mut into, places_in(&text));
        assert_eq!(into.len(), 6);
    }
}
