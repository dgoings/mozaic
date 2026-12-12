use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::mozaic_tune::{
    Applied, Change, Counter, Edit, FixKind, Kept, Known, MemoryNote, MomentKind, Proposal,
    ProposalKind, Quote, SettingEdit, SkillNote, Task, TuneUpState,
};
use crate::words::{cap, fingerprint, has_secret, neutralize, overlaps, word_set};

pub const MAX_PER_REVIEW: usize = 6;
pub const RULES_BUDGET: u32 = 6000;
pub const INDEX_BUDGET: u32 = 8000;
pub const MIN_QUOTE: usize = 10;
pub const MAX_CHANGE: usize = 1500;
pub const TITLE_LIMIT: usize = 90;
pub const WHY_LIMIT: usize = 600;
const GAP: char = '…';
pub const DAY_MS: u64 = 86_400_000;
pub const UNDO_MS: u64 = 30 * DAY_MS;
const CREDENTIAL_PLACES: [&str; 8] = [
    ".ssh",
    ".aws",
    ".gnupg",
    ".env",
    "keychain",
    ".netrc",
    ".npmrc",
    "credentials",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawQuote {
    pub moment: u32,
    pub words: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Raw {
    pub title: String,
    pub why: String,
    pub kind: String,
    pub project: String,
    pub quotes: Vec<RawQuote>,
    pub old: String,
    pub new: String,
    pub name: String,
    pub description: String,
    pub body: String,
    pub extension: String,
    pub key: Vec<String>,
    pub value: String,
    #[serde(default)]
    pub counter: String,
    #[serde(default)]
    pub fix: String,
    #[serde(default)]
    pub prompt: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Answer {
    pub proposals: Vec<Raw>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub extension: String,
    pub key: Vec<String>,
    pub value: String,
}

#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub home: &'a Path,
    pub moments: &'a [Kept],
    pub known: &'a [Known],
    pub settings: &'a [Leaf],
    pub counters: &'a [Counter],
}

pub fn can_undo(applied: &Applied, clock: u64) -> bool {
    clock < applied.at.0.saturating_add(UNDO_MS)
}

pub fn yours(kind: MomentKind) -> bool {
    matches!(
        kind,
        MomentKind::Prompt | MomentKind::Steered | MomentKind::Answered | MomentKind::AnswerChanged
    )
}

pub fn rules_path(home: &Path) -> PathBuf {
    home.join(".claude").join("CLAUDE.md")
}

pub fn skill_path(home: &Path, name: &str) -> PathBuf {
    home.join(".claude")
        .join("skills")
        .join(name)
        .join("SKILL.md")
}

pub fn skill_text(note: &SkillNote) -> String {
    format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}\n",
        note.name,
        note.description.replace('\n', " "),
        note.body.trim()
    )
}

pub fn project_key(folder: &str) -> String {
    folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

pub fn memory_dir(home: &Path, project: &str) -> PathBuf {
    home.join(".claude")
        .join("projects")
        .join(project_key(project))
        .join("memory")
}

pub fn shown_path(home: &Path, path: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn quote_found(words: &str, moment: &Kept) -> Option<String> {
    if !yours(moment.moment.kind) {
        return None;
    }
    let original: Vec<char> = moment.moment.words.chars().collect();
    let seen: Vec<char> = neutralize(&moment.moment.words).chars().collect();
    let mut from = 0;
    let mut shown = Vec::new();
    for part in words
        .split(GAP)
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let wanted: Vec<char> = neutralize(part).chars().collect();
        if wanted.len() < MIN_QUOTE {
            return None;
        }
        let at = find_from(&seen, &wanted, from)?;
        shown.push(original[at..at + wanted.len()].iter().collect::<String>());
        from = at + wanted.len();
    }
    (!shown.is_empty()).then(|| shown.join(&format!(" {GAP} ")))
}

fn find_from(seen: &[char], wanted: &[char], from: usize) -> Option<usize> {
    if wanted.is_empty() || seen.len() < wanted.len() {
        return None;
    }
    (from..=seen.len() - wanted.len()).find(|&at| seen[at..at + wanted.len()] == *wanted)
}

pub fn quotes_of(raw: &[RawQuote], moments: &[Kept]) -> Vec<Quote> {
    raw.iter()
        .filter_map(|quote| {
            let moment = moments.iter().find(|kept| kept.id == quote.moment)?;
            let found = quote_found(&quote.words, moment);
            Some(Quote {
                moment: quote.moment,
                words: found.clone().unwrap_or_else(|| cap(&quote.words, 300)),
                verified: found.is_some(),
                terminal: moment.moment.terminal.clone(),
                folder: moment.moment.folder.clone(),
                at: moment.moment.at,
            })
        })
        .collect()
}

pub fn days_of(quotes: &[Quote]) -> u32 {
    let mut days: Vec<u64> = quotes
        .iter()
        .filter(|quote| quote.verified)
        .map(|quote| quote.at.0 / DAY_MS)
        .collect();
    days.sort_unstable();
    days.dedup();
    days.len() as u32
}

pub fn safe_path(home: &Path, path: &Path) -> Result<(), String> {
    let below = path
        .strip_prefix(home)
        .map_err(|_| format!("{} isn't in your home folder", path.display()))?;
    if below.as_os_str().is_empty() {
        return Err(format!("{} isn't a file", path.display()));
    }
    if below.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_lowercase();
        CREDENTIAL_PLACES.iter().any(|place| name.contains(place))
    }) {
        return Err(format!("{} is a place for credentials", path.display()));
    }
    let mut at = home.to_path_buf();
    for part in below.components() {
        at.push(part);
        if let Ok(meta) = std::fs::symlink_metadata(&at) {
            if meta.file_type().is_symlink() {
                return Err(format!("{} is a link", at.display()));
            }
            if at == path && !meta.is_file() {
                return Err(format!("{} isn't a regular file", at.display()));
            }
        }
    }
    Ok(())
}

