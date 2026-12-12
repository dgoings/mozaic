use mozaic_ui::{Banner, Bar, Block, Item, Row, Tone};
use serde::{Deserialize, Serialize};

use crate::mozaic_agent::{LimitStatus, LimitWarning, LimitWindow, UsageLimit};
use crate::usage::{capitalized, named, reached};

const NO_READING: &str = "Claude usage: no reading yet";
const HEARD: &str = "Mozaic hears your usage when one of its Claude sessions gets a reply, so Claude used elsewhere shows here only then.";
const STOPPED: &str = "Claude stops in every terminal until then.";

#[derive(Clone, Serialize, Deserialize)]
struct Passed {
    window: LimitWindow,
    resets: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Usage {
    limits: Vec<UsageLimit>,
    passed: Vec<Passed>,
}

fn order(window: LimitWindow) -> u8 {
    match window {
        LimitWindow::FiveHour => 0,
        LimitWindow::SevenDay => 1,
        LimitWindow::SevenDayOpus => 2,
        LimitWindow::SevenDaySonnet => 3,
        LimitWindow::Overage => 4,
    }
}

fn used(limit: &UsageLimit) -> u8 {
    if limit.status == LimitStatus::Reached {
        100
    } else {
        limit.used.unwrap_or_default()
    }
}

fn tone(limit: &UsageLimit) -> Option<Tone> {
    match (limit.status, limit.warned) {
        (LimitStatus::Reached, _) | (_, Some(LimitWarning::Again)) => Some(Tone::Bad),
        (_, Some(LimitWarning::First)) => Some(Tone::Warn),
        (_, None) => None,
    }
}

fn read_out(limit: &UsageLimit) -> String {
    let resets = limit
        .resets
        .as_ref()
        .map_or_else(String::new, |resets| format!(", resets {resets}"));
    if limit.status == LimitStatus::Reached {
        format!("{} reached{resets}", named(limit.window))
    } else {
        format!("{} {}%{resets}", named(limit.window), used(limit))
    }
}

fn standing(limit: &UsageLimit) -> Option<String> {
    let resets = limit
        .resets
        .as_deref()
        .map(|resets| format!("resets {resets}"));
    match (limit.status == LimitStatus::Reached, resets) {
        (true, Some(resets)) => Some(format!("reached · {resets}")),
        (true, None) => Some("reached".to_owned()),
        (false, resets) => resets,
    }
}

fn passed_at(passed: &Passed) -> String {
    passed
        .resets
        .as_ref()
        .map_or_else(|| "reset".to_owned(), |resets| format!("reset at {resets}"))
}

impl Usage {
    pub fn read(&mut self, limit: UsageLimit) {
        self.passed.retain(|passed| passed.window != limit.window);
        self.limits.retain(|kept| kept.window != limit.window);
        let at = self
            .limits
            .iter()
            .position(|kept| order(kept.window) > order(limit.window))
            .unwrap_or(self.limits.len());
        self.limits.insert(at, limit);
    }

    pub fn reset(&mut self, window: LimitWindow) {
        let Some(at) = self.limits.iter().position(|kept| kept.window == window) else {
            return;
        };
        let limit = self.limits.remove(at);
        self.passed.retain(|passed| passed.window != window);
        self.passed.push(Passed {
            window,
            resets: limit.resets,
        });
    }

    pub fn limits(&self) -> Vec<UsageLimit> {
        self.limits.clone()
    }

    fn nearest(&self) -> Option<&UsageLimit> {
        self.limits.iter().rev().max_by_key(|limit| used(limit))
    }

    pub fn status(&self) -> Item {
        let (text, detail, tone) = match self.nearest() {
            Some(nearest) => {
                let all: Vec<String> = self.limits.iter().map(read_out).collect();
                let detail = format!("Claude usage: {}", all.join("; "));
                let warned = tone(nearest);
                let text = if warned.is_some() {
                    format!("{}%", used(nearest))
                } else {
                    String::new()
                };
                (text, detail, warned)
            }
            None => {
                let passed: Vec<String> = self
                    .passed
                    .iter()
                    .map(|passed| format!("{} {}", named(passed.window), passed_at(passed)))
                    .collect();
                let detail = if passed.is_empty() {
                    NO_READING.to_owned()
                } else {
                    format!("Claude usage: {}", passed.join("; "))
                };
                (String::new(), detail, None)
            }
        };
        Item {
            text,
            detail: Some(detail),
            tone,
            menu: Vec::new(),
            more: None,
            placing: None,
        }
    }

    pub fn blocks(&self) -> Vec<Block> {
        let banners = self
            .limits
            .iter()
            .filter(|limit| limit.status == LimitStatus::Reached)
            .map(|limit| {
                Block::Banner(Banner {
                    tone: Tone::Bad,
                    title: reached(limit.window, limit.resets.as_deref()),
                    detail: Some(STOPPED.to_owned()),
                    output: None,
                    primary: None,
                    actions: Vec::new(),
                })
            });
        let limits = self.limits.iter().map(|limit| {
            Block::Bar(Bar {
                label: capitalized(named(limit.window)),
                percent: u32::from(used(limit)),
                detail: standing(limit),
                warn_at: None,
                alarm_at: None,
                tone: tone(limit).or(Some(Tone::Ok)),
            })
        });
        let passed = self.passed.iter().map(|passed| {
            Block::Row(Row {
                tone: Some(Tone::Idle),
                label: capitalized(named(passed.window)),
                detail: Some(passed_at(passed)),
                panel: None,
                at: None,
            })
        });
        let latest = self.limits.iter().max_by_key(|limit| limit.read_at.0);
        let read = match latest {
            Some(latest) => Block::Row(Row {
                tone: Some(Tone::Idle),
                label: format!("Read at {}", latest.read),
                detail: None,
                panel: Some(latest.terminal.clone()),
                at: None,
            }),
            None if self.passed.is_empty() => Block::Text {
                value: "No reading yet.".to_owned(),
            },
            None => Block::Text {
                value: "Nothing read since.".to_owned(),
            },
        };
        banners
            .chain(limits)
            .chain(passed)
            .chain([
                read,
                Block::Text {
                    value: HEARD.to_owned(),
                },
            ])
            .collect()
    }
}
