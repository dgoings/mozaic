#[allow(dead_code)]
mod mozaic_canvas {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod docking;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod rails;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod split;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Canvas, mozaic_canvas);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Canvas, mozaic_canvas);
