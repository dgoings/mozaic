#[allow(dead_code)]
mod mozaic_memory {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::path::Path;
use std::process::Command;

use mozaic_memory::{
    MemoriesDrawn, PACKAGE, Recall, Recalled, Remember, Revise, Revision, Scope, Written,
};
use mozaic_terminal::{SessionReason, SessionStarted};
use mozaic_test::{Rig, until};
use mozaic_wit_json::WitResult;

const A: &str = "terminal:a";
const B: &str = "terminal:b";

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .expect("git runs");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn serve(rig: &Rig, count: usize) {
    for _ in 0..count {
        let spawned = rig.spawned();
        assert_eq!(spawned.program, "/bin/sh");
        assert_eq!(spawned.args[2], "git");
        let output = Command::new(&spawned.program)
            .args(&spawned.args)
            .current_dir(&spawned.cwd)
            .envs(spawned.env.iter().cloned())
            .output()
            .expect("the reactor's git runs");
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            spawned.send_line(line);
        }
        spawned.exit(output.status.code());
    }
}

fn in_terminal(rig: &Rig, stream: &str, cwd: &Path) {
    rig.log(
        stream,
        &SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: cwd.display().to_string(),
            reason: SessionReason::Started,
        },
    );
}

fn remembered(rig: &Rig, stream: &str, title: &str, text: &str, scope: Scope) -> Written {
    remembered_serving(rig, stream, title, text, scope, 1)
}

fn remembered_serving(
    rig: &Rig,
    stream: &str,
    title: &str,
    text: &str,
    scope: Scope,
    serving: usize,
) -> Written {
    let remember = Remember {
        title: title.to_owned(),
        text: text.to_owned(),
        tags: vec!["test".to_owned()],
        scope,
    };
    match rig
        .request_during(stream, &remember, || serve(rig, serving))
        .0
    {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("remembering {title}: {value}"),
    }
}

fn recalled(rig: &Rig, stream: &str, about: &str) -> Vec<Recalled> {
    let recall = Recall {
        about: about.to_owned(),
        limit: None,
    };
    match rig.request_during(stream, &recall, || serve(rig, 1)).0 {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("recalling {about}: {value}"),
    }
}

fn commits(folder: &Path) -> String {
    git(folder, &["rev-list", "--count", "HEAD"])
}

#[test]
#[ignore = "loads the built memory extension, which the real tier builds"]
fn a_memory_is_recalled_in_its_repository_and_general_ones_everywhere_each_write_a_commit() {
    let base = tempfile::tempdir().unwrap();
    let folder = base.path().join("memory");
    let (a, b) = (base.path().join("app-a"), base.path().join("app-b"));
    for repo in [&a, &b] {
        std::fs::create_dir_all(repo).unwrap();
        git(repo, &["init", "-q"]);
    }
    let settings = format!(
        "[extensions.\"mozaic:memory\"]\nfolder = {:?}\n",
        folder.display().to_string()
    );
    let rig = Rig::with_settings(&["extensions/memory", "extensions/terminal"], &settings);
    in_terminal(&rig, A, &a);
    in_terminal(&rig, B, &b);

    let tea = remembered(
        &rig,
        A,
        "Tea",
        "Green tea at four, never after six.",
        Scope::General,
    );
    assert_eq!(tea.path, "general/tea.md");
    let built = remembered_serving(&rig, A, "Build", "Build app A with bun.", Scope::Project, 2);
    assert!(built.path.starts_with("projects/app-a-"));
    serve(&rig, 5);
    until("the first commit", || {
        (commits(&folder) == "1").then_some(())
    });
    assert_eq!(
        git(&folder, &["log", "-1", "--format=%s"]),
        "remember tea; remember build"
    );
    remembered(
        &rig,
        B,
        "Build",
        "The secret build of app B.",
        Scope::Project,
    );
    serve(&rig, 2);
    until("two commits", || (commits(&folder) == "2").then_some(()));

    let from_a: Vec<String> = recalled(&rig, A, "build tea")
        .into_iter()
        .map(|each| each.text)
        .collect();
    assert_eq!(from_a.len(), 2);
    assert!(from_a.contains(&"Build app A with bun.".to_owned()));
    assert!(from_a.iter().all(|text| !text.contains("app B")));
    let from_b: Vec<String> = recalled(&rig, B, "build tea")
        .into_iter()
        .map(|each| each.text)
        .collect();
    assert_eq!(from_b.len(), 2);
    assert!(from_b.iter().all(|text| !text.contains("app A")));

    let file = folder.join(&tea.path);
    let by_hand = std::fs::read_to_string(&file)
        .unwrap()
        .replace("Green tea", "Oolong");
    std::fs::write(&file, &by_hand).unwrap();
    let edited = until("the edit in a recall", || {
        recalled(&rig, A, "oolong").into_iter().next()
    });
    assert_eq!(edited.text, "Oolong at four, never after six.");
    let stale = Revise {
        path: tea.path.clone(),
        text: "Coffee instead.".to_owned(),
        base: tea.hash.clone(),
    };
    let refused = rig.request_during(A, &stale, || serve(&rig, 1)).0;
    let WitResult::Ok {
        value: Revision::Changed(now),
    } = refused
    else {
        panic!("a revise against the old hash was answered {refused:?}");
    };
    assert_eq!(now.hash, edited.hash);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), by_hand);

    let drawn = rig.wait_for::<MemoriesDrawn>(PACKAGE, |drawn| {
        rig.read(&drawn.blocks.hash).matches("\"group\":").count() == 3
    });
    let list = rig.read(&drawn.blocks.hash);
    for text in ["Oolong", "Green tea", "with bun", "secret build"] {
        assert!(!list.contains(text), "{text} is in the drawn list");
    }
    assert_eq!(commits(&folder), "2");
    assert_eq!(git(&folder, &["status", "--porcelain"]), "M general/tea.md");
}
