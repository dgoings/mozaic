#[allow(dead_code)]
mod mozaic_language_servers {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "folds")]
mod folds;
mod frames;
mod lsp;
#[cfg(feature = "reactor")]
mod reactor;
mod servers;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Servers, mozaic_language_servers);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Keeper, mozaic_language_servers);
