#![cfg(unix)]
//! Bots' items end to end (agent-items.md §11): the owner's `--bot`, one task
//! conversation per item, its mail only there, repair after a crash.
mod common;

use common::*;
use serde_json::Value;
use std::time::Duration;

/// A fake bot agent: reports a resume command and status, prints each line it gets.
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
echo "started:${1:-fresh} conv=$QC_CONV"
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

fn bot(s: &Session, id: &str) {
    let agent = executable(s, AGENT);
    let dir = s.root.join("config/quoterm-core/bots").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bot.md"), format!("---\nname: [{id}] Bot\ncommand: {agent}\n---\nYou are bot {id}.\n"))
        .unwrap();
}

fn as_(s: &Session, t: &str, args: &[&str]) -> Value {
    let out = s.cmd().env("QC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    assert!(out.status.success(), "{t}: qc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn as_err(s: &Session, t: Option<&str>, args: &[&str]) -> (i32, String) {
    let mut cmd = s.cmd();
    if let Some(t) = t {
        cmd.env("QC_TERMINAL_ID", t);
    }
    let out = cmd.args([&["--json"], args].concat()).output().unwrap();
    assert!(!out.status.success(), "qc {args:?} unexpectedly succeeded");
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    (out.status.code().unwrap_or(-1), e["error"]["kind"].as_str().unwrap_or_default().into())
}

/// Every core.log under `dir`, wherever this platform keeps it.
fn logs(dir: &std::path::Path) -> String {
    logs_named(dir, "core.log")
}

fn logs_named(dir: &std::path::Path, name: &str) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.push_str(&logs_named(&p, name));
        } else if p.ends_with(name) {
            out.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
        }
    }
    out
}

fn conversation(s: &Session, bot: &str, thread: &str) -> Value {
    let b = s.json(&["bots", "show", bot]);
    b["conversations"].as_array().unwrap().iter().find(|c| c["thread"] == thread).cloned().unwrap_or(Value::Null)
}

