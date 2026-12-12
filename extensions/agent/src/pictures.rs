#[cfg(any(test, feature = "folds"))]
use crate::mozaic_agent::AttachedPicture;
use crate::mozaic_agent::Picture;
#[cfg(any(test, feature = "folds"))]
use mozaic_ui::ImageFormat;

#[cfg(any(test, feature = "folds"))]
pub const THUMBNAIL_WIDTH: u32 = 220;

pub const PASTED: &str = "Pasted picture";
pub const SCREENSHOT_OF: &str = "Screenshot of ";

#[cfg(any(test, feature = "folds"))]
pub fn format_of(mime: &str) -> Option<ImageFormat> {
    match mime {
        "image/png" => Some(ImageFormat::Png),
        "image/jpeg" => Some(ImageFormat::Jpeg),
        "image/gif" => Some(ImageFormat::Gif),
        _ => None,
    }
}

pub fn phrase(name: &str) -> String {
    if name == PASTED {
        return "a pasted picture".to_owned();
    }
    match name.strip_prefix(SCREENSHOT_OF) {
        Some(of) => format!("a screenshot of {of}"),
        None => name.to_owned(),
    }
}

pub fn phrases(pictures: &[Picture]) -> Vec<String> {
    pictures
        .iter()
        .map(|picture| phrase(&picture.name))
        .collect()
}

#[cfg(any(test, feature = "folds"))]
pub fn chip_label(attached: &AttachedPicture) -> String {
    attached.picture.name.clone()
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
    fn the_turn_names_a_screenshot_a_paste_and_a_file_in_words() {
        assert_eq!(
            phrase("Screenshot of Extensions"),
            "a screenshot of Extensions"
        );
        assert_eq!(phrase("Pasted picture"), "a pasted picture");
        assert_eq!(phrase("bug.png"), "bug.png");
        assert_eq!(
            phrases(&[picture("Pasted picture", "a"), picture("bug.png", "b")]),
            ["a pasted picture", "bug.png"]
        );
    }

    #[test]
    fn a_kind_maps_to_the_windows_image_format() {
        assert_eq!(format_of("image/jpeg"), Some(ImageFormat::Jpeg));
        assert_eq!(format_of("image/webp"), None);
    }
}
