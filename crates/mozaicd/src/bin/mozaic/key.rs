use std::process::{Command, ExitCode, Stdio};

const SECURITY: &str = "/usr/bin/security";
const ACCOUNT: &str = "api-key";
const PROVIDERS: [&str; 2] = ["anthropic", "openai"];
const NOT_FOUND: i32 = 44;
const USAGE: &str = "usage: mozaic key set <anthropic|openai> | mozaic key remove <anthropic|openai> | mozaic key list";

pub fn run(args: &[String]) -> Result<ExitCode, String> {
    match args {
        [verb, provider] if verb == "set" => set(provider),
        [verb, provider] if verb == "remove" => remove(provider),
        [verb] if verb == "list" => list(),
        _ => Err(USAGE.to_owned()),
    }
}

fn service(provider: &str) -> Result<String, String> {
    if PROVIDERS.contains(&provider) {
        Ok(format!("mozaic.{provider}"))
    } else {
        Err(format!(
            "no provider named {provider}: use anthropic or openai"
        ))
    }
}

fn setting(service: &str) -> Vec<String> {
    words(&[
        "add-generic-password",
        "-U",
        "-s",
        service,
        "-a",
        ACCOUNT,
        "-w",
    ])
}

fn removing(service: &str) -> Vec<String> {
    words(&["delete-generic-password", "-s", service, "-a", ACCOUNT])
}

fn finding(service: &str) -> Vec<String> {
    words(&["find-generic-password", "-s", service, "-a", ACCOUNT])
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn security(args: &[String], quiet: bool) -> Result<Option<i32>, String> {
    let mut command = Command::new(SECURITY);
    command.args(args);
    if quiet {
        command.stdout(Stdio::null()).stderr(Stdio::null());
    }
    command
        .status()
        .map(|status| status.code())
        .map_err(|error| format!("running {SECURITY}: {error}"))
}

fn set(provider: &str) -> Result<ExitCode, String> {
    let service = service(provider)?;
    println!(
        "Paste your {provider} API key when asked; it isn't shown and is kept only in your Keychain."
    );
    match security(&setting(&service), false)? {
        Some(0) => {
            println!("Stored your {provider} API key in the Keychain as {service}.");
            Ok(ExitCode::SUCCESS)
        }
        code => Err(format!("security didn't store the key ({code:?})")),
    }
}

fn remove(provider: &str) -> Result<ExitCode, String> {
    let service = service(provider)?;
    match security(&removing(&service), true)? {
        Some(0) => {
            println!("Removed your {provider} API key from the Keychain.");
            Ok(ExitCode::SUCCESS)
        }
        Some(NOT_FOUND) => {
            println!("No {provider} API key is stored.");
            Ok(ExitCode::SUCCESS)
        }
        code => Err(format!("security didn't remove the key ({code:?})")),
    }
}

fn list() -> Result<ExitCode, String> {
    let mut none = true;
    for provider in PROVIDERS {
        if security(&finding(&service(provider)?), true)? == Some(0) {
            println!("{provider}");
            none = false;
        }
    }
    if none {
        println!(
            "No API keys are stored. Store one with mozaic key set anthropic or mozaic key set openai."
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_a_key_lets_security_ask_for_it_with_w_last_and_no_value() {
        let args = setting(&service("anthropic").unwrap());
        assert_eq!(
            args,
            [
                "add-generic-password",
                "-U",
                "-s",
                "mozaic.anthropic",
                "-a",
                "api-key",
                "-w"
            ]
        );
    }

    #[test]
    fn removing_and_listing_name_only_the_service_and_account() {
        assert_eq!(
            removing(&service("openai").unwrap()),
            [
                "delete-generic-password",
                "-s",
                "mozaic.openai",
                "-a",
                "api-key"
            ]
        );
        let found = finding(&service("openai").unwrap());
        assert_eq!(
            found,
            [
                "find-generic-password",
                "-s",
                "mozaic.openai",
                "-a",
                "api-key"
            ]
        );
        assert!(!found.iter().any(|arg| arg == "-w" || arg == "-g"));
    }

    #[test]
    fn only_anthropic_and_openai_have_keys() {
        assert!(service("anthropic").is_ok());
        assert!(service("openai").is_ok());
        assert!(service("gemini").is_err());
        assert!(service("mozaic.openai").is_err());
    }
}
