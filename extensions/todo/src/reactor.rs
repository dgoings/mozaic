use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event, Fact};

use crate::limits::{MOST_OPEN, MOST_RANKED, MOST_TICKED};
use crate::mozaic_todo::{
    Add, AddReply, AskAgent, AskAgentReply, Change, ChangeReply, CheckedRanking, Complete,
    CompleteReply, Digest, DigestReply, DigestSet, Find, Found, PACKAGE, Rank, RankReply, Ranked,
    Reactor, Remove, RemoveReply, Reopen, ReopenReply, SameAs, Settings, Standing, State, Tick,
    TickReply, Todo, TodoAdded, TodoChanged, TodoDone, TodoFrom, TodoRemoved, TodoReopened, Todos,
    TodosRanked,
};
use crate::ticks::{self, Tick as Ticked};
use crate::{asking, clean, day};

const ASKING_WITHIN: Duration = Duration::from_secs(60);
const ASKING_LIMIT_MS: u32 = 50_000;
const MOST_ID: usize = 64;

#[derive(Default)]
pub struct Keeper {
    asking: Rc<Cell<bool>>,
}

impl Restarted for Keeper {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        self.asking.set(false);
        day::start();
        Ok(())
    }
}

fn found(id: &str) -> Result<Option<Found>, String> {
    mozaic_reactor::query(PACKAGE, &Find { id: id.to_owned() })
}

fn unknown(id: &str) -> String {
    format!("no todo has the id {id}; read the todos to see theirs")
}

fn emit<F: Fact>(fact: &F, caused_by: &str) -> Result<(), String> {
    mozaic_reactor::emit(PACKAGE, fact, Some(caused_by))
}

struct Asking(Rc<Cell<bool>>);

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

fn agent_folder() -> Result<String, String> {
    let settings = mozaic_reactor::settings_or(Settings::defaults);
    let folder = settings.agent_folder.trim().to_owned();
    if !folder.is_empty() {
        return Ok(folder);
    }
    std::env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .ok_or_else(|| "Set the agent folder in Todo's settings".to_owned())
}

async fn asked(id: String, folder: String, held: Asking) {
    let asking = asking::ask(&folder);
    let limit = mozaic_reactor::sleep(ASKING_LIMIT_MS);
    pin_mut!(asking, limit);
    let answer = match future::select(asking, limit).await {
        Either::Left((Ok(value), _)) => AskAgentReply::Ok { value },
        Either::Left((Err(value), _)) => AskAgentReply::Err { value },
        Either::Right(_) => AskAgentReply::Err {
            value: "Asking the agent took too long".to_owned(),
        },
    };
    drop(held);
    if let Err(reason) = mozaic_reactor::reply::<AskAgent>(&id, &answer) {
        eprintln!("couldn't answer {id}: {reason}");
    }
}

fn planned(text: &str, due: Option<String>) -> Result<(String, Option<String>), String> {
    Ok((clean::text(text)?, clean::due(due)?))
}

impl Reactor for Keeper {
    fn add(&mut self, event: Event<Add>) -> Result<Answer<AddReply>, String> {
        let Event { id, payload, .. } = event;
        let (text, due) = match planned(&payload.text, payload.due) {
            Ok(planned) => planned,
            Err(value) => return Ok(Answer::Now(AddReply::Err { value })),
        };
        if let Some(value) = mozaic_reactor::query(PACKAGE, &SameAs { text: text.clone() })? {
            return Ok(Answer::Now(AddReply::Ok { value }));
        }
        if mozaic_reactor::query(PACKAGE, &Standing {})?.open as usize >= MOST_OPEN {
            let value = format!("{MOST_OPEN} todos are open already; finish or remove some first");
            return Ok(Answer::Now(AddReply::Err { value }));
        }
        let todo = Todo {
            id: id.clone(),
            text,
            due,
            from: payload.from.unwrap_or(TodoFrom::Agent),
        };
        emit(&TodoAdded { todo }, &id)?;
        Ok(Answer::Now(AddReply::Ok { value: id }))
    }

    fn complete(&mut self, event: Event<Complete>) -> Result<Answer<CompleteReply>, String> {
        let Event { id, payload, .. } = event;
        let reply = match found(&payload.id)? {
            Some(Found {
                state: State::Open, ..
            }) => {
                emit(&TodoDone { id: payload.id }, &id)?;
                CompleteReply::Ok { value: () }
            }
            Some(Found {
                state: State::Done, ..
            }) => CompleteReply::Ok { value: () },
            Some(_) => CompleteReply::Err {
                value: "that todo was removed; reopen it first".to_owned(),
            },
            None => CompleteReply::Err {
                value: unknown(&payload.id),
            },
        };
        Ok(Answer::Now(reply))
    }

    fn reopen(&mut self, event: Event<Reopen>) -> Result<Answer<ReopenReply>, String> {
        let Event { id, payload, .. } = event;
        let reply = match found(&payload.id)? {
            Some(Found {
                state: State::Open, ..
            }) => ReopenReply::Ok { value: () },
            Some(_) => {
                emit(&TodoReopened { id: payload.id }, &id)?;
                ReopenReply::Ok { value: () }
            }
            None => ReopenReply::Err {
                value: format!(
                    "{}; a todo done or removed long ago has to be added again",
                    unknown(&payload.id)
                ),
            },
        };
        Ok(Answer::Now(reply))
    }

