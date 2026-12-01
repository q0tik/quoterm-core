#![cfg(unix)]
//! Bots' routines end to end: listed from the bots' folders by a real core,
//! and the login agent shown without installing anything.
mod common;

use common::*;

fn routine(s: &Session, bot: &str, name: &str, text: &str) {
    let dir = s.root.join("config/quoterm-core/bots").join(bot).join("routines");
    std::fs::create_dir_all(&dir).unwrap();
    let bot_md = format!("---\nname: {bot}\ncommand: sh\n---\nYou are {bot}.\n");
    std::fs::write(dir.parent().unwrap().join("bot.md"), bot_md).unwrap();
    std::fs::write(dir.join(format!("{name}.md")), text).unwrap();
}

#[test]
fn the_help_says_runs_go_to_the_routines_own_conversation_answered_by_reply() {
    let s = Session::new();
    let help = String::from_utf8(s.hc(&["routines", "--help"]).stdout).unwrap();
    for rule in [
        "routines/<name>.md",
        "own conversation",
        "never direct",
        "qc mail reply <id>",
        "last.failed",
        "login on|off|status",
    ] {
        assert!(help.contains(rule), "`{rule}` missing in:\n{help}");
    }
}

#[test]
fn routines_are_listed_from_the_bots_folders() {
    let s = Session::new();
    routine(&s, "cto", "weekly-audit", "---\nevery: weekly mon 10:00\nnotify: never\n---\nПроведи аудит.\n");
    routine(&s, "cto", "broken", "---\nevery: sometimes\n---\nx\n");
    routine(&s, "qa", "ping", "---\nonce: 2030-01-01T09:00Z\nenabled: no\n---\nПроверь.\n");
    let all = s.json(&["routines"]);
    let names: Vec<String> = all["routines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{}/{}", r["bot"].as_str().unwrap(), r["name"].as_str().unwrap()))
        .collect();
    assert_eq!(names, ["cto/broken", "cto/weekly-audit", "qa/ping"]);
    let audit = &all["routines"][1];
    assert_eq!(audit["every"], "weekly mon 10:00");
    assert_eq!(
        (audit["missed"].as_str(), audit["fresh"].as_bool(), audit["notify"].as_str()),
        (Some("once"), Some(true), Some("never"))
    );
    assert!(audit["next_ms"].as_u64().unwrap() > 0 && audit["last"].is_null() && audit["thread"].is_null());
    assert!(all["routines"][0]["error"].as_str().unwrap().contains("sometimes"));
    let ping = &all["routines"][2];
    assert_eq!(
        (ping["once_ms"].as_u64(), ping["enabled"].as_bool(), ping["next_ms"].as_u64()),
        (Some(1_893_488_400_000), Some(false), None)
    );
    assert_eq!(s.json(&["routines", "--bot", "qa"])["routines"].as_array().unwrap().len(), 1);
    let (code, err) = s.err(&["--json", "routines", "--bot", "nobody"]);
    assert_eq!((code, err["error"]["kind"].as_str()), (3, Some("not_found")));
    let (_, err) = s.err(&["--json", "routines", "run", "cto/broken"]);
    assert_eq!(err["error"]["kind"], "invalid_routine");
    let (code, _) = s.err(&["--json", "routines", "run", "cto/nothing"]);
    assert_eq!(code, 3);
    s.hc(&["server", "stop"]);
}

#[cfg(target_os = "macos")]
#[test]
fn the_login_agent_dry_run_shows_it_and_changes_nothing() {
    let s = Session::new();
    let on = s.json(&["routines", "login", "on", "--dry-run"]);
    let plist = s.root.join("Library/LaunchAgents/tech.quot.core.test.login.plist");
    assert_eq!(on["plist"], plist.display().to_string());
    assert_eq!(
        (on["installed"].as_bool(), on["loaded"].as_bool(), on["dry_run"].as_bool()),
        (Some(false), Some(false), Some(true))
    );
    let contents = on["contents"].as_str().unwrap();
    for part in [
        "<key>RunAtLoad</key><true/>",
        "<string>connect</string></array>",
        "<key>QC_SESSION</key><string>test</string>",
        "<key>LimitLoadToSessionType</key><string>Aqua</string>",
    ] {
        assert!(contents.contains(part), "{part} missing in {contents}");
    }
    let commands: Vec<&str> = on["commands"].as_array().unwrap().iter().filter_map(|c| c.as_str()).collect();
    assert!(commands.iter().any(|c| c.starts_with("/bin/launchctl bootstrap gui/")), "{commands:?}");
    assert!(!s.root.join("Library").exists(), "a dry run wrote nothing");
    let status = s.json(&["routines", "login", "status"]);
    assert_eq!(status["installed"], false);
    // No core was needed for any of it.
    assert!(!s.connect_ok());
}

