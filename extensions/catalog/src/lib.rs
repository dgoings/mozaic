#[allow(dead_code)]
mod mozaic_catalog {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(any(feature = "folds", feature = "reactor"))]
#[cfg_attr(not(all(feature = "folds", feature = "reactor")), allow(dead_code))]
mod about;
#[cfg(any(feature = "folds", feature = "reactor"))]
#[cfg_attr(not(all(feature = "folds", feature = "reactor")), allow(dead_code))]
mod adds;
#[cfg(feature = "reactor")]
mod fetching;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "folds")]
mod page;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(any(feature = "folds", feature = "reactor"))]
#[cfg_attr(not(all(feature = "folds", feature = "reactor")), allow(dead_code))]
mod store;
#[cfg(feature = "folds")]
mod store_page;
#[cfg(feature = "reactor")]
mod wit_docs;
#[cfg(feature = "folds")]
mod yours;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Catalog, mozaic_catalog);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Pages, mozaic_catalog);
