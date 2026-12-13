use crate::common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use common::{Client, Daemon, answer_where, ask, built, copy_dir, repo, watch};
use mozaic_window::{ListContributions, OfferedSection, ToDaemon, ToWindow};
use serde_json::json;

const BUILDING: Duration = Duration::from_secs(300);

fn shared_target() -> PathBuf {
    built("customized/target")
}

fn builtins(dir: &Path) -> PathBuf {
    let builtins = dir.join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    for name in ["devtools", "catalog"] {
        copy_dir(&built("extensions").join(name), &builtins.join(name));
    }
    builtins
}

fn renamed_catalog(into: &Path, title: &str) {
    copy_dir(&built("extensions/catalog"), into);
    let manifest = into.join("mozaic.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace(
            "title = \"Extensions\"\n",
            &format!("title = \"{title}\"\n"),
        ),
    )
    .unwrap();
}

async fn sections(client: &mut Client, id: u32) -> Vec<OfferedSection> {
    client.send(&ToDaemon::ListSections { value: id }).await;
    client
        .until(|message| match message {
            ToWindow::Sections(listed) if listed.id == id => Some(listed.sections.clone()),
            _ => None,
        })
        .await
}

async fn titles(client: &mut Client, id: u32) -> Vec<String> {
    sections(client, id)
        .await
        .into_iter()
        .filter(|section| section.pkg == "mozaic:catalog")
        .map(|section| section.title)
        .collect()
}

#[tokio::test]
#[ignore = "loads the built devtools and catalog extensions, which the real tier builds"]
async fn your_copy_of_a_builtin_replaces_it_and_a_broken_one_of_yours_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = builtins(dir.path());
    let yours = dir.path().join("config/extensions");
    renamed_catalog(&yours.join("catalog"), "My extensions");
    std::fs::create_dir_all(yours.join("broken")).unwrap();
    std::fs::write(yours.join("broken/mozaic.toml"), "id = \"me.broken\"\n").unwrap();
    let daemon = Daemon::start_with(dir, |paths| paths.builtins = builtins);
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    assert_eq!(titles(&mut client, 1).await, vec!["My extensions"]);
}

#[tokio::test]
#[ignore = "loads the built devtools and catalog extensions, which the real tier builds"]
async fn an_extension_linked_while_mozaic_runs_loads_and_unlinking_it_brings_the_builtin_back() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = builtins(dir.path());
    let copy = dir.path().join("checkout/catalog");
    renamed_catalog(&copy, "Linked extensions");
    let yours = dir.path().join("config/extensions");
    let daemon = Daemon::start_with(dir, |paths| paths.builtins = builtins);
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    assert_eq!(titles(&mut client, 1).await, vec!["Extensions"]);

    std::fs::create_dir_all(&yours).unwrap();
    std::os::unix::fs::symlink(&copy, yours.join("catalog")).unwrap();
    client
        .until(|message| matches!(message, ToWindow::ExtensionsChanged).then_some(()))
        .await;
    let mut id = 2;
    let deadline = Instant::now() + Duration::from_secs(10);
    while titles(&mut client, id).await != vec!["Linked extensions"] {
        assert!(Instant::now() < deadline, "the linked copy never loaded");
        tokio::time::sleep(Duration::from_millis(200)).await;
        id += 1;
    }

    std::fs::remove_file(yours.join("catalog")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while titles(&mut client, id).await != vec!["Extensions"] {
        assert!(Instant::now() < deadline, "the built-in never came back");
        tokio::time::sleep(Duration::from_millis(200)).await;
        id += 1;
    }
}

#[tokio::test]
#[ignore = "loads the built devtools and catalog extensions, which the real tier builds"]
async fn an_item_for_a_place_no_extension_offers_is_left_out_and_its_extension_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = builtins(dir.path());
    let yours = dir.path().join("config/extensions");
    renamed_catalog(&yours.join("catalog"), "My extensions");
    let manifest = yours.join("catalog/mozaic.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!("{text}\n[[item]]\nplace = \"mozaic:nowhere/x\"\nquery = \"section\"\n"),
    )
    .unwrap();
    let daemon = Daemon::start_with(dir, |paths| paths.builtins = builtins);
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    assert_eq!(titles(&mut client, 1).await, vec!["My extensions"]);
    client
        .send(&ToDaemon::ListContributions(
            mozaic_window::ListContributions {
                id: 2,
                kind: "item".into(),
            },
        ))
        .await;
    let offered = client
        .until(|message| match message {
            ToWindow::Contributions(listed) if listed.id == 2 => Some(listed.offered.clone()),
            _ => None,
        })
        .await;
    assert!(offered.is_empty(), "{offered:?}");
}

fn customize(config: &Path, name: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "customize", name])
        .env("MOZAIC_CONFIG_DIR", config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap()
}

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
#[ignore = "builds git from its source, which the real tier does"]
fn customizing_a_builtin_copies_its_source_into_a_repo_of_yours_and_builds_it() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let made = customize(&config, "git");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let copy = config.join("extensions/git");
    for file in [
        "mozaic.toml",
        "Cargo.toml",
        "src/lib.rs",
        "wit/git.wit",
        ".gitignore",
        "folds.wasm",
        "reactor.wasm",
    ] {
        assert!(copy.join(file).is_file(), "{file} is missing");
    }
    assert!(!copy.join(".building").exists());
    let guide = std::fs::read_to_string(copy.join("AGENTS.md")).unwrap();
    assert!(guide.contains("add a setting for it with today's behavior as the default"));
    assert!(guide.contains("`wit/git.wit`"));
    assert!(guide.contains("docs/extensions/walkthrough.md"));
    assert_eq!(
        std::fs::read_to_string(copy.join("CLAUDE.md")).unwrap(),
        "@AGENTS.md\n"
    );
    assert_eq!(
        git(&copy, &["log", "--format=%an: %s"]),
        "Mozaic: Shipped git"
    );
    assert_eq!(git(&copy, &["status", "--porcelain"]), "");

    let lib = copy.join("src/lib.rs");
    let source = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{source}fn broken( {{}}\n")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["build", "--json"])
        .arg(&copy)
        .env("MOZAIC_CONFIG_DIR", &config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap();
    assert!(!built.status.success());
    let stdout = String::from_utf8_lossy(&built.stdout);
    let finished: serde_json::Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
    let problem = &finished["finished"]["problems"][0];
    assert_eq!(
        problem["at"]["file"],
        lib.canonicalize().unwrap().display().to_string()
    );
    assert_eq!(problem["at"]["line"], source.lines().count() + 1);
    std::fs::write(&lib, source).unwrap();

    let again = customize(&config, "git");
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("is yours already"));
    let unknown = customize(&config, "nothing");
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("ships no extension named nothing"));
}

