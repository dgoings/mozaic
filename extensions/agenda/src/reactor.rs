use std::time::Duration;

use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event, Request};

use crate::limits::MOST_OPEN_SUGGESTIONS;
use crate::mozaic_agenda::{
    Accept, AcceptReply, Day, DayReply, DaySet, DaySource, Dismiss, DismissReply, EventsOf,
    FindSuggestion, PACKAGE, Reactor, SameSuggestion, SetDay, SetDayReply, StandingAfter, Suggest,
    SuggestReply, Suggestion, SuggestionDismissed, SuggestionMade, SuggestionState,
};
use crate::time::{date_text, day_of, parse_date};
use crate::{accepting, clean, day, drawing, files};

const ANSWER_WITHIN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Keeper;

impl Restarted for Keeper {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        mozaic_reactor::spawn(drawing::draw_now());
        Ok(())
    }
}

fn answer<R: Request>(id: &str, reply: &R::Reply) {
    if let Err(reason) = mozaic_reactor::reply::<R>(id, reply) {
        eprintln!("agenda: couldn't answer {id}: {reason}");
    }
}

fn day_asked(date: &str) -> Result<i64, String> {
    parse_date(date).ok_or_else(|| "a date is written YYYY-MM-DD, such as 2026-12-08".to_owned())
}

async fn set(event: Event<SetDay>) -> Result<u32, String> {
    let Event {
        id,
        ts,
        stream,
        payload,
        ..
    } = event;
    let date = day_asked(&payload.date)?;
    let now = i64::try_from(ts).unwrap_or(i64::MAX);
    let offset = day::offset(now)
        .await
        .ok_or_else(|| "couldn't read this computer's time zone; try again".to_owned())?;
    let today = day_of(now, offset);
    if files::sync() {
        drawing::draw_at(now, offset);
    }
    let events = clean::events(date, today, offset, payload.events)?;
    let date = date_text(date);
    let stored = mozaic_reactor::query(
        PACKAGE,
        &EventsOf {
            date: date.clone(),
            source: Some(DaySource::Agent),
        },
    )?;
    let count = u32::try_from(events.len()).unwrap_or(u32::MAX);
    if stored == events {
        return Ok(count);
    }
    let set = DaySet {
        date,
        events,
        from: DaySource::Agent,
        by: Some(stream),
    };
    mozaic_reactor::emit(PACKAGE, &set, Some(&id))?;
    drawing::draw_at(now, offset);
    Ok(count)
}

async fn answered_set(event: Event<SetDay>) {
    let id = event.id.clone();
    let reply = match set(event).await {
        Ok(value) => SetDayReply::Ok { value },
        Err(value) => SetDayReply::Err { value },
    };
    answer::<SetDay>(&id, &reply);
}

async fn answered_accept(event: Event<Accept>) {
    let Event {
        id, ts, payload, ..
    } = event;
    let reply = match accepting::accept(payload.id, id.clone(), ts).await {
        Ok(()) => AcceptReply::Ok { value: () },
        Err(value) => AcceptReply::Err { value },
    };
    answer::<Accept>(&id, &reply);
}

fn later<R>(work: impl Future<Output = ()> + 'static) -> Answer<R> {
    mozaic_reactor::spawn(work);
    Answer::Later(ANSWER_WITHIN)
}

fn suggested(event: Event<Suggest>) -> Result<String, String> {
    let Event {
        id,
        ts,
        stream,
        payload,
        ..
    } = event;
    let made = clean::suggestion(&payload.text, payload.why, payload.accept)?;
    let same = SameSuggestion {
        text: made.text.clone(),
        accept: made.accept.clone(),
    };
    if let Some(existing) = mozaic_reactor::query(PACKAGE, &same)? {
        return Ok(existing);
    }
    let standing = mozaic_reactor::query(
        PACKAGE,
        &StandingAfter {
            today: String::new(),
        },
    )?;
    if standing.open_suggestions as usize >= MOST_OPEN_SUGGESTIONS {
        return Err(format!(
            "{MOST_OPEN_SUGGESTIONS} suggestions are waiting already; wait until some are accepted or dismissed"
        ));
    }
    let fact = SuggestionMade {
        suggestion: Suggestion {
            id: id.clone(),
            text: made.text,
            why: made.why,
            accept: made.accept,
        },
        by: Some(stream),
    };
    mozaic_reactor::emit(PACKAGE, &fact, Some(&id))?;
    mozaic_reactor::spawn(drawing::draw_soon(ts));
    Ok(id)
}

impl Reactor for Keeper {
    fn set_day(&mut self, event: Event<SetDay>) -> Result<Answer<SetDayReply>, String> {
        Ok(later(answered_set(event)))
    }

    fn suggest(&mut self, event: Event<Suggest>) -> Result<Answer<SuggestReply>, String> {
        Ok(Answer::Now(match suggested(event) {
            Ok(value) => SuggestReply::Ok { value },
            Err(value) => SuggestReply::Err { value },
        }))
    }

    fn day(&mut self, event: Event<Day>) -> Result<Answer<DayReply>, String> {
        let reply = match day_asked(&event.payload.date) {
            Ok(days) => {
                let events = mozaic_reactor::query(
                    PACKAGE,
                    &EventsOf {
                        date: date_text(days),
                        source: None,
                    },
                )?;
                DayReply::Ok { value: events }
            }
            Err(value) => DayReply::Err { value },
        };
        Ok(Answer::Now(reply))
    }

    fn accept(&mut self, event: Event<Accept>) -> Result<Answer<AcceptReply>, String> {
        Ok(later(answered_accept(event)))
    }

    fn dismiss(&mut self, event: Event<Dismiss>) -> Result<Answer<DismissReply>, String> {
        let Event {
            id, ts, payload, ..
        } = event;
        let found = mozaic_reactor::query(
            PACKAGE,
            &FindSuggestion {
                id: payload.id.clone(),
            },
        )?;
        if found.is_some_and(|found| found.state == SuggestionState::Open) {
            mozaic_reactor::emit(PACKAGE, &SuggestionDismissed { id: payload.id }, Some(&id))?;
            mozaic_reactor::spawn(drawing::draw_soon(ts));
        }
        Ok(Answer::Now(DismissReply::Ok { value: () }))
    }
}
