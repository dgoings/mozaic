#[allow(dead_code)]
mod mozaic_codex {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod keyed;
#[cfg(feature = "reactor")]
mod reactor;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Codex, mozaic_codex);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Codex, mozaic_codex);
