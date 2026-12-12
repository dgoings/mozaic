use serde_json::Value;

const SEPARATOR: &[u8] = b"\r\n\r\n";
const LENGTH: &str = "content-length";
const LARGEST_MESSAGE: usize = 16 * 1024 * 1024;
const LARGEST_HEADER: usize = 8 * 1024;

#[derive(Default)]
pub struct Framer {
    buffer: Vec<u8>,
    skipping: usize,
}

enum Next {
    Wait,
    Dropped,
    Message(Value),
}

impl Framer {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
        let skipped = self.skipping.min(chunk.len());
        self.skipping -= skipped;
        self.buffer.extend_from_slice(&chunk[skipped..]);
        let mut messages = Vec::new();
        loop {
            match self.next() {
                Next::Wait => return messages,
                Next::Dropped => {}
                Next::Message(message) => messages.push(message),
            }
        }
    }

    fn next(&mut self) -> Next {
        let Some(end) = find(&self.buffer, SEPARATOR) else {
            if self.buffer.len() > LARGEST_HEADER {
                self.buffer.clear();
            }
            return Next::Wait;
        };
        let header = String::from_utf8_lossy(&self.buffer[..end]).into_owned();
        let body = end + SEPARATOR.len();
        let Some(length) = length_of(&header) else {
            self.buffer.drain(..body);
            return Next::Dropped;
        };
        if length > LARGEST_MESSAGE {
            self.buffer.drain(..body);
            let held = self.buffer.len().min(length);
            self.buffer.drain(..held);
            self.skipping = length - held;
            return Next::Dropped;
        }
        if self.buffer.len() < body + length {
            return Next::Wait;
        }
        let message = serde_json::from_slice(&self.buffer[body..body + length]);
        self.buffer.drain(..body + length);
        message.map_or(Next::Dropped, Next::Message)
    }
}

pub fn frame(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn length_of(header: &str) -> Option<usize> {
    header.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(LENGTH)
            .then(|| value.trim().parse().ok())?
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn hello() -> Vec<u8> {
        frame(&json!({"jsonrpc": "2.0", "method": "hello", "params": {"name": "é"}}))
    }

    #[test]
    fn a_frame_is_its_length_in_bytes_then_the_message() {
        let bytes = frame(&json!({"id": 1, "name": "é"}));
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text, "Content-Length: 20\r\n\r\n{\"id\":1,\"name\":\"é\"}");
    }

    #[test]
    fn a_message_split_across_chunks_comes_out_once_when_its_last_byte_arrives() {
        let bytes = hello();
        let mut framer = Framer::default();
        let mut found = Vec::new();
        for byte in &bytes[..bytes.len() - 1] {
            found.extend(framer.push(&[*byte]));
        }
        assert!(found.is_empty());
        found.extend(framer.push(&bytes[bytes.len() - 1..]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["params"]["name"], "é");
    }

    #[test]
    fn several_messages_in_one_chunk_come_out_in_order_and_a_partial_one_waits() {
        let mut bytes = frame(&json!({"id": 1}));
        bytes.extend(frame(&json!({"id": 2})));
        let third = frame(&json!({"id": 3}));
        bytes.extend(&third[..10]);
        let mut framer = Framer::default();
        let found = framer.push(&bytes);
        assert_eq!(found, [json!({"id": 1}), json!({"id": 2})]);
        assert_eq!(framer.push(&third[10..]), [json!({"id": 3})]);
    }

    #[test]
    fn headers_in_any_case_and_extra_headers_are_read() {
        let body = r#"{"id":7}"#;
        let text = format!(
            "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        assert_eq!(Framer::default().push(text.as_bytes()), [json!({"id": 7})]);
    }

    #[test]
    fn a_body_that_isnt_json_is_dropped_and_the_next_message_still_comes() {
        let mut bytes = b"Content-Length: 3\r\n\r\nabc".to_vec();
        bytes.extend(frame(&json!({"id": 1})));
        assert_eq!(Framer::default().push(&bytes), [json!({"id": 1})]);
    }

    #[test]
    fn a_message_too_large_to_keep_is_skipped_as_it_arrives() {
        let mut framer = Framer::default();
        let huge = format!("Content-Length: {}\r\n\r\n", LARGEST_MESSAGE + 10);
        assert!(framer.push(huge.as_bytes()).is_empty());
        assert!(framer.push(&vec![b'x'; LARGEST_MESSAGE]).is_empty());
        let mut rest = vec![b'x'; 10];
        rest.extend(frame(&json!({"id": 9})));
        assert_eq!(framer.push(&rest), [json!({"id": 9})]);
        assert!(framer.buffer.is_empty());
    }
}