#[tokio::test]
#[ignore = "builds git from its source and loads the built extensions, which the real tier does"]
async fn customize_makes_your_copy_opens_its_workspace_and_rebuilds_it_as_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = dir.path().join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    for name in [
        "devtools",
        "catalog",
        "workspace",
        "canvas",
        "terminal",
        "git",
    ] {
        copy_dir(&built("extensions").join(name), &builtins.join(name));
    }
    let daemon = Daemon::start_with(dir, |paths| {
        paths.builtins = builtins;
        paths.cache = built("customized/cache");
    });
    let folder = daemon.paths.config.join("extensions/git");
    let mut window = Client::connect(&daemon.paths.socket()).await.unwrap();
    watch(
        &mut window,
        1,
        "mozaic:workspace",
        "mozaic:workspace/workspaces",
        json!({}),
    )
    .await;
    answer_where(&mut window, 1, |_| true).await;
    watch(
        &mut window,
        2,
        "mozaic:devtools",
        "mozaic:devtools/yours",
        json!({}),
    )
    .await;

    let mut page = Client::connect(&daemon.paths.socket()).await.unwrap();
    page.patience = BUILDING;
    let reply = ask(
        &mut page,
        3,
        "mozaic:catalog",
        "mozaic:devtools/customize",
        json!({"name": "git"}),
    )
    .await;
    assert_eq!(reply["_tag"], "ok", "{reply}");
    assert_eq!(reply["value"], folder.display().to_string());

    let asked = window
        .until(|message| match message {
            ToWindow::Live(live) if live.typ == "mozaic:workspace/template-asked" => {
                Some(serde_json::from_str::<serde_json::Value>(&live.payload).unwrap())
            }
            _ => None,
        })
        .await;
    assert_eq!(asked["template"]["name"], "Extension: git");
    assert_eq!(
        asked["template"]["panels"][0]["cwd"],
        folder.display().to_string()
    );
    window.patience = BUILDING;
    let yours = answer_where(&mut window, 2, |yours| {
        yours[0]["last"]["succeeded"] == true
    })
    .await;
    assert_eq!(yours[0]["name"], "git");

    watch(
        &mut window,
        5,
        "mozaic:catalog",
        "mozaic:catalog/section",
        json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me"}}),
    )
    .await;
    let shown = ask(
        &mut page,
        6,
        "mozaic:catalog",
        "mozaic:catalog/show",
        json!({"pkg": "mozaic:git"}),
    )
    .await;
    assert_eq!(shown["_tag"], "ok", "{shown}");
    let status = |content: &serde_json::Value| {
        content
            .as_array()
            .into_iter()
            .flatten()
            .find(|block| block["_tag"] == "facts" && block["title"] == "Your copy")
            .cloned()
    };
    let shown = answer_where(&mut window, 5, |content| {
        status(content).is_some_and(|facts| {
            facts["facts"][0]["value"]
                .as_str()
                .is_some_and(|built| built.starts_with("Built in"))
        })
    })
    .await;
    let facts = status(&shown).unwrap();
    let labels: Vec<&str> = facts["facts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|fact| fact["label"].as_str())
        .collect();
    assert_eq!(labels[..3], ["Build", "Tests", "Changes"], "{facts}");
    assert!(!labels.contains(&"Offered"), "{facts}");

    let again = ask(
        &mut page,
        4,
        "mozaic:catalog",
        "mozaic:devtools/customize",
        json!({"name": "git"}),
    )
    .await;
    assert_eq!(again["_tag"], "err", "{again}");
    assert!(again["value"].as_str().unwrap().contains("yours already"));
}

fn committed(folder: &Path, message: &str) {
    for args in [
        vec!["add", "--all"],
        vec![
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=tester@localhost",
            "commit",
            "--quiet",
            "--message",
            message,
        ],
    ] {
        let status = Command::new("git")
            .current_dir(folder)
            .args(&args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
}

fn written(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn offer_with(root: &Path, name: &str, env: &[(&str, String)]) -> Output {
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    written(
        &root.join("review.md"),
        "### Found\n- nothing\n\n### Checked\n- `mozaic test`: passed\n",
    );
    Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "offer", name, "--review"])
        .arg(root.join("review.md"))
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .env("MOZAIC_CACHE_DIR", root.join("cache"))
        .env(
            "MOZAIC_UPSTREAM",
            format!("file://{}", root.join("upstream.git").display()),
        )
        .env("PATH", path)
        .env("GH_ARGS", root.join("gh-args"))
        .env("GH_LOG", root.join("gh-log"))
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@localhost")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@localhost")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .unwrap()
}

fn offer(root: &Path, name: &str) -> Output {
    offer_with(root, name, &[])
}