fn wait_conv(s: &Session, bot: &str, thread: &str, state: &str) -> Value {
    let start = std::time::Instant::now();
    let mut seen: Vec<String> = Vec::new();
    loop {
        let last = conversation(s, bot, thread);
        if last["state"] == state {
            return last;
        }
        let now = format!("{} {}", last["state"], last["terminal"]);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        if start.elapsed() > Duration::from_secs(15) {
            let log = logs(&s.root.join("state"));
            let mail = s.json(&["mail", "ls", "--thread", thread]);
            panic!("{bot}#{thread} never {state}; seen {seen:?}\nmail: {mail}\ncore.log:\n{log}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The task conversation of `thread` as `qc bots show` lists it (its item label too).
fn task(s: &Session, thread: &str) -> Value {
    conversation(s, "cto", thread)
}

/// `bot:cto#th3` -> `th3`.
fn th(conversation: &Value) -> String {
    conversation.as_str().unwrap().split('#').nth(1).unwrap().to_string()
}

#[test]
fn eb1_the_owner_adds_a_bots_task_in_its_own_conversation_and_planned_waits() {
    let s = session(&[]);
    bot(&s, "cto");
    assert_eq!(as_err(&s, None, &["item", "add", "--title", "x"]), (1, "not_an_agent".into()));
    assert_eq!(as_err(&s, None, &["item", "add", "--bot", "nobody", "--title", "x"]), (3, "not_found".into()));
    assert_eq!(
        as_err(&s, None, &["item", "add", "--bot", "cto", "--in", "m1", "--title", "x"]),
        (6, "invalid_params".into())
    );
    let r = s.json(&["item", "add", "--bot", "cto", "--title", "Audit", "--status", "in-progress"]);
    let (item, conv) = (r["item"].clone(), r["conversation"].clone());
    let t = th(&conv);
    assert_eq!((item["agent"]["address"].clone(), item["thread"].as_str()), (conv, Some(t.as_str())));
    assert_eq!((item["agent"]["bot"].as_str(), item["agent"]["name"].as_str()), (Some("cto"), Some("[cto] Bot")));
    assert_eq!((item["origin"]["terminal"].clone(), r["events"][0]["by"].as_str()), (Value::Null, Some("owner")));
    let terminal = r["terminal"].as_str().expect("its conversation is up").to_string();
    let c = task(&s, &t);
    assert_eq!((c["kind"].as_str(), c["item"].as_str()), (Some("task"), item["id"].as_str()));
    assert_eq!(get(&s, &terminal)["labels"]["conv"], t.as_str());
    // An agent may not add one for a bot: it asks the bot instead.
    assert_eq!(as_err(&s, Some(&terminal), &["item", "add", "--bot", "cto", "--title", "x"]), (1, "owner_only".into()));
    // Planned: a conversation, no terminal, until the item starts.
    let later = s.json(&["item", "add", "--bot", "cto", "--title", "Later"]);
    assert_eq!((later["terminal"].clone(), later["item"]["status"].as_str()), (Value::Null, Some("planned")));
    let t2 = th(&later["conversation"]);
    std::thread::sleep(Duration::from_millis(1500));
    let c2 = conversation(&s, "cto", &t2);
    let log = format!("{} {}", s.json(&["mail", "ls", "--thread", &t2]), s.json(&["mail", "ls", "--thread", &t]));
    assert!(c2["terminal"].is_null(), "planned wakes nothing: {c2} {log}");
    let id2 = later["item"]["id"].as_str().unwrap();
    as_(&s, &terminal, &["item", "set", id2, "--status", "in-progress"]);
    wait_conv(&s, "cto", &t2, "live");
}

#[test]
fn eb2_a_crash_between_the_steps_is_repaired_at_start() {
    let trigger = test_tmp().join(format!("hc-items-crash-{}", std::process::id()));
    let s = session(&[("QC_ITEMS_CRASH_AFTER_WRITE", trigger.to_str().unwrap())]);
    bot(&s, "cto");
    // After step 2 (the item is written, its thread not labelled yet).
    let core = s.json(&["server", "status"])["pid"].as_i64().unwrap();
    std::fs::write(&trigger, "").unwrap();
    assert!(
        !s.hc(&["--json", "item", "add", "--bot", "cto", "--title", "Crashed", "--status", "in-progress"])
            .status
            .success()
    );
    wait_until("core died after the item", || !pid_alive(core));
    let items = s.json(&["item", "ls"])["items"].clone();
    assert_eq!(items.as_array().unwrap().len(), 1, "the item was written");
    let conv = items[0]["agent"]["address"].clone();
    let t = th(&conv);
    assert_eq!(task(&s, &t)["item"], items[0]["id"], "labelled at start");
    wait_conv(&s, "cto", &t, "live");
    // After step 1 (a task thread, no item): a young orphan is left alone.
    let core = s.json(&["server", "status"])["pid"].as_i64().unwrap();
    std::fs::write(&trigger, "before").unwrap();
    assert!(
        !s.hc(&["--json", "item", "add", "--bot", "cto", "--title", "Never", "--status", "in-progress"])
            .status
            .success()
    );
    wait_until("core died before the item", || !pid_alive(core));
    assert_eq!(s.json(&["item", "ls"])["items"].as_array().unwrap().len(), 1, "no item");
    let orphans: Vec<Value> = s.json(&["bots", "show", "cto"])["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "task" && c["thread"] != t.as_str())
        .cloned()
        .collect();
    assert_eq!(orphans.len(), 1);
    assert!(orphans[0]["item"].is_null(), "no item names it");
    assert!(orphans[0]["terminal"].is_null(), "never woken");
    // Younger than a minute: left alone (archived ones are not listed).
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(task(&s, orphans[0]["thread"].as_str().unwrap())["thread"], orphans[0]["thread"]);
}

#[test]
fn eb3_an_answer_wakes_its_sleeping_task_conversation_and_shows_in_its_history() {
    let s = session(&[("QC_BOT_SLEEP_MS", "3000")]);
    bot(&s, "cto");
    let r = s.json(&["item", "add", "--bot", "cto", "--title", "Ask", "--status", "in-progress"]);
    let (id, conv) = (r["item"]["id"].as_str().unwrap().to_string(), r["conversation"].as_str().unwrap().to_string());
    let t = th(&r["conversation"]);
    // Its terminal as `add` saw it come up: a slow host may see it asleep again before any look.
    let first = r["terminal"].as_str().expect("woken by add").to_string();
    let asked = as_(&s, &first, &["item", "ask", &id, "--ask", "Go?", "--option", "Yes", "--option", "No"]);
    assert_eq!(asked["item"]["status"], "needs-you");
    wait_conv(&s, "cto", &t, "asleep");
    let ls = s.json(&["item", "ls"])["items"][0].clone();
    assert_eq!(ls["agent"]["live"], true, "asleep is not gone");
    let a = s.json(&["item", "answer", &id, "--question", "q1", "--pick", "1"]);
    assert_eq!(a["mail"]["state"], "queued");
    let m = a["mail"]["id"].as_str().unwrap().to_string();
    // The woken terminal: the session's next one, this being its only conversation (it may be
    // asleep again by the time we look: a fast host wakes, types and goes quiet within a few polls).
    let mut woken = String::new();
    wait_until_for("its conversation woken", Duration::from_secs(15), || {
        let all = s.json(&["ls", "--all"])["terminals"].clone();
        let next = all.as_array().unwrap().iter().find(|x| x["address"] != first.as_str());
        woken = next.map(|x| x["address"].as_str().unwrap().to_string()).unwrap_or_default();
        !woken.is_empty()
    });
    wait_until("typed into the woken conversation", || text(&s, &woken).contains(&format!("got:<qc mail=\"{m}\"")));
    // While no terminal led it, the mail waited saying so (the journal keeps each state it had).
    let journal = logs_named(&s.root.join("state"), "mail.jsonl");
    let waited = journal.lines().any(|l| l.contains(&format!("\"id\":\"{m}\"")) && l.contains("\"why\":\"waking\""));
    assert!(waited, "{m} never waited with why: waking:\n{journal}");
    for filter in [["--thread", t.as_str()], ["--conversation", conv.as_str()]] {
        let listed = s.json(&[&["mail", "ls"], &filter[..]].concat())["messages"].clone();
        let mail = listed.as_array().unwrap().iter().find(|x| x["id"] == m.as_str()).cloned().unwrap();
        assert_eq!(mail["item"], id.as_str(), "{filter:?}");
    }
    assert!(s.json(&["mail", "ls", "--all"])["messages"].as_array().unwrap().iter().all(|x| x["id"] != m.as_str()));
    // Its bot removed: gone.
    std::fs::remove_dir_all(s.root.join("config/quoterm-core/bots/cto")).unwrap();
    wait_until("the bot is gone", || s.json(&["item", "ls"])["items"][0]["agent"]["live"] == false);
}

#[test]
fn eb4_direct_cancels_the_task_it_added_and_sees_every_item_of_its_bot() {
    let s = session(&[]);
    bot(&s, "cto");
    bot(&s, "qa");
    s.json(&["mail", "send", "bot:cto", "hello"]);
    let direct = wait_conv(&s, "cto", "th1", "live")["terminal"].as_str().unwrap().to_string();
    assert_eq!(as_err(&s, Some(&direct), &["item", "add", "--title", "x", "--in", "m1"]), (6, "invalid_params".into()));
    let mine = as_(&s, &direct, &["item", "add", "--title", "From direct"]);
    let id = mine["item"]["id"].as_str().unwrap().to_string();
    assert_ne!(mine["conversation"], "bot:cto#th1", "its own task conversation, not direct");
    assert_eq!(mine["item"]["origin"]["terminal"], direct.as_str());
    s.json(&["item", "add", "--bot", "cto", "--title", "The owner's"]);
    s.json(&["item", "add", "--bot", "qa", "--title", "Not cto's"]);
    for args in [&["item", "ls"][..], &["item", "ls", "--agent", "bot:cto"][..]] {
        let titles: Vec<String> = as_(&s, &direct, args)["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["title"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(titles.len(), 2, "{args:?}: {titles:?}");
    }
    s.json(&["mail", "send", "bot:qa", "hello"]);
    let qa = s.json(&["bots", "show", "qa"])["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "direct")
        .map(|c| c["thread"].as_str().unwrap().to_string())
        .unwrap();
    let qa_direct = wait_conv(&s, "qa", &qa, "live")["terminal"].as_str().unwrap().to_string();
    assert_eq!(as_err(&s, Some(&qa_direct), &["item", "cancel", &id, "--reason", "dup"]), (1, "not_yours".into()));
    let r = as_(&s, &direct, &["item", "cancel", &id, "--reason", "dup"]);
    assert_eq!(r["item"]["status"], "cancelled");
}
