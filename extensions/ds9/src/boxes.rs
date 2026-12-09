#![cfg_attr(not(feature = "reactor"), allow(dead_code))]

use serde::Deserialize;
use serde_json::json;

use crate::mozaic_ds9::{Sandbox, Side};

pub const PROVIDER_PREFIX: &str = "ds9/";
pub const CLAUDE: &str = "claude";
const MOST_NAME: usize = 38;
const MOST_LINE: usize = 200;
const STATUS_SUFFIX: &str = ".status";
const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;

#[derive(Deserialize)]
struct Listing {
    #[serde(default)]
    boxes: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    name: Option<String>,
    #[serde(rename = "where")]
    side: Option<String>,
    status: Option<String>,
    network: Option<String>,
    agent: Option<String>,
    agent_named: Option<String>,
    expires_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub now_ms: i64,
    pub offset_minutes: i32,
}

pub fn named(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("ds9-") else {
        return false;
    };
    let fits = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let bytes = rest.as_bytes();
    !bytes.is_empty()
        && rest.len() <= MOST_NAME - 3
        && fits(bytes[0])
        && fits(bytes[bytes.len() - 1])
        && bytes.iter().all(|byte| fits(*byte) || *byte == b'-')
}

pub fn provider_id(name: &str) -> String {
    format!("{PROVIDER_PREFIX}{name}")
}

pub fn sandbox_of(provider: &str) -> Option<&str> {
    provider
        .strip_prefix(PROVIDER_PREFIX)
        .filter(|name| named(name))
}

pub fn side_word(side: Side) -> &'static str {
    match side {
        Side::Laptop => "local",
        Side::Cloud => "cloud",
    }
}

pub fn side_name(side: Side) -> &'static str {
    match side {
        Side::Laptop => "laptop",
        Side::Cloud => "cloud",
    }
}

pub fn side_label(side: Side) -> &'static str {
    match side {
        Side::Laptop => "Laptop",
        Side::Cloud => "Cloud",
    }
}

pub fn has_expiry(listing: &str) -> bool {
    serde_json::from_str::<Listing>(listing)
        .is_ok_and(|listed| listed.boxes.iter().any(|row| row.expires_at.is_some()))
}

pub fn expiries(listing: &str) -> Vec<(String, i64)> {
    let Ok(listed) = serde_json::from_str::<Listing>(listing) else {
        return Vec::new();
    };
    listed
        .boxes
        .into_iter()
        .filter(|row| {
            row.side.as_deref() == Some("cloud") && row.status.as_deref() != Some("stopped")
        })
        .filter_map(|row| {
            let name = row.name.filter(|name| named(name))?;
            Some((name, epoch_ms(row.expires_at.as_deref()?)?))
        })
        .collect()
}

pub fn parse(listing: &str, clock: Option<Clock>) -> Result<Vec<Sandbox>, String> {
    let listed: Listing = serde_json::from_str(listing)
        .map_err(|error| format!("ds9 ls printed something Mozaic can't read: {error}"))?;
    let mut sandboxes: Vec<Sandbox> = listed
        .boxes
        .into_iter()
        .filter_map(|row| sandbox(row, clock))
        .collect();
    sandboxes.sort_by(|a, b| {
        (a.name.as_str(), side_name(a.side)).cmp(&(b.name.as_str(), side_name(b.side)))
    });
    sandboxes.dedup_by(|a, b| a.name == b.name && a.side == b.side);
    Ok(sandboxes)
}

fn sandbox(row: Row, clock: Option<Clock>) -> Option<Sandbox> {
    let name = row.name.filter(|name| named(name))?;
    let side = match row.side.as_deref()? {
        "local" => Side::Laptop,
        "cloud" => Side::Cloud,
        _ => return None,
    };
    let network = row
        .network
        .filter(|network| matches!(network.as_str(), "open" | "restricted"));
    let agent = row
        .agent
        .or(row.agent_named)
        .unwrap_or_else(|| CLAUDE.to_owned());
    let stops = match (side, row.expires_at.as_deref().and_then(epoch_ms), clock) {
        (Side::Cloud, Some(at), Some(clock)) => Some(at_on(at, clock)),
        _ => None,
    };
    Some(Sandbox {
        name,
        side,
        state: short(&row.status.unwrap_or_else(|| "unknown".to_owned()), 32),
        network,
        agent: short(&agent, 32),
        stops_at: stops.as_ref().map(|(at, _)| at.clone()),
        stops_soon: stops.is_some_and(|(_, soon)| soon),
    })
}