fn offerable(root: &Path) -> PathBuf {
    let seed = root.join("seed");
    written(&seed.join("extensions/git/src/lib.rs"), "fn shipped() {}\n");
    written(
        &seed.join("extensions/git/mozaic.toml"),
        "id = \"dev.mozaic.git\"\n",
    );
    written(
        &seed.join("extensions/ask-and-run/mozaic.toml"),
        "id = \"dev.mozaic.ask-and-run\"\n",
    );
    git(&seed, &["init", "--quiet", "--initial-branch", "main"]);
    committed(&seed, "Mozaic");
    let revision = git(&seed, &["rev-parse", "HEAD"]);
    git(
        root,
        &["clone", "--quiet", "--bare", "seed", "upstream.git"],
    );
    for name in ["git", "ask-and-run"] {
        let copy = root.join("config/extensions").join(name);
        copy_dir(&seed.join("extensions").join(name), &copy);
        git(&copy, &["init", "--quiet"]);
        committed(
            &copy,
            &format!(
                "Shipped {name}\n\nFrom {}/extensions/{name} at {revision}",
                seed.display()
            ),
        );
    }
    let copy = root.join("config/extensions/git");
    written(
        &copy.join("src/lib.rs"),
        "fn shipped() {}\nfn stashes() {}\n",
    );
    committed(&copy, "Show the stash count");
    written(&copy.join("src/menu.rs"), "fn menu() {}\n");
    written(&copy.join("AGENTS.md"), "# Your copy\n");
    written(&copy.join(".git/info/exclude"), "/AGENTS.md\n");
    written(
        &root.join("bin/gh"),
        "#!/bin/sh\ncase \"$1 $2\" in\n\"repo view\") printf '{\"viewerPermission\":\"%s\"}\\n' \"${GH_PERMISSION:-WRITE}\"; exit;;\n\"repo fork\") echo forked >> \"$GH_LOG\"; exit;;\n\"pr view\") printf '%s\\n' \"$GH_VIEW\"; exit;;\nesac\nif [ \"$1\" = api ]; then echo tester; exit; fi\nprintf '%s\\n' \"$@\" > \"$GH_ARGS\"\necho https://github.com/autumn-air/mozaic/pull/7\n",
    );
    std::fs::set_permissions(
        root.join("bin/gh"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    copy
}

#[test]
fn offering_your_change_pushes_a_branch_upstream_and_opens_a_pull_request() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let copy = offerable(root);
    let upstream = root.join("upstream.git");

    let offered = offer(root, "git");
    assert!(
        offered.status.success(),
        "{}",
        String::from_utf8_lossy(&offered.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&offered.stdout).trim(),
        "https://github.com/autumn-air/mozaic/pull/7"
    );
    let branch = git(
        &upstream,
        &[
            "branch",
            "--list",
            "offer/git-*",
            "--format=%(refname:short)",
        ],
    );
    assert!(branch.starts_with("offer/git-"), "{branch}");
    let shown = |file: &str| {
        git(
            &upstream,
            &["show", &format!("{branch}:extensions/git/{file}")],
        )
    };
    assert!(shown("src/lib.rs").contains("fn stashes"));
    assert!(shown("src/menu.rs").contains("fn menu"));
    assert_eq!(shown("AGENTS.md"), "");
    assert_eq!(
        git(&upstream, &["log", "-1", "--format=%s", &branch]),
        "Show the stash count"
    );
    assert_eq!(
        git(&copy, &["config", "--get", "mozaic.offered"]),
        "https://github.com/autumn-air/mozaic/pull/7"
    );
    let viewed = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "offered", "git"])
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .env("PATH", format!("{}:{}", root.join("bin").display(), std::env::var("PATH").unwrap()))
        .env(
            "GH_VIEW",
            r#"{"url":"https://github.com/autumn-air/mozaic/pull/7","title":"Show the stash count","state":"OPEN","isDraft":false,"reviewDecision":"CHANGES_REQUESTED"}"#,
        )
        .output()
        .unwrap();
    assert!(
        viewed.status.success(),
        "{}",
        String::from_utf8_lossy(&viewed.stderr)
    );
    let status: serde_json::Value = serde_json::from_slice(&viewed.stdout).unwrap();
    assert_eq!(
        status,
        serde_json::json!({"url": "https://github.com/autumn-air/mozaic/pull/7", "title": "Show the stash count", "state": "open", "review": "changesRequested"})
    );
    let asked = std::fs::read_to_string(root.join("gh-args")).unwrap();
    assert!(asked.contains("--title\nShow the stash count\n"), "{asked}");
    assert!(asked.contains(&format!("--head\n{branch}\n")), "{asked}");
    assert!(asked.contains("--base\nmain\n"), "{asked}");
    let head = git(&upstream, &["rev-parse", &branch]);
    assert!(
        asked.contains(&format!(
            "## Review\n\nReviewed: {head}\n\n### Found\n- nothing"
        )),
        "{asked}"
    );
    assert!(!root.join("gh-log").exists());

    let unreviewed = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "offer", "git"])
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .output()
        .unwrap();
    assert!(!unreviewed.status.success());
    let said = String::from_utf8_lossy(&unreviewed.stderr);
    assert!(said.contains("offering needs a review"), "{said}");

    let elsewhere = root.join("config/extensions/file");
    written(&elsewhere.join("mozaic.toml"), "id = \"old\"\n");
    git(&elsewhere, &["init", "--quiet"]);
    committed(
        &elsewhere,
        "Shipped file\n\nFrom /somewhere/extensions/file at 1111111111111111111111111111111111111111",
    );
    written(&elsewhere.join("mozaic.toml"), "id = \"new\"\n");
    let refused = offer(root, "file");
    assert!(!refused.status.success());
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        said.contains("GitHub doesn't have the version your copy started from"),
        "{said}"
    );
    assert!(said.contains("GitHub doesn't have 1111111"), "{said}");

    let unchanged = offer(root, "ask-and-run");
    assert!(!unchanged.status.success());
    assert!(
        String::from_utf8_lossy(&unchanged.stderr).contains("nothing to offer"),
        "{}",
        String::from_utf8_lossy(&unchanged.stderr)
    );
}

