use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mozaic_ui::{MenuEntry, MenuGroup};

use serde_json::Value;

use crate::mozaic_agent::OfferedCommand;

const MOZAIC_CONTROLS: [&str; 3] = ["model", "effort", "fast"];
const PROJECT: &str = "This project";
const YOURS: &str = "Yours";
const MOZAIC: &str = "Mozaic";
const CLAUDE_CODE: &str = "Claude Code";
const SEND_TO: &str = "send-to";

const WHERE_SUFFIXES: [&str; 2] = [" (project)", " (user)"];

fn described(description: &str) -> String {
    let trimmed = description.trim_end();
    WHERE_SUFFIXES
        .iter()
        .find_map(|suffix| trimmed.strip_suffix(suffix))
        .unwrap_or(trimmed)
        .to_owned()
}

fn announced(command: &Value) -> Option<OfferedCommand> {
    let name = command["name"].as_str()?.trim_start_matches('/');
    (!name.is_empty()).then(|| OfferedCommand {
        name: name.to_owned(),
        description: described(command["description"].as_str().unwrap_or_default()),
        hint: command["input"]["hint"].as_str().map(str::to_owned),
    })
}

pub fn offered(commands: &Value) -> Vec<OfferedCommand> {
    commands
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(announced)
        .collect()
}

pub fn own() -> Vec<OfferedCommand> {
    vec![OfferedCommand {
        name: SEND_TO.to_owned(),
        description: "Hand it to Claude in any terminal".to_owned(),
        hint: None,
    }]
}

pub fn is_send_to(text: &str) -> bool {
    text.trim().strip_prefix('/') == Some(SEND_TO)
}

pub struct Places<'a> {
    pub project: Option<PathBuf>,
    pub home: &'a Path,
}

fn claude_folder(root: &Path) -> PathBuf {
    root.join(".claude")
}

pub fn project_root(cwd: &Path, home: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    cwd.ancestors()
        .take_while(|folder| *folder != home && folder.parent().is_some())
        .find(|folder| {
            let claude = claude_folder(folder);
            exists(&claude.join("skills")) || exists(&claude.join("commands"))
        })
        .map(Path::to_path_buf)
}

fn lives_in(root: &Path, name: &str, exists: &dyn Fn(&Path) -> bool) -> bool {
    let claude = claude_folder(root);
    exists(&claude.join("skills").join(name).join("SKILL.md"))
        || exists(&claude.join("commands").join(format!("{name}.md")))
}

fn shown(command: &OfferedCommand) -> MenuEntry {
    MenuEntry {
        name: format!("/{}", command.name),
        hint: command.hint.clone().filter(|hint| !hint.is_empty()),
        description: command.description.clone(),
    }
}

fn matches(command: &OfferedCommand, typed: &str) -> bool {
    typed.is_empty()
        || command.name.to_lowercase().contains(typed)
        || command.description.to_lowercase().contains(typed)
}

fn name_first(command: &OfferedCommand, typed: &str) -> bool {
    !command.name.to_lowercase().starts_with(typed)
}

