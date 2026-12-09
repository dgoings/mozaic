#[allow(dead_code)]
mod mozaic_ds9 {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

mod back;
mod boxes;
#[cfg(feature = "reactor")]
mod bringing;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "folds")]
mod form;
#[cfg(feature = "reactor")]
mod jobs;
#[cfg(feature = "reactor")]
mod limits;
#[cfg(feature = "reactor")]
mod link;
#[cfg(feature = "reactor")]
mod make;
mod making;
mod moves;
#[cfg(feature = "reactor")]
mod moving;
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
