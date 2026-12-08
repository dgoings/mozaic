use std::path::{Path, PathBuf};

use crate::limits::MOST_BACKUP;
use crate::mozaic_workflows::Workflow;

fn folder() -> Result<PathBuf, String> {
    std::env::var("MOZAIC_CONFIG_DIR")
        .map(|config| Path::new(&config).join("workflows"))
        .map_err(|_| "Mozaic's config folder isn't known".to_owned())
}

pub fn write_in(folder: &Path, workflow: &Workflow) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(workflow).map_err(|error| error.to_string())?;
    let temp = folder.join(format!(".{}.json.tmp", workflow.id));
    std::fs::write(&temp, json).map_err(|error| error.to_string())?;
    std::fs::rename(&temp, folder.join(format!("{}.json", workflow.id)))
        .map_err(|error| error.to_string())
}

pub fn write(workflow: &Workflow) -> Result<(), String> {
    write_in(&folder()?, workflow)
}

pub fn read(file: &str) -> Result<Workflow, String> {
    let size = std::fs::metadata(file)
        .map_err(|error| format!("couldn't read {file}: {error}"))?
        .len();
    if size > MOST_BACKUP {
        return Err(format!("{file} is over {} KB", MOST_BACKUP / 1024));
    }
    let json =
        std::fs::read_to_string(file).map_err(|error| format!("couldn't read {file}: {error}"))?;
    serde_json::from_str(&json).map_err(|error| format!("{file} isn't a workflow: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workflow(id: &str, version: u32) -> Workflow {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": "Morning", "version": version, "when": {"_tag": "manual"},
            "steps": [{"_tag": "signal", "severity": "info", "title": "Hi"}], "on": false
        }))
        .unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("workflows-backup-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&folder));
        folder
    }

    #[test]
    fn a_backup_is_written_whole_replaced_atomically_and_read_back() {
        let folder = scratch("write");
        write_in(&folder, &workflow("morning", 1)).unwrap();
        write_in(&folder, &workflow("morning", 2)).unwrap();
        let file = folder.join("morning.json");
        let back = read(file.to_str().unwrap()).unwrap();
        assert_eq!((back.id.as_str(), back.version), ("morning", 2));
        let names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["morning.json"]);
        drop(std::fs::remove_dir_all(&folder));
    }

    #[test]
    fn a_file_that_is_not_a_workflow_or_is_too_big_is_refused() {
        let folder = scratch("read");
        std::fs::create_dir_all(&folder).unwrap();
        let junk = folder.join("junk.json");
        std::fs::write(&junk, "{}").unwrap();
        assert!(
            read(junk.to_str().unwrap())
                .unwrap_err()
                .contains("isn't a workflow")
        );
        let big = folder.join("big.json");
        std::fs::write(&big, vec![b' '; 300_000]).unwrap();
        assert!(
            read(big.to_str().unwrap())
                .unwrap_err()
                .contains("over 256 KB")
        );
        assert!(
            read("/no/such/file.json")
                .unwrap_err()
                .contains("couldn't read")
        );
        drop(std::fs::remove_dir_all(&folder));
    }
}
