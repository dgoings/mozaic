#[allow(dead_code)]
mod mozaic_ds9 {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

mod boxes;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod link;
#[cfg(feature = "reactor")]
mod provider;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "folds")]
mod view;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Sandboxes, mozaic_ds9);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Ds9, mozaic_ds9);
