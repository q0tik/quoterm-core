#![cfg(unix)]
//! Bots end to end: real terminals, a fake agent that reports status (OSC 7501)
//! and how to resume it (OSC 7577), mail that wakes conversations.
mod common;

use common::*;
use serde_json::Value;
use std::time::Duration;

/// A fake bot agent: says how it started, reports a resume command, prints
/// each line it gets (working while it does), idle otherwise.
const AGENT: &str = r#"#!/bin/sh
r() { printf '\033]7501;%s\033\\' "$1"; }
enc() { printf '%s' "$1" | base64 | tr -d '\r\n'; }
sum() { if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi; }
resume() {
    body="pid=$$:time=$(date +%s):argv=$(enc "$0"),$(enc resumed),:cwd=$(enc "$PWD")"
    mac=$(printf '%s:%s' "$body" "$OSC7577_TOKEN" | sum)
    printf '\033]7577;%s:mac=%s\033\\' "$body" "${mac%% *}"
}
stty -echo
echo "started:${1:-fresh} bot=$QC_BOT conv=$QC_CONV dir=$QC_BOT_DIR"
[ -n "$OSC7577_TOKEN" ] && resume
r state=idle
while read -r l; do r state=working; echo "got:$l"; r state=idle; done
"#;

fn session(extra: &[(&str, &str)]) -> Session {
    let mut s = Session::new();
    s.env.push(("QC_QUIET_MS".into(), "100".into()));
    s.env.push(("QC_STARTED_MS".into(), "1000".into()));
    for (k, v) in extra {
        s.env.push((k.to_string(), v.to_string()));
    }
    s.json(&["server", "status"]);
    s
}

/// Writes bots/<id>/bot.md running the fake agent.
fn bot(s: &Session, id: &str, extra: &str) {
    bot_running(s, id, &executable(s, AGENT), extra);
}

fn bot_running(s: &Session, id: &str, agent: &str, extra: &str) {
    let dir = s.root.join("config/quoterm-core/bots").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!("---\nname: [{id}] Bot\ncommand: {agent}\n{extra}---\nYou are bot {id}.\n");
    std::fs::write(dir.join("bot.md"), text).unwrap();
}

