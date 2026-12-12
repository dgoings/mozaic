pub const READS: &str = "mozaic";
pub const ACTS: &str = "mozaic-act";
const INSTRUCTIONS: &str = "You are running inside Mozaic, a terminal app. These tools see its workspaces, panels, and terminals, and the extensions Mozaic is built from. When the person mentions something they ran, read it with terminal_command_output instead of asking them to paste it. When they ask what Mozaic or one of its extensions does, look it up with these tools rather than answering from memory: a name like git or terminal may mean Mozaic's extension rather than the program.";
const NAMING: &str = "When you open a panel with one of these tools, rename it with workspace_rename_panel to a short title that says what it shows for the task at hand. For a file, start with the file's name, as in `auth.ts · Token refresh`.";
const RENAME: &str = "workspace_rename_panel";

pub fn instructions(naming: bool) -> String {
    if naming {
        format!("{INSTRUCTIONS} {NAMING}")
    } else {
        INSTRUCTIONS.to_owned()
    }
}

pub fn quiet_tools(reads: bool, naming: bool) -> Vec<String> {
    let reads = reads.then(|| format!("mcp__{READS}"));
    let renames = naming.then(|| format!("mcp__{ACTS}__{RENAME}"));
    reads.into_iter().chain(renames).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naming_opened_panels_adds_one_instruction() {
        assert_eq!(instructions(false), INSTRUCTIONS);
        assert_eq!(instructions(true), format!("{INSTRUCTIONS} {NAMING}"));
    }

    #[test]
    fn a_file_panel_is_named_with_its_file_first() {
        assert!(
            instructions(true).contains(
                "For a file, start with the file's name, as in `auth.ts · Token refresh`."
            )
        );
    }

    #[test]
    fn naming_opened_panels_lets_claude_rename_without_asking() {
        assert_eq!(quiet_tools(false, false), Vec::<String>::new());
        assert_eq!(quiet_tools(true, false), ["mcp__mozaic"]);
        assert_eq!(
            quiet_tools(false, true),
            ["mcp__mozaic-act__workspace_rename_panel"]
        );
        assert_eq!(
            quiet_tools(true, true),
            ["mcp__mozaic", "mcp__mozaic-act__workspace_rename_panel"]
        );
    }
}