#[test]
fn an_account_that_cant_push_forks_pushes_to_its_fork_and_opens_the_pull_request_from_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let copy = offerable(root);
    git(
        root,
        &["clone", "--quiet", "--bare", "upstream.git", "fork.git"],
    );
    let instead = (
        "GIT_CONFIG_KEY_0",
        "url.file://".to_owned() + &root.join("fork.git").display().to_string() + ".insteadOf",
    );
    let offered = offer_with(
        root,
        "git",
        &[
            ("GH_PERMISSION", "READ".to_owned()),
            ("GIT_CONFIG_COUNT", "1".to_owned()),
            instead,
            (
                "GIT_CONFIG_VALUE_0",
                "https://github.com/tester/upstream.git".to_owned(),
            ),
        ],
    );
    assert!(
        offered.status.success(),
        "{}",
        String::from_utf8_lossy(&offered.stderr)
    );
    let listed = |bare: &str| {
        git(
            &root.join(bare),
            &[
                "branch",
                "--list",
                "offer/git-*",
                "--format=%(refname:short)",
            ],
        )
    };
    let branch = listed("fork.git");
    assert!(branch.starts_with("offer/git-"), "{branch}");
    assert_eq!(listed("upstream.git"), "");
    assert_eq!(
        std::fs::read_to_string(root.join("gh-log")).unwrap().trim(),
        "forked"
    );
    let asked = std::fs::read_to_string(root.join("gh-args")).unwrap();
    assert!(
        asked.contains(&format!("--head\ntester:{branch}\n")),
        "{asked}"
    );
    let head = git(&root.join("fork.git"), &["rev-parse", &branch]);
    assert!(asked.contains(&format!("Reviewed: {head}")), "{asked}");
    assert!(git(&copy, &["config", "--get", "mozaic.offered"]).ends_with("/pull/7"));
}

fn ext(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("ext")
        .args(args)
        .env("HOME", root.join("home"))
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .env("MOZAIC_CACHE_DIR", root.join("cache"))
        .output()
        .unwrap()
}

fn shipped_copy(root: &Path, name: &str) -> PathBuf {
    let copy = root.join("config/extensions").join(name);
    written(&copy.join("src/lib.rs"), "fn shipped() {}\n");
    written(&copy.join(".git/info/exclude"), "/AGENTS.md\n");
    git(&copy, &["init", "--quiet"]);
    committed(
        &copy,
        &format!("Shipped {name}\n\nFrom /mozaic/extensions/{name} at 1234"),
    );
    copy
}

