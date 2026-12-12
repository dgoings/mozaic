use std::path::Path;

use crate::feedback::sent_as;
use crate::mozaic_devtools::{CoreChanges, Settings};
use crate::names::{NOT_THE_WINDOW, in_browser, issue_number};

const NO_CHECKOUT: &str = "Set Checkout in devtools' Settings to your Mozaic checkout: Core changes says to change {name} there, and Mozaic isn't running from one";
const CHANGING: &str = "I'd like a change to Mozaic's {name} extension{why}\n\nMake it in Mozaic's checkout at `{checkout}`, in `{folder}`, working in that folder, on a new branch of the checkout named `{branch}`, and keep the change about this one thing. Run tests only with `MOZAIC_BUILT` set to a folder outside the checkout, as in `MOZAIC_BUILT=/tmp/mozaic-built mozaic test {folder}`, since building into the checkout's own `target` reloads the Mozaic you're running in. Commit with a message that says what changed{fixes}. Then tell me how to try it, in these words: {try} {ready} Ask me when you can't tell what I mean.";
const CHANGING_WINDOW: &str = "I'd like a change to Mozaic's window{why}\n\nMake it in Mozaic's checkout at `{checkout}`, working in the window's code under `app/`, on a new branch of the checkout named `{branch}`, and keep the change about this one thing. Read `CLAUDE.md` there first and follow it, including building and testing in a worktree when Mozaic runs from that checkout. The window and the `mozaic` command line are yours to change; ask me before changing the daemon (`crates/mozaicd/src` outside `src/bin/mozaic/`), the host (`crates/mozaic-host/src`), or `wit/reactor.wit`, saying why, the smallest change, and the alternatives. Commit with a message that says what changed{fixes}. Then tell me how to try it, the way the README and `CLAUDE.md` run the window. {ready} Ask me when you can't tell what I mean.";
const ASKING_FIRST: &str = ". Ask me what it should do before you start.";
const READY: &str = "When I say the branch is ready, and not before: rebase it on `main`, run `/review-pr` (it's in the checkout), push the branch to my fork, never to `autumn-air/mozaic` (make the fork with `gh repo fork autumn-air/mozaic` if I have none), and open the pull request with `gh pr create --repo autumn-air/mozaic`{opening}, with the review in its description, as the Pull requests section of `CLAUDE.md` says (its Maintainer section wins if I'm the maintainer).";
const REBUILD: &str = "In Extensions, click Rebuild beside Mozaic's own extensions, under This checkout: Mozaic loads what changed a few seconds after the build finishes.";
const BUILD: &str = "Run `{build}` in `{checkout}`, or set Checkout in devtools' Settings to `{checkout}` and click Rebuild beside Mozaic's own extensions, under This checkout in Extensions: Mozaic loads what changed a few seconds after the build finishes.";

pub struct Checkout {
    pub root: String,
    pub folder: String,
    rebuilds: bool,
    window: bool,
}

fn expanded(folder: &str, home: &str) -> String {
    match folder.strip_prefix("~/") {
        Some(rest) if !home.is_empty() => format!("{home}/{rest}"),
        _ => folder.to_owned(),
    }
}

fn is_checkout(folder: &str) -> bool {
    !folder.is_empty() && Path::new(folder).join(".git").exists()
}

fn checkout_root(settings: &Settings, sdk: &str, home: &str) -> Option<(String, bool)> {
    let set = expanded(settings.checkout.trim(), home);
    [(set.as_str(), true), (sdk, false)]
        .into_iter()
        .find(|(folder, _)| is_checkout(folder))
        .map(|(root, rebuilds)| (root.to_owned(), rebuilds))
}

pub fn core_root(settings: &Settings, sdk: &str, home: &str) -> Option<String> {
    match settings.core_changes {
        CoreChanges::Copy => None,
        CoreChanges::Checkout => Some(
            checkout_root(settings, sdk, home)
                .map(|(root, _)| root)
                .unwrap_or_default(),
        ),
    }
}

pub fn core_checkout(
    settings: &Settings,
    sdk: &str,
    home: &str,
    name: &str,
) -> Result<Option<Checkout>, String> {
    if settings.core_changes == CoreChanges::Copy {
        return Ok(None);
    }
    let Some((root, rebuilds)) = checkout_root(settings, sdk, home) else {
        let core = Path::new(sdk).join("extensions").join(name).is_dir();
        return if core {
            Err(NO_CHECKOUT.replace("{name}", name))
        } else {
            Ok(None)
        };
    };
    let folder = format!("{root}/extensions/{name}");
    Ok(Path::new(&folder).is_dir().then_some(Checkout {
        root,
        folder,
        rebuilds,
        window: false,
    }))
}

