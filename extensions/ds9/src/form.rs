use mozaic_ui::{Action, Block, ChoiceOption, Form as FormBlock, FormField, FormInput, Row, Tone};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::making::ADAPTER_HOSTS;
use crate::mozaic_ds9::{MakeFailure, Network, NewSandboxOpened, NewSandboxRefused, PACKAGE, Side};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    pub opened: Option<NewSandboxOpened>,
    pub refused: Option<NewSandboxRefused>,
    pub confirmed: Option<String>,
    pub made: bool,
    pub failed: Option<String>,
}

impl Form {
    pub fn made(&mut self, name: &str) {
        if self.confirmed.as_deref() == Some(name) {
            self.made = true;
        }
    }

    pub fn failed(&mut self, failure: &MakeFailure) {
        if self.confirmed.as_deref() == Some(failure.name.as_str()) {
            self.failed = Some(failure.reason.clone());
        }
    }
}

fn row(tone: Tone, label: String, detail: Option<String>) -> Block {
    Block::Row(Row {
        tone: Some(tone),
        label,
        detail,
        panel: None,
        at: None,
    })
}

fn option(value: &str, label: String) -> ChoiceOption {
    ChoiceOption {
        value: value.to_owned(),
        label,
    }
}

fn choice(name: &str, label: &str, options: Vec<ChoiceOption>, value: &str) -> FormField {
    FormField {
        name: name.to_owned(),
        label: label.to_owned(),
        input: FormInput::Choice { value: options },
        value: value.to_owned(),
        segmented: Some(true),
    }
}

pub fn files_line(opened: &NewSandboxOpened) -> Block {
    match &opened.repo {
        Some(repo) => {
            let (name, branch) = repo.split_once('@').unwrap_or((repo, ""));
            row(
                Tone::Info,
                format!("Clones {name} at {branch} from GitHub"),
                Some("Nothing in the folder is uploaded from this Mac.".to_owned()),
            )
        }
        None => row(
            Tone::Warn,
            format!(
                "Uploads everything in {}, including files git ignores",
                opened.folder
            ),
            (!opened.env_files.is_empty())
                .then(|| format!("That includes {}.", opened.env_files.join(", "))),
        ),
    }
}

fn side_value(side: Side) -> &'static str {
    match side {
        Side::Laptop => "laptop",
        Side::Cloud => "cloud",
    }
}

fn network_value(network: Network) -> &'static str {
    match network {
        Network::Open => "open",
        Network::Restricted => "restricted",
    }
}

fn fields(opened: &NewSandboxOpened) -> Vec<FormField> {
    let name = FormField {
        name: "name".to_owned(),
        label: "Name".to_owned(),
        input: FormInput::Line {
            value: "ds9-…".to_owned(),
        },
        value: opened.name.clone(),
        segmented: None,
    };
    let side = choice(
        "side",
        "Where",
        vec![
            option("laptop", "On this Mac".to_owned()),
            option(
                "cloud",
                format!("In the cloud, stops after {}", opened.cloud_ttl),
            ),
        ],
        side_value(opened.side),
    );
    let mut networks = Vec::new();
    if !opened.network_fixed {
        networks.push(option("open", "Open".to_owned()));
    }
    networks.push(option("restricted", "Restricted".to_owned()));
    let network = choice(
        "network",
        "Network",
        networks,
        network_value(opened.network),
    );
    vec![name, side, network]
}

fn network_line(opened: &NewSandboxOpened) -> Block {
    let hosts = ADAPTER_HOSTS.join(" and ");
    let said = if opened.network_fixed {
        format!(
            "Its .ds9/sandbox.json restricts its network. Restricted reaches only the hosts it lists, plus {hosts} for Claude's adapter."
        )
    } else {
        format!(
            "Restricted reaches only the hosts the folder's .ds9/sandbox.json lists, plus {hosts} for Claude's adapter."
        )
    };
    Block::Text { value: said }
}

fn make_button(opened: &NewSandboxOpened) -> Action {
    Action {
        label: "Make sandbox".to_owned(),
        request: format!("{PACKAGE}/make-from-form"),
        payload: json!({
            "folder": opened.folder,
            "repo": opened.repo,
            "asked": opened.asked,
        })
        .to_string(),
        strm: None,
        confirm: None,
    }
}

