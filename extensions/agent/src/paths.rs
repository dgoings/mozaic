pub fn without_line(path: &str) -> &str {
    let mut rest = path;
    while let Some((before, after)) = rest.rsplit_once(':') {
        if after.is_empty() || !after.bytes().all(|byte| byte.is_ascii_digit()) {
            break;
        }
        rest = before;
    }
    rest
}
