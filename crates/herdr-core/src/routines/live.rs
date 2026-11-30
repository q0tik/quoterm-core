//! Routines' IO: each minute, read the bots' routine files fresh, ask `plan`
//! what is due, and run it as mail from the owner into the routine's own
//! conversation, or note in it why it did not run.
use super::{FAILED, RoutineFile, RoutineRun, Step};
use crate::api::{ExecParams, ExecResult};
use crate::mail::live::{ThreadRoute, open_thread, send_as_owner};
use crate::mail::{OWNER, Stage};
use crate::rpc::RpcError;
use crate::runtime::{Core, now_ms};
use serde_json::json;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

/// Runs for as long as the core does: a pass at the start of every minute.
pub async fn run(core: Arc<Core>) {
    loop {
        pass(&core).await;
        let into_minute = now_ms() % 60_000;
        tokio::time::sleep(Duration::from_millis(60_000 - into_minute + 500)).await;
    }
}

pub async fn pass(core: &Arc<Core>) {
    let offset = crate::platform::utc_offset_secs;
    let routines: Vec<RoutineFile> =
        super::read_all(&core.paths, None, &offset).into_iter().filter_map(Result::ok).collect();
    let paused = |bot: &str| super::paused(&core.paths, bot);
    let now = now_ms();
    let steps = core.mail.read(|book| super::plan(&routines, &paused, book, now, &offset));
    for step in steps {
        match step {
            Step::Run { routine, thread, text: run } => {
                let r = &routines[routine];
                if let Some(why) = check(core, r).await {
                    let text = format!("{} (check): `{}` {why}", super::SKIPPED, r.check.as_deref().unwrap_or(""));
                    note(core, r, thread, "check", &text, true);
                    continue;
                }
                if let Err(e) = start(core, r, thread.clone(), &run) {
                    let text = format!("{FAILED}: {}; {}", e.message, e.hint);
                    note(core, r, thread, "failed", &text, false);
                }
            }
            Step::Skip { routine, thread, why, text } => note(core, &routines[routine], thread, why, &text, true),
        }
    }
}

/// The routine's `check`, run like `machine.exec` in its bot's folder: why it
/// says not to run (its exit code, a signal, its time ran out), if it does.
async fn check(core: &Arc<Core>, r: &RoutineFile) -> Option<String> {
    let p = ExecParams {
        argv: Vec::new(),
        line: Some(r.check.clone()?),
        on: None,
        cwd: Some(crate::bots::dir(&core.paths).join(&r.bot).display().to_string()),
        env: Vec::new(),
        timeout: None,
        input: None,
        stdin: false,
    };
    match crate::exec::run(core, p, false).await {
        Ok(ExecResult { code: Some(0), timed_out: false, .. }) => None,
        Ok(ExecResult { timed_out: true, .. }) => Some("ran out of time".into()),
        Ok(ExecResult { code: Some(code), .. }) => Some(format!("exited {code}")),
        Ok(ExecResult { signal, .. }) => Some(format!("ended by signal {}", signal.unwrap_or(0))),
        Err(e) => Some(format!("did not run: {}", e.message)),
    }
}

/// Sends the routine's run (`text`): into `thread`, else a new conversation of its own.
/// `fresh: yes` asks for a new agent for it first.
pub fn start(core: &Arc<Core>, r: &RoutineFile, thread: Option<String>, text: &str) -> Result<RoutineRun, RpcError> {
    let thread = match thread {
        Some(t) => t,
        None => open(core, r)?,
    };
    let conversation = format!("bot:{}#{thread}", r.bot);
    if r.fresh {
        crate::bots::fresh(core, &conversation);
    }
    let message = send_as_owner(core, &conversation, &thread, text, r.notify)?;
    let routine = format!("{}/{}", r.bot, r.name);
    event(core, json!({"routine": routine, "thread": thread, "message": message.id, "skipped": null}));
    Ok(RoutineRun { routine, message: message.id, thread })
}

fn open(core: &Arc<Core>, r: &RoutineFile) -> Result<String, RpcError> {
    let route = ThreadRoute {
        bot: r.bot.clone(),
        kind: "routine".into(),
        item: None,
        routine: Some(r.name.clone()),
        from: None,
    };
    Ok(open_thread(core, route)?.id)
}

/// A notice to the owner in the routine's conversation: read at once for a
/// skip (nothing to do about it), unread for a failure.
fn note(core: &Arc<Core>, r: &RoutineFile, thread: Option<String>, why: &str, text: &str, read: bool) {
    let written = thread.map_or_else(|| open(core, r), Ok).and_then(|thread| {
        core.mail.change(core, |book| {
            let now = now_ms();
            let (mut message, mut change) = book.notice(OWNER, &thread, text, now)?;
            if read {
                (message.state, message.read_ms) = (Stage::Read, Some(now));
                for m in change.messages.iter_mut().filter(|m| m.id == message.id) {
                    *m = message.clone();
                }
            }
            Ok((message, change))
        })
    });
    match written {
        Ok(m) => {
            let skipped = (why != "failed").then_some(why);
            let routine = format!("{}/{}", r.bot, r.name);
            event(core, json!({"routine": routine, "thread": m.thread, "message": m.id, "skipped": skipped}));
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "core: routine {}/{}: {text}; {}", r.bot, r.name, e.message);
        }
    }
}

fn event(core: &Core, data: serde_json::Value) {
    let mut st = core.lock();
    core.routine_event(&mut st, data);
}
