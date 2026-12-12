use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mozaic_agent::{
    AgentWanted, AgentWantedReply, AnswerAsk, AnswerAskReply, AnswerChanged, AnswerQuestion,
    AnswerQuestionReply, Ask, AskOption, Attachment, Cancel, CancelCarryOn, CancelReply,
    CarryOnNow, CarryOnPlanned, CarryOnSent, ChangeAnswer, ChangeAnswerReply, ChooseProvider,
    ChooseProviderReply, ClaudeState, Claudes, ClaudesReply, CommandFinished, CommandStarted,
    ConfigSet, ConfigValue, ContentRef, CopyAsContext, CopyAsContextReply, CurrentSession,
    EndSession, EndSessionReply, Excerpt, Items, LastTurns, LatestSaid, LimitRead, LimitReset,
    LimitStatus, LimitWarning, LimitWindow, OptionsChanged, PermissionAnswered, PermissionAsked,
    Plan, PlanStatus, PlanUpdated, Prompt, PromptQueued, PromptReply, Prompted, Provider,
    ProviderReady, QuestionAnswer, QuestionAnswered, QuestionAsked, QuestionReply, RecentPrompts,
    RecentPromptsReply, ResumeWanted, RunSteps, Running, Selection, SessionBar, SessionDown,
    SessionDownHow, SessionEnded, SessionFailed, SessionLive, SessionLost, SessionMemory,
    SessionMemoryReply, SessionMeta, SessionRestarted, SessionStarted, SessionState,
    SessionStopped, Sessions, SessionsPrinted, SessionsPrintedReply, SetOption, SetOptionReply,
    Steered, StopSession, StopSessionReply, StoppedSession, SubagentBegan, SubagentChanged,
    SubagentCost, SubagentPart, SubagentProgressed, SubagentStarted, SubagentState, SubagentText,
    SubagentTextReply, Subagents, TextAdded, TextStreamed, ThoughtHeard, ToolCall, ToolCalled,
    ToolLines, ToolUpdated, TurnFinished, TurnInterrupted, TurnOpened, TurnStarted, UsageLimit,
    UsageLimits, UsageStatus, Variable,
};
use mozaic_attention::{Dismiss, DismissReply, Severity, SignalCleared, Signals};
use mozaic_terminal::{BlockFinished, BlockStarted, SessionReason};
use mozaic_test::{Line, Player, Rig, Transcript, until_within};
use mozaic_wit_json::U64;
use mozaic_workspace::{Panel, PanelAdded, WorkspaceCreated};
use serde_json::{Value, json};

const STREAM: &str = "terminal:a";
const PROVIDERS: &str = "mozaic:agent";

fn transcript(name: &str) -> Transcript {
    Transcript::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/transcripts/{name}.jsonl")),
    )
}

fn started() -> Rig {
    started_with("")
}

fn started_with(settings: &str) -> Rig {
    provided(Rig::with_settings(
        &["extensions/agent", "extensions/terminal"],
        settings,
    ))
}

fn provided(rig: Rig) -> Rig {
    rig.log(
        PROVIDERS,
        &ProviderReady {
            provider: Provider {
                provider: "claude".into(),
                name: "Claude".into(),
                program: "claude-agent-acp".into(),
                args: Vec::new(),
                env: Vec::new(),
                agent_version: "2.1.308".into(),
                adapter_version: Some("0.94.0".into()),
                adapter: None,
                meta: Some(SessionMeta {
                    allowed_tools: ["claudeCode", "options", "allowedTools"]
                        .map(Into::into)
                        .to_vec(),
                    tool_response: ["claudeCode", "toolResponse"].map(Into::into).to_vec(),
                }),
                sign_in: None,
                start_mode: None,
                fallback: false,
                folder: None,
                place: None,
            },
        },
    );
    rig
}

fn prompt(rig: &Rig, text: &str) -> Prompted {
    prompt_with(rig, text, None)
}

fn prompt_with(rig: &Rig, text: &str, attachment: Option<Attachment>) -> Prompted {
    prompt_in(rig, text, "/work", attachment)
}

fn prompt_in(rig: &Rig, text: &str, cwd: &str, attachment: Option<Attachment>) -> Prompted {
    ask(
        rig,
        &Prompt {
            text: text.into(),
            cwd: cwd.into(),
            attachment,
            excerpts: Vec::new(),
        },
    )
}

fn ask(rig: &Rig, asked: &Prompt) -> Prompted {
    match rig.request(STREAM, asked) {
        PromptReply::Ok { value } => value,
        PromptReply::Err { value } => panic!("the prompt was refused: {value}"),
    }
}

fn play(rig: &Rig, transcript: Transcript) -> Player {
    rig.spawned().play(transcript)
}

fn agent_line(transcript: &Transcript, method: &str) -> usize {
    transcript
        .position(|line| matches!(line, Line::Agent(message) if message["method"] == method))
        .unwrap_or_else(|| panic!("the transcript has no `{method}` from the agent"))
}

