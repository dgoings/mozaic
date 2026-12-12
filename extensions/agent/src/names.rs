pub const CARD_KEY: &str = "send-to";
pub const THREAD_STREAM: &str = "thread:";

pub fn is_thread(stream: &str) -> bool {
    stream.starts_with(THREAD_STREAM)
}

#[cfg(any(test, feature = "folds"))]
pub fn sender_signed(terminal: &str, name: &str) -> String {
    if is_thread(terminal) {
        name.to_owned()
    } else {
        claude_in(name)
    }
}

pub fn claude_in(name: &str) -> String {
    format!("Claude in {name}")
}

#[cfg(any(test, feature = "folds"))]
pub fn signed(sender: &str) -> &str {
    sender.strip_prefix("Claude in ").unwrap_or(sender)
}

pub fn sent_to_title(asked: &str, done: bool) -> String {
    let verb = if done { "Sent" } else { "Send" };
    format!("{verb} to {}", claude_in(asked))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_turn_is_signed_with_the_senders_name_alone() {
        assert_eq!(claude_in("mozaic"), "Claude in mozaic");
        assert_eq!(signed(&claude_in("mozaic")), "mozaic");
        assert_eq!(signed("mozaic"), "mozaic");
    }

    #[test]
    fn a_thread_turn_is_signed_with_who_said_it_and_a_terminals_with_claude_in() {
        assert_eq!(
            sender_signed("thread:mozaic:file|/a.rs", "Autumn"),
            "Autumn"
        );
        assert_eq!(sender_signed("terminal:1", "mozaic"), "Claude in mozaic");
        assert!(is_thread("thread:x") && !is_thread("terminal:1"));
    }

    #[test]
    fn the_tool_row_says_where_the_message_went_once_it_has() {
        assert_eq!(
            sent_to_title("explorer", false),
            "Send to Claude in explorer"
        );
        assert_eq!(
            sent_to_title("explorer", true),
            "Sent to Claude in explorer"
        );
    }
}
