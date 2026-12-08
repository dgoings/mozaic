fn main() -> anyhow::Result<()> {
    mozaic_witgen::repo_build_script("../..", "../../extensions/schedules/wit/schedules.wit")
}
