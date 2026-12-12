use crate::common;

#[test]
fn the_app_has_the_generated_types_for_each_protocol() {
    for wit in [
        "agent",
        "ask-and-run",
        "attention",
        "canvas",
        "common",
        "file",
        "git",
        "terminal",
        "threads",
        "ui",
        "window",
        "workspace",
    ] {
        let repo = common::repo();
        let extension = repo.join(format!("extensions/{wit}/wit/{wit}.wit"));
        let path = if extension.is_file() {
            extension
        } else {
            repo.join(format!("wit/{wit}.wit"))
        };
        let dirs = mozaic_witgen::repo_wit_dirs(&repo).unwrap();
        let dirs: Vec<&std::path::Path> = dirs.iter().map(std::path::PathBuf::as_path).collect();
        let file = mozaic_witgen::generate_beside(&path, &dirs).unwrap();
        mozaic_testing::golden(
            &common::repo().join(format!("app/src/generated/{}.ts", file.stem)),
            &file.typescript,
        );
    }
}