fn client_id(transcript: &Transcript, method: &str) -> Value {
    transcript
        .lines
        .iter()
        .find_map(|line| match line {
            Line::Client(message) if message["method"] == method => Some(message["id"].clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the transcript has no `{method}` from the client"))
}

fn reject(rig: &Rig, ask: &str) {
    let reply = rig.request(
        STREAM,
        &AnswerAsk {
            ask: ask.into(),
            chosen: Some("reject".into()),
        },
    );
    assert_eq!(reply, AnswerAskReply::Ok { value: () });
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_recorded_turn_with_a_tool_plays_back_into_the_same_facts() {
    let rig = started();
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut player = play(&rig, transcript("read-file"));
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    assert_eq!(rig.facts::<ToolCalled>(STREAM)[0].tool.kind, "read");
    let turns = rig.query(STREAM, &LastTurns { count: 1 });
    assert_eq!(
        turns[0].tools[0].explanation.as_deref(),
        Some("Read hello.txt")
    );
    let text: String = rig
        .facts::<TextAdded>(STREAM)
        .into_iter()
        .map(|added| added.text)
        .collect();
    assert_eq!(text, "The file says hello.");
    let streamed = rig.live::<TextStreamed>(STREAM);
    assert_eq!(
        streamed
            .iter()
            .map(|piece| (piece.offset, piece.text.as_str()))
            .collect::<Vec<_>>(),
        [(0, "The file says hello.")]
    );
}

fn assert_prompt_suggestions_off(request: &Value) {
    assert_eq!(
        request["params"]["_meta"]["claudeCode"]["options"]["promptSuggestions"],
        json!(false)
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_new_session_asks_the_adapter_not_to_write_prompt_suggestions() {
    let rig = started();
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_prompt_suggestions_off(&player.sent("session/new")[0]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_resumed_session_asks_the_adapter_not_to_write_prompt_suggestions() {
    let rig = cut_off_rig(None);
    restarted(&rig);
    let mut player = play(&rig, resumed(setup()));
    rig.wait_for::<CarryOnPlanned>(STREAM, |_| true);
    player.finished().unwrap();
    assert_prompt_suggestions_off(&player.sent("session/resume")[0]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn thinking_and_a_to_do_list_reach_the_line_and_it_goes_idle_when_the_turn_ends() {
    let rig = started();
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut player = play(&rig, transcript("plan"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(rig.facts::<ThoughtHeard>(STREAM).len(), 1);
    let plans = rig.facts::<PlanUpdated>(STREAM);
    assert_eq!(
        plans.len(),
        2,
        "the same list from the tool call is logged once"
    );
    assert_eq!(
        plans[1]
            .entries
            .iter()
            .map(|step| (step.content.as_str(), step.status))
            .collect::<Vec<_>>(),
        [
            ("Read hello.txt", PlanStatus::Completed),
            ("Say what it holds", PlanStatus::InProgress)
        ]
    );
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("claude has a session");
    assert_eq!(line.label, "Idle");
    assert_eq!(line.step, None);
    assert_eq!(rig.query(STREAM, &Plan {}).len(), 1);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_recorded_ask_waits_for_its_answer_and_is_noted_rejected() {
    let rig = started();
    prompt(&rig, "Create a marker file.");
    let mut player = play(&rig, transcript("rejected-ask"));
    let asked = rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    assert_eq!(asked.ask.ask, "1-1");
    reject(&rig, &asked.ask.ask);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let turns = rig.query(STREAM, &LastTurns { count: 1 });
    assert_eq!(
        serde_json::to_value(turns[0].tools[0].answered).unwrap(),
        json!("rejected")
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_recorded_steer_lands_in_the_running_turn() {
    let rig = started();
    prompt(&rig, "Run the tests.");
    let mut player = play(&rig, transcript("steered"));
    rig.wait_for::<TurnStarted>(STREAM, |_| true);
    assert_eq!(prompt(&rig, "use pnpm, not npm"), Prompted::Steered);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(rig.facts::<Steered>(STREAM)[0].text, "use pnpm, not npm");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_prompt_with_an_excerpt_steers_the_running_turn_showing_it_as_a_prompt_would() {
    let rig = started();
    let kept = rig.put("excerpt", b"fn load() {}");
    prompt(&rig, "Run the tests.");
    let mut player = play(&rig, transcript("steered"));
    rig.wait_for::<TurnStarted>(STREAM, |_| true);
    let steered = ask(
        &rig,
        &Prompt {
            text: "use pnpm, not npm".into(),
            cwd: "/work".into(),
            attachment: None,
            excerpts: vec![Excerpt {
                path: "/work/src/app.rs".into(),
                first_line: Some(3),
                last_line: Some(5),
                text: Some(ContentRef {
                    hash: kept.hash,
                    bytes: U64(kept.bytes),
                }),
                source: None,
            }],
        },
    );
    assert_eq!(steered, Prompted::Steered);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("_session/steering")[0]["params"]["prompt"][0]["text"],
        "use pnpm, not npm\n\nFrom `/work/src/app.rs`, lines 3–5:\n```\nfn load() {}\n```"
    );
    assert_eq!(
        rig.facts::<Steered>(STREAM)[0].text,
        "use pnpm, not npm · showed the agent: lines 3–5 of app.rs"
    );
    assert!(rig.facts::<PromptQueued>(STREAM).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn an_adapter_that_dies_mid_turn_interrupts_the_turn_and_drops_its_ask() {
    let rig = started();
    prompt(&rig, "Create a marker file.");
    let recorded = transcript("rejected-ask");
    let asking = agent_line(&recorded, "session/request_permission");
    let mut player = play(&rig, recorded.through(asking + 1));
    rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    player.finished().unwrap();
    player.process().exit(Some(1));
    let interrupted = rig.wait_for::<TurnInterrupted>(STREAM, |_| true);
    assert_eq!(interrupted.turn, 1);
    let ended = rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(ended.reason, "the agent's process stopped with exit code 1");
    assert_eq!(rig.facts::<PermissionAnswered>(STREAM)[0].chosen, None);
    assert!(rig.facts::<TurnFinished>(STREAM).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_session_the_adapter_refuses_to_start_fails_with_its_reason() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let recorded = transcript("read-file");
    let session = client_id(&recorded, "session/new");
    let mut refused = recorded.through(3);
    refused.lines.push(Line::Agent(json!({
        "jsonrpc": "2.0",
        "id": session,
        "error": {"code": -32603, "message": "Claude Code process exited with code 1"},
    })));
    let mut player = play(&rig, refused);
    let failed = rig.wait_for::<SessionFailed>(STREAM, |_| true);
    player.finished().unwrap();
    assert!(
        failed.reason.contains("exited with code 1"),
        "{}",
        failed.reason
    );
    assert!(!failed.fallback);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_steer_the_adapter_wont_take_waits_as_the_next_turn() {
    let rig = started();
    prompt(&rig, "Run the tests.");
    let mut refused = transcript("steered");
    for line in &mut refused.lines {
        if let Line::Agent(message) = line
            && message["result"]["outcome"] == "injected"
        {
            message["result"] = json!({"outcome": "promptRequired", "reason": "noRunningTurn"});
        }
    }
    let first = client_id(&refused, "session/prompt");
    let finished = refused
        .position(|line| matches!(line, Line::Agent(message) if message["id"] == first && message.get("result").is_some()))
        .expect("the first turn finishes in the recording");
    let mut next = refused.through(finished + 1);
    next.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "next", "method": "session/prompt"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "next", "result": {"stopReason": "end_turn"}})),
    ]);
    let mut player = play(&rig, next);
    rig.wait_for::<TurnStarted>(STREAM, |_| true);
    prompt(&rig, "use pnpm, not npm");
    let second = rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    player.finished().unwrap();
    assert_eq!(second.stop_reason, "end_turn");
    assert!(rig.facts::<Steered>(STREAM).is_empty());
    assert_eq!(
        rig.facts::<PromptQueued>(STREAM),
        [PromptQueued {
            text: "use pnpm, not npm".into()
        }]
    );
    let prompts: Vec<String> = rig
        .facts::<TurnStarted>(STREAM)
        .into_iter()
        .map(|started| started.prompt)
        .collect();
    assert_eq!(prompts, ["Run the tests.", "use pnpm, not npm"]);
}

fn block_started(rig: &Rig, terminal: &str, command: &str) {
    rig.log(
        terminal,
        &BlockStarted {
            command: command.into(),
            cwd: "/work/mozaic".into(),
            styled_command: None,
        },
    );
}

fn block_finished(rig: &Rig, terminal: &str, exit_code: i32, seconds: u64) {
    rig.log(
        terminal,
        &BlockFinished {
            block: None,
            exit_code: Some(exit_code),
            duration_ms: U64(seconds * 1000),
            lines: 3,
            dropped: 0,
            pages: Vec::new(),
        },
    );
}

fn block(rig: &Rig, terminal: &str, command: &str, exit_code: i32, seconds: u64) {
    block_started(rig, terminal, command);
    block_finished(rig, terminal, exit_code, seconds);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_command_claude_ran_in_a_terminal_starts_a_turn_saying_how_it_ended() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let mut recorded = transcript("read-file");
    let called = recorded
        .position(|line| matches!(line, Line::Agent(message) if message["params"]["update"]["sessionUpdate"] == "tool_call"))
        .expect("the recording calls a tool");
    let Line::Agent(read) = &recorded.lines[called] else {
        unreachable!("the position is the agent's line")
    };
    let session = read["params"]["sessionId"].clone();
    recorded.lines.insert(
        called + 1,
        Line::Agent(json!({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": session,
            "update": {
                "sessionUpdate": "tool_call", "toolCallId": "toolu_run", "title": "terminal_run",
                "kind": "other", "status": "pending",
                "rawInput": {"command": "scripts/build-wasm", "terminal": "terminal:b"},
                "_meta": {"claudeCode": {"toolName": "mcp__mozaic-act__terminal_run"}},
            },
        }})),
    );
    recorded.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "told", "method": "session/prompt"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "told", "result": {"stopReason": "end_turn"}})),
    ]);
    let mut player = play(&rig, recorded);
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 1);
    block(&rig, "terminal:b", "ls", 0, 1);
    block_started(&rig, "terminal:b", "scripts/build-wasm");
    let started = rig.wait_for::<CommandStarted>(STREAM, |_| true);
    assert_eq!(
        (
            started.turn,
            started.terminal.as_str(),
            started.command.as_str()
        ),
        (1, "terminal:b", "scripts/build-wasm")
    );
    let listed = serde_json::to_value(rig.query(STREAM, &Running {})).unwrap();
    let entry = &listed[0]["entries"][0];
    assert_eq!(
        (
            &entry["row"]["label"],
            &entry["mark"],
            &entry["actions"][0]["strm"]
        ),
        (
            &json!("scripts/build-wasm"),
            &json!("working"),
            &json!("terminal:b")
        ),
        "a command from a turn that ended stays in the list while it runs"
    );
    block_finished(&rig, "terminal:b", 0, 227);
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    player.finished().unwrap();
    let finished = rig.facts::<CommandFinished>(STREAM);
    assert_eq!(
        (
            finished[0].block,
            finished[0].exit_code,
            finished[0].duration_ms
        ),
        (started.block, Some(0), U64(227_000))
    );
    assert!(rig.query(STREAM, &Running {}).is_empty());
    let prompts: Vec<String> = rig
        .facts::<TurnStarted>(STREAM)
        .into_iter()
        .map(|started| started.prompt)
        .collect();
    assert_eq!(
        prompts,
        [
            "What does hello.txt say?",
            "`scripts/build-wasm` in mozaic finished: exit 0 after 3m 47s"
        ]
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn cancelling_a_turn_answers_its_waiting_ask_as_cancelled() {
    let rig = started();
    prompt(&rig, "Create a marker file.");
    let recorded = transcript("rejected-ask");
    let turn = client_id(&recorded, "session/prompt");
    let asking = agent_line(&recorded, "session/request_permission");
    let permission = match &recorded.lines[asking] {
        Line::Agent(message) => message["id"].clone(),
        Line::Client(_) => unreachable!("agent_line finds the agent's lines"),
    };
    let mut cancelled = recorded.through(asking + 1);
    cancelled.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "method": "session/cancel"})),
        Line::Client(json!({"jsonrpc": "2.0", "id": permission, "result": {"outcome": {"outcome": "cancelled"}}})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": turn, "result": {"stopReason": "cancelled"}})),
    ]);
    let mut player = play(&rig, cancelled);
    rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    assert_eq!(
        rig.request(STREAM, &Cancel {}),
        CancelReply::Ok { value: () }
    );
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "cancelled");
    let turns = rig.query(STREAM, &LastTurns { count: 1 });
    assert_eq!(
        serde_json::to_value(turns[0].tools[0].answered).unwrap(),
        json!("cancelled")
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn clearing_the_terminal_ends_its_session_and_the_next_prompt_starts_a_new_one() {
    let rig = started();
    prompt(&rig, "Create a marker file.");
    let recorded = transcript("rejected-ask");
    let asking = agent_line(&recorded, "session/request_permission");
    let mut player = play(&rig, recorded.through(asking + 1));
    rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    player.finished().unwrap();
    rig.log(
        STREAM,
        &mozaic_terminal::SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/work".into(),
            reason: SessionReason::Cleared,
        },
    );
    let ended = rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(ended.reason, "the terminal was cleared");
    assert!(player.process().killed());
    let interrupted = &rig.facts::<TurnInterrupted>(STREAM)[0];
    assert_eq!(
        (interrupted.turn, interrupted.reason.as_str()),
        (1, "the terminal was cleared")
    );
    assert_eq!(rig.facts::<PermissionAnswered>(STREAM)[0].chosen, None);
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut player = play(&rig, transcript("read-file"));
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.turn, 2);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_piped_command_reaches_the_agent_with_its_output_and_the_turn_keeps_the_attachment() {
    let rig = started();
    let kept = rig.put("block-output", b"error: hello.txt is missing");
    let attachment = Attachment {
        command: "cat hello.txt".into(),
        exit_code: Some(1),
        lines: 1,
        cut: 0,
        output: ContentRef {
            hash: kept.hash,
            bytes: U64(kept.bytes),
        },
    };
    prompt_with(&rig, "What does hello.txt say?", Some(attachment.clone()));
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("session/prompt")[0]["params"]["prompt"][0]["text"],
        "What does hello.txt say?\n\nI ran `cat hello.txt` in /work (exit 1). Its output:\n```\nerror: hello.txt is missing\n```"
    );
    assert_eq!(
        rig.query(STREAM, &LastTurns { count: 1 })[0].attachment,
        Some(attachment)
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_panel_tells_the_agent_where_it_looks_and_the_turn_keeps_its_excerpts() {
    let rig = started();
    let kept = rig.put("excerpt", b"fn load() {}");
    let excerpts = vec![Excerpt {
        path: "/work/src/app.rs".into(),
        first_line: Some(3),
        last_line: Some(5),
        text: Some(ContentRef {
            hash: kept.hash,
            bytes: U64(kept.bytes),
        }),
        source: None,
    }];
    ask(
        &rig,
        &Prompt {
            text: "Make this return a Result".into(),
            cwd: "/work".into(),
            attachment: None,
            excerpts: excerpts.clone(),
        },
    );
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("session/prompt")[0]["params"]["prompt"][0]["text"],
        "Make this return a Result\n\nFrom `/work/src/app.rs`, lines 3–5:\n```\nfn load() {}\n```"
    );
    assert_eq!(
        rig.query(STREAM, &LastTurns { count: 1 })[0].excerpts,
        excerpts
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn copying_one_of_claudes_turns_as_context_copies_all_it_wrote_under_its_prompt() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let turn = &rig.query(STREAM, &LastTurns { count: 1 })[0];
    let turn = Selection {
        panel: STREAM.into(),
        path: None,
        first_line: None,
        last_line: None,
        text: String::new(),
        url: None,
        title: Some(turn.prompt.clone()),
        entry: Some(turn.seq.0.to_string()),
        about: Some(PROVIDERS.into()),
        key: None,
        picture: None,
    };
    let copied = rig.request(
        STREAM,
        &CopyAsContext {
            selection: turn,
            text: String::new(),
        },
    );
    assert_eq!(
        copied,
        CopyAsContextReply::Ok {
            value:
                "From Claude's reply to “What does hello.txt say?”:\n```\nThe file says hello.\n```"
                    .into()
        }
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn copying_what_you_right_clicked_with_nothing_selected_copies_it_by_its_label() {
    let rig = started();
    let clicked = |title: Option<&str>| Selection {
        panel: "workspace:a".into(),
        path: None,
        first_line: None,
        last_line: None,
        text: String::new(),
        url: None,
        title: title.map(Into::into),
        entry: None,
        about: Some("mozaic:attention".into()),
        key: None,
        picture: None,
    };
    let copy = |selection: Selection| {
        rig.request(
            STREAM,
            &CopyAsContext {
                selection,
                text: String::new(),
            },
        )
    };
    assert_eq!(
        copy(clicked(Some("Inbox"))),
        CopyAsContextReply::Ok {
            value: "I'm looking at “Inbox”.".into()
        }
    );
    assert_eq!(
        copy(clicked(None)),
        CopyAsContextReply::Err {
            value: "There's nothing here to point at".into()
        }
    );
}

fn when_shell_moves(choice: &str) -> String {
    format!("[extensions.\"mozaic:agent\"]\nwhen-shell-moves = \"{choice}\"\n")
}

fn want_agent(rig: &Rig, cwd: &str) {
    assert_eq!(
        rig.request(STREAM, &AgentWanted { cwd: cwd.into() }),
        AgentWantedReply::Ok { value: () }
    );
}

fn first_prompt_text(player: &Player) -> Value {
    player.sent("session/prompt")[0]["params"]["prompt"][0]["text"].clone()
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn by_default_a_prompt_from_another_folder_tells_the_agent_where_the_shell_is() {
    let rig = started();
    want_agent(&rig, "/work");
    prompt_in(&rig, "What does hello.txt say?", "/work/app", None);
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        first_prompt_text(&player),
        "The shell is now in /work/app.\n\nWhat does hello.txt say?"
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn set_to_stay_put_a_prompt_from_another_folder_carries_no_note() {
    let rig = started_with(&when_shell_moves("stay-put"));
    want_agent(&rig, "/work");
    prompt_in(&rig, "What does hello.txt say?", "/work/app", None);
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(first_prompt_text(&player), "What does hello.txt say?");
    assert_eq!(rig.facts::<TurnStarted>(STREAM)[0].context_note, None);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn set_to_new_session_a_prompt_from_another_folder_starts_a_session_there() {
    let rig = started_with(&when_shell_moves("new-session"));
    want_agent(&rig, "/work");
    let recorded = transcript("read-file");
    let created = client_id(&recorded, "session/new");
    let ready = recorded
        .position(|line| matches!(line, Line::Agent(message) if message["id"] == created))
        .expect("the recording answers session/new");
    let mut first = play(&rig, recorded.through(ready + 1));
    rig.wait_for::<SessionStarted>(STREAM, |_| true);
    first.finished().unwrap();
    prompt_in(&rig, "What does hello.txt say?", "/work/app", None);
    let ended = rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(ended.reason, "the shell moved to /work/app");
    assert!(first.process().killed());
    let mut second = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    second.finished().unwrap();
    assert_eq!(second.process().cwd, "/work/app");
    assert_eq!(first_prompt_text(&second), "What does hello.txt say?");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn setting_an_option_asks_the_agent_and_its_options_follow_between_turns_too() {
    let rig = started();
    want_agent(&rig, "/work");
    let recorded = transcript("read-file");
    let created = client_id(&recorded, "session/new");
    let ready = recorded
        .position(|line| matches!(line, Line::Agent(message) if message["id"] == created))
        .expect("the recording answers session/new");
    let fast = |on: bool| json!([{"id": "fast", "name": "Fast mode", "type": "boolean", "currentValue": on}]);
    let mut session = recorded.through(ready + 1);
    session.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "set", "method": "session/set_config_option"})),
        Line::Agent(
            json!({"jsonrpc": "2.0", "id": "set", "result": {"configOptions": fast(true)}}),
        ),
        Line::Agent(
            json!({"jsonrpc": "2.0", "method": "session/update", "params": {
                "sessionId": "uuid-3",
                "update": {"sessionUpdate": "config_option_update", "configOptions": fast(false)},
            }}),
        ),
    ]);
    let mut player = play(&rig, session);
    let started = rig.wait_for::<SessionStarted>(STREAM, |_| true);
    let offered: Vec<&str> = started
        .options
        .iter()
        .map(|option| option.id.as_str())
        .collect();
    assert_eq!(offered, ["mode", "model", "effort", "fast"]);
    let reply = rig.request(
        STREAM,
        &SetOption {
            id: "fast".into(),
            value: ConfigSet::Boolean { value: true },
        },
    );
    assert_eq!(reply, SetOptionReply::Ok { value: () });
    rig.wait_for::<OptionsChanged>(STREAM, |changed| {
        changed.options[0].value == ConfigValue::Boolean { value: false }
    });
    player.finished().unwrap();
    let sent = &player.sent("session/set_config_option")[0]["params"];
    assert_eq!(
        (&sent["configId"], &sent["type"], &sent["value"]),
        (&json!("fast"), &json!("boolean"), &json!(true))
    );
    let changes: Vec<ConfigValue> = rig
        .facts::<OptionsChanged>(STREAM)
        .into_iter()
        .map(|changed| changed.options[0].value.clone())
        .collect();
    assert_eq!(
        changes,
        [
            ConfigValue::Boolean { value: true },
            ConfigValue::Boolean { value: false }
        ]
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_turn_leaves_the_sessions_context_use_and_cost() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let mut player = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let session = rig
        .query(STREAM, &CurrentSession {})
        .expect("the session started");
    assert_eq!(
        serde_json::to_value(session.usage).unwrap(),
        json!({"used": "15", "size": "1000000", "cost": {"amount": 0.00028000000000000003, "currency": "USD"}})
    );
}

fn edit_tool(rig: &Rig) -> mozaic_agent::Tool {
    rig.query(STREAM, &LastTurns { count: 1 })[0]
        .tools
        .iter()
        .find(|tool| tool.kind == "edit")
        .expect("the turn has an edit")
        .clone()
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn an_edit_whose_file_cant_be_read_asks_with_its_snippet_marked_inexact() {
    let rig = started();
    prompt(&rig, "Change the greeting in hello.txt.");
    let recorded = transcript("edit-ask");
    let asking = agent_line(&recorded, "session/request_permission");
    let mut player = play(&rig, recorded.through(asking + 1));
    let asked = rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    player.finished().unwrap();
    let change = &edit_tool(&rig).changes[0];
    assert_eq!(
        (
            change.path.as_str(),
            change.added,
            change.removed,
            change.exact
        ),
        ("/work/hello.txt", 1, 1, false)
    );
    reject(&rig, &asked.ask.ask);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_finished_edit_shows_claudes_own_patch_with_its_line_numbers() {
    let rig = started();
    prompt(&rig, "Change the greeting in hello.txt.");
    let recorded = transcript("edit-ask");
    let turn = client_id(&recorded, "session/prompt");
    let asking = agent_line(&recorded, "session/request_permission");
    let mut finished = recorded.through(asking);
    finished.lines.extend([
        Line::Agent(json!({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "uuid-3",
            "update": {
                "sessionUpdate": "tool_call_update",
                "toolCallId": "toolu_02",
                "_meta": {"claudeCode": {"toolName": "Edit", "toolResponse": {
                    "filePath": "/work/hello.txt",
                    "structuredPatch": [{"oldStart": 7, "oldLines": 1, "newStart": 7, "newLines": 1,
                        "lines": ["-hello from mozaic", "+hello from claude"]}],
                }}},
            },
        }})),
        Line::Agent(json!({"jsonrpc": "2.0", "method": "session/update", "params": {
            "sessionId": "uuid-3",
            "update": {"sessionUpdate": "tool_call_update", "toolCallId": "toolu_02", "status": "completed"},
        }})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": turn, "result": {"stopReason": "end_turn"}})),
    ]);
    let mut player = play(&rig, finished);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let change = &edit_tool(&rig).changes[0];
    assert_eq!((change.added, change.removed, change.exact), (1, 1, true));
    let patch = rig.read(&change.patch.hash);
    assert!(
        patch.contains("@@ -7,1 +7,1 @@\n-hello from mozaic\n+hello from claude"),
        "{patch}"
    );
    assert!(rig.facts::<PermissionAsked>(STREAM).is_empty());
}

fn answer_question(rig: &Rig, question: &str, picked: &[&str], skip: bool) -> AnswerQuestionReply {
    rig.request(
        STREAM,
        &AnswerQuestion {
            question: question.into(),
            picked: picked.iter().map(|label| (*label).to_owned()).collect(),
            other: String::new(),
            skip,
        },
    )
}

fn elicited(recorded: &Transcript) -> (usize, Value) {
    let asking = agent_line(recorded, "elicitation/create");
    match &recorded.lines[asking] {
        Line::Agent(message) => (asking, message["id"].clone()),
        Line::Client(_) => unreachable!("agent_line finds the agent's lines"),
    }
}

fn questions_asked(rig: &Rig) -> Vec<String> {
    rig.wait_for::<QuestionAsked>(STREAM, |asked| asked.question.question == "1-1-1");
    rig.facts::<QuestionAsked>(STREAM)
        .into_iter()
        .map(|asked| asked.question.question)
        .collect()
}

fn change_answer(rig: &Rig, question: &str, picked: &[&str]) -> ChangeAnswerReply {
    rig.request(
        STREAM,
        &ChangeAnswer {
            question: question.into(),
            picked: picked.iter().map(|label| (*label).to_owned()).collect(),
            other: String::new(),
        },
    )
}

fn picked(labels: &[&str]) -> QuestionAnswer {
    QuestionAnswer::Answered(QuestionReply {
        picked: labels.iter().map(|label| (*label).to_owned()).collect(),
        other: None,
    })
}

fn answers(rig: &Rig) -> Vec<(String, QuestionAnswer)> {
    rig.facts::<QuestionAnswered>(STREAM)
        .into_iter()
        .map(|answered| (answered.question, answered.answer))
        .collect()
}

fn answered_then(lines: impl IntoIterator<Item = Line>) -> (Transcript, Value) {
    let mut recorded = transcript("questions");
    let (_, elicitation) = elicited(&recorded);
    let replied = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == elicitation))
        .expect("the recording answers its questions");
    recorded.lines.splice(replied + 1..replied + 1, lines);
    (recorded, elicitation)
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn recorded_questions_wait_one_each_and_dismissing_one_in_the_inbox_leaves_it_waiting() {
    let rig = provided(Rig::new(&[
        "extensions/agent",
        "extensions/terminal",
        "extensions/attention",
    ]));
    prompt(&rig, "Ask me which database and checks to use.");
    let recorded = transcript("questions");
    let (_, elicitation) = elicited(&recorded);
    let mut player = play(&rig, recorded);
    assert_eq!(questions_asked(&rig), ["1-1-0", "1-1-1"]);
    let asked = rig.facts::<QuestionAsked>(STREAM);
    assert_eq!(
        (asked[0].question.header.as_str(), asked[0].question.many),
        ("Database", false)
    );
    assert!(asked[1].question.many);
    assert_eq!(
        answer_question(&rig, "1-1-0", &["Postgres", "SQLite"], false),
        AnswerQuestionReply::Err {
            value: "Pick only one option".into()
        }
    );
    assert_eq!(
        answer_question(&rig, "1-1-0", &["Postgres"], false),
        AnswerQuestionReply::Ok { value: () }
    );
    rig.wait_for::<QuestionAnswered>(STREAM, |answered| answered.question == "1-1-0");
    assert_eq!(
        player.replied(&elicitation),
        None,
        "Claude waits for every answer"
    );
    let key = format!("{STREAM}/1-1-1");
    let dismissed = rig.request(
        ATTENTION,
        &Dismiss {
            source: PROVIDERS.into(),
            key: key.clone(),
        },
    );
    assert_eq!(dismissed, DismissReply::Ok { value: () });
    rig.wait_for::<SignalCleared>(ATTENTION, |cleared| cleared.key == key);
    assert!(
        rig.query(ATTENTION, &Signals {})
            .iter()
            .all(|signal| signal.key != key)
    );
    assert_eq!(
        answer_question(&rig, "1-1-1", &["Lint"], false),
        AnswerQuestionReply::Ok { value: () },
        "a dismissed question still waits in its terminal"
    );
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        answers(&rig),
        [
            ("1-1-0".to_owned(), picked(&["Postgres"])),
            ("1-1-1".to_owned(), picked(&["Lint"])),
        ]
    );
    assert_eq!(
        player.replied(&elicitation).unwrap()["result"],
        json!({"action": "accept", "content": {"question_0": "Postgres", "question_1": ["Lint"]}})
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn answers_change_in_any_order_until_the_last_and_go_back_once_together() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let recorded = transcript("questions");
    let (_, elicitation) = elicited(&recorded);
    let mut player = play(&rig, recorded);
    questions_asked(&rig);
    for labels in [&["Lint"][..], &["Lint", "Tests"], &["Lint", "Tests"]] {
        assert_eq!(
            answer_question(&rig, "1-1-1", labels, false),
            AnswerQuestionReply::Ok { value: () }
        );
    }
    assert_eq!(
        change_answer(&rig, "1-1-1", &["Tests"]),
        ChangeAnswerReply::Ok { value: () },
        "changing one Claude hasn't heard answers it again"
    );
    assert_eq!(
        answer_question(&rig, "1-1-0", &["Postgres"], false),
        AnswerQuestionReply::Ok { value: () }
    );
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        answers(&rig),
        [
            ("1-1-1".to_owned(), picked(&["Lint"])),
            ("1-1-1".to_owned(), picked(&["Lint", "Tests"])),
            ("1-1-1".to_owned(), picked(&["Tests"])),
            ("1-1-0".to_owned(), picked(&["Postgres"])),
        ],
        "answering again with the same answer logs nothing"
    );
    assert_eq!(
        player.replied(&elicitation).unwrap()["result"],
        json!({"action": "accept", "content": {"question_0": "Postgres", "question_1": ["Tests"]}})
    );
    assert_eq!(
        answer_question(&rig, "1-1-1", &["Lint"], false),
        AnswerQuestionReply::Err {
            value: "`1-1-1` isn't waiting for an answer".into()
        }
    );
    assert!(rig.facts::<AnswerChanged>(STREAM).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn changing_an_answer_claude_heard_steers_into_the_running_turn_saying_what_changed() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let (recorded, elicitation) = answered_then([
        Line::Client(json!({"jsonrpc": "2.0", "id": "steer", "method": "_session/steering"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "steer", "result": {"outcome": "injected"}})),
    ]);
    let mut player = play(&rig, recorded);
    questions_asked(&rig);
    answer_question(&rig, "1-1-0", &["Postgres"], false);
    answer_question(&rig, "1-1-1", &["Lint"], false);
    rig.wait_for::<QuestionAnswered>(STREAM, |answered| answered.question == "1-1-1");
    assert_eq!(
        change_answer(&rig, "1-1-0", &["Oracle"]),
        ChangeAnswerReply::Err {
            value: "“Oracle” isn't one of its options".into()
        }
    );
    assert_eq!(
        change_answer(&rig, "1-1-0", &["SQLite"]),
        ChangeAnswerReply::Ok { value: () }
    );
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let note = "I changed my answer to “Database”: SQLite instead of Postgres";
    assert_eq!(
        player.sent("_session/steering")[0]["params"]["prompt"][0]["text"],
        note
    );
    assert_eq!(rig.facts::<Steered>(STREAM)[0].text, note);
    assert_eq!(
        rig.facts::<AnswerChanged>(STREAM),
        [AnswerChanged {
            turn: 1,
            question: "1-1-0".into(),
            answer: QuestionReply {
                picked: vec!["SQLite".into()],
                other: None,
            },
        }]
    );
    assert_eq!(
        player.replied(&elicitation).unwrap()["result"],
        json!({"action": "accept", "content": {"question_0": "Postgres", "question_1": ["Lint"]}})
    );
    let turn = &rig.query(STREAM, &LastTurns { count: 1 })[0];
    assert_eq!(turn.questions[0].answer, Some(picked(&["SQLite"])));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn changing_an_answer_once_the_turn_has_ended_is_the_next_prompt() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let mut recorded = transcript("questions");
    recorded.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "told", "method": "session/prompt"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "told", "result": {"stopReason": "end_turn"}})),
    ]);
    let mut player = play(&rig, recorded);
    questions_asked(&rig);
    answer_question(&rig, "1-1-0", &["Postgres"], false);
    answer_question(&rig, "1-1-1", &["Lint"], false);
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 1);
    assert_eq!(
        change_answer(&rig, "1-1-1", &["Lint"]),
        ChangeAnswerReply::Ok { value: () },
        "the same answer changes nothing"
    );
    assert_eq!(
        change_answer(&rig, "1-1-1", &["Tests"]),
        ChangeAnswerReply::Ok { value: () }
    );
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    player.finished().unwrap();
    let prompts: Vec<String> = rig
        .facts::<TurnStarted>(STREAM)
        .into_iter()
        .map(|started| started.prompt)
        .collect();
    assert_eq!(
        prompts,
        [
            "Ask me which database and checks to use.",
            "I changed my answer to “Checks”: Tests instead of Lint"
        ]
    );
    assert_eq!(rig.facts::<AnswerChanged>(STREAM).len(), 1);
    assert!(rig.facts::<Steered>(STREAM).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn cancelling_a_turn_withdraws_its_waiting_questions() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let recorded = transcript("questions");
    let turn = client_id(&recorded, "session/prompt");
    let (asking, elicitation) = elicited(&recorded);
    let mut cancelled = recorded.through(asking + 1);
    cancelled.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "method": "session/cancel"})),
        Line::Client(json!({"jsonrpc": "2.0", "id": elicitation})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": turn, "result": {"stopReason": "cancelled"}})),
    ]);
    let mut player = play(&rig, cancelled);
    questions_asked(&rig);
    assert_eq!(
        rig.request(STREAM, &Cancel {}),
        CancelReply::Ok { value: () }
    );
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let answers: Vec<QuestionAnswer> = rig
        .facts::<QuestionAnswered>(STREAM)
        .into_iter()
        .map(|answered| answered.answer)
        .collect();
    assert_eq!(
        answers,
        [QuestionAnswer::Cancelled, QuestionAnswer::Cancelled]
    );
    assert_eq!(
        player.replied(&elicitation).unwrap()["result"],
        json!({"action": "cancel"})
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn questions_the_adapter_withdraws_are_cancelled() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let recorded = transcript("questions");
    let (asking, elicitation) = elicited(&recorded);
    let mut withdrawn = recorded.through(asking + 1);
    withdrawn.lines.extend([
        Line::Agent(json!({"jsonrpc": "2.0", "method": "$/cancel_request", "params": {"requestId": elicitation}})),
        Line::Client(json!({"jsonrpc": "2.0", "id": elicitation})),
    ]);
    let mut player = play(&rig, withdrawn);
    questions_asked(&rig);
    rig.wait_for::<QuestionAnswered>(STREAM, |answered| answered.question == "1-1-1");
    player.finished().unwrap();
    assert!(
        rig.facts::<QuestionAnswered>(STREAM)
            .iter()
            .all(|answered| answered.answer == QuestionAnswer::Cancelled)
    );
    assert_eq!(
        answer_question(&rig, "1-1-0", &["Postgres"], false),
        AnswerQuestionReply::Err {
            value: "`1-1-0` isn't waiting for an answer".into()
        }
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_form_that_isnt_claudes_questions_is_refused_as_before() {
    let rig = started();
    prompt(&rig, "Ask me which database and checks to use.");
    let recorded = transcript("questions");
    let (asking, elicitation) = elicited(&recorded);
    let mut other = recorded.through(asking + 1);
    if let Some(Line::Agent(message)) = other.lines.last_mut() {
        message["params"] = json!({
            "mode": "form",
            "sessionId": message["params"]["sessionId"],
            "message": "Opus declined this request. Retry with Sonnet?",
            "requestedSchema": {"type": "object", "properties": {"choice": {
                "type": "string",
                "oneOf": [{"const": "retry_fallback", "title": "Retry with Sonnet"}],
            }}},
        });
    }
    other
        .lines
        .push(Line::Client(json!({"jsonrpc": "2.0", "id": elicitation})));
    let mut player = play(&rig, other);
    player.finished().unwrap();
    assert_eq!(
        player.replied(&elicitation).unwrap()["error"]["code"],
        -32601
    );
    assert!(rig.facts::<QuestionAsked>(STREAM).is_empty());
}

const LONG_TURN_CALLS: usize = 1_000;

fn long_turn(runs: usize, calls: usize, reply: &str) -> Transcript {
    let recorded = transcript("read-file");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let answered = recorded
        .lines
        .iter()
        .find(|line| matches!(line, Line::Agent(message) if message["id"] == prompted))
        .cloned()
        .expect("the recording answers the prompt");
    let update = |update: Value| {
        Line::Agent(json!({"jsonrpc": "2.0", "method": "session/update",
                           "params": {"sessionId": "uuid-3", "update": update}}))
    };
    let mut long = recorded.through(asked + 1);
    for run in 0..runs {
        if run > 0 {
            long.lines
                .push(update(json!({"sessionUpdate": "agent_message_chunk",
                                          "content": {"type": "text", "text": "Next batch."},
                                          "messageId": format!("msg_run_{run}")})));
        }
        long.lines
            .extend((0..calls).flat_map(|call| tool_updates(&update, run * calls + call)));
    }
    long.lines.push(update(json!({"sessionUpdate": "agent_message_chunk",
                                  "content": {"type": "text", "text": reply}, "messageId": "msg_02"})));
    long.lines.push(answered);
    long
}

fn tool_updates(update: &impl Fn(Value) -> Line, call: usize) -> [Line; 3] {
    let id = format!("toolu_{call:05}");
    let meta = json!({"claudeCode": {"toolName": "Bash", "parentToolUseId": "toolu_task"}});
    let command = format!("cargo test -p mozaic-host -- case_{call} --exact 2>&1 | tail -n 20");
    [
        update(
            json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call",
                          "name": "Bash", "rawInput": {}, "status": "pending", "title": "Terminal",
                          "kind": "execute", "content": [], "locations": []}),
        ),
        update(
            json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call_update",
                          "rawInput": {"command": command, "description": "Run one case"},
                          "title": command}),
        ),
        update(
            json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call_update",
                          "status": "completed", "rawOutput": "ok",
                          "content": [{"type": "content", "content": {"type": "text", "text": "ok"}}]}),
        ),
    ]
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_turn_of_thousands_of_tool_updates_and_what_reads_it_back_stay_within_a_tenth_of_the_default_fuel()
 {
    let rig = started_with("[folds.\"mozaic:agent\"]\ncall-fuel = 10_000_000\n");
    rig.log(
        STREAM,
        &mozaic_terminal::SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/work".into(),
            reason: SessionReason::Started,
        },
    );
    prompt(&rig, "Run every case.");
    let mut player = play(&rig, long_turn(1, LONG_TURN_CALLS, "All 1000 cases pass."));
    player.finished().unwrap();
    let finished = until_within(Duration::from_secs(90), "the long turn finishing", || {
        rig.facts::<TurnFinished>(STREAM).pop()
    });
    assert_eq!(finished.stop_reason, "end_turn");
    assert_eq!(rig.facts::<ToolCalled>(STREAM).len(), LONG_TURN_CALLS);
    let RecentPromptsReply::Ok { value: again } = rig.request(STREAM, &RecentPrompts {}) else {
        panic!("⌘P's Ask Claude again was refused");
    };
    let labels: Vec<&str> = again.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(labels, ["Run every case."]);
    let said = rig
        .query(STREAM, &LatestSaid {})
        .expect("the long turn is the latest");
    let copied = rig.request(
        STREAM,
        &CopyAsContext {
            selection: Selection {
                panel: STREAM.into(),
                path: None,
                first_line: None,
                last_line: None,
                text: String::new(),
                url: None,
                title: Some(said.prompt.clone()),
                entry: Some(said.seq.0.to_string()),
                about: Some(PROVIDERS.into()),
                key: None,
                picture: None,
            },
            text: String::new(),
        },
    );
    assert_eq!(
        copied,
        CopyAsContextReply::Ok {
            value: "From Claude's reply to “Run every case.”:\n```\nAll 1000 cases pass.\n```"
                .into()
        }
    );
    player.process().exit(Some(0));
    rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut next = play(&rig, transcript("read-file"));
    let finished = rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    next.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    assert!(rig.facts::<TurnInterrupted>(STREAM).is_empty());
}

