const REDACTED: &str = "[redacted]";
const CODE_BLOCK: &str = "[code block]";
const PREFIXES: [&str; 8] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "xox",
    "AKIA",
    "AIza",
    "eyJ",
];
const SECRET_KEYS: [&str; 7] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
];
const NEGATIONS: [&str; 12] = [
    "no",
    "nope",
    "stop",
    "wait",
    "undo",
    "actually",
    "don't",
    "dont",
    "why did",
    "revert",
    "that's wrong",
    "that is wrong",
];
const REDIRECTS: [&str; 10] = [
    "i said",
    "not what i asked",
    "you forgot",
    "again",
    "still broken",
    "instead",
    "i told you",
    "i asked",
    "that's not",
    "i meant",
];
const OPENERS: [&str; 5] = [
    "This extension, ",
    "I'd like a change to Mozaic's ",
    "I'd like to offer my change to Mozaic's ",
    "Mozaic now ships a newer ",
    "Mozaic's agent had to ",
];
const REPLY_OF: &str = "Claude's reply to “";
const SAID_LIMIT: usize = 60;
const OVERLAP_NEEDS: f32 = 0.6;
const OVERLAP_MIN_WORDS: usize = 4;

pub fn cap(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{}…", kept.trim_end())
}

pub fn redact(text: &str, limit: usize) -> String {
    let without_code = fenced_out(text);
    let cleaned: Vec<String> = without_code.lines().map(redact_line).collect();
    cap(&cleaned.join("\n"), limit)
}

fn fenced_out(text: &str) -> String {
    let mut kept = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if !inside {
                kept.push(CODE_BLOCK.to_owned());
            }
            inside = !inside;
        } else if !inside {
            kept.push(line.to_owned());
        }
    }
    kept.join("\n")
}

fn redact_line(line: &str) -> String {
    let lowered = line.to_lowercase();
    if lowered.contains("-----begin") {
        return REDACTED.to_owned();
    }
    let words: Vec<String> = line
        .split(' ')
        .map(|word| {
            if looks_secret(word) {
                REDACTED.to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect();
    let joined = words.join(" ");
    let lowered = joined.to_lowercase();
    for key in SECRET_KEYS {
        if let Some(at) = lowered
            .find(&format!("{key}="))
            .or_else(|| lowered.find(&format!("{key}:")))
        {
            let from = at + key.len() + 1;
            let rest = joined[from..].trim_start();
            let value_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if value_end > 0 && !rest.starts_with(REDACTED) {
                let skipped = joined.len() - rest.len();
                return format!("{}{REDACTED}{}", &joined[..skipped], &rest[value_end..]);
            }
        }
    }
    joined
}

pub fn looks_secret(word: &str) -> bool {
    let bare = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
    if PREFIXES.iter().any(|prefix| bare.starts_with(prefix)) && bare.len() >= 16 {
        return true;
    }
    if bare.len() >= 32
        && bare
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        let digits = bare.chars().filter(char::is_ascii_digit).count();
        let letters = bare.chars().filter(char::is_ascii_alphabetic).count();
        return digits >= 4 && letters >= 4;
    }
    false
}

pub fn has_secret(text: &str) -> bool {
    text.lines().any(|line| redact_line(line) != line)
}

pub fn neutralize(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '`' => '\'',
            '<' => '‹',
            '>' => '›',
            other => other,
        })
        .collect()
}

pub fn marks_of(prompt: &str) -> Vec<&'static str> {
    let lowered = prompt.trim().to_lowercase();
    let mut marks = Vec::new();
    if starts_with_any(&lowered, &NEGATIONS) {
        marks.push("starts with a negation");
    }
    if REDIRECTS
        .iter()
        .any(|phrase| contains_phrase(&lowered, phrase))
    {
        marks.push("redirects");
    }
    marks
}

fn starts_with_any(lowered: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        lowered.strip_prefix(phrase).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|next| !next.is_alphanumeric())
        })
    })
}

fn contains_phrase(lowered: &str, phrase: &str) -> bool {
    lowered.match_indices(phrase).any(|(at, _)| {
        let before = lowered[..at].chars().next_back();
        let after = lowered[at + phrase.len()..].chars().next();
        before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric())
    })
}

pub fn word_set(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_owned)
        .collect();
    words.sort();
    words.dedup();
    words
}

pub fn overlaps(a: &[String], b: &[String]) -> bool {
    let smaller = a.len().min(b.len());
    if smaller < OVERLAP_MIN_WORDS {
        return false;
    }
    let shared = a
        .iter()
        .filter(|word| b.binary_search(word).is_ok())
        .count();
    shared as f32 / smaller as f32 >= OVERLAP_NEEDS
}

