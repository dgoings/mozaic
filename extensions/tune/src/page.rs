use mozaic_ui::{
    Action, AskAction, Asked, Badge, Block, Card, ChoiceOption, Code, Does, EmptyState, Entry,
    Fact, Facts, FoldedText, Form, FormField, FormInput, Grouping, Header, Item, ListEntry,
    Listing, Row, SectionHeading, Sent, Tone,
};
use mozaic_wit_json::U64;
use serde_json::json;

use crate::checks::{can_undo, fix_of, written_text, yours};
use crate::mozaic_tune::{
    Applied, Change, Counter, CounterKind, FixKind, Held, MomentKind, Proposal, ProposalKind,
    Quote, ReviewNote, Revision, SettingEdit, TuneUpState,
};

pub struct View<'a> {
    pub held: &'a [Held],
    pub last: Option<&'a ReviewNote>,
    pub reviewing: bool,
    pub clock: u64,
    pub noticed: &'a [(MomentKind, u32)],
    pub claudes: &'a [(String, String)],
}

fn requested(name: &str) -> String {
    format!("{}/{name}", crate::mozaic_tune::PACKAGE)
}

fn badge(text: String, tone: Option<Tone>, color: Option<&str>) -> Badge {
    Badge {
        text,
        tone,
        color: color.map(str::to_owned),
    }
}

fn action(label: &str, request: &str, id: &str) -> Action {
    Action {
        label: label.to_owned(),
        request: requested(request),
        payload: json!({ "id": id }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn deny(id: &str) -> AskAction {
    AskAction {
        label: "Deny…".to_owned(),
        asked: Asked {
            request: requested("deny"),
            payload: json!({ "id": id }).to_string(),
            field: "reason".to_owned(),
            placeholder: "Why not? (optional)".to_owned(),
        },
        strm: None,
    }
}

fn more_choices(id: &str) -> Block {
    let payload = json!({ "id": id }).to_string();
    Block::Menu(Item {
        text: "⋯".to_owned(),
        detail: None,
        tone: None,
        menu: vec![
            Entry {
                label: "Not yet".to_owned(),
                description: Some("Keep watching, and ask again later".to_owned()),
                current: false,
                does: Does::Request(Sent {
                    request: "not-yet".to_owned(),
                    payload: payload.clone(),
                }),
                fold: None,
            },
            Entry {
                label: "Request changes…".to_owned(),
                description: None,
                current: false,
                does: Does::Ask(Asked {
                    request: "request-changes".to_owned(),
                    payload,
                    field: "comment".to_owned(),
                    placeholder: "What should it change?".to_owned(),
                }),
                fold: None,
            },
        ],
        more: None,
        placing: None,
    })
}

fn accept_with_comments(id: &str) -> AskAction {
    AskAction {
        label: "Accept with comments…".to_owned(),
        asked: Asked {
            request: requested("accept-with-comments"),
            payload: json!({ "id": id }).to_string(),
            field: "comment".to_owned(),
            placeholder: "What should change? For example: only for sketches".to_owned(),
        },
        strm: None,
    }
}

fn code(text: String, language: &str) -> Block {
    Block::Code(Code {
        text,
        language: Some(language.to_owned()),
    })
}

fn section(title: &str, count: usize) -> Block {
    Block::Section(SectionHeading {
        title: title.to_owned(),
        count: Some(count.to_string()),
        folds: None,
        closed: None,
        sort: None,
        actions: Vec::new(),
    })
}

fn lines(prefix: char, text: &str) -> Vec<String> {
    text.lines().map(|line| format!("{prefix}{line}")).collect()
}

fn setting_diff(setting: &SettingEdit) -> String {
    let (leaf, group) = setting
        .key
        .split_last()
        .map_or(("", &[][..]), |(leaf, group)| (leaf.as_str(), group));
    let mut table = vec![format!("extensions.\"{}\"", setting.extension)];
    table.extend(group.iter().cloned());
    format!(
        " [{}]\n-{leaf} = {}\n+{leaf} = {}",
        table.join("."),
        setting.was,
        setting.becomes
    )
}

pub fn diff_of(change: &Change) -> String {
    match change {
        Change::Edit(edit) => {
            let mut shown = lines('-', &edit.old);
            shown.extend(lines('+', &edit.new));
            shown.join("\n")
        }
        Change::Memory(note) => {
            let mut shown = vec![format!("+ memory/{}.md", note.file)];
            shown.extend(lines('+', &note.body));
            shown.push(format!("+ MEMORY.md: {}", note.description));
            shown.join("\n")
        }
        Change::Setting(setting) => setting_diff(setting),
        Change::Skill(note) => {
            let mut shown = vec![format!("+ ~/.claude/skills/{}/SKILL.md", note.name)];
            shown.extend(lines('+', crate::checks::skill_text(note).trim_end()));
            shown.join("\n")
        }
        Change::Task(task) => task.prompt.clone(),
    }
}

fn preview_language(change: &Change) -> &'static str {
    match change {
        Change::Task(_) => "markdown",
        _ => "diff",
    }
}

fn fix_label(fix: FixKind) -> &'static str {
    match fix {
        FixKind::Panel => "A panel or sketch page",
        FixKind::Skill => "A skill",
        FixKind::Setting => "A setting",
        FixKind::Command => "A ⌘P command",
        FixKind::Extension => "An extension",
    }
}

fn accept_label(change: &Change) -> &'static str {
    match change {
        Change::Task(_) => "Ask your agent to make it",
        _ => "Accept",
    }
}