const RUNS: usize = 3;
const RUN_UPDATES: usize = 2_000;

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn three_runs_of_thousands_of_tool_updates_draw_as_a_line_each_within_a_tenth_of_the_default_fuel()
{
    let rig = started_with("[folds.\"mozaic:agent\"]\ncall-fuel = 10_000_000\n");
    rig.log(
        STREAM,
        &mozaic_terminal::SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/work".into(),
            reason: SessionReason::Started,
        },
    );
    prompt(&rig, "Run every case, in three batches.");
    let calls = RUN_UPDATES / 3;
    let mut player = play(&rig, long_turn(RUNS, calls, "Every batch passes."));
    player.finished().unwrap();
    let finished = until_within(Duration::from_secs(120), "the long turn finishing", || {
        rig.facts::<TurnFinished>(STREAM).pop()
    });
    assert_eq!(finished.stop_reason, "end_turn");
    assert_eq!(rig.facts::<ToolCalled>(STREAM).len(), RUNS * calls);
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 5 })).unwrap();
    let runs: Vec<(&Value, &Value, &Value)> = items[0]["body"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|block| block["_tag"] == "steps")
        .map(|block| {
            (
                &block["folded"]["summary"],
                &block["folded"]["count"],
                &block["items"],
            )
        })
        .collect();
    let summary = json!(format!("Ran {calls} commands"));
    assert_eq!(runs, [(&summary, &json!(calls), &json!([])); RUNS]);
    let said = rig
        .query(STREAM, &LatestSaid {})
        .expect("the long turn is the latest");
    let opened = rig.query(
        STREAM,
        &RunSteps {
            seq: said.seq,
            run: 2,
        },
    );
    assert_eq!(opened.len(), 100);
    assert_eq!(
        (opened[0].id.as_str(), opened[99].chip.as_str()),
        ("toolu_01898", "✓")
    );
}

