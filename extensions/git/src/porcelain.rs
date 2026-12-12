use crate::mozaic_git::{Branch, BranchChanged, Repo};

pub fn repo(root: &str, status: &str) -> Option<Repo> {
    let root = root.trim();
    if root.is_empty() {
        return None;
    }
    let mut repo = Repo {
        root: root.to_owned(),
        branch: String::new(),
        ahead: 0,
        behind: 0,
        changed: 0,
    };
    for line in status.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            head.clone_into(&mut repo.branch);
        } else if let Some(counts) = line.strip_prefix("# branch.ab ") {
            let mut counts = counts.split_whitespace();
            let count = |text: Option<&str>| {
                text.map(|text| text.trim_start_matches(['+', '-']))
                    .and_then(|text| text.parse().ok())
                    .unwrap_or(0)
            };
            repo.ahead = count(counts.next());
            repo.behind = count(counts.next());
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            repo.changed += 1;
        }
    }
    Some(repo)
}

pub fn folder_of(path: &str) -> String {
    match path.rsplit_once('/') {
        Some(("", _)) | None => "/".to_owned(),
        Some((folder, _)) => folder.to_owned(),
    }
}

pub fn default_branch(head: &str) -> Option<String> {
    let name = head
        .trim()
        .split_once('/')
        .map_or(head.trim(), |(_, name)| name);
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn branches(listed: &str) -> Vec<Branch> {
    listed
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, head) = line.split_once('\t').unwrap_or((line, ""));
            Branch {
                name: name.trim().to_owned(),
                current: head.trim() == "*",
            }
        })
        .collect()
}

pub fn switched(known: Option<&Repo>, now: Option<&Repo>) -> Option<BranchChanged> {
    let (known, now) = (known?, now?);
    (known.root == now.root && known.branch != now.branch).then(|| BranchChanged {
        root: now.root.clone(),
        previous: known.branch.clone(),
        current: now.branch.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_asked_about_from_the_folder_holding_it() {
        assert_eq!(folder_of("/repo/src/lib.rs"), "/repo/src");
        assert_eq!(folder_of("/lib.rs"), "/");
        assert_eq!(folder_of("lib.rs"), "/");
    }

    #[test]
    fn a_branch_changes_only_when_the_same_repo_names_another_branch() {
        let at = |root: &str, branch: &str| Repo {
            root: root.into(),
            branch: branch.into(),
            ahead: 0,
            behind: 0,
            changed: 0,
        };
        let main = at("/repo", "main");
        let switched_to = switched(Some(&main), Some(&at("/repo", "notes"))).unwrap();
        assert_eq!(
            (
                switched_to.root.as_str(),
                switched_to.previous.as_str(),
                switched_to.current.as_str()
            ),
            ("/repo", "main", "notes")
        );
        assert!(switched(Some(&main), Some(&main)).is_none());
        assert!(switched(Some(&main), Some(&at("/other", "notes"))).is_none());
        assert!(switched(None, Some(&main)).is_none());
        assert!(switched(Some(&main), None).is_none());
    }

    #[test]
    fn a_status_reads_as_the_branch_how_far_it_is_and_what_changed() {
        let status = "# branch.oid 1a2b\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n1 .M N... 100644 100644 100644 a b src/app.rs\n? notes.md\n";
        let seen = repo("/repo\n", status).unwrap();
        assert_eq!(
            (
                seen.root.as_str(),
                seen.branch.as_str(),
                seen.ahead,
                seen.behind,
                seen.changed
            ),
            ("/repo", "main", 2, 1, 2)
        );
        assert_eq!(repo("", status), None);
        let clean = repo("/repo", "# branch.head (detached)\n").unwrap();
        assert_eq!(
            (clean.branch.as_str(), clean.ahead, clean.changed),
            ("(detached)", 0, 0)
        );
    }

    #[test]
    fn the_default_branch_is_what_the_remotes_head_names() {
        assert_eq!(default_branch("origin/main\n").as_deref(), Some("main"));
        assert_eq!(
            default_branch("origin/release/1\n").as_deref(),
            Some("release/1")
        );
        assert_eq!(default_branch(""), None);
    }

    #[test]
    fn branches_mark_the_current_one() {
        let listed = branches("main\t*\n123-write-checks\t \n");
        assert_eq!(
            listed
                .iter()
                .map(|branch| (branch.name.as_str(), branch.current))
                .collect::<Vec<_>>(),
            [("main", true), ("123-write-checks", false)]
        );
    }
}