fn place_name(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

fn plain_fact(label: &str, value: String) -> Fact {
    Fact {
        label: label.to_owned(),
        value,
        tone: None,
        quoted: None,
        detail: None,
        was: None,
        change: None,
    }
}

fn evidence_blocks(counter: &Counter) -> Vec<Block> {
    let mut facts = vec![plain_fact(
        match counter.kind {
            CounterKind::Panel => "Opened",
            CounterKind::OlderReply | CounterKind::LongSkill => "Times",
            _ => "Runs",
        },
        format!("{} times, on {} days", counter.runs, counter.days),
    )];
    if counter.kind == CounterKind::Pair {
        facts.push(plain_fact(
            "Always together",
            "within 2 minutes of each other".to_owned(),
        ));
    }
    let mut blocks = vec![Block::Facts(Facts {
        title: "What it saw".to_owned(),
        facts,
        rows: Some(true),
    })];
    match counter.kind {
        CounterKind::Command | CounterKind::Pair => {
            blocks.push(code(counter.what.join("\n"), "bash"));
        }
        CounterKind::Panel | CounterKind::LongSkill => {
            blocks.push(code(counter.what.join("\n"), "text"));
        }
        CounterKind::OlderReply => {}
    }
    let place = counter
        .folder
        .as_deref()
        .map(|folder| place_name(folder).to_owned());
    for (at, label) in counter.last.iter().zip(["Last run", "Run before that"]) {
        blocks.push(Block::Row(Row {
            tone: None,
            label: label.to_owned(),
            detail: place.clone(),
            panel: None,
            at: Some(U64(at.0)),
        }));
    }
    blocks
}

fn kind_name(kind: ProposalKind) -> &'static str {
    match kind {
        ProposalKind::Rule => "Friction · ",
        ProposalKind::Memory => "Friction · memory · ",
        ProposalKind::Setting => "Friction · a setting · ",
        ProposalKind::Skill | ProposalKind::Task => "Automation · ",
    }
}

fn said_of(proposal: &Proposal) -> String {
    match proposal.kind {
        ProposalKind::Setting => "Friction · a setting".to_owned(),
        ProposalKind::Skill | ProposalKind::Task => "Automation".to_owned(),
        kind => format!("{}{}", kind_name(kind), proposal.scope),
    }
}

fn evidence(proposal: &Proposal) -> Badge {
    if let Some(counter) = &proposal.evidence {
        return match counter.days {
            0 | 1 => badge(
                format!("{} runs · 1 day", counter.runs),
                Some(Tone::Idle),
                None,
            ),
            days => badge(format!("Recurring · {days} days"), Some(Tone::Ok), None),
        };
    }
    match (
        proposal.days,
        proposal.quotes.iter().any(|quote| quote.verified),
    ) {
        (0, _) | (_, false) => badge("No words of yours".to_owned(), Some(Tone::Warn), None),
        (1, true) => badge("Single day".to_owned(), Some(Tone::Idle), None),
        (days, true) => badge(format!("Recurring · {days} days"), Some(Tone::Ok), None),
    }
}