pub fn sent_by_an_extension(prompt: &str) -> bool {
    OPENERS.iter().any(|opener| prompt.starts_with(opener))
}

pub fn skill_named(prompt: &str) -> Option<String> {
    let name: String = prompt
        .trim_start()
        .strip_prefix('/')?
        .chars()
        .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | ':' | '_'))
        .collect();
    (!name.is_empty()).then_some(name)
}

pub fn said(prompt: &str) -> String {
    let first = prompt.lines().next().unwrap_or(prompt).trim();
    let said: String = first.chars().take(SAID_LIMIT).collect();
    if said.len() < first.len() {
        format!("{said}…")
    } else {
        said
    }
}

pub fn reply_quoted(source: &str) -> Option<&str> {
    let inside = source.strip_prefix(REPLY_OF)?;
    inside.strip_suffix('”')
}

pub fn is_older_reply(source: &str, latest_prompt: Option<&str>) -> bool {
    match (reply_quoted(source), latest_prompt) {
        (Some(quoted), Some(latest)) => quoted != said(latest),
        (Some(_), None) => true,
        (None, _) => false,
    }
}

pub fn fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_code_blocks_are_taken_out_before_anything_is_kept() {
        let said = redact(
            "use ghp_abcdefghijklmnopqrstuvwxyz0123 and password=hunter2 here\n```\nsecret code\n```\nthen stop",
            1500,
        );
        assert!(!said.contains("ghp_"));
        assert!(!said.contains("hunter2"));
        assert!(!said.contains("secret code"));
        assert!(said.contains("[code block]"));
        assert!(said.ends_with("then stop"));
    }

    #[test]
    fn long_words_are_cut_to_the_limit_with_an_ellipsis() {
        assert_eq!(cap("abcdef", 3), "abc…");
        assert_eq!(cap("abc", 3), "abc");
    }

    #[test]
    fn a_prompt_that_starts_with_a_negation_or_redirects_is_marked() {
        assert_eq!(
            marks_of("No, ask before you restart"),
            ["starts with a negation"]
        );
        assert_eq!(marks_of("Stop, don't restart"), ["starts with a negation"]);
        assert_eq!(marks_of("I said use bun"), ["redirects"]);
        assert!(marks_of("nothing to see here, notably").is_empty());
        assert!(marks_of("do it again please").contains(&"redirects"));
        assert!(marks_of("this is a againstorm").is_empty());
    }

    #[test]
    fn prompts_that_share_most_of_their_words_repeat_each_other() {
        let a = word_set("rebase on main and rerun your tier please");
        let b = word_set("please rebase on main then rerun your tier");
        let c = word_set("explain the borrow checker to me slowly");
        assert!(overlaps(&a, &b));
        assert!(!overlaps(&a, &c));
        assert!(!overlaps(&word_set("ok go"), &word_set("ok go")));
    }

    #[test]
    fn prompts_an_extension_sent_are_known_by_their_fixed_opening() {
        assert!(sent_by_an_extension(
            "This extension, git, fails to build:\n\nx"
        ));
        assert!(!sent_by_an_extension("this extension is slow"));
    }

    #[test]
    fn a_skill_run_is_a_prompt_that_starts_with_a_slash_and_a_name() {
        assert_eq!(skill_named("/review-pr 12"), Some("review-pr".to_owned()));
        assert_eq!(skill_named("  /simplify"), Some("simplify".to_owned()));
        assert_eq!(skill_named("/ nothing"), None);
        assert_eq!(skill_named("what is /tmp"), None);
    }

    #[test]
    fn an_excerpt_is_from_an_older_reply_when_its_prompt_is_not_the_latest_one() {
        let latest = "why does it fail?\nsee the log";
        assert!(!is_older_reply(
            "Claude's reply to “why does it fail?”",
            Some(latest)
        ));
        assert!(is_older_reply(
            "Claude's reply to “add a test”",
            Some(latest)
        ));
        assert!(is_older_reply("Claude's reply to “add a test”", None));
        assert!(!is_older_reply("src/main.rs", Some(latest)));
        let long = "x".repeat(80);
        assert!(!is_older_reply(
            &format!("Claude's reply to “{}…”", "x".repeat(60)),
            Some(&long)
        ));
    }

    #[test]
    fn neutralizing_swaps_each_character_for_one_so_quotes_still_line_up() {
        let text = "a `b` <c>";
        let neutral = neutralize(text);
        assert_eq!(neutral.chars().count(), text.chars().count());
        assert!(!neutral.contains('`') && !neutral.contains('<') && !neutral.contains('>'));
    }

    #[test]
    fn a_fingerprint_changes_with_the_text() {
        assert_ne!(fingerprint("a"), fingerprint("b"));
        assert_eq!(fingerprint("a"), fingerprint("a"));
    }
}
