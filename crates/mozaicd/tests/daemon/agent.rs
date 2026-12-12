use crate::common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{
    Client, Daemon, answer_where, ask, built, copy_dir, last_turn_where, open, rebuild_reactor,
    repo, run, watch,
};
use mozaic_testing::anthropic::{FakeAnthropic, Reply, offers_tool, tool_results};
use mozaic_window::{ReadContent, Request, ToDaemon, ToWindow};
use serde_json::{Value, json};
use tempfile::TempDir;

const ADAPTER: &str =
    "adapter-0.94.0/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";
const CLAUDE: &str = "claude-2.1.308/claude";
const TURNS: u32 = 900;
const SESSION: u32 = 901;
const ITEMS: u32 = 902;
const SIGNALS: u32 = 903;

fn fetched(path: &str) -> PathBuf {
    let path = repo().join("target/agent").join(path);
    assert!(
        path.exists(),
        "{} is missing. Run scripts/fetch-agent first.",
        path.display()
    );
    path
}

fn node() -> PathBuf {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .map(|dir| dir.join("node"))
        .find(|node| node.is_file())
        .expect("node is on PATH")
}

struct Rig {
    recording: Option<&'static str>,
    client: Client,
    stream: String,
    work: PathBuf,
    api: FakeAnthropic,
    claude_home: PathBuf,
    builtins: PathBuf,
    next_id: u32,
    _daemon: Daemon,
    _scratch: TempDir,
}

enum Login {
    Zsh,
    Fake,
}

fn claude_variables(home: &Path, url: &str) -> Vec<(&'static str, String)> {
    let home = home.display().to_string();
    vec![
        ("CLAUDE_CONFIG_DIR", format!("{home}/config")),
        ("HOME", home),
        ("ANTHROPIC_API_KEY", "sk-ant-test-fake".to_owned()),
        ("ANTHROPIC_BASE_URL", url.to_owned()),
        ("DISABLE_AUTOUPDATER", "1".to_owned()),
        ("DISABLE_TELEMETRY", "1".to_owned()),
        ("DISABLE_ERROR_REPORTING", "1".to_owned()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".to_owned()),
    ]
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

fn fake_login(scratch: &Path, variables: &[(&str, String)]) -> PathBuf {
    let bin = scratch.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(fetched(CLAUDE), bin.join("claude")).unwrap();
    std::os::unix::fs::symlink(node(), bin.join("node")).unwrap();
    let adapters = fetched("adapter-0.94.0/node_modules");
    let log = scratch.join("npm.log");
    script(
        &bin.join("npm"),
        &format!(
            r#"echo "$*" >> '{log}'
case "$1 $2" in
  "view @agentclientprotocol/"*) echo '[{{"version":"0.94.0","dependencies.@anthropic-ai/claude-agent-sdk":"0.3.303"}},{{"version":"0.101.1","dependencies.@anthropic-ai/claude-agent-sdk":"0.3.319"}}]' ;;
  "view @anthropic-ai/"*) echo '[{{"version":"0.3.303","claudeCodeVersion":"2.1.303"}},{{"version":"0.3.319","claudeCodeVersion":"2.1.319"}}]' ;;
  install*)
    while [ "$#" -gt 0 ]; do [ "$1" = --prefix ] && prefix=$2; shift; done
    cp -Rc '{adapters}' "$prefix/node_modules" ;;
esac"#,
            log = log.display(),
            adapters = adapters.display(),
        ),
    );
    let assignments: Vec<String> = variables
        .iter()
        .map(|(name, value)| format!("{name}='{value}'"))
        .collect();
    let login = scratch.join("login");
    script(
        &login,
        &format!(
            "printf '\\0mozaic-env\\0'\nexec /usr/bin/env -i PATH='{}:/usr/bin:/bin' {} /usr/bin/env -0",
            bin.display(),
            assignments.join(" ")
        ),
    );
    login
}

impl Rig {
    async fn start(answer: impl Fn(&Value, &Path) -> Reply + Send + Sync + 'static) -> Self {
        Self::start_with(answer, Login::Zsh).await
    }