fn badges_of(proposal: &Proposal) -> Vec<Badge> {
    let mut badges = vec![evidence(proposal)];
    if let Some(fix) = fix_of(&proposal.change) {
        badges.push(badge(fix_label(fix).to_owned(), None, Some("purple")));
    }
    if let (Some(size), ProposalKind::Rule | ProposalKind::Memory) = (proposal.size, proposal.kind)
    {
        badges.push(badge(
            format!("Always-on · {size} characters"),
            None,
            Some("blue"),
        ));
    }
    badges
}

fn fact_of(quote: &Quote) -> Fact {
    let place = quote
        .folder
        .as_deref()
        .and_then(|folder| folder.rsplit('/').next())
        .unwrap_or("a terminal");
    Fact {
        label: place.to_owned(),
        value: quote.words.clone(),
        tone: (!quote.verified).then_some(Tone::Warn),
        quoted: Some(true),
        detail: None,
        was: None,
        change: None,
    }
}

fn words(proposal: &Proposal) -> Vec<Block> {
    if proposal.quotes.is_empty() {
        return Vec::new();
    }
    let rows: Vec<ListEntry> = proposal
        .quotes
        .iter()
        .filter(|quote| quote.verified)
        .map(|quote| {
            entry(Row {
                tone: None,
                label: "Open where you said it".to_owned(),
                detail: quote.folder.clone(),
                panel: Some(quote.terminal.clone()),
                at: Some(quote.at),
            })
        })
        .collect();
    let mut blocks = vec![Block::Facts(Facts {
        title: "Your words".to_owned(),
        facts: proposal.quotes.iter().map(fact_of).collect(),
        rows: Some(true),
    })];
    if !rows.is_empty() {
        blocks.push(Block::Listing(Listing {
            entries: rows,
            grouping: Grouping::AsGiven,
            fold_in_front: false,
            empty: None,
            reorder: None,
            stacked: None,
        }));
    }
    blocks
}

fn entry(row: Row) -> ListEntry {
    ListEntry {
        row,
        actions: Vec::new(),
        key: None,
        glyph: None,
        color: None,
        current: false,
        open: None,
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: None,
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: Vec::new(),
        group: None,
        mark: None,
    }
}

fn card(title: &str, holds: usize, said: String, badges: Vec<Badge>) -> Block {
    Block::Card(Card {
        holds: holds as u32,
        person: None,
        title: Some(title.to_owned()),
        path: None,
        said: Some(said),
        badges,
        label: None,
        color: None,
        actions: Vec::new(),
        rail: false,
    })
}

pub fn change_between(was: &Change, now: &Change) -> String {
    let mut shown = lines('-', &written_text(was));
    shown.extend(lines('+', &written_text(now)));
    shown.join("\n")
}

fn revised_block(revision: &Revision, proposal: &Proposal) -> Block {
    let said = if revision.said.is_empty() {
        "Rewritten to fit your comment".to_owned()
    } else {
        revision.said.clone()
    };
    Block::Facts(Facts {
        title: "Revised".to_owned(),
        facts: vec![
            Fact {
                label: "You said".to_owned(),
                value: revision.comment.clone(),
                tone: None,
                quoted: Some(true),
                detail: None,
                was: None,
                change: None,
            },
            Fact {
                label: "Revised".to_owned(),
                value: said,
                tone: None,
                quoted: None,
                detail: Some(FoldedText {
                    label: "What changed from the proposal".to_owned(),
                    text: change_between(&revision.was, &proposal.change),
                }),
                was: None,
                change: None,
            },
        ],
        rows: Some(true),
    })
}

fn accept_block(proposal: &Proposal, claudes: &[(String, String)]) -> Block {
    let label = accept_label(&proposal.change);
    let Some((latest, _)) = claudes
        .first()
        .filter(|_| matches!(proposal.change, Change::Task(_)))
    else {
        return Block::Action(action(label, "accept", &proposal.id));
    };
    Block::Form(Form {
        fields: vec![FormField {
            name: "terminal".to_owned(),
            label: "Claude in".to_owned(),
            input: FormInput::Choice {
                value: claudes
                    .iter()
                    .map(|(terminal, name)| ChoiceOption {
                        value: terminal.clone(),
                        label: name.clone(),
                    })
                    .collect(),
            },
            value: latest.clone(),
            segmented: None,
        }],
        buttons: vec![action(label, "accept-in", &proposal.id)],
        off: None,
        preview: None,
    })
}

