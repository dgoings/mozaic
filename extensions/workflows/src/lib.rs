#[allow(dead_code)]
mod mozaic_workflows {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod backup;
mod cap;
#[cfg(feature = "reactor")]
mod choices;
mod clean;
#[cfg(feature = "reactor")]
mod clock;
mod conditions;
mod draft;
#[cfg(feature = "reactor")]
mod drafting;
#[cfg(feature = "folds")]
mod folds;
mod guard;
mod limits;
#[cfg(feature = "folds")]
mod page;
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
mod words;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Workflows, mozaic_workflows);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_workflows);