pub fn plain_name(name: &str) -> Result<(), String> {
    let fine = !name.is_empty()
        && name.len() <= 60
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-');
    if fine {
        Ok(())
    } else {
        Err(format!(
            "`{name}` isn't a plain name: lowercase letters, digits, and dashes"
        ))
    }
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("couldn't read {}: {error}", path.display())),
    }
}

pub fn edited(text: &str, old: &str, new: &str) -> Result<String, String> {
    if old.is_empty() {
        let mut joined = text.to_owned();
        if !joined.is_empty() && !joined.ends_with('\n') {
            joined.push('\n');
        }
        joined.push_str(new);
        if !joined.ends_with('\n') {
            joined.push('\n');
        }
        return Ok(joined);
    }
    match text.matches(old).count() {
        1 => Ok(text.replacen(old, new, 1)),
        0 => Err("the text to replace isn't in the file".to_owned()),
        _ => Err("the text to replace occurs more than once".to_owned()),
    }
}

pub fn indexed(text: &str, line: &str) -> String {
    let mut joined = text.to_owned();
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined.push_str(line);
    joined.push('\n');
    joined
}

pub fn memory_text(note: &MemoryNote) -> String {
    format!(
        "---\nname: {}\ndescription: {}\nmetadata:\n  node_type: memory\n  type: feedback\n---\n\n{}\n",
        note.file,
        note.description.replace('\n', " "),
        note.body.trim()
    )
}

pub fn index_line(title: &str, note: &MemoryNote) -> String {
    format!(
        "- [{}]({}.md) — {}",
        title.replace(['[', ']'], ""),
        note.file,
        note.description.replace('\n', " ")
    )
}

pub fn change_text(change: &Change) -> String {
    match change {
        Change::Edit(edit) => format!("{}\n{}", edit.old, edit.new),
        Change::Memory(note) => format!("{}\n{}\n{}", note.file, note.description, note.body),
        Change::Setting(setting) => format!(
            "{} {} {}",
            setting.extension,
            setting.key.join("."),
            setting.becomes
        ),
        Change::Skill(note) => format!("{}\n{}\n{}", note.name, note.description, note.body),
        Change::Task(task) => task.prompt.clone(),
    }
}

fn similar_to_a_denial(change: &Change, known: &[Known]) -> bool {
    let words = word_set(&change_text(change));
    known
        .iter()
        .filter(|known| matches!(known.state, TuneUpState::Denied { .. }))
        .any(|known| overlaps(&words, &word_set(&known.text)))
}

fn already_proposed(change: &Change, known: &[Known]) -> bool {
    let words = word_set(&change_text(change));
    known
        .iter()
        .filter(|known| matches!(known.state, TuneUpState::Open | TuneUpState::Applied(_)))
        .any(|known| {
            let theirs = word_set(&known.text);
            words == theirs || overlaps(&words, &theirs) && words.len().abs_diff(theirs.len()) <= 2
        })
}

struct Planned {
    kind: ProposalKind,
    scope: String,
    change: Change,
    target_hash: String,
    size: Option<u32>,
    budget: Option<u32>,
    evidence: Option<Counter>,
}

