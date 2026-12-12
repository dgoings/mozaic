use mozaic_ui::{Action, Block, ChoiceOption, Form, FormField, FormInput, Row, Tone};

use crate::mozaic_devtools::{ClaudeTerminal, FeedbackOpened, FeedbackSent};
use crate::names::{WINDOW, in_browser, in_workspace, issue_number, subject};

const SEND_FEEDBACK: &str = "mozaic:devtools/send-feedback";
const PREVIEW_FEEDBACK: &str = "mozaic:devtools/preview-feedback";
const CHANGE_WITH_CLAUDE: &str = "mozaic:devtools/change-with-claude";
const ABOUT: &str = "about";
const TERMINAL: &str = "terminal";
const ITS_WORKSPACE: &str = "";
const WHATS_SENT: &str = "What's sent (public on GitHub)";

fn button(label: &str, request: &str) -> Action {
    Action {
        label: label.to_owned(),
        request: request.to_owned(),
        payload: "{}".to_owned(),
        strm: None,
        confirm: None,
    }
}

fn option(value: &str, label: &str) -> ChoiceOption {
    ChoiceOption {
        value: value.to_owned(),
        label: label.to_owned(),
    }
}

fn about_options(extensions: &[String]) -> Vec<ChoiceOption> {
    let mut options = vec![option(WINDOW, "Mozaic's window")];
    options.extend(extensions.iter().map(|name| option(name, name)));
    options
}

fn terminal_label(terminal: &ClaudeTerminal, terminals: &[ClaudeTerminal]) -> String {
    let named_alike = terminals
        .iter()
        .filter(|each| each.name == terminal.name)
        .count();
    if named_alike > 1 {
        format!("{} · {}", terminal.name, terminal.workspace)
    } else {
        terminal.name.clone()
    }
}

fn terminal_options(terminals: &[ClaudeTerminal]) -> Vec<ChoiceOption> {
    let mut options = vec![option(ITS_WORKSPACE, "its workspace")];
    options.extend(
        terminals
            .iter()
            .map(|terminal| option(&terminal.terminal, &terminal_label(terminal, terminals))),
    );
    options
}

fn changing_detail(name: &str, sent: &FeedbackSent) -> String {
    let place = match (&sent.in_checkout, &sent.picked) {
        (Some(folder), Some(picked)) => format!(
            "In {}, working in {folder} on a branch of Mozaic's checkout",
            in_workspace(picked)
        ),
        (Some(folder), None) => format!("Working in {folder} on a branch of Mozaic's checkout"),
        (None, Some(picked)) => {
            format!("In {}, working in your copy's folder", in_workspace(picked))
        }
        (None, None) => format!("In the Extension: {name} workspace"),
    };
    let issue = (!in_browser(&sent.url)).then(|| issue_number(&sent.url));
    let then = match (&sent.in_checkout, issue) {
        (Some(_), Some(number)) => {
            format!("Claude will say how to try it, and its commit fixes #{number}.")
        }
        (Some(_), None) => "Claude will say how to try it.".to_owned(),
        (None, Some(number)) => format!(
            "Try it as it rebuilds, then click Offer it back… on its page in Extensions: the pull request fixes #{number}."
        ),
        (None, None) => {
            "Try it as it rebuilds, then click Offer it back… on its page in Extensions.".to_owned()
        }
    };
    format!("{place}. {then}")
}

fn sent_blocks(sent: &FeedbackSent) -> Vec<Block> {
    let number = issue_number(&sent.url);
    let said = if in_browser(&sent.url) {
        format!(
            "Opened [your issue]({}) in your browser, filled in: press Submit new issue there to send it. {}",
            sent.url, sent.title
        )
    } else {
        format!("Sent [#{number}]({}): {}", sent.url, sent.title)
    };
    let mut blocks = vec![Block::Markdown { value: said }];
    if let Some(name) = &sent.changing {
        blocks.push(Block::Row(Row {
            tone: Some(Tone::Info),
            label: format!("Claude is changing {}", subject(name)),
            detail: Some(changing_detail(name, sent)),
            panel: sent.terminal.clone(),
            at: None,
        }));
    }
    blocks
}

fn fields(opened: &FeedbackOpened) -> Vec<FormField> {
    let note = FormField {
        name: "text".to_owned(),
        label: "What happened, or what you'd like".to_owned(),
        input: FormInput::Lines {
            value: "What you did and what happened, or what you'd like it to do".to_owned(),
        },
        value: String::new(),
        segmented: None,
    };
    let context = opened.context.as_ref().map(|context| FormField {
        name: "context".to_owned(),
        label: "Context".to_owned(),
        input: FormInput::Removable,
        value: context.clone(),
        segmented: None,
    });
    let about = FormField {
        name: ABOUT.to_owned(),
        label: "About".to_owned(),
        input: FormInput::Choice {
            value: about_options(&opened.extensions),
        },
        value: opened.about.clone(),
        segmented: None,
    };
    let claude = (!opened.terminals.is_empty()).then(|| FormField {
        name: TERMINAL.to_owned(),
        label: "Claude in".to_owned(),
        input: FormInput::Choice {
            value: terminal_options(&opened.terminals),
        },
        value: ITS_WORKSPACE.to_owned(),
        segmented: None,
    });
    [context, Some(note), Some(about), claude]
        .into_iter()
        .flatten()
        .collect()
}

pub fn feedback(opened: Option<&FeedbackOpened>, sent: &[FeedbackSent]) -> Vec<Block> {
    if let Some(last) = sent.last() {
        return sent_blocks(last);
    }
    let Some(opened) = opened else {
        return vec![Block::Text {
            value: "Opening…".to_owned(),
        }];
    };
    let form = Block::Form(Form {
        fields: fields(opened),
        buttons: vec![
            button("Send as an issue", SEND_FEEDBACK),
            button("Change it with your agent", CHANGE_WITH_CLAUDE),
        ],
        off: None,
        preview: Some(button(WHATS_SENT, PREVIEW_FEEDBACK)),
    });
    vec![form]
}