fn short(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn at_on(at: i64, clock: Clock) -> (String, bool) {
    let local = at + i64::from(clock.offset_minutes) * 60_000;
    let minutes = local.rem_euclid(DAY_MS) / 60_000;
    (
        format!("{:02}:{:02}", minutes / 60, minutes % 60),
        at - clock.now_ms < HOUR_MS,
    )
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let of_year = (153 * month_index + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

pub fn epoch_ms(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let mut rest = text.get(19..)?;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" => 0,
        zone if zone.len() == 6 && zone.as_bytes()[3] == b':' => {
            let sign = match zone.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            sign * (zone.get(1..3)?.parse::<i64>().ok()? * 60
                + zone.get(4..6)?.parse::<i64>().ok()?)
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second
        - offset * 60;
    Some(seconds * 1000)
}

pub fn offset_minutes(zone: &str) -> Option<i32> {
    let zone = zone.trim();
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = zone.get(1..)?;
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(sign * (digits[..2].parse::<i32>().ok()? * 60 + digits[2..].parse::<i32>().ok()?))
}

pub fn changed(before: Option<&[Sandbox]>, now: &[Sandbox]) -> bool {
    before != Some(now)
}

pub fn pick<'a>(sandboxes: &'a [Sandbox], name: &str) -> Option<&'a Sandbox> {
    pick_chosen(sandboxes, name, None)
}

pub fn pick_chosen<'a>(
    sandboxes: &'a [Sandbox],
    name: &str,
    chosen: Option<Side>,
) -> Option<&'a Sandbox> {
    let named: Vec<&Sandbox> = sandboxes
        .iter()
        .filter(|sandbox| sandbox.name == name)
        .collect();
    let first = *named.first()?;
    let on = |side: Side| named.iter().copied().find(|sandbox| sandbox.side == side);
    let running = || {
        named
            .iter()
            .copied()
            .find(|sandbox| sandbox.state == "running")
    };
    Some(chosen.and_then(on).or_else(running).unwrap_or(first))
}

pub fn state_file(sandbox: &Sandbox) -> String {
    let mut saved = json!({ "side": side_word(sandbox.side), "state": sandbox.state });
    if let Some(network) = &sandbox.network {
        saved["network"] = json!(network);
    }
    saved.to_string()
}

pub fn status_owner(file: &str) -> Option<&str> {
    file.strip_suffix(STATUS_SUFFIX).filter(|name| named(name))
}