#[test]
fn your_copys_changes_from_the_shipped_one_show_and_a_reset_moves_it_to_the_trash() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let copy = shipped_copy(root, "git");
    written(
        &copy.join("src/lib.rs"),
        "fn shipped() {}\nfn stashes() {}\n",
    );
    committed(&copy, "Show the stash count");
    written(&copy.join("src/menu.rs"), "fn menu() {}\n");
    written(&copy.join("AGENTS.md"), "# Your copy\n");
    let diffed = ext(root, &["diff", "git"]);
    assert!(
        diffed.status.success(),
        "{}",
        String::from_utf8_lossy(&diffed.stderr)
    );
    let patch = String::from_utf8_lossy(&diffed.stdout);
    assert!(
        patch.contains("diff --git a/src/lib.rs b/src/lib.rs\n"),
        "{patch}"
    );
    assert!(patch.contains("+fn stashes() {}"), "{patch}");
    assert!(
        patch.contains("diff --git a/src/menu.rs b/src/menu.rs\n"),
        "{patch}"
    );
    assert!(!patch.contains("AGENTS.md"), "{patch}");
    assert_eq!(git(&copy, &["status", "--porcelain"]), "?? src/menu.rs");

    shipped_copy(root, "ask-and-run");
    assert_eq!(
        String::from_utf8_lossy(&ext(root, &["diff", "ask-and-run"]).stdout),
        ""
    );
    let linked = root.join("config/extensions/notes");
    written(&linked.join("mozaic.toml"), "id = \"me.notes\"\n");
    let refused = ext(root, &["diff", "notes"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("isn't a copy Mozaic made"));
    let kept = ext(root, &["reset", "notes"]);
    assert!(!kept.status.success());
    assert!(linked.join("mozaic.toml").is_file());

    let reset = ext(root, &["reset", "git"]);
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    assert!(
        String::from_utf8_lossy(&reset.stdout)
            .starts_with("reset git: your copy is in the Trash as git,")
    );
    assert!(!copy.exists());
    let trashed = root.join("home/.Trash/git");
    assert!(trashed.join("src/menu.rs").is_file());
    assert_eq!(
        git(&trashed, &["log", "-1", "--format=%s"]),
        "Show the stash count"
    );
    shipped_copy(root, "git");
    let again = ext(root, &["reset", "git"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    let names: Vec<String> = std::fs::read_dir(root.join("home/.Trash"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(
        names.iter().any(|name| name.starts_with("git ")),
        "{names:?}"
    );
}

#[test]
fn a_newer_shipped_version_shows_until_your_copy_merges_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sdk = root.join("sdk/extensions/git");
    written(&sdk.join("mozaic.toml"), "id = \"dev.mozaic.git\"\n");
    written(&sdk.join("src/lib.rs"), "fn shipped() {}\n");
    let copy = root.join("config/extensions/git");
    copy_dir(&sdk, &copy);
    written(
        &copy.join(".gitignore"),
        "/.building\n/folds.wasm\n/reactor.wasm\n",
    );
    written(&copy.join(".git/info/exclude"), "/AGENTS.md\n");
    git(&copy, &["init", "--quiet"]);
    committed(&copy, "Shipped git\n\nFrom /mozaic/extensions/git at 1234");
    let shipped = |root: &Path| {
        Command::new(env!("CARGO_BIN_EXE_mozaic"))
            .args(["ext", "shipped", "git"])
            .env("HOME", root.join("home"))
            .env("MOZAIC_CONFIG_DIR", root.join("config"))
            .env("MOZAIC_CACHE_DIR", root.join("cache"))
            .env("MOZAIC_SDK", root.join("sdk"))
            .output()
            .unwrap()
    };
    let same = shipped(root);
    assert!(
        same.status.success(),
        "{}",
        String::from_utf8_lossy(&same.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&same.stdout), "");
    assert_eq!(
        git(&copy, &["log", "--format=%s", "shipped"]),
        "Shipped git"
    );

    written(&sdk.join("src/lib.rs"), "fn shipped() {}\nfn newer() {}\n");
    written(&sdk.join("src/more.rs"), "fn more() {}\n");
    let newer = shipped(root);
    assert!(
        newer.status.success(),
        "{}",
        String::from_utf8_lossy(&newer.stderr)
    );
    let patch = String::from_utf8_lossy(&newer.stdout);
    assert!(patch.contains("+fn newer() {}"), "{patch}");
    assert!(
        patch.contains("diff --git a/src/more.rs b/src/more.rs"),
        "{patch}"
    );
    assert!(!patch.contains(".gitignore"), "{patch}");
    assert_eq!(
        git(&copy, &["log", "--format=%s", "shipped"]),
        "Shipped git\nShipped git"
    );
    assert_eq!(String::from_utf8_lossy(&shipped(root).stdout), patch);
    assert_eq!(
        git(&copy, &["rev-list", "--count", "shipped"]),
        "2",
        "an unchanged shipped version adds no commit"
    );

    written(&copy.join("src/mine.rs"), "fn mine() {}\n");
    committed(&copy, "Add mine");
    git(
        &copy,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@l",
            "merge",
            "--quiet",
            "--no-edit",
            "shipped",
        ],
    );
    assert!(copy.join("src/more.rs").is_file());
    assert_eq!(String::from_utf8_lossy(&shipped(root).stdout), "");
    let mine = String::from_utf8_lossy(&ext(root, &["diff", "git"]).stdout).into_owned();
    assert!(
        mine.contains("diff --git a/src/mine.rs b/src/mine.rs"),
        "{mine}"
    );
    assert!(!mine.contains("newer"), "{mine}");
}

#[test]
fn a_copy_retires_only_once_the_shipped_one_has_everything_it_had() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sdk = root.join("sdk/extensions/git");
    written(&sdk.join("mozaic.toml"), "id = \"dev.mozaic.git\"\n");
    written(&sdk.join("src/lib.rs"), "fn shipped() {}\n");
    let copy = root.join("config/extensions/git");
    copy_dir(&sdk, &copy);
    written(
        &copy.join(".gitignore"),
        "/.building\n/folds.wasm\n/reactor.wasm\n",
    );
    git(&copy, &["init", "--quiet"]);
    committed(&copy, "Shipped git\n\nFrom /mozaic/extensions/git at 1234");
    written(
        &copy.join("src/lib.rs"),
        "fn shipped() {}\nfn stashes() {}\n",
    );
    committed(&copy, "Show the stash count");
    let retire = |root: &Path| {
        Command::new(env!("CARGO_BIN_EXE_mozaic"))
            .args(["ext", "retire", "git"])
            .env("HOME", root.join("home"))
            .env("MOZAIC_CONFIG_DIR", root.join("config"))
            .env("MOZAIC_CACHE_DIR", root.join("cache"))
            .env("MOZAIC_SDK", root.join("sdk"))
            .output()
            .unwrap()
    };
    let kept = retire(root);
    assert!(!kept.status.success());
    assert!(String::from_utf8_lossy(&kept.stderr).contains("still differs from the shipped one"));
    assert!(copy.is_dir());

    written(
        &sdk.join("src/lib.rs"),
        "fn shipped() {}\nfn stashes() {}\n",
    );
    let retired = retire(root);
    assert!(
        retired.status.success(),
        "{}",
        String::from_utf8_lossy(&retired.stderr)
    );
    assert!(String::from_utf8_lossy(&retired.stdout).starts_with("retired git:"));
    assert!(!copy.exists());
    assert!(root.join("home/.Trash/git/src/lib.rs").is_file());
}

const NOTES_0_1_0: &str = "package me:notes@0.1.0;\n\ninterface facts {\n  /// A note you took.\n  record note-taken {\n    text: string,\n  }\n}\n";

fn notes(root: &Path, name: &str) -> PathBuf {
    let folder = root.join(name);
    written(&folder.join("wit/notes.wit"), NOTES_0_1_0);
    written(
        &folder.join("src/folds.rs"),
        "use crate::mozaic_notes::{Upcasters};\n\nimpl Upcasters for Notes {}\n",
    );
    git(&folder, &["init", "--quiet"]);
    committed(&folder, "Start notes");
    folder
}

fn bumped(root: &Path, folder: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "bump"])
        .arg(folder)
        .env("HOME", root.join("home"))
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn bump_changes_nothing_when_a_fact_was_removed_and_says_to_commit_instead() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = notes(root, "removed");
    let without = "package me:notes@0.1.0;\n\ninterface facts {\n}\n";
    written(&folder.join("wit/notes.wit"), without);
    let output = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "bump"])
        .arg(&folder)
        .env("HOME", root.join("home"))
        .env("MOZAIC_CONFIG_DIR", root.join("config"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(said.contains("nothing was bumped"), "{said}");
    assert!(said.contains("commit the change instead"), "{said}");
    assert_eq!(
        std::fs::read_to_string(folder.join("wit/notes.wit")).unwrap(),
        without
    );
    assert!(!folder.join("wit/history").exists());
}

#[test]
fn bump_keeps_the_old_shape_in_history_and_stubs_its_upcasters_before_or_after_the_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let changed = NOTES_0_1_0.replace(
        "    text: string,\n",
        "    text: string,\n    pinned: bool,\n",
    );
    let stub = "    fn note_taken_0_1_0(old: v0_1_0::NoteTaken) -> NoteTaken {\n        NoteTaken {\n            text: old.text,\n        }\n    }\n";
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();

    let after = notes(root, "after");
    written(&after.join("wit/notes.wit"), &changed);
    let said = bumped(root, &after);
    assert!(
        said.contains("Bumped me:notes to 0.2.0; wit/history/notes@0.1.0.wit keeps 0.1.0."),
        "{said}"
    );
    assert!(
        said.contains("Added note_taken_0_1_0 to src/folds.rs"),
        "{said}"
    );
    assert_eq!(
        read(&after.join("wit/history/notes@0.1.0.wit")),
        NOTES_0_1_0
    );
    assert_eq!(
        read(&after.join("wit/notes.wit")),
        changed.replace("@0.1.0;", "@0.2.0;")
    );
    assert!(
        read(&after.join("src/folds.rs"))
            .contains(&format!("impl Upcasters for Notes {{\n{stub}}}"))
    );
    assert!(bumped(root, &after).contains("is already at 0.2.0"));
    assert!(read(&after.join("wit/notes.wit")).contains("@0.2.0;"));

    let starred = changed.replace(
        "    pinned: bool,\n",
        "    pinned: bool,\n    starred: bool,\n",
    );
    written(
        &after.join("wit/notes.wit"),
        &changed.replace("@0.1.0;", "@0.2.0;"),
    );
    committed(&after, "Pin notes");
    written(
        &after.join("wit/notes.wit"),
        &starred.replace("@0.1.0;", "@0.2.0;"),
    );
    let said = bumped(root, &after);
    assert!(
        said.contains("Bumped me:notes to 0.3.0; wit/history/notes@0.2.0.wit keeps 0.2.0."),
        "{said}"
    );
    assert!(said.contains("Added note_taken_0_2_0"), "{said}");
    assert!(read(&after.join("src/folds.rs")).contains("fn note_taken_0_1_0("));

    let before = notes(root, "before");
    let said = bumped(root, &before);
    assert!(said.contains("Change its records now"), "{said}");
    assert_eq!(
        read(&before.join("wit/history/notes@0.1.0.wit")),
        NOTES_0_1_0
    );
    assert!(bumped(root, &before).contains("is already at 0.2.0"));
    written(
        &before.join("wit/notes.wit"),
        &changed.replace("@0.1.0;", "@0.2.0;"),
    );
    let said = bumped(root, &before);
    assert!(said.contains("Added note_taken_0_1_0"), "{said}");
    assert!(read(&before.join("wit/notes.wit")).contains("@0.2.0;"));
    assert!(read(&before.join("src/folds.rs")).contains(stub));
}

