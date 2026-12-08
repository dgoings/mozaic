use mozaic_agent::{Provider, ProviderReady, SessionMeta};

use crate::boxes::{provider_id, side_name};
use crate::link;
use crate::mozaic_ds9::{Sandbox, Settings};

pub const PROGRAM: &str = "node";
pub const FOLDER: &str = "/home/agent/workspace";
pub const ADAPTER: &str = "claude-agent-acp";

pub struct Folders<'a> {
    pub cache: &'a str,
    pub data: &'a str,
}

pub fn name(sandbox: &str) -> String {
    format!("Claude in {sandbox}")
}

pub fn place(sandbox: &Sandbox) -> String {
    format!("sandbox {} · {}", sandbox.name, side_name(sandbox.side))
}

pub fn args(sandbox: &str, folders: &Folders, settings: &Settings) -> Vec<String> {
    let acts = if settings.offer_acts { "1" } else { "0" };
    [
        link::carrier(folders.cache).as_str(),
        "--box",
        sandbox,
        "--state",
        folders.data,
        "--logs",
        &format!("{}/logs", folders.cache),
        "--sbx",
        &settings.sbx_command,
        "--ds9",
        &settings.ds9_command,
        "--idle",
        &settings.holder_idle_minutes.to_string(),
        "--reads",
        &settings.reads_without_asking.join(","),
        "--acts",
        acts,
        "--runtime",
        "--",
        ADAPTER,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

pub fn ready(sandbox: &Sandbox, folders: &Folders, settings: &Settings) -> ProviderReady {
    let keys = |path: &[&str]| path.iter().map(|key| (*key).to_owned()).collect();
    ProviderReady {
        provider: Provider {
            provider: provider_id(&sandbox.name),
            name: name(&sandbox.name),
            program: PROGRAM.to_owned(),
            args: args(&sandbox.name, folders, settings),
            env: Vec::new(),
            agent_version: format!("in {}", sandbox.name),
            adapter_version: None,
            adapter: None,
            meta: Some(SessionMeta {
                allowed_tools: keys(&["claudeCode", "options", "allowedTools"]),
                tool_response: keys(&["claudeCode", "toolResponse"]),
            }),
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: Some(FOLDER.to_owned()),
            place: Some(place(sandbox)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_ds9::Side;

    const CACHE: &str = "/cache/ds9";
    const DATA: &str = "/data/ds9";

    fn sandbox(side: Side) -> Sandbox {
        Sandbox {
            name: "ds9-api-k3x9q".into(),
            side,
            state: "running".into(),
            network: Some("open".into()),
            agent: "claude".into(),
            stops_at: None,
            stops_soon: false,
        }
    }

    fn folders() -> Folders<'static> {
        Folders {
            cache: CACHE,
            data: DATA,
        }
    }

    #[test]
    fn a_laptop_sandbox_is_offered_as_claude_through_the_carrier_working_in_its_workspace() {
        let settings = Settings::defaults();
        let ready = ready(&sandbox(Side::Laptop), &folders(), &settings).provider;
        assert_eq!(ready.provider, "ds9/ds9-api-k3x9q");
        assert_eq!(ready.name, "Claude in ds9-api-k3x9q");
        assert_eq!(ready.program, "node");
        let carrier = format!("{CACHE}/link/{}/carrier.mjs", link::hash());
        assert_eq!(
            ready.args,
            [
                carrier.as_str(),
                "--box",
                "ds9-api-k3x9q",
                "--state",
                DATA,
                "--logs",
                "/cache/ds9/logs",
                "--sbx",
                "sbx",
                "--ds9",
                "ds9",
                "--idle",
                "30",
                "--reads",
                "catalog_installed,catalog_about",
                "--acts",
                "0",
                "--runtime",
                "--",
                "claude-agent-acp",
            ]
        );
        assert!(ready.env.is_empty());
        assert_eq!(ready.agent_version, "in ds9-api-k3x9q");
        assert_eq!(ready.folder.as_deref(), Some("/home/agent/workspace"));
        assert_eq!(
            ready.place.as_deref(),
            Some("sandbox ds9-api-k3x9q · laptop")
        );
        assert!(!ready.fallback);
    }

    #[test]
    fn a_cloud_sandbox_says_so_and_carries_the_settings_it_was_given() {
        let settings = Settings {
            ds9_command: "/fakes/ds9".into(),
            sbx_command: "/fakes/sbx".into(),
            holder_idle_minutes: 10,
            reads_without_asking: vec!["catalog_about".into(), "terminal_cwd".into()],
            offer_acts: true,
            ..Settings::defaults()
        };
        let ready = ready(&sandbox(Side::Cloud), &folders(), &settings).provider;
        assert_eq!(
            ready.place.as_deref(),
            Some("sandbox ds9-api-k3x9q · cloud")
        );
        let flag = |name: &str| {
            let at = ready.args.iter().position(|arg| arg == name).unwrap();
            ready.args[at + 1].clone()
        };
        assert_eq!(flag("--sbx"), "/fakes/sbx");
        assert_eq!(flag("--ds9"), "/fakes/ds9");
        assert_eq!(flag("--idle"), "10");
        assert_eq!(flag("--reads"), "catalog_about,terminal_cwd");
        assert_eq!(flag("--acts"), "1");
    }

    #[test]
    fn no_setting_with_a_secret_looking_name_exists_or_reaches_the_args() {
        let settings = serde_json::to_value(Settings::defaults()).unwrap();
        let names: Vec<&String> = settings.as_object().unwrap().keys().collect();
        let secret = ["token", "secret", "key", "password", "auth", "credential"];
        for name in &names {
            let lower = name.to_lowercase();
            assert!(
                !secret.iter().any(|word| lower.contains(word)),
                "{name} looks like it holds a secret"
            );
        }
        let ready = ready(&sandbox(Side::Laptop), &folders(), &Settings::defaults()).provider;
        let flags: Vec<&str> = ready
            .args
            .iter()
            .filter(|arg| arg.starts_with("--"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            flags,
            [
                "--box",
                "--state",
                "--logs",
                "--sbx",
                "--ds9",
                "--idle",
                "--reads",
                "--acts",
                "--runtime",
                "--"
            ]
        );
        assert!(ready.args.iter().all(|arg| !arg.contains('=')));
    }
}
