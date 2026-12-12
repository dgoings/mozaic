use crate::mozaic_catalog::ShowsRead;

const PROMPT_PLACES: &str = "/prompt.";
const FILE_ROOT: &str = "mozaic:file/root";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Panels,
    Rail,
    PromptLine,
    BehindTheScenes,
}

pub const ALL: [Where; 4] = [
    Where::Panels,
    Where::Rail,
    Where::PromptLine,
    Where::BehindTheScenes,
];

impl Where {
    pub fn label(self) -> &'static str {
        match self {
            Where::Panels => "Panels",
            Where::Rail => "Apps on the rail",
            Where::PromptLine => "Prompt line and ⌘P",
            Where::BehindTheScenes => "Behind the scenes",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Where::Panels => "panels",
            Where::Rail => "rail",
            Where::PromptLine => "prompt-line",
            Where::BehindTheScenes => "behind-the-scenes",
        }
    }

    pub fn order(self) -> usize {
        ALL.iter()
            .position(|each| *each == self)
            .unwrap_or(ALL.len())
    }
}

pub fn place(shows: Option<&ShowsRead>) -> Where {
    match shows {
        Some(shows) if shows.panels > 0 => Where::Panels,
        Some(shows) if shows.prompt_line > 0 => Where::PromptLine,
        Some(shows) if shows.rail > 0 => Where::Rail,
        Some(shows) if shows.palette > 0 => Where::PromptLine,
        _ => Where::BehindTheScenes,
    }
}

fn count(manifest: &toml::Table, key: &str, counts: impl Fn(&toml::Table) -> bool) -> u32 {
    let tables = manifest.get(key).and_then(toml::Value::as_array);
    let counted = tables
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table);
    u32::try_from(counted.filter(|table| counts(table)).count()).unwrap_or(u32::MAX)
}

fn always(_: &toml::Table) -> bool {
    true
}

fn on_the_prompt_line(item: &toml::Table) -> bool {
    item.get("place")
        .and_then(toml::Value::as_str)
        .is_some_and(|place| place.contains(PROMPT_PLACES) || place == FILE_ROOT)
}

fn in_a_panel(panel: &toml::Table) -> bool {
    panel.get("sheet").and_then(toml::Value::as_bool) != Some(true)
}

pub fn read(pkg: &str, manifest: &str) -> Result<ShowsRead, String> {
    let manifest: toml::Table = manifest.parse().map_err(|error| format!("{error}"))?;
    Ok(ShowsRead {
        pkg: pkg.to_owned(),
        panels: count(&manifest, "panel", in_a_panel) + count(&manifest, "layout", always),
        prompt_line: count(&manifest, "input-mode", always)
            + count(&manifest, "item", on_the_prompt_line),
        rail: count(&manifest, "section", always),
        palette: count(&manifest, "command", always),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lands(manifest: &str) -> Where {
        place(Some(&read("acme:x", manifest).unwrap()))
    }

    #[test]
    fn a_panel_of_its_own_puts_it_in_panels_even_with_a_section_and_commands() {
        let manifest = "[[panel]]\ntitle = \"Sketch\"\n[[section]]\nid = \"sketches\"\n[[command]]\nid = \"recent\"\n";
        assert_eq!(lands(manifest), Where::Panels);
    }

    #[test]
    fn a_layout_counts_as_panels() {
        assert_eq!(
            lands("[[layout]]\narrangement = \"layout\"\n"),
            Where::Panels
        );
    }

    #[test]
    fn a_panel_that_is_a_sheet_is_not_a_panel() {
        let manifest = "[[panel]]\ntitle = \"Send feedback\"\nsheet = true\n[[section]]\nid = \"update\"\n[[command]]\nid = \"send\"\n";
        assert_eq!(lands(manifest), Where::Rail);
    }

    #[test]
    fn an_input_mode_or_a_prompt_line_item_puts_it_on_the_prompt_line_before_the_rail() {
        let mode = "[[input-mode]]\nprefix = \"@\"\n[[section]]\nid = \"usage\"\n";
        assert_eq!(lands(mode), Where::PromptLine);
        let item = "[[item]]\nplace = \"mozaic:terminal/prompt.where\"\n";
        assert_eq!(lands(item), Where::PromptLine);
        let root = "[[item]]\nplace = \"mozaic:file/root\"\n";
        assert_eq!(lands(root), Where::PromptLine);
    }

    #[test]
    fn an_item_somewhere_else_does_not_count_as_the_prompt_line() {
        let manifest = "[[item]]\nplace = \"mozaic:workspace/row\"\n[[section]]\nid = \"inbox\"\n";
        assert_eq!(lands(manifest), Where::Rail);
    }

    #[test]
    fn a_section_beats_commands_and_commands_alone_land_with_the_prompt_line() {
        let section = "[[section]]\nid = \"w\"\n[[command]]\nid = \"new\"\n";
        assert_eq!(lands(section), Where::Rail);
        assert_eq!(
            lands("[[command]]\nid = \"dismissed\"\n"),
            Where::PromptLine
        );
    }

    #[test]
    fn nothing_visible_is_behind_the_scenes_and_so_is_not_knowing_yet() {
        assert_eq!(
            lands("[[tool]]\nfunction = \"x\"\n"),
            Where::BehindTheScenes
        );
        assert_eq!(place(None), Where::BehindTheScenes);
    }

    #[test]
    fn a_manifest_that_is_not_toml_says_so() {
        assert!(read("acme:x", "[[panel").is_err());
    }

    #[test]
    fn the_groups_are_ordered_panels_rail_prompt_line_then_behind_the_scenes() {
        let labels: Vec<_> = ALL.iter().map(|each| each.label()).collect();
        assert_eq!(
            labels,
            [
                "Panels",
                "Apps on the rail",
                "Prompt line and ⌘P",
                "Behind the scenes"
            ]
        );
        assert!(Where::Panels.order() < Where::BehindTheScenes.order());
    }

    #[test]
    fn every_shipped_extension_lands_where_it_was_approved() {
        let approved = [
            ("agent", Where::PromptLine),
            ("ask-and-run", Where::PromptLine),
            ("attention", Where::Rail),
            ("canvas", Where::Panels),
            ("catalog", Where::Rail),
            ("claude", Where::BehindTheScenes),
            ("containers", Where::PromptLine),
            ("devtools", Where::Rail),
            ("file", Where::Panels),
            ("git", Where::PromptLine),
            ("sketch", Where::Panels),
            ("terminal", Where::Panels),
            ("web", Where::Panels),
            ("workspace", Where::Rail),
        ];
        let extensions = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (name, expected) in approved {
            let manifest = std::fs::read_to_string(extensions.join(name).join("mozaic.toml"))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(lands(&manifest), expected, "{name}");
        }
    }
}
