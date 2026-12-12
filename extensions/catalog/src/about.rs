use crate::mozaic_catalog::{AboutRead, Picture};

pub const FILE: &str = "ABOUT.md";
pub const PICTURES: &str = "screenshots";

fn picture(folder: &str, line: &str) -> Option<Picture> {
    let rest = line.trim().strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](")?;
    let inside = rest.strip_suffix(')')?;
    let (file, caption) = match inside.split_once(" \"") {
        Some((file, caption)) => (file, caption.strip_suffix('"').map(str::to_owned)),
        None => (inside, None),
    };
    file.starts_with(&format!("{PICTURES}/")).then(|| Picture {
        path: format!("{folder}/{file}"),
        alt: alt.to_owned(),
        caption,
    })
}

pub fn read(pkg: &str, folder: &str, markdown: &str) -> AboutRead {
    let mut prose: Vec<&str> = Vec::new();
    let mut pictures = Vec::new();
    for line in markdown.lines() {
        match picture(folder, line) {
            Some(found) => pictures.push(found),
            None => prose.push(line),
        }
    }
    AboutRead {
        pkg: pkg.to_owned(),
        text: prose.join("\n").trim().to_owned(),
        pictures,
    }
}

pub fn first_sentence(text: &str) -> Option<String> {
    let paragraph = text
        .split("\n\n")
        .map(str::trim)
        .find(|paragraph| !paragraph.is_empty())?;
    let flat = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
    let ends = flat.match_indices(". ").map(|(at, _)| at + 1).next();
    Some(flat[..ends.unwrap_or(flat.len())].to_owned())
}

pub fn shown(path: &str) -> bool {
    let path = std::path::Path::new(path);
    let in_pictures = path
        .parent()
        .and_then(|parent| parent.file_name())
        .is_some_and(|name| name == PICTURES);
    let image = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["png", "jpg", "jpeg", "gif", "svg"].contains(&extension.to_ascii_lowercase().as_str())
        });
    in_pictures && image && !path.components().any(|part| part.as_os_str() == "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_lines_become_pictures_and_the_rest_stays_text() {
        let about = read(
            "mozaic:git",
            "/x/git",
            "Shows the branch.\n\n![The chip](screenshots/chip.png \"The branch chip\")\n![Bare](screenshots/b.png)\n![Elsewhere](../x.png)\n\nSwitch from its menu.\n",
        );
        assert_eq!(
            about.text,
            "Shows the branch.\n\n![Elsewhere](../x.png)\n\nSwitch from its menu."
        );
        assert_eq!(about.pictures.len(), 2);
        assert_eq!(about.pictures[0].path, "/x/git/screenshots/chip.png");
        assert_eq!(about.pictures[0].alt, "The chip");
        assert_eq!(
            about.pictures[0].caption.as_deref(),
            Some("The branch chip")
        );
        assert_eq!(about.pictures[1].caption, None);
    }

    #[test]
    fn the_first_sentence_is_the_text_up_to_its_first_full_stop() {
        assert_eq!(
            first_sentence("Runs your agent. You talk to it.\n\nMore."),
            Some("Runs your agent.".to_owned())
        );
        assert_eq!(
            first_sentence("Lays out\nyour workspace: panels, and rails. It also owns looks."),
            Some("Lays out your workspace: panels, and rails.".to_owned())
        );
    }

    #[test]
    fn a_text_with_one_sentence_or_none_gives_that_sentence_or_nothing() {
        assert_eq!(
            first_sentence("\n\nConnects Claude Code to Mozaic"),
            Some("Connects Claude Code to Mozaic".to_owned())
        );
        assert_eq!(first_sentence("  \n "), None);
    }

    #[test]
    fn only_images_in_a_screenshots_folder_can_be_read() {
        assert!(shown("/x/git/screenshots/chip.png"));
        assert!(!shown("/x/git/screenshots/chip.txt"));
        assert!(!shown("/x/git/mozaic.toml"));
        assert!(!shown("/x/git/other/chip.png"));
        assert!(!shown("/x/screenshots/../../etc/a.png"));
    }
}
