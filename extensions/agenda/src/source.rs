const FILE_PREFIX: &str = "ics:";
const REPEATS: &str = "~r";

pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn file_event_id(hash: u64, repeats: bool, copy: usize) -> String {
    let mut id = format!("{FILE_PREFIX}{hash:016x}");
    if repeats {
        id.push_str(REPEATS);
    }
    if copy > 0 {
        id.push_str(&format!("~{}", copy + 1));
    }
    id
}

pub fn from_file(id: &str) -> bool {
    id.starts_with(FILE_PREFIX)
}

pub fn repeats(id: &str) -> bool {
    from_file(id) && id.contains(REPEATS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_event_ids_say_where_they_came_from_and_that_they_repeat() {
        let plain = file_event_id(hash("uid-1"), false, 0);
        let repeating = file_event_id(hash("uid-1"), true, 0);
        let copy = file_event_id(hash("uid-1"), true, 1);
        assert!(from_file(&plain) && !repeats(&plain));
        assert!(from_file(&repeating) && repeats(&repeating));
        assert!(repeats(&copy) && copy != repeating);
        assert!(!from_file("r") && !repeats("a~r"));
        assert!(plain.len() <= 40);
    }
}
