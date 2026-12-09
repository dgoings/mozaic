#![cfg_attr(not(feature = "reactor"), allow(dead_code))]

use crate::boxes::side_word;
use crate::making::UPLOAD;
use crate::mozaic_ds9::{BroughtBack, Side, WorkState};

pub const BRING_BACK: &str = "bring-back";
pub const REMOVE: &str = "remove";
pub const BRANCH: &str = "branch";
pub const PATCH: &str = "patch";
pub const NOTHING: &str = "nothing";
pub const MOST_TERMINALS: usize = 3;
pub const MOST_BRINGING: usize = 2;
const FORCE: &str = "--force";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    Rm(Vec<String>),
    Refused(String),
}

pub fn rm_args(name: &str, side: Side) -> Vec<String> {
    ["rm", name, &format!("--{}", side_word(side)), "--json"]
        .map(str::to_owned)
        .into_iter()
        .filter(|arg| arg != FORCE)
        .collect()
}

pub fn without_force(argv: &[String]) -> Result<(), String> {
    if argv.iter().any(|arg| arg == FORCE) {
        return Err("Mozaic never passes --force to ds9".to_owned());
    }
    Ok(())
}

pub fn is_upload(state: &WorkState) -> bool {
    state.source.as_deref() == Some(UPLOAD)
}

pub fn safe_now(state: &WorkState) -> Option<&BroughtBack> {
    let brought = state.brought.as_ref()?;
    (!state.working && brought.turns == state.turns).then_some(brought)
}

