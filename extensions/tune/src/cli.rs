use mozaic_reactor::Command;
use serde_json::Value;

use crate::checks::Leaf;

const FORWARDED: [&str; 6] = [
    "MOZAIC_SOCKET",
    "MOZAIC_CONFIG_DIR",
    "MOZAIC_CACHE_DIR",
    "MOZAIC_SDK",
    "MOZAIC_BIN",
    "HOME",
];

pub fn command(args: &[&str]) -> Result<Command, String> {
    let bin = std::env::var("MOZAIC_BIN")
        .map_err(|_| "Mozaic didn't say where its command line is".to_owned())?;
    let mozaic = format!("{bin}/mozaic");
    let script = ["-c", "\"$0\" \"$@\" 2>&1", &mozaic];
    let mut command = Command::new("/bin/sh", &[&script[..], args].concat(), "/");
    command.env = FORWARDED
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
        .collect();
    Ok(command)
}

pub fn leaves(listing: &str) -> Vec<Leaf> {
    let Ok(Value::Array(settings)) = serde_json::from_str::<Value>(listing.trim()) else {
        return Vec::new();
    };
    settings
        .iter()
        .filter_map(|setting| {
            let key = setting["key"]
                .as_array()?
                .iter()
                .map(|part| part.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            Some(Leaf {
                extension: setting["extension"].as_str()?.to_owned(),
                key,
                value: setting["value"].to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_listing_becomes_one_leaf_per_setting_with_its_value_as_json() {
        let listing = r#"[{"extension":"mozaic:agent","key":["quiet-reads"],"value":false,"takes":{}},
            {"extension":"mozaic:terminal","key":["block-output","max-age"],"value":"12h","takes":{}},
            {"key":["broken"]}]"#;
        let found = leaves(listing);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].value, "false");
        assert_eq!(found[1].key, ["block-output", "max-age"]);
        assert_eq!(found[1].value, "\"12h\"");
        assert!(leaves("not json").is_empty());
    }
}