fn as_(s: &Session, t: &str, args: &[&str]) -> Value {
    let out = s.cmd().env("QC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    assert!(out.status.success(), "{t}: qc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn conversation(s: &Session, bot: &str, thread: &str) -> Value {
    let b = s.json(&["bots", "show", bot]);
    b["conversations"].as_array().unwrap().iter().find(|c| c["thread"] == thread).cloned().unwrap_or(Value::Null)
}

fn wait_conv(s: &Session, bot: &str, thread: &str, state: &str) -> Value {
    let start = std::time::Instant::now();
    loop {
        let last = conversation(s, bot, thread);
        if last["state"] == state {
            return last;
        }
        if start.elapsed() > Duration::from_secs(15) {
            panic!("{bot}#{thread} never {state}: {last}\nbots: {}\ncore.log: {}", s.json(&["bots"]), core_log(s));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn core_log(s: &Session) -> String {
    walk(&s.root.join("state"))
        .into_iter()
        .filter(|p| p.ends_with("core.log"))
        .map(|p| std::fs::read_to_string(p).unwrap_or_default())
        .collect()
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn message(s: &Session, id: &str) -> Value {
    s.json(&["mail", "ls", "--id", id])["messages"][0].clone()
}

fn wait_message(s: &Session, id: &str, state: &str) -> Value {
    let start = std::time::Instant::now();
    loop {
        let last = message(s, id);
        if last["state"] == state {
            return last;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{id} never {state}: {last}\nbots: {}", s.json(&["bots"]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn live(s: &Session, t: &str) -> bool {
    get(s, t)["finished_ms"].is_null()
}

#[test]
fn mail_to_a_bot_opens_direct_and_a_terminal_that_hears_who_it_is_first() {
    let s = session(&[]);
    bot(&s, "cto", "");
    let listed = s.json(&["bots"]);
    assert_eq!(listed["bots"][0]["id"], "cto");
    assert_eq!(listed["bots"][0]["name"], "[cto] Bot");
    assert_eq!(listed["bots"][0]["conversations"], serde_json::json!([]));
    let m = s.json(&["mail", "send", "bot:cto", "hello"]);
    assert_eq!(m["to"], "bot:cto#th1");
    let c = wait_conv(&s, "cto", "th1", "live");
    assert_eq!(c["kind"], "direct");
    let t = c["terminal"].as_str().unwrap().to_string();
    let rec = get(&s, &t);
    assert_eq!(rec["labels"], serde_json::json!({"bot": "cto", "conv": "th1", "kind": "direct"}));
    wait_message(&s, "m1", "delivered");
    let shown = text(&s, &t);
    let intro = shown.find("got:<qc conversation=\"bot:cto#th1\" kind=\"direct\"").expect(&shown);
    assert!(shown.contains("got:You are bot cto."), "{shown}");
    assert!(shown.find("got:<qc mail=\"m1\"").expect(&shown) > intro, "the introduction comes before mail");
    let dir = s.root.join("config/quoterm-core/bots/cto");
    assert!(shown.contains(&format!("started:fresh bot=cto conv=th1 dir={}", dir.display())), "{shown}");
    let b = s.json(&["bots", "show", "cto"]);
    assert_eq!((b["live"].as_u64(), b["max_live"].as_u64()), (Some(0), Some(4)), "direct is outside the limit");
    // Its answer goes to the owner from the conversation, not the terminal.
    let answer = as_(&s, &t, &["mail", "reply", "m1", "hi"]);
    assert_eq!(answer["message"]["from"], "bot:cto#th1");
}

#[test]
fn a_quiet_conversation_sleeps_keeping_its_resume_and_new_mail_wakes_it_resumed() {
    let s = session(&[("QC_BOT_SLEEP_MS", "1500")]);
    bot(&s, "cto", "");
    let mut events = s.connect();
    assert!(events.call(1, "events.subscribe", serde_json::json!({}))["result"].is_object());
    s.json(&["mail", "send", "bot:cto", "direct one"]);
    let ask = s.json(&["mail", "send", "bot:cto", "a request", "--new"]);
    assert_eq!(ask["to"], "bot:cto#th2");
    let c = wait_conv(&s, "cto", "th2", "live");
    assert_eq!(c["kind"], "ask");
    let first = c["terminal"].as_str().unwrap().to_string();
    wait_message(&s, "m2", "delivered");
    as_(&s, &first, &["mail", "reply", "m2", "done"]);
    let asleep = wait_conv(&s, "cto", "th2", "asleep");
    assert_eq!(asleep["terminal"], Value::Null);
    assert!(!live(&s, &first), "its terminal ended");
    let ev = next_event(&mut events, |e| e["params"]["type"] == "bots" && e["params"]["data"]["state"] == "asleep");
    assert_eq!(ev["params"]["data"]["address"], "bot:cto#th2");
    assert_eq!(conversation(&s, "cto", "th1")["state"], "live", "direct never sleeps");
    let thread = &s.json(&["mail", "ls", "--thread", "th2"])["threads"][0];
    assert_eq!(thread["terminals"], serde_json::json!([first]));
    assert!(thread.get("resume").is_none(), "the resume command is not shown");
    // New mail wakes it, resumed by the command its agent reported.
    let m = s.json(&["mail", "send", "bot:cto#th2", "one more"]);
    let woken = wait_conv(&s, "cto", "th2", "live");
    let second = woken["terminal"].as_str().unwrap().to_string();
    assert_ne!(second, first);
    wait_message(&s, m["id"].as_str().unwrap(), "delivered");
    let shown = text(&s, &second);
    assert!(shown.contains("started:resumed bot=cto conv=th2"), "{shown}");
    assert!(!shown.contains("got:You are bot cto."), "a resumed agent gets no introduction: {shown}");
}

#[test]
fn sleep_takes_back_an_unanswered_message_which_waits_for_the_next_waking() {
    let s = session(&[("QC_BOT_SLEEP_MS", "1500")]);
    bot(&s, "cto", "");
    s.json(&["mail", "send", "bot:cto", "please answer", "--new"]);
    let c = wait_conv(&s, "cto", "th1", "live");
    let first = c["terminal"].as_str().unwrap().to_string();
    wait_message(&s, "m1", "delivered");
    wait_conv(&s, "cto", "th1", "asleep");
    let m = wait_message(&s, "m1", "queued");
    assert_eq!(m["attempts"], 1);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(conversation(&s, "cto", "th1")["state"], "asleep", "mail taken back does not wake it");
    let woken = s.json(&["bots", "wake", "cto", "th1"]);
    assert_eq!(woken["state"], "live");
    let second = woken["terminal"].as_str().unwrap().to_string();
    assert_ne!(second, first);
    let m = wait_message(&s, "m1", "delivered");
    assert_eq!(m["attempts"], 2);
    let shown = text(&s, &second);
    assert!(shown.contains("got:<qc mail=\"m1\"") && shown.contains("again=\"2\""), "{shown}");
}

#[test]
fn a_conversation_with_a_live_child_stays_awake_until_the_child_ends() {
    let s = session(&[("QC_BOT_SLEEP_MS", "1000")]);
    bot(&s, "cto", "");
    s.json(&["mail", "send", "bot:cto", "start a worker", "--new"]);
    let t = wait_conv(&s, "cto", "th1", "live")["terminal"].as_str().unwrap().to_string();
    wait_message(&s, "m1", "delivered");
    as_(&s, &t, &["mail", "ack", "m1"]);
    let child = as_(&s, &t, &["run", "--bg", "--", "sleep", "60"])["address"].as_str().unwrap().to_string();
    // Past the quiet time and a whole round of the bots task (5 s).
    std::thread::sleep(Duration::from_millis(6500));
    assert_eq!(conversation(&s, "cto", "th1")["state"], "live", "a parent of a live worker stays");
    s.json(&["kill", &child]);
    wait_conv(&s, "cto", "th1", "asleep");
}

#[test]
fn a_fifth_conversation_waits_busy_then_puts_the_quietest_to_sleep() {
    let s = session(&[("QC_BOT_EVICT_MS", "4000")]);
    bot(&s, "cto", "");
    let mut terminals = vec![];
    for n in 1..=4 {
        let m = s.json(&["mail", "send", "bot:cto", &format!("job {n}"), "--new"]);
        let thread = m["thread"].as_str().unwrap().to_string();
        let c = wait_conv(&s, "cto", &thread, "live");
        let t = c["terminal"].as_str().unwrap().to_string();
        wait_message(&s, m["id"].as_str().unwrap(), "delivered");
        as_(&s, &t, &["mail", "ack", m["id"].as_str().unwrap()]);
        terminals.push((thread, t));
    }
    // The direct conversation is outside the limit and never waits.
    s.json(&["mail", "send", "bot:cto", "direct"]);
    let fifth = s.json(&["mail", "send", "bot:cto", "job 5", "--new"]);
    let thread5 = fifth["thread"].as_str().unwrap().to_string();
    wait_conv(&s, "cto", &thread5, "busy");
    let direct = s.json(&["bots", "show", "cto"])["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "direct")
        .cloned()
        .unwrap();
    wait_conv(&s, "cto", direct["thread"].as_str().unwrap(), "live");
    // Once the first is quiet long enough, it makes room.
    wait_conv(&s, "cto", &thread5, "live");
    assert_eq!(conversation(&s, "cto", &terminals[0].0)["state"], "asleep", "the one quiet longest");
    let b = s.json(&["bots", "show", "cto"]);
    assert_eq!(b["live"], 4);
}

#[test]
fn a_paused_bot_keeps_its_mail_waiting_until_it_is_unpaused() {
    let s = session(&[]);
    bot(&s, "cto", "paused: yes\n");
    s.json(&["mail", "send", "bot:cto", "hello"]);
    let c = wait_conv(&s, "cto", "th1", "paused");
    assert_eq!(c["terminal"], Value::Null);
    assert_eq!(s.json(&["bots"])["bots"][0]["paused"], true);
    assert_eq!(message(&s, "m1")["state"], "queued");
    bot(&s, "cto", "");
    wait_conv(&s, "cto", "th1", "live");
    wait_message(&s, "m1", "delivered");
}

#[test]
fn restarting_direct_archives_it_and_opens_a_fresh_one() {
    let s = session(&[]);
    bot(&s, "cto", "");
    s.json(&["mail", "send", "bot:cto", "hello"]);
    let old = wait_conv(&s, "cto", "th1", "live")["terminal"].as_str().unwrap().to_string();
    let fresh = s.json(&["bots", "restart", "cto", "th1"]);
    assert_eq!(
        (fresh["thread"].as_str(), fresh["kind"].as_str(), fresh["state"].as_str()),
        (Some("th2"), Some("direct"), Some("live"))
    );
    assert!(!live(&s, &old));
    let new = fresh["terminal"].as_str().unwrap().to_string();
    wait_until("its introduction", || text(&s, &new).contains("previous=\"qc mail ls --thread th1\""));
    let th1 = &s.json(&["mail", "ls", "--thread", "th1"])["threads"][0];
    assert_eq!(th1["labels"]["archived"], "1");
    let convs: Vec<String> = s.json(&["bots", "show", "cto"])["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["thread"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(convs, ["th2"], "the archived one is not listed");
    let m = s.json(&["mail", "send", "bot:cto", "again"]);
    assert_eq!(m["to"], "bot:cto#th2");
}

#[test]
fn a_worker_reporting_to_a_sleeping_conversations_old_terminal_wakes_it() {
    let s = session(&[("QC_BOT_SLEEP_MS", "1000")]);
    bot(&s, "cto", "");
    s.json(&["mail", "send", "bot:cto", "delegate this", "--new"]);
    let old = wait_conv(&s, "cto", "th1", "live")["terminal"].as_str().unwrap().to_string();
    wait_message(&s, "m1", "delivered");
    as_(&s, &old, &["mail", "ack", "m1"]);
    wait_conv(&s, "cto", "th1", "asleep");
    // A worker (any agent) reports to the terminal it knew.
    let worker = run(&s, &["sh", "-c", &script(&s, "r state=idle; sleep 60")]);
    wait_until("worker reports", || get(&s, &worker)["status"]["state"] == "idle");
    let report = as_(&s, &worker, &["mail", "send", &old, "report: done"]);
    assert_eq!((report["to"].as_str(), report["thread"].as_str()), (Some("bot:cto#th1"), Some("th1")));
    let woken = wait_conv(&s, "cto", "th1", "live");
    let new = woken["terminal"].as_str().unwrap().to_string();
    assert_ne!(new, old);
    wait_message(&s, report["id"].as_str().unwrap(), "delivered");
    assert!(text(&s, &new).contains("report: done"));
}

#[test]
fn waking_listing_and_mail_at_once_never_hang() {
    let s = session(&[("QC_BOT_SLEEP_MS", "300")]);
    bot(&s, "cto", "");
    s.json(&["mail", "send", "bot:cto", "start", "--new"]);
    wait_conv(&s, "cto", "th1", "live");
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for n in 0..15 {
                s.json(&["mail", "send", "bot:cto#th1", &format!("n{n}")]);
            }
        });
        scope.spawn(|| {
            for _ in 0..15 {
                let _ = s.hc(&["--json", "bots", "wake", "cto", "th1"]);
            }
        });
        scope.spawn(|| {
            for _ in 0..15 {
                s.json(&["bots"]);
            }
        });
    });
    assert!(start.elapsed() < Duration::from_secs(30), "took {:?}", start.elapsed());
    assert_eq!(s.json(&["mail", "ls", "--thread", "th1"])["messages"].as_array().unwrap().len(), 16, "nothing lost");
}

#[test]
fn the_bots_manual_is_its_own_skill_page() {
    let out = Session::new().hc(&["--skill", "bots"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("# Bots") && text.contains("## Sleep and waking") && text.contains("qc bots wake"), "{text}");
}

#[test]
fn an_agent_that_ends_as_it_starts_is_retried_later_not_in_a_loop() {
    let s = session(&[]);
    bot_running(&s, "cto", "exit 127", "");
    s.json(&["mail", "send", "bot:cto", "hello"]);
    wait_until("the first try", || !s.json(&["ls", "--all"])["terminals"].as_array().unwrap().is_empty());
    // The bots task looks every 5 s: over two rounds, the failed start is not repeated.
    std::thread::sleep(Duration::from_millis(7000));
    let tries = s.json(&["ls", "--all"])["terminals"].as_array().unwrap().len();
    assert_eq!(tries, 1, "core.log: {}", core_log(&s));
    assert_eq!(conversation(&s, "cto", "th1")["state"], "waking");
    assert_eq!(message(&s, "m1")["state"], "queued");
    // Asked for by name, it tries again at once.
    let again = s.json(&["bots", "wake", "cto", "th1"]);
    assert_eq!(s.json(&["ls", "--all"])["terminals"].as_array().unwrap().len(), 2, "{again}");
}