pub fn window_checkout(settings: &Settings, sdk: &str, home: &str) -> Result<Checkout, String> {
    let found = match settings.core_changes {
        CoreChanges::Copy => None,
        CoreChanges::Checkout => checkout_root(settings, sdk, home),
    };
    let (root, rebuilds) = found.ok_or_else(|| NOT_THE_WINDOW.to_owned())?;
    Ok(Checkout {
        folder: root.clone(),
        root,
        rebuilds,
        window: true,
    })
}

fn branch_of(name: &str, url: Option<&str>) -> String {
    match url {
        Some(url) if in_browser(url) => format!("feedback-{name}"),
        Some(url) => format!("feedback-issue-{}", issue_number(url)),
        None => format!("change-{name}"),
    }
}

fn opening(url: Option<&str>) -> String {
    match url {
        Some(url) if !in_browser(url) => format!(" so it fixes {url}"),
        _ => String::new(),
    }
}

fn fixes(url: Option<&str>) -> String {
    match url {
        Some(url) if !in_browser(url) => format!(" and that it fixes {url}"),
        _ => String::new(),
    }
}

pub fn changing(name: &str, url: &str, asked: &str, checkout: &Checkout, build: &str) -> String {
    let why = format!(", and {}:\n\n{asked}", sent_as(url));
    filled(name, Some(url), &why, checkout, build)
}

pub fn changing_from_page(name: &str, checkout: &Checkout, build: &str) -> String {
    filled(name, None, ASKING_FIRST, checkout, build)
}