fn plan_rule(raw: &Raw, home: &Path) -> Result<Planned, String> {
    let path = rules_path(home);
    safe_path(home, &path)?;
    let before = read_text(&path)?;
    let text = before.clone().unwrap_or_default();
    if raw.new.trim().is_empty() {
        return Err("a rule with no text".to_owned());
    }
    let after = edited(&text, &raw.old, &raw.new)?;
    grows_within(&text, &after, RULES_BUDGET, "your rules")?;
    Ok(Planned {
        kind: ProposalKind::Rule,
        scope: shown_path(home, &path),
        change: Change::Edit(Edit {
            path: path.display().to_string(),
            old: raw.old.clone(),
            new: raw.new.clone(),
        }),
        target_hash: before.map(|text| fingerprint(&text)).unwrap_or_default(),
        size: Some(after.chars().count() as u32),
        budget: Some(RULES_BUDGET),
        evidence: None,
    })
}

fn grows_within(before: &str, after: &str, budget: u32, what: &str) -> Result<(), String> {
    let (was, now) = (before.chars().count() as u32, after.chars().count() as u32);
    if now > budget && now > was {
        Err(format!(
            "{what} would grow to {now} characters, past its budget of {budget}"
        ))
    } else {
        Ok(())
    }
}

fn plan_memory(raw: &Raw, title: &str, ctx: &Context) -> Result<Planned, String> {
    let known_folder = ctx
        .moments
        .iter()
        .filter_map(|kept| kept.moment.folder.as_deref())
        .any(|folder| folder == raw.project);
    if !known_folder {
        return Err(format!("`{}` isn't a folder you worked in", raw.project));
    }
    plain_name(&raw.name)?;
    if raw.body.trim().is_empty() || raw.description.trim().is_empty() {
        return Err("a memory needs a description and a body".to_owned());
    }
    let dir = memory_dir(ctx.home, &raw.project);
    let file = dir.join(format!("{}.md", raw.name));
    let index = dir.join("MEMORY.md");
    safe_path(ctx.home, &file)?;
    safe_path(ctx.home, &index)?;
    if file.exists() {
        return Err(format!("{} already exists", raw.name));
    }
    let note = MemoryNote {
        project: raw.project.clone(),
        file: raw.name.clone(),
        description: cap(&raw.description, 200),
        body: raw.body.clone(),
    };
    let before = read_text(&index)?;
    let text = before.clone().unwrap_or_default();
    let after = indexed(&text, &index_line(title, &note));
    grows_within(&text, &after, INDEX_BUDGET, "the memory index")?;
    Ok(Planned {
        kind: ProposalKind::Memory,
        scope: shown_path(ctx.home, &file),
        change: Change::Memory(note),
        target_hash: before.map(|text| fingerprint(&text)).unwrap_or_default(),
        size: Some(after.chars().count() as u32),
        budget: Some(INDEX_BUDGET),
        evidence: None,
    })
}

fn plan_setting(raw: &Raw, ctx: &Context) -> Result<Planned, String> {
    let leaf = ctx
        .settings
        .iter()
        .find(|leaf| {
            (leaf.extension == raw.extension
                || leaf.extension.rsplit(':').next() == Some(&raw.extension))
                && leaf.key == raw.key
        })
        .ok_or_else(|| format!("{} has no setting {}", raw.extension, raw.key.join(".")))?;
    let becomes: serde_json::Value =
        serde_json::from_str(&raw.value).map_err(|_| format!("`{}` isn't a value", raw.value))?;
    if becomes.is_object() || becomes.is_array() {
        return Err("only a plain value can be proposed".to_owned());
    }
    if serde_json::from_str::<serde_json::Value>(&leaf.value)
        .ok()
        .as_ref()
        == Some(&becomes)
    {
        return Err("the setting already has that value".to_owned());
    }
    Ok(Planned {
        kind: ProposalKind::Setting,
        scope: format!("{} · {}", leaf.extension, leaf.key.join(".")),
        change: Change::Setting(SettingEdit {
            extension: leaf.extension.clone(),
            key: leaf.key.clone(),
            was: leaf.value.clone(),
            becomes: becomes.to_string(),
        }),
        target_hash: String::new(),
        size: None,
        budget: None,
        evidence: None,
    })
}

fn counted(raw: &Raw, ctx: &Context) -> Result<Counter, String> {
    ctx.counters
        .iter()
        .find(|counter| counter.id == raw.counter)
        .cloned()
        .ok_or_else(|| format!("`{}` isn't one of the counts Tune-ups kept", raw.counter))
}

fn plan_skill(raw: &Raw, ctx: &Context) -> Result<Planned, String> {
    let evidence = counted(raw, ctx)?;
    plain_name(&raw.name)?;
    if raw.body.trim().is_empty() || raw.description.trim().is_empty() {
        return Err("a skill needs a description and a body".to_owned());
    }
    let file = skill_path(ctx.home, &raw.name);
    safe_path(ctx.home, &file)?;
    if file.exists() {
        return Err(format!("the skill {} already exists", raw.name));
    }
    Ok(Planned {
        kind: ProposalKind::Skill,
        scope: shown_path(ctx.home, &file),
        change: Change::Skill(SkillNote {
            name: raw.name.clone(),
            description: cap(&raw.description, 200),
            body: raw.body.clone(),
        }),
        target_hash: String::new(),
        size: None,
        budget: None,
        evidence: Some(evidence),
    })
}