const READER: &str = "adcd155fd0672c4c3";
const COUNTER: &str = "a8fa3c3be78567d2c";
const SLEEPER: &str = "af28810038058fa6f";

fn subagent_stream(session_id: &str) -> String {
    format!("subagent:{session_id}")
}

fn subagent_text(rig: &Rig, session_id: &str, part: SubagentPart) -> String {
    let asked = SubagentText {
        strm: subagent_stream(session_id),
        part,
    };
    match rig.request(STREAM, &asked) {
        SubagentTextReply::Ok { value } => value,
        SubagentTextReply::Err { value } => panic!("subagent-text was refused: {value}"),
    }
}

fn agent_update(session_id: &str, update: Value) -> Line {
    Line::Agent(json!({"jsonrpc": "2.0", "method": "session/update",
                       "params": {"sessionId": session_id, "update": update}}))
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn recorded_subagents_run_in_sessions_of_their_own_each_a_row_in_the_parents_turn() {
    let rig = started();
    prompt(&rig, "Start two subagents, one in the background.");
    let mut player = play(&rig, transcript("subagents"));
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    assert!(
        rig.facts::<ToolCalled>(STREAM).is_empty(),
        "the parent's turn holds none of its subagents' tool calls"
    );
    let started: Vec<(String, String, Option<String>, String)> = rig
        .facts::<SubagentStarted>(STREAM)
        .into_iter()
        .map(|started| {
            (
                started.session_id,
                started.title,
                started.role,
                started.strm,
            )
        })
        .collect();
    assert_eq!(
        started,
        [
            (
                READER.to_owned(),
                "Read notes.txt first line".to_owned(),
                Some("general-purpose".to_owned()),
                subagent_stream(READER)
            ),
            (
                COUNTER.to_owned(),
                "Count .txt files in work dir".to_owned(),
                Some("general-purpose".to_owned()),
                subagent_stream(COUNTER)
            ),
        ]
    );
    let reader = subagent_stream(READER);
    assert_eq!(rig.facts::<SubagentBegan>(&reader)[0].parent, STREAM);
    assert_eq!(
        rig.facts::<TurnStarted>(&reader)[0].prompt,
        "Use the Read tool to read the file /work/notes.txt. Reply with its first line only, nothing else."
    );
    assert_eq!(rig.facts::<ToolCalled>(&reader)[0].tool.kind, "read");
    let text: Vec<String> = rig
        .facts::<TextAdded>(&reader)
        .into_iter()
        .map(|added| added.text)
        .collect();
    assert_eq!(text, ["first line of notes"]);
    assert_eq!(
        rig.facts::<TurnFinished>(&reader)[0].stop_reason,
        "end_turn"
    );
    let counter = subagent_stream(COUNTER);
    let tools: Vec<String> = rig
        .facts::<ToolCalled>(&counter)
        .into_iter()
        .map(|called| called.tool.title)
        .collect();
    assert_eq!(
        tools,
        [
            "ToolSearch",
            "find /work -maxdepth 1 -name '*.txt' | wc -l | tr -d ' '"
        ]
    );
    let subagents = rig.query(STREAM, &Subagents {});
    let rows: Vec<(SubagentState, u32, Option<String>)> = subagents
        .iter()
        .map(|subagent| (subagent.state, subagent.tools, subagent.last_tool.clone()))
        .collect();
    assert_eq!(
        rows,
        [
            (SubagentState::Done, 1, Some("Read notes.txt".to_owned())),
            (
                SubagentState::Done,
                2,
                Some("Bash: find /work -maxdepth 1 -name '*.txt' | wc -l | tr -d '…".to_owned())
            ),
        ]
    );
    let items = rig.query(STREAM, &Items { count: 1 });
    let body = serde_json::to_value(&items).unwrap()[0]["body"].clone();
    let chips: Vec<(&Value, &Value)> = body
        .as_array()
        .unwrap()
        .iter()
        .filter(|block| block["one"] == "subagent")
        .map(|row| (&row["items"][0]["title"], &row["items"][0]["chip"]))
        .collect();
    assert_eq!(
        chips,
        [
            (&json!("Read notes.txt first line"), &json!("✓")),
            (&json!("Count .txt files in work dir"), &json!("✓")),
        ]
    );
    assert_eq!(
        subagent_text(&rig, READER, SubagentPart::Reply),
        "first line of notes"
    );
    assert_eq!(subagent_text(&rig, COUNTER, SubagentPart::Reply), "2");
    assert_eq!(
        subagent_text(&rig, COUNTER, SubagentPart::Prompt),
        "Use the Glob tool to find files matching the pattern *.txt in the directory /work. Reply with the count only: a single integer, nothing else."
    );
    assert_eq!(
        subagent_text(&rig, COUNTER, SubagentPart::Tools),
        "✓ ToolSearch\n✓ find /work -maxdepth 1 -name '*.txt' | wc -l | tr -d ' '"
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn stopping_a_subagent_cancels_its_session_alone_and_its_parent_answers() {
    let rig = started();
    prompt(&rig, "Start a subagent that sleeps.");
    let mut player = play(&rig, transcript("stop-subagent"));
    let sleeper = subagent_stream(SLEEPER);
    rig.wait_for::<ToolCalled>(&sleeper, |called| {
        called.tool.title == "sleep 45" && called.tool.id.ends_with("J3n")
    });
    let listed = serde_json::to_value(rig.query(STREAM, &Running {})).unwrap();
    let stop = &listed[0]["entries"][0]["actions"][0];
    assert_eq!(
        (&stop["label"], &stop["request"], &stop["strm"]),
        (
            &json!("Stop"),
            &json!("mozaic:agent/cancel"),
            &json!(sleeper)
        ),
        "the running list's Stop cancels the subagent on its own stream"
    );
    assert_eq!(
        rig.request(stop["strm"].as_str().unwrap(), &Cancel {}),
        CancelReply::Ok { value: () }
    );
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    let cancelled: Vec<Value> = player
        .sent("session/cancel")
        .into_iter()
        .map(|cancel| cancel["params"]["sessionId"].clone())
        .collect();
    assert_eq!(cancelled, [json!(SLEEPER)]);
    let changed = rig.facts::<SubagentChanged>(STREAM);
    assert_eq!(
        (changed[0].state, changed[0].reason.clone()),
        (SubagentState::Stopped, None)
    );
    assert_eq!(
        rig.facts::<TurnFinished>(&sleeper)[0].stop_reason,
        "cancelled"
    );
    assert_eq!(
        rig.request(&sleeper, &Cancel {}),
        CancelReply::Ok { value: () },
        "a stopped subagent's Stop does nothing more"
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn stopping_the_turn_cancels_the_subagents_it_started_too() {
    let rig = started();
    prompt(&rig, "Start a subagent that sleeps.");
    let mut recorded = transcript("stop-subagent");
    let cancel = recorded
        .position(
            |line| matches!(line, Line::Client(message) if message["method"] == "session/cancel"),
        )
        .expect("the recording cancels the subagent");
    recorded.lines.insert(
        cancel,
        Line::Client(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "uuid-1"}})),
    );
    let prompted = client_id(&recorded, "session/prompt");
    for line in &mut recorded.lines {
        if let Line::Agent(message) = line
            && message["id"] == prompted
        {
            message["result"]["stopReason"] = json!("cancelled");
        }
    }
    let mut player = play(&rig, recorded);
    let sleeper = subagent_stream(SLEEPER);
    rig.wait_for::<ToolCalled>(&sleeper, |called| called.tool.id.ends_with("J3n"));
    assert_eq!(
        rig.request(STREAM, &Cancel {}),
        CancelReply::Ok { value: () }
    );
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "cancelled");
    let cancelled: Vec<Value> = player
        .sent("session/cancel")
        .into_iter()
        .map(|cancel| cancel["params"]["sessionId"].clone())
        .collect();
    assert_eq!(cancelled, [json!("uuid-1"), json!(SLEEPER)]);
    assert_eq!(
        rig.query(STREAM, &Subagents {})[0].state,
        SubagentState::Stopped
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_recorded_subagents_ask_waits_on_its_row_in_the_parents_turn_and_its_answer_reaches_the_subagent()
 {
    let rig = started();
    prompt(&rig, "Start two subagents, one in the background.");
    let recorded = transcript("subagent-ask");
    let asking = agent_line(&recorded, "session/request_permission");
    let Line::Agent(request) = &recorded.lines[asking] else {
        unreachable!("agent_line finds the agent's lines")
    };
    let asked = request["id"].clone();
    let mut player = play(&rig, recorded);
    let waiting = rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    let subagents = rig.query(STREAM, &Subagents {});
    let marker = subagents
        .iter()
        .find(|subagent| subagent.session_id == waiting.ask.tool)
        .expect("the ask names its subagent");
    assert_eq!(
        (marker.role.as_deref(), waiting.ask.title.as_str()),
        (Some("Mark it counted"), "general-purpose: touch counted")
    );
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 1 })).unwrap();
    assert_eq!(items[0]["chip"], "waiting");
    let row = items[0]["body"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["items"][0]["id"] == json!(marker.session_id))
        .cloned()
        .expect("the subagent's row");
    assert_eq!(row["items"][0]["chip"], "needs approval");
    assert!(
        row["items"][0]["answers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|answer| answer["sent"]["payload"]
                .as_str()
                .unwrap()
                .contains("reject")),
        "{row}"
    );
    reject(&rig, &waiting.ask.ask);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.replied(&asked).unwrap()["result"],
        json!({"outcome": {"outcome": "selected", "optionId": "reject"}})
    );
    let parents: Vec<String> = rig
        .facts::<ToolCalled>(STREAM)
        .into_iter()
        .map(|called| called.tool.id)
        .collect();
    assert_eq!(parents, ["toolu_reader", "toolu_marker"]);
    let said = |session_id: &str| -> Vec<String> {
        rig.facts::<TextAdded>(&subagent_stream(session_id))
            .into_iter()
            .map(|added| added.text)
            .collect()
    };
    assert_eq!(said("ab3037a19a4fd1a6d"), ["hello from mozaic"]);
    assert_eq!(said(&marker.session_id), ["I wasn't allowed to."]);
    let states: Vec<SubagentState> = rig
        .query(STREAM, &Subagents {})
        .iter()
        .map(|subagent| subagent.state)
        .collect();
    assert_eq!(states, [SubagentState::Done, SubagentState::Done]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_subagents_cost_is_logged_once_each_time_it_changes_and_joins_the_sessions_total() {
    let rig = started();
    prompt(&rig, "Start two subagents, one in the background.");
    let mut recorded = transcript("subagent-ask");
    let asking = agent_line(&recorded, "session/request_permission");
    let last = recorded
        .lines
        .iter()
        .rposition(|line| matches!(line, Line::Agent(message) if message["params"]["update"]["sessionUpdate"] == "usage_update"))
        .expect("the recording ends with a usage update");
    let reading = |amount: f64| {
        agent_update(
            "ab3037a19a4fd1a6d",
            json!({"sessionUpdate": "usage_update", "used": 20, "size": 1_000_000,
                   "cost": {"amount": amount, "currency": "USD"}}),
        )
    };
    let spent = [reading(0.5), reading(0.5), reading(0.75)];
    let at = last.max(asking);
    recorded.lines.splice(at..at, spent);
    let mut player = play(&rig, recorded);
    let waiting = rig.wait_for::<PermissionAsked>(STREAM, |_| true);
    reject(&rig, &waiting.ask.ask);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let costs: Vec<(String, f64)> = rig
        .facts::<SubagentCost>(STREAM)
        .into_iter()
        .map(|spent| (spent.session_id, spent.cost.amount.0))
        .collect();
    assert_eq!(
        costs,
        [
            ("ab3037a19a4fd1a6d".to_owned(), 0.5),
            ("ab3037a19a4fd1a6d".to_owned(), 0.75)
        ]
    );
    let session = rig
        .query(STREAM, &CurrentSession {})
        .expect("the session started");
    let total = session.usage.unwrap().cost.unwrap().amount.0;
    assert!((total - 0.75098).abs() < 1e-9, "{total}");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn an_adapter_that_dies_mid_subagent_stops_the_subagent_with_its_turn_saying_why() {
    let rig = started();
    prompt(&rig, "Start a subagent that sleeps.");
    let recorded = transcript("stop-subagent");
    let cancel = recorded
        .position(
            |line| matches!(line, Line::Client(message) if message["method"] == "session/cancel"),
        )
        .expect("the recording cancels the subagent");
    let mut player = play(&rig, recorded.through(cancel));
    let sleeper = subagent_stream(SLEEPER);
    rig.wait_for::<ToolCalled>(&sleeper, |called| called.tool.id.ends_with("J3n"));
    player.finished().unwrap();
    player.process().exit(Some(1));
    let interrupted = rig.wait_for::<TurnInterrupted>(STREAM, |_| true);
    let subagent = &rig.query(STREAM, &Subagents {})[0];
    assert_eq!(
        (subagent.state, subagent.reason.as_deref()),
        (SubagentState::Stopped, Some(interrupted.reason.as_str()))
    );
    assert_eq!(
        rig.facts::<TurnInterrupted>(&sleeper)[0].reason,
        interrupted.reason
    );
}

fn between_turns() -> Transcript {
    let recorded = transcript("read-file");
    let mut lines = recorded.through(6);
    for update in [
        json!({"sessionUpdate": "tool_call", "toolCallId": "toolu_bg", "name": "Bash",
               "rawInput": {}, "status": "pending", "title": "Bash", "kind": "execute",
               "content": [], "locations": []}),
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "toolu_bg",
               "rawInput": {"command": "make check"}, "title": "make check"}),
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "toolu_bg",
               "status": "completed", "rawOutput": "all passed"}),
        json!({"sessionUpdate": "agent_message_chunk",
               "content": {"type": "text", "text": "The background run passed."},
               "messageId": "msg_bg"}),
    ] {
        lines.lines.push(agent_update("uuid-3", update));
    }
    lines
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_tool_call_in_a_turn_mozaic_didnt_start_is_recorded_in_a_turn_of_its_own_that_ends_when_it_goes_quiet()
 {
    let rig = started();
    want_agent(&rig, "/work");
    let mut player = play(&rig, between_turns());
    let called = rig.wait_for::<ToolCalled>(STREAM, |_| true);
    let opened = rig.wait_for::<TurnOpened>(STREAM, |_| true);
    assert_eq!(
        (called.turn, called.tool.id.as_str()),
        (opened.turn, "toolu_bg")
    );
    let finished = rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == opened.turn);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    let said: String = rig
        .facts::<TextAdded>(STREAM)
        .into_iter()
        .filter(|added| added.turn == opened.turn)
        .map(|added| added.text)
        .collect();
    assert_eq!(said, "The background run passed.");
    let turns = rig.query(STREAM, &LastTurns { count: 1 });
    assert_eq!(
        (
            turns[0].turn,
            turns[0].tools[0].id.as_str(),
            turns[0].tools[0].status.as_str()
        ),
        (opened.turn, "toolu_bg", "completed")
    );
}