pub fn open_card(
    proposal: &Proposal,
    revision: Option<&Revision>,
    claudes: &[(String, String)],
) -> Vec<Block> {
    let mut inside = vec![Block::Markdown {
        value: format!("**Why:** {}", proposal.why),
    }];
    inside.extend(revision.map(|revision| revised_block(revision, proposal)));
    inside.extend(proposal.evidence.iter().flat_map(evidence_blocks));
    inside.extend(words(proposal));
    inside.push(code(
        diff_of(&proposal.change),
        preview_language(&proposal.change),
    ));
    inside.push(accept_block(proposal, claudes));
    inside.push(Block::Ask(accept_with_comments(&proposal.id)));
    inside.push(Block::Ask(deny(&proposal.id)));
    inside.push(more_choices(&proposal.id));
    let mut blocks = vec![card(
        &proposal.title,
        inside.len(),
        said_of(proposal),
        badges_of(proposal),
    )];
    blocks.extend(inside);
    blocks
}

pub fn applied_card(
    proposal: &Proposal,
    revision: Option<&Revision>,
    applied: &Applied,
    clock: u64,
) -> Vec<Block> {
    let mut inside = Vec::new();
    inside.extend(revision.map(|revision| revised_block(revision, proposal)));
    if matches!(proposal.change, Change::Task(_)) {
        inside.push(Block::Markdown {
            value: "Sent to your agent as a prompt. What it makes is a change in your copy, which Undo your changes… in Extensions covers.".to_owned(),
        });
    } else if can_undo(applied, clock) {
        inside.push(Block::Action(action("Undo", "undo", &proposal.id)));
        inside.push(Block::Markdown {
            value: format!(
                "Undo puts `{}` back as it was, for 30 days, as long as nothing has changed it since.",
                proposal.scope
            ),
        });
    }
    let mut blocks = vec![card(
        &proposal.title,
        inside.len(),
        match proposal.change {
            Change::Task(_) => "Sent to your agent".to_owned(),
            _ => format!("Applied · {}", proposal.scope),
        },
        vec![badge("Applied".to_owned(), Some(Tone::Ok), None)],
    )];
    blocks.extend(inside);
    blocks
}

pub fn rank(proposal: &Proposal) -> (u8, std::cmp::Reverse<u32>) {
    let verified =
        proposal.evidence.is_some() || proposal.quotes.iter().any(|quote| quote.verified);
    (u8::from(!verified), std::cmp::Reverse(proposal.days))
}

fn noticed(view: &View) -> Option<Block> {
    let facts: Vec<Fact> = view
        .noticed
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(kind, count)| Fact {
            label: noticed_name(*kind).to_owned(),
            value: count.to_string(),
            tone: None,
            quoted: None,
            detail: None,
            was: None,
            change: None,
        })
        .collect();
    (!facts.is_empty()).then(|| {
        Block::Facts(Facts {
            title: "What it noticed".to_owned(),
            facts,
            rows: Some(true),
        })
    })
}

fn noticed_name(kind: MomentKind) -> &'static str {
    match kind {
        MomentKind::Prompt => "Prompts you typed",
        MomentKind::SentForYou => "Prompts an extension sent for you",
        MomentKind::Steered => "Times you steered a running turn",
        MomentKind::Stopped => "Times you stopped Claude",
        MomentKind::Denied => "Approvals you denied",
        MomentKind::Answered => "Questions you answered in your words, or skipped",
        MomentKind::AnswerChanged => "Answers you changed",
        MomentKind::ToolFailed => "Failed tool calls",
        MomentKind::OlderReply => "Excerpts of an earlier reply you sent",
        MomentKind::SkillOutput => "Skills that printed a lot",
    }
}

