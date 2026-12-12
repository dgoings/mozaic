use std::path::{Path, PathBuf};

use crate::checks::{
    INDEX_BUDGET, RULES_BUDGET, edited, index_line, indexed, memory_dir, memory_text, plain_name,
    rules_path, safe_path, skill_path, skill_text,
};
use crate::mozaic_tune::{Change, MemoryNote, Proposal, SkillNote};
use crate::words::{fingerprint, has_secret};

#[derive(Debug, PartialEq)]
pub struct Written {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, PartialEq)]
pub struct Taken {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after_hash: String,
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("couldn't read {}: {error}", path.display())),
    }
}

fn within(before: &str, after: &str, budget: u32) -> Result<(), String> {
    let (was, now) = (before.chars().count() as u32, after.chars().count() as u32);
    if now > budget && now > was {
        Err(format!(
            "that would grow past its budget of {budget} characters"
        ))
    } else {
        Ok(())
    }
}

fn rule(home: &Path, path: &str, old: &str, new: &str) -> Result<Vec<Written>, String> {
    let wanted = rules_path(home);
    if Path::new(path) != wanted {
        return Err("this edit isn't to your rules".to_owned());
    }
    safe_path(home, &wanted)?;
    let text = read(&wanted)?;
    let before = text.clone().unwrap_or_default();
    if !new.trim().is_empty() && before.contains(new.trim()) {
        return Err("that's already in the file".to_owned());
    }
    let after =
        edited(&before, old, new).map_err(|error| format!("{error}, so it's out of date"))?;
    if has_secret(new) {
        return Err("the new text is shaped like a credential".to_owned());
    }
    within(&before, &after, RULES_BUDGET)?;
    Ok(vec![Written {
        path: wanted,
        before: text,
        after,
    }])
}

fn memory(home: &Path, title: &str, note: &MemoryNote) -> Result<Vec<Written>, String> {
    plain_name(&note.file)?;
    if has_secret(&note.body) || has_secret(&note.description) {
        return Err("the note is shaped like a credential".to_owned());
    }
    let dir = memory_dir(home, &note.project);
    let file = dir.join(format!("{}.md", note.file));
    let index = dir.join("MEMORY.md");
    safe_path(home, &file)?;
    safe_path(home, &index)?;
    if file.exists() {
        return Err(format!("{} already exists", note.file));
    }
    let text = read(&index)?;
    let before = text.clone().unwrap_or_default();
    let after = indexed(&before, &index_line(title, note));
    within(&before, &after, INDEX_BUDGET)?;
    Ok(vec![
        Written {
            path: file,
            before: None,
            after: memory_text(note),
        },
        Written {
            path: index,
            before: text,
            after,
        },
    ])
}

fn skill(home: &Path, note: &SkillNote) -> Result<Vec<Written>, String> {
    plain_name(&note.name)?;
    if has_secret(&note.body) || has_secret(&note.description) {
        return Err("the skill is shaped like a credential".to_owned());
    }
    let file = skill_path(home, &note.name);
    safe_path(home, &file)?;
    if file.exists() {
        return Err(format!("the skill {} already exists", note.name));
    }
    Ok(vec![Written {
        path: file,
        before: None,
        after: skill_text(note),
    }])
}

pub fn already_in_place(home: &Path, proposal: &Proposal) -> Result<bool, String> {
    match &proposal.change {
        Change::Edit(edit) => {
            let new = edit.new.trim();
            Ok(!new.is_empty() && read(&rules_path(home))?.is_some_and(|text| text.contains(new)))
        }
        Change::Memory(note) => {
            plain_name(&note.file)?;
            Ok(memory_dir(home, &note.project)
                .join(format!("{}.md", note.file))
                .exists())
        }
        Change::Skill(note) => {
            plain_name(&note.name)?;
            Ok(skill_path(home, &note.name).exists())
        }
        Change::Setting(_) | Change::Task(_) => Ok(false),
    }
}

pub fn plan(home: &Path, proposal: &Proposal) -> Result<Vec<Written>, String> {
    match &proposal.change {
        Change::Edit(edit) => rule(home, &edit.path, &edit.old, &edit.new),
        Change::Memory(note) => memory(home, &proposal.title, note),
        Change::Skill(note) => skill(home, note),
        Change::Setting(_) => Err("a setting isn't a file".to_owned()),
        Change::Task(_) => Err("a task for your agent isn't a file".to_owned()),
    }
}

