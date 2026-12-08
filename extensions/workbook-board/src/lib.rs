#[allow(dead_code)]
mod mozaic_workbook_board {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

#[cfg(feature = "reactor")]
mod details;
#[cfg(feature = "reactor")]
mod draw;
#[cfg(feature = "folds")]
mod folds;
#[cfg(feature = "reactor")]
mod moves;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
mod tasks;

#[cfg(feature = "folds")]
mozaic_fold::fold!(folds::Boards, mozaic_workbook_board);
#[cfg(feature = "reactor")]
mozaic_reactor::reactor!(reactor::Boards, mozaic_workbook_board);
