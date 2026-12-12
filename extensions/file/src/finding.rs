pub const FOUND_AT_MOST: usize = 200_000;

pub const GIT_ARGS: [&str; 6] = [
    "-c",
    "core.quotepath=off",
    "ls-files",
    "--cached",
    "--others",
    "--exclude-standard",
];

pub fn find_args(left_out: &[String], show_hidden: bool) -> Vec<String> {
    let mut pruned: Vec<&str> = left_out.iter().map(String::as_str).collect();
    if !show_hidden {
        pruned.push(".*");
    }
    let mut args: Vec<String> = [".", "-mindepth", "1"].map(ToOwned::to_owned).to_vec();
    if !pruned.is_empty() {
        args.push("(".to_owned());
        for (at, name) in pruned.iter().enumerate() {
            if at > 0 {
                args.push("-o".to_owned());
            }
            args.extend(["-name".to_owned(), (*name).to_owned()]);
        }
        args.extend([")", "-prune", "-o"].map(ToOwned::to_owned));
    }
    args.extend(["-type", "f", "-print"].map(ToOwned::to_owned));
    args
}

fn wanted(path: &str, left_out: &[String], show_hidden: bool) -> bool {
    path.split('/').all(|part| {
        !left_out.iter().any(|name| name == part) && (show_hidden || !part.starts_with('.'))
    })
}

pub fn found(lines: &[String], left_out: &[String], show_hidden: bool) -> String {
    let mut paths: Vec<&str> = lines
        .iter()
        .map(|line| line.strip_prefix("./").unwrap_or(line))
        .filter(|path| !path.is_empty() && wanted(path, left_out, show_hidden))
        .take(FOUND_AT_MOST)
        .collect();
    paths.sort_unstable();
    paths.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(ToOwned::to_owned).collect()
    }

    fn left_out() -> Vec<String> {
        [".git", ".DS_Store"].map(ToOwned::to_owned).to_vec()
    }

    #[test]
    fn a_walk_prunes_what_files_leaves_out_and_dotfiles_unless_they_are_shown() {
        assert_eq!(
            find_args(&left_out(), false).join(" "),
            ". -mindepth 1 ( -name .git -o -name .DS_Store -o -name .* ) -prune -o -type f -print"
        );
        assert_eq!(
            find_args(&left_out(), true).join(" "),
            ". -mindepth 1 ( -name .git -o -name .DS_Store ) -prune -o -type f -print"
        );
        assert_eq!(
            find_args(&[], true).join(" "),
            ". -mindepth 1 -type f -print"
        );
    }

    #[test]
    fn found_paths_drop_the_dot_slash_what_is_left_out_and_hidden_files_then_sort() {
        let printed = lines(
            "./src/b.rs\n./.git/HEAD\nsrc/a.rs\n.github/ci.yml\n./src/.env\n.DS_Store\nREADME.md",
        );
        assert_eq!(
            found(&printed, &left_out(), false),
            "README.md\nsrc/a.rs\nsrc/b.rs"
        );
        assert_eq!(
            found(&printed, &left_out(), true),
            ".github/ci.yml\nREADME.md\nsrc/.env\nsrc/a.rs\nsrc/b.rs"
        );
    }

    #[test]
    fn a_huge_listing_stops_at_the_most() {
        let printed: Vec<String> = (0..FOUND_AT_MOST + 10)
            .map(|at| format!("f/{at}"))
            .collect();
        assert_eq!(found(&printed, &[], true).lines().count(), FOUND_AT_MOST);
    }
}
