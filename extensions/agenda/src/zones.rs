use std::collections::HashMap;
use std::rc::Rc;

use crate::ics::Zones;

const VERSIONS: &str = "/var/db/timezone/tz";
const FOLDERS: [&str; 3] = [
    "/var/db/timezone/zoneinfo",
    "/usr/share/zoneinfo",
    "/usr/lib/zoneinfo",
];
const MOST_KEPT: usize = 24;
const MOST_FILE: usize = 256 * 1024;
const MINUTE_MS: i64 = 60_000;

#[derive(Debug, PartialEq)]
pub struct Zone {
    times: Vec<i64>,
    which: Vec<usize>,
    offsets: Vec<(i32, bool)>,
    rules_after: bool,
}

fn be_i32(bytes: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn be_i64(bytes: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_be_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn counts(bytes: &[u8], at: usize) -> Option<[usize; 6]> {
    if bytes.get(at..at + 4)? != b"TZif" {
        return None;
    }
    let mut counts = [0; 6];
    for (index, count) in counts.iter_mut().enumerate() {
        *count = usize::try_from(be_i32(bytes, at + 20 + 4 * index)?).ok()?;
    }
    Some(counts)
}

pub fn zone_of(bytes: &[u8]) -> Option<Zone> {
    let first = counts(bytes, 0)?;
    let [isut, isstd, leap, times, types, chars] = first;
    let version = *bytes.get(4)?;
    let v1_length = times * 5 + types * 6 + chars + leap * 8 + isstd + isut;
    let (at, [isut, isstd, leap, times, types, chars], width) = if version >= b'2' {
        let at = 44 + v1_length;
        (at + 44, counts(bytes, at)?, 8)
    } else {
        (44, first, 4)
    };
    let mut cursor = at;
    let mut moments = Vec::with_capacity(times);
    for index in 0..times {
        moments.push(if width == 8 {
            be_i64(bytes, cursor + index * 8)?
        } else {
            i64::from(be_i32(bytes, cursor + index * 4)?)
        });
    }
    cursor += times * width;
    let which: Vec<usize> = bytes
        .get(cursor..cursor + times)?
        .iter()
        .map(|index| usize::from(*index))
        .collect();
    cursor += times;
    let mut offsets = Vec::with_capacity(types);
    for index in 0..types {
        let base = cursor + index * 6;
        offsets.push((be_i32(bytes, base)?, *bytes.get(base + 4)? != 0));
    }
    cursor += types * 6 + chars + leap * (width + 4) + isstd + isut;
    if which.iter().any(|index| *index >= offsets.len()) || offsets.is_empty() {
        return None;
    }
    let footer = bytes.get(cursor..).unwrap_or_default();
    let rules_after = version >= b'2'
        && footer
            .split(|byte| *byte == b'\n')
            .nth(1)
            .is_some_and(|text| text.contains(&b','));
    Some(Zone {
        times: moments,
        which,
        offsets,
        rules_after,
    })
}

impl Zone {
    fn offset_at(&self, instant: i64) -> Option<i32> {
        let Some(last) = self.times.last() else {
            return self.offsets.first().map(|(seconds, _)| *seconds / 60);
        };
        let seen = self.times.partition_point(|time| *time <= instant);
        if seen == 0 {
            let standard = self.offsets.iter().find(|(_, dst)| !*dst)?;
            return Some(standard.0 / 60);
        }
        if seen == self.times.len() && instant > *last && self.rules_after {
            return None;
        }
        Some(self.offsets[self.which[seen - 1]].0 / 60)
    }

    pub fn offset_minutes(&self, wall_ms: i64) -> Option<i32> {
        let seconds = |wall: i64| wall.div_euclid(1000);
        let guess = self.offset_at(seconds(wall_ms))?;
        let instant = wall_ms - i64::from(guess) * MINUTE_MS;
        self.offset_at(seconds(instant))
    }
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.contains("..")
        && !name.starts_with('/')
        && name
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || "_/+-".contains(char))
}

fn load(name: &str) -> Option<Zone> {
    if !plain(name) {
        return None;
    }
    let mut versions: Vec<String> = std::fs::read_dir(VERSIONS)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            format!(
                "{VERSIONS}/{}/zoneinfo",
                entry.file_name().to_string_lossy()
            )
        })
        .collect();
    versions.sort_by(|one, other| other.cmp(one));
    versions
        .iter()
        .map(String::as_str)
        .chain(FOLDERS)
        .find_map(|folder| {
            let bytes = std::fs::read(format!("{folder}/{name}")).ok()?;
            (bytes.len() <= MOST_FILE)
                .then(|| zone_of(&bytes))
                .flatten()
        })
}

