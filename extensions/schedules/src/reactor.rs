use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event};

use crate::limits::MOST_SCHEDULES;
use crate::mozaic_schedules::{
    CatchUp, PACKAGE, Reactor, Remove, RemoveReply, Schedule, ScheduleRemoved, ScheduleSet,
    Schedules, Set, SetReply,
};
use crate::{clean, tick};

#[derive(Default)]
pub struct Keeper;

impl Restarted for Keeper {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        mozaic_reactor::spawn(tick::run());
        Ok(())
    }
}

fn same_but_id(held: &Schedule, wanted: &Schedule) -> bool {
    held.name == wanted.name && held.rule == wanted.rule && held.catch_up == wanted.catch_up
}

fn setting(event: Event<Set>) -> Result<String, String> {
    let Event { id, payload, .. } = event;
    let given = clean::id(payload.id)?;
    let given_none = given.is_none();
    let schedule = Schedule {
        id: given.unwrap_or_else(|| id.clone()),
        name: clean::name(&payload.name)?,
        rule: clean::rule(payload.rule)?,
        catch_up: payload.catch_up.unwrap_or(CatchUp::Once),
    };
    let held = mozaic_reactor::query(PACKAGE, &Schedules {})?;
    if given_none
        && let Some(same) = held
            .iter()
            .find(|held| same_but_id(&held.schedule, &schedule))
    {
        return Ok(same.schedule.id.clone());
    }
    match held.iter().find(|held| held.schedule.id == schedule.id) {
        Some(held) if held.schedule == schedule => return Ok(schedule.id),
        Some(_) => {}
        None if held.len() >= MOST_SCHEDULES => {
            return Err(format!(
                "{MOST_SCHEDULES} schedules are set already; remove one first"
            ));
        }
        None => {}
    }
    let kept = schedule.id.clone();
    mozaic_reactor::emit(PACKAGE, &ScheduleSet { schedule }, Some(&id))?;
    mozaic_reactor::spawn(tick::run());
    Ok(kept)
}

impl Reactor for Keeper {
    fn set(&mut self, event: Event<Set>) -> Result<Answer<SetReply>, String> {
        Ok(Answer::Now(match setting(event) {
            Ok(value) => SetReply::Ok { value },
            Err(value) => SetReply::Err { value },
        }))
    }

    fn remove(&mut self, event: Event<Remove>) -> Result<Answer<RemoveReply>, String> {
        let Event { id, payload, .. } = event;
        let held = mozaic_reactor::query(PACKAGE, &Schedules {})?;
        if !held.iter().any(|held| held.schedule.id == payload.id) {
            return Ok(Answer::Now(RemoveReply::Err {
                value: format!(
                    "no schedule has the id {}; read the schedules to see theirs",
                    payload.id
                ),
            }));
        }
        mozaic_reactor::emit(PACKAGE, &ScheduleRemoved { id: payload.id }, Some(&id))?;
        mozaic_reactor::spawn(tick::run());
        Ok(Answer::Now(RemoveReply::Ok { value: () }))
    }
}
