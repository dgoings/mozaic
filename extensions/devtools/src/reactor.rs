use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mozaic_reactor::{Command, Process, Restarted};
use mozaic_wit_json::{Answer, Event, U64};

use crate::customizing::{self, Making, Tools, Watching};
use crate::feedback;
use crate::reports::{Report, parse};
use mozaic_ui::Printed;

use crate::mozaic_devtools::{
    AddExtension, AddExtensionReply, Build, BuildFinished, BuildReply, BuildStarted, Building,
    ChangeCopy, ChangeCopyReply, ChangeCore, ChangeCoreReply, ChangeWithClaude,
    ChangeWithClaudeReply, Customize, CustomizeReply, Deploy, DeployAsked, DeployForcing,
    DeployLandedSeen, DeployNow, DeployNowReply, DeployReply, FeedbackAbout, FeedbackAboutReply,
    Fix, FixReply, MakeExtension, MakeExtensionReply, Merge, MergeReply, NewExtension,
    NewExtensionReply, OfferUpstream, OfferUpstreamReply, OpenFeedback, OpenFeedbackReply,
    PreviewExtension, PreviewExtensionReply, PreviewFeedback, PreviewFeedbackReply, Reactor, Reset,
    ResetReply, RunTests, RunTestsReply, SendFeedback, SendFeedbackReply, Settings, StartFeedback,
    StartFeedbackReply, Yours,
};

const STREAM: &str = crate::mozaic_devtools::PACKAGE;
const UNSET: &str = "Set `checkout` under [extensions.\"mozaic:devtools\"] in settings.toml to your Mozaic checkout";
const NO_TOOLS: &str =
    "The extension builder can't find the mozaic command or your settings folder";
const SLOW_WITHIN: Duration = Duration::from_secs(300);
const UPDATED_FOR_MS: u32 = 60_000;
const ASKED: u8 = 0;
const NOT_ASKED: u8 = 1;

#[derive(Default)]
pub struct Builder {
    running: Rc<Cell<bool>>,
    watching: Watching,
}

fn quoted(path: &str) -> String {
    let escaped = |text: &str| -> String {
        text.chars()
            .flat_map(|c| {
                let special = matches!(c, '\\' | '"' | '$' | '`');
                special.then_some('\\').into_iter().chain([c])
            })
            .collect()
    };
    match path.strip_prefix("~/") {
        Some(rest) => format!("\"$HOME/{}\"", escaped(rest)),
        None => format!("\"{}\"", escaped(path)),
    }
}