/// `2026-12-01T10:00:00Z` for a moment `ago` before now.
fn iso_ago(ago: std::time::Duration) -> String {
    let secs = (std::time::SystemTime::now() - ago).duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    // Days to a civil date (H. Hinnant).
    let z = secs.div_euclid(86_400) + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3600, t / 60 % 60, t % 60)
}

/// Written two hours ago: a routine never seen to run counts from then.
fn written_long_ago(s: &Session, bot: &str, name: &str) {
    let path = s.root.join("config/quoterm-core/bots").join(bot).join("routines").join(format!("{name}.md"));
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200)).unwrap();
}

#[test]
fn a_due_routine_runs_in_its_own_conversation_and_a_late_one_is_noted_there() {
    let s = Session::new();
    let half_hour_ago = iso_ago(std::time::Duration::from_secs(1800));
    routine(&s, "cto", "audit", &format!("---\nonce: {half_hour_ago}\nnotify: never\n---\nПроведи аудит.\n"));
    routine(&s, "cto", "late", &format!("---\nonce: {half_hour_ago}\nmissed: skip\n---\nПоздно.\n"));
    written_long_ago(&s, "cto", "audit");
    written_long_ago(&s, "cto", "late");
    // The core's first pass, at its start: `audit` is 30 min late (missed: once runs it), `late` is skipped.
    s.hc(&["server", "start"]);
    let mut routines = serde_json::Value::Null;
    wait_until("both routines handled", || {
        routines = s.json(&["routines"]);
        routines["routines"].as_array().unwrap().iter().all(|r| !r["last"].is_null())
    });
    let (audit, late) = (&routines["routines"][0], &routines["routines"][1]);
    assert_eq!((audit["name"].as_str(), late["name"].as_str()), (Some("audit"), Some("late")));

    // The run: mail from the owner to the routine's conversation, in a thread of kind routine.
    let thread = audit["thread"].as_str().unwrap();
    let id = audit["last"]["message"].as_str().unwrap();
    assert!(audit["last"]["skipped"].is_null(), "{audit}");
    let mail = s.json(&["mail", "ls", "--all", "--thread", thread]);
    let run = mail["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!((run["from"].as_str(), run["text"].as_str()), (Some("owner"), Some("Проведи аудит.")));
    assert_eq!(run["to"], format!("bot:cto#{thread}"));
    let t = &mail["threads"][0];
    assert_eq!(
        (t["kind"].as_str(), t["bot"].as_str(), t["routine"].as_str()),
        (Some("routine"), Some("cto"), Some("audit"))
    );
    assert_eq!(t["labels"]["kind"], "routine");

    // The skip: a notice from mail in the other routine's own conversation, already read.
    assert_eq!(late["last"]["skipped"], "missed");
    let notice = s.json(&["mail", "ls", "--all", "--id", late["last"]["message"].as_str().unwrap()]);
    let notice = &notice["messages"][0];
    assert_eq!(
        (notice["from"].as_str(), notice["to"].as_str(), notice["state"].as_str()),
        (Some("mail"), Some("owner"), Some("read"))
    );
    assert!(notice["text"].as_str().unwrap().starts_with("routine skipped (missed)"), "{notice}");
    assert_ne!(late["thread"], audit["thread"]);

    // Nothing went to a direct conversation, and no skip waits for the owner.
    let all = s.json(&["mail", "ls", "--all"]);
    assert!(all["threads"].as_array().unwrap().iter().all(|t| t["kind"] == "routine"), "{all}");
    let unread = s.json(&["mail", "ls", "--mailbox", "owner", "--state", "delivered"]);
    let skips = unread["messages"].as_array().unwrap().iter();
    assert_eq!(skips.filter(|m| m["text"].as_str().unwrap().starts_with("routine skipped")).count(), 0, "{unread}");

    // Run now: another launch in the same conversation.
    let again = s.json(&["routines", "run", "cto/audit"]);
    assert_eq!(again["thread"], thread);
    assert_ne!(again["message"], id);
    // A run is handled: the next pass does not run it again.
    assert_eq!(s.json(&["routines", "--bot", "cto"])["routines"][0]["next_ms"], serde_json::Value::Null);
}

/// A fake bot agent: reports status, prints each line it gets.
const AGENT: &str = r#"#!/bin/sh
r() { printf '\033]7501;%s\033\\' "$1"; }
stty -echo
echo "started conv=$QC_CONV"
r state=idle
while read -r l; do r state=working; echo "got:$l"; r state=idle; done
"#;

fn as_(s: &Session, t: &str, args: &[&str]) -> serde_json::Value {
    let out = s.cmd().env("QC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    assert!(out.status.success(), "{t}: qc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The routine's conversation's terminal once it is live and its run typed in.
fn led_by(s: &Session, thread: &str, run: &str) -> String {
    let mut t = String::new();
    wait_until_for("the routine's conversation wakes and gets its run", std::time::Duration::from_secs(20), || {
        let b = s.json(&["bots", "show", "cto"]);
        let c = b["conversations"].as_array().unwrap().iter().find(|c| c["thread"] == thread).cloned();
        let m = &s.json(&["mail", "ls", "--all", "--id", run])["messages"][0];
        t = c.and_then(|c| c["terminal"].as_str().map(String::from)).unwrap_or_default();
        !t.is_empty() && m["state"] == "delivered"
    });
    t
}

#[test]
fn a_routine_wakes_its_own_conversation_and_the_answer_stays_there() {
    let mut s = Session::new();
    s.env.push(("QC_QUIET_MS".into(), "100".into()));
    s.env.push(("QC_STARTED_MS".into(), "1000".into()));
    let agent = executable(&s, AGENT);
    routine(
        &s,
        "cto",
        "audit",
        &format!("---\nonce: {}\nnotify: never\n---\nПроведи аудит.\n", iso_ago(std::time::Duration::from_secs(1800))),
    );
    std::fs::write(
        s.root.join("config/quoterm-core/bots/cto/bot.md"),
        format!("---\nname: [CTO] Bot\ncommand: {agent}\n---\nYou are bot cto.\n"),
    )
    .unwrap();
    written_long_ago(&s, "cto", "audit");
    s.json(&["server", "status"]);
    let mut audit = serde_json::Value::Null;
    wait_until("the routine ran", || {
        audit = s.json(&["routines"])["routines"][0].clone();
        !audit["last"].is_null()
    });
    let (thread, run) =
        (audit["thread"].as_str().unwrap().to_string(), audit["last"]["message"].as_str().unwrap().to_string());
    let t = led_by(&s, &thread, &run);
    let shown = text(&s, &t);
    assert!(shown.contains(&format!("started conv={thread}")) && shown.contains("Проведи аудит."), "{shown}");
    let labels = &get(&s, &t)["labels"];
    assert_eq!((labels["kind"].as_str(), labels["conv"].as_str()), (Some("routine"), Some(thread.as_str())));

    // The agent answers its run: to the owner, from the routine's conversation, in its thread; read (notify: never).
    let answer = as_(&s, &t, &["mail", "reply", &run, "Аудит готов."]);
    let answer = &answer["message"];
    assert_eq!(
        (answer["from"].as_str(), answer["to"].as_str()),
        (Some(format!("bot:cto#{thread}").as_str()), Some("owner"))
    );
    assert_eq!((answer["thread"].as_str(), answer["state"].as_str()), (Some(thread.as_str()), Some("read")));
    let audit = &s.json(&["routines"])["routines"][0];
    assert_eq!(audit["last"]["state"], "answered");
    let b = s.json(&["bots", "show", "cto"]);
    assert!(b["conversations"].as_array().unwrap().iter().all(|c| c["kind"] == "routine"), "no direct: {b}");

    // Run now, fresh: a new agent leads the same conversation.
    let again = s.json(&["routines", "run", "cto/audit"]);
    assert_eq!(again["thread"], thread.as_str());
    let fresh = led_by(&s, &thread, again["message"].as_str().unwrap());
    assert_ne!(fresh, t, "fresh: yes starts a new agent");
    wait_until("the old agent ended", || !get(&s, &t)["finished_ms"].is_null());
}