fn last_review(view: &View) -> Vec<Block> {
    let Some(last) = view.last else {
        return Vec::new();
    };
    let (tone, label) = match &last.failed {
        Some(reason) => (
            Tone::Bad,
            format!("The last review didn't finish: {reason}"),
        ),
        None if last.found == 0 => (
            Tone::Idle,
            format!(
                "Last review: nothing to change · {} moments read",
                last.read
            ),
        ),
        None => (
            Tone::Info,
            format!(
                "Last review: {} found · {} moments read",
                last.found, last.read
            ),
        ),
    };
    vec![Block::Row(Row {
        tone: Some(tone),
        label,
        detail: (!last.note.is_empty()).then(|| last.note.clone()),
        panel: None,
        at: Some(U64(last.at.0)),
    })]
}

fn header(view: &View, open: usize) -> Block {
    let moments: u32 = view
        .noticed
        .iter()
        .filter(|(kind, _)| yours(*kind) || *kind == MomentKind::SentForYou)
        .map(|(_, count)| count)
        .sum();
    let mut badges = Vec::new();
    if open > 0 {
        badges.push(badge(format!("{open} open"), Some(Tone::Info), None));
    }
    let primary = (!view.reviewing).then(|| Action {
        label: "Review now".to_owned(),
        request: requested("review-now"),
        payload: "{}".to_owned(),
        strm: None,
        confirm: None,
    });
    Block::Header(Header {
        title: "Tune-ups".to_owned(),
        subtitle: Some(if view.reviewing {
            "Reviewing…".to_owned()
        } else {
            match moments {
                0 => "Nothing noted yet".to_owned(),
                1 => "1 thing you said or did noted".to_owned(),
                moments => format!("{moments} things you said or did noted"),
            }
        }),
        description: Some(
            "What slows you down with Claude. Nothing changes until you accept.".to_owned(),
        ),
        glyph: None,
        color: Some("teal".to_owned()),
        icon: Some("sliders".to_owned()),
        badges,
        primary,
        actions: Vec::new(),
        menu: Vec::new(),
    })
}