fn filled(name: &str, url: Option<&str>, why: &str, checkout: &Checkout, build: &str) -> String {
    let tried = if checkout.rebuilds {
        REBUILD.to_owned()
    } else {
        BUILD.replace("{build}", build)
    };
    let template = if checkout.window {
        CHANGING_WINDOW
    } else {
        CHANGING
    };
    template
        .replace("{ready}", &READY.replace("{opening}", &opening(url)))
        .replace("{try}", &tried)
        .replace("{checkout}", &checkout.root)
        .replace("{folder}", &checkout.folder)
        .replace("{branch}", &branch_of(name, url))
        .replace("{fixes}", &fixes(url))
        .replace("{name}", name)
        .replace("{why}", why)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn settings(core_changes: CoreChanges, checkout: &str) -> Settings {
        Settings {
            checkout: checkout.to_owned(),
            build: "scripts/build-wasm".to_owned(),
            upstream: String::new(),
            core_changes,
        }
    }

    fn folder(name: &str, git: bool, extensions: &[&str]) -> String {
        let root: PathBuf = std::env::temp_dir().join(format!("mozaic-core-changes-{name}"));
        drop(std::fs::remove_dir_all(&root));
        std::fs::create_dir_all(&root).unwrap();
        if git {
            std::fs::create_dir(root.join(".git")).unwrap();
        }
        for extension in extensions {
            std::fs::create_dir_all(root.join("extensions").join(extension)).unwrap();
        }
        root.to_str().unwrap().to_owned()
    }

    fn found(settings: &Settings, sdk: &str, name: &str) -> Option<(String, String, bool)> {
        core_checkout(settings, sdk, "/Users/me", name)
            .unwrap()
            .map(|checkout| (checkout.root, checkout.folder, checkout.rebuilds))
    }

    #[test]
    fn a_core_extension_is_changed_in_your_copy_unless_core_changes_says_the_checkout() {
        let checkout = folder("copy", true, &["git"]);
        assert!(found(&settings(CoreChanges::Copy, &checkout), &checkout, "git").is_none());
    }

    #[test]
    fn the_catalog_is_told_the_checkout_only_when_core_changes_says_the_checkout() {
        let set = folder("noted-set", true, &["git"]);
        let sdk = folder("noted-sdk", true, &["git"]);
        let shipped = folder("noted-shipped", false, &["git"]);
        let noted = |core_changes, checkout: &str, sdk: &str| {
            core_root(&settings(core_changes, checkout), sdk, "/Users/me")
        };
        assert_eq!(noted(CoreChanges::Copy, &set, &sdk), None);
        assert_eq!(noted(CoreChanges::Checkout, &set, &sdk), Some(set.clone()));
        assert_eq!(noted(CoreChanges::Checkout, "", &sdk), Some(sdk.clone()));
        assert_eq!(
            noted(CoreChanges::Checkout, "", &shipped),
            Some(String::new())
        );
    }

    #[test]
    fn the_checkout_is_your_checkout_setting_and_then_the_one_mozaic_runs_from() {
        let set = folder("set", true, &["git"]);
        let sdk = folder("sdk", true, &["git"]);
        assert_eq!(
            found(&settings(CoreChanges::Checkout, &set), &sdk, "git"),
            Some((set.clone(), format!("{set}/extensions/git"), true))
        );
        assert_eq!(
            found(&settings(CoreChanges::Checkout, ""), &sdk, "git"),
            Some((sdk.clone(), format!("{sdk}/extensions/git"), false))
        );
        let shipped = folder("shipped", false, &["git"]);
        assert_eq!(
            found(&settings(CoreChanges::Checkout, &shipped), &sdk, "git"),
            Some((sdk.clone(), format!("{sdk}/extensions/git"), false))
        );
    }

    #[test]
    fn with_no_checkout_a_core_extension_is_refused_and_your_own_goes_to_its_copy() {
        let shipped = folder("no-checkout", false, &["git"]);
        let refused = core_checkout(&settings(CoreChanges::Checkout, ""), &shipped, "", "git");
        assert_eq!(
            refused.err().as_deref(),
            Some(
                "Set Checkout in devtools' Settings to your Mozaic checkout: Core changes says to change git there, and Mozaic isn't running from one"
            )
        );
        assert!(found(&settings(CoreChanges::Checkout, ""), &shipped, "pr-watch").is_none());
        let checkout = folder("yours", true, &["git"]);
        assert!(
            found(
                &settings(CoreChanges::Checkout, &checkout),
                &checkout,
                "pr-watch"
            )
            .is_none()
        );
    }

    #[test]
    fn claude_is_asked_to_branch_in_the_checkout_test_outside_it_and_say_how_to_rebuild() {
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        let checkout = Checkout {
            root: "/Users/me/source/mozaic".to_owned(),
            folder: "/Users/me/source/mozaic/extensions/git".to_owned(),
            rebuilds: true,
            window: false,
        };
        let asked = changing(
            "git",
            url,
            "> Show ahead counts",
            &checkout,
            "scripts/build-wasm",
        );
        assert_eq!(
            asked,
            "I'd like a change to Mozaic's git extension, and I sent it as https://github.com/autumn-air/mozaic/issues/42:\n\n> Show ahead counts\n\nMake it in Mozaic's checkout at `/Users/me/source/mozaic`, in `/Users/me/source/mozaic/extensions/git`, working in that folder, on a new branch of the checkout named `feedback-issue-42`, and keep the change about this one thing. Run tests only with `MOZAIC_BUILT` set to a folder outside the checkout, as in `MOZAIC_BUILT=/tmp/mozaic-built mozaic test /Users/me/source/mozaic/extensions/git`, since building into the checkout's own `target` reloads the Mozaic you're running in. Commit with a message that says what changed and that it fixes https://github.com/autumn-air/mozaic/issues/42. Then tell me how to try it, in these words: In Extensions, click Rebuild beside Mozaic's own extensions, under This checkout: Mozaic loads what changed a few seconds after the build finishes. When I say the branch is ready, and not before: rebase it on `main`, run `/review-pr` (it's in the checkout), push the branch to my fork, never to `autumn-air/mozaic` (make the fork with `gh repo fork autumn-air/mozaic` if I have none), and open the pull request with `gh pr create --repo autumn-air/mozaic` so it fixes https://github.com/autumn-air/mozaic/issues/42, with the review in its description, as the Pull requests section of `CLAUDE.md` says (its Maintainer section wins if I'm the maintainer). Ask me when you can't tell what I mean."
        );
        let from_mozaic = Checkout {
            rebuilds: false,
            ..checkout
        };
        assert!(
            changing("git", url, "> Show ahead counts", &from_mozaic, "scripts/build-wasm")
                .contains("in these words: Run `scripts/build-wasm` in `/Users/me/source/mozaic`, or set Checkout in devtools' Settings to `/Users/me/source/mozaic` and click Rebuild")
        );
    }

    #[test]
    fn the_page_asks_your_agent_what_to_change_then_to_branch_in_the_checkout_with_no_issue() {
        let checkout = Checkout {
            root: "/Users/me/source/mozaic".to_owned(),
            folder: "/Users/me/source/mozaic/extensions/git".to_owned(),
            rebuilds: true,
            window: false,
        };
        let asked = changing_from_page("git", &checkout, "scripts/build-wasm");
        assert!(asked.starts_with(
            "I'd like a change to Mozaic's git extension. Ask me what it should do before you start.\n\nMake it in Mozaic's checkout at `/Users/me/source/mozaic`, in `/Users/me/source/mozaic/extensions/git`"
        ));
        assert!(asked.contains("on a new branch of the checkout named `change-git`"));
        assert!(asked.contains("Commit with a message that says what changed. Then tell me"));
        assert!(asked.contains("`gh pr create --repo autumn-air/mozaic`, with the review"));
        assert!(!asked.contains("issues/"));
    }

    #[test]
    fn an_issue_filed_in_the_browser_names_the_branch_for_the_extension_and_fixes_nothing() {
        let url =
            "https://github.com/autumn-air/mozaic/issues/new?labels=feedback&title=Show&body=x";
        assert_eq!(branch_of("git", Some(url)), "feedback-git");
        let checkout = Checkout {
            root: "/Users/me/source/mozaic".to_owned(),
            folder: "/Users/me/source/mozaic/extensions/git".to_owned(),
            rebuilds: true,
            window: false,
        };
        let asked = changing(
            "git",
            url,
            "> Show ahead counts",
            &checkout,
            "scripts/build-wasm",
        );
        assert!(asked.contains("and I'm sending it as an issue from my browser:"));
        assert!(asked.contains("named `feedback-git`"));
        assert!(asked.contains("Commit with a message that says what changed. Then tell me"));
    }

    #[test]
    fn the_window_is_changed_at_the_checkouts_root_and_only_when_core_changes_says_the_checkout() {
        let root = folder("window", true, &["git"]);
        let at = |core_changes, set: &str| {
            window_checkout(&settings(core_changes, set), &root, "/Users/me")
        };
        let found = at(CoreChanges::Checkout, "").unwrap();
        assert_eq!(
            (found.root.as_str(), found.folder.as_str()),
            (root.as_str(), root.as_str())
        );
        assert_eq!(at(CoreChanges::Checkout, "/nowhere").unwrap().root, root);
        assert_eq!(
            at(CoreChanges::Copy, "").err().as_deref(),
            Some(NOT_THE_WINDOW)
        );
        let shipped = folder("window-shipped", false, &[]);
        let none = window_checkout(&settings(CoreChanges::Checkout, ""), &shipped, "");
        assert_eq!(none.err().as_deref(), Some(NOT_THE_WINDOW));
    }

    #[test]
    fn claude_changes_the_window_in_the_checkout_asks_before_the_daemon_and_ends_with_how_to_offer_it()
     {
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        let checkout = Checkout {
            root: "/Users/me/source/mozaic".to_owned(),
            folder: "/Users/me/source/mozaic".to_owned(),
            rebuilds: true,
            window: true,
        };
        let asked = changing(
            "window",
            url,
            "> Make the rail narrower",
            &checkout,
            "scripts/build-wasm",
        );
        assert!(asked.starts_with(
            "I'd like a change to Mozaic's window, and I sent it as https://github.com/autumn-air/mozaic/issues/42:\n\n> Make the rail narrower\n\nMake it in Mozaic's checkout at `/Users/me/source/mozaic`, working in the window's code under `app/`, on a new branch of the checkout named `feedback-issue-42`"
        ));
        assert!(asked.contains("ask me before changing the daemon (`crates/mozaicd/src` outside `src/bin/mozaic/`), the host (`crates/mozaic-host/src`), or `wit/reactor.wit`"));
        assert!(asked.contains("run `/review-pr` (it's in the checkout), push the branch to my fork, never to `autumn-air/mozaic`"));
        assert!(asked.contains("`gh pr create --repo autumn-air/mozaic` so it fixes https://github.com/autumn-air/mozaic/issues/42"));
        assert!(!asked.contains("MOZAIC_BUILT"));
    }

    #[test]
    fn a_checkout_setting_under_your_home_is_found() {
        assert_eq!(
            expanded("~/source/mozaic", "/Users/me"),
            "/Users/me/source/mozaic"
        );
        assert_eq!(expanded("/opt/mozaic", "/Users/me"), "/opt/mozaic");
    }
}
