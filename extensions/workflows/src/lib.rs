#[allow(dead_code)]
mod mozaic_workflows {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod backup;
mod clean;
#[cfg(feature = "folds")]
mod folds;
mod guard;
mod limits;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod run;
mod template;
mod time;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Workflows, mozaic_workflows);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_workflows);
