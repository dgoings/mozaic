#[allow(dead_code)]
mod mozaic_file {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

mod browse;

const TEXT: &str = "file-text";

const IMAGES: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp", "ico",
];

fn is_image(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| IMAGES.contains(&extension.to_ascii_lowercase().as_str()))
}

#[cfg(feature = "reactor")]
mod finding;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod listings;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod table;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::FilePanel, mozaic_file);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Files, mozaic_file);