fn new_extension(config: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "new"])
        .args(args)
        .env("MOZAIC_CONFIG_DIR", config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_BUILTINS", built("extensions"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap()
}

#[test]
#[ignore = "builds the sidebar-app template and reads the built extensions, which the real tier does"]
fn a_new_extension_is_the_template_renamed_with_a_guide_that_lists_whats_installed() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let made = new_extension(&config, &["pr-watch"]);
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let folder = config.join("extensions/pr-watch");
    let text = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    assert!(text("wit/pr-watch.wit").contains("package me:pr-watch@0.1.0;"));
    assert!(text("src/lib.rs").contains("mod me_pr_watch"));
    assert!(!text("mozaic.toml").contains("id = \"me."));
    assert!(text("mozaic.toml").contains("title = \"Pr watch\""));
    assert!(text("Cargo.toml").contains("name = \"pr-watch-extension\""));
    let guide = text("AGENTS.md");
    assert!(guide.starts_with("# Your new extension: Pr watch"));
    assert!(guide.contains("## Already installed"));
    assert!(guide.contains("- **git**: Follows each terminal's git repo"));
    assert!(guide.contains("Its facts, requests, and queries: `"));
    assert!(guide.contains("/git/wit/git.wit`."));
    assert!(guide.contains("docs/extensions/README.md"));
    assert!(folder.join("folds.wasm").is_file());
    assert!(folder.join("reactor.wasm").is_file());
    assert_eq!(
        git(&folder, &["log", "--format=%an: %s"]),
        "Mozaic: Started from the sidebar-app template"
    );
    assert_eq!(git(&folder, &["status", "--porcelain"]), "");

    let listed = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "list"])
        .env("MOZAIC_CONFIG_DIR", &config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_BUILTINS", built("extensions"))
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(listed.contains("pr-watch (yours): "), "{listed}");
    assert!(
        listed.contains("git: Follows each terminal's git repo"),
        "{listed}"
    );
    assert!(listed.contains("/git/wit/git.wit\n"), "{listed}");

    let tested = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("test")
        .arg(&folder)
        .env("MOZAIC_CONFIG_DIR", &config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    assert!(String::from_utf8_lossy(&tested.stdout).contains("1 passed"));

    let again = new_extension(&config, &["pr-watch"]);
    assert!(String::from_utf8_lossy(&again.stderr).contains("pick another name"));
    let badly = new_extension(&config, &["PR Watch"]);
    assert!(String::from_utf8_lossy(&badly.stderr).contains("can't name an extension"));
    let unknown = new_extension(&config, &["other", "--template", "nothing"]);
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("has no template named nothing"));
}

