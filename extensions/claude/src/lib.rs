#[allow(dead_code)]
mod mozaic_claude {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod keyed;
#[cfg(any(test, feature = "reactor"))]
mod matching;
#[cfg(feature = "reactor")]
mod reactor;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Claude, mozaic_claude);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Claude, mozaic_claude);
