use std::time::{Duration, Instant};

use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_agent::{Provider, Variable};
use mozaic_reactor::{Command, Process};

pub const KEYED: &str = "codex-key";
pub const NAME: &str = "Codex (API key)";
pub const NO_KEY: &str = "API key: run mozaic key set openai in a terminal";
pub const WRAPPER: &str = r#"k=$(/usr/bin/security find-generic-password -s "$1" -a api-key -w) || { echo "no API key: run mozaic key set $2" >&2; exit 78; }; export "$3=$k"; unset k; shift 3; exec "$@""#;
pub const HOME: &str = "keyed-home";
const CODEX_JS: &str = "node_modules/@openai/codex/bin/codex.js";
const OVERRIDES: [&str; 2] = [
    r#"shell_environment_policy.exclude=["CODEX_API_KEY","OPENAI_API_KEY"]"#,
    r#"cli_auth_credentials_store="ephemeral""#,
];
const SECURITY: &str = "/usr/bin/security";
const SERVICE: &str = "mozaic.openai";
const KEY_NAME: &str = "openai";
const VARIABLE: &str = "CODEX_API_KEY";
const MISSING_EXIT: &str = "exit code 78";
const NOT_FOUND: i32 = 44;
const PROBE_LIMIT: Duration = Duration::from_secs(10);
const RECHECK_AFTER: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Recheck {
    checked: Option<Instant>,
}

impl Recheck {
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .checked
            .is_none_or(|at| now.duration_since(at) >= RECHECK_AFTER);
        if due {
            self.checked = Some(now);
        }
        due
    }
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

pub fn codex_wrapper(node: &str, adapter_dir: &str) -> String {
    let overrides: Vec<String> = OVERRIDES
        .iter()
        .map(|setting| format!("-c {}", quoted(setting)))
        .collect();
    format!(
        "#!/bin/sh\nexec {} {} {} \"$@\"\n",
        quoted(node),
        quoted(&format!("{adapter_dir}/{CODEX_JS}")),
        overrides.join(" ")
    )
}

pub fn home_script(home: &str) -> String {
    format!(
        "umask 077\nchmod 700 {home} {home}/codex\nfrom=\"${{CODEX_HOME:-$HOME/.codex}}/config.toml\"\nif [ ! -f {home}/config.toml ] && [ -f \"$from\" ]; then cp \"$from\" {home}/config.toml; fi\n",
        home = quoted(home)
    )
}

