#[allow(dead_code)]
mod mozaic_threads {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod subjects;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Threads, mozaic_threads);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Threads, mozaic_threads);
