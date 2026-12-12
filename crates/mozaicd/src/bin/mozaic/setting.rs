use anyhow::{Context, bail};
use serde_json::{Value, json};

use crate::daemon::{Daemon, socket};
use crate::mcp::settings;

const USAGE: &str = "usage: mozaic setting | mozaic setting <extension> <key> | mozaic setting <extension> <key> <value>";

#[derive(Debug, PartialEq)]
enum Asked {
    List,
    Read {
        extension: String,
        key: Vec<String>,
    },
    Save {
        extension: String,
        key: Vec<String>,
        value: Value,
    },
}

fn key_of(text: &str) -> Vec<String> {
    text.split('.').map(str::to_owned).collect()
}

fn value_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
}

fn asked(args: &[String]) -> Option<Asked> {
    match args {
        [] => Some(Asked::List),
        [extension, key] => Some(Asked::Read {
            extension: extension.clone(),
            key: key_of(key),
        }),
        [extension, key, value] => Some(Asked::Save {
            extension: extension.clone(),
            key: key_of(key),
            value: value_of(value),
        }),
        _ => None,
    }
}

fn flattened(listed: &Value) -> Vec<Value> {
    listed
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|extension| {
            extension["settings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|setting| {
                    json!({
                        "extension": extension["extension"],
                        "key": setting["key"],
                        "value": setting["value"],
                        "takes": setting["takes"],
                    })
                })
        })
        .collect()
}

fn found<'a>(flat: &'a [Value], extension: &str, key: &[String]) -> Option<&'a Value> {
    flat.iter().find(|setting| {
        let pkg = setting["extension"].as_str().unwrap_or_default();
        let named = pkg == extension || pkg.rsplit(':').next() == Some(extension);
        let same_key = setting["key"].as_array().is_some_and(|parts| {
            parts
                .iter()
                .map(|part| part.as_str().unwrap_or_default())
                .eq(key.iter().map(String::as_str))
        });
        named && same_key
    })
}

pub async fn run(args: &[String]) -> Result<std::process::ExitCode, String> {
    let Some(asked) = asked(args) else {
        return Err(USAGE.to_owned());
    };
    run_asked(asked)
        .await
        .map_err(|error| format!("{error:#}"))?;
    Ok(std::process::ExitCode::SUCCESS)
}

async fn run_asked(asked: Asked) -> anyhow::Result<()> {
    let mut daemon = Daemon::connect(&socket()?).await?;
    match asked {
        Asked::List => {
            let flat = flattened(&settings::listed(&mut daemon).await?);
            println!("{}", serde_json::to_string(&flat)?);
        }
        Asked::Read { extension, key } => {
            let flat = flattened(&settings::listed(&mut daemon).await?);
            let setting = found(&flat, &extension, &key)
                .with_context(|| format!("{extension} has no setting {}", key.join(".")))?;
            println!("{}", setting["value"]);
        }
        Asked::Save {
            extension,
            key,
            value,
        } => {
            let flat = flattened(&settings::listed(&mut daemon).await?);
            let Some(setting) = found(&flat, &extension, &key) else {
                bail!("{extension} has no setting {}", key.join("."));
            };
            let pkg = setting["extension"]
                .as_str()
                .context("a setting with no extension")?
                .to_owned();
            daemon.save_setting(&pkg, &key, &value).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    #[test]
    fn the_arguments_say_whether_to_list_read_or_save_and_values_are_json_when_they_parse() {
        assert_eq!(asked(&args(&[])), Some(Asked::List));
        assert_eq!(
            asked(&args(&["agent", "block-output.max-age"])),
            Some(Asked::Read {
                extension: "agent".into(),
                key: vec!["block-output".into(), "max-age".into()],
            })
        );
        let save = |value: &str| asked(&args(&["agent", "quiet-reads", value]));
        let value = |save: Option<Asked>| match save {
            Some(Asked::Save { value, .. }) => value,
            other => panic!("{other:?}"),
        };
        assert_eq!(value(save("true")), json!(true));
        assert_eq!(value(save("12")), json!(12));
        assert_eq!(value(save("\"12h\"")), json!("12h"));
        assert_eq!(value(save("12h")), json!("12h"));
        assert_eq!(asked(&args(&["a", "b", "c", "d"])), None);
    }

    #[test]
    fn the_listing_is_one_entry_per_setting_found_by_package_or_name_and_key() {
        let listed = json!([
            {"extension": "mozaic:agent", "settings": [{"key": ["quiet-reads"], "value": false, "takes": {"type": "boolean"}}], "presets": []},
            {"extension": "mozaic:terminal", "settings": [{"key": ["block-output", "max-age"], "value": "12h", "takes": {}}], "presets": []},
        ]);
        let flat = flattened(&listed);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0]["extension"], "mozaic:agent");
        let key = |parts: &[&str]| {
            parts
                .iter()
                .map(|part| (*part).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found(&flat, "agent", &key(&["quiet-reads"])).unwrap()["value"],
            false
        );
        assert_eq!(
            found(&flat, "mozaic:terminal", &key(&["block-output", "max-age"])).unwrap()["value"],
            "12h"
        );
        assert!(found(&flat, "agent", &key(&["nope"])).is_none());
        assert!(found(&flat, "git", &key(&["quiet-reads"])).is_none());
    }
}