fn plan_task(raw: &Raw, ctx: &Context) -> Result<Planned, String> {
    let evidence = counted(raw, ctx)?;
    let fix = match raw.fix.as_str() {
        "panel" => FixKind::Panel,
        "command" => FixKind::Command,
        "extension" => FixKind::Extension,
        other => return Err(format!("`{other}` isn't a fix for your agent to make")),
    };
    if raw.prompt.trim().is_empty() {
        return Err("a task needs a prompt".to_owned());
    }
    Ok(Planned {
        kind: ProposalKind::Task,
        scope: "Your agent".to_owned(),
        change: Change::Task(Task {
            fix,
            prompt: raw.prompt.clone(),
        }),
        target_hash: String::new(),
        size: None,
        budget: None,
        evidence: Some(evidence),
    })
}

pub fn check(raw: &Raw, review: u32, index: usize, ctx: &Context) -> Result<Proposal, String> {
    let title = cap(raw.title.trim(), TITLE_LIMIT);
    if title.is_empty() || raw.why.trim().is_empty() {
        return Err("a tune-up needs a title and a reason".to_owned());
    }
    let written = [
        &raw.new,
        &raw.body,
        &raw.description,
        &raw.value,
        &raw.prompt,
    ];
    if written.iter().any(|text| has_secret(text)) {
        return Err(format!("“{title}” has text shaped like a credential"));
    }
    if [&raw.old, &raw.new, &raw.body, &raw.prompt]
        .iter()
        .any(|text| text.chars().count() > MAX_CHANGE)
    {
        return Err(format!("“{title}” changes too much at once"));
    }
    let planned = match raw.kind.as_str() {
        "rule" => plan_rule(raw, ctx.home),
        "memory" => plan_memory(raw, &title, ctx),
        "setting" => plan_setting(raw, ctx),
        "skill" => plan_skill(raw, ctx),
        "task" => plan_task(raw, ctx),
        other => Err(format!("`{other}` isn't a kind of tune-up")),
    }
    .map_err(|reason| format!("“{title}”: {reason}"))?;
    if similar_to_a_denial(&planned.change, ctx.known) {
        return Err(format!("“{title}” is close to one you denied"));
    }
    if already_proposed(&planned.change, ctx.known) {
        return Err(format!("“{title}” repeats a tune-up you already have"));
    }
    let quotes = quotes_of(&raw.quotes, ctx.moments);
    Ok(Proposal {
        id: format!("r{review}-{}", index + 1),
        review,
        title,
        why: cap(raw.why.trim(), WHY_LIMIT),
        kind: planned.kind,
        scope: planned.scope,
        days: planned
            .evidence
            .as_ref()
            .map_or_else(|| days_of(&quotes), |counter| counter.days),
        quotes,
        change: planned.change,
        target_hash: planned.target_hash,
        size: planned.size,
        budget: planned.budget,
        evidence: planned.evidence,
    })
}

pub fn raw_of(proposal: &Proposal) -> Raw {
    let mut raw = Raw {
        title: proposal.title.clone(),
        why: proposal.why.clone(),
        kind: String::new(),
        project: String::new(),
        quotes: proposal
            .quotes
            .iter()
            .map(|quote| RawQuote {
                moment: quote.moment,
                words: quote.words.clone(),
            })
            .collect(),
        old: String::new(),
        new: String::new(),
        name: String::new(),
        description: String::new(),
        body: String::new(),
        extension: String::new(),
        key: Vec::new(),
        value: String::new(),
        counter: proposal
            .evidence
            .as_ref()
            .map(|counter| counter.id.clone())
            .unwrap_or_default(),
        fix: String::new(),
        prompt: String::new(),
    };
    match &proposal.change {
        Change::Edit(edit) => {
            raw.kind = "rule".to_owned();
            raw.old = edit.old.clone();
            raw.new = edit.new.clone();
        }
        Change::Memory(note) => {
            raw.kind = "memory".to_owned();
            raw.project = note.project.clone();
            raw.name = note.file.clone();
            raw.description = note.description.clone();
            raw.body = note.body.clone();
        }
        Change::Setting(setting) => {
            raw.kind = "setting".to_owned();
            raw.extension = setting.extension.clone();
            raw.key = setting.key.clone();
            raw.value = setting.becomes.clone();
        }
        Change::Skill(note) => {
            raw.kind = "skill".to_owned();
            raw.name = note.name.clone();
            raw.description = note.description.clone();
            raw.body = note.body.clone();
        }
        Change::Task(task) => {
            raw.kind = "task".to_owned();
            raw.fix = fix_name(task.fix).to_owned();
            raw.prompt = task.prompt.clone();
        }
    }
    raw
}

