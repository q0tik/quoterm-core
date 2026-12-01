#![cfg(unix)]
//! Bots' mail end to end (bots.md §3.2-3.5): addresses, refusals as an agent
//! sees them, and what the core keeps. Waking terminals is the bots runtime's
//! (tests/bots.rs); here a conversation without a terminal only waits.
mod common;

use common::*;
use serde_json::Value;

const AGENT: &str =
    "stty -echo; r state=idle; while read -r l; do r state=working; echo \"got:$l\"; r state=idle; done";

/// A core that knows bot `cto`, and an agent in a terminal.
fn setup() -> (Session, String) {
    let mut s = Session::new();
    s.env.push(("QC_QUIET_MS".into(), "100".into()));
    let bot = s.root.join("config/quoterm-core/bots/cto");
    std::fs::create_dir_all(&bot).unwrap();
    std::fs::write(bot.join("bot.md"), "---\nname: CTO\ncommand: sleep 1000\n---\nYou are the CTO.\n").unwrap();
    let t = run(&s, &["sh", "-c", &script(&s, AGENT)]);
    wait_until("agent reports", || get(&s, &t)["status"]["state"] == "idle");
    (s, t)
}

/// `qc --json <args>` as the agent in `t`: (exit code, stdout or stderr as JSON).
fn as_(s: &Session, t: &str, args: &[&str]) -> (i32, Value) {
    let out = s.cmd().env("QC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    let body = if out.status.success() { &out.stdout } else { &out.stderr };
    (out.status.code().unwrap(), serde_json::from_slice(body).unwrap_or(Value::Null))
}

fn all(s: &Session) -> Value {
    s.json(&["mail", "ls", "--all"])
}

#[test]
fn an_agent_sees_each_refusal_and_nothing_is_kept() {
    let (s, t) = setup();
    let (code, err) = as_(&s, &t, &["mail", "send", "bot:cto", "hello"]);
    assert_eq!((code, err["error"]["kind"].as_str()), (1, Some("no_conversation")), "{err}");
    assert!(err["error"]["hint"].as_str().unwrap().contains("--new"));
    let (code, err) = as_(&s, &t, &["mail", "send", "bot:nobody", "hello", "--new"]);
    assert_eq!((code, err["error"]["kind"].as_str()), (3, Some("not_found")));
    let (code, err) = as_(&s, &t, &["label", &t, "bot=cto"]);
    assert_eq!((code, err["error"]["kind"].as_str()), (1, Some("reserved_label")));
    assert_eq!(all(&s)["messages"], serde_json::json!([]), "nothing kept");
    let log = std::fs::read_to_string(s.root.join("state/quoterm-core").join(session_dir(&s)).join("core.log"));
    let log = log.unwrap_or_default();
    assert!(log.contains("mail refused no_conversation"), "counted in core.log: {log}");
}

/// The session's state folder under XDG_STATE_HOME/herdr-core.
fn session_dir(s: &Session) -> String {
    let base = s.root.join("state/quoterm-core");
    let found = std::fs::read_dir(&base).unwrap().flatten().find(|e| e.path().join("core.log").exists());
    found.map(|e| e.file_name().to_string_lossy().into_owned()).unwrap_or_default()
}

#[test]
fn the_owner_writes_to_direct_and_an_agent_asks_in_a_conversation_of_its_own() {
    let (s, t) = setup();
    let direct = s.json(&["mail", "send", "bot:cto", "status?"]);
    let to = direct["to"].as_str().unwrap().to_string();
    assert_eq!(to, format!("bot:cto#{}", direct["thread"].as_str().unwrap()), "stored with its thread");
    let ls = s.json(&["mail", "ls", "--conversation", &to]);
    let thread = &ls["threads"][0];
    assert_eq!((thread["bot"].as_str(), thread["kind"].as_str()), (Some("cto"), Some("direct")));
    assert_eq!(thread["labels"]["kind"], "direct");
    // No terminal leads it yet: it waits for one, never goes elsewhere.
    wait_until("it waits for its conversation", || {
        s.json(&["mail", "ls", "--id", direct["id"].as_str().unwrap()])["messages"][0]["why"].is_string()
    });
    assert_eq!(s.json(&["mail", "ls", "--id", direct["id"].as_str().unwrap()])["messages"][0]["state"], "queued");

    let (code, ask) = as_(&s, &t, &["mail", "send", "bot:cto", "a question", "--new"]);
    assert_eq!(code, 0, "{ask}");
    assert_ne!(ask["thread"], direct["thread"], "a new conversation, not direct");
    let ls = s.json(&["mail", "ls", "--conversation", ask["to"].as_str().unwrap()]);
    assert_eq!(
        (ls["threads"][0]["kind"].as_str(), ls["threads"][0]["labels"]["from"].as_str()),
        (Some("ask"), Some(t.as_str()))
    );
    let (code, err) = as_(&s, &t, &["mail", "send", &to, "let me in"]);
    assert_eq!((code, err["error"]["kind"].as_str()), (1, Some("direct_owner_only")), "{err}");
}

#[test]
fn mail_help_carries_the_rules_of_bots_conversations() {
    let s = Session::new();
    let help = String::from_utf8(s.hc(&["mail", "--help"]).stdout).unwrap();
    for rule in ["bot:cto#th12", "no_conversation", "direct_owner_only", "own_conversation", "--conversation"] {
        assert!(help.contains(rule), "qc mail --help misses {rule}:\n{help}");
    }
}

#[test]
fn only_the_owner_nudges_and_acks_for_a_conversation() {
    let (s, t) = setup();
    let m = s.json(&["mail", "send", "bot:cto", "status?"]);
    let (id, to) = (m["id"].as_str().unwrap(), m["to"].as_str().unwrap());
    let (code, err) = as_(&s, &t, &["mail", "nudge", id]);
    assert_eq!((code, err["error"]["kind"].as_str()), (1, Some("owner_only")), "{err}");
    let (code, err) = as_(&s, &t, &["mail", "ack", id, "--for", to]);
    assert_eq!((code, err["error"]["kind"].as_str()), (1, Some("owner_only")), "{err}");
    let nudged = s.json(&["mail", "nudge", id]);
    assert!(nudged["nudged_ms"].is_u64(), "{nudged}");
    let acked = s.json(&["mail", "ack", id, "--for", to]);
    assert_eq!(acked["messages"][0]["state"], "read", "no answer needed");
}
