//! `hc routines …`: bots' routines (bots.md §6), and starting the core at login for them.

use super::*;
use crate::routines::*;

/// What `hc routines --help` says after the options: the file and where runs go.
pub(super) const AFTER_HELP: &str = "\
A routine is bots/<bot>/routines/<name>.md beside bot.md, read fresh each minute:
  ---
  every: weekly mon 10:00   (hourly, daily HH:MM, weekdays HH:MM, or 5 cron fields; local time)
  once: 2026-12-12T10:00    (instead of every; ISO 8601)
  on: forgotten             (also run when an answer in the bot's conversations is forgotten)
  check: <shell line>       (run first in the bot's folder; not exit 0 skips the run)
  missed: once              (once: run the latest missed run up to 6 h late; skip)
  fresh: yes                (yes: a new agent each run; no: continue the last)
  notify: attention         (attention: the owner hears only reply --attention; always; never)
  enabled: yes
  ---
  The message each run sends.

Each run is mail from the owner into the routine's own conversation (kind routine),
never direct; the bot answers it with hc mail reply <id>. That conversation is its
history: runs with their answers, skips as notices (hc mail ls --conversation bot:<bot>#<thread>).
In hc routines --json, last.skipped says why a run was skipped (missed, check, paused)
and last.failed why it could not start (its notice stays unread for the owner).
login on|off|status (macOS): a LaunchAgent starts the core at login, so routines
run with the app closed (--dry-run shows it, changing nothing).";

#[derive(Subcommand)]
pub(super) enum RoutinesCmd {
    /// Run a routine now, whatever its schedule: hc routines run cto/weekly-audit.
    Run(RoutineRunParams),
    /// Start the core when you log in, so routines run with Quoterm closed (macOS): on, off or status.
    Login {
        #[arg(value_enum)]
        action: Login,
        /// Show the LaunchAgent and the launchctl commands; change nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Login {
    On,
    Off,
    Status,
}

/// One routine as a line: name, schedule, next run, last run.
fn line(r: &Value) -> String {
    let offset = crate::platform::utc_offset_secs;
    let at = |v: &Value| v.as_u64().map_or("-".into(), |ms| schedule::local_text(ms, &offset));
    let name = format!("{}/{}", r["bot"].as_str().unwrap_or("?"), r["name"].as_str().unwrap_or("?"));
    if let Some(e) = r["error"].as_str() {
        return format!("{name:<28} (broken: {e})");
    }
    let when = match (r["every"].as_str(), r["on"].as_str()) {
        (Some(every), _) => every.to_string(),
        (None, Some(on)) if r["once_ms"].is_null() => format!("on {on}"),
        _ => format!("once {}", at(&r["once_ms"])),
    };
    let off = if r["enabled"] == false { " (off)" } else { "" };
    let last = &r["last"];
    let last = match (last["message"].as_str(), last["skipped"].as_str(), last["failed"].as_str()) {
        (None, _, _) => "never ran".to_string(),
        (Some(m), Some(why), _) => format!("last {} skipped ({why}) {m}", at(&last["at_ms"])),
        (Some(m), None, Some(why)) => format!("last {} failed ({why}) {m}", at(&last["at_ms"])),
        (Some(m), None, None) => format!("last {} {m} {}", at(&last["at_ms"]), last["state"].as_str().unwrap_or("?")),
    };
    format!("{name:<28} {when}{off}  next {}  {last}", at(&r["next_ms"]))
}

pub(super) fn routines(
    params: RoutinesListParams,
    action: Option<RoutinesCmd>,
    call: impl Fn(&str, Value) -> Result<Value, RpcError>,
) -> Result<Out, RpcError> {
    Ok(match action {
        None => {
            let r = call("routines.list", to(&params))?;
            let lines: Vec<String> = r["routines"].as_array().into_iter().flatten().map(line).collect();
            let human = if lines.is_empty() { "no routines".into() } else { lines.join("\n") };
            Out { human, json: r }
        }
        Some(RoutinesCmd::Run(p)) => {
            let r = call("routines.run", to(&p))?;
            let s = |k: &str| r[k].as_str().unwrap_or("?").to_string();
            Out { human: format!("sent {} to {} in {}", s("message"), s("routine"), s("thread")), json: r }
        }
        Some(RoutinesCmd::Login { action, dry_run }) => {
            let set = match action {
                Login::On => Some(true),
                Login::Off => Some(false),
                Login::Status => None,
            };
            // Local: whether a core runs does not matter.
            let r = crate::platform::login_agent(&Paths::from_env()?, set, dry_run)?;
            let human = if dry_run {
                let commands: Vec<&str> =
                    r["commands"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                format!(
                    "dry run, nothing changed; would run:\n  {}\n{}",
                    commands.join("\n  "),
                    r["contents"].as_str().unwrap_or("")
                )
            } else {
                let state = match (r["installed"] == true, r["loaded"] == true) {
                    (true, true) => "on",
                    (true, false) => "on (from the next login)",
                    _ => "off",
                };
                format!("start the core at login: {state} ({})", r["plist"].as_str().unwrap_or("?"))
            };
            Out { human, json: r }
        }
    })
}
