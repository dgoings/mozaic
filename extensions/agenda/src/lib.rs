#[allow(dead_code)]
mod mozaic_agenda {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod accepting;
#[cfg(feature = "reactor")]
mod clean;
#[cfg(feature = "reactor")]
mod day;
#[cfg(feature = "reactor")]
mod draw;
#[cfg(feature = "reactor")]
mod drawing;
#[cfg(feature = "reactor")]
mod files;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod ics;
mod limits;
mod order;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod source;
mod time;
#[cfg(feature = "reactor")]
mod zones;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Agenda, mozaic_agenda);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_agenda);