fn folder_name(root: &Path) -> String {
    root.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn detail(root: &str, kind: &str) -> String {
    format!("{root}/.claude/{kind}")
}

pub fn menu(
    commands: &[OfferedCommand],
    text: &str,
    places: &Places,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<MenuGroup> {
    let typed = text.trim().trim_start_matches('/').to_lowercase();
    let mut found: Vec<&OfferedCommand> = commands
        .iter()
        .filter(|command| !MOZAIC_CONTROLS.contains(&command.name.as_str()))
        .filter(|command| matches(command, &typed))
        .collect();
    found.sort_by_key(|command| name_first(command, &typed));
    let (mut project, mut yours, mut mozaic, mut claude) = (vec![], vec![], vec![], vec![]);
    let mut plugins: BTreeMap<&str, Vec<MenuEntry>> = BTreeMap::new();
    for command in found {
        let name = command.name.as_str();
        let group = if command.name == SEND_TO {
            &mut mozaic
        } else if places
            .project
            .as_deref()
            .is_some_and(|root| lives_in(root, name, exists))
        {
            &mut project
        } else if lives_in(places.home, name, exists) {
            &mut yours
        } else if let Some((plugin, _)) = name.split_once(':') {
            plugins.entry(plugin).or_default().push(shown(command));
            continue;
        } else {
            &mut claude
        };
        group.push(shown(command));
    }
    let project_detail = places
        .project
        .as_deref()
        .map(|root| detail(&folder_name(root), "skills"));
    let plugin_groups = plugins
        .into_iter()
        .map(|(plugin, entries)| (plugin, None, entries));
    [
        (PROJECT, project_detail, project),
        (YOURS, Some(detail("~", "skills")), yours),
    ]
    .into_iter()
    .chain(plugin_groups)
    .chain([(MOZAIC, None, mozaic), (CLAUDE_CODE, None, claude)])
    .filter(|(_, _, entries)| !entries.is_empty())
    .map(|(title, detail, entries)| MenuGroup {
        title: title.to_owned(),
        detail,
        entries,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn command(name: &str, description: &str, hint: Option<&str>) -> OfferedCommand {
        OfferedCommand {
            name: name.to_owned(),
            description: description.to_owned(),
            hint: hint.map(str::to_owned),
        }
    }

    fn everything() -> Vec<OfferedCommand> {
        vec![
            command("compact", "Free up context", None),
            command("model", "Pick a model", None),
            command("effort", "Set effort", None),
            command("fast", "Fast mode", None),
            command("review-pr", "Review the branch", None),
            command(
                "pr-tour",
                "Explain a pull request",
                Some("[PR number or URL]"),
            ),
            command("grilling", "Grill you about a plan", Some("")),
            command("ao-sdlc:plan", "Plan an Effort", None),
            command("ao-sdlc:check", "Verify an Effort", None),
            command("mattpocock-skills:tdd", "Test first", None),
            command("anthropic-skills:docx", "Word files", None),
            command("old-prompt", "A command file of yours", None),
        ]
    }

    fn disk(files: &[&str]) -> impl Fn(&Path) -> bool {
        let files: HashSet<PathBuf> = files.iter().map(PathBuf::from).collect();
        move |path| files.contains(path)
    }

    fn places(project: Option<&str>) -> Places<'static> {
        Places {
            project: project.map(PathBuf::from),
            home: Path::new("/home/me"),
        }
    }

    fn titles(groups: &[MenuGroup]) -> Vec<&str> {
        groups.iter().map(|group| group.title.as_str()).collect()
    }

    fn names(group: &MenuGroup) -> Vec<&str> {
        group
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    fn files() -> impl Fn(&Path) -> bool {
        disk(&[
            "/work/mozaic/.claude/skills/review-pr/SKILL.md",
            "/home/me/.claude/skills/pr-tour/SKILL.md",
            "/home/me/.claude/skills/grilling/SKILL.md",
            "/home/me/.claude/commands/old-prompt.md",
        ])
    }

    #[test]
    fn announced_commands_are_read_with_their_hint_and_without_a_slash() {
        use serde_json::json;
        let read = offered(&json!([
            {"name": "pr-tour", "description": "Explain (user)", "input": {"hint": "[PR]"}},
            {"name": "/compact", "description": "Free up context"},
            {"description": "nameless"},
        ]));
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].name, "pr-tour");
        assert_eq!(read[0].description, "Explain");
        assert_eq!(read[0].hint.as_deref(), Some("[PR]"));
        assert_eq!(read[1].name, "compact");
        assert_eq!(read[1].hint, None);
    }

    #[test]
    fn skills_are_grouped_by_where_each_lives() {
        let groups = menu(&everything(), "/", &places(Some("/work/mozaic")), &files());
        assert_eq!(
            titles(&groups),
            [
                "This project",
                "Yours",
                "anthropic-skills",
                "ao-sdlc",
                "mattpocock-skills",
                "Claude Code"
            ]
        );
        assert_eq!(names(&groups[0]), ["/review-pr"]);
        assert_eq!(names(&groups[1]), ["/pr-tour", "/grilling", "/old-prompt"]);
        assert_eq!(names(&groups[2]), ["/anthropic-skills:docx"]);
        assert_eq!(names(&groups[3]), ["/ao-sdlc:plan", "/ao-sdlc:check"]);
        assert_eq!(names(&groups[4]), ["/mattpocock-skills:tdd"]);
        assert_eq!(names(&groups[5]), ["/compact"]);
        assert_eq!(groups[0].detail.as_deref(), Some("mozaic/.claude/skills"));
        assert_eq!(groups[1].detail.as_deref(), Some("~/.claude/skills"));
    }

    #[test]
    fn mozaics_own_commands_have_a_group_after_the_plugins() {
        let mut commands = everything();
        commands.extend(own());
        let groups = menu(&commands, "/", &places(Some("/work/mozaic")), &files());
        assert_eq!(
            titles(&groups),
            [
                "This project",
                "Yours",
                "anthropic-skills",
                "ao-sdlc",
                "mattpocock-skills",
                "Mozaic",
                "Claude Code"
            ]
        );
        assert_eq!(names(&groups[5]), ["/send-to"]);
        assert!(is_send_to(" /send-to "));
        assert!(!is_send_to("/send-to-someone"));
    }

    #[test]
    fn commands_with_a_control_of_their_own_are_left_out() {
        let groups = menu(&everything(), "", &places(None), &files());
        let all: Vec<&str> = groups.iter().flat_map(names).collect();
        for control in ["/model", "/effort", "/fast"] {
            assert!(!all.contains(&control));
        }
    }

    #[test]
    fn a_hint_comes_along_and_an_empty_one_does_not() {
        let groups = menu(&everything(), "/", &places(None), &files());
        let yours = &groups[0];
        assert_eq!(yours.entries[0].hint.as_deref(), Some("[PR number or URL]"));
        assert_eq!(yours.entries[1].hint, None);
    }

    #[test]
    fn typing_narrows_every_group_and_drops_the_empty_ones() {
        let groups = menu(
            &everything(),
            "/pr",
            &places(Some("/work/mozaic")),
            &files(),
        );
        assert_eq!(titles(&groups), ["This project", "Yours"]);
        assert_eq!(names(&groups[0]), ["/review-pr"]);
        assert_eq!(names(&groups[1]), ["/pr-tour", "/old-prompt"]);
    }

    #[test]
    fn what_is_typed_also_finds_a_description() {
        let groups = menu(&everything(), "/plan", &places(None), &files());
        assert_eq!(titles(&groups), ["Yours", "ao-sdlc"]);
        assert_eq!(names(&groups[0]), ["/grilling"]);
        assert_eq!(names(&groups[1]), ["/ao-sdlc:plan"]);
    }

    #[test]
    fn names_that_start_with_what_is_typed_come_first() {
        let commands = vec![
            command("old-prompt", "A file of yours", None),
            command("prompt", "Writes a prompt", None),
        ];
        let groups = menu(&commands, "/pro", &places(None), &disk(&[]));
        assert_eq!(names(&groups[0]), ["/prompt", "/old-prompt"]);
    }

    #[test]
    fn nothing_matching_leaves_no_groups() {
        assert!(menu(&everything(), "/zzz", &places(None), &files()).is_empty());
    }

    #[test]
    fn the_project_is_the_nearest_folder_above_with_a_claude_folder_but_never_home() {
        let exists = disk(&["/work/mozaic/.claude/skills", "/home/me/.claude/skills"]);
        let cwd = Path::new("/work/mozaic/app/src");
        let home = Path::new("/home/me");
        assert_eq!(
            project_root(cwd, home, &exists),
            Some(PathBuf::from("/work/mozaic"))
        );
        assert_eq!(
            project_root(Path::new("/home/me/notes"), home, &exists),
            None
        );
        assert_eq!(project_root(Path::new("/elsewhere"), home, &exists), None);
    }
}