pub fn app(view: &View) -> Vec<Block> {
    let mut open: Vec<&Held> = view
        .held
        .iter()
        .filter(|held| matches!(held.state, TuneUpState::Open))
        .collect();
    open.sort_by_key(|held| rank(&held.proposal));
    let applied: Vec<(&Held, &Applied)> = view
        .held
        .iter()
        .rev()
        .filter_map(|held| match &held.state {
            TuneUpState::Applied(applied) => Some((held, applied)),
            _ => None,
        })
        .collect();
    let watching: Vec<&Held> = view
        .held
        .iter()
        .filter(|held| matches!(held.state, TuneUpState::Watching))
        .collect();
    let mut blocks = vec![header(view, open.len())];
    blocks.extend(last_review(view));
    if open.is_empty() && applied.is_empty() && watching.is_empty() {
        blocks.push(Block::Empty(EmptyState {
            icon: Some("sliders".to_owned()),
            title: "Nothing to tune yet".to_owned(),
            detail: Some(
                "Press Review now after you've worked with Claude for a while. A review that finds nothing says so."
                    .to_owned(),
            ),
            action: None,
        }));
    } else if !open.is_empty() {
        blocks.push(section("Friction", open.len()));
        blocks.extend(
            open.iter()
                .flat_map(|held| open_card(&held.proposal, held.revision.as_ref(), view.claudes)),
        );
    }
    if !applied.is_empty() {
        blocks.push(section("Applied", applied.len()));
        blocks.extend(applied.iter().flat_map(|(held, applied)| {
            applied_card(&held.proposal, held.revision.as_ref(), applied, view.clock)
        }));
    }
    if !watching.is_empty() {
        blocks.push(section("Watching", watching.len()));
        blocks.extend(watching.iter().map(|held| {
            Block::Row(Row {
                tone: Some(Tone::Idle),
                label: held.proposal.title.clone(),
                detail: Some("Not yet: kept under watch".to_owned()),
                panel: None,
                at: None,
            })
        }));
    }
    blocks.extend(noticed(view));
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::UNDO_MS;
    use crate::mozaic_tune::{Edit, Quote};

    fn proposal(days: u32, verified: bool) -> Proposal {
        Proposal {
            id: "r1-1".to_owned(),
            review: 1,
            title: "Ask before restarting".to_owned(),
            why: "You stopped it.".to_owned(),
            kind: ProposalKind::Rule,
            scope: "~/.claude/CLAUDE.md".to_owned(),
            quotes: vec![Quote {
                moment: 1,
                words: "don't restart the stack".to_owned(),
                verified,
                terminal: "terminal:a".to_owned(),
                folder: Some("/work/jis".to_owned()),
                at: U64(5),
            }],
            days,
            change: Change::Edit(Edit {
                path: "/home/.claude/CLAUDE.md".to_owned(),
                old: String::new(),
                new: "- Ask before restarting.".to_owned(),
            }),
            target_hash: String::new(),
            size: Some(120),
            budget: Some(6000),
            evidence: None,
        }
    }

    fn held(proposal: Proposal, state: TuneUpState) -> Held {
        Held {
            proposal,
            state,
            revision: None,
        }
    }

    fn view<'a>(held: &'a [Held], reviewing: bool) -> View<'a> {
        View {
            held,
            last: None,
            reviewing,
            clock: 0,
            noticed: &[],
            claudes: &[],
        }
    }

    #[test]
    fn a_card_holds_why_your_words_the_change_and_the_two_answers() {
        let blocks = open_card(&proposal(2, true), None, &[]);
        let Block::Card(card) = &blocks[0] else {
            panic!("{:?}", blocks[0])
        };
        assert_eq!(card.holds as usize, blocks.len() - 1);
        assert_eq!(card.said.as_deref(), Some("Friction · ~/.claude/CLAUDE.md"));
        assert_eq!(card.badges[0].text, "Recurring · 2 days");
        assert_eq!(card.badges[1].text, "Always-on · 120 characters");
        assert!(matches!(&blocks[1], Block::Markdown { value } if value.starts_with("**Why:**")));
        assert!(matches!(&blocks[2], Block::Facts(facts) if facts.title == "Your words"));
        assert!(matches!(&blocks[3], Block::Listing(_)));
        assert!(
            matches!(&blocks[4], Block::Code(code) if code.language.as_deref() == Some("diff"))
        );
        assert!(
            matches!(&blocks[5], Block::Action(action) if action.label == "Accept" && action.request == "mozaic:tune/accept")
        );
        assert!(
            matches!(&blocks[6], Block::Ask(ask) if ask.label == "Accept with comments…" && ask.asked.field == "comment" && ask.asked.request == "mozaic:tune/accept-with-comments")
        );
        assert!(
            matches!(&blocks[7], Block::Ask(ask) if ask.label == "Deny…" && ask.asked.field == "reason")
        );
        let Block::Menu(menu) = &blocks[8] else {
            panic!("{:?}", blocks[8])
        };
        assert_eq!(menu.text, "⋯");
        assert_eq!(menu.menu[0].label, "Not yet");
        assert!(matches!(&menu.menu[0].does, Does::Request(sent) if sent.request == "not-yet"));
        assert_eq!(menu.menu[1].label, "Request changes…");
        assert!(
            matches!(&menu.menu[1].does, Does::Ask(asked) if asked.request == "request-changes" && asked.field == "comment")
        );
    }

    fn automation() -> Proposal {
        use crate::mozaic_tune::{SkillNote, Task};
        let mut made = proposal(5, false);
        made.title = "Make a skill for restart then logs".to_owned();
        made.kind = ProposalKind::Skill;
        made.quotes.clear();
        made.size = None;
        made.change = Change::Skill(SkillNote {
            name: "restart-then-logs".to_owned(),
            description: "Restart, then read logs.".to_owned(),
            body: "Run `jis restart`, then `jis logs`.".to_owned(),
        });
        made.evidence = Some(Counter {
            id: "c1".to_owned(),
            kind: CounterKind::Pair,
            what: vec!["jis restart".to_owned(), "jis logs api".to_owned()],
            folder: Some("/work/jis".to_owned()),
            runs: 9,
            days: 5,
            last: vec![U64(1_000), U64(500)],
        });
        let _ = Task {
            fix: FixKind::Command,
            prompt: String::new(),
        };
        made
    }

    #[test]
    fn an_automation_card_shows_the_counts_the_fix_and_what_accept_writes() {
        let blocks = open_card(&automation(), None, &[]);
        let Block::Card(card) = &blocks[0] else {
            panic!("{:?}", blocks[0])
        };
        assert_eq!(card.said.as_deref(), Some("Automation"));
        assert_eq!(card.badges[0].text, "Recurring · 5 days");
        assert_eq!(card.badges[1].text, "A skill");
        assert_eq!(card.holds as usize, blocks.len() - 1);
        let Block::Facts(facts) = &blocks[2] else {
            panic!("{:?}", blocks[2])
        };
        assert_eq!(facts.title, "What it saw");
        assert_eq!(facts.facts[0].value, "9 times, on 5 days");
        assert_eq!(facts.facts[1].label, "Always together");
        assert!(
            matches!(&blocks[3], Block::Code(code) if code.language.as_deref() == Some("bash") && code.text == "jis restart\njis logs api")
        );
        let rows: Vec<&str> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Row(row) => Some(row.label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(rows, ["Last run", "Run before that"]);
        assert!(blocks.iter().any(|block| matches!(block, Block::Code(code) if code.text.starts_with("+ ~/.claude/skills/restart-then-logs/SKILL.md"))));
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, Block::Action(action) if action.label == "Accept"))
        );
    }

    #[test]
    fn a_task_card_asks_which_claude_and_defaults_to_the_one_used_last() {
        use crate::mozaic_tune::Task;
        let mut made = automation();
        made.kind = ProposalKind::Task;
        made.change = Change::Task(Task {
            fix: FixKind::Command,
            prompt: "Make a ⌘P command.".to_owned(),
        });
        let claudes = [
            ("terminal:b".to_owned(), "Claude in mozaic".to_owned()),
            ("terminal:a".to_owned(), "Claude in jis".to_owned()),
        ];
        let blocks = open_card(&made, None, &claudes);
        let form = blocks
            .iter()
            .find_map(|block| match block {
                Block::Form(form) => Some(form),
                _ => None,
            })
            .unwrap();
        assert_eq!(form.fields[0].name, "terminal");
        assert_eq!(form.fields[0].label, "Claude in");
        assert_eq!(form.fields[0].value, "terminal:b");
        assert!(
            matches!(&form.fields[0].input, FormInput::Choice { value } if value.len() == 2 && value[1].label == "Claude in jis")
        );
        assert_eq!(form.buttons[0].label, "Ask your agent to make it");
        assert_eq!(form.buttons[0].request, "mozaic:tune/accept-in");
        assert!(!blocks.iter().any(
            |block| matches!(block, Block::Action(action) if action.request == "mozaic:tune/accept")
        ));
        let friction = open_card(&proposal(2, true), None, &claudes);
        assert!(!friction.iter().any(|block| matches!(block, Block::Form(_))));
    }

    #[test]
    fn a_task_for_the_agent_says_so_on_its_button_and_has_no_undo() {
        use crate::mozaic_tune::Task;
        let mut made = automation();
        made.kind = ProposalKind::Task;
        made.change = Change::Task(Task {
            fix: FixKind::Command,
            prompt: "Make a ⌘P command.".to_owned(),
        });
        let blocks = open_card(&made, None, &[]);
        let Block::Card(card) = &blocks[0] else {
            panic!("{:?}", blocks[0])
        };
        assert_eq!(card.badges[1].text, "A ⌘P command");
        assert!(blocks.iter().any(|block| matches!(block, Block::Action(action) if action.label == "Ask your agent to make it")));
        let applied = Applied {
            at: U64(1),
            files: Vec::new(),
            setting: None,
        };
        let done = applied_card(&made, None, &applied, 1);
        assert!(
            !done
                .iter()
                .any(|block| matches!(block, Block::Action(action) if action.label == "Undo"))
        );
    }

    #[test]
    fn a_tune_up_under_watch_leaves_the_cards_and_is_listed_as_watching() {
        let held = [held(proposal(1, true), TuneUpState::Watching)];
        let blocks = app(&view(&held, false));
        assert!(!blocks.iter().any(|block| matches!(block, Block::Card(_))));
        assert!(!blocks.iter().any(|block| matches!(block, Block::Empty(_))));
        assert!(
            blocks.iter().any(
                |block| matches!(block, Block::Section(section) if section.title == "Watching")
            )
        );
    }

    fn revision() -> Revision {
        Revision {
            comment: "only for sketches".to_owned(),
            was: Change::Edit(Edit {
                path: "/home/.claude/CLAUDE.md".to_owned(),
                old: String::new(),
                new: "- Ask before restarting the stack.".to_owned(),
            }),
            said: "Limited the rule to sketches.".to_owned(),
        }
    }

    #[test]
    fn a_revised_card_quotes_the_comment_and_folds_what_changed_from_the_proposal() {
        let mut revised = proposal(2, true);
        revised.change = Change::Edit(Edit {
            path: "/home/.claude/CLAUDE.md".to_owned(),
            old: String::new(),
            new: "- For sketches only: ask before restarting the stack.".to_owned(),
        });
        let applied = Applied {
            at: U64(1_000),
            files: Vec::new(),
            setting: None,
        };
        let blocks = applied_card(&revised, Some(&revision()), &applied, 1_000);
        let Block::Facts(facts) = &blocks[1] else {
            panic!("{:?}", blocks[1])
        };
        assert_eq!(facts.title, "Revised");
        assert_eq!(facts.facts[0].value, "only for sketches");
        assert_eq!(facts.facts[0].quoted, Some(true));
        assert_eq!(facts.facts[1].value, "Limited the rule to sketches.");
        let detail = facts.facts[1].detail.as_ref().unwrap();
        assert_eq!(detail.label, "What changed from the proposal");
        assert_eq!(
            detail.text,
            "-- Ask before restarting the stack.\n+- For sketches only: ask before restarting the stack."
        );
        assert!(matches!(&blocks[2], Block::Action(action) if action.label == "Undo"));
        let plain = applied_card(&revised, None, &applied, 1_000);
        assert!(!plain.iter().any(|block| matches!(block, Block::Facts(_))));
    }

    #[test]
    fn open_tune_ups_list_recurring_first_and_those_without_your_words_last() {
        let held = [
            held(proposal(1, true), TuneUpState::Open),
            held(proposal(0, false), TuneUpState::Open),
            held(proposal(3, true), TuneUpState::Open),
        ];
        let blocks = app(&view(&held, false));
        let badges: Vec<String> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Card(card) => Some(card.badges[0].text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            badges,
            ["Recurring · 3 days", "Single day", "No words of yours"]
        );
    }

    #[test]
    fn an_empty_app_says_so_and_offers_review_now_while_a_review_runs_it_doesnt() {
        let blocks = app(&view(&[], false));
        assert!(matches!(&blocks[0], Block::Header(header) if header.primary.is_some()));
        assert!(blocks.iter().any(|block| matches!(block, Block::Empty(_))));
        let blocks = app(&view(&[], true));
        assert!(
            matches!(&blocks[0], Block::Header(header) if header.primary.is_none() && header.subtitle.as_deref() == Some("Reviewing…"))
        );
    }

    #[test]
    fn an_applied_card_offers_undo_for_thirty_days_only() {
        let applied = Applied {
            at: U64(1_000),
            files: Vec::new(),
            setting: None,
        };
        let held = [held(
            proposal(1, true),
            TuneUpState::Applied(applied.clone()),
        )];
        let within = View {
            clock: 1_000 + UNDO_MS - 1,
            ..view(&held, false)
        };
        assert!(
            app(&within)
                .iter()
                .any(|block| matches!(block, Block::Action(action) if action.label == "Undo"))
        );
        let after = View {
            clock: 1_000 + UNDO_MS,
            ..view(&held, false)
        };
        assert!(
            !app(&after)
                .iter()
                .any(|block| matches!(block, Block::Action(action) if action.label == "Undo"))
        );
    }

    #[test]
    fn a_setting_is_drawn_as_the_toml_it_changes() {
        let change = Change::Setting(SettingEdit {
            extension: "mozaic:agent".to_owned(),
            key: vec!["quiet-reads".to_owned()],
            was: "false".to_owned(),
            becomes: "true".to_owned(),
        });
        assert_eq!(
            diff_of(&change),
            " [extensions.\"mozaic:agent\"]\n-quiet-reads = false\n+quiet-reads = true"
        );
    }
}
