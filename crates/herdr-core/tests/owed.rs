#![cfg(unix)]
//! "Forgot to answer" end to end (bots.md §3.6): fake agents that end their
//! turn on a given word without answering their mail.
mod common;

use common::*;
use serde_json::{Value, json};

fn session() -> Session {
    let mut s = Session::new();
    s.env.push(("HC_QUIET_MS".into(), "100".into()));
    s.env.push(("HC_STARTED_MS".into(), "1000".into()));
    // Ten minutes, shortened (debug builds only).
    s.env.push(("HC_OWED_FORGET_MS".into(), "1500".into()));
    s
}

/// An agent that works on each line it gets, prints it, and ends its turn on `word` without answering.
fn agent(s: &Session, word: &str) -> String {
    let body =
        format!("stty -echo; r state=idle; while read -r l; do r state=working; echo \"got:$l\"; r state={word}; done");
    let t = run(s, &["sh", "-c", &script(s, &body)]);
    wait_until("agent reports", || get(s, &t)["status"]["state"] == "idle");
    t
}

fn as_(s: &Session, t: &str, args: &[&str]) -> Value {
    let out = s.cmd().env("HC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    assert!(out.status.success(), "{t}: hc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn message(s: &Session, id: &str) -> Value {
    s.json(&["mail", "ls", "--all", "--id", id])["messages"][0].clone()
}

fn typed(s: &Session, t: &str, id: &str) -> usize {
    text(s, t).matches(&format!("got:<hc mail=\"{id}\"")).count()
}

#[test]
fn a_turn_ended_without_an_answer_types_the_mail_again_then_tells_its_sender() {
    let s = session();
    s.json(&["server", "status"]);
    let mut events = s.connect();
    assert!(events.call(1, "events.subscribe", json!({}))["result"].is_object());
    let (t, sender) = (agent(&s, "done"), agent(&s, "idle"));
    let m = as_(&s, &sender, &["mail", "send", &t, "what is 2+2?"])["id"].as_str().unwrap().to_string();
    let turn = next_event(&mut events, |e| e["params"]["type"] == "turn" && e["params"]["terminal"] == t.as_str());
    let d = &turn["params"]["data"];
    assert_eq!(
        (d["turn"].as_u64(), d["state"].as_str(), d["ended_on"].as_str()),
        (Some(1), Some("done"), Some("done"))
    );
    assert!(d["started_ms"].as_u64() <= d["ended_ms"].as_u64() && d["started_ms"].is_u64(), "{d}");
    // Typed again once, as owed; that turn ends without an answer too: forgotten.
    wait_until("typed again", || text(&s, &t).contains(&format!("mail=\"{m}\"")) && typed(&s, &t, &m) == 2);
    assert!(text(&s, &t).contains("owed=\"1\""), "{}", text(&s, &t));
    wait_until("forgotten", || message(&s, &m)["forgotten_ms"].is_u64());
    let m = message(&s, &m);
    assert!(
        m["owed_ms"].as_u64() <= m["nudged_ms"].as_u64() && m["nudged_ms"].as_u64() <= m["forgotten_ms"].as_u64(),
        "{m}"
    );
    assert_eq!(m["state"], "delivered", "still unanswered");
    let notice = |s: &Session| {
        let mail = s.json(&["mail", "ls", "--mailbox", &sender])["messages"].clone();
        mail.as_array().unwrap().iter().find(|n| n["from"] == "mail").cloned()
    };
    wait_until("its sender hears", || notice(&s).is_some());
    let notice = notice(&s).unwrap();
    assert_eq!(notice["text"], format!("{t} ended its turn without answering {}", m["id"].as_str().unwrap()));
    std::thread::sleep(std::time::Duration::from_millis(2000));
    assert_eq!(typed(&s, &t, m["id"].as_str().unwrap()), 2, "typed again once only");
}

#[test]
fn owed_mail_unanswered_ten_minutes_on_is_forgotten() {
    let s = session();
    let t = agent(&s, "idle"); // a person interrupted it: not typed again
    let m = s.json(&["mail", "send", &t, "first"])["id"].as_str().unwrap().to_string();
    wait_until("owed", || message(&s, &m)["owed_ms"].is_u64());
    assert!(message(&s, &m)["nudged_ms"].is_null());
    wait_until("forgotten", || message(&s, &m)["forgotten_ms"].is_u64());
    let m = message(&s, &m);
    assert!(m["forgotten_ms"].as_u64().unwrap() >= m["owed_ms"].as_u64().unwrap() + 1500, "{m}");
    assert_eq!(typed(&s, &t, m["id"].as_str().unwrap()), 1);
}

#[test]
fn an_agent_that_waits_for_permission_owes_nothing() {
    let s = session();
    let t = agent(&s, "blocked");
    let m = s.json(&["mail", "send", &t, "do it"])["id"].as_str().unwrap().to_string();
    wait_until("blocked", || typed(&s, &t, &m) == 1 && get(&s, &t)["status"]["state"] == "blocked");
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let m = message(&s, &m);
    assert!(m["owed_ms"].is_null() && m["forgotten_ms"].is_null(), "{m}");
}

#[test]
fn turn_ends_with_mail_owed_and_mail_sent_at_once_never_hang_the_core() {
    let s = session();
    let agents: Vec<String> = (0..3).map(|_| agent(&s, "done")).collect();
    // Each turn end owes, retypes and forgets while the owner keeps sending: the book and the
    // core's lock are taken in one order only, or this hangs (the watchdog fails it).
    let sent: Vec<String> = std::thread::scope(|scope| {
        let senders: Vec<_> = agents
            .iter()
            .map(|t| {
                scope.spawn(|| {
                    (0..5)
                        .map(|i| s.json(&["mail", "send", t, &format!("n{i}")])["id"].as_str().unwrap().to_string())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        senders.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    wait_until_for("all forgotten", std::time::Duration::from_secs(60), || {
        let all = s.json(&["mail", "ls", "--all"])["messages"].clone();
        let all = all.as_array().unwrap();
        sent.iter().all(|id| all.iter().any(|m| m["id"] == id.as_str() && m["forgotten_ms"].is_u64()))
    });
}