fn about(line: &Line, session_id: &str) -> bool {
    let Line::Agent(message) = line else {
        return false;
    };
    let update = &message["params"]["update"];
    [
        &message["params"]["sessionId"],
        &update["sessionId"],
        &update["recipientSessionId"],
        &update["senderSessionId"],
    ]
    .into_iter()
    .any(|id| id == session_id)
}

fn on_its_own() -> Transcript {
    let recorded = transcript("subagents");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let prompt = recorded.lines[asked].clone();
    let answered = recorded
        .lines
        .iter()
        .find(|line| matches!(line, Line::Agent(message) if message["id"] == prompted))
        .cloned()
        .expect("the recording answers the prompt");
    let counter: Vec<Line> = recorded
        .lines
        .iter()
        .filter(|line| about(line, COUNTER))
        .cloned()
        .collect();
    let bash = counter
        .iter()
        .position(|line| matches!(line, Line::Agent(message) if message["params"]["update"]["name"] == "Bash"))
        .expect("the counter runs a command");
    let mut lines = recorded.through(asked);
    lines.lines.extend_from_slice(&counter[..bash]);
    lines.lines.push(prompt);
    lines.lines.push(agent_update(
        "uuid-1",
        json!({"sessionUpdate": "agent_message_chunk",
               "content": {"type": "text", "text": "notes.txt starts with its first line."},
               "messageId": "msg_own"}),
    ));
    lines.lines.push(answered);
    lines.lines.extend_from_slice(&counter[bash..]);
    lines
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_subagent_claude_starts_with_no_turn_running_gets_a_turn_to_hold_its_row_that_outlives_a_prompts_turn()
 {
    let rig = started();
    want_agent(&rig, "/work");
    let mut player = play(&rig, on_its_own());
    let started = rig.wait_for::<SubagentStarted>(STREAM, |_| true);
    let opened = rig.facts::<TurnOpened>(STREAM);
    assert_eq!(
        (opened.len(), started.turn, started.session_id.as_str()),
        (1, opened[0].turn, COUNTER)
    );
    let counter = subagent_stream(COUNTER);
    rig.wait_for::<ToolCalled>(&counter, |_| true);
    assert_eq!(prompt(&rig, "What does notes.txt say?"), Prompted::Started);
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == opened[0].turn);
    player.finished().unwrap();
    let finished: Vec<(u32, String)> = rig
        .facts::<TurnFinished>(STREAM)
        .into_iter()
        .map(|finished| (finished.turn, finished.stop_reason))
        .collect();
    assert_eq!(
        finished,
        [
            (opened[0].turn + 1, "end_turn".to_owned()),
            (opened[0].turn, "end_turn".to_owned())
        ],
        "the prompt's turn ends first, and the turn holding the subagent once it's done"
    );
    let started: Vec<String> = rig
        .facts::<SubagentStarted>(STREAM)
        .into_iter()
        .map(|started| started.session_id)
        .collect();
    assert!(
        rig.facts::<SubagentProgressed>(STREAM)
            .iter()
            .all(|progressed| started.contains(&progressed.session_id)),
        "no progress arrives without its row"
    );
    let turns = rig.query(STREAM, &LastTurns { count: 2 });
    let row = &turns[0].subagents[0];
    assert_eq!(
        (turns[0].prompt.as_str(), row.state, row.tools),
        ("", SubagentState::Done, 2)
    );
    assert!(turns[1].subagents.is_empty());
    assert!(
        rig.facts::<TurnInterrupted>(&counter).is_empty(),
        "the prompt's turn ending doesn't cut the subagent off"
    );
    assert_eq!(
        rig.facts::<TurnFinished>(&counter)[0].stop_reason,
        "end_turn"
    );
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 2 })).unwrap();
    assert_eq!(
        (&items[0]["title"], &items[1]["title"]),
        (&json!("On its own"), &json!("What does notes.txt say?"))
    );
}

const SUBAGENTS: usize = 3;
const SUBAGENT_UPDATES: usize = 2_000;

fn subagents_turn(updates: usize) -> Transcript {
    let recorded = transcript("subagents");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let answered = recorded
        .lines
        .iter()
        .find(|line| matches!(line, Line::Agent(message) if message["id"] == prompted))
        .cloned()
        .expect("the recording answers the prompt");
    let mut long = recorded.through(asked + 1);
    let children: Vec<String> = (0..SUBAGENTS).map(|at| format!("a{at:016x}")).collect();
    for child in &children {
        long.lines.extend([
            agent_update(
                "uuid-1",
                json!({"sessionUpdate": "subagent_update", "sessionId": child,
                       "title": format!("Run {child}'s cases"), "description": "general-purpose",
                       "capabilities": {"cancel": {}}, "state": {"state": "running"}}),
            ),
            agent_update(
                child,
                json!({"sessionUpdate": "session_message", "messageId": format!("toolu_{child}"),
                       "senderSessionId": "uuid-1", "recipientSessionId": child,
                       "content": [{"type": "text", "text": "Run every case."}]}),
            ),
        ]);
    }
    for call in 0..updates / 3 {
        for child in &children {
            let id = format!("toolu_{child}_{call:05}");
            let meta = json!({"claudeCode": {"toolName": "Bash", "parentToolUseId": format!("toolu_{child}")}});
            let command =
                format!("cargo test -p mozaic-host -- case_{call} --exact 2>&1 | tail -n 20");
            long.lines.extend([
                agent_update(
                    child,
                    json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call",
                           "name": "Bash", "rawInput": {}, "status": "pending", "title": "Terminal",
                           "kind": "execute", "content": [], "locations": []}),
                ),
                agent_update(
                    child,
                    json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call_update",
                           "rawInput": {"command": command, "description": "Run one case"},
                           "title": command}),
                ),
                agent_update(
                    child,
                    json!({"_meta": meta, "toolCallId": id, "sessionUpdate": "tool_call_update",
                           "status": "completed", "rawOutput": "ok",
                           "content": [{"type": "content", "content": {"type": "text", "text": "ok"}}]}),
                ),
            ]);
        }
    }
    for child in &children {
        long.lines.extend([
            agent_update(
                "uuid-1",
                json!({"sessionUpdate": "session_message", "messageId": format!("toolu_{child}_reply"),
                       "senderSessionId": child, "recipientSessionId": "uuid-1",
                       "content": [{"type": "text", "text": "Every case passes."}]}),
            ),
            agent_update(
                "uuid-1",
                json!({"sessionUpdate": "subagent_update", "sessionId": child,
                       "state": {"state": "idle", "stopReason": "end_turn"}}),
            ),
        ]);
    }
    long.lines.push(agent_update(
        "uuid-1",
        json!({"sessionUpdate": "agent_message_chunk",
               "content": {"type": "text", "text": "All three report every case passing."}}),
    ));
    long.lines.push(answered);
    long
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn three_subagents_making_thousands_of_tool_updates_stay_within_a_tenth_of_the_default_fuel() {
    let rig = started_with("[folds.\"mozaic:agent\"]\ncall-fuel = 10_000_000\n");
    rig.log(
        STREAM,
        &mozaic_terminal::SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/work".into(),
            reason: SessionReason::Started,
        },
    );
    prompt(&rig, "Run every case, split three ways.");
    let began = Instant::now();
    let mut player = play(&rig, subagents_turn(SUBAGENT_UPDATES));
    player.finished().unwrap();
    let finished = until_within(Duration::from_secs(120), "the long turn finishing", || {
        rig.facts::<TurnFinished>(STREAM).pop()
    });
    assert_eq!(finished.stop_reason, "end_turn");
    assert!(rig.facts::<ToolCalled>(STREAM).is_empty());
    assert!(rig.facts::<ToolUpdated>(STREAM).is_empty());
    let calls = SUBAGENT_UPDATES / 3;
    let subagents = rig.query(STREAM, &Subagents {});
    assert_eq!(subagents.len(), SUBAGENTS);
    for subagent in &subagents {
        assert_eq!(
            (subagent.state, subagent.tools as usize),
            (SubagentState::Done, calls)
        );
        assert_eq!(rig.facts::<ToolCalled>(&subagent.strm).len(), calls);
    }
    let seconds = usize::try_from(began.elapsed().as_secs()).unwrap_or(usize::MAX);
    let progressed = rig.facts::<SubagentProgressed>(STREAM).len();
    assert!(
        progressed <= SUBAGENTS * (seconds + 2),
        "progress is at most once a second for each subagent, but {progressed} were logged in {seconds} s"
    );
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 5 })).unwrap();
    assert_eq!(items[0]["chip"], "✓");
    let tools = subagent_text(
        &rig,
        subagents[0].strm.trim_start_matches("subagent:"),
        SubagentPart::Tools,
    );
    assert_eq!(tools.lines().count(), 500);
    let RecentPromptsReply::Ok { value: again } = rig.request(STREAM, &RecentPrompts {}) else {
        panic!("⌘P's Ask Claude again was refused");
    };
    assert_eq!(again.len(), 1);
}

const ACCOUNT: &str = "mozaic:agent";
const ATTENTION: &str = "mozaic:attention";
const DETROIT: &str = "-0500";
const SECONDS_UNTIL_A_RESET_IS_DUE: u64 = 8;
const RESET_GRACE_SECONDS: u64 = 60;

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

struct Resets {
    five_hour: u64,
    week: u64,
}

impl Resets {
    fn ahead() -> Self {
        Self::at(now_seconds() + 2 * 3_600)
    }

    fn at(five_hour: u64) -> Self {
        Resets {
            five_hour,
            week: now_seconds() + 4 * 86_400,
        }
    }

    fn info(&self, five_hour: f64, status: &str) -> Value {
        json!({
            "status": status, "resetsAt": self.five_hour, "rateLimitType": "five_hour",
            "overageStatus": "rejected", "overageDisabledReason": "out_of_credits", "isUsingOverage": false,
            "unifiedWindows": {
                "five_hour": {"utilization": five_hour, "resetsAt": self.five_hour, "status": status},
                "seven_day": {"utilization": 0.28, "resetsAt": self.week, "status": "allowed"},
            },
        })
    }

    fn reading(&self, session_id: &str, five_hour: f64) -> Line {
        agent_update(
            session_id,
            json!({"sessionUpdate": "usage_update", "used": 32668, "size": 1_000_000,
                   "_meta": {"_claude/rateLimit": self.info(five_hour, "allowed"),
                             "_claude/model": "claude-haiku-5-5"}}),
        )
    }
}

fn with_readings(readings: Vec<Line>) -> Transcript {
    let mut recorded = transcript("read-file");
    let prompted = client_id(&recorded, "session/prompt");
    let answered = recorded
        .position(|line| matches!(line, Line::Agent(message) if message["id"] == prompted && message.get("result").is_some()))
        .expect("the recording answers the prompt");
    for (at, line) in readings.into_iter().enumerate() {
        recorded.lines.insert(answered + at, line);
    }
    recorded
}

fn refused_turn(resets: &Resets) -> Transcript {
    let recorded = transcript("read-file");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let mut refused = recorded.through(asked + 1);
    let words = "You've hit your limit · resets 2:30pm (America/Detroit)";
    refused.lines.extend([
        agent_update(
            "uuid-3",
            json!({"sessionUpdate": "agent_message_chunk",
                   "content": {"type": "text", "text": words}, "messageId": "msg_01"}),
        ),
        Line::Agent(json!({"jsonrpc": "2.0", "id": prompted, "error": {
            "code": -32603,
            "message": format!("Internal error: {words}"),
            "data": {"errorKind": "rate_limit", "rateLimit": resets.info(1.0, "rejected")},
        }})),
    ]);
    refused
}

fn prompt_on(rig: &Rig, stream: &str, text: &str) {
    let asked = Prompt {
        text: text.into(),
        cwd: "/work".into(),
        attachment: None,
        excerpts: Vec::new(),
    };
    assert!(matches!(
        rig.request(stream, &asked),
        PromptReply::Ok { .. }
    ));
}

fn clock(rig: &Rig) {
    let date = rig.spawned();
    assert_eq!(date.program, "date");
    date.send_line(DETROIT);
    date.exit(Some(0));
}

fn read(rig: &Rig, window: LimitWindow, used: u8) -> UsageLimit {
    rig.wait_for::<LimitRead>(ACCOUNT, |read| {
        read.limit.window == window && read.limit.used == Some(used)
    })
    .limit
}

fn status(rig: &Rig) -> mozaic_ui::Item {
    rig.query(ACCOUNT, &UsageStatus {})
        .expect("the usage button always has a status")
}