fn where_said(brought: &BroughtBack) -> String {
    if brought.kind == NOTHING {
        "It has no changes since it was uploaded.".to_owned()
    } else {
        format!("Its work is in {}.", brought.r#where)
    }
}

pub fn removal(name: &str, side: Side, state: &WorkState) -> Removal {
    if !is_upload(state) {
        return Removal::Rm(rm_args(name, side));
    }
    match safe_now(state) {
        Some(brought) => Removal::Refused(format!(
            "DS9 removes an uploaded sandbox only with --force. {} To remove it, run ds9 rm {name} --force yourself.",
            where_said(brought)
        )),
        None if state.working => Removal::Refused(format!(
            "Claude is working in {name}: let it finish, bring its work back, then remove it."
        )),
        None if state.brought.is_some() => Removal::Refused(format!(
            "Claude worked in {name} after its work was last brought back: bring it back again first."
        )),
        None => Removal::Refused(format!(
            "{name}'s work hasn't been brought back to this Mac: bring it back first."
        )),
    }
}

pub fn removed(stdout: &str) -> bool {
    stdout.lines().rev().any(|line| {
        serde_json::from_str::<serde_json::Value>(line.trim())
            .is_ok_and(|value| value["removed"] == serde_json::Value::Bool(true))
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Reuse(String),
    New,
    Full,
}

pub fn terminal_for(users: &[(String, bool)]) -> Pick {
    if let Some((terminal, _)) = users.iter().find(|(_, working)| !working) {
        return Pick::Reuse(terminal.clone());
    }
    if users.len() >= MOST_TERMINALS {
        Pick::Full
    } else {
        Pick::New
    }
}

pub fn full_said(name: &str) -> String {
    format!(
        "{name} already has {MOST_TERMINALS} terminals with Claude working: wait for one to finish"
    )
}

pub fn asks_first(clones: bool, side: Side) -> bool {
    !clones || side == Side::Cloud
}

pub fn room_to_bring(bringing: usize) -> Result<(), String> {
    if bringing >= MOST_BRINGING {
        return Err(format!(
            "Mozaic is already bringing back {MOST_BRINGING} sandboxes' work: wait for one to finish"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(source: Option<&str>, turns: u32, working: bool, brought: Option<u32>) -> WorkState {
        WorkState {
            source: source.map(str::to_owned),
            folder: Some("/Users/someone/api".into()),
            turns,
            working,
            brought: brought.map(|turns| BroughtBack {
                kind: PATCH.into(),
                r#where: "/data/brought-back/ds9-a-x.patch".into(),
                turns,
            }),
        }
    }

    #[test]
    fn a_repo_sandbox_and_one_mozaic_did_not_make_always_go_to_plain_ds9_rm() {
        for source in [Some("octocat/api@main"), None] {
            for (turns, working, brought) in [(0, false, None), (5, true, Some(1))] {
                assert_eq!(
                    removal(
                        "ds9-a",
                        Side::Cloud,
                        &state(source, turns, working, brought)
                    ),
                    Removal::Rm(
                        ["rm", "ds9-a", "--cloud", "--json"]
                            .map(str::to_owned)
                            .to_vec()
                    )
                );
            }
        }
        assert_eq!(rm_args("ds9-a", Side::Laptop)[2], "--local");
    }

    #[test]
    fn an_upload_with_no_newer_bring_back_is_refused_and_even_a_safe_one_is_left_to_you() {
        let never = removal("ds9-a", Side::Laptop, &state(Some(UPLOAD), 2, false, None));
        assert!(
            matches!(&never, Removal::Refused(why) if why.contains("hasn't been brought back"))
        );
        let older = removal(
            "ds9-a",
            Side::Laptop,
            &state(Some(UPLOAD), 3, false, Some(2)),
        );
        assert!(
            matches!(&older, Removal::Refused(why) if why.contains("after its work was last brought back"))
        );
        let busy = removal(
            "ds9-a",
            Side::Laptop,
            &state(Some(UPLOAD), 2, true, Some(2)),
        );
        assert!(matches!(&busy, Removal::Refused(why) if why.contains("working")));
        assert_eq!(
            removal("ds9-a", Side::Laptop, &state(Some(UPLOAD), 2, false, Some(2))),
            Removal::Refused(
                "DS9 removes an uploaded sandbox only with --force. Its work is in /data/brought-back/ds9-a-x.patch. To remove it, run ds9 rm ds9-a --force yourself.".into()
            )
        );
    }

    #[test]
    fn no_argv_the_reactor_builds_ever_holds_force() {
        let sources = [Some(UPLOAD), Some("octocat/api@main"), None];
        for source in sources {
            for side in [Side::Laptop, Side::Cloud] {
                for (turns, working, brought) in
                    [(0, false, None), (1, false, Some(1)), (2, true, Some(1))]
                {
                    if let Removal::Rm(argv) =
                        removal("ds9-a", side, &state(source, turns, working, brought))
                    {
                        assert!(!argv.iter().any(|arg| arg.contains("force")), "{argv:?}");
                        assert!(without_force(&argv).is_ok());
                    }
                }
            }
        }
        assert!(
            !rm_args("--force", Side::Laptop)
                .iter()
                .any(|arg| arg == "--force")
        );
        assert!(without_force(&["rm".into(), "ds9-a".into(), "--force".into()]).is_err());
    }

    #[test]
    fn only_ds9s_own_removed_answer_counts_as_removed() {
        assert!(removed(
            "{\"name\":\"ds9-a\",\"removed\":true,\"backedUp\":[]}\n"
        ));
        assert!(!removed("{\"error\":\"push failed\"}\n"));
        assert!(!removed("removed true"));
    }

    #[test]
    fn run_in_sandbox_reuses_an_idle_terminal_and_opens_at_most_three() {
        let user = |name: &str, working| (name.to_owned(), working);
        assert_eq!(terminal_for(&[]), Pick::New);
        assert_eq!(
            terminal_for(&[user("panel:a", true), user("panel:b", false)]),
            Pick::Reuse("panel:b".into())
        );
        assert_eq!(
            terminal_for(&[user("panel:a", true), user("panel:b", true)]),
            Pick::New
        );
        assert_eq!(
            terminal_for(&[user("a", true), user("b", true), user("c", true)]),
            Pick::Full
        );
    }

    #[test]
    fn a_clone_in_the_cloud_or_any_upload_asks_you_first_and_a_laptop_clone_does_not() {
        assert!(!asks_first(true, Side::Laptop));
        assert!(asks_first(true, Side::Cloud));
        assert!(asks_first(false, Side::Laptop));
        assert!(asks_first(false, Side::Cloud));
        assert!(room_to_bring(MOST_BRINGING - 1).is_ok());
        assert!(room_to_bring(MOST_BRINGING).is_err());
    }
}