#[derive(Default)]
pub struct OsZones {
    kept: HashMap<String, Option<Rc<Zone>>>,
}

impl Zones for OsZones {
    fn offset_minutes(&mut self, tzid: &str, wall_ms: i64) -> Option<i32> {
        if !self.kept.contains_key(tzid) {
            if self.kept.len() >= MOST_KEPT {
                self.kept.clear();
            }
            self.kept.insert(tzid.to_owned(), load(tzid).map(Rc::new));
        }
        self.kept.get(tzid)?.as_ref()?.offset_minutes(wall_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(version: u8, counts: [u32; 6]) -> Vec<u8> {
        let mut bytes = b"TZif".to_vec();
        bytes.push(version);
        bytes.extend([0; 15]);
        for count in counts {
            bytes.extend(count.to_be_bytes());
        }
        bytes
    }

    fn body(width: usize, moments: &[i64], types: &[(i32, u8)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for moment in moments {
            if width == 8 {
                bytes.extend(moment.to_be_bytes());
            } else {
                bytes.extend(i32::try_from(*moment).unwrap().to_be_bytes());
            }
        }
        for index in 0..moments.len() {
            bytes.push(u8::try_from((index + 1) % 2).unwrap());
        }
        for (seconds, dst) in types {
            bytes.extend(seconds.to_be_bytes());
            bytes.push(*dst);
            bytes.push(0);
        }
        bytes.extend(b"EST\0");
        bytes
    }

    fn eastern(footer: &str) -> Vec<u8> {
        let moments = [1_773_054_000, 1_793_617_200];
        let types = [(-18_000, 0), (-14_400, 1)];
        let counts = [0, 0, 0, 2, 2, 4];
        let mut bytes = header(b'2', counts);
        bytes.extend(body(4, &[0, 1], &types[..]));
        bytes.extend(header(b'2', counts));
        bytes.extend(body(8, &moments, &types));
        bytes.extend(format!("\n{footer}\n").bytes());
        bytes
    }

    const NOVEMBER_2026: i64 = 1_793_617_200 * 1000;
    const JULY_2026: i64 = 1_784_000_000 * 1000;

    #[test]
    fn a_zones_offset_comes_from_its_transitions_and_is_unknown_past_them_when_rules_follow() {
        let zone = zone_of(&eastern("EST5EDT")).unwrap();
        assert_eq!(zone.offset_minutes(JULY_2026), Some(-240));
        assert_eq!(zone.offset_minutes(NOVEMBER_2026 + 86_400_000), Some(-300));
        assert_eq!(zone.offset_minutes(0), Some(-300));
        let slim = zone_of(&eastern("EST5EDT,M3.2.0,M11.1.0")).unwrap();
        assert_eq!(slim.offset_minutes(JULY_2026), Some(-240));
        assert_eq!(slim.offset_minutes(NOVEMBER_2026 + 86_400_000), None);
    }

    #[test]
    fn the_computers_own_zone_file_reads() {
        let Ok(bytes) = std::fs::read("/etc/localtime") else {
            return;
        };
        let zone = zone_of(&bytes).expect("the computer's zone file parses");
        assert!(zone.offset_minutes(1_786_000_000_000).is_some());
    }

    #[test]
    fn only_plain_zone_names_are_looked_up_and_junk_is_not_a_zone() {
        assert!(plain("America/New_York") && plain("Etc/GMT+5"));
        for not in [
            "",
            "../etc/passwd",
            "/etc/passwd",
            "Eastern Standard Time",
            "a\0b",
        ] {
            assert!(!plain(not), "{not}");
        }
        assert_eq!(zone_of(b"not a zone"), None);
        assert_eq!(zone_of(b"TZif"), None);
    }
}