fn with_attention(settings: &str) -> Rig {
    provided(Rig::with_settings(
        &[
            "extensions/agent",
            "extensions/terminal",
            "extensions/attention",
        ],
        settings,
    ))
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn readings_from_two_terminals_make_one_account_view_where_the_highest_for_a_reset_time_wins() {
    let rig = started();
    let resets = Resets::ahead();
    prompt_on(&rig, STREAM, "What does hello.txt say?");
    let mut first = play(&rig, with_readings(vec![resets.reading("uuid-3", 0.36)]));
    clock(&rig);
    clock(&rig);
    let five_hour = read(&rig, LimitWindow::FiveHour, 36);
    read(&rig, LimitWindow::SevenDay, 28);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    first.finished().unwrap();
    prompt_on(&rig, "terminal:b", "What does hello.txt say?");
    let mut second = play(
        &rig,
        with_readings(vec![
            resets.reading("uuid-3", 0.33),
            resets.reading("uuid-3", 0.40),
        ]),
    );
    let higher = read(&rig, LimitWindow::FiveHour, 40);
    rig.wait_for::<TurnFinished>("terminal:b", |_| true);
    second.finished().unwrap();
    assert_eq!(
        (five_hour.terminal.as_str(), higher.terminal.as_str()),
        (STREAM, "terminal:b")
    );
    assert_eq!(five_hour.resets, higher.resets);
    assert_eq!(five_hour.resets_at, Some(U64(resets.five_hour * 1000)));
    let logged: Vec<(LimitWindow, Option<u8>)> = rig
        .facts::<LimitRead>(ACCOUNT)
        .into_iter()
        .map(|read| (read.limit.window, read.limit.used))
        .collect();
    assert_eq!(
        logged,
        [
            (LimitWindow::FiveHour, Some(36)),
            (LimitWindow::SevenDay, Some(28)),
            (LimitWindow::FiveHour, Some(40)),
        ]
    );
    let shown = status(&rig);
    assert_eq!((shown.text.as_str(), shown.tone), ("", None));
    assert!(
        shown
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("Claude usage: 5-hour limit 40%, resets ")),
        "{shown:?}"
    );
    assert_eq!(rig.query(ACCOUNT, &UsageLimits {}).len(), 2);
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn passing_each_warning_puts_one_signal_in_the_inbox_that_notifies_once_per_crossing() {
    let rig = with_attention(
        "[extensions.\"mozaic:agent\".usage-warnings]\nwarn-at = 10\nwarn-again-at = 90\ninbox = true\n",
    );
    let resets = Resets::ahead();
    prompt(&rig, "What does hello.txt say?");
    let mut player = play(
        &rig,
        with_readings(vec![
            resets.reading("uuid-3", 0.41),
            resets.reading("uuid-3", 0.50),
            resets.reading("uuid-3", 0.91),
        ]),
    );
    clock(&rig);
    clock(&rig);
    let again = read(&rig, LimitWindow::FiveHour, 91);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(again.warned, Some(LimitWarning::Again));
    let resets_at = again.resets.clone().unwrap();
    let titled = |used: u8| format!("Claude's 5-hour limit is {used}% used · resets {resets_at}");
    let signals = until_within(Duration::from_secs(10), "the 91% warning", || {
        let signals = rig.query(ATTENTION, &Signals {});
        signals
            .iter()
            .any(|signal| signal.title == titled(91))
            .then_some(signals)
    });
    let mut usage: Vec<_> = signals
        .iter()
        .filter(|signal| signal.key.starts_with("usage/"))
        .map(|signal| (signal.key.as_str(), signal.severity, signal.panel.clone()))
        .collect();
    usage.sort_by_key(|(key, ..)| *key);
    assert_eq!(
        usage,
        [
            ("usage/five-hour", Severity::Info, None),
            ("usage/seven-day", Severity::Info, None)
        ]
    );
    let notified: Vec<String> = rig
        .notified()
        .into_iter()
        .map(|(_, title, _)| title)
        .filter(|title| title.contains("5-hour limit"))
        .collect();
    assert_eq!(notified, [titled(41), titled(91)]);
    let shown = status(&rig);
    assert_eq!(
        (shown.text.as_str(), shown.tone),
        ("91%", Some(mozaic_ui::Tone::Bad))
    );
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn a_turn_the_limit_refuses_ends_naming_the_limit_and_its_reset_and_reaches_it_for_the_account() {
    let rig = with_attention("");
    let resets = Resets::ahead();
    prompt(&rig, "What does hello.txt say?");
    let mut player = play(&rig, refused_turn(&resets));
    clock(&rig);
    clock(&rig);
    let interrupted = rig.wait_for::<TurnInterrupted>(STREAM, |_| true);
    player.finished().unwrap();
    let reached = rig
        .wait_for::<LimitRead>(ACCOUNT, |read| read.limit.window == LimitWindow::FiveHour)
        .limit;
    assert_eq!(reached.status, LimitStatus::Reached);
    let when = reached.resets.clone().unwrap();
    assert_eq!(
        interrupted.reason,
        format!("5-hour limit reached · resets {when}")
    );
    let shown = status(&rig);
    assert_eq!(
        (shown.text.as_str(), shown.tone),
        ("100%", Some(mozaic_ui::Tone::Bad))
    );
    let title = format!("Claude's 5-hour limit is reached · resets {when}");
    let signal = until_within(Duration::from_secs(10), "the limit's signal", || {
        rig.query(ATTENTION, &Signals {})
            .into_iter()
            .find(|signal| signal.key == "usage/five-hour")
    });
    assert_eq!((signal.title, signal.severity), (title, Severity::Bad));
    let text: String = rig
        .facts::<TextAdded>(STREAM)
        .into_iter()
        .map(|added| added.text)
        .collect();
    assert!(text.starts_with("You've hit your limit"), "{text}");
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn a_plain_rate_limit_isnt_a_reached_limit() {
    let rig = started();
    let resets = Resets::ahead();
    prompt(&rig, "What does hello.txt say?");
    let mut refused = refused_turn(&resets);
    if let Some(Line::Agent(message)) = refused.lines.last_mut() {
        message["error"]["message"] = json!("Internal error: API Error: 429 rate_limit_error");
        message["error"]["data"]["rateLimit"] = resets.info(0.4, "allowed");
    }
    let mut player = play(&rig, refused);
    let interrupted = rig.wait_for::<TurnInterrupted>(STREAM, |_| true);
    player.finished().unwrap();
    assert!(
        interrupted
            .reason
            .starts_with("Internal error: API Error: 429"),
        "{}",
        interrupted.reason
    );
    assert!(rig.facts::<LimitRead>(ACCOUNT).is_empty());
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn a_limit_resets_a_minute_after_its_reset_time_clearing_its_signal() {
    let rig = with_attention("");
    let resets = Resets::at(now_seconds() + SECONDS_UNTIL_A_RESET_IS_DUE - RESET_GRACE_SECONDS);
    prompt(&rig, "What does hello.txt say?");
    let mut player = play(&rig, with_readings(vec![resets.reading("uuid-3", 0.80)]));
    clock(&rig);
    clock(&rig);
    read(&rig, LimitWindow::FiveHour, 80);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let reset = until_within(Duration::from_secs(30), "the limit to reset", || {
        rig.facts::<LimitReset>(ACCOUNT).into_iter().next()
    });
    assert_eq!(reset.window, LimitWindow::FiveHour);
    until_within(Duration::from_secs(10), "the warning to clear", || {
        rig.query(ATTENTION, &Signals {})
            .iter()
            .all(|signal| signal.key != "usage/five-hour")
            .then_some(())
    });
    let shown = status(&rig);
    assert_eq!((shown.text.as_str(), shown.tone), ("", None));
    let limits = rig.query(ACCOUNT, &UsageLimits {});
    assert_eq!(
        limits.iter().map(|limit| limit.window).collect::<Vec<_>>(),
        [LimitWindow::SevenDay]
    );
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_subagents_reading_counts_for_the_account_as_its_parents_terminal() {
    let rig = started();
    let resets = Resets::ahead();
    prompt(&rig, "Start two subagents, one in the background.");
    let mut recorded = transcript("subagents");
    let first = recorded
        .position(
            |line| matches!(line, Line::Agent(message) if message["params"]["sessionId"] == READER),
        )
        .expect("the recording has the reader's updates");
    recorded.lines.insert(first, resets.reading(READER, 0.52));
    let mut player = play(&rig, recorded);
    clock(&rig);
    clock(&rig);
    let read = read(&rig, LimitWindow::FiveHour, 52);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(read.terminal, STREAM);
}

const CARRY_ON_AFTER_ONE_SECOND: &str = "[extensions.\"mozaic:agent\"]\ncarry-on-after = 1\n";
const PAST_THE_COUNTDOWN: Duration = Duration::from_secs(2);

fn cut_off_rig(queued: Option<&str>) -> Rig {
    cut_off_rig_with(CARRY_ON_AFTER_ONE_SECOND, queued)
}

fn cut_off_rig_with(settings: &str, queued: Option<&str>) -> Rig {
    cut_off_in(started_with(settings), queued)
}

fn cut_off_in(rig: Rig, queued: Option<&str>) -> Rig {
    rig.log(
        STREAM,
        &SessionStarted {
            provider: "claude".into(),
            session_id: "s1".into(),
            cwd: "/work".into(),
            agent_version: "2.1.308".into(),
            adapter_version: Some("0.94.0".into()),
            mode: Some("default".into()),
            modes: vec!["default".into()],
            steering: true,
            options: Vec::new(),
            place: None,
        },
    );
    rig.log(
        STREAM,
        &TurnStarted {
            turn: 1,
            prompt: "Run the window's tests".into(),
            cwd: "/work".into(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
        },
    );
    rig.log(
        STREAM,
        &TextAdded {
            turn: 1,
            text: "Running them now.".into(),
        },
    );
    if let Some(text) = queued {
        rig.log(STREAM, &PromptQueued { text: text.into() });
    }
    rig
}

fn restarted(rig: &Rig) {
    let reply = rig.request(STREAM, &ResumeWanted {});
    assert!(matches!(reply, mozaic_agent::ResumeWantedReply::Ok { .. }));
    let date = rig.spawned();
    assert_eq!(date.program, "date");
    date.send_line("+0000");
    date.exit(Some(0));
}

fn setup() -> Transcript {
    transcript("read-file").through(2)
}

fn resumed(mut lines: Transcript) -> Transcript {
    lines.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "r1", "method": "session/resume"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "r1", "result": {
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Manual"}]},
            "configOptions": [],
        }})),
    ]);
    lines
}

fn carrying_on(mut lines: Transcript, id: &str) -> Transcript {
    lines.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": id, "method": "session/prompt"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}})),
    ]);
    lines
}

