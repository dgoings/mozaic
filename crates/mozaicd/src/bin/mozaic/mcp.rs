use anyhow::Context;
use mozaic_window::{OfferedTool, ToolKind};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::daemon::{Daemon, socket};

mod commands;
mod records;
pub(crate) mod settings;

const VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
const NEWEST: &str = "2025-06-18";
const INSTRUCTIONS: &str = "These tools see Mozaic's workspaces, panels, and terminals.";
const DONE: &str = "Done.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    All,
    Reads,
    Acts,
}

impl Part {
    pub fn named(args: &[String]) -> Option<Self> {
        match args {
            [] => Some(Self::All),
            [part] if part == "reads" => Some(Self::Reads),
            [part] if part == "acts" => Some(Self::Acts),
            _ => None,
        }
    }

    fn reads(self) -> bool {
        self.shows(true)
    }

    fn shows(self, reads: bool) -> bool {
        match self {
            Self::All => true,
            Self::Reads => reads,
            Self::Acts => !reads,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CoreTool {
    Settings,
    ChangeSetting,
    ApplyPreset,
    Commands,
    RunCommand,
}

impl CoreTool {
    const ALL: [Self; 5] = [
        Self::Settings,
        Self::ChangeSetting,
        Self::ApplyPreset,
        Self::Commands,
        Self::RunCommand,
    ];

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Settings => "mozaic_settings",
            Self::ChangeSetting => "mozaic_change_setting",
            Self::ApplyPreset => "mozaic_apply_preset",
            Self::Commands => "mozaic_commands",
            Self::RunCommand => "mozaic_run_command",
        }
    }

    fn reads(self) -> bool {
        matches!(self, Self::Settings | Self::Commands)
    }

    fn description(self) -> &'static str {
        match self {
            Self::Settings => {
                "Every extension's settings, and Mozaic's own: each setting's key, its value now, and what it takes, with the presets the extension offers. Change one with mozaic_change_setting, or apply a preset with mozaic_apply_preset."
            }
            Self::ChangeSetting => {
                "Changes one of an extension's settings, or Mozaic's own, as Settings does: `key` is the setting's key from mozaic_settings and `value` what it takes there. Leaving out `value` puts back its default."
            }
            Self::ApplyPreset => {
                "Applies one of an extension's presets, as Settings does, setting every value it names. `preset` is its id from mozaic_settings."
            }
            Self::Commands => {
                "The commands extensions add to ⌘P, by id: each one's label, the text it asks for, whether it lists choices, whether it goes to a terminal, and why it can't run from here when it can't. Run one with mozaic_run_command."
            }
            Self::RunCommand => {
                "Runs one of ⌘P's commands from mozaic_commands, as picking it there does. One that lists choices, run without `choice`, answers them; run it again with the `choice` you pick. `text` is what the command or its choice asks for."
            }
        }
    }

