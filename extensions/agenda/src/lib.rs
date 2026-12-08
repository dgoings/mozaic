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
#[cfg(feature = "folds")]
mod folds;
mod limits;
#[cfg(feature = "reactor")]
mod reactor;
mod time;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Agenda, mozaic_agenda);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_agenda);