fn prompts_sent(player: &Player) -> Vec<String> {
    player
        .sent("session/prompt")
        .iter()
        .map(|sent| {
            sent["params"]["prompt"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

fn item_buttons(rig: &Rig) -> Vec<Value> {
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 10 })).unwrap();
    items[0]["buttons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|button| button["label"].clone())
        .collect()
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_restart_mid_turn_carries_on_after_the_countdown_with_why_when_and_what_stopped() {
    let rig = cut_off_rig(None);
    restarted(&rig);
    let mut player = play(&rig, carrying_on(resumed(setup()), "p1"));
    let restarted = rig.wait_for::<SessionRestarted>(STREAM, |_| true);
    assert_eq!(
        (restarted.turn, restarted.reason.as_str()),
        (1, "Mozaic started")
    );
    let interrupted = rig.wait_for::<TurnInterrupted>(STREAM, |_| true);
    assert_eq!(interrupted.reason, "cut off when Mozaic restarted");
    let planned = rig.wait_for::<CarryOnPlanned>(STREAM, |_| true);
    assert_eq!(planned.turn, 1);
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("claude has a session");
    assert_eq!(
        (line.label.as_str(), line.reason.as_deref(), line.counts_to),
        ("Restarted", Some("Mozaic restarted"), Some(planned.send_at))
    );
    rig.wait_for::<CarryOnSent>(STREAM, |_| true);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let told = prompts_sent(&player);
    assert_eq!(told.len(), 1);
    assert!(
        told[0].starts_with("Your session was restarted at "),
        "{}",
        told[0]
    );
    assert!(told[0].contains("because Mozaic itself restarted"));
    assert!(told[0].ends_with("Carry on where you left off."));
    let started = rig.facts::<TurnStarted>(STREAM);
    assert_eq!(started.len(), 2);
    assert_eq!(started[1].prompt, told[0]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn cancelling_the_countdown_leaves_continue_on_the_cut_off_turn_and_sends_nothing() {
    let rig = cut_off_rig(None);
    restarted(&rig);
    let mut player = play(&rig, resumed(setup()));
    rig.wait_for::<CarryOnPlanned>(STREAM, |_| true);
    player.finished().unwrap();
    let reply = rig.request(STREAM, &CancelCarryOn { turn: 1 });
    assert!(matches!(reply, mozaic_agent::CancelCarryOnReply::Ok { .. }));
    assert_eq!(item_buttons(&rig), [json!("Continue")]);
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("claude has a session");
    assert_eq!((line.label.as_str(), line.counts_to), ("Stopped", None));
    std::thread::sleep(PAST_THE_COUNTDOWN);
    assert!(rig.facts::<CarryOnSent>(STREAM).is_empty());
    assert!(prompts_sent(&player).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_setting_that_is_off_offers_continue_and_never_plans_a_carry_on() {
    let rig = cut_off_rig_with(
        "[extensions.\"mozaic:agent\"]\ncarry-on-after = 1\ncarry-on-a-cut-off-turn = false\n",
        None,
    );
    restarted(&rig);
    let mut player = play(&rig, resumed(setup()));
    rig.wait_for::<SessionStarted>(STREAM, |_| true);
    player.finished().unwrap();
    std::thread::sleep(PAST_THE_COUNTDOWN);
    assert!(rig.facts::<CarryOnPlanned>(STREAM).is_empty());
    assert_eq!(item_buttons(&rig), [json!("Continue")]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn prompts_queued_behind_the_cut_off_turn_go_after_the_carry_on() {
    let rig = cut_off_rig(Some("and the changelog"));
    restarted(&rig);
    let both = carrying_on(carrying_on(resumed(setup()), "p1"), "p2");
    let mut player = play(&rig, both);
    rig.wait_for::<CarryOnSent>(STREAM, |_| true);
    until_within(Duration::from_secs(20), "both prompts finishing", || {
        (rig.facts::<TurnFinished>(STREAM).len() == 2).then_some(())
    });
    player.finished().unwrap();
    let told = prompts_sent(&player);
    assert_eq!(told.len(), 2);
    assert!(told[0].starts_with("Your session was restarted at "));
    assert_eq!(told[1], "and the changelog");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_conversation_that_cant_resume_shows_the_banner_and_continue_starts_a_new_one_told_what_happened()
 {
    let rig = cut_off_rig(None);
    restarted(&rig);
    let mut lines = setup();
    lines.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "r1", "method": "session/resume"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "r1",
            "error": {"code": -32603, "message": "no such session"}})),
        Line::Client(json!({"jsonrpc": "2.0", "id": "n1", "method": "session/new"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "n1", "result": {
            "sessionId": "s2",
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Manual"}]},
        }})),
    ]);
    let mut player = play(&rig, carrying_on(lines, "p1"));
    let lost = rig.wait_for::<SessionLost>(STREAM, |_| true);
    assert!(lost.reason.contains("no such session"), "{}", lost.reason);
    rig.wait_for::<SessionStarted>(STREAM, |started| started.session_id == "s2");
    std::thread::sleep(PAST_THE_COUNTDOWN);
    assert!(rig.facts::<CarryOnPlanned>(STREAM).is_empty());
    let items = serde_json::to_value(rig.query(STREAM, &Items { count: 10 })).unwrap();
    let banner = items[0]["body"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(banner["title"], "Claude's conversation couldn't be resumed");
    let reply = rig.request(STREAM, &CarryOnNow { turn: 1 });
    assert!(matches!(reply, mozaic_agent::CarryOnNowReply::Ok { .. }));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    let told = prompts_sent(&player);
    assert!(
        told[0].contains("You were asked: “Run the window's tests”."),
        "{}",
        told[0]
    );
    assert!(told[0].ends_with("Carry on from there."));
}

const WORKSPACES: &str = "mozaic:workspace";

fn watched(settings: &str) -> Rig {
    let rig = provided(Rig::with_settings(
        &[
            "extensions/agent",
            "extensions/terminal",
            "extensions/workspace",
        ],
        settings,
    ));
    rig.log(
        WORKSPACES,
        &WorkspaceCreated {
            workspace: "w1".into(),
            name: "Build".into(),
            glyph: "B".into(),
            color: "blue".into(),
        },
    );
    rig.log(
        WORKSPACES,
        &PanelAdded {
            workspace: "w1".into(),
            panel: Panel {
                panel: STREAM.into(),
                kind: mozaic_terminal::PACKAGE.into(),
            },
        },
    );
    rig
}

fn session_in(rig: &Rig) {
    rig.log(
        STREAM,
        &SessionStarted {
            provider: "claude".into(),
            session_id: "s1".into(),
            cwd: "/work".into(),
            agent_version: "2.1.308".into(),
            adapter_version: Some("0.94.0".into()),
            mode: Some("default".into()),
            modes: vec!["default".into()],
            steering: true,
            options: Vec::new(),
            place: None,
        },
    );
}

fn turn_in(rig: &Rig) {
    session_in(rig);
    rig.log(
        STREAM,
        &TurnStarted {
            turn: 1,
            prompt: "Run the tests".into(),
            cwd: "/work".into(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
        },
    );
}

fn said_by_claudes(rig: &Rig) -> (String, u8) {
    let reply = rig.request(
        STREAM,
        &Claudes {
            args: Vec::new(),
            cwd: "/work".into(),
            colored: false,
        },
    );
    let ClaudesReply::Ok { value } = reply else {
        panic!("mozaic claudes failed: {reply:?}");
    };
    (value.text, value.code)
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_prints_nothing_and_exits_with_zero_while_every_claude_is_quiet() {
    let rig = watched("");
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
    session_in(&rig);
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
    turn_in(&rig);
    rig.log(
        STREAM,
        &TextAdded {
            turn: 1,
            text: "Looking.".into(),
        },
    );
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_names_the_terminal_running_a_tool_until_the_tool_finishes() {
    let rig = watched("");
    turn_in(&rig);
    rig.log(
        STREAM,
        &ToolCalled {
            turn: 1,
            tool: ToolCall {
                id: "t1".into(),
                title: "Bash".into(),
                kind: "execute".into(),
                status: "in_progress".into(),
                locations: Vec::new(),
                input: None,
                explanation: Some("Run the tests".into()),
                changes: Vec::new(),
            },
        },
    );
    assert_eq!(
        said_by_claudes(&rig),
        ("Build · terminal: running Run the tests\n".to_owned(), 1)
    );
    rig.log(
        STREAM,
        &ToolUpdated {
            turn: 1,
            id: "t1".into(),
            title: None,
            status: Some("completed".into()),
            input: None,
            output: None,
            explanation: None,
            changes: None,
        },
    );
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_counts_a_working_subagent_even_after_its_turn_ended() {
    let rig = watched("");
    turn_in(&rig);
    rig.log(
        STREAM,
        &SubagentStarted {
            turn: 1,
            session_id: "a1".into(),
            strm: "subagent:a1".into(),
            title: "Read the config".into(),
            role: None,
            cwd: None,
        },
    );
    rig.log(
        STREAM,
        &TurnFinished {
            turn: 1,
            stop_reason: "end_turn".into(),
            duration_ms: U64(10),
        },
    );
    assert_eq!(
        said_by_claudes(&rig),
        ("Build · terminal: 1 subagent working\n".to_owned(), 1)
    );
    rig.log(
        STREAM,
        &SubagentChanged {
            session_id: "a1".into(),
            state: SubagentState::Done,
            reason: None,
        },
    );
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_says_what_waits_on_you_until_you_answer() {
    let rig = watched("");
    turn_in(&rig);
    rig.log(
        STREAM,
        &PermissionAsked {
            turn: 1,
            ask: Ask {
                ask: "ask-1".into(),
                tool: "t1".into(),
                title: "Run npm test".into(),
                options: vec![AskOption {
                    id: "reject".into(),
                    name: "Reject".into(),
                    kind: "reject_once".into(),
                }],
            },
        },
    );
    assert_eq!(
        said_by_claudes(&rig),
        (
            "Build · terminal: waiting on you: Run npm test\n".to_owned(),
            1
        )
    );
    rig.log(
        STREAM,
        &PermissionAnswered {
            turn: 1,
            ask: "ask-1".into(),
            chosen: Some("reject".into()),
        },
    );
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_counts_the_countdown_to_carrying_on_a_cut_off_turn() {
    let rig = cut_off_in(watched(""), None);
    restarted(&rig);
    let mut player = play(&rig, resumed(setup()));
    rig.wait_for::<CarryOnPlanned>(STREAM, |_| true);
    assert_eq!(
        said_by_claudes(&rig),
        (
            "Build · terminal: about to carry on a turn a restart cut off\n".to_owned(),
            1
        )
    );
    rig.request(STREAM, &CancelCarryOn { turn: 1 });
    assert_eq!(said_by_claudes(&rig), (String::new(), 0));
    player.finished().unwrap();
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn claudes_takes_no_arguments() {
    let rig = watched("");
    let reply = rig.request(
        STREAM,
        &Claudes {
            args: vec!["now".into()],
            cwd: "/work".into(),
            colored: false,
        },
    );
    assert!(matches!(reply, ClaudesReply::Err { .. }), "{reply:?}");
}

fn sessions_said(rig: &Rig, args: &[&str]) -> SessionsPrintedReply {
    rig.request(
        PROVIDERS,
        &SessionsPrinted {
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            cwd: "/work".into(),
            colored: false,
        },
    )
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn sessions_list_each_session_for_the_query_and_mozaic_sessions_and_nothing_before_one_is_logged() {
    let rig = watched("");
    assert!(rig.query(PROVIDERS, &Sessions {}).is_empty());
    let SessionsPrintedReply::Ok { value } = sessions_said(&rig, &[]) else {
        panic!("mozaic sessions failed");
    };
    assert_eq!((value.text.as_str(), value.code), ("", 0));
    rig.log(
        PROVIDERS,
        &SessionLive {
            strm: STREAM.into(),
            provider: "claude".into(),
            cwd: "/work".into(),
            panel: "terminal".into(),
            workspace: "Build".into(),
        },
    );
    let rows = rig.query(PROVIDERS, &Sessions {});
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, SessionState::Live);
    let SessionsPrintedReply::Ok { value } = sessions_said(&rig, &[]) else {
        panic!("mozaic sessions failed");
    };
    assert!(value.text.starts_with("terminal · "), "{}", value.text);
    assert!(value.text.contains(" · live · "), "{}", value.text);
    let SessionsPrintedReply::Ok { value } = sessions_said(&rig, &["--json"]) else {
        panic!("mozaic sessions --json failed");
    };
    let listed: Value = serde_json::from_str(&value.text).unwrap();
    assert_eq!(listed[0]["strm"], STREAM);
    assert_eq!(listed[0]["state"], "live");
    rig.log(
        PROVIDERS,
        &SessionDown {
            strm: STREAM.into(),
            how: SessionDownHow::Ended,
            reason: "it ended".into(),
        },
    );
    assert_eq!(
        rig.query(PROVIDERS, &Sessions {})[0].state,
        SessionState::Ended
    );
    assert!(matches!(
        sessions_said(&rig, &["--wide"]),
        SessionsPrintedReply::Err { .. }
    ));
}

const CODEX_SESSION: &str = "019b0000-0000-7000-8000-000000000001";

fn codex_offered(rig: Rig) -> Rig {
    rig.log(
        PROVIDERS,
        &ProviderReady {
            provider: Provider {
                provider: "codex".into(),
                name: "Codex".into(),
                program: "node".into(),
                args: vec![
                    "/cache/adapters/2.13.0/node_modules/@agentclientprotocol/codex-acp/dist/index.js"
                        .into(),
                ],
                env: vec![Variable {
                    name: "NO_BROWSER".into(),
                    value: "1".into(),
                }],
                agent_version: "0.172.0".into(),
                adapter_version: Some("2.13.0".into()),
                adapter: None,
                meta: None,
                sign_in: None,
                start_mode: None,
                fallback: false,
                folder: None,
                place: None,
            },
        },
    );
    rig
}

fn codex_chosen() -> Rig {
    let rig = codex_offered(started());
    let reply = rig.request(
        STREAM,
        &ChooseProvider {
            provider: "codex".into(),
        },
    );
    assert_eq!(reply, ChooseProviderReply::Ok { value: () });
    rig
}

fn play_codex(rig: &Rig, transcript: Transcript) -> Player {
    let codex = rig.spawned();
    assert_eq!(
        (codex.program.as_str(), codex.args[4].as_str()),
        ("/bin/sh", "node")
    );
    codex.play(transcript)
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_codex_turn_plays_back_into_tool_lines_titled_from_title_with_no_limit_or_cost() {
    let rig = codex_chosen();
    prompt(&rig, "Add a line to notes.txt and list the files here");
    let mut player = play_codex(&rig, transcript("codex-turn"));
    let finished = rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(finished.stop_reason, "end_turn");
    assert_eq!(
        rig.query(STREAM, &ToolLines { count: 2 }),
        ["✓ Editing files", "✓ ls"]
    );
    let change = &edit_tool(&rig).changes[0];
    assert_eq!(
        (change.path.as_str(), change.added, change.removed),
        ("/work/notes.txt", 1, 0)
    );
    let text: String = rig
        .facts::<TextAdded>(STREAM)
        .into_iter()
        .map(|added| added.text)
        .collect();
    assert_eq!(
        text,
        "ready. notes.txt now has two lines. The files here are notes.txt and todo.txt."
    );
    let session = rig
        .query(STREAM, &CurrentSession {})
        .expect("the session started");
    assert_eq!(session.provider, "codex");
    assert_eq!(
        serde_json::to_value(session.usage).unwrap(),
        json!({"used": "23005", "size": "258400", "cost": null})
    );
    assert!(
        !rig.query(STREAM, &SessionBar {})
            .iter()
            .any(|item| item.key == "cost")
    );
    assert!(rig.query(ACCOUNT, &UsageLimits {}).is_empty());
    assert!(rig.facts::<LimitRead>(ACCOUNT).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_codex_conversation_cut_off_by_a_restart_resumes_with_session_resume() {
    let rig = codex_offered(started_with(CARRY_ON_AFTER_ONE_SECOND));
    rig.log(
        STREAM,
        &SessionStarted {
            provider: "codex".into(),
            session_id: CODEX_SESSION.into(),
            cwd: "/work".into(),
            agent_version: "0.172.0".into(),
            adapter_version: Some("2.13.0".into()),
            mode: Some("agent".into()),
            modes: vec!["read-only".into(), "agent".into()],
            steering: true,
            options: Vec::new(),
            place: None,
        },
    );
    rig.log(
        STREAM,
        &TurnStarted {
            turn: 1,
            prompt: "Add a line to notes.txt and list the files here".into(),
            cwd: "/work".into(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
        },
    );
    restarted(&rig);
    let recorded = transcript("codex-turn");
    let created = recorded
        .lines
        .iter()
        .find_map(|line| match line {
            Line::Agent(message) if message["id"] == "uuid-2" => Some(message["result"].clone()),
            _ => None,
        })
        .expect("the recording starts a session");
    let mut setup = recorded.through(2);
    let mut answer = created;
    answer.as_object_mut().unwrap().remove("sessionId");
    setup.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "r1", "method": "session/resume"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "r1", "result": answer})),
    ]);
    let mut player = play_codex(&rig, setup);
    rig.wait_for::<CarryOnPlanned>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("session/resume")[0]["params"]["sessionId"],
        CODEX_SESSION
    );
    assert!(player.sent("session/new").is_empty());
}

fn stop_session(rig: &Rig) -> StopSessionReply {
    rig.request(STREAM, &StopSession {})
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_stopped_session_frees_its_process_and_the_next_prompt_resumes_the_same_conversation() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    assert_eq!(
        stop_session(&rig),
        StopSessionReply::Err {
            value: "Wait for Claude to start first".into()
        }
    );
    let mut first = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    first.finished().unwrap();
    let session_id = rig.query(STREAM, &CurrentSession {}).unwrap().session_id;
    assert_eq!(stop_session(&rig), StopSessionReply::Ok { value: () });
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let stopped = rig.wait_for::<SessionStopped>(STREAM, |_| true);
    assert_eq!(stopped.reason, "you stopped it");
    let next = rig.spawned();
    assert!(first.process().killed());
    let down = rig.wait_for::<SessionDown>(PROVIDERS, |down| down.how == SessionDownHow::Stopped);
    assert_eq!(down.strm, STREAM);
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    let mut second = next.play(carrying_on(resumed(setup()), "p1"));
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    second.finished().unwrap();
    assert_eq!(
        second.sent("session/resume")[0]["params"]["sessionId"],
        session_id
    );
    assert_eq!(prompts_sent(&second), ["And now?"]);
    assert!(rig.facts::<SessionLost>(STREAM).is_empty());
    let session = rig.query(STREAM, &CurrentSession {}).unwrap();
    assert_eq!((session.session_id, session.ended), (session_id, None));
    assert_eq!(rig.query(STREAM, &StoppedSession {}), None);
    assert_eq!(rig.facts::<SessionLive>(PROVIDERS).len(), 2);
    assert_eq!(rig.facts::<SessionDown>(PROVIDERS).len(), 1);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn clearing_the_terminal_of_a_stopped_session_ends_it_so_the_next_prompt_starts_afresh() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let mut first = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    first.finished().unwrap();
    assert_eq!(stop_session(&rig), StopSessionReply::Ok { value: () });
    rig.wait_for::<SessionStopped>(STREAM, |_| true);
    rig.log(
        STREAM,
        &mozaic_terminal::SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/work".into(),
            reason: SessionReason::Cleared,
        },
    );
    let ended = rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(ended.reason, "the terminal was cleared");
    let down = rig.wait_for::<SessionDown>(PROVIDERS, |down| down.how == SessionDownHow::Ended);
    assert_eq!(down.strm, STREAM);
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut fresh = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    fresh.finished().unwrap();
    assert!(fresh.sent("session/resume").is_empty());
    assert_eq!(fresh.sent("session/new").len(), 1);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_stopped_session_waits_on_its_line_and_ending_it_means_the_next_prompt_starts_afresh() {
    let rig = started();
    prompt(&rig, "What does hello.txt say?");
    let mut first = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    first.finished().unwrap();
    assert_eq!(stop_session(&rig), StopSessionReply::Ok { value: () });
    rig.wait_for::<SessionStopped>(STREAM, |_| true);
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("a stopped session");
    assert_eq!(line.label, "Stopped, resumes when you type");
    let reply = rig.request(STREAM, &ResumeWanted {});
    assert!(matches!(reply, mozaic_agent::ResumeWantedReply::Ok { .. }));
    assert!(rig.spawned_within(Duration::from_millis(500)).is_none());
    assert_eq!(
        rig.request(PROVIDERS, &SessionMemory {}),
        SessionMemoryReply::Ok { value: Vec::new() }
    );
    assert_eq!(
        rig.request(STREAM, &EndSession {}),
        EndSessionReply::Ok { value: () }
    );
    let ended = rig.wait_for::<SessionEnded>(STREAM, |_| true);
    assert_eq!(ended.reason, "you ended it");
    let down = rig.wait_for::<SessionDown>(PROVIDERS, |down| down.how == SessionDownHow::Ended);
    assert_eq!(down.strm, STREAM);
    assert_eq!(prompt(&rig, "What does hello.txt say?"), Prompted::Queued);
    let mut fresh = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    fresh.finished().unwrap();
    assert!(fresh.sent("session/resume").is_empty());
    assert_eq!(fresh.sent("session/new").len(), 1);
}

const STOP_IDLE_AFTER_ONE_SECOND: &str = "[extensions.\"mozaic:agent\"]\nstop-idle-after = 1\n";

fn closed(mut lines: Transcript) -> Transcript {
    lines.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "c1", "method": "session/close"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "c1", "result": {}})),
    ]);
    lines
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn an_idle_session_closes_and_stops_on_its_own_and_the_next_prompt_resumes_it() {
    let rig = started_with(STOP_IDLE_AFTER_ONE_SECOND);
    prompt(&rig, "What does hello.txt say?");
    let mut first = play(&rig, closed(transcript("read-file")));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    let session_id = rig.query(STREAM, &CurrentSession {}).unwrap().session_id;
    let stopped = rig.wait_for::<SessionStopped>(STREAM, |_| true);
    assert_eq!(stopped.reason, "idle for 1 s");
    first.finished().unwrap();
    assert!(first.process().killed());
    assert_eq!(
        first.sent("session/close")[0]["params"]["sessionId"],
        session_id
    );
    let down = rig.wait_for::<SessionDown>(PROVIDERS, |down| down.how == SessionDownHow::Stopped);
    assert_eq!(
        (down.strm.as_str(), down.reason.as_str()),
        (STREAM, "idle for 1 s")
    );
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("a stopped session");
    assert_eq!(line.label, "Stopped, resumes when you type");
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let mut second = play(&rig, carrying_on(resumed(setup()), "p1"));
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    second.finished().unwrap();
    assert_eq!(
        second.sent("session/resume")[0]["params"]["sessionId"],
        session_id
    );
    assert_eq!(prompts_sent(&second), ["And now?"]);
    assert!(rig.facts::<SessionLost>(STREAM).is_empty());
    assert_eq!(rig.query(STREAM, &StoppedSession {}), None);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_session_an_agent_can_only_load_resumes_with_session_load_and_logs_none_of_its_replay() {
    let rig = started();
    rig.log(
        STREAM,
        &SessionStarted {
            provider: "claude".into(),
            session_id: "s1".into(),
            cwd: "/work".into(),
            agent_version: "2.1.308".into(),
            adapter_version: Some("0.94.0".into()),
            mode: Some("default".into()),
            modes: vec!["default".into()],
            steering: false,
            options: Vec::new(),
            place: None,
        },
    );
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let update = |update: Value| {
        Line::Agent(
            json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": update}}),
        )
    };
    let replay = Transcript {
        lines: vec![
            Line::Client(json!({"jsonrpc": "2.0", "id": "i1", "method": "initialize"})),
            Line::Agent(json!({"jsonrpc": "2.0", "id": "i1", "result": {
                "protocolVersion": 1,
                "agentCapabilities": {"loadSession": true, "sessionCapabilities": {}},
                "authMethods": [],
            }})),
            Line::Client(json!({"jsonrpc": "2.0", "id": "l1", "method": "session/load"})),
            update(
                json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "What does hello.txt say?"}}),
            ),
            update(
                json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Read hello.txt", "kind": "read", "status": "completed"}),
            ),
            update(
                json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "It says hello."}}),
            ),
            Line::Agent(json!({"jsonrpc": "2.0", "id": "l1", "result": {
                "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Manual"}]},
                "configOptions": [],
            }})),
            Line::Client(json!({"jsonrpc": "2.0", "id": "p1", "method": "session/prompt"})),
            update(
                json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Still hello."}}),
            ),
            Line::Agent(
                json!({"jsonrpc": "2.0", "id": "p1", "result": {"stopReason": "end_turn"}}),
            ),
        ],
    };
    let mut player = play(&rig, replay);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(player.sent("session/load")[0]["params"]["sessionId"], "s1");
    assert!(player.sent("session/resume").is_empty());
    assert!(player.sent("session/new").is_empty());
    assert!(rig.facts::<SessionLost>(STREAM).is_empty());
    let turns: Vec<String> = rig
        .facts::<TurnStarted>(STREAM)
        .into_iter()
        .map(|started| started.prompt)
        .collect();
    assert_eq!(turns, ["And now?"]);
    assert!(rig.facts::<ToolCalled>(STREAM).is_empty());
    let text: String = rig
        .facts::<TextAdded>(STREAM)
        .into_iter()
        .map(|added| added.text)
        .collect();
    assert_eq!(text, "Still hello.");
}

