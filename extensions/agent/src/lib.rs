#[allow(dead_code)]
mod mozaic_agent {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mod account;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod agents;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod answers;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod attaching;
#[cfg(feature = "folds")]
mod bar;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod choosing;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod claudes;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod container;
#[cfg(feature = "folds")]
mod cost;
mod excerpt;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod finding;
#[cfg(feature = "folds")]
mod folds;
#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mod guard;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod limits;
#[cfg(feature = "folds")]
mod lines;
#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mod looking;
#[cfg(feature = "folds")]
mod marks;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod memory;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod names;
#[cfg(feature = "folds")]
mod opened;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod paths;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod pictures;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod places;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod pressure;
#[cfg(feature = "folds")]
mod progress;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod questions;
#[cfg(feature = "folds")]
mod rail;
#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mod reactor;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod restart;
#[cfg(feature = "folds")]
mod roster;
#[cfg(feature = "folds")]
mod running;
#[cfg(feature = "folds")]
mod runs;
#[cfg(any(test, feature = "folds"))]
mod send;
#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mod session;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod sessions;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod skills;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod stopping;
#[cfg(feature = "folds")]
mod stream;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod tools;
#[cfg(any(test, all(feature = "reactor", target_arch = "wasm32")))]
mod turn;
#[cfg(any(
    test,
    feature = "folds",
    all(feature = "reactor", target_arch = "wasm32")
))]
mod usage;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Agent, mozaic_agent);
#[cfg(all(feature = "reactor", target_arch = "wasm32"))]
mozaic_reactor::reactor!(reactor::Agent, mozaic_agent);