fn scaffolded(template: &str, name: &str, adds: &str, human: &str) {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let made = new_extension(&config, &[name, "--template", template]);
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let folder = config.join("extensions").join(name);
    let text = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    let snake = name.replace('-', "_");
    assert!(text(&format!("wit/{name}.wit")).contains(&format!("package me:{name}@0.1.0;")));
    assert!(text("src/lib.rs").contains(&format!("mod me_{snake}")));
    assert!(text("mozaic.toml").contains(adds));
    assert!(text("AGENTS.md").starts_with(&format!("# Your new extension: {human}")));
    assert!(folder.join("folds.wasm").is_file());
    assert!(folder.join("reactor.wasm").is_file());
    let tested = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("test")
        .arg(&folder)
        .env("MOZAIC_CONFIG_DIR", &config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    assert!(String::from_utf8_lossy(&tested.stdout).contains("2 passed"));
}

#[test]
#[ignore = "builds the data-panel and palette-command templates, which the real tier does"]
fn the_data_panel_and_palette_command_templates_make_extensions_that_build_and_pass_their_tests() {
    scaffolded("data-panel", "tally", "title = \"Tally\"", "Tally");
    scaffolded("palette-command", "keep", "group = \"Keep\"", "Keep");
}

#[test]
#[ignore = "builds the block-action, claude-tool, and preset templates, which the real tier does"]
fn the_block_action_claude_tool_and_preset_templates_make_extensions_that_build_and_pass_their_tests()
 {
    scaffolded("block-action", "pins", "[[stream-menu]]", "Pins");
    scaffolded("claude-tool", "scribe", "function = \"scribe\"", "Scribe");
    scaffolded("preset", "shell-diary", "[[preset]]", "Shell diary");
}

#[test]
fn the_theme_template_makes_a_data_only_extension_with_nothing_to_compile() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let made = new_extension(&config, &["ocean", "--template", "theme"]);
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let folder = config.join("extensions/ocean");
    let text = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    assert!(text("wit/ocean.wit").contains("package me:ocean@0.1.0;"));
    assert!(text("mozaic.toml").contains("id = \"ocean\"\nname = \"Ocean\""));
    assert!(text("AGENTS.md").starts_with("# Your new extension: Ocean"));
    assert!(!folder.join("Cargo.toml").exists());
    assert!(!folder.join("folds.wasm").exists());
    let workspace =
        std::fs::read_to_string(config.join("extensions/Cargo.toml")).unwrap_or_default();
    assert!(!workspace.contains("\"ocean\""), "{workspace}");
    let tested = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("test")
        .arg(&folder)
        .env("MOZAIC_CONFIG_DIR", &config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    assert!(String::from_utf8_lossy(&tested.stdout).contains("is data only"));
}

#[test]
fn a_data_only_extension_that_answers_requests_is_told_it_needs_rust() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("asker");
    written(&folder.join("mozaic.toml"), "");
    written(
        &folder.join("wit/asker.wit"),
        "/// Asks.\npackage me:asker@0.1.0;\n\ninterface requests {\n  /// Asks.\n  ask: func() -> result<_, string>;\n}\n",
    );
    let built = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("build")
        .arg(&folder)
        .env("MOZAIC_CONFIG_DIR", dir.path().join("config"))
        .env("MOZAIC_SDK", repo())
        .output()
        .unwrap();
    assert!(!built.status.success());
    assert!(
        String::from_utf8_lossy(&built.stderr).contains("`me:asker/ask`, which needs Rust"),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

#[test]
fn a_theme_may_name_faces_corners_and_chrome_and_no_setting_the_theme_table_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let dressed = |settings: &str| {
        let folder = dir.path().join(settings.split(' ').next().unwrap());
        copy_dir(&repo().join("templates/theme"), &folder);
        let manifest = std::fs::read_to_string(folder.join("mozaic.toml")).unwrap();
        let named = manifest.replace(
            "appearance = \"dark\"\n",
            &format!("appearance = \"dark\"\n{settings}\n"),
        );
        assert_ne!(named, manifest);
        std::fs::write(
            folder.join("mozaic.toml"),
            format!("{named}\n[theme.faces]\nui = '\"IBM Plex Sans\", sans-serif'\nreadout = 'Doto, monospace'\n"),
        )
        .unwrap();
        folder
    };
    let build = |folder: &Path| {
        let built = Command::new(env!("CARGO_BIN_EXE_mozaic"))
            .arg("build")
            .arg(folder)
            .arg("--into")
            .arg(folder.join("out"))
            .env("MOZAIC_CONFIG_DIR", dir.path().join("config"))
            .env("MOZAIC_SDK", repo())
            .env("MOZAIC_WIT", repo().join("wit"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&built.stderr).into_owned();
        assert!(built.status.success(), "{said}");
        assert!(folder.join("out/mozaic.toml").exists());
        said
    };
    let known = build(&dressed("chrome = \"machined\"\ncorners = \"2px\""));
    assert!(!known.contains("couldn't lint it"), "{known}");
    let unknown = build(&dressed("gloss = \"high\""));
    assert!(unknown.contains("unknown setting `gloss`"), "{unknown}");
}

#[tokio::test]
#[ignore = "loads the built devtools and catalog extensions, which the real tier builds"]
async fn a_data_only_extension_of_yours_loads_its_theme_without_a_fold() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = builtins(dir.path());
    copy_dir(
        &repo().join("templates/theme"),
        &dir.path().join("config/extensions/dusk"),
    );
    let daemon = Daemon::start_with(dir, |paths| {
        paths.builtins = builtins;
    });
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let themes = listed(&mut client, 1, "theme").await;
    assert!(
        themes.iter().any(|theme| theme["id"] == "dusk"),
        "{themes:?}"
    );
}

#[tokio::test]
#[ignore = "builds the sidebar-app template and loads the built extensions, which the real tier does"]
async fn a_new_extension_opens_its_workspace_builds_and_offers_its_app() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = dir.path().join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    for name in [
        "devtools",
        "catalog",
        "workspace",
        "canvas",
        "terminal",
        "git",
    ] {
        copy_dir(&built("extensions").join(name), &builtins.join(name));
    }
    let daemon = Daemon::start_with(dir, |paths| {
        paths.builtins = builtins;
        paths.cache = built("customized/cache");
    });
    let mut window = Client::connect(&daemon.paths.socket()).await.unwrap();
    watch(
        &mut window,
        1,
        "mozaic:workspace",
        "mozaic:workspace/workspaces",
        json!({}),
    )
    .await;
    answer_where(&mut window, 1, |_| true).await;

    let mut page = Client::connect(&daemon.paths.socket()).await.unwrap();
    page.patience = BUILDING;
    let reply = ask(
        &mut page,
        2,
        "mozaic:devtools",
        "mozaic:devtools/new-extension",
        json!({"name": "pr-watch"}),
    )
    .await;
    assert_eq!(reply["_tag"], "ok", "{reply}");
    let asked = window
        .until(|message| match message {
            ToWindow::Live(live) if live.typ == "mozaic:workspace/template-asked" => {
                Some(serde_json::from_str::<serde_json::Value>(&live.payload).unwrap())
            }
            _ => None,
        })
        .await;
    assert_eq!(asked["template"]["name"], "Extension: pr-watch");

    let deadline = Instant::now() + BUILDING;
    let mut id = 3;
    while !sections(&mut window, id)
        .await
        .iter()
        .any(|section| section.pkg == "me:pr-watch" && section.title == "Pr watch")
    {
        assert!(
            Instant::now() < deadline,
            "the new extension's app never appeared"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
        id += 1;
    }

    let tested = ask(
        &mut page,
        id + 1,
        "mozaic:devtools",
        "mozaic:devtools/run-tests",
        json!({"name": "pr-watch"}),
    )
    .await;
    assert_eq!(tested["_tag"], "ok", "{tested}");
    assert!(
        tested["value"].as_str().unwrap().contains("1 passed"),
        "{tested}"
    );
}

async fn listed(client: &mut Client, id: u32, kind: &str) -> Vec<serde_json::Value> {
    client
        .send(&ToDaemon::ListContributions(ListContributions {
            id,
            kind: kind.into(),
        }))
        .await;
    client
        .until(|message| match message {
            ToWindow::Contributions(listed) if listed.id == id => Some(
                listed
                    .offered
                    .iter()
                    .map(|offered| serde_json::from_str(&offered.table).unwrap())
                    .collect(),
            ),
            _ => None,
        })
        .await
}

#[tokio::test]
#[ignore = "loads the built devtools and catalog extensions, which the real tier builds"]
async fn a_table_new_to_the_kit_loads_once_ui_wit_names_it_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let wit = dir.path().join("wit");
    std::fs::create_dir_all(&wit).unwrap();
    for entry in std::fs::read_dir(repo().join("wit")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "wit") {
            std::fs::copy(&path, wit.join(path.file_name().unwrap())).unwrap();
        }
    }
    let builtins = builtins(dir.path());
    let yours = dir.path().join("config/extensions/devtools");
    copy_dir(&built("extensions/devtools"), &yours);
    let manifest = yours.join("mozaic.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, format!("{text}\n[[toy]]\nname = \"spinner\"\n")).unwrap();
    let kit = wit.clone();
    let daemon = Daemon::start_with(dir, |paths| {
        paths.builtins = builtins;
        paths.wit = kit;
    });
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    assert!(listed(&mut client, 1, "toy").await.is_empty());

    let ui = wit.join("ui.wit");
    let text = std::fs::read_to_string(&ui).unwrap().replace(
        "interface tables {\n",
        "interface tables {\n  use toy.{toy};\n",
    );
    std::fs::write(
        &ui,
        format!("{text}\ninterface toy {{\n  record toy {{\n    name: string,\n  }}\n}}\n"),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    for id in 2.. {
        let toys = listed(&mut client, id, "toy").await;
        if !toys.is_empty() {
            assert_eq!(toys, [json!({"name": "spinner"})]);
            break;
        }
        assert!(Instant::now() < deadline, "the new table never loaded");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn share(config: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .arg("ext")
        .args(args)
        .env("MOZAIC_CONFIG_DIR", config)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_BUILTINS", built("extensions"))
        .env("MOZAIC_SDK", repo())
        .env("CARGO_TARGET_DIR", shared_target())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

#[test]
#[ignore = "builds an extension from the sidebar-app template three times, which the real tier does"]
fn an_extension_added_from_git_shows_what_it_can_do_and_what_an_update_newly_asks() {
    let dir = tempfile::tempdir().unwrap();
    let theirs = dir.path().join("theirs");
    let made = new_extension(&theirs, &["pr-watch"]);
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let source = theirs.join("extensions/pr-watch");
    let url = source.display().to_string();
    let mine = dir.path().join("mine");
    let said = |output: &Output| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    };

    let unanswered = share(&mine, &["add", &url]);
    assert_eq!(unanswered.status.code(), Some(1), "{}", said(&unanswered));
    assert!(
        said(&unanswered).contains("Run mozaic ext add"),
        "{}",
        said(&unanswered)
    );
    assert!(!mine.join("extensions/pr-watch").exists());

    let added = share(&mine, &["add", &url, "--yes"]);
    assert!(added.status.success(), "{}", said(&added));
    let review = said(&added);
    assert!(review.starts_with("me:pr-watch 0.1.0\n"), "{review}");
    assert!(
        review.contains("It listens to\n  mozaic:git/branch-changed"),
        "{review}"
    );
    assert!(review.contains(&format!("from {url}")), "{review}");
    let folder = mine.join("extensions/pr-watch");
    assert!(folder.join("reactor.wasm").is_file());
    assert!(
        std::fs::read_to_string(mine.join("extensions/Cargo.toml"))
            .unwrap()
            .contains("\"pr-watch\"")
    );
    assert!(said(&share(&mine, &["add", &url, "--yes"])).contains("is yours already"));
    assert!(said(&share(&mine, &["update", "pr-watch"])).contains("pr-watch is up to date"));

    let wit = source.join("wit/pr-watch.wit");
    let text = std::fs::read_to_string(&wit).unwrap();
    written(
        &wit,
        &format!("{text}\nworld uses {{\n  import mozaic:terminal/queries@0.6.0;\n}}\n"),
    );
    committed(&source, "Ask the terminal where it is");
    let updated = share(&mine, &["update", "pr-watch", "--yes"]);
    assert!(updated.status.success(), "{}", said(&updated));
    assert!(
        said(&updated).contains("It asks\n  new: mozaic:terminal\n"),
        "{}",
        said(&updated)
    );
    assert_eq!(
        git(&folder, &["rev-parse", "HEAD"]),
        git(&source, &["rev-parse", "HEAD"])
    );
    assert!(
        std::fs::read_to_string(folder.join("wit/pr-watch.wit"))
            .unwrap()
            .contains("world uses")
    );

    let home = dir.path().join("home");
    let removed = Command::new(env!("CARGO_BIN_EXE_mozaic"))
        .args(["ext", "remove", "pr-watch"])
        .env("HOME", &home)
        .env("MOZAIC_CONFIG_DIR", &mine)
        .env("MOZAIC_DATA_DIR", built("customized"))
        .env("MOZAIC_SDK", repo())
        .output()
        .unwrap();
    assert!(removed.status.success(), "{}", said(&removed));
    assert!(!folder.exists());
    assert!(home.join(".Trash/pr-watch/wit/pr-watch.wit").is_file());
}
