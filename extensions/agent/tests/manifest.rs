const MANIFEST: &str = include_str!("../mozaic.toml");

#[test]
fn every_kind_of_tool_content_agent_keeps_is_swept() {
    for kind in ["command-output", "tool-output", "tool-input", "tool-diff"] {
        let swept = format!("[[swept-content]]\nkind = \"{kind}\"");
        assert!(MANIFEST.contains(&swept), "{kind} is kept but never swept");
    }
}