async fn finish(command: Command, stream: String, running: Rc<Cell<bool>>, started: Instant) {
    let output = Process::run(&command).await;
    let last = output.tail(1);
    let succeeded = output.succeeded();
    let finished = BuildFinished {
        succeeded,
        summary: if succeeded {
            last
        } else {
            format!("Failed: {last}")
        },
        ms: U64(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
    };
    if let Err(reason) = mozaic_reactor::emit(&stream, &finished, None) {
        eprintln!("couldn't record the finished build: {reason}");
    }
    running.set(false);
    crate::progress::checkout().await;
}

async fn updated_for_a_minute(commits: Vec<String>) {
    mozaic_reactor::sleep(UPDATED_FOR_MS).await;
    if let Err(reason) = mozaic_reactor::emit(STREAM, &DeployLandedSeen { commits }, None) {
        eprintln!("couldn't record that the update is no longer new: {reason}");
    }
}

fn answered(code: u8) -> Printed {
    Printed {
        text: String::new(),
        code,
    }
}

fn take_deploy_now(caused_by: &str) -> Result<Printed, String> {
    if !mozaic_reactor::query(STREAM, &DeployAsked {})? {
        return Ok(answered(NOT_ASKED));
    }
    mozaic_reactor::emit(STREAM, &DeployForcing { asked: false }, Some(caused_by))?;
    Ok(answered(ASKED))
}

fn record_report(report: Report, caused_by: &str) -> Result<Printed, String> {
    match report {
        Report::Held(held) => mozaic_reactor::emit(STREAM, &held, Some(caused_by))?,
        Report::Landed(landed) => {
            let commits = landed
                .merged
                .iter()
                .map(|merged| merged.commit.clone())
                .collect();
            let landed_something = !landed.landed.is_empty();
            mozaic_reactor::emit(STREAM, &landed, Some(caused_by))?;
            if landed_something {
                mozaic_reactor::spawn(updated_for_a_minute(commits));
            }
        }
        Report::Failed(failed) => mozaic_reactor::emit(STREAM, &failed, Some(caused_by))?,
        Report::Dropped(dropped) => mozaic_reactor::emit(STREAM, &dropped, Some(caused_by))?,
        Report::Asked => return take_deploy_now(caused_by),
    }
    Ok(answered(0))
}

impl Reactor for Builder {
    fn deploy_now(&mut self, event: Event<DeployNow>) -> Result<Answer<DeployNowReply>, String> {
        let asked = DeployForcing { asked: true };
        mozaic_reactor::emit(STREAM, &asked, Some(&event.id))?;
        Ok(Answer::Now(DeployNowReply::Ok { value: () }))
    }

    fn deploy(&mut self, event: Event<Deploy>) -> Result<Answer<DeployReply>, String> {
        let reply = parse(&event.payload.args).and_then(|report| record_report(report, &event.id));
        Ok(Answer::Now(reply.into()))
    }

    fn build(&mut self, event: Event<Build>) -> Result<Answer<BuildReply>, String> {
        let Event { id, stream, .. } = event;
        let settings: Settings = mozaic_reactor::settings()?;
        if settings.checkout.trim().is_empty() {
            let value = UNSET.to_owned();
            return Ok(Answer::Now(BuildReply::Err { value }));
        }
        if self.running.get() {
            let value = "A build is already running".to_owned();
            return Ok(Answer::Now(BuildReply::Err { value }));
        }
        self.running.set(true);
        let started = BuildStarted {
            command: settings.build.clone(),
        };
        mozaic_reactor::emit(&stream, &started, Some(&id))?;
        mozaic_reactor::spawn(crate::progress::checkout());
        let script = format!(
            "cd {} && {} 2>&1",
            quoted(settings.checkout.trim()),
            settings.build
        );
        mozaic_reactor::spawn(finish(
            Command::new("/bin/sh", &["-c", &script], "/"),
            stream,
            Rc::clone(&self.running),
            Instant::now(),
        ));
        Ok(Answer::Now(BuildReply::Ok { value: () }))
    }

    fn customize(&mut self, event: Event<Customize>) -> Result<Answer<CustomizeReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(CustomizeReply::Err { value })),
        };
        let watching = self.watching.clone();
        mozaic_reactor::spawn(customizing::make::<Customize>(
            tools,
            payload.name,
            id,
            watching,
            Making::Copy,
        ));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn new_extension(
        &mut self,
        event: Event<NewExtension>,
    ) -> Result<Answer<NewExtensionReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(NewExtensionReply::Err { value })),
        };
        let watching = self.watching.clone();
        mozaic_reactor::spawn(customizing::make::<NewExtension>(
            tools,
            payload.name,
            id,
            watching,
            Making::New { template: None },
        ));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn make_extension(
        &mut self,
        event: Event<MakeExtension>,
    ) -> Result<Answer<MakeExtensionReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(MakeExtensionReply::Err { value })),
        };
        let watching = self.watching.clone();
        mozaic_reactor::spawn(customizing::make::<MakeExtension>(
            tools,
            payload.name,
            id,
            watching,
            Making::New {
                template: Some(payload.template),
            },
        ));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn preview_extension(
        &mut self,
        event: Event<PreviewExtension>,
    ) -> Result<Answer<PreviewExtensionReply>, String> {
        let Event { id, payload, .. } = event;
        let Some(tools) = Tools::from_env() else {
            let value = NO_TOOLS.to_owned();
            return Ok(Answer::Now(PreviewExtensionReply::Err { value }));
        };
        mozaic_reactor::spawn(crate::sharing::preview(tools, payload.url, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn add_extension(
        &mut self,
        event: Event<AddExtension>,
    ) -> Result<Answer<AddExtensionReply>, String> {
        let Event { id, payload, .. } = event;
        let Some(tools) = Tools::from_env() else {
            let value = NO_TOOLS.to_owned();
            return Ok(Answer::Now(AddExtensionReply::Err { value }));
        };
        mozaic_reactor::spawn(crate::sharing::add(tools, payload.url, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn run_tests(&mut self, event: Event<RunTests>) -> Result<Answer<RunTestsReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(RunTestsReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::test(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn offer_upstream(
        &mut self,
        event: Event<OfferUpstream>,
    ) -> Result<Answer<OfferUpstreamReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(OfferUpstreamReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::offer(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn reset(&mut self, event: Event<Reset>) -> Result<Answer<ResetReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(ResetReply::Err { value })),
        };
        let watching = self.watching.clone();
        mozaic_reactor::spawn(customizing::reset(tools, payload.name, id, watching));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn merge(&mut self, event: Event<Merge>) -> Result<Answer<MergeReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(MergeReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::merge(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn change_copy(&mut self, event: Event<ChangeCopy>) -> Result<Answer<ChangeCopyReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(ChangeCopyReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::change(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn change_core(&mut self, event: Event<ChangeCore>) -> Result<Answer<ChangeCoreReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(ChangeCoreReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::change_core(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn fix(&mut self, event: Event<Fix>) -> Result<Answer<FixReply>, String> {
        let Event { id, payload, .. } = event;
        let tools = match tools_for(&payload.name) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(FixReply::Err { value })),
        };
        mozaic_reactor::spawn(customizing::fix(tools, payload.name, id));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn open_feedback(
        &mut self,
        event: Event<OpenFeedback>,
    ) -> Result<Answer<OpenFeedbackReply>, String> {
        Ok(Answer::Now(
            feedback::open(event.payload.here.as_ref()).into(),
        ))
    }

    fn start_feedback(
        &mut self,
        event: Event<StartFeedback>,
    ) -> Result<Answer<StartFeedbackReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let started = feedback::start(
            &stream,
            &id,
            payload.about,
            payload.here.as_ref(),
            payload.context,
        );
        Ok(Answer::Now(started.into()))
    }

    fn feedback_about(
        &mut self,
        event: Event<FeedbackAbout>,
    ) -> Result<Answer<FeedbackAboutReply>, String> {
        let Event { id, payload, .. } = event;
        mozaic_reactor::spawn(feedback::about(id, payload));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn send_feedback(
        &mut self,
        event: Event<SendFeedback>,
    ) -> Result<Answer<SendFeedbackReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let tools = match Tools::from_env() {
            Some(tools) => tools,
            None => {
                let value = NO_TOOLS.to_owned();
                return Ok(Answer::Now(SendFeedbackReply::Err { value }));
            }
        };
        mozaic_reactor::spawn(feedback::send(tools, stream, id, payload));
        Ok(Answer::Later(SLOW_WITHIN))
    }

    fn preview_feedback(
        &mut self,
        event: Event<PreviewFeedback>,
    ) -> Result<Answer<PreviewFeedbackReply>, String> {
        let Event { id, payload, .. } = event;
        match Tools::from_env() {
            Some(tools) => {
                mozaic_reactor::spawn(feedback::preview(tools, id, payload));
                Ok(Answer::Later(SLOW_WITHIN))
            }
            None => {
                let value = NO_TOOLS.to_owned();
                Ok(Answer::Now(PreviewFeedbackReply::Err { value }))
            }
        }
    }

    fn change_with_claude(
        &mut self,
        event: Event<ChangeWithClaude>,
    ) -> Result<Answer<ChangeWithClaudeReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let tools = match tools_for(&payload.about) {
            Ok(tools) => tools,
            Err(value) => return Ok(Answer::Now(ChangeWithClaudeReply::Err { value })),
        };
        let watching = self.watching.clone();
        mozaic_reactor::spawn(feedback::change(tools, stream, id, watching, payload));
        Ok(Answer::Later(SLOW_WITHIN))
    }
}

fn tools_for(name: &str) -> Result<Tools, String> {
    let tools = Tools::from_env().ok_or_else(|| NO_TOOLS.to_owned())?;
    if customizing::named(name) {
        Ok(tools)
    } else {
        Err(format!(
            "“{name}” can't name an extension: use lowercase letters, digits, and dashes, starting with a letter, like pr-watch"
        ))
    }
}

impl Restarted for Builder {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        if let Some(tools) = Tools::from_env() {
            for yours in mozaic_reactor::query(STREAM, &Yours {})? {
                self.watching.start(&tools, &yours.folder);
            }
            mozaic_reactor::spawn(crate::progress::follow_core_changes(tools.sdk().to_owned()));
            mozaic_reactor::spawn(customizing::follow_offers(tools, self.watching.clone()));
            mozaic_reactor::spawn(crate::suggesting::follow_kept());
            mozaic_reactor::spawn(crate::progress::all());
            mozaic_reactor::spawn(crate::progress::checkout());
        }
        if !mozaic_reactor::query(STREAM, &Building {})? {
            return Ok(());
        }
        let stopped = BuildFinished {
            succeeded: false,
            summary: "Stopped when the extension builder restarted".to_owned(),
            ms: U64(0),
        };
        mozaic_reactor::emit(STREAM, &stopped, None)
    }
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn a_checkout_is_quoted_for_the_shell_with_home_spelled_out() {
        assert_eq!(quoted("~/source/mozaic"), "\"$HOME/source/mozaic\"");
        assert_eq!(
            quoted("/tmp/my \"odd\" $dir"),
            "\"/tmp/my \\\"odd\\\" \\$dir\""
        );
    }
}