    fn schema(self) -> Value {
        let extension = json!({
            "type": "string",
            "description": "The extension, by its package, such as mozaic:terminal, or its name, such as terminal; mozaic for Mozaic's own settings.",
        });
        match self {
            Self::Settings => json!({"type": "object", "properties": {}, "required": []}),
            Self::ChangeSetting => json!({
                "type": "object",
                "properties": {
                    "extension": extension,
                    "key": {"type": "array", "items": {"type": "string"}, "description": "The setting's key from mozaic_settings."},
                    "value": {"description": "Its new value, as mozaic_settings says it takes."},
                },
                "required": ["extension", "key"],
            }),
            Self::ApplyPreset => json!({
                "type": "object",
                "properties": {
                    "extension": extension,
                    "preset": {"type": "string", "description": "The preset's id from mozaic_settings."},
                },
                "required": ["extension", "preset"],
            }),
            Self::Commands => json!({"type": "object", "properties": {}, "required": []}),
            Self::RunCommand => json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string", "description": "The command's id from mozaic_commands, such as terminal/repeat."},
                    "text": {"type": "string", "description": "What the command or its choice asks for."},
                    "choice": {"type": "string", "description": "The choice to pick, as the command listed it."},
                    "terminal": {"type": "string", "description": "For a command that goes to a terminal, the terminal's id from workspace_list_panels. Leave it out for the terminal you're running in."},
                },
                "required": ["command"],
            }),
        }
    }

    fn listed(self) -> Value {
        tool_listed(self.name(), self.description(), self.schema(), self.reads())
    }

    async fn run(self, arguments: &Value) -> anyhow::Result<String> {
        let mut daemon = Daemon::connect(&socket()?).await?;
        match self {
            Self::Settings => Ok(serde_json::to_string_pretty(
                &settings::listed(&mut daemon).await?,
            )?),
            Self::ChangeSetting => settings::change(&mut daemon, arguments)
                .await
                .map(|()| DONE.into()),
            Self::ApplyPreset => settings::apply(&mut daemon, arguments)
                .await
                .map(|()| DONE.into()),
            Self::Commands => Ok(serde_json::to_string_pretty(
                &commands::listed(&mut daemon).await?,
            )?),
            Self::RunCommand => commands::run(&mut daemon, arguments).await,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Reply {
    Nothing,
    Now(Value),
    List(Value),
    Call {
        id: Value,
        name: String,
        arguments: Value,
    },
    Resources(Value),
    Read {
        id: Value,
        uri: String,
    },
}

pub async fn serve(part: Part) -> anyhow::Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        let reply = match reply(part, &line) {
            Reply::Nothing => continue,
            Reply::Now(reply) => reply,
            Reply::List(id) => answered(id, &json!({"tools": listed(part).await})),
            Reply::Call {
                id,
                name,
                arguments,
            } => answered(id, &called(part, &name, &arguments).await),
            Reply::Resources(id) => answered(id, &json!({"resources": records::listed().await})),
            Reply::Read { id, uri } => match records::read(&uri).await {
                Ok(contents) => answered(id, &json!({"contents": contents})),
                Err(error) => failed(id, -32002, &format!("{error:#}")),
            },
        };
        stdout.write_all(format!("{reply}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}

fn reply(part: Part, line: &str) -> Reply {
    if line.trim().is_empty() {
        return Reply::Nothing;
    }
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Reply::Now(failed(Value::Null, -32700, "that isn't JSON"));
    };
    let (Some(id), Some(method)) = (message.get("id"), message["method"].as_str()) else {
        return Reply::Nothing;
    };
    let params = &message["params"];
    match method {
        "initialize" => Reply::Now(answered(id.clone(), &initialized(part, params))),
        "ping" => Reply::Now(answered(id.clone(), &json!({}))),
        "tools/list" => Reply::List(id.clone()),
        "tools/call" => match params["name"].as_str() {
            Some(name) => Reply::Call {
                id: id.clone(),
                name: name.to_owned(),
                arguments: params["arguments"].clone(),
            },
            None => Reply::Now(failed(id.clone(), -32602, "which tool?")),
        },
        "resources/list" if part.reads() => Reply::Resources(id.clone()),
        "resources/templates/list" if part.reads() => {
            Reply::Now(answered(id.clone(), &json!({"resourceTemplates": []})))
        }
        "resources/read" if part.reads() => match params["uri"].as_str() {
            Some(uri) => Reply::Read {
                id: id.clone(),
                uri: uri.to_owned(),
            },
            None => Reply::Now(failed(id.clone(), -32602, "which resource?")),
        },
        _ => Reply::Now(failed(id.clone(), -32601, "Mozaic has no such method")),
    }
}

fn answered(id: Value, result: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn failed(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn initialized(part: Part, params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or(NEWEST);
    let capabilities = if part.reads() {
        json!({"tools": {}, "resources": {}})
    } else {
        json!({"tools": {}})
    };
    json!({
        "protocolVersion": if VERSIONS.contains(&asked) { asked } else { NEWEST },
        "capabilities": capabilities,
        "serverInfo": {"name": "mozaic", "version": env!("CARGO_PKG_VERSION")},
        "instructions": std::env::var("MOZAIC_MCP_INSTRUCTIONS").unwrap_or_else(|_| INSTRUCTIONS.to_owned()),
    })
}

async fn offered() -> Vec<OfferedTool> {
    let Ok(socket) = socket() else {
        return Vec::new();
    };
    match Daemon::connect(&socket).await {
        Ok(mut daemon) => daemon.tools().await.unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn theirs(offered: Vec<OfferedTool>, part: Part) -> Vec<OfferedTool> {
    offered
        .into_iter()
        .filter(|tool| part.shows(tool.reads) && CoreTool::named(&tool.name).is_none())
        .collect()
}

fn ours(part: Part) -> impl Iterator<Item = CoreTool> {
    CoreTool::ALL
        .into_iter()
        .filter(move |tool| part.shows(tool.reads()))
}

async fn listed(part: Part) -> Vec<Value> {
    let theirs = theirs(offered().await, part);
    ours(part)
        .map(CoreTool::listed)
        .chain(theirs.iter().map(as_mcp))
        .collect()
}

fn tool_listed(name: &str, description: &str, schema: Value, reads: bool) -> Value {
    let mut listed = json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
    });
    if reads {
        listed["annotations"] = json!({"readOnlyHint": true});
    }
    listed
}

fn as_mcp(tool: &OfferedTool) -> Value {
    let mut schema: Value = serde_json::from_str(&tool.schema).unwrap_or_else(|_| json!({}));
    schema["type"] = "object".into();
    if tool.strm.is_none() {
        schema["properties"]["terminal"] = json!({
            "type": "string",
            "description": "What it's asked on: a terminal's or another panel's id from workspace_list_panels, or a workspace's from workspace_workspaces. Leave it out for the terminal you're running in.",
        });
    }
    tool_listed(&tool.name, &tool.description, schema, tool.reads)
}

async fn called(part: Part, name: &str, arguments: &Value) -> Value {
    let ran = match ours(part).find(|tool| tool.name() == name) {
        Some(tool) => tool.run(arguments).await,
        None => match theirs(offered().await, part)
            .into_iter()
            .find(|tool| tool.name == name)
        {
            Some(tool) => extension(&tool, arguments).await,
            None => Err(anyhow::anyhow!("Mozaic has no tool called {name}")),
        },
    };
    match ran {
        Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
        Err(error) => {
            json!({"content": [{"type": "text", "text": format!("{error:#}")}], "isError": true})
        }
    }
}

fn payload(tool: &OfferedTool, arguments: &Value) -> Value {
    let mut payload = match arguments {
        Value::Object(_) => arguments.clone(),
        _ => json!({}),
    };
    let schema: Value = serde_json::from_str(&tool.schema).unwrap_or_default();
    if let Some(fields) = payload.as_object_mut() {
        fields.remove("terminal");
        for key in schema["properties"]
            .as_object()
            .into_iter()
            .flat_map(|named| named.keys())
        {
            fields.entry(key.clone()).or_insert(Value::Null);
        }
    }
    payload
}

fn terminal(arguments: &Value) -> anyhow::Result<String> {
    arguments["terminal"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| std::env::var("MOZAIC_TERMINAL").ok())
        .context("say which terminal, by its id from workspace_list_panels")
}

fn as_text(answer: Value, reads: bool) -> anyhow::Result<String> {
    Ok(match answer {
        Value::Null if reads => "Nothing.".into(),
        Value::Null => DONE.into(),
        Value::String(text) => text,
        answer => serde_json::to_string_pretty(&answer)?,
    })
}

async fn extension(tool: &OfferedTool, arguments: &Value) -> anyhow::Result<String> {
    let stream = match &tool.strm {
        Some(stream) => stream.clone(),
        None => terminal(arguments)?,
    };
    let payload = payload(tool, arguments);
    let mut daemon = Daemon::connect(&socket()?).await?;
    let answer = match tool.kind {
        ToolKind::Query => daemon.query(&stream, &tool.typ, &payload).await?,
        ToolKind::Request => daemon.request(&stream, &tool.typ, &payload).await?,
    };
    as_text(answer, tool.reads)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now_from(part: Part, line: &str) -> Value {
        match reply(part, line) {
            Reply::Now(value) => value,
            other => panic!("{line} got {other:?}"),
        }
    }

    fn now(line: &str) -> Value {
        now_from(Part::All, line)
    }

    #[test]
    fn initialize_agrees_on_a_version_mozaic_speaks_and_offers_tools_and_records_to_read() {
        let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{}}}"#;
        let agreed = now(initialize);
        assert_eq!(agreed["id"], 1);
        assert_eq!(agreed["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(
            agreed["result"]["capabilities"],
            json!({"tools": {}, "resources": {}})
        );
        assert_eq!(
            now_from(Part::Acts, initialize)["result"]["capabilities"],
            json!({"tools": {}})
        );
        let newer = now(
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}"#,
        );
        assert_eq!(newer["result"]["protocolVersion"], NEWEST);
    }

    #[test]
    fn records_are_listed_and_read_only_where_mozaic_reads() {
        let list = r#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#;
        assert_eq!(reply(Part::Reads, list), Reply::Resources(json!(7)));
        assert_eq!(now_from(Part::Acts, list)["error"]["code"], -32601);
        assert_eq!(
            now_from(
                Part::Reads,
                r#"{"jsonrpc":"2.0","id":10,"method":"resources/templates/list"}"#
            )["result"],
            json!({"resourceTemplates": []})
        );
        assert_eq!(
            reply(
                Part::All,
                r#"{"jsonrpc":"2.0","id":8,"method":"resources/read","params":{"uri":"mozaic://git/records"}}"#
            ),
            Reply::Read {
                id: json!(8),
                uri: "mozaic://git/records".into(),
            }
        );
        assert_eq!(
            now(r#"{"jsonrpc":"2.0","id":9,"method":"resources/read","params":{}}"#)["error"]["code"],
            -32602
        );
    }

    #[test]
    fn tools_split_into_reads_and_acts_and_calls_are_handed_on() {
        assert_eq!(
            reply(
                Part::All,
                r#"{"jsonrpc":"2.0","id":"a","method":"tools/list"}"#
            ),
            Reply::List(json!("a"))
        );
        assert_eq!(
            reply(
                Part::All,
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"workspace_list_panels","arguments":{}}}"#
            ),
            Reply::Call {
                id: json!(3),
                name: "workspace_list_panels".into(),
                arguments: json!({}),
            }
        );
        assert!(Part::Reads.shows(true) && !Part::Reads.shows(false));
        assert!(Part::Acts.shows(false) && !Part::Acts.shows(true));
        assert_eq!(Part::named(&["reads".into()]), Some(Part::Reads));
        assert_eq!(Part::named(&["writes".into()]), None);
    }

    #[test]
    fn an_extension_tool_takes_a_terminal_unless_it_names_its_stream() {
        let tool = OfferedTool {
            name: "git_current_repo".into(),
            typ: "mozaic:git/current-repo".into(),
            kind: ToolKind::Query,
            description: "The repo.".into(),
            schema: json!({"type": "object", "properties": {}, "required": []}).to_string(),
            reads: true,
            strm: None,
        };
        let listed = as_mcp(&tool);
        assert_eq!(listed["name"], "git_current_repo");
        assert_eq!(listed["annotations"]["readOnlyHint"], true);
        assert_eq!(
            listed["inputSchema"]["properties"]["terminal"]["type"],
            "string"
        );
        let pooled = as_mcp(&OfferedTool {
            reads: false,
            strm: Some("mozaic:workspace".into()),
            ..tool
        });
        assert_eq!(pooled["inputSchema"]["properties"]["terminal"], Value::Null);
        assert_eq!(pooled["annotations"], Value::Null);
    }

    #[test]
    fn the_core_offers_its_own_tools_split_into_reads_and_acts_and_wins_a_shared_name() {
        let names = |part: Part| -> Vec<&str> { ours(part).map(CoreTool::name).collect() };
        assert_eq!(names(Part::Reads), ["mozaic_settings", "mozaic_commands"]);
        assert_eq!(
            names(Part::Acts),
            [
                "mozaic_change_setting",
                "mozaic_apply_preset",
                "mozaic_run_command"
            ]
        );
        let listed = CoreTool::Settings.listed();
        assert_eq!(listed["annotations"]["readOnlyHint"], true);
        assert_eq!(listed["inputSchema"]["type"], "object");
        assert_eq!(CoreTool::ApplyPreset.listed()["annotations"], Value::Null);
        assert_eq!(
            CoreTool::named("mozaic_change_setting"),
            Some(CoreTool::ChangeSetting)
        );
        let tool = |name: &str| OfferedTool {
            name: name.into(),
            typ: "acme:mozaic/settings".into(),
            kind: ToolKind::Query,
            description: String::new(),
            schema: "{}".into(),
            reads: true,
            strm: None,
        };
        let kept: Vec<String> = theirs(
            vec![tool("mozaic_settings"), tool("mozaic_history")],
            Part::All,
        )
        .into_iter()
        .map(|tool| tool.name)
        .collect();
        assert_eq!(kept, ["mozaic_history"]);
    }

    #[test]
    fn arguments_left_out_are_sent_as_null_and_the_terminal_isnt_sent() {
        let tool = OfferedTool {
            name: "terminal_command_output".into(),
            typ: "mozaic:terminal/command-output".into(),
            kind: ToolKind::Request,
            description: "What a command printed.".into(),
            schema: json!({"type": "object", "properties": {"command": {"type": "string"}}, "required": []}).to_string(),
            reads: true,
            strm: None,
        };
        assert_eq!(
            payload(&tool, &json!({"terminal": "terminal:a"})),
            json!({"command": null})
        );
        assert_eq!(
            payload(&tool, &json!({"command": "7"})),
            json!({"command": "7"})
        );
    }

    #[test]
    fn notifications_get_no_reply_and_unknown_methods_or_bad_json_get_errors() {
        assert_eq!(
            reply(
                Part::All,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            ),
            Reply::Nothing
        );
        assert_eq!(reply(Part::All, "  "), Reply::Nothing);
        assert_eq!(
            now(r#"{"jsonrpc":"2.0","id":4,"method":"prompts/list"}"#)["error"]["code"],
            -32601
        );
        assert_eq!(now("{not json")["error"]["code"], -32700);
        assert_eq!(
            now(r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#)["result"],
            json!({})
        );
    }
}
