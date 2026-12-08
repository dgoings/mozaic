use std::collections::HashMap;

use crate::mozaic_agent::MemoryReading;

pub const SHELL: &str = "/bin/sh";
const RECORDS_PID: &str = r#"echo $$ > "$1"; shift; exec "$@""#;
const PIDS: &str = "pids";
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub struct Known {
    pub strm: String,
    pub group: u32,
    pub local_only: bool,
}

fn hashed(stream: &str) -> String {
    let hash = stream.bytes().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    });
    format!("{hash:016x}")
}

pub fn pids_folder(cache: &str) -> String {
    format!("{cache}/{PIDS}")
}

pub fn pid_file(cache: &str, stream: &str) -> String {
    format!("{}/{}", pids_folder(cache), hashed(stream))
}

pub fn wrapped(program: &str, args: &[String], pid_file: &str) -> (String, Vec<String>) {
    let args = ["-c", RECORDS_PID, "sh", pid_file, program]
        .into_iter()
        .map(ToOwned::to_owned)
        .chain(args.iter().cloned())
        .collect();
    (SHELL.to_owned(), args)
}

pub fn group_in(pid_file: &str) -> Option<u32> {
    std::fs::read_to_string(pid_file).ok()?.trim().parse().ok()
}

pub fn groups(listed: &[String]) -> HashMap<u32, u64> {
    let mut sums = HashMap::new();
    for line in listed {
        let mut fields = line.split_whitespace();
        let (Some(group), Some(rss), None) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(group), Ok(rss)) = (group.parse::<u32>(), rss.parse::<u64>()) else {
            continue;
        };
        *sums.entry(group).or_insert(0) += rss;
    }
    sums
}

pub fn readings(known: Vec<Known>, groups: &HashMap<u32, u64>) -> Vec<MemoryReading> {
    known
        .into_iter()
        .filter_map(|known| {
            let rss = *groups.get(&known.group)?;
            Some(MemoryReading {
                strm: known.strm,
                rss_kb: mozaic_wit_json::U64(rss),
                local_only: known.local_only,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(ToOwned::to_owned).collect()
    }

    #[test]
    fn ps_lines_sum_resident_memory_per_process_group_and_skip_what_isnt_a_row() {
        let listed = lines(
            "    1  12000\n  501  20480\n  501   1024\n  777    300\n\n  abc 12\n  501\n  501 10 extra\n",
        );
        let sums = groups(&listed);
        assert_eq!(sums.get(&501), Some(&21_504));
        assert_eq!(sums.get(&777), Some(&300));
        assert_eq!(sums.get(&1), Some(&12_000));
        assert_eq!(sums.len(), 3);
    }

    #[test]
    fn only_the_groups_agent_started_are_read_and_a_gone_one_is_left_out() {
        let sums = groups(&lines("501 2048\n501 1024\n900 50000\n"));
        let known = vec![
            Known {
                strm: "terminal:a".into(),
                group: 501,
                local_only: false,
            },
            Known {
                strm: "terminal:b".into(),
                group: 640,
                local_only: true,
            },
        ];
        let read = readings(known, &sums);
        assert_eq!(read.len(), 1);
        assert_eq!(
            (read[0].strm.as_str(), read[0].rss_kb.0, read[0].local_only),
            ("terminal:a", 3072, false)
        );
    }

    #[test]
    fn the_launch_records_its_pid_in_a_file_named_for_the_stream_then_runs_the_command() {
        let pid_file = pid_file("/cache", "terminal:a");
        assert!(pid_file.starts_with("/cache/pids/"));
        assert_ne!(pid_file, super::pid_file("/cache", "terminal:b"));
        let (program, args) = wrapped("node", &["agent.mjs".to_owned()], &pid_file);
        assert_eq!(program, "/bin/sh");
        assert_eq!(args[..3], ["-c", RECORDS_PID, "sh"]);
        assert_eq!(args[3..], [pid_file.as_str(), "node", "agent.mjs"]);
    }

    #[test]
    fn the_wrapper_keeps_the_pid_so_the_file_names_the_process_group() {
        let dir = std::env::temp_dir().join(format!("agent-pids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pid").display().to_string();
        let (program, args) = wrapped("/bin/sh", &["-c".into(), "echo $$".into()], &file);
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap();
        let printed: u32 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap();
        assert_eq!(group_in(&file), Some(printed));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