pub fn fix_name(fix: FixKind) -> &'static str {
    match fix {
        FixKind::Panel => "panel",
        FixKind::Skill => "skill",
        FixKind::Setting => "setting",
        FixKind::Command => "command",
        FixKind::Extension => "extension",
    }
}

pub fn fix_of(change: &Change) -> Option<FixKind> {
    match change {
        Change::Edit(_) | Change::Memory(_) => None,
        Change::Setting(_) => Some(FixKind::Setting),
        Change::Skill(_) => Some(FixKind::Skill),
        Change::Task(task) => Some(task.fix),
    }
}

pub fn revised(
    answer: &Answer,
    held: &Proposal,
    ctx: &Context,
) -> Result<(Proposal, String), String> {
    let [raw] = answer.proposals.as_slice() else {
        return Err("Claude didn't answer with one revised change".to_owned());
    };
    let known: Vec<Known> = ctx
        .known
        .iter()
        .filter(|known| known.id != held.id)
        .cloned()
        .collect();
    let counters: Vec<Counter> = held.evidence.iter().cloned().collect();
    let others = Context {
        known: &known,
        counters: &counters,
        ..*ctx
    };
    let mut proposal = check(raw, held.review, 0, &others)?;
    proposal.id = held.id.clone();
    if !proposal.quotes.iter().any(|quote| quote.verified) {
        proposal.quotes = held.quotes.clone();
        proposal.days = held.days;
    }
    Ok((proposal, cap(answer.note.trim(), WHY_LIMIT)))
}

pub fn written_text(change: &Change) -> String {
    match change {
        Change::Edit(edit) => edit.new.clone(),
        Change::Memory(note) => note.body.clone(),
        Change::Setting(setting) => {
            format!("{} = {}", setting.key.join("."), setting.becomes)
        }
        Change::Skill(note) => note.body.clone(),
        Change::Task(task) => task.prompt.clone(),
    }
}

