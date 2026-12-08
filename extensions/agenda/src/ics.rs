use std::collections::{BTreeMap, HashMap, HashSet};

use mozaic_wit_json::U64;

use crate::clean::{NO_TITLE, address, line, optional, paragraphs};
use crate::limits::{
    MOST_DRAFTS, MOST_EVENTS, MOST_EXCEPTIONS, MOST_LINE, MOST_LOCATION, MOST_NOTES, MOST_STEPS,
    MOST_TITLE, WINDOW_AFTER, WINDOW_BEFORE,
};
use crate::mozaic_agenda::AgendaEvent;
use crate::order::sorted;
use crate::source;
use crate::time::{DAY_MS, clock_text, day_of, day_start, parse_date, weekday};

const MINUTE_MS: i64 = 60_000;
const SCAN: usize = 64 * 1024;
const DRAFT_COST: usize = 600;
const STEP_COST: usize = 24;
const SLACK_DAYS: i64 = 2;
const MOST_EXDATES: usize = 200;
const MOST_DURATION_DAYS: i64 = 366;
const MOST_ZONE: usize = 40;

pub trait Zones {
    fn offset_minutes(&mut self, tzid: &str, wall_ms: i64) -> Option<i32>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub first: i64,
    pub last: i64,
    pub offset: i32,
}

impl Window {
    pub fn around(today: i64, offset: i32) -> Self {
        Window {
            first: today - WINDOW_BEFORE,
            last: today + WINDOW_AFTER,
            offset,
        }
    }

    fn holds(&self, day: i64) -> bool {
        (self.first..=self.last).contains(&day)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum When {
    Date(i64),
    Floating(i64),
    Utc(i64),
    Zoned(String, i64),
}

impl When {
    fn wall(&self) -> i64 {
        match self {
            When::Date(day) => day * DAY_MS,
            When::Floating(wall) | When::Utc(wall) | When::Zoned(_, wall) => *wall,
        }
    }

    fn is_date(&self) -> bool {
        matches!(self, When::Date(_))
    }
}

fn digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn date_of(text: &str) -> Option<i64> {
    if text.len() != 8 || !text.is_ascii() {
        return None;
    }
    parse_date(&format!("{}-{}-{}", &text[..4], &text[4..6], &text[6..8]))
}

fn when_of(value: &str, zone: Option<&str>) -> Option<When> {
    let value = value.trim();
    if !value.is_ascii() {
        return None;
    }
    match value.len() {
        8 => date_of(value).map(When::Date),
        15 | 16 => {
            if value.as_bytes()[8] != b'T' {
                return None;
            }
            let day = date_of(&value[..8])?;
            let (hours, minutes, seconds) = (
                digits(&value[9..11])?,
                digits(&value[11..13])?,
                digits(&value[13..15])?,
            );
            if hours > 23 || minutes > 59 || seconds > 60 {
                return None;
            }
            let wall = day * DAY_MS + (hours * 3600 + minutes * 60 + seconds.min(59)) * 1000;
            if value.len() == 16 {
                return (value.as_bytes()[15] == b'Z').then_some(When::Utc(wall));
            }
            Some(match zone {
                Some(zone) => When::Zoned(zone.to_owned(), wall),
                None => When::Floating(wall),
            })
        }
        _ => None,
    }
}

fn duration_of(value: &str) -> Option<i64> {
    let value = value.trim();
    let (negative, rest) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value.strip_prefix('+').unwrap_or(value)),
    };
    let rest = rest.strip_prefix('P')?;
    let mut total = 0i64;
    let mut number = String::new();
    let mut in_time = false;
    for char in rest.chars() {
        match char {
            'T' => in_time = true,
            '0'..='9' => number.push(char),
            unit => {
                let count: i64 = number.parse().ok()?;
                number.clear();
                total += count
                    * match (unit, in_time) {
                        ('W', false) => 7 * DAY_MS,
                        ('D', false) => DAY_MS,
                        ('H', true) => 3_600_000,
                        ('M', true) => MINUTE_MS,
                        ('S', true) => 1_000,
                        _ => return None,
                    };
            }
        }
    }
    number
        .is_empty()
        .then_some(if negative { -total } else { total })
}

fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            out.push(char);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn cut_at(text: &mut String, most: usize) {
    if text.len() <= most {
        return;
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

fn split_line(text: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (index, char) in text.char_indices() {
        match char {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some((&text[..index], &text[index + 1..])),
            _ => {}
        }
    }
    None
}

fn head_parts(head: &str) -> (&str, Vec<(&str, &str)>) {
    let mut parts = Vec::new();
    let (mut quoted, mut from) = (false, 0);
    for (index, char) in head.char_indices() {
        match char {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&head[from..index]);
                from = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&head[from..]);
    let name = parts.remove(0);
    let params = parts
        .into_iter()
        .filter_map(|part| part.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim().trim_matches('"')))
        .collect();
    (name.trim(), params)
}

fn param<'a>(params: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| *value)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Freq {
    Daily,
    Weekly,
}

#[derive(Debug)]
struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<i64>,
    until: Option<When>,
    by_day: Vec<i64>,
    supported: bool,
}

fn weekday_of(token: &str) -> Option<i64> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|name| name.eq_ignore_ascii_case(token))
        .and_then(|index| i64::try_from(index).ok())
}

fn rule_of(text: &str) -> Rule {
    let mut rule = Rule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        by_day: Vec::new(),
        supported: true,
    };
    let mut seen_freq = false;
    let mut other_week_start = false;
    for part in text.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            rule.supported = false;
            continue;
        };
        match key.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                seen_freq = true;
                match value.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => rule.freq = Freq::Daily,
                    "WEEKLY" => rule.freq = Freq::Weekly,
                    _ => rule.supported = false,
                }
            }
            "INTERVAL" => match value.trim().parse::<i64>() {
                Ok(interval) if (1..=1000).contains(&interval) => rule.interval = interval,
                _ => rule.supported = false,
            },
            "COUNT" => match value.trim().parse::<i64>() {
                Ok(count) if count >= 1 => rule.count = Some(count),
                _ => rule.supported = false,
            },
            "UNTIL" => match when_of(value, None) {
                Some(until) => rule.until = Some(until),
                None => rule.supported = false,
            },
            "BYDAY" => {
                for token in value.split(',') {
                    match weekday_of(token.trim()) {
                        Some(day) => rule.by_day.push(day),
                        None => rule.supported = false,
                    }
                }
            }
            "WKST" => other_week_start = !value.trim().eq_ignore_ascii_case("MO"),
            _ => rule.supported = false,
        }
    }
    if !seen_freq
        || (rule.count.is_some() && rule.until.is_some())
        || (other_week_start && rule.freq == Freq::Weekly && rule.interval > 1)
    {
        rule.supported = false;
    }
    rule
}

impl Rule {
    fn matches(&self, start: i64, day: i64) -> bool {
        if day < start {
            return false;
        }
        match self.freq {
            Freq::Daily => {
                (day - start) % self.interval == 0
                    && (self.by_day.is_empty() || self.by_day.contains(&weekday(day)))
            }
            Freq::Weekly => {
                let weeks = ((day - weekday(day)) - (start - weekday(start))) / 7;
                weeks % self.interval == 0
                    && if self.by_day.is_empty() {
                        weekday(day) == weekday(start)
                    } else {
                        self.by_day.contains(&weekday(day))
                    }
            }
        }
    }
}

fn rule_days(
    rule: &Rule,
    start: i64,
    from: i64,
    to: i64,
    mut until_ok: impl FnMut(i64) -> bool,
) -> Option<(Vec<i64>, usize)> {
    let mut found = Vec::new();
    let (mut steps, mut counted) = (0usize, 0i64);
    let mut day = if rule.count.is_some() {
        start
    } else {
        from.max(start)
    };
    while day <= to {
        steps += 1;
        if steps > MOST_STEPS {
            return None;
        }
        if rule.matches(start, day) {
            if !until_ok(day) {
                break;
            }
            counted += 1;
            if rule.count.is_some_and(|count| counted > count) {
                break;
            }
            if day >= from {
                found.push(day);
            }
        }
        day += 1;
    }
    Some((found, steps))
}

