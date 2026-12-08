use crate::day;
use crate::draw::{self, Moment};
use crate::files;
use crate::mozaic_agenda::{AgendaDrawn, Drawn, EventsOf, PACKAGE, StandingAfter, Suggestions};
use crate::time::{date_text, day_of};

fn draw(now: i64, offset: i32) -> Result<(), String> {
    let today = day_of(now, offset);
    let date = date_text(today);
    let events = mozaic_reactor::query(
        PACKAGE,
        &EventsOf {
            date: date.clone(),
            source: None,
        },
    )?;
    let waiting = mozaic_reactor::query(PACKAGE, &Suggestions {})?;
    let moment = Moment { now, offset };
    let blocks = draw::page(moment, today, &events, &waiting, &files::notices());
    let bytes = serde_json::to_vec(&blocks).map_err(|error| error.to_string())?;
    let kept = mozaic_reactor::content::put(draw::KIND, &bytes)?;
    let before = mozaic_reactor::query(PACKAGE, &Drawn {})?;
    if before.as_ref().map(|before| &before.hash) != Some(&kept.hash) {
        let drawn = AgendaDrawn {
            date: date.clone(),
            blocks: kept,
        };
        mozaic_reactor::emit(PACKAGE, &drawn, None)?;
    }
    let standing = mozaic_reactor::query(PACKAGE, &StandingAfter { today: date })?;
    if day::wanted(events.len(), standing.later_days) {
        let boundary = draw::next_boundary(moment, today, &events);
        day::arm(now, draw::wake_in_ms(now, boundary));
    } else {
        day::disarm();
    }
    Ok(())
}

pub fn draw_at(now: i64, offset: i32) {
    if let Err(reason) = draw(now, offset) {
        eprintln!("drawing the page: {reason}");
    }
}

pub async fn draw_soon(now: u64) {
    let now = i64::try_from(now).unwrap_or(i64::MAX);
    let Some(offset) = day::offset(now).await else {
        eprintln!("reading the date failed; the page will draw when it next can");
        return;
    };
    draw_at(now, offset);
}

pub async fn draw_now() {
    match day::read_clock().await {
        Some(clock) => {
            files::begin(clock.now, clock.offset_minutes);
            draw_at(clock.now, clock.offset_minutes);
        }
        None => eprintln!("reading the date failed; the page will draw when it next can"),
    }
}
