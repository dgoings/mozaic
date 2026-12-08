#[allow(dead_code)]
mod mozaic_todo {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod asking;
#[cfg(feature = "reactor")]
mod clean;
#[cfg(feature = "reactor")]
mod day;
#[cfg(feature = "folds")]
mod folds;
mod limits;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod ticks;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Todos, mozaic_todo);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_todo);
