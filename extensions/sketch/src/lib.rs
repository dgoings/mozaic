#[allow(dead_code)]
mod mozaic_sketch {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "folds")]
mod apps;
mod banner;
#[cfg(feature = "folds")]
mod bar;
#[cfg(feature = "reactor")]
mod expand;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "folds")]
mod format;
mod names;
#[cfg(feature = "reactor")]
mod paths;
#[cfg(feature = "reactor")]
mod picks;
#[cfg(feature = "reactor")]
mod pictures;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod reader;
mod shape;
#[cfg(feature = "reactor")]
mod steps;

const NO_BLOCKS: &[u8] = b"[]";
const LARGEST: usize = 256 * 1024;
const MOST_BLOCKS: usize = 2_000;
const MOST_KEPT: usize = 200;

#[cfg(feature = "reactor")]
mod waiting;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Sketch, mozaic_sketch);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Sketcher, mozaic_sketch);
