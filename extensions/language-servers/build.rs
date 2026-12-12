fn main() -> anyhow::Result<()> {
    mozaic_witgen::repo_build_script("../..", "wit/language-servers.wit")
}
