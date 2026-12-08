#[allow(dead_code)]
mod mozaic_schedules {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod clean;
mod due;
#[cfg(feature = "folds")]
mod folds;
mod limits;
#[cfg(feature = "reactor")]
mod plan;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod tick;
mod time;
#[cfg(feature = "reactor")]
mod timer;
mod words;
#[cfg(feature = "reactor")]
mod zone;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Schedules, mozaic_schedules);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_schedules);