    async fn start_with(
        answer: impl Fn(&Value, &Path) -> Reply + Send + Sync + 'static,
        login: Login,
    ) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let work = scratch.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("hello.txt"), "hello from mozaic\n").unwrap();
        let claude_home = scratch.path().join("claude-home");
        std::fs::create_dir_all(claude_home.join("config")).unwrap();
        std::fs::write(
            claude_home.join("config/settings.json"),
            json!({"permissions": {"defaultMode": "default"}}).to_string(),
        )
        .unwrap();
        let answered_in = work.clone();
        let api = FakeAnthropic::start(move |body| answer(body, &answered_in));
        let (provider, login_shell) = match login {
            Login::Zsh => (
                ("provider", "fixtures/extensions/provider"),
                PathBuf::from("/bin/zsh"),
            ),
            Login::Fake => (
                ("claude", "extensions/claude"),
                fake_login(scratch.path(), &claude_variables(&claude_home, &api.url)),
            ),
        };
        let dir = tempfile::tempdir().unwrap();
        let home = mozaic_testing::throwaway_home(dir.path(), "agent");
        let builtins = dir.path().join("builtins");
        std::fs::create_dir_all(&builtins).unwrap();
        for (name, path) in [
            ("terminal", "extensions/terminal"),
            ("agent", "extensions/agent"),
            ("attention", "extensions/attention"),
            provider,
        ] {
            std::os::unix::fs::symlink(built(path), builtins.join(name)).unwrap();
        }
        let daemon = Daemon::start_with(dir, |paths| {
            paths.home.clone_from(&home);
            paths.builtins.clone_from(&builtins);
            paths.login_shell = login_shell;
        });
        let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
        let stream = open(&mut client, None).await;
        Rig {
            recording: None,
            client,
            stream,
            work,
            api,
            claude_home,
            builtins,
            next_id: 1000,
            _daemon: daemon,
            _scratch: scratch,
        }
    }

    fn recorded(&self, program: &Path) -> (PathBuf, Vec<String>) {
        let adapter = fetched(ADAPTER).display().to_string();
        let (Some(name), Some(into)) = (self.recording, std::env::var_os("MOZAIC_RECORD_TO"))
        else {
            return (program.to_owned(), vec![adapter]);
        };
        let mut args = vec![
            repo().join("scripts/record-acp.mjs").display().to_string(),
            Path::new(&into)
                .join(format!("{name}.jsonl"))
                .display()
                .to_string(),
        ];
        for (from, to) in [(&self.work, "/work"), (&self.claude_home, "/claude-home")] {
            let canonical = from.canonicalize().unwrap_or_else(|_| from.clone());
            for path in [canonical, from.clone()] {
                args.extend(["--replace".into(), format!("{}={to}", path.display())]);
            }
        }
        args.extend(["--".into(), program.display().to_string(), adapter]);
        (node(), args)
    }

    fn provider(&self, program: &Path, fallback: bool) -> Value {
        let mut variables = claude_variables(&self.claude_home, &self.api.url);
        variables.push((
            "CLAUDE_CODE_EXECUTABLE",
            fetched(CLAUDE).display().to_string(),
        ));
        let (program, args) = self.recorded(program);
        json!({
            "provider": "claude",
            "name": "Claude",
            "program": program,
            "args": args,
            "env": variables.iter().map(|(name, value)| json!({"name": name, "value": value})).collect::<Vec<_>>(),
            "agentVersion": "2.1.308",
            "adapterVersion": "0.94.0",
            "adapter": null,
            "meta": {
                "allowedTools": ["claudeCode", "options", "allowedTools"],
                "toolResponse": ["claudeCode", "toolResponse"],
            },
            "signIn": null,
            "startMode": null,
            "fallback": fallback,
        })
    }

    async fn request(&mut self, stream: &str, type_name: &str, payload: Value) -> Value {
        self.next_id += 1;
        ask(&mut self.client, self.next_id, stream, type_name, payload).await
    }

    async fn provide(&mut self, first: Value, fallback: Option<Value>) {
        let payload = json!({
            "ready": first.to_string(),
            "fallback": fallback.map(|fallback| fallback.to_string()),
        });
        let provided = self
            .request("fixture:provider", "fixture:provider/provide", payload)
            .await;
        assert_eq!(provided["_tag"], "ok", "{provided}");
    }

    async fn provide_claude(&mut self) {
        let ready = self.provider(&node(), false);
        self.provide(ready, None).await;
    }

    async fn ask(&mut self, type_name: &str, payload: Value) -> Value {
        let stream = self.stream.clone();
        self.request(&stream, type_name, payload).await
    }

    async fn prompt(&mut self, text: &str) -> Value {
        let cwd = self.work.display().to_string();
        let reply = self
            .ask(
                "mozaic:agent/prompt",
                json!({"text": text, "cwd": cwd, "attachment": null, "excerpts": []}),
            )
            .await;
        assert_eq!(reply["_tag"], "ok", "{reply}");
        reply["value"].clone()
    }

    async fn current_session(&mut self, id: u32) -> Value {
        let stream = self.stream.clone();
        watch(
            &mut self.client,
            id,
            &stream,
            "mozaic:agent/current-session",
            json!({}),
        )
        .await;
        answer_where(&mut self.client, id, |_| true).await
    }

    async fn rebuild_agent(&mut self) {
        let agent = self.builtins.join("agent");
        std::fs::remove_file(&agent).unwrap();
        copy_dir(&built("extensions/agent"), &agent);
        let manifest = agent.join("mozaic.toml");
        let mut text: toml_edit::DocumentMut =
            std::fs::read_to_string(&manifest).unwrap().parse().unwrap();
        text["budgets"]["call-fuel"] = toml_edit::value(900_000_000);
        std::fs::write(&manifest, text.to_string()).unwrap();
        rebuild_reactor(&agent);
        self.client
            .until(|message| match message {
                ToWindow::Restarted { value } if value == "mozaic:agent" => Some(()),
                _ => None,
            })
            .await;
    }

    async fn watch_turns(&mut self) {
        let stream = self.stream.clone();
        watch(
            &mut self.client,
            TURNS,
            &stream,
            "mozaic:agent/last-turns",
            json!({"count": 5}),
        )
        .await;
    }

    async fn turn_where(&mut self, found: impl Fn(&Value) -> bool) -> Value {
        last_turn_where(&mut self.client, TURNS, found).await
    }

    async fn finished_hearing(&mut self) -> (Value, Vec<Value>) {
        let mut heard = Vec::new();
        let turn = self
            .client
            .until(|message| match message {
                ToWindow::Live(live) if live.typ == "mozaic:agent/text-streamed" => {
                    heard.push(serde_json::from_str(&live.payload).unwrap());
                    None
                }
                ToWindow::Answer(answer) if answer.id == TURNS => {
                    let turns: Value = serde_json::from_str(&answer.answer).unwrap();
                    turns
                        .as_array()
                        .and_then(|turns| turns.last())
                        .filter(|turn| turn["status"] == "finished")
                        .cloned()
                }
                _ => None,
            })
            .await;
        (turn, heard)
    }

    async fn read(&mut self, hash: &str) -> String {
        self.next_id += 1;
        let id = self.next_id;
        self.client
            .send(&ToDaemon::ReadContent(ReadContent {
                id,
                hash: hash.into(),
            }))
            .await;
        self.client
            .until(|message| match message {
                ToWindow::Content(content) if content.id == id => content.text.clone(),
                _ => None,
            })
            .await
    }
}

