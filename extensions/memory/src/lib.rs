#[allow(dead_code)]
mod mozaic_memory {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod draw;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod git;
#[cfg(feature = "reactor")]
mod index;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod store;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Shelf, mozaic_memory);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_memory);
