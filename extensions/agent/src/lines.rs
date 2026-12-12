pub fn first_line(answer: &str) -> &str {
    answer
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turn_keeps_the_first_line_that_says_something() {
        assert_eq!(
            first_line("\n  Seven changes this week.\nmore"),
            "Seven changes this week."
        );
        assert_eq!(first_line(""), "");
    }
}
