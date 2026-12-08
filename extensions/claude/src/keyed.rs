use std::time::{Duration, Instant};

use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_agent::{Provider, Variable};
use mozaic_reactor::{Command, Process};

pub const KEYED: &str = "claude-key";
pub const NAME: &str = "Claude (API key)";
pub const NO_KEY: &str = "API key: run mozaic key set anthropic in a terminal";
pub const WRAPPER: &str = r#"k=$(/usr/bin/security find-generic-password -s "$1" -a api-key -w) || { echo "no API key: run mozaic key set $2" >&2; exit 78; }; export "$3=$k"; unset k; shift 3; exec "$@""#;
const SECURITY: &str = "/usr/bin/security";
const SERVICE: &str = "mozaic.anthropic";
const KEY_NAME: &str = "anthropic";
const VARIABLE: &str = "ANTHROPIC_API_KEY";
const SCRUB: &str = "CLAUDE_CODE_SUBPROCESS_ENV_SCRUB";
const MISSING_EXIT: &str = "exit code 78";
const NOT_FOUND: i32 = 44;
const PROBE_LIMIT: Duration = Duration::from_secs(10);
const RECHECK_AFTER: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Keyed {
    pub wanted: Option<String>,
    checked: Option<Instant>,
}

impl Keyed {
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self.wanted.is_some()
            || self
                .checked
                .is_none_or(|at| now.duration_since(at) >= RECHECK_AFTER);
        if due {
            self.checked = Some(now);
        }
        due
    }
}

pub fn keyed(plain: &Provider) -> Provider {
    let mut args: Vec<String> = ["-c", WRAPPER, "sh", SERVICE, KEY_NAME, VARIABLE]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    args.push(plain.program.clone());
    args.extend(plain.args.iter().cloned());
    let mut env = plain.env.clone();
    env.push(Variable {
        name: SCRUB.into(),
        value: "1".into(),
    });
    Provider {
        provider: KEYED.into(),
        name: NAME.into(),
        program: "/bin/sh".into(),
        args,
        env,
        adapter: None,
        fallback: false,
        ..plain.clone()
    }
}

pub fn missing_key(reason: &str) -> bool {
    reason.contains(MISSING_EXIT)
}

pub async fn stored(cwd: &str) -> Result<bool, String> {
    let process = Process::start(&Command::new(
        SECURITY,
        &["find-generic-password", "-s", SERVICE, "-a", "api-key"],
        cwd,
    ));
    let finished = async {
        process.lines().for_each(|_| future::ready(())).await;
        process.exited().await
    };
    let deadline =
        mozaic_reactor::sleep(u32::try_from(PROBE_LIMIT.as_millis()).unwrap_or(u32::MAX));
    pin_mut!(finished, deadline);
    match future::select(finished, deadline).await {
        Either::Left((Some(0), _)) => Ok(true),
        Either::Left((Some(NOT_FOUND), _)) => Ok(false),
        Either::Left((code, _)) => Err(format!("security answered {code:?}")),
        Either::Right(_) => {
            process.kill();
            Err(format!(
                "security didn't answer within {} seconds",
                PROBE_LIMIT.as_secs()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn plain() -> Provider {
        Provider {
            provider: "claude".into(),
            name: "Claude".into(),
            program: "/opt/homebrew/bin/node".into(),
            args: vec!["/cache/adapters/0.115.1/entry.js".into()],
            env: vec![Variable {
                name: "CLAUDE_CODE_EXECUTABLE".into(),
                value: "/Users/me/.local/bin/claude".into(),
            }],
            agent_version: "2.1.339".into(),
            adapter_version: Some("0.115.1".into()),
            adapter: Some(mozaic_agent::Adapter {
                npm: "@agentclientprotocol/claude-agent-acp".into(),
                version: "0.115.1".into(),
                entry: "node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js".into(),
            }),
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        }
    }

    #[test]
    fn the_keyed_offer_names_only_the_keychain_item_and_the_variable() {
        let keyed = keyed(&plain());
        assert_eq!(
            (keyed.provider.as_str(), keyed.name.as_str()),
            (KEYED, NAME)
        );
        assert_eq!(keyed.program, "/bin/sh");
        assert_eq!(
            keyed.args,
            [
                "-c",
                WRAPPER,
                "sh",
                "mozaic.anthropic",
                "anthropic",
                "ANTHROPIC_API_KEY",
                "/opt/homebrew/bin/node",
                "/cache/adapters/0.115.1/entry.js"
            ]
        );
        assert_eq!(
            keyed.env,
            [
                Variable {
                    name: "CLAUDE_CODE_EXECUTABLE".into(),
                    value: "/Users/me/.local/bin/claude".into(),
                },
                Variable {
                    name: "CLAUDE_CODE_SUBPROCESS_ENV_SCRUB".into(),
                    value: "1".into(),
                }
            ]
        );
        assert_eq!(keyed.adapter, None);
        assert_eq!(keyed.adapter_version.as_deref(), Some("0.115.1"));
    }

    #[test]
    fn the_keychain_is_checked_when_a_terminal_wants_it_or_once_a_minute() {
        let at = Instant::now();
        let mut keyed = Keyed::default();
        assert!(keyed.due(at));
        assert!(!keyed.due(at + Duration::from_secs(5)));
        keyed.wanted = Some("want".into());
        assert!(keyed.due(at + Duration::from_secs(6)));
        keyed.wanted = None;
        assert!(!keyed.due(at + Duration::from_secs(30)));
        assert!(keyed.due(at + Duration::from_secs(70)));
    }

    fn wrapped(fake: &std::path::Path, program: &[&str]) -> std::process::Output {
        assert_eq!(WRAPPER.matches(SECURITY).count(), 1);
        let script = WRAPPER.replace(SECURITY, &fake.display().to_string());
        std::process::Command::new("/bin/sh")
            .args(["-c", &script, "sh", SERVICE, KEY_NAME, VARIABLE])
            .args(program)
            .env_remove(VARIABLE)
            .output()
            .unwrap()
    }

    #[test]
    fn the_wrapper_exits_78_without_a_key_and_runs_the_adapter_with_one() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("security");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\n[ \"$1 $3 $5 $6\" = 'find-generic-password {SERVICE} api-key -w' ] || exit 2\n[ -f '{}' ] || {{ echo 'The specified item could not be found in the keychain.' >&2; exit 44; }}\ncat '{}'\n",
                dir.path().join("key").display(),
                dir.path().join("key").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let shows = [
            "/bin/sh",
            "-c",
            "printf '%s|%s' \"$ANTHROPIC_API_KEY\" \"${k-unset}\"",
        ];

        let missing = wrapped(&fake, &shows);
        assert_eq!(missing.status.code(), Some(78));
        assert_eq!(
            String::from_utf8_lossy(&missing.stderr).lines().last(),
            Some("no API key: run mozaic key set anthropic")
        );
        assert!(missing.stdout.is_empty());

        std::fs::write(dir.path().join("key"), "mozaic-test-not-a-key\n").unwrap();
        let present = wrapped(&fake, &shows);
        assert_eq!(present.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&present.stdout),
            "mozaic-test-not-a-key|unset"
        );
    }
}