    fn change(&mut self, event: Event<Change>) -> Result<Answer<ChangeReply>, String> {
        let Event { id, payload, .. } = event;
        let (text, due) = match planned(&payload.text, payload.due) {
            Ok(planned) => planned,
            Err(value) => return Ok(Answer::Now(ChangeReply::Err { value })),
        };
        let reply = match found(&payload.id)? {
            Some(held) if held.state != State::Removed => {
                if held.text != text || held.due != due {
                    let changed = TodoChanged {
                        id: payload.id,
                        text,
                        due,
                    };
                    emit(&changed, &id)?;
                }
                ChangeReply::Ok { value: () }
            }
            Some(_) => ChangeReply::Err {
                value: "that todo was removed; reopen it first".to_owned(),
            },
            None => ChangeReply::Err {
                value: unknown(&payload.id),
            },
        };
        Ok(Answer::Now(reply))
    }

    fn remove(&mut self, event: Event<Remove>) -> Result<Answer<RemoveReply>, String> {
        let Event { id, payload, .. } = event;
        let reply = match found(&payload.id)? {
            Some(Found {
                state: State::Removed,
                ..
            }) => RemoveReply::Ok { value: () },
            Some(_) => {
                emit(&TodoRemoved { id: payload.id }, &id)?;
                RemoveReply::Ok { value: () }
            }
            None => RemoveReply::Err {
                value: unknown(&payload.id),
            },
        };
        Ok(Answer::Now(reply))
    }

    fn rank(&mut self, event: Event<Rank>) -> Result<Answer<RankReply>, String> {
        let Event { id, payload, .. } = event;
        if payload.order.len() > MOST_RANKED {
            let value = format!("rank at most {MOST_RANKED} todos at once");
            return Ok(Answer::Now(RankReply::Err { value }));
        }
        let order: Vec<Ranked> = payload
            .order
            .into_iter()
            .filter(|ranked| ranked.id.len() <= MOST_ID)
            .map(|ranked| Ranked {
                id: ranked.id,
                why: clean::why(&ranked.why),
            })
            .collect();
        let checked = mozaic_reactor::query(PACKAGE, &CheckedRanking { order })?;
        if checked.order.is_empty() {
            let value = "none of those ids is an open todo; read the todos for theirs".to_owned();
            return Ok(Answer::Now(RankReply::Err { value }));
        }
        let count = u32::try_from(checked.order.len()).unwrap_or(u32::MAX);
        if checked.changed {
            emit(
                &TodosRanked {
                    order: checked.order,
                },
                &id,
            )?;
        }
        Ok(Answer::Now(RankReply::Ok { value: count }))
    }

    fn digest(&mut self, event: Event<Digest>) -> Result<Answer<DigestReply>, String> {
        let Event { id, payload, .. } = event;
        let text = match clean::digest(&payload.text) {
            Ok(text) => text,
            Err(value) => return Ok(Answer::Now(DigestReply::Err { value })),
        };
        let now = mozaic_reactor::query(PACKAGE, &Standing {})?.digest;
        if now.as_deref() != Some(text.as_str()) {
            emit(&DigestSet { text }, &id)?;
        }
        Ok(Answer::Now(DigestReply::Ok { value: () }))
    }

    fn tick(&mut self, event: Event<Tick>) -> Result<Answer<TickReply>, String> {
        let Event { id, payload, .. } = event;
        let values: Vec<String> = payload
            .values
            .into_iter()
            .filter(|value| value.len() <= MOST_ID)
            .take(MOST_TICKED)
            .collect();
        let shown_done: Vec<String> = if payload.done {
            mozaic_reactor::query(PACKAGE, &Todos {})?
                .done
                .into_iter()
                .map(|todo| todo.id)
                .collect()
        } else {
            Vec::new()
        };
        let state_of = |todo: &str| found(todo).ok().flatten().map(|held| held.state);
        for tick in ticks::ticks(payload.done, &values, state_of, &shown_done) {
            match tick {
                Ticked::Done(todo) => emit(&TodoDone { id: todo }, &id)?,
                Ticked::Reopen(todo) => emit(&TodoReopened { id: todo }, &id)?,
            }
        }
        Ok(Answer::Now(TickReply::Ok { value: () }))
    }

    fn ask_agent(&mut self, event: Event<AskAgent>) -> Result<Answer<AskAgentReply>, String> {
        let Event { id, .. } = event;
        if self.asking.replace(true) {
            let value = "Already asking the agent".to_owned();
            return Ok(Answer::Now(AskAgentReply::Err { value }));
        }
        let held = Asking(Rc::clone(&self.asking));
        match agent_folder() {
            Ok(folder) => mozaic_reactor::spawn(asked(id, folder, held)),
            Err(value) => return Ok(Answer::Now(AskAgentReply::Err { value })),
        }
        Ok(Answer::Later(ASKING_WITHIN))
    }
}