pub fn blocks(form: &Form) -> Vec<Block> {
    if let Some(name) = &form.confirmed {
        let (tone, label, detail) = match (&form.failed, form.made) {
            (Some(reason), _) => (Tone::Bad, format!("Couldn't make {name}"), reason.clone()),
            (None, true) => (
                Tone::Ok,
                format!("Made {name}"),
                "It's in Sandboxes, ready for Claude. You can close this.".to_owned(),
            ),
            (None, false) => (
                Tone::Info,
                format!("Making {name}"),
                "Sandboxes shows how it goes, and you can close this.".to_owned(),
            ),
        };
        return vec![row(tone, label, Some(detail))];
    }
    if let Some(refused) = &form.refused {
        return vec![row(
            Tone::Bad,
            if refused.folder.is_empty() {
                "No folder to make a sandbox from".to_owned()
            } else {
                format!("Can't make a sandbox from {}", refused.folder)
            },
            Some(refused.reason.clone()),
        )];
    }
    let Some(opened) = &form.opened else {
        return vec![Block::Text {
            value: "Looking at the folder…".to_owned(),
        }];
    };
    vec![
        files_line(opened),
        Block::Form(FormBlock {
            fields: fields(opened),
            buttons: vec![make_button(opened)],
            off: None,
            preview: None,
        }),
        network_line(opened),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(repo: Option<&str>, env_files: &[&str]) -> NewSandboxOpened {
        NewSandboxOpened {
            folder: "/Users/someone/api".into(),
            name: "ds9-api-k3x9q".into(),
            side: Side::Laptop,
            network: Network::Open,
            network_fixed: false,
            repo: repo.map(str::to_owned),
            env_files: env_files.iter().map(|file| (*file).to_owned()).collect(),
            asked: None,
            cloud_ttl: "8h".into(),
        }
    }

    fn text(block: &Block) -> String {
        serde_json::to_string(block).unwrap()
    }

    #[test]
    fn an_upload_says_it_carries_every_file_and_names_the_env_files_before_the_button() {
        let blocks = blocks(&Form {
            opened: Some(opened(None, &[".env", ".env.local"])),
            ..Form::default()
        });
        let Block::Row(said) = &blocks[0] else {
            panic!("{}", text(&blocks[0]))
        };
        assert_eq!(
            said.label,
            "Uploads everything in /Users/someone/api, including files git ignores"
        );
        assert_eq!(
            said.detail.as_deref(),
            Some("That includes .env, .env.local.")
        );
        let Block::Form(form) = &blocks[1] else {
            panic!("{}", text(&blocks[1]))
        };
        assert_eq!(form.buttons[0].request, "mozaic:ds9/make-from-form");
        assert_eq!(
            form.buttons[0].payload,
            r#"{"asked":null,"folder":"/Users/someone/api","repo":null}"#
        );
        let names: Vec<&str> = form
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        assert_eq!(names, ["name", "side", "network"]);
        assert!(text(&blocks[1]).contains("In the cloud, stops after 8h"));
    }

    #[test]
    fn the_form_says_making_then_made_or_why_it_could_not_with_the_sandboxs_name() {
        let mut form = Form {
            opened: Some(opened(None, &[])),
            confirmed: Some("ds9-api-k3x9q".into()),
            ..Form::default()
        };
        let label = |form: &Form| match &blocks(form)[0] {
            Block::Row(row) => row.label.clone(),
            other => panic!("{}", text(other)),
        };
        assert_eq!(label(&form), "Making ds9-api-k3x9q");
        form.made("ds9-other-a1b2c");
        assert_eq!(label(&form), "Making ds9-api-k3x9q");
        form.made("ds9-api-k3x9q");
        assert_eq!(label(&form), "Made ds9-api-k3x9q");
        form.made = false;
        form.failed(&MakeFailure {
            name: "ds9-api-k3x9q".into(),
            reason: "no room".into(),
        });
        assert_eq!(label(&form), "Couldn't make ds9-api-k3x9q");
    }

    #[test]
    fn a_clone_says_nothing_is_uploaded_and_a_restricted_project_offers_only_restricted() {
        let mut fixed = opened(Some("octocat/api@main"), &[".env"]);
        fixed.network_fixed = true;
        fixed.network = Network::Restricted;
        let blocks = blocks(&Form {
            opened: Some(fixed),
            ..Form::default()
        });
        assert!(text(&blocks[0]).contains("Clones octocat/api at main from GitHub"));
        assert!(!text(&blocks[0]).contains(".env"));
        let Block::Form(form) = &blocks[1] else {
            panic!()
        };
        let FormInput::Choice { value: networks } = &form.fields[2].input else {
            panic!()
        };
        assert_eq!(networks.len(), 1);
        assert_eq!(networks[0].value, "restricted");
    }
}
