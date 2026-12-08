#[allow(dead_code)]
mod mozaic_workflows {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod backup;
mod cap;
mod clean;
mod conditions;
#[cfg(feature = "folds")]
mod folds;
mod guard;
mod limits;
#[cfg(feature = "reactor")]
mod prompting;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod routes;
#[cfg(feature = "reactor")]
mod run;
#[cfg(feature = "reactor")]
mod scheduling;
mod template;
mod time;
mod triggers;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Workflows, mozaic_workflows);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_workflows);
