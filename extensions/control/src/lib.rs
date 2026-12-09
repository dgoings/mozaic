#[allow(dead_code)]
mod mozaic_control {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod buttons;
#[cfg(feature = "reactor")]
mod clock;
mod draw;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod gather;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod rows;
#[cfg(feature = "reactor")]
mod zone;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Control, mozaic_control);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Control, mozaic_control);
