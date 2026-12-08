use crate::limits::{MOST_DIGEST, MOST_DIGEST_LINES, MOST_TEXT, MOST_WHY, dated};

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn text(text: &str) -> Result<String, String> {
    let text = one_line(text);
    if text.is_empty() {
        return Err("a todo needs some text".to_owned());
    }
    if text.chars().count() > MOST_TEXT {
        return Err(format!(
            "a todo is at most {MOST_TEXT} characters; say it shorter"
        ));
    }
    Ok(text)
}

pub fn due(due: Option<String>) -> Result<Option<String>, String> {
    match due.map(|due| due.trim().to_owned()) {
        None => Ok(None),
        Some(due) if due.is_empty() => Ok(None),
        Some(due) if dated(&due) => Ok(Some(due)),
        Some(_) => Err("a due date is a day written YYYY-MM-DD".to_owned()),
    }
}

pub fn why(why: &str) -> String {
    one_line(why).chars().take(MOST_WHY).collect()
}

pub fn digest(text: &str) -> Result<String, String> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return Err("a digest needs some text".to_owned());
    }
    if lines.len() > MOST_DIGEST_LINES {
        return Err(format!("a digest is at most {MOST_DIGEST_LINES} lines"));
    }
    let digest = lines.join("\n");
    if digest.chars().count() > MOST_DIGEST {
        return Err(format!(
            "a digest is at most {MOST_DIGEST} characters; say it shorter"
        ));
    }
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_one_trimmed_line_of_a_limited_length() {
        assert_eq!(text("  Pay\n  the   rent "), Ok("Pay the rent".to_owned()));
        assert!(text("  \n").is_err());
        assert!(text(&"x".repeat(MOST_TEXT)).is_ok());
        assert!(text(&"x".repeat(MOST_TEXT + 1)).is_err());
    }

    #[test]
    fn a_due_date_is_a_day_or_nothing() {
        assert_eq!(
            due(Some(" 2026-12-09 ".to_owned())),
            Ok(Some("2026-12-09".to_owned()))
        );
        assert_eq!(due(Some(String::new())), Ok(None));
        assert_eq!(due(None), Ok(None));
        assert!(due(Some("tomorrow".to_owned())).is_err());
    }

    #[test]
    fn a_reason_is_cut_to_a_line_and_a_digest_to_five_lines() {
        assert_eq!(why("  because\nit's due "), "because it's due");
        assert_eq!(why(&"y".repeat(500)).chars().count(), MOST_WHY);
        assert_eq!(digest("one\n\n two \n"), Ok("one\ntwo".to_owned()));
        assert!(digest("1\n2\n3\n4\n5").is_ok());
        assert!(digest("1\n2\n3\n4\n5\n6").is_err());
        assert!(digest(&"z".repeat(MOST_DIGEST + 1)).is_err());
        assert!(digest(" \n ").is_err());
    }
}