fn put(path: &Path, text: &str) -> Result<(), String> {
    let parent = path.parent().ok_or("no folder to write in")?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("couldn't make {}: {error}", parent.display()))?;
    let temporary = path.with_extension("tune-writing");
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, path))
        .map_err(|error| format!("couldn't write {}: {error}", path.display()))
}

pub fn write_all(written: &[Written]) -> Result<(), String> {
    written
        .iter()
        .try_for_each(|each| put(&each.path, &each.after))
}

pub fn undo_plan(taken: &[Taken]) -> Result<(), String> {
    for each in taken {
        let now = read(&each.path)?;
        if now.as_deref().map(fingerprint).unwrap_or_default() != each.after_hash {
            return Err(format!(
                "{} has changed since it was written, so nothing was undone; take the change out by hand",
                each.path.display()
            ));
        }
    }
    Ok(())
}

pub fn undo_all(taken: &[Taken]) -> Result<(), String> {
    undo_plan(taken)?;
    for each in taken.iter().rev() {
        match &each.before {
            Some(before) => put(&each.path, before)?,
            None => std::fs::remove_file(&each.path)
                .map_err(|error| format!("couldn't remove {}: {error}", each.path.display()))?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_tune::{Edit, ProposalKind};

    fn proposal(change: Change, hash: &str) -> Proposal {
        Proposal {
            id: "r1-1".to_owned(),
            review: 1,
            title: "Ask first".to_owned(),
            why: "w".to_owned(),
            kind: ProposalKind::Rule,
            scope: "s".to_owned(),
            quotes: Vec::new(),
            days: 0,
            change,
            target_hash: hash.to_owned(),
            size: None,
            budget: None,
            evidence: None,
        }
    }

    fn rules_edit(home: &Path, old: &str, new: &str) -> Change {
        Change::Edit(Edit {
            path: rules_path(home).display().to_string(),
            old: old.to_owned(),
            new: new.to_owned(),
        })
    }

    fn with_rules(text: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        std::fs::write(rules_path(home.path()), text).unwrap();
        home
    }

    #[test]
    fn accepting_a_rule_writes_it_and_undo_puts_the_file_back() {
        let home = with_rules("# Rules\n- one\n");
        let hash = fingerprint("# Rules\n- one\n");
        let proposal = proposal(rules_edit(home.path(), "", "- two"), &hash);
        let written = plan(home.path(), &proposal).unwrap();
        write_all(&written).unwrap();
        assert_eq!(
            std::fs::read_to_string(rules_path(home.path())).unwrap(),
            "# Rules\n- one\n- two\n"
        );
        let taken = [Taken {
            path: written[0].path.clone(),
            before: written[0].before.clone(),
            after_hash: fingerprint(&written[0].after),
        }];
        undo_all(&taken).unwrap();
        assert_eq!(
            std::fs::read_to_string(rules_path(home.path())).unwrap(),
            "# Rules\n- one\n"
        );
    }

    #[test]
    fn a_rule_still_applies_after_an_unrelated_change_to_the_file() {
        let home = with_rules("changed\n");
        let proposal = proposal(
            rules_edit(home.path(), "", "- two"),
            &fingerprint("original\n"),
        );
        write_all(&plan(home.path(), &proposal).unwrap()).unwrap();
        assert_eq!(
            std::fs::read_to_string(rules_path(home.path())).unwrap(),
            "changed\n- two\n"
        );
    }

    #[test]
    fn a_rule_whose_text_to_replace_is_gone_is_out_of_date() {
        let home = with_rules("changed\n");
        let proposal = proposal(rules_edit(home.path(), "- one", "- uno"), "");
        assert!(
            plan(home.path(), &proposal)
                .unwrap_err()
                .contains("out of date")
        );
    }

    #[test]
    fn a_rule_already_in_the_file_is_not_added_twice() {
        let home = with_rules("# Rules\n- two\n");
        let proposal = proposal(rules_edit(home.path(), "", "- two"), "");
        assert!(
            plan(home.path(), &proposal)
                .unwrap_err()
                .contains("already")
        );
    }

    #[test]
    fn undo_refuses_when_the_file_holds_more_than_what_was_written() {
        let home = with_rules("a\n");
        let taken = [Taken {
            path: rules_path(home.path()),
            before: Some("old\n".to_owned()),
            after_hash: fingerprint("a\n"),
        }];
        std::fs::write(rules_path(home.path()), "a\nsomething you added\n").unwrap();
        assert!(undo_all(&taken).unwrap_err().contains("changed since"));
        assert_eq!(
            std::fs::read_to_string(rules_path(home.path())).unwrap(),
            "a\nsomething you added\n"
        );
    }

    #[test]
    fn a_change_already_in_place_is_noticed() {
        let home = with_rules("# Rules\n- two\n");
        assert!(
            already_in_place(
                home.path(),
                &proposal(rules_edit(home.path(), "", "- two"), "")
            )
            .unwrap()
        );
        assert!(
            !already_in_place(
                home.path(),
                &proposal(rules_edit(home.path(), "", "- three"), "")
            )
            .unwrap()
        );
        let project = "/work/jis";
        let dir = memory_dir(home.path(), project);
        std::fs::create_dir_all(&dir).unwrap();
        let note = MemoryNote {
            project: project.to_owned(),
            file: "kept".to_owned(),
            description: "Kept".to_owned(),
            body: "Kept.".to_owned(),
        };
        let memory = proposal(Change::Memory(note), "");
        assert!(!already_in_place(home.path(), &memory).unwrap());
        std::fs::write(dir.join("kept.md"), "written by hand\n").unwrap();
        assert!(already_in_place(home.path(), &memory).unwrap());
    }

    #[test]
    fn two_memories_from_one_review_both_apply() {
        let home = tempfile::tempdir().unwrap();
        let project = "/work/jis";
        let dir = memory_dir(home.path(), project);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("MEMORY.md"), "- [A](a.md) — first\n").unwrap();
        let hash = fingerprint("- [A](a.md) — first\n");
        let note = |file: &str| MemoryNote {
            project: project.to_owned(),
            file: file.to_owned(),
            description: format!("About {file}"),
            body: "Remember it.".to_owned(),
        };
        let first = proposal(Change::Memory(note("one")), &hash);
        let second = proposal(Change::Memory(note("two")), &hash);
        write_all(&plan(home.path(), &first).unwrap()).unwrap();
        write_all(&plan(home.path(), &second).unwrap()).unwrap();
        let index = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
        assert!(index.contains("(one.md)") && index.contains("(two.md)"));
        assert!(dir.join("two.md").exists());
    }

    #[test]
    fn a_memory_writes_its_file_and_its_index_line_and_undo_removes_what_it_made() {
        let home = tempfile::tempdir().unwrap();
        let project = "/work/jis";
        let dir = memory_dir(home.path(), project);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("MEMORY.md"), "- [A](a.md) — first\n").unwrap();
        let note = MemoryNote {
            project: project.to_owned(),
            file: "ask-before-restart".to_owned(),
            description: "Ask before restarting the stack".to_owned(),
            body: "Ask first.".to_owned(),
        };
        let hash = fingerprint("- [A](a.md) — first\n");
        let proposal = proposal(Change::Memory(note), &hash);
        let written = plan(home.path(), &proposal).unwrap();
        write_all(&written).unwrap();
        let index = std::fs::read_to_string(dir.join("MEMORY.md")).unwrap();
        assert!(
            index.ends_with(
                "- [Ask first](ask-before-restart.md) — Ask before restarting the stack\n"
            )
        );
        let made = std::fs::read_to_string(dir.join("ask-before-restart.md")).unwrap();
        assert!(
            made.starts_with("---\nname: ask-before-restart\n") && made.ends_with("Ask first.\n")
        );
        let taken: Vec<Taken> = written
            .iter()
            .map(|each| Taken {
                path: each.path.clone(),
                before: each.before.clone(),
                after_hash: fingerprint(&each.after),
            })
            .collect();
        undo_all(&taken).unwrap();
        assert!(!dir.join("ask-before-restart.md").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("MEMORY.md")).unwrap(),
            "- [A](a.md) — first\n"
        );
    }

    #[test]
    fn an_edit_to_any_other_file_is_refused_however_the_fact_was_written() {
        let home = with_rules("x\n");
        let change = Change::Edit(Edit {
            path: home.path().join("elsewhere.md").display().to_string(),
            old: String::new(),
            new: "- two".to_owned(),
        });
        assert!(
            plan(home.path(), &proposal(change, ""))
                .unwrap_err()
                .contains("isn't to your rules")
        );
    }
}
