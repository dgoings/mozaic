use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::mozaic_agent::{AttachedPicture, Picture};
use crate::pictures::{PASTED, SCREENSHOT_OF};

pub const KIND: &str = "prompt-image";
pub const MOST_PER_PROMPT: usize = 10;
pub const LARGEST_BYTES: usize = 3_750_000;
pub const MOST_BYTES_PER_PROMPT: u64 = 6_000_000;

pub fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

pub fn name_of(path: &str, given: Option<&str>) -> String {
    let given = given.map(str::trim).filter(|name| !name.is_empty());
    if let Some(name) = given {
        return name.to_owned();
    }
    let file = path
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or_default();
    if file.is_empty() {
        PASTED.to_owned()
    } else {
        file.to_owned()
    }
}

pub fn key_of(picture: &Picture) -> String {
    format!("picture:{}", picture.image.hash)
}

pub fn screenshot_name(title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        "Screenshot".to_owned()
    } else {
        format!("{SCREENSHOT_OF}{title}")
    }
}

pub fn vetted(bytes: &[u8]) -> Result<&'static str, String> {
    let mime = mime_of(bytes).ok_or("That isn't a PNG, JPEG, or GIF picture")?;
    if bytes.len() > LARGEST_BYTES {
        return Err("That picture is larger than Claude takes, 3.75 MB".to_owned());
    }
    Ok(mime)
}

pub fn room_for(held: &[AttachedPicture], bytes: usize) -> Result<(), String> {
    if held.len() >= MOST_PER_PROMPT {
        return Err(format!(
            "At most {MOST_PER_PROMPT} pictures go with one prompt"
        ));
    }
    let total: u64 = held.iter().map(|each| each.picture.image.bytes.0).sum();
    if total + bytes as u64 > MOST_BYTES_PER_PROMPT {
        return Err("The pictures for one prompt can total at most 6 MB".to_owned());
    }
    Ok(())
}

pub fn encoded(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn image_block(mime: &str, bytes: &[u8]) -> serde_json::Value {
    serde_json::json!({"type": "image", "mimeType": mime, "data": encoded(bytes)})
}

#[cfg(test)]
mod tests {
    use super::*;
    use mozaic_common::ContentRef;
    use mozaic_wit_json::U64;

    fn picture(name: &str, hash: &str) -> Picture {
        Picture {
            name: name.to_owned(),
            mime: "image/png".to_owned(),
            image: ContentRef {
                hash: hash.to_owned(),
                bytes: U64(10),
            },
        }
    }

    #[test]
    fn pictures_are_kept_as_a_kind_the_store_sweeps() {
        let swept = format!("[[swept-content]]\nkind = \"{KIND}\"");
        assert!(include_str!("../mozaic.toml").contains(&swept));
    }

    #[test]
    fn a_pictures_kind_is_read_from_its_first_bytes() {
        assert_eq!(mime_of(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(mime_of(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(mime_of(b"GIF89a.."), Some("image/gif"));
        assert_eq!(mime_of(b"GIF87a.."), Some("image/gif"));
        assert_eq!(mime_of(b"<svg></svg>"), None);
        assert_eq!(mime_of(b""), None);
    }

    #[test]
    fn a_file_that_is_not_a_picture_is_refused_by_what_it_holds_not_its_name() {
        assert!(vetted(b"just words, named shot.png").is_err());
        assert_eq!(vetted(b"\x89PNG\r\n\x1a\nrest"), Ok("image/png"));
    }

    #[test]
    fn a_picture_past_what_claude_takes_is_refused() {
        let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
        big.resize(LARGEST_BYTES + 1, 0);
        assert!(vetted(&big).unwrap_err().contains("3.75 MB"));
        big.truncate(LARGEST_BYTES);
        assert!(vetted(&big).is_ok());
    }

    #[test]
    fn a_picture_is_called_what_it_was_given_or_its_file() {
        assert_eq!(
            name_of("/tmp/x/abc.png", Some(" Screenshot of Extensions ")),
            "Screenshot of Extensions"
        );
        assert_eq!(name_of("/Users/me/Desktop/bug.png", None), "bug.png");
        assert_eq!(name_of("/Users/me/Desktop/bug.png", Some("  ")), "bug.png");
        assert_eq!(name_of("", None), "Pasted picture");
    }

    #[test]
    fn a_panels_capture_is_named_for_its_title() {
        assert_eq!(screenshot_name("Extensions"), "Screenshot of Extensions");
        assert_eq!(screenshot_name("  "), "Screenshot");
    }

    #[test]
    fn the_same_picture_has_the_same_key() {
        assert_eq!(key_of(&picture("a", "h1")), key_of(&picture("b", "h1")));
        assert_ne!(key_of(&picture("a", "h1")), key_of(&picture("a", "h2")));
    }

    fn held(count: usize, bytes: u64) -> Vec<AttachedPicture> {
        (0..count)
            .map(|each| {
                let mut picture = picture("p", &each.to_string());
                picture.image.bytes = U64(bytes);
                AttachedPicture {
                    key: key_of(&picture),
                    picture,
                }
            })
            .collect()
    }

    #[test]
    fn the_eleventh_picture_says_how_many_go_with_a_prompt() {
        assert!(room_for(&held(9, 10), 10).is_ok());
        assert_eq!(
            room_for(&held(10, 10), 10).unwrap_err(),
            "At most 10 pictures go with one prompt"
        );
    }

    #[test]
    fn pictures_for_one_prompt_total_at_most_what_a_message_can_carry() {
        assert!(room_for(&held(2, 2_900_000), 200_000).is_ok());
        assert!(
            room_for(&held(2, 2_900_000), 300_000)
                .unwrap_err()
                .contains("6 MB")
        );
    }

    #[test]
    fn a_block_carries_the_bytes_as_base64_with_their_kind() {
        let block = image_block("image/png", b"\x89PNG");
        assert_eq!(block["type"], "image");
        assert_eq!(block["mimeType"], "image/png");
        assert_eq!(block["data"], "iVBORw==");
    }
}