pub fn keyed(plain: &Provider, home: &str) -> Provider {
    let mut args: Vec<String> = ["-c", WRAPPER, "sh", SERVICE, KEY_NAME, VARIABLE]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    args.push(plain.program.clone());
    args.extend(plain.args.iter().cloned());
    let mut env = plain.env.clone();
    env.extend([
        Variable {
            name: "DEFAULT_AUTH_REQUEST".into(),
            value: r#"{"methodId":"api-key"}"#.into(),
        },
        Variable {
            name: "CODEX_HOME".into(),
            value: home.into(),
        },
        Variable {
            name: "CODEX_PATH".into(),
            value: format!("{home}/codex"),
        },
    ]);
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
            provider: "codex".into(),
            name: "Codex".into(),
            program: "/opt/homebrew/bin/node".into(),
            args: vec!["/cache/adapters/2.13.0/entry.js".into()],
            env: vec![Variable {
                name: "NO_BROWSER".into(),
                value: "1".into(),
            }],
            agent_version: "0.172.0".into(),
            adapter_version: Some("2.13.0".into()),
            adapter: Some(mozaic_agent::Adapter {
                npm: "@agentclientprotocol/codex-acp".into(),
                version: "2.13.0".into(),
                entry: "node_modules/@agentclientprotocol/codex-acp/dist/index.js".into(),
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
    fn the_keyed_offer_names_only_the_keychain_item_the_variable_and_its_own_home() {
        let keyed = keyed(&plain(), "/cache/keyed-home");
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
                "mozaic.openai",
                "openai",
                "CODEX_API_KEY",
                "/opt/homebrew/bin/node",
                "/cache/adapters/2.13.0/entry.js"
            ]
        );
        let env: Vec<(&str, &str)> = keyed
            .env
            .iter()
            .map(|variable| (variable.name.as_str(), variable.value.as_str()))
            .collect();
        assert_eq!(
            env,
            [
                ("NO_BROWSER", "1"),
                ("DEFAULT_AUTH_REQUEST", r#"{"methodId":"api-key"}"#),
                ("CODEX_HOME", "/cache/keyed-home"),
                ("CODEX_PATH", "/cache/keyed-home/codex"),
            ]
        );
        assert_eq!(keyed.adapter, None);
    }

    #[test]
    fn codex_in_the_keyed_home_keeps_the_key_from_its_shell_and_off_disk() {
        assert_eq!(
            codex_wrapper("/opt/homebrew/bin/node", "/cache/adapters/2.13.0"),
            "#!/bin/sh\nexec '/opt/homebrew/bin/node' '/cache/adapters/2.13.0/node_modules/@openai/codex/bin/codex.js' -c 'shell_environment_policy.exclude=[\"CODEX_API_KEY\",\"OPENAI_API_KEY\"]' -c 'cli_auth_credentials_store=\"ephemeral\"' \"$@\"\n"
        );
    }

    #[test]
    fn the_keyed_home_copies_your_codex_config_once_readable_only_by_you() {
        let dir = tempfile::tempdir().unwrap();
        let yours = dir.path().join("yours");
        std::fs::create_dir_all(&yours).unwrap();
        std::fs::write(yours.join("config.toml"), "model = \"gpt-test\"\n").unwrap();
        let home = dir.path().join("keyed-home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("codex"), "#!/bin/sh\n").unwrap();
        let run = || {
            std::process::Command::new("/bin/sh")
                .args(["-c", &home_script(&home.display().to_string())])
                .env("CODEX_HOME", &yours)
                .status()
                .unwrap()
        };
        assert!(run().success());
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&home), 0o700);
        assert_eq!(mode(&home.join("codex")), 0o700);
        assert_eq!(mode(&home.join("config.toml")), 0o600);
        std::fs::write(yours.join("config.toml"), "model = \"changed\"\n").unwrap();
        assert!(run().success());
        assert_eq!(
            std::fs::read_to_string(home.join("config.toml")).unwrap(),
            "model = \"gpt-test\"\n"
        );
        assert!(!home.join("auth.json").exists());
    }

    #[test]
    fn the_wrapper_exits_78_without_a_key_and_runs_the_adapter_with_one() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("security");
        let key = dir.path().join("key");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\n[ \"$1 $3 $5 $6\" = 'find-generic-password {SERVICE} api-key -w' ] || exit 2\n[ -f '{key}' ] || {{ echo 'The specified item could not be found in the keychain.' >&2; exit 44; }}\ncat '{key}'\n",
                key = key.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(WRAPPER.matches(SECURITY).count(), 1);
        let script = WRAPPER.replace(SECURITY, &fake.display().to_string());
        let wrapped = || {
            std::process::Command::new("/bin/sh")
                .args(["-c", &script, "sh", SERVICE, KEY_NAME, VARIABLE])
                .args([
                    "/bin/sh",
                    "-c",
                    "printf '%s|%s' \"$CODEX_API_KEY\" \"${k-unset}\"",
                ])
                .env_remove(VARIABLE)
                .output()
                .unwrap()
        };

        let missing = wrapped();
        assert_eq!(missing.status.code(), Some(78));
        assert_eq!(
            String::from_utf8_lossy(&missing.stderr).lines().last(),
            Some("no API key: run mozaic key set openai")
        );
        assert!(missing.stdout.is_empty());

        std::fs::write(&key, "mozaic-test-not-a-key\n").unwrap();
        let present = wrapped();
        assert_eq!(present.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&present.stdout),
            "mozaic-test-not-a-key|unset"
        );
    }
}