pub fn preparing_line(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let line = value.get("preparing")?.as_str()?.trim();
    let plain = !line.is_empty()
        && line.chars().count() <= MOST_LINE
        && !line.chars().any(char::is_control);
    plain.then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"{"boxes":[
        {"name":"ds9-web-p2m7a","where":"cloud","id":"x","status":"running","network":"restricted","createdAt":"2026-12-08T08:00:00.000Z","agent":"codex","expiresAt":"2026-12-08T18:40:00.000Z"},
        {"name":"ds9-api-k3x9q","where":"local","id":"ds9-api-k3x9q","status":"stopped","network":"-","agent":"claude"},
        {"name":"../etc","where":"local","status":"running"},
        {"name":"ds9-api-k3x9q --force","where":"local","status":"running"},
        {"name":"ds9-old-z9z9z","where":"local","status":"running","agentNamed":"robot"}
    ],"warnings":[]}"#;

    fn clock() -> Clock {
        Clock {
            now_ms: epoch_ms("2026-12-08T18:00:00Z").unwrap(),
            offset_minutes: -300,
        }
    }

    #[test]
    fn ds9_ls_reads_as_sandboxes_by_name_leaving_out_names_that_could_escape_a_path_or_add_an_argument()
     {
        let sandboxes = parse(LISTED, Some(clock())).unwrap();
        let names: Vec<&str> = sandboxes.iter().map(|each| each.name.as_str()).collect();
        assert_eq!(names, ["ds9-api-k3x9q", "ds9-old-z9z9z", "ds9-web-p2m7a"]);
        assert_eq!(
            sandboxes[0],
            Sandbox {
                name: "ds9-api-k3x9q".into(),
                side: Side::Laptop,
                state: "stopped".into(),
                network: None,
                agent: "claude".into(),
                stops_at: None,
                stops_soon: false,
            }
        );
        assert_eq!(sandboxes[1].agent, "robot");
        assert_eq!(
            sandboxes[2],
            Sandbox {
                name: "ds9-web-p2m7a".into(),
                side: Side::Cloud,
                state: "running".into(),
                network: Some("restricted".into()),
                agent: "codex".into(),
                stops_at: Some("13:40".into()),
                stops_soon: true,
            }
        );
        assert!(parse("not json", None).is_err());
        assert_eq!(parse(r#"{"boxes":[],"warnings":[]}"#, None).unwrap(), []);
    }

    #[test]
    fn a_cloud_sandbox_stopping_in_more_than_an_hour_is_not_soon_and_with_no_clock_says_no_time() {
        let listing = r#"{"boxes":[{"name":"ds9-web-p2m7a","where":"cloud","status":"running","expiresAt":"2026-12-08T20:30:00.000Z"}]}"#;
        let later = parse(listing, Some(clock())).unwrap();
        assert_eq!(later[0].stops_at.as_deref(), Some("15:30"));
        assert!(!later[0].stops_soon);
        assert_eq!(parse(listing, None).unwrap()[0].stops_at, None);
        assert!(has_expiry(listing));
        assert!(!has_expiry(LISTED.replace("expiresAt", "x").as_str()));
    }

    #[test]
    fn only_a_running_cloud_sandbox_has_a_time_limit_to_watch() {
        let listing = r#"{"boxes":[
            {"name":"ds9-web-p2m7a","where":"cloud","status":"running","expiresAt":"2026-12-08T18:40:00.000Z"},
            {"name":"ds9-old-z9z9z","where":"cloud","status":"stopped","expiresAt":"2026-12-08T18:40:00.000Z"},
            {"name":"ds9-api-k3x9q","where":"local","status":"running","expiresAt":"2026-12-08T18:40:00.000Z"},
            {"name":"../x","where":"cloud","status":"running","expiresAt":"2026-12-08T18:40:00.000Z"}
        ]}"#;
        assert_eq!(
            expiries(listing),
            [(
                "ds9-web-p2m7a".to_owned(),
                epoch_ms("2026-12-08T18:40:00Z").unwrap()
            )]
        );
        assert!(expiries("nope").is_empty());
    }

    #[test]
    fn a_box_name_is_ds9s_own_pattern() {
        for good in ["ds9-a", "ds9-api-k3x9q", "ds9-0-1"] {
            assert!(named(good), "{good}");
        }
        for bad in [
            "",
            "ds9-",
            "ds9--a",
            "ds9-a-",
            "ds9-A",
            "box1",
            "ds9-a/b",
            "ds9-a b",
            "ds9-../x",
            "-ds9-a",
            "ds9-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert!(!named(bad), "{bad}");
        }
        assert_eq!(sandbox_of("ds9/ds9-api-k3x9q"), Some("ds9-api-k3x9q"));
        assert_eq!(sandbox_of("ds9/../x"), None);
        assert_eq!(sandbox_of("claude"), None);
    }

    #[test]
    fn the_list_counts_as_changed_only_when_a_sandbox_differs() {
        let first = parse(LISTED, Some(clock())).unwrap();
        let again = parse(LISTED, Some(clock())).unwrap();
        assert!(changed(None, &first));
        assert!(!changed(Some(&first), &again));
        let mut stopped = again.clone();
        stopped[2].state = "stopped".into();
        assert!(changed(Some(&first), &stopped));
        assert!(changed(Some(&first), &[]));
        assert!(!changed(Some(&[]), &[]));
    }

    #[test]
    fn a_name_on_both_sides_picks_the_running_copy() {
        let listing = r#"{"boxes":[{"name":"ds9-a","where":"local","status":"stopped"},{"name":"ds9-a","where":"cloud","status":"running"}]}"#;
        let sandboxes = parse(listing, None).unwrap();
        assert_eq!(pick(&sandboxes, "ds9-a").unwrap().side, Side::Cloud);
        assert_eq!(pick(&sandboxes, "ds9-b"), None);
    }

    #[test]
    fn the_copy_you_chose_wins_while_both_copies_are_listed_and_running() {
        let listing = r#"{"boxes":[{"name":"ds9-a","where":"local","status":"running"},{"name":"ds9-a","where":"cloud","status":"running"}]}"#;
        let sandboxes = parse(listing, None).unwrap();
        let laptop = pick_chosen(&sandboxes, "ds9-a", Some(Side::Laptop)).unwrap();
        assert_eq!(laptop.side, Side::Laptop);
        let chosen = pick_chosen(&sandboxes, "ds9-a", Some(Side::Cloud)).unwrap();
        assert_eq!(chosen.side, Side::Cloud);
        assert!(state_file(chosen).contains(r#""side":"cloud""#));
        let one = parse(
            r#"{"boxes":[{"name":"ds9-a","where":"local","status":"running"}]}"#,
            None,
        )
        .unwrap();
        assert_eq!(
            pick_chosen(&one, "ds9-a", Some(Side::Cloud)).unwrap().side,
            Side::Laptop
        );
    }

    #[test]
    fn the_state_file_says_the_side_in_ds9s_words_and_leaves_out_an_unknown_network() {
        let sandboxes = parse(LISTED, Some(clock())).unwrap();
        assert_eq!(
            state_file(&sandboxes[0]),
            r#"{"side":"local","state":"stopped"}"#
        );
        assert_eq!(
            state_file(&sandboxes[2]),
            r#"{"network":"restricted","side":"cloud","state":"running"}"#
        );
        assert_eq!(offset_minutes("-0500\n"), Some(-300));
        assert_eq!(offset_minutes("+0530"), Some(330));
        assert_eq!(offset_minutes("EST"), None);
    }

    #[test]
    fn a_status_file_names_its_sandbox_and_says_one_plain_line() {
        assert_eq!(status_owner("ds9-api-k3x9q.status"), Some("ds9-api-k3x9q"));
        assert_eq!(status_owner("ds9-api-k3x9q.json"), None);
        assert_eq!(status_owner("../etc.status"), None);
        let said = r#"{"preparing":"Installing Node and Claude's adapter in ds9-a"}"#;
        assert_eq!(
            preparing_line(said).as_deref(),
            Some("Installing Node and Claude's adapter in ds9-a")
        );
        assert_eq!(preparing_line(r#"{"preparing":""}"#), None);
        assert_eq!(preparing_line(r#"{"preparing":"a\nb"}"#), None);
        assert_eq!(preparing_line(r#"{"preparing":7}"#), None);
        assert_eq!(preparing_line("not json"), None);
    }
}
