use std::path::Path;

pub const CARRIER: &str = "carrier.mjs";

pub const FILES: [(&str, &str); 5] = [
    (CARRIER, include_str!("../link/carrier.mjs")),
    ("holder.mjs", include_str!("../link/holder.mjs")),
    ("attach.mjs", include_str!("../link/attach.mjs")),
    (
        "runtime/package.json",
        include_str!("../link/runtime/package.json"),
    ),
    (
        "runtime/package-lock.json",
        include_str!("../link/runtime/package-lock.json"),
    ),
];

const fn fnv(files: &[(&str, &str); 5]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut file = 0;
    while file < files.len() {
        let bytes = files[file].1.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            hash ^= bytes[at] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            at += 1;
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        file += 1;
    }
    hash
}

const HASH: u64 = fnv(&FILES);

pub fn hash() -> String {
    format!("{HASH:016x}")
}

pub fn dir(cache: &str) -> String {
    format!("{cache}/link/{}", hash())
}

pub fn carrier(cache: &str) -> String {
    format!("{}/{CARRIER}", dir(cache))
}

fn complete(dir: &Path) -> bool {
    FILES.iter().all(|(name, _)| dir.join(name).is_file())
}

pub fn ensure(cache: &str, attempt: u64) -> Result<String, String> {
    let dir = dir(cache);
    let at = Path::new(&dir);
    if complete(at) {
        return Ok(dir);
    }
    let parting = format!("{dir}.part-{attempt}");
    let part = Path::new(&parting);
    let made = std::fs::create_dir_all(part.join("runtime")).and_then(|()| {
        FILES
            .iter()
            .try_for_each(|(name, text)| std::fs::write(part.join(name), text))
    });
    if let Err(error) = made {
        drop(std::fs::remove_dir_all(part));
        return Err(format!("couldn't write the sandbox link to {dir}: {error}"));
    }
    let renamed = std::fs::rename(part, at);
    drop(std::fs::remove_dir_all(part));
    match renamed {
        Ok(()) => Ok(dir),
        Err(_) if complete(at) => Ok(dir),
        Err(error) => Err(format!("couldn't put the sandbox link in {dir}: {error}")),
    }
}

pub fn write_file(path: &str, text: &str, attempt: u64) -> Result<bool, String> {
    if std::fs::read_to_string(path).is_ok_and(|was| was == text) {
        return Ok(false);
    }
    if let Some(folder) = Path::new(path).parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("couldn't make {}: {error}", folder.display()))?;
    }
    let part = format!("{path}.part-{attempt}");
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, path))
        .map_err(|error| {
            drop(std::fs::remove_file(&part));
            format!("couldn't write {path}: {error}")
        })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mozaic-ds9-link-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        dir
    }

    #[test]
    fn the_bundles_are_written_once_under_their_hash_and_left_alone_after() {
        let cache = scratch("once");
        let cache_text = cache.display().to_string();
        let dir = ensure(&cache_text, 1).unwrap();
        assert_eq!(dir, format!("{cache_text}/link/{}", hash()));
        for (name, text) in FILES {
            assert_eq!(
                std::fs::read_to_string(Path::new(&dir).join(name)).unwrap(),
                text
            );
        }
        std::fs::write(Path::new(&dir).join("marker"), "kept").unwrap();
        assert_eq!(ensure(&cache_text, 2).unwrap(), dir);
        assert!(Path::new(&dir).join("marker").exists());
        let names: Vec<String> = std::fs::read_dir(cache.join("link"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [hash()]);
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn a_file_is_written_whole_and_only_when_it_changes() {
        let dir = scratch("file");
        let path = dir.join("boxes/ds9-a.json").display().to_string();
        assert!(write_file(&path, "one", 1).unwrap());
        assert!(!write_file(&path, "one", 2).unwrap());
        assert!(write_file(&path, "two", 3).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(std::fs::read_dir(dir.join("boxes")).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
