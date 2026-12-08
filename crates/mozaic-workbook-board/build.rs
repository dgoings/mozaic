fn main() -> anyhow::Result<()> {
    mozaic_witgen::repo_build_script(
        "../..",
        "../../extensions/workbook-board/wit/workbook-board.wit",
    )
}