const RESUME_ONLY_CUT_OFF: &str = "[extensions.\"mozaic:agent\"]\nresume-at-start = \"cut-off\"\n";

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn resuming_only_cut_off_sessions_at_start_leaves_the_rest_stopped_until_you_type() {
    let rig = started_with(RESUME_ONLY_CUT_OFF);
    rig.log(
        STREAM,
        &SessionStarted {
            provider: "claude".into(),
            session_id: "s1".into(),
            cwd: "/work".into(),
            agent_version: "2.1.308".into(),
            adapter_version: Some("0.94.0".into()),
            mode: Some("default".into()),
            modes: vec!["default".into()],
            steering: true,
            options: Vec::new(),
            place: None,
        },
    );
    let reply = rig.request(STREAM, &ResumeWanted {});
    assert!(matches!(reply, mozaic_agent::ResumeWantedReply::Ok { .. }));
    let stopped = rig.wait_for::<SessionStopped>(STREAM, |_| true);
    assert_eq!(stopped.reason, "not resumed when Mozaic restarted");
    assert!(rig.spawned_within(Duration::from_millis(500)).is_none());
    let line = rig
        .query(STREAM, &ClaudeState {})
        .expect("a stopped session");
    assert_eq!(line.label, "Stopped, resumes when you type");
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let mut player = play(&rig, carrying_on(resumed(setup()), "p1"));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("session/resume")[0]["params"]["sessionId"],
        "s1"
    );

    let cut_off = cut_off_rig_with(&format!("{RESUME_ONLY_CUT_OFF}carry-on-after = 1\n"), None);
    restarted(&cut_off);
    let mut carried = play(&cut_off, carrying_on(resumed(setup()), "p1"));
    cut_off.wait_for::<TurnFinished>(STREAM, |_| true);
    carried.finished().unwrap();
    assert_eq!(
        carried.sent("session/resume")[0]["params"]["sessionId"],
        "s1"
    );
    assert!(cut_off.facts::<SessionStopped>(STREAM).is_empty());
}

const ONE_LIVE_SESSION: &str = "[extensions.\"mozaic:agent\"]\nlive-sessions = 1\n";
const OTHER: &str = "terminal:b";

fn signal_titled(rig: &Rig, title: &str) -> mozaic_attention::Signal {
    until_within(Duration::from_secs(10), title, || {
        rig.query(ATTENTION, &Signals {})
            .into_iter()
            .find(|signal| signal.title == title)
    })
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn at_the_cap_a_new_session_stops_the_one_idle_longest_and_typing_in_it_again_stops_the_other() {
    let rig = with_attention(ONE_LIVE_SESSION);
    prompt(&rig, "What does hello.txt say?");
    let mut first = play(&rig, closed(transcript("read-file")));
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    let session_id = rig.query(STREAM, &CurrentSession {}).unwrap().session_id;
    prompt_on(&rig, OTHER, "What does hello.txt say?");
    let stopped = rig.wait_for::<SessionStopped>(STREAM, |_| true);
    assert_eq!(stopped.reason, "too many live sessions");
    first.finished().unwrap();
    assert!(first.process().killed());
    let told = signal_titled(
        &rig,
        "Stopped Claude in terminal, the session idle longest, to keep to your 1 live sessions. It picks up again when you type.",
    );
    assert_eq!(
        (told.severity, told.panel.as_deref()),
        (Severity::Info, Some(STREAM))
    );
    let mut second = play(&rig, closed(transcript("read-file")));
    rig.wait_for::<TurnFinished>(OTHER, |_| true);
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let mut third = play(&rig, carrying_on(resumed(setup()), "p1"));
    let gave_way = rig.wait_for::<SessionStopped>(OTHER, |_| true);
    assert_eq!(gave_way.reason, "too many live sessions");
    second.finished().unwrap();
    assert!(second.process().killed());
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    third.finished().unwrap();
    assert_eq!(
        third.sent("session/resume")[0]["params"]["sessionId"],
        session_id
    );
    assert_eq!(prompts_sent(&third), ["And now?"]);
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    assert!(rig.facts::<SessionEnded>(OTHER).is_empty());
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn at_the_cap_a_working_session_is_never_stopped_and_the_new_one_starts_anyway_saying_so() {
    let rig = with_attention(ONE_LIVE_SESSION);
    prompt(&rig, "What does hello.txt say?");
    let recorded = transcript("read-file");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let mut working = play(&rig, recorded.through(asked + 1));
    working.finished().unwrap();
    prompt_on(&rig, OTHER, "What does hello.txt say?");
    let mut other = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(OTHER, |_| true);
    other.finished().unwrap();
    let over = signal_titled(&rig, "2 sessions are working, over your 1");
    assert_eq!(over.severity, Severity::Warn);
    assert!(rig.facts::<SessionStopped>(STREAM).is_empty());
    assert!(!working.process().killed());
}

const THIRD: &str = "terminal:c";
const TOO_MANY: &str = "too many live sessions";

fn working_in(rig: &Rig, stream: &str) -> Player {
    prompt_on(rig, stream, "What does hello.txt say?");
    let recorded = transcript("read-file");
    let prompted = client_id(&recorded, "session/prompt");
    let asked = recorded
        .position(|line| matches!(line, Line::Client(message) if message["id"] == prompted))
        .expect("the recording prompts");
    let mut working = play(rig, recorded.through(asked + 1));
    working.finished().unwrap();
    working
}

fn idle_in(rig: &Rig, stream: &str) -> Player {
    prompt_on(rig, stream, "What does hello.txt say?");
    let player = play(rig, closed(transcript("read-file")));
    rig.wait_for::<TurnFinished>(stream, |_| true);
    player
}

fn finish_turn(working: &Player) {
    let id = working.sent("session/prompt")[0]["id"].clone();
    working.process().send_line(
        &json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}}).to_string(),
    );
}

fn stopped_in(rig: &Rig, stream: &str) -> String {
    rig.wait_for::<SessionStopped>(stream, |_| true).reason
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn over_the_cap_a_new_session_stops_as_many_idle_sessions_as_it_takes_to_keep_to_it() {
    let rig = with_attention(ONE_LIVE_SESSION);
    let first = working_in(&rig, STREAM);
    let mut second = idle_in(&rig, OTHER);
    signal_titled(&rig, "2 sessions are working, over your 1");
    finish_turn(&first);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
    prompt_on(&rig, THIRD, "What does hello.txt say?");
    assert_eq!(stopped_in(&rig, STREAM), TOO_MANY);
    assert_eq!(stopped_in(&rig, OTHER), TOO_MANY);
    let mut third = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(THIRD, |_| true);
    third.finished().unwrap();
    second.finished().unwrap();
    assert!(first.process().killed());
    assert!(second.process().killed());
    assert!(rig.facts::<SessionStopped>(THIRD).is_empty());
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    assert!(rig.facts::<SessionEnded>(OTHER).is_empty());
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn lowering_the_cap_stops_the_sessions_idle_longest_until_it_is_kept() {
    let mut rig = with_attention("");
    let mut first = idle_in(&rig, STREAM);
    let mut second = idle_in(&rig, OTHER);
    prompt_on(&rig, THIRD, "What does hello.txt say?");
    let mut third = play(&rig, transcript("read-file"));
    rig.wait_for::<TurnFinished>(THIRD, |_| true);
    third.finished().unwrap();
    rig.change_settings("[extensions.\"mozaic:agent\"]\nlive-sessions = 1\n");
    assert_eq!(stopped_in(&rig, STREAM), TOO_MANY);
    assert_eq!(stopped_in(&rig, OTHER), TOO_MANY);
    first.finished().unwrap();
    second.finished().unwrap();
    assert!(first.process().killed());
    assert!(second.process().killed());
    let told = signal_titled(
        &rig,
        "Stopped Claude in terminal, the session idle longest, to keep to your 1 live sessions. It picks up again when you type.",
    );
    assert_eq!(told.severity, Severity::Info);
    assert!(rig.facts::<SessionStopped>(THIRD).is_empty());
    assert!(!third.process().killed());
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    assert!(rig.facts::<SessionEnded>(OTHER).is_empty());
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn lowering_stop_idle_after_stops_a_session_already_idle_longer_than_that() {
    let mut rig = started_with("[extensions.\"mozaic:agent\"]\nstop-idle-after = 600\n");
    let mut first = idle_in(&rig, STREAM);
    let session_id = rig.query(STREAM, &CurrentSession {}).unwrap().session_id;
    std::thread::sleep(Duration::from_millis(1_500));
    let lowered = Instant::now();
    rig.change_settings(STOP_IDLE_AFTER_ONE_SECOND);
    assert_eq!(stopped_in(&rig, STREAM), "idle for 1 s");
    assert!(lowered.elapsed() < Duration::from_secs(8));
    first.finished().unwrap();
    assert!(first.process().killed());
    assert!(rig.facts::<SessionEnded>(STREAM).is_empty());
    assert_eq!(prompt(&rig, "And now?"), Prompted::Queued);
    let mut second = play(&rig, carrying_on(resumed(setup()), "p1"));
    rig.wait_for::<TurnFinished>(STREAM, |finished| finished.turn == 2);
    second.finished().unwrap();
    assert_eq!(
        second.sent("session/resume")[0]["params"]["sessionId"],
        session_id
    );
}

#[test]
#[ignore = "loads the built agent and attention extensions, which the real tier builds"]
fn a_working_session_is_never_stopped_by_a_lowered_cap_or_idle_stop() {
    let mut rig = with_attention("");
    let working = working_in(&rig, STREAM);
    let mut idle = idle_in(&rig, OTHER);
    rig.change_settings("[extensions.\"mozaic:agent\"]\nlive-sessions = 1\nstop-idle-after = 1\n");
    stopped_in(&rig, OTHER);
    idle.finished().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(rig.facts::<SessionStopped>(STREAM).is_empty());
    assert!(!working.process().killed());
    finish_turn(&working);
    rig.wait_for::<TurnFinished>(STREAM, |_| true);
}