#[derive(Default)]
struct Draft {
    line: usize,
    uid: String,
    summary: String,
    location: String,
    description: String,
    url: String,
    start: Option<When>,
    end: Option<When>,
    duration: Option<i64>,
    rule: Option<String>,
    exdates: Vec<When>,
    recurrence_id: Option<When>,
    cancelled: bool,
    broken: bool,
}

fn text_of(value: &str, most: usize) -> String {
    let mut text = value.to_owned();
    cut_at(&mut text, most);
    text
}

fn apply(draft: &mut Draft, name: &str, params: &[(&str, &str)], value: &str) -> bool {
    let zone = param(params, "TZID");
    let is = |wanted: &str| name.eq_ignore_ascii_case(wanted);
    if is("UID") {
        draft.uid = text_of(value, 200);
    } else if is("SUMMARY") {
        draft.summary = text_of(value, 4 * MOST_TITLE);
    } else if is("LOCATION") {
        draft.location = text_of(value, 4 * MOST_LOCATION);
    } else if is("DESCRIPTION") {
        draft.description = text_of(value, 4 * MOST_NOTES);
    } else if is("URL") {
        draft.url = text_of(value, 600);
    } else if is("STATUS") {
        draft.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED");
    } else if is("DTSTART") {
        draft.start = when_of(value, zone);
        return draft.start.is_some();
    } else if is("DTEND") {
        draft.end = when_of(value, zone);
        return draft.end.is_some();
    } else if is("RECURRENCE-ID") {
        draft.recurrence_id = when_of(value, zone);
        return draft.recurrence_id.is_some();
    } else if is("DURATION") {
        draft.duration = duration_of(value);
        return draft.duration.is_some();
    } else if is("RRULE") {
        draft.rule = Some(text_of(value, 400));
    } else if is("EXDATE") {
        for one in value.split(',') {
            match when_of(one, zone) {
                Some(when) if draft.exdates.len() < MOST_EXDATES => draft.exdates.push(when),
                Some(_) => {}
                None => return false,
            }
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Reading,
    Expanding,
    Done,
}

#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub events: BTreeMap<i64, Vec<AgendaEvent>>,
    pub calendar: bool,
    pub skipped: usize,
    pub first_skipped: Option<usize>,
    pub unknown_zone: usize,
    pub ignored: usize,
    pub crowded_days: usize,
}

struct Cleaned {
    title: String,
    location: Option<String>,
    notes: Option<String>,
    link: Option<String>,
}

pub struct Reader {
    bytes: Vec<u8>,
    at: usize,
    number: usize,
    window: Window,
    pending: Option<(usize, String)>,
    skipping: bool,
    inside: Option<Draft>,
    nested: u32,
    drafts: Vec<Draft>,
    exceptions: HashMap<u64, Vec<When>>,
    exception_count: usize,
    phase: Phase,
    next: usize,
    ids: HashSet<(i64, String)>,
    found: Found,
}

impl Reader {
    pub fn new(bytes: Vec<u8>, window: Window) -> Self {
        Reader {
            bytes,
            at: 0,
            number: 0,
            window,
            pending: None,
            skipping: false,
            inside: None,
            nested: 0,
            drafts: Vec::new(),
            exceptions: HashMap::new(),
            exception_count: 0,
            phase: Phase::Reading,
            next: 0,
            ids: HashSet::new(),
            found: Found::default(),
        }
    }

    pub fn step(&mut self, zones: &mut dyn Zones, budget: usize) -> bool {
        if self.phase == Phase::Reading && self.read_some(budget) {
            self.phase = Phase::Expanding;
        }
        if self.phase == Phase::Expanding && self.expand_some(zones, budget) {
            self.finish_days();
            self.phase = Phase::Done;
        }
        self.phase == Phase::Done
    }

    pub fn found(self) -> Found {
        self.found
    }

    fn skip(&mut self, number: usize) {
        self.found.skipped += 1;
        self.found.first_skipped.get_or_insert(number);
    }

    fn read_some(&mut self, budget: usize) -> bool {
        let stop = self.at.saturating_add(budget);
        while self.at < self.bytes.len() {
            if self.at >= stop {
                return false;
            }
            self.take_line();
        }
        self.flush();
        true
    }

    fn take_line(&mut self) {
        let rest = &self.bytes[self.at..];
        let scanned = &rest[..rest.len().min(SCAN)];
        let (length, advance, whole) = match scanned.iter().position(|byte| *byte == b'\n') {
            Some(end) => (end, end + 1, true),
            None if rest.len() <= SCAN => (rest.len(), rest.len(), true),
            None => (SCAN, SCAN, false),
        };
        let text = if self.skipping {
            None
        } else {
            let mut piece = &rest[..length];
            if piece.last() == Some(&b'\r') {
                piece = &piece[..piece.len() - 1];
            }
            Some(String::from_utf8_lossy(piece).into_owned())
        };
        self.at += advance;
        self.skipping = !whole;
        if whole {
            self.number += 1;
        }
        if let Some(text) = text {
            self.accept(self.number + usize::from(!whole), text);
        }
    }

    fn accept(&mut self, number: usize, text: String) {
        if text.starts_with([' ', '\t']) {
            if let Some((_, current)) = &mut self.pending
                && current.len() < MOST_LINE
            {
                current.push_str(&text[1..]);
                cut_at(current, MOST_LINE);
            }
            return;
        }
        self.flush();
        if !text.is_empty() {
            self.pending = Some((number, text));
        }
    }

    fn flush(&mut self) {
        if let Some((number, text)) = self.pending.take() {
            self.line(number, &text);
        }
    }

    fn line(&mut self, number: usize, text: &str) {
        let boundary = text
            .get(..4)
            .is_some_and(|start| start.eq_ignore_ascii_case("END:"))
            || text
                .get(..6)
                .is_some_and(|start| start.eq_ignore_ascii_case("BEGIN:"));
        if self.inside.is_none() && !boundary {
            return;
        }
        if self.inside.is_some() && self.nested > 0 && !boundary {
            return;
        }
        let Some((head, value)) = split_line(text) else {
            if self.inside.is_some() {
                self.skip(number);
            }
            return;
        };
        let (name, params) = head_parts(head);
        if boundary {
            self.component(number, name, value.trim());
            return;
        }
        if let Some(draft) = &mut self.inside
            && !apply(draft, name, &params, value)
        {
            draft.broken = true;
            self.skip(number);
        }
    }

    fn component(&mut self, number: usize, edge: &str, name: &str) {
        let begins = edge.eq_ignore_ascii_case("BEGIN");
        let event = name.eq_ignore_ascii_case("VEVENT");
        match (begins, event) {
            (true, true) => {
                if self.inside.take().is_some() {
                    self.skip(number);
                }
                self.nested = 0;
                self.inside = Some(Draft {
                    line: number,
                    ..Draft::default()
                });
            }
            (true, false) => {
                if name.eq_ignore_ascii_case("VCALENDAR") {
                    self.found.calendar = true;
                } else if self.inside.is_some() {
                    self.nested += 1;
                }
            }
            (false, true) => {
                self.nested = 0;
                if let Some(draft) = self.inside.take() {
                    self.finish(draft);
                }
            }
            (false, false) => {
                if self.inside.is_some() && self.nested > 0 {
                    self.nested -= 1;
                }
            }
        }
    }

    fn finish(&mut self, draft: Draft) {
        if draft.cancelled {
            return;
        }
        let Some(start) = draft.start.clone() else {
            if !draft.broken {
                self.skip(draft.line);
            }
            return;
        };
        if let Some(original) = &draft.recurrence_id
            && self.exception_count < MOST_EXCEPTIONS
        {
            self.exception_count += 1;
            self.exceptions
                .entry(source::hash(&draft.uid))
                .or_default()
                .push(original.clone());
        }
        let (from, to) = (
            self.window.first - SLACK_DAYS,
            self.window.last + SLACK_DAYS,
        );
        let start_day = start.wall().div_euclid(DAY_MS);
        let relevant = match draft.rule.as_deref().map(rule_of) {
            Some(rule) => {
                start_day <= to
                    && rule
                        .until
                        .is_none_or(|until| until.wall().div_euclid(DAY_MS) >= from)
            }
            None => {
                let end = draft.end.as_ref().map_or(start.wall(), When::wall);
                let end = end.max(start.wall()) + draft.duration.unwrap_or(0).max(0);
                end.div_euclid(DAY_MS) >= from && start_day <= to
            }
        };
        if !relevant {
            return;
        }
        if self.drafts.len() >= MOST_DRAFTS {
            self.found.ignored += 1;
            return;
        }
        self.drafts.push(draft);
    }

    fn expand_some(&mut self, zones: &mut dyn Zones, budget: usize) -> bool {
        let mut spent = 0;
        while self.next < self.drafts.len() {
            if spent >= budget {
                return false;
            }
            let draft = std::mem::take(&mut self.drafts[self.next]);
            self.next += 1;
            spent += self.expand(draft, zones);
        }
        true
    }

    fn cleaned(draft: &Draft) -> Cleaned {
        let title = line(&unescaped(&draft.summary), MOST_TITLE);
        Cleaned {
            title: if title.is_empty() {
                NO_TITLE.to_owned()
            } else {
                title
            },
            location: optional(Some(unescaped(&draft.location)), |text| {
                line(text, MOST_LOCATION)
            }),
            notes: optional(Some(unescaped(&draft.description)), |text| {
                paragraphs(text, MOST_NOTES)
            }),
            link: address(draft.url.trim()).ok(),
        }
    }

    fn offset(&self) -> i32 {
        self.window.offset
    }

    fn instant(&self, when: &When, wall: i64, zones: &mut dyn Zones) -> Option<i64> {
        match when {
            When::Date(_) | When::Floating(_) => Some(wall - i64::from(self.offset()) * MINUTE_MS),
            When::Utc(_) => Some(wall),
            When::Zoned(zone, _) => zones
                .offset_minutes(zone, wall)
                .map(|minutes| wall - i64::from(minutes) * MINUTE_MS),
        }
    }

    fn key(&self, all_day: bool, when: &When, wall: i64, zones: &mut dyn Zones) -> i64 {
        if all_day || when.is_date() {
            return wall.div_euclid(DAY_MS);
        }
        self.instant(when, wall, zones).unwrap_or(wall)
    }

    fn expand(&mut self, draft: Draft, zones: &mut dyn Zones) -> usize {
        let Some(start) = draft.start.clone() else {
            return 0;
        };
        let uid = if draft.uid.is_empty() {
            source::hash(&format!("{}{}", draft.summary, start.wall()))
        } else {
            source::hash(&draft.uid)
        };
        let all_day = start.is_date();
        let time_of_day = start.wall().rem_euclid(DAY_MS);
        let start_day = start.wall().div_euclid(DAY_MS);
        let length = self.length(&draft, &start, zones);
        let window = self.window;
        let (from, to) = (window.first - SLACK_DAYS, window.last + SLACK_DAYS);
        let rule = draft.rule.as_deref().map(rule_of);
        let mut cost = DRAFT_COST;
        let mut repeats = false;
        let mut days = vec![start_day];
        if let Some(rule) = &rule {
            repeats = true;
            if rule.supported {
                let until = rule.until.clone();
                let found = rule_days(rule, start_day, from, to, |day| {
                    let Some(until) = &until else {
                        return true;
                    };
                    let wall = day * DAY_MS + time_of_day;
                    match until {
                        When::Date(last) => day <= *last,
                        When::Utc(ms) if all_day => day <= ms.div_euclid(DAY_MS),
                        When::Utc(ms) => self.instant(&start, wall, zones).unwrap_or(wall) <= *ms,
                        When::Floating(limit) | When::Zoned(_, limit) => wall <= *limit,
                    }
                });
                if let Some((found, steps)) = found {
                    days = found;
                    cost += steps * STEP_COST;
                    repeats = false;
                }
            }
        }
        let mut excluded: Vec<i64> = Vec::new();
        for when in &draft.exdates {
            excluded.push(self.key(all_day, when, when.wall(), zones));
        }
        if draft.recurrence_id.is_none()
            && let Some(originals) = self.exceptions.get(&uid).cloned()
        {
            for when in &originals {
                excluded.push(self.key(all_day, when, when.wall(), zones));
            }
        }
        let cleaned = Self::cleaned(&draft);
        for day in days {
            let wall = day * DAY_MS + time_of_day;
            let key = self.key(all_day, &start, wall, zones);
            if excluded.contains(&key) {
                continue;
            }
            let id_hash = uid;
            if all_day {
                let span = (length / DAY_MS).max(1);
                self.place_days(day, day + span, &cleaned, id_hash, repeats, None);
                continue;
            }
            match self.instant(&start, wall, zones) {
                Some(begin) => {
                    self.place_timed(begin, begin + length, &cleaned, id_hash, repeats);
                }
                None => {
                    let zone = match &start {
                        When::Zoned(zone, _) => zone.clone(),
                        _ => String::new(),
                    };
                    self.found.unknown_zone += usize::from(window.holds(day));
                    let note = format!("{} {}", clock_text(wall, 0), line(&zone, MOST_ZONE));
                    self.place_days(day, day + 1, &cleaned, id_hash, repeats, Some(note));
                }
            }
        }
        cost
    }

    fn length(&self, draft: &Draft, start: &When, zones: &mut dyn Zones) -> i64 {
        let most = MOST_DURATION_DAYS * DAY_MS;
        let from_end = draft
            .end
            .as_ref()
            .filter(|end| end.is_date() == start.is_date())
            .map(|end| {
                let both = self.instant(start, start.wall(), zones).zip(self.instant(
                    end,
                    end.wall(),
                    zones,
                ));
                match both {
                    Some((begin, finish)) if !start.is_date() => finish - begin,
                    _ => end.wall() - start.wall(),
                }
            });
        let length =
            from_end
                .or(draft.duration)
                .unwrap_or(if start.is_date() { DAY_MS } else { 0 });
        length.clamp(0, most)
    }

    fn place_timed(&mut self, begin: i64, end: i64, cleaned: &Cleaned, hash: u64, repeats: bool) {
        let offset = self.offset();
        let (first, last) = (
            day_of(begin, offset),
            day_of(end.max(begin + 1) - 1, offset),
        );
        for day in first..=last {
            if !self.window.holds(day) {
                continue;
            }
            let (from, to) = (day_start(day, offset), day_start(day + 1, offset));
            let starts = begin.max(from);
            let ends = if end <= begin { begin } else { end.min(to) };
            let event = self.event(day, hash, repeats, cleaned, starts, ends, false, None);
            self.found.events.entry(day).or_default().push(event);
        }
    }

    fn place_days(
        &mut self,
        first: i64,
        end: i64,
        cleaned: &Cleaned,
        hash: u64,
        repeats: bool,
        zone_note: Option<String>,
    ) {
        let offset = self.offset();
        for day in first..end {
            if !self.window.holds(day) {
                continue;
            }
            let (from, to) = (day_start(day, offset), day_start(day + 1, offset));
            let event = self.event(
                day,
                hash,
                repeats,
                cleaned,
                from,
                to,
                true,
                zone_note.clone(),
            );
            self.found.events.entry(day).or_default().push(event);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn event(
        &mut self,
        day: i64,
        hash: u64,
        repeats: bool,
        cleaned: &Cleaned,
        starts: i64,
        ends: i64,
        all_day: bool,
        zone_note: Option<String>,
    ) -> AgendaEvent {
        let mut copy = 0;
        let id = loop {
            let id = source::file_event_id(hash, repeats, copy);
            if self.ids.insert((day, id.clone())) {
                break id;
            }
            copy += 1;
        };
        let title = match zone_note {
            Some(note) => line(&format!("{} ({note})", cleaned.title), MOST_TITLE),
            None => cleaned.title.clone(),
        };
        AgendaEvent {
            id,
            title,
            starts: U64(u64::try_from(starts).unwrap_or(0)),
            ends: U64(u64::try_from(ends).unwrap_or(0)),
            all_day,
            location: cleaned.location.clone(),
            notes: cleaned.notes.clone(),
            link: cleaned.link.clone(),
            prep: None,
        }
    }

    fn finish_days(&mut self) {
        let mut crowded = 0;
        for events in self.found.events.values_mut() {
            sorted(events);
            if events.len() > MOST_EVENTS {
                events.truncate(MOST_EVENTS);
                crowded += 1;
            }
        }
        self.found.crowded_days = crowded;
    }
}

#[cfg(test)]
pub fn parse(bytes: Vec<u8>, window: Window, zones: &mut dyn Zones) -> Found {
    let mut reader = Reader::new(bytes, window);
    while !reader.step(zones, usize::MAX / 4) {}
    reader.found()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::date_text;

    struct Fixed;

    impl Zones for Fixed {
        fn offset_minutes(&mut self, tzid: &str, _wall: i64) -> Option<i32> {
            (tzid == "America/New_York").then_some(-300)
        }
    }

    fn window() -> Window {
        Window::around(parse_date("2026-12-08").unwrap(), -300)
    }

    fn read(text: &str) -> Found {
        parse(text.as_bytes().to_vec(), window(), &mut Fixed)
    }

    fn day(date: &str) -> i64 {
        parse_date(date).unwrap()
    }

    fn clock(event: &AgendaEvent) -> String {
        clock_text(i64::try_from(event.starts.0).unwrap(), -300)
    }

    fn titles(found: &Found, date: &str) -> Vec<String> {
        found
            .events
            .get(&day(date))
            .map(|events| events.iter().map(|event| event.title.clone()).collect())
            .unwrap_or_default()
    }

    fn dates(found: &Found) -> Vec<String> {
        found.events.keys().map(|day| date_text(*day)).collect()
    }

    #[test]
    fn a_single_event_keeps_its_text_unfolded_and_leaves_alarms_out() {
        let found = read(include_str!("../tests/fixtures/single.ics"));
        assert!(found.calendar);
        assert_eq!((found.skipped, found.ignored), (0, 0));
        assert_eq!(dates(&found), ["2026-12-08"]);
        let event = &found.events[&day("2026-12-08")][0];
        assert_eq!(event.title, "Design review, round 2");
        assert_eq!(clock(event), "14:00");
        assert_eq!(
            clock_text(i64::try_from(event.ends.0).unwrap(), -300),
            "14:45"
        );
        assert_eq!(event.location.as_deref(), Some("Room 4; second floor"));
        let notes = event.notes.as_deref().unwrap();
        assert!(notes.contains("Bring the mockups.\nAnd the numbers."));
        assert!(!notes.contains("alarm"));
        assert_eq!(event.link.as_deref(), Some("https://example.com/room/4"));
        assert!(!event.all_day && event.id.starts_with("ics:"));
    }

    #[test]
    fn a_weekly_rule_with_days_until_and_an_exdate_lists_only_what_it_says() {
        let found = read(include_str!("../tests/fixtures/weekly.ics"));
        assert_eq!(dates(&found), ["2026-12-07", "2026-12-14", "2026-12-16"]);
        assert_eq!(titles(&found, "2026-12-14"), ["Team sync"]);
        let first = &found.events[&day("2026-12-07")][0];
        assert_eq!(clock(first), "05:00");
        assert!(!source::repeats(&first.id));
        let counted = read(include_str!("../tests/fixtures/counted.ics"));
        assert_eq!(dates(&counted), ["2026-12-07", "2026-12-08", "2026-12-09"]);
    }

    #[test]
    fn an_all_day_event_fills_each_of_its_days_and_leads_the_day() {
        let found = read(include_str!("../tests/fixtures/all-day.ics"));
        assert_eq!(dates(&found), ["2026-12-08", "2026-12-10", "2026-12-11"]);
        let first = &found.events[&day("2026-12-10")][0];
        assert!(first.all_day);
        assert_eq!(first.title, "Offsite");
        assert_eq!(
            first.starts.0,
            u64::try_from(day_start(day("2026-12-10"), -300)).unwrap()
        );
        let both = &found.events[&day("2026-12-08")];
        assert_eq!(
            both.iter().map(|event| event.all_day).collect::<Vec<_>>(),
            [true, false]
        );
    }

    #[test]
    fn zones_are_exact_when_known_and_otherwise_shown_as_their_own_wall_time() {
        let found = read(include_str!("../tests/fixtures/zoned.ics"));
        let known = &found.events[&day("2026-12-09")];
        let new_york = known
            .iter()
            .find(|event| event.title == "Boston call")
            .unwrap();
        assert_eq!(clock(new_york), "09:00");
        let other = known
            .iter()
            .find(|event| event.title.starts_with("Berlin call"))
            .unwrap();
        assert!(other.all_day);
        assert_eq!(other.title, "Berlin call (16:00 W. Europe Standard Time)");
        assert_eq!(found.unknown_zone, 1);
        let utc = &found.events[&day("2026-12-09")]
            .iter()
            .find(|event| event.title == "Utc call")
            .unwrap();
        assert_eq!(clock(utc), "10:00");
        let monthly = &found.events[&day("2026-12-10")][0];
        assert_eq!(monthly.title, "Monthly review");
        assert!(source::repeats(&monthly.id));
    }

    #[test]
    fn only_yesterday_to_two_weeks_ahead_is_kept_and_a_day_keeps_sixty() {
        let mut text = String::from("BEGIN:VCALENDAR\r\n");
        for date in [
            "20261206", "20261207", "20261208", "20261222", "20261223", "20270101",
        ] {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{date}\r\nDTSTART;VALUE=DATE:{date}\r\nSUMMARY:On {date}\r\nEND:VEVENT\r\n"
            ));
        }
        for number in 0..70 {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:n{number}\r\nDTSTART:20261215T{:02}0000\r\nSUMMARY:Many {number}\r\nEND:VEVENT\r\n",
                number % 24
            ));
        }
        text.push_str("END:VCALENDAR\r\n");
        let found = read(&text);
        assert_eq!(
            dates(&found),
            ["2026-12-07", "2026-12-08", "2026-12-15", "2026-12-22"]
        );
        assert_eq!(found.events[&day("2026-12-15")].len(), 60);
        assert_eq!(found.crowded_days, 1);
    }

    #[test]
    fn bad_lines_are_counted_with_their_number_and_never_quoted() {
        let found = read(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nDTSTART:not-a-time\nSUMMARY:Secret plan\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:No start\nEND:VEVENT\nEND:VCALENDAR\n",
        );
        assert_eq!(found.skipped, 2);
        assert_eq!(found.first_skipped, Some(4));
        assert!(found.events.is_empty());
        let nothing = read("hello\nthis is not a calendar\n");
        assert!(!nothing.calendar);
    }

    #[test]
    fn a_huge_calendar_is_read_in_slices_and_comes_out_the_same() {
        let mut text = String::from("BEGIN:VCALENDAR\r\n");
        for number in 0..3_000 {
            text.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:e{number}\r\nDTSTART:2026{:02}{:02}T100000Z\r\nSUMMARY:Event {number}\r\nDESCRIPTION:{}\r\nEND:VEVENT\r\n",
                number % 12 + 1,
                number % 27 + 1,
                "x".repeat(120)
            ));
        }
        text.push_str("END:VCALENDAR\r\n");
        let whole = read(&text);
        let mut reader = Reader::new(text.into_bytes(), window());
        let mut slices = 1;
        while !reader.step(&mut Fixed, 8 * 1024) {
            slices += 1;
        }
        assert!(slices > 20);
        assert_eq!(reader.found(), whole);
    }

    #[test]
    fn one_giant_line_costs_a_bounded_slice() {
        let mut text = String::from(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nDTSTART:20261208T100000Z\nDESCRIPTION:",
        );
        text.push_str(&"y".repeat(400_000));
        text.push_str("\nSUMMARY:After\nEND:VEVENT\nEND:VCALENDAR\n");
        let mut reader = Reader::new(text.into_bytes(), window());
        let mut slices = 0;
        while !reader.step(&mut Fixed, 16 * 1024) {
            slices += 1;
        }
        assert!(slices > 2);
        let found = reader.found();
        assert_eq!(titles(&found, "2026-12-08"), ["After"]);
    }
}
