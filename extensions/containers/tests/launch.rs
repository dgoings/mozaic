use mozaic_containers::{Chip, LaunchShell, Placement, ShellPlaced};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;

#[test]
#[ignore = "loads the built containers extension, which the real tier builds"]
fn a_terminal_in_a_docker_folder_starts_in_its_container_and_one_elsewhere_stays_on_this_mac() {
    let work = tempfile::tempdir().unwrap();
    let folder = work.path().join("app");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    let folder = folder.display().to_string();
    let settings = format!("[extensions.\"mozaic:containers\"]\nfolders = [{folder:?}]\n");
    let rig = Rig::with_settings(&["extensions/containers", "extensions/terminal"], &settings);
    let cwd = format!("{folder}/src");
    let launched = rig.request(
        "terminal:a",
        &LaunchShell {
            cwd: cwd.clone(),
            rebuild: true,
        },
    );
    let WitResult::Ok {
        value: Some(launch),
    } = launched
    else {
        panic!("{launched:?}")
    };
    assert!(
        launch.shell.starts_with("docker:mozaic-app-"),
        "{}",
        launch.shell
    );
    assert_eq!(launch.program, "/bin/sh");
    for wanted in [
        ("MOZAIC_CONTAINER_FOLDER", folder.as_str()),
        ("MOZAIC_CONTAINER_CWD", cwd.as_str()),
        ("MOZAIC_CONTAINER_REBUILD", "1"),
    ] {
        let wanted = (wanted.0.to_owned(), wanted.1.to_owned());
        assert!(launch.env.contains(&wanted), "{:?}", launch.env);
    }
    rig.wait_for::<ShellPlaced>("terminal:a", |placed| placed.container.is_some());
    let placed = rig.query("terminal:a", &Placement {}).unwrap();
    assert_eq!(placed.folder, folder);
    let chip = rig.query("terminal:a", &Chip {}).unwrap();
    assert_eq!(chip.text, "Docker");
    let placing = chip.placing.as_ref().unwrap();
    assert_eq!((placing.quiet.as_ref(), placing.inline), (None, true));
    let labels: Vec<&str> = chip.menu.iter().map(|entry| entry.label.as_str()).collect();
    assert_eq!(labels, ["This Mac", "Docker", "Rebuild container"]);
    assert_eq!(
        chip.menu[1].description.as_deref(),
        Some("app in its own container")
    );

    let elsewhere = rig.request(
        "terminal:b",
        &LaunchShell {
            cwd: work.path().display().to_string(),
            rebuild: false,
        },
    );
    assert_eq!(elsewhere, WitResult::Ok { value: None });
    rig.wait_for::<ShellPlaced>("terminal:b", |placed| placed.container.is_none());
    assert_eq!(rig.query("terminal:b", &Placement {}), None);
    let mac = rig.query("terminal:b", &Chip {}).unwrap();
    assert_eq!(mac.text, "This Mac");
    assert!(matches!(
        mac.placing.unwrap().quiet,
        Some(mozaic_ui::Quiet::MenuOnly)
    ));
}