fn read_then_answer(body: &Value, work: &Path) -> Reply {
    if tool_results(body) == 0 && offers_tool(body, "Read") {
        Reply::tool("Read", json!({"file_path": work.join("hello.txt")}))
    } else {
        Reply::text("The file says hello.")
    }
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn a_prompt_runs_a_turn_whose_text_and_tools_are_logged() {
    let mut rig = Rig::start(read_then_answer).await;
    rig.recording = Some("read-file");
    rig.provide_claude().await;
    let cwd = rig.work.display().to_string();
    let wanted = rig
        .ask("mozaic:agent/agent-wanted", json!({"cwd": cwd}))
        .await;
    assert_eq!(wanted["_tag"], "ok", "{wanted}");
    rig.watch_turns().await;
    rig.prompt("What does hello.txt say?").await;
    let (turn, heard) = rig.finished_hearing().await;
    assert_eq!(
        heard,
        [json!({"key": "1", "offset": 0, "text": "The file says hello."})]
    );
    assert_eq!(turn["prompt"], "What does hello.txt say?");
    assert_eq!(turn["stopReason"], "end_turn");
    let tool = &turn["tools"][0];
    assert_eq!(
        (&tool["kind"], &tool["status"], &tool["explanation"]),
        (
            &json!("read"),
            &json!("completed"),
            &json!("Read hello.txt")
        )
    );
    assert_eq!(
        turn["parts"],
        json!([
            {"_tag": "tool", "value": tool["id"]},
            {"_tag": "text", "value": "The file says hello."},
        ])
    );
    let output = rig.read(tool["output"]["hash"].as_str().unwrap()).await;
    assert!(output.contains("hello from mozaic"), "{output}");
    let input = rig.read(tool["input"]["hash"].as_str().unwrap()).await;
    assert!(input.contains("hello.txt"), "{input}");

    let stream = rig.stream.clone();
    watch(
        &mut rig.client,
        ITEMS,
        &stream,
        "mozaic:agent/items",
        json!({"count": 5}),
    )
    .await;
    let items = answer_where(&mut rig.client, ITEMS, |items| items[0]["chip"] == "✓").await;
    let entry = &items[0];
    assert_eq!(
        (&entry["title"], &entry["sign"]),
        (&json!("What does hello.txt say?"), &json!("@"))
    );
    let step = &entry["body"][0]["items"][0];
    assert_eq!(step["explained"], "Read hello.txt");
    assert_eq!(entry["body"][1]["text"], "The file says hello.");
    let sent = &step["texts"][0]["sent"];
    let payload: Value = serde_json::from_str(sent["payload"].as_str().unwrap()).unwrap();
    let request = format!("mozaic:agent/{}", sent["request"].as_str().unwrap());
    let shown = rig.ask(&request, payload).await;
    assert_eq!(shown["_tag"], "ok", "{shown}");
    assert!(
        shown["value"].as_str().unwrap().contains("hello.txt"),
        "{shown}"
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn an_attached_selection_goes_with_the_next_prompt() {
    let mut rig = Rig::start(|_, _| Reply::text("Okay.")).await;
    rig.provide_claude().await;
    rig.watch_turns().await;
    let selection = json!({
        "panel": "file:app", "path": "/repo/app.rs", "firstLine": 3, "lastLine": 4, "text": "fn load() {}",
    });
    let attached = rig
        .ask("mozaic:agent/attach", json!({ "selection": selection }))
        .await;
    assert_eq!(attached["_tag"], "ok", "{attached}");
    let stream = rig.stream.clone();
    watch(
        &mut rig.client,
        ITEMS,
        &stream,
        "mozaic:agent/attached",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, ITEMS, |chips| {
        chips[0]["label"] == "lines 3–4 of app.rs"
    })
    .await;
    rig.prompt("Why?").await;
    rig.turn_where(|turn| turn["status"] == "finished").await;
    watch(
        &mut rig.client,
        ITEMS + 1,
        &stream,
        "mozaic:agent/attached",
        json!({}),
    )
    .await;
    let left = answer_where(&mut rig.client, ITEMS + 1, |_| true).await;
    assert_eq!(left, json!([]), "sending takes what was attached");
    let sent = rig
        .api
        .requests()
        .iter()
        .map(Value::to_string)
        .find(|body| body.contains("fn load() {}"));
    assert!(
        sent.is_some_and(|body| body.contains("/repo/app.rs")),
        "the prompt carries the excerpt and where it's from"
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn an_ask_waits_for_an_answer_and_a_rejection_reaches_the_agent() {
    let mut rig = Rig::start(|body, _| {
        if tool_results(body) == 0 && offers_tool(body, "Bash") {
            Reply::tool(
                "Bash",
                json!({"command": "touch ran-it", "description": "Create a marker file"}),
            )
        } else {
            Reply::text("Understood, not running it.")
        }
    })
    .await;
    rig.recording = Some("rejected-ask");
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Create a marker file.").await;
    let asking = rig
        .turn_where(|turn| {
            turn["asking"]
                .as_array()
                .is_some_and(|asks| !asks.is_empty())
        })
        .await;
    let ask = &asking["asking"][0];
    let reject = ask["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["kind"] == "reject_once")
        .expect("a way to reject")["id"]
        .clone();
    let answered = rig
        .ask(
            "mozaic:agent/answer-ask",
            json!({"ask": ask["ask"], "chosen": reject}),
        )
        .await;
    assert_eq!(answered["_tag"], "ok", "{answered}");
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        (&turn["tools"][0]["status"], &turn["tools"][0]["answered"]),
        (&json!("failed"), &json!("rejected"))
    );
    assert_eq!(turn["asking"], json!([]));
    assert!(!rig.work.join("ran-it").exists());
    let unknown = rig
        .ask(
            "mozaic:agent/answer-ask",
            json!({"ask": ask["ask"], "chosen": reject}),
        )
        .await;
    assert_eq!(
        unknown,
        json!({"_tag": "err", "value": format!("`{}` isn't waiting for an answer", ask["ask"].as_str().unwrap())})
    );
}

fn ask_two_questions(body: &Value, _: &Path) -> Reply {
    if tool_results(body) == 0 && offers_tool(body, "AskUserQuestion") {
        let option =
            |label: &str, description: &str| json!({"label": label, "description": description});
        Reply::tool(
            "AskUserQuestion",
            json!({"questions": [
                {
                    "question": "Which database should we use?",
                    "header": "Database",
                    "multiSelect": false,
                    "options": [
                        option("Postgres", "Relational, and already in the stack"),
                        option("SQLite", "One file, no server"),
                    ],
                },
                {
                    "question": "Which checks should run first?",
                    "header": "Checks",
                    "multiSelect": true,
                    "options": [
                        option("Lint", "Biome and clippy"),
                        option("Tests", "The unit tests"),
                    ],
                },
            ]}),
        )
    } else {
        Reply::text("Postgres it is.")
    }
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn claudes_questions_wait_in_the_inbox_one_each_and_go_back_once_all_are_settled() {
    let mut rig = Rig::start(ask_two_questions).await;
    rig.recording = Some("questions");
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Ask me which database and checks to use.").await;
    let asking = rig
        .turn_where(|turn| {
            turn["questions"]
                .as_array()
                .is_some_and(|asked| asked.len() == 2)
        })
        .await;
    let key = |index: usize| asking["questions"][index]["question"]["question"].clone();
    assert_eq!(
        asking["questions"][0]["question"]["options"][0],
        json!({"label": "Postgres", "description": "Relational, and already in the stack"})
    );
    assert_eq!(asking["questions"][1]["question"]["many"], true);
    watch(
        &mut rig.client,
        SIGNALS,
        "mozaic:attention",
        "mozaic:attention/signals",
        json!({}),
    )
    .await;
    let signals = answer_where(&mut rig.client, SIGNALS, |signals| {
        signals.as_array().is_some_and(|signals| signals.len() == 2)
    })
    .await;
    let buttons = |signal: &Value| -> Vec<Value> {
        signal["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|action| action["label"].clone())
            .collect()
    };
    assert_eq!(signals[0]["title"], "Which database should we use?");
    assert_eq!(buttons(&signals[0]), [json!("Postgres"), json!("SQLite")]);
    assert_eq!(signals[1]["title"], "Which checks should run first?");
    assert!(buttons(&signals[1]).is_empty());
    let postgres: Value =
        serde_json::from_str(signals[0]["actions"][0]["payload"].as_str().unwrap()).unwrap();
    let answered = rig.ask("mozaic:agent/answer-question", postgres).await;
    assert_eq!(answered["_tag"], "ok", "{answered}");
    let dismissed = rig
        .request(
            "mozaic:attention",
            "mozaic:attention/dismiss",
            json!({"source": "mozaic:agent", "key": signals[1]["key"]}),
        )
        .await;
    assert_eq!(dismissed["_tag"], "ok", "{dismissed}");
    let skipped = rig
        .ask(
            "mozaic:agent/answer-question",
            json!({"question": key(1), "picked": [], "other": "", "skip": true}),
        )
        .await;
    assert_eq!(
        skipped["_tag"], "ok",
        "dismissing leaves it waiting: {skipped}"
    );
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        turn["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|asked| (
                asked["question"]["question"].clone(),
                asked["answer"].clone()
            ))
            .collect::<Vec<_>>(),
        [
            (
                key(0),
                json!({"_tag": "answered", "picked": ["Postgres"], "other": null})
            ),
            (key(1), json!({"_tag": "skipped"})),
        ]
    );
    let told = rig
        .api
        .requests()
        .iter()
        .map(Value::to_string)
        .find(|body| body.contains("tool_result") && body.contains("Postgres"));
    assert!(told.is_some(), "Claude hears the answer");
    let unknown = rig
        .ask(
            "mozaic:agent/answer-question",
            json!({"question": key(0), "picked": [], "other": "", "skip": true}),
        )
        .await;
    assert_eq!(unknown["_tag"], "err", "{unknown}");
}

const READS: &str = "Read hello.txt and reply with its first line.";
const MARKS: &str = "Create a file named counted with touch, then reply done.";
const SUBAGENT_STREAM: u32 = 904;

fn delegate(body: &Value, work: &Path) -> Reply {
    let asked = body["messages"][0].to_string();
    let results = tool_results(body);
    if asked.contains(READS) {
        return match results {
            0 => Reply::tool_as(
                "toolu_reader_read",
                "Read",
                json!({"file_path": work.join("hello.txt")}),
            ),
            _ => Reply::text("hello from mozaic"),
        };
    }
    if asked.contains(MARKS) {
        return match results {
            0 => Reply::tool_as(
                "toolu_marker_bash",
                "Bash",
                json!({"command": "touch counted", "description": "Create the marker file"}),
            ),
            _ => Reply::text("I wasn't allowed to."),
        };
    }
    let agent = ["Agent", "Task"]
        .into_iter()
        .find(|name| offers_tool(body, name));
    let started = |id: &str, agent: &str, description: &str, prompt: &str, background: bool| {
        Reply::tool_as(
            id,
            agent,
            json!({"description": description, "prompt": prompt,
                   "subagent_type": "general-purpose", "run_in_background": background}),
        )
    };
    match (agent, results) {
        (Some(agent), 0) => started("toolu_reader", agent, "Read hello.txt", READS, true),
        (Some(agent), 1) => started("toolu_marker", agent, "Mark it counted", MARKS, false),
        _ => Reply::text("Both subagents are done."),
    }
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn subagents_run_in_sessions_of_their_own_and_one_waits_on_its_row_for_your_approval() {
    let mut rig = Rig::start(delegate).await;
    rig.recording = Some("subagent-ask");
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Start two subagents, one in the background.")
        .await;
    let asking = rig
        .turn_where(|turn| {
            turn["asking"]
                .as_array()
                .is_some_and(|asks| !asks.is_empty())
        })
        .await;
    let ask = &asking["asking"][0];
    let marker = asking["subagents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|subagent| subagent["sessionId"] == ask["tool"])
        .cloned()
        .unwrap_or_else(|| panic!("the ask names its subagent: {asking}"));
    assert_eq!(
        (&marker["title"], &marker["role"], &marker["state"]),
        (
            &json!("general-purpose"),
            &json!("Mark it counted"),
            &json!("waiting")
        ),
        "adapter 0.94.0 titles a subagent by its type and describes it by its task"
    );
    assert_eq!(ask["title"], "general-purpose: touch counted");
    let reject = ask["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["kind"] == "reject_once")
        .expect("a way to reject")["id"]
        .clone();
    let answered = rig
        .ask(
            "mozaic:agent/answer-ask",
            json!({"ask": ask["ask"], "chosen": reject}),
        )
        .await;
    assert_eq!(answered["_tag"], "ok", "{answered}");
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert!(!rig.work.join("counted").exists());
    let subagents: Vec<(Value, Value)> = turn["subagents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|subagent| (subagent["role"].clone(), subagent["state"].clone()))
        .collect();
    assert_eq!(
        subagents,
        [
            (json!("Read hello.txt"), json!("done")),
            (json!("Mark it counted"), json!("done")),
        ]
    );
    let ids: Vec<&Value> = turn["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| &tool["id"])
        .collect();
    assert!(
        !ids.contains(&&json!("toolu_reader_read")) && !ids.contains(&&json!("toolu_marker_bash")),
        "the parent's turn holds none of its subagents' tool calls: {ids:?}"
    );
    let reader = turn["subagents"][0]["strm"].as_str().unwrap().to_owned();
    watch(
        &mut rig.client,
        SUBAGENT_STREAM,
        &reader,
        "mozaic:agent/last-turns",
        json!({"count": 1}),
    )
    .await;
    let read = answer_where(&mut rig.client, SUBAGENT_STREAM, |turns| {
        turns[0]["status"] == "finished"
    })
    .await;
    assert_eq!(read[0]["prompt"], READS);
    assert_eq!(read[0]["tools"][0]["kind"], "read");
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn an_edit_asks_with_its_exact_patch_and_a_rejection_leaves_the_file() {
    let mut rig = Rig::start(|body, work| match tool_results(body) {
        0 if offers_tool(body, "Read") => {
            Reply::tool("Read", json!({"file_path": work.join("hello.txt")}))
        }
        1 if offers_tool(body, "Edit") => Reply::tool(
            "Edit",
            json!({
                "file_path": work.join("hello.txt"),
                "old_string": "hello from mozaic",
                "new_string": "hello from claude",
            }),
        ),
        _ => Reply::text("Understood, leaving it."),
    })
    .await;
    rig.recording = Some("edit-ask");
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Change the greeting in hello.txt.").await;
    let asking = rig
        .turn_where(|turn| {
            turn["asking"]
                .as_array()
                .is_some_and(|asks| !asks.is_empty())
        })
        .await;
    let edit = asking["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["kind"] == "edit")
        .expect("the edit is a tool call")
        .clone();
    let change = &edit["changes"][0];
    assert!(
        change["path"].as_str().unwrap().ends_with("hello.txt"),
        "{change}"
    );
    assert_eq!(
        (&change["added"], &change["removed"], &change["exact"]),
        (&json!(1), &json!(1), &json!(true))
    );
    let patch = rig.read(change["patch"]["hash"].as_str().unwrap()).await;
    assert!(patch.contains("@@ -1 +1 @@"), "{patch}");
    assert!(
        patch.contains("-hello from mozaic\n+hello from claude"),
        "{patch}"
    );
    let ask = &asking["asking"][0];
    let reject = ask["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["kind"] == "reject_once")
        .expect("a way to reject")["id"]
        .clone();
    let answered = rig
        .ask(
            "mozaic:agent/answer-ask",
            json!({"ask": ask["ask"], "chosen": reject}),
        )
        .await;
    assert_eq!(answered["_tag"], "ok", "{answered}");
    rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        std::fs::read_to_string(rig.work.join("hello.txt")).unwrap(),
        "hello from mozaic\n"
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn an_at_sent_mid_turn_steers_the_running_turn() {
    let mut rig = Rig::start(|body, _| {
        if body.to_string().contains("use pnpm") {
            Reply::text("Switching to pnpm.")
        } else {
            Reply::text("Running the tests.").after(Duration::from_secs(3))
        }
    })
    .await;
    rig.recording = Some("steered");
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Run the tests.").await;
    rig.turn_where(|turn| turn["status"] == "running").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.prompt("use pnpm, not npm").await, "steered");
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    let parts = turn["parts"].as_array().unwrap();
    assert!(
        parts.contains(&json!({"_tag": "steered", "value": "use pnpm, not npm"})),
        "{parts:?}"
    );
    assert!(
        rig.api
            .requests()
            .iter()
            .any(|request| request.to_string().contains("use pnpm, not npm"))
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn a_session_that_fails_to_start_retries_with_the_providers_fallback() {
    let mut rig = Rig::start(read_then_answer).await;
    let broken = rig.provider(Path::new("/usr/bin/false"), false);
    let fallback = rig.provider(&node(), true);
    rig.provide(broken, Some(fallback)).await;
    rig.watch_turns().await;
    assert_eq!(rig.prompt("What does hello.txt say?").await, "queued");
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        turn["parts"][1],
        json!({"_tag": "text", "value": "The file says hello."})
    );
    watch(
        &mut rig.client,
        TURNS + 1,
        "fixture:provider",
        "fixture:provider/provisions",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, TURNS + 1, |provided| {
        provided == &json!(["first claude", "fallback claude"])
    })
    .await;
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn a_rebuilt_agent_resumes_the_conversation_where_it_left_off() {
    let mut rig = Rig::start(|body, _| {
        let asked = body.to_string();
        if !asked.contains("What was the word?") {
            Reply::text("Okay.")
        } else if asked.contains("Remember the word mosaic.") {
            Reply::text("It was mosaic.")
        } else {
            Reply::text("I don't know.")
        }
    })
    .await;
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Remember the word mosaic.").await;
    rig.turn_where(|turn| turn["turn"] == 1 && turn["status"] == "finished")
        .await;
    let before = rig.current_session(SESSION).await;
    assert!(
        before["sessionId"]
            .as_str()
            .is_some_and(|id| !id.is_empty()),
        "{before}"
    );
    rig.rebuild_agent().await;
    let resumed = rig.ask("mozaic:agent/resume-wanted", json!({})).await;
    assert_eq!(resumed["_tag"], "ok", "{resumed}");
    rig.prompt("What was the word?").await;
    let turn = rig
        .turn_where(|turn| turn["turn"] == 2 && turn["status"] == "finished")
        .await;
    assert_eq!(
        turn["parts"],
        json!([{"_tag": "text", "value": "It was mosaic."}])
    );
    let after = rig.current_session(SESSION + 1).await;
    assert_eq!(
        (&after["sessionId"], &after["ended"]),
        (&before["sessionId"], &Value::Null)
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn closing_a_terminal_ends_its_claude_session() {
    let mut rig = Rig::start(|_, _| Reply::text("Okay.")).await;
    rig.provide_claude().await;
    rig.watch_turns().await;
    rig.prompt("Hello.").await;
    rig.turn_where(|turn| turn["status"] == "finished").await;
    let stream = rig.stream.clone();
    rig.client
        .send(&ToDaemon::Request(Request {
            id: 990,
            strm: stream,
            typ: "mozaic:terminal/close".into(),
            payload: "{}".into(),
        }))
        .await;
    let stream = rig.stream.clone();
    watch(
        &mut rig.client,
        SESSION,
        &stream,
        "mozaic:agent/current-session",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, SESSION, |session| {
        session["ended"] == "the terminal closed"
    })
    .await;
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn a_shell_line_starting_with_at_asks_the_agent_in_the_shells_folder() {
    let mut rig = Rig::start(read_then_answer).await;
    rig.provide_claude().await;
    rig.watch_turns().await;
    let (stream, work) = (rig.stream.clone(), rig.work.display().to_string());
    run(&mut rig.client, &stream, &format!("cd {work}")).await;
    run(&mut rig.client, &stream, "@ What does hello.txt say?").await;
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        (&turn["prompt"], &turn["cwd"]),
        (&json!("What does hello.txt say?"), &json!(work))
    );
    assert_eq!(
        turn["parts"][1],
        json!({"_tag": "text", "value": "The file says hello."})
    );
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn a_command_piped_to_at_runs_as_typed_and_its_output_reaches_the_agent() {
    let mut rig = Rig::start(|body, _| {
        if body.to_string().contains("hello from mozaic") {
            Reply::text("It says hello from mozaic.")
        } else {
            Reply::text("I didn't see any output.")
        }
    })
    .await;
    rig.provide_claude().await;
    rig.watch_turns().await;
    let (stream, work) = (rig.stream.clone(), rig.work.display().to_string());
    run(&mut rig.client, &stream, &format!("cd {work}")).await;
    run(
        &mut rig.client,
        &stream,
        "cat hello.txt | @ what does it say?",
    )
    .await;
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(turn["prompt"], "what does it say?");
    assert_eq!(
        (
            &turn["attachment"]["command"],
            &turn["attachment"]["exitCode"],
            &turn["attachment"]["lines"],
            &turn["attachment"]["cut"]
        ),
        (&json!("cat hello.txt"), &json!(0), &json!(1), &json!(0))
    );
    assert_eq!(
        turn["parts"][0],
        json!({"_tag": "text", "value": "It says hello from mozaic."})
    );
    watch(
        &mut rig.client,
        TURNS + 1,
        &stream,
        "mozaic:terminal/last-blocks",
        json!({"count": 10}),
    )
    .await;
    answer_where(&mut rig.client, TURNS + 1, |blocks| {
        blocks.as_array().is_some_and(|blocks| {
            blocks
                .iter()
                .any(|block| block["command"] == "cat hello.txt | @ what does it say?")
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "runs claude-agent-acp and Claude Code against a fake API, so it runs in the real tier after scripts/fetch-agent"]
async fn the_claude_extension_installs_the_adapter_built_for_your_claude_and_reuses_it() {
    let mut rig = Rig::start_with(read_then_answer, Login::Fake).await;
    rig.watch_turns().await;
    rig.prompt("What does hello.txt say?").await;
    let turn = rig.turn_where(|turn| turn["status"] == "finished").await;
    assert_eq!(
        turn["parts"][1],
        json!({"_tag": "text", "value": "The file says hello."})
    );
    watch(
        &mut rig.client,
        TURNS + 1,
        "mozaic:agent",
        "mozaic:agent/current-provider",
        json!({}),
    )
    .await;
    let provider = answer_where(&mut rig.client, TURNS + 1, |provider| !provider.is_null()).await;
    let claude = rig._scratch.path().join("bin/claude").display().to_string();
    assert_eq!(
        (
            &provider["agentVersion"],
            &provider["adapterVersion"],
            &provider["startMode"],
            &provider["env"]
        ),
        (
            &json!("2.1.308"),
            &json!("0.94.0"),
            &Value::Null,
            &json!([{"name": "CLAUDE_CODE_EXECUTABLE", "value": claude}])
        )
    );
    watch(
        &mut rig.client,
        TURNS + 2,
        "mozaic:claude",
        "mozaic:claude/current-status",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, TURNS + 2, |status| {
        status == &json!({"claude": "2.1.303", "adapter": "0.94.0"})
    })
    .await;
    let second = open(&mut rig.client, None).await;
    watch(
        &mut rig.client,
        TURNS + 3,
        &second,
        "mozaic:agent/last-turns",
        json!({"count": 1}),
    )
    .await;
    let cwd = rig.work.display().to_string();
    let prompted = rig
        .request(
            &second,
            "mozaic:agent/prompt",
            json!({"text": "And now?", "cwd": cwd, "attachment": null, "excerpts": []}),
        )
        .await;
    assert_eq!(prompted["_tag"], "ok", "{prompted}");
    answer_where(&mut rig.client, TURNS + 3, |turns| {
        turns[0]["status"] == "finished"
    })
    .await;
    let npm = std::fs::read_to_string(rig._scratch.path().join("npm.log")).unwrap();
    let installs = npm
        .lines()
        .filter(|line| line.starts_with("install"))
        .count();
    assert_eq!((npm.lines().count(), installs), (3, 1), "{npm}");
}

fn limits_group() -> Option<(u32, usize)> {
    let listed = std::process::Command::new("/bin/ps")
        .args(["-axo", "pgid=,command="])
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let script = repo()
        .join("fixtures/agents/limits.mjs")
        .display()
        .to_string();
    let rows: Vec<(u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let (group, command) = line.trim().split_once(' ')?;
            Some((group.parse().ok()?, command))
        })
        .collect();
    let group = rows
        .iter()
        .find(|(_, command)| command.contains(&script))?
        .0;
    Some((
        group,
        rows.iter().filter(|(each, _)| *each == group).count(),
    ))
}

async fn until_gone(group: u32) {
    let started = std::time::Instant::now();
    while limits_group().is_some_and(|(found, _)| found == group) {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the session's processes outlived its stop"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

impl Rig {
    async fn provide_limits(&mut self) {
        let ready = json!({
            "provider": "limits",
            "name": "Claude",
            "program": node(),
            "args": [repo().join("fixtures/agents/limits.mjs")],
            "env": [{"name": "LIMITS_CHILD", "value": "1"}],
            "agentVersion": "scripted",
            "adapterVersion": null,
            "adapter": null,
            "meta": null,
            "signIn": null,
            "startMode": null,
            "fallback": false,
        });
        self.provide(ready, None).await;
    }

    async fn memory(&mut self) -> Value {
        let reply = self
            .request("mozaic:agent", "mozaic:agent/session-memory", json!({}))
            .await;
        assert_eq!(reply["_tag"], "ok", "{reply}");
        reply["value"].clone()
    }
}

#[tokio::test]
#[ignore = "runs the scripted limits agent with node, so it runs in the real tier after scripts/build-wasm"]
async fn a_stopped_session_leaves_no_process_and_resumes_its_conversation_on_the_next_prompt() {
    let mut rig = Rig::start(|_, _| Reply::text("unused")).await;
    rig.provide_limits().await;
    rig.watch_turns().await;
    rig.prompt("hello").await;
    rig.turn_where(|turn| turn["status"] == "finished").await;
    let (group, members) = limits_group().expect("the limits agent runs");
    assert!(
        members >= 2,
        "the agent and the child it started share a group"
    );
    let read = rig.memory().await;
    assert_eq!(read.as_array().map(Vec::len), Some(1), "{read}");
    assert_eq!(read[0]["strm"], rig.stream.as_str());
    assert_eq!(read[0]["localOnly"], false);
    assert!(
        read[0]["rssKb"]
            .as_str()
            .and_then(|kb| kb.parse::<u64>().ok())
            .unwrap_or(0)
            > 1000,
        "{read}"
    );
    let pids = rig
        ._daemon
        .paths
        .extension_cache("mozaic:agent")
        .join("pids");
    assert_eq!(std::fs::read_dir(&pids).unwrap().count(), 1);

    let stopped = rig.ask("mozaic:agent/stop-session", json!({})).await;
    assert_eq!(stopped["_tag"], "ok", "{stopped}");
    until_gone(group).await;
    assert_eq!(rig.memory().await, json!([]));
    let stream = rig.stream.clone();
    watch(
        &mut rig.client,
        SESSION,
        &stream,
        "mozaic:agent/stopped-session",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, SESSION, |reason| {
        reason == "you stopped it"
    })
    .await;
    assert_eq!(std::fs::read_dir(&pids).unwrap().count(), 0);

    rig.prompt("and again").await;
    let turn = rig
        .turn_where(|turn| turn["prompt"] == "and again" && turn["status"] == "finished")
        .await;
    assert!(turn["parts"].to_string().contains("resumed"), "{turn}");
    let (again, _) = limits_group().expect("the resumed agent runs");

    let ended = rig.ask("mozaic:agent/end-session", json!({})).await;
    assert_eq!(ended["_tag"], "ok", "{ended}");
    until_gone(again).await;
    watch(
        &mut rig.client,
        ITEMS,
        &stream,
        "mozaic:agent/current-session",
        json!({}),
    )
    .await;
    answer_where(&mut rig.client, ITEMS, |session| {
        session["ended"] == "you ended it"
    })
    .await;
}