pub fn checked(answer: &Answer, review: u32, ctx: &Context) -> (Vec<Proposal>, Vec<String>) {
    let mut proposals: Vec<Proposal> = Vec::new();
    let mut dropped = Vec::new();
    for raw in &answer.proposals {
        if proposals.len() == MAX_PER_REVIEW {
            dropped.push(format!(
                "“{}”: more than {MAX_PER_REVIEW} in one review",
                raw.title
            ));
            continue;
        }
        let known: Vec<Known> = ctx
            .known
            .iter()
            .cloned()
            .chain(proposals.iter().map(|made| Known {
                id: made.id.clone(),
                title: made.title.clone(),
                text: change_text(&made.change),
                state: TuneUpState::Open,
            }))
            .collect();
        let with_made = Context {
            known: &known,
            ..*ctx
        };
        match check(raw, review, proposals.len(), &with_made) {
            Ok(proposal) => proposals.push(proposal),
            Err(reason) => dropped.push(reason),
        }
    }
    (proposals, dropped)
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;

    use super::*;
    use crate::mozaic_tune::Moment;

    fn moment(id: u32, kind: MomentKind, words: &str, at: u64) -> Kept {
        Kept {
            id,
            moment: Moment {
                kind,
                terminal: "terminal:a".to_owned(),
                folder: Some("/work/jis".to_owned()),
                turn: 1,
                at: U64(at),
                words: words.to_owned(),
                before: None,
                marks: Vec::new(),
            },
        }
    }

    fn raw(kind: &str) -> Raw {
        Raw {
            title: "Ask before restarting".to_owned(),
            why: "You stopped it twice.".to_owned(),
            kind: kind.to_owned(),
            project: String::new(),
            quotes: vec![RawQuote {
                moment: 1,
                words: "don't restart the stack".to_owned(),
            }],
            old: String::new(),
            new: "- Ask before restarting the stack.".to_owned(),
            name: String::new(),
            description: String::new(),
            body: String::new(),
            extension: String::new(),
            key: Vec::new(),
            value: String::new(),
            counter: String::new(),
            fix: String::new(),
            prompt: String::new(),
        }
    }

    fn home_with_rules(text: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        std::fs::write(rules_path(home.path()), text).unwrap();
        home
    }

    fn moments() -> Vec<Kept> {
        vec![
            moment(
                1,
                MomentKind::Prompt,
                "stop, don't restart the stack, I'm testing",
                1_000,
            ),
            moment(
                2,
                MomentKind::Stopped,
                "stopped by you, long text here",
                2_000,
            ),
        ]
    }

    #[test]
    fn a_quote_is_verified_against_the_moment_and_shown_as_you_wrote_it() {
        let kept = moment(
            1,
            MomentKind::Prompt,
            "no, use <bun> for this and `again` later",
            0,
        );
        assert_eq!(
            quote_found("use ‹bun› for this … 'again' later", &kept).as_deref(),
            Some("use <bun> for this … `again` later")
        );
        assert!(quote_found("use bun", &kept).is_none());
        assert!(quote_found("not in the moment at all", &kept).is_none());
        assert!(quote_found("'again' later … use <bun> for this", &kept).is_none());
        let stopped = moment(2, MomentKind::Stopped, "the turn was stopped here", 0);
        assert!(quote_found("the turn was stopped", &stopped).is_none());
    }

    #[test]
    fn a_rule_is_checked_against_the_file_and_keeps_its_fingerprint() {
        let home = home_with_rules("# Rules\n- one\n");
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        let proposal = check(&raw("rule"), 3, 0, &ctx).unwrap();
        assert_eq!(proposal.id, "r3-1");
        assert_eq!(proposal.scope, "~/.claude/CLAUDE.md");
        assert_eq!(proposal.target_hash, fingerprint("# Rules\n- one\n"));
        assert!(proposal.quotes[0].verified);
        assert_eq!(proposal.days, 1);
        assert_eq!(proposal.budget, Some(RULES_BUDGET));
    }

    #[test]
    fn a_revision_is_checked_like_a_review_keeps_the_id_and_its_own_card_isnt_a_repeat() {
        let home = home_with_rules("# Rules\n- one\n");
        let moments = moments();
        let first = check(
            &raw("rule"),
            3,
            0,
            &Context {
                home: home.path(),
                moments: &moments,
                known: &[],
                settings: &[],
                counters: &[],
            },
        )
        .unwrap();
        let known = [Known {
            id: first.id.clone(),
            title: first.title.clone(),
            text: change_text(&first.change),
            state: TuneUpState::Open,
        }];
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &known,
            settings: &[],
            counters: &[],
        };
        let mut narrower = raw("rule");
        narrower.new = "- For sketches only: ask before restarting the stack.".to_owned();
        narrower.quotes.clear();
        let answer = Answer {
            proposals: vec![narrower.clone()],
            note: "Limited it to sketches.".to_owned(),
        };
        let (proposal, said) = revised(&answer, &first, &ctx).unwrap();
        assert_eq!(proposal.id, first.id);
        assert_eq!(said, "Limited it to sketches.");
        assert!(matches!(&proposal.change, Change::Edit(edit) if edit.new.contains("sketches")));
        assert_eq!(proposal.quotes, first.quotes);
        let mut leaking = narrower.clone();
        leaking.new = "- token sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789".to_owned();
        let leaked = Answer {
            proposals: vec![leaking],
            note: String::new(),
        };
        assert!(
            revised(&leaked, &first, &ctx)
                .unwrap_err()
                .contains("credential")
        );
        let two = Answer {
            proposals: vec![narrower.clone(), narrower],
            note: String::new(),
        };
        assert!(revised(&two, &first, &ctx).is_err());
        let none = Answer {
            proposals: Vec::new(),
            note: String::new(),
        };
        assert!(revised(&none, &first, &ctx).is_err());
    }

    fn counter(id: &str) -> Counter {
        Counter {
            id: id.to_owned(),
            kind: crate::mozaic_tune::CounterKind::Pair,
            what: vec!["jis restart".to_owned(), "jis logs api".to_owned()],
            folder: Some("/work/jis".to_owned()),
            runs: 9,
            days: 5,
            last: vec![U64(9)],
        }
    }

    fn automation(kind: &str) -> Raw {
        let mut raw = raw(kind);
        raw.quotes.clear();
        raw.title = "Make a skill for restart then logs".to_owned();
        raw.counter = "c1".to_owned();
        raw.new = String::new();
        raw.name = "restart-then-logs".to_owned();
        raw.description = "Restart a service, then read its logs.".to_owned();
        raw.body = "Run `jis restart <service>`, then `jis logs <service>`.".to_owned();
        raw.fix = "command".to_owned();
        raw.prompt =
            "Make a ⌘P command that restarts a service and then shows its logs.".to_owned();
        raw
    }

    #[test]
    fn an_automation_rests_on_a_counter_tune_ups_kept_and_takes_its_days_from_it() {
        let home = home_with_rules("");
        let counters = [counter("c1")];
        let ctx = Context {
            home: home.path(),
            moments: &[],
            known: &[],
            settings: &[],
            counters: &counters,
        };
        let skill = check(&automation("skill"), 1, 0, &ctx).unwrap();
        assert_eq!(skill.kind, ProposalKind::Skill);
        assert_eq!(skill.days, 5);
        assert_eq!(skill.evidence.as_ref().unwrap().runs, 9);
        assert!(
            skill
                .scope
                .ends_with(".claude/skills/restart-then-logs/SKILL.md")
        );
        assert_eq!(fix_of(&skill.change), Some(FixKind::Skill));
        let task = check(&automation("task"), 1, 1, &ctx).unwrap();
        assert_eq!(task.kind, ProposalKind::Task);
        assert_eq!(fix_of(&task.change), Some(FixKind::Command));
        let mut unknown = automation("skill");
        unknown.counter = "c9".to_owned();
        assert!(check(&unknown, 1, 0, &ctx).unwrap_err().contains("c9"));
        let mut extension = automation("task");
        extension.fix = "hook".to_owned();
        assert!(check(&extension, 1, 0, &ctx).unwrap_err().contains("hook"));
        let mut leaking = automation("task");
        leaking.prompt = "use sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789".to_owned();
        assert!(
            check(&leaking, 1, 0, &ctx)
                .unwrap_err()
                .contains("credential")
        );
        std::fs::create_dir_all(
            skill_path(home.path(), "restart-then-logs")
                .parent()
                .unwrap(),
        )
        .unwrap();
        std::fs::write(skill_path(home.path(), "restart-then-logs"), "x").unwrap();
        assert!(
            check(&automation("skill"), 1, 0, &ctx)
                .unwrap_err()
                .contains("already exists")
        );
    }

    #[test]
    fn a_proposal_becomes_the_raw_shape_the_reviser_reads_and_answers_in() {
        let home = home_with_rules("# Rules\n- one\n");
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        let proposal = check(&raw("rule"), 1, 0, &ctx).unwrap();
        let again = raw_of(&proposal);
        assert_eq!(again.kind, "rule");
        assert_eq!(again.new, "- Ask before restarting the stack.");
        assert_eq!(again.quotes[0].moment, 1);
        assert!(check(&again, 1, 0, &ctx).is_ok());
    }

    #[test]
    fn an_edit_whose_old_text_is_missing_or_repeated_is_dropped() {
        let home = home_with_rules("- a\n- a\n- b\n");
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        let mut edit = raw("rule");
        edit.old = "- a".to_owned();
        assert!(
            check(&edit, 1, 0, &ctx)
                .unwrap_err()
                .contains("more than once")
        );
        edit.old = "- zzz".to_owned();
        assert!(
            check(&edit, 1, 0, &ctx)
                .unwrap_err()
                .contains("isn't in the file")
        );
        edit.old = "- b".to_owned();
        edit.new = "- b\n- Ask before restarting.".to_owned();
        assert!(check(&edit, 1, 0, &ctx).is_ok());
    }

    #[test]
    fn credentials_oversized_text_and_unplain_names_are_refused() {
        let home = home_with_rules("");
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        let mut secret = raw("rule");
        secret.new = "- use ghp_abcdefghijklmnopqrstuvwxyz0123 always".to_owned();
        assert!(
            check(&secret, 1, 0, &ctx)
                .unwrap_err()
                .contains("credential")
        );
        let mut long = raw("rule");
        long.new = "x".repeat(MAX_CHANGE + 1);
        assert!(check(&long, 1, 0, &ctx).unwrap_err().contains("too much"));
        let mut memory = raw("memory");
        memory.project = "/work/jis".to_owned();
        memory.name = "../escape".to_owned();
        memory.description = "d".to_owned();
        memory.body = "b".to_owned();
        assert!(
            check(&memory, 1, 0, &ctx)
                .unwrap_err()
                .contains("plain name")
        );
        memory.project = "/elsewhere".to_owned();
        memory.name = "fine".to_owned();
        assert!(
            check(&memory, 1, 0, &ctx)
                .unwrap_err()
                .contains("worked in")
        );
    }

    #[test]
    fn growing_past_the_budget_is_refused_but_shrinking_is_not() {
        let big = format!(
            "{}\n- an old rule worth cutting\n",
            "z".repeat(RULES_BUDGET as usize + 10)
        );
        let home = home_with_rules(&big);
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        assert!(
            check(&raw("rule"), 1, 0, &ctx)
                .unwrap_err()
                .contains("budget")
        );
        let mut shrink = raw("rule");
        shrink.old = "- an old rule worth cutting".to_owned();
        shrink.new = "- Ask before restarting.".to_owned();
        assert!(check(&shrink, 1, 0, &ctx).is_ok());
    }

    #[test]
    fn a_change_close_to_a_denied_one_or_a_repeat_is_refused() {
        let home = home_with_rules("");
        let moments = moments();
        let denied = Known {
            id: "r1-1".to_owned(),
            title: "t".to_owned(),
            text: "x\n\n- Ask before restarting the local stack always.".to_owned(),
            state: TuneUpState::Denied { value: None },
        };
        let denied_known = denied.clone();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: std::slice::from_ref(&denied_known),
            settings: &[],
            counters: &[],
        };
        assert!(
            check(&raw("rule"), 2, 0, &ctx)
                .unwrap_err()
                .contains("denied")
        );
        let open = Known {
            state: TuneUpState::Open,
            ..denied
        };
        let ctx = Context {
            known: std::slice::from_ref(&open),
            ..ctx
        };
        assert!(
            check(&raw("rule"), 2, 0, &ctx)
                .unwrap_err()
                .contains("already")
        );
    }

    #[test]
    fn a_setting_must_exist_and_change_to_a_plain_value() {
        let home = home_with_rules("");
        let moments = moments();
        let leaves = [Leaf {
            extension: "mozaic:agent".to_owned(),
            key: vec!["quiet-reads".to_owned()],
            value: "false".to_owned(),
        }];
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &leaves,
            counters: &[],
        };
        let mut setting = raw("setting");
        setting.extension = "agent".to_owned();
        setting.key = vec!["quiet-reads".to_owned()];
        setting.value = "true".to_owned();
        let proposal = check(&setting, 1, 0, &ctx).unwrap();
        assert_eq!(proposal.scope, "mozaic:agent · quiet-reads");
        match proposal.change {
            Change::Setting(edit) => assert_eq!(
                (edit.was.as_str(), edit.becomes.as_str()),
                ("false", "true")
            ),
            other => panic!("{other:?}"),
        }
        setting.value = "false".to_owned();
        assert!(check(&setting, 1, 0, &ctx).unwrap_err().contains("already"));
        setting.key = vec!["nope".to_owned()];
        assert!(
            check(&setting, 1, 0, &ctx)
                .unwrap_err()
                .contains("no setting")
        );
    }

    #[test]
    fn at_most_six_are_kept_and_the_rest_say_why_they_were_dropped() {
        let home = home_with_rules("");
        let moments = moments();
        let ctx = Context {
            home: home.path(),
            moments: &moments,
            known: &[],
            settings: &[],
            counters: &[],
        };
        let proposals = (0..8)
            .map(|n| {
                let mut each = raw("rule");
                each.title = format!("Rule {n}");
                each.new = format!(
                    "- {}",
                    [
                        "tabs beat spaces",
                        "commit small pieces",
                        "name branches after tickets",
                        "prefer rebase over merge",
                        "write failing tests first",
                        "keep functions short",
                        "avoid global state",
                        "document public interfaces"
                    ][n]
                );
                each
            })
            .collect();
        let answer = Answer {
            proposals,
            note: String::new(),
        };
        let (kept, dropped) = checked(&answer, 4, &ctx);
        assert_eq!(kept.len(), MAX_PER_REVIEW);
        assert_eq!(dropped.len(), 2);
        assert_eq!(kept[5].id, "r4-6");
    }

    #[test]
    fn days_count_each_day_once_and_only_for_verified_quotes() {
        let quote = |at: u64, verified: bool| Quote {
            moment: 1,
            words: String::new(),
            verified,
            terminal: String::new(),
            folder: None,
            at: U64(at),
        };
        let quotes = [
            quote(1_000, true),
            quote(2_000, true),
            quote(DAY_MS * 3, true),
            quote(DAY_MS * 9, false),
        ];
        assert_eq!(days_of(&quotes), 2);
    }

    #[test]
    fn credential_places_and_links_are_not_safe_paths() {
        let home = tempfile::tempdir().unwrap();
        let safe = |path: &Path| safe_path(home.path(), path);
        assert!(safe(&home.path().join(".ssh").join("config")).is_err());
        assert!(safe(&home.path().join(".env")).is_err());
        assert!(safe(Path::new("/etc/passwd")).is_err());
        let target = home.path().join("real.md");
        std::fs::write(&target, "x").unwrap();
        let link = home.path().join("link.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(safe(&link).unwrap_err().contains("link"));
        assert!(safe(&target).is_ok());
        assert!(safe(&home.path().join("missing.md")).is_ok());
        assert!(safe(home.path()).is_err());
    }

    #[test]
    fn a_project_key_is_the_folder_with_every_odd_character_a_dash() {
        assert_eq!(
            project_key("/Users/autumn.rockwell/source/mozaic"),
            "-Users-autumn-rockwell-source-mozaic"
        );
    }
}
