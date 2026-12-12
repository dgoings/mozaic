use std::io;
use std::path::{Path, PathBuf};

pub const LONGEST: usize = 40;

const OWN: [&str; 1] = ["send-to"];

pub fn skill_of(prompt: &str) -> Option<&str> {
    let name = prompt
        .trim_start()
        .strip_prefix('/')?
        .split_whitespace()
        .next()?;
    let named = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'));
    (named && !OWN.contains(&name)).then_some(name)
}

pub fn is_long(answer: &str) -> bool {
    lines_in(answer) as usize > LONGEST
}

pub fn lines_in(answer: &str) -> u32 {
    u32::try_from(answer.trim().lines().count()).unwrap_or(u32::MAX)
}

pub fn file_name(skill: &str) -> String {
    let safe: String = skill
        .chars()
        .map(|c| if c == ':' { '-' } else { c })
        .collect();
    format!("{safe}.md")
}

pub fn written(folder: &Path, skill: &str, answer: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join(file_name(skill));
    std::fs::write(&path, format!("{}\n", answer.trim()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(count: usize) -> String {
        (1..=count)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_prompt_starting_with_a_slash_and_a_name_is_a_skill() {
        assert_eq!(skill_of("/release-notes this week"), Some("release-notes"));
        assert_eq!(skill_of("  /ao-sdlc:plan"), Some("ao-sdlc:plan"));
        assert_eq!(skill_of("/send-to"), None);
        assert_eq!(skill_of("/usr/bin/env"), None);
        assert_eq!(skill_of("explain /pr-tour"), None);
        assert_eq!(skill_of("/"), None);
    }

    #[test]
    fn an_answer_is_long_past_forty_lines() {
        assert!(!is_long(&lines(40)));
        assert!(is_long(&lines(41)));
        assert!(!is_long(&format!("{}\n\n\n", lines(40))));
    }

    #[test]
    fn the_answer_is_written_whole_to_a_file_named_for_the_skill() {
        let folder = std::env::temp_dir().join(format!("mozaic-answers-{}", std::process::id()));
        let path = written(&folder.join("one"), "release-notes", &lines(3)).unwrap();
        assert_eq!(path.file_name().unwrap(), "release-notes.md");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "line 1\nline 2\nline 3\n"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_plugin_skill_names_a_file_without_its_colon() {
        assert_eq!(file_name("release-notes"), "release-notes.md");
        assert_eq!(file_name("ao-sdlc:plan"), "ao-sdlc-plan.md");
    }
}
