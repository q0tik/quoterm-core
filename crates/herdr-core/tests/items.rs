#![cfg(unix)]
//! Items end to end: real terminals, fake agents that report status, the owner
//! as any caller outside a terminal.
mod common;

use common::*;
use serde_json::Value;

/// A fake agent: reports idle, prints each line it gets, working while it does.
const AGENT: &str =
    "stty -echo; r state=idle; while read -r l; do r state=working; echo \"got:$l\"; r state=idle; done";

fn session() -> Session {
    let mut s = Session::new();
    s.env.push(("QC_QUIET_MS".into(), "100".into()));
    s.env.push(("QC_STARTED_MS".into(), "1000".into()));
    s
}

fn agent(s: &Session, extra: &[&str]) -> String {
    let t = run(s, &[extra, &["sh", "-c", &script(s, AGENT)]].concat());
    wait_until("agent reports", || get(s, &t)["status"]["state"] == "idle");
    t
}

/// `qc --json <args>` as the program in terminal `t` would call it.
fn as_(s: &Session, t: &str, args: &[&str]) -> Value {
    let out = s.cmd().env("QC_TERMINAL_ID", t).args([&["--json"], args].concat()).output().unwrap();
    assert!(out.status.success(), "{t}: qc {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The owner: exit code and JSON error of a call that must fail.
fn refused(s: &Session, args: &[&str]) -> (i32, String) {
    let (code, e) = s.err(&[&["--json"], args].concat());
    (code, e["error"]["kind"].as_str().unwrap_or_default().to_string())
}

/// An item with one question from agent `t`: (item, its version).
fn asked(s: &Session, t: &str, ask: &[&str]) -> String {
    let id = as_(s, t, &["item", "add", "--title", "Pick a name", "--status", "in-progress"])["item"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = as_(s, t, &[&["item", "ask", &id], ask].concat());
    assert_eq!(r["item"]["status"], "needs-you");
    id
}

fn show(s: &Session, id: &str) -> Value {
    s.json(&["item", "show", id])
}

/// The mail of an owner's write (its first event), as `show` has it now.
fn mail(s: &Session, id: &str, write: &str) -> Value {
    let events = show(s, id)["events"].clone();
    events.as_array().unwrap().iter().find(|e| e["id"] == write).unwrap()["mail"].clone()
}

fn wait_mail(s: &Session, id: &str, write: &str, want: &str) {
    wait_until(&format!("{write} mail {want}"), || mail(s, id, write)["state"] == want);
}

/// How many envelopes of item `id` `t` shows now.
fn envelopes(s: &Session, t: &str, id: &str) -> usize {
    text(s, t).matches(&format!("item=\"{id}\"")).count()
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(1500));
}

fn journal(s: &Session) -> String {
    std::fs::read_to_string(s.root.join("state/quoterm-core/test/items.jsonl")).unwrap()
}

#[test]
fn e1_asked_answered_typed_once_acked_and_done() {
    let s = session();
    let t = agent(&s, &[]);
    let id = asked(&s, &t, &["--ask", "Which name?", "--option", "A", "--option", "B | shorter", "--recommended", "2"]);
    let q = &show(&s, &id)["item"]["questions"][0];
    assert_eq!(
        (q["id"].as_str(), q["options"][1]["detail"].as_str(), q["recommended"].as_u64()),
        (Some("q1"), Some("shorter"), Some(2))
    );
    // The owner: no QC_TERMINAL_ID.
    let r = s.json(&["item", "answer", &id, "--question", "q1", "--pick", "2"]);
    assert_eq!((r["duplicate"].as_bool(), r["item"]["status"].as_str()), (Some(false), Some("in-progress")));
    let write = r["events"][0]["id"].as_str().unwrap().to_string();
    let m = r["mail"]["id"].as_str().unwrap().to_string();
    wait_mail(&s, &id, &write, "delivered");
    let shown = text(&s, &t);
    assert!(
        shown.contains(&format!(
            "got:<qc mail=\"{m}\" from=\"owner\" thread=\"th1\" item=\"{id}\" show=\"qc item show {id}\" ack=\"qc mail ack {m}\">{id} \"Pick a name\": the owner answered."
        )),
        "{shown}"
    );
    assert!(shown.contains("got:q1 Which name? → 2. B"), "{shown}");
    assert_eq!(envelopes(&s, &t, &id), 1);
    // Reading the item marks nothing read; only the ack does.
    as_(&s, &t, &["item", "show", &id]);
    assert_eq!(mail(&s, &id, &write)["state"], "delivered");
    as_(&s, &t, &["mail", "ack", &m]);
    assert_eq!(mail(&s, &id, &write)["state"], "read");
    let r = as_(&s, &t, &["item", "done", &id, "--note", "B"]);
    assert_eq!(
        (r["item"]["status"].as_str(), r["item"]["note"].as_str(), r["mail"].is_null()),
        (Some("done"), Some("B"), true)
    );
    pause();
    assert_eq!(envelopes(&s, &t, &id), 1, "the agent's own writes send nothing");
    // Items' mail is the item's: not in mail ls, but in its thread's history.
    assert!(s.json(&["mail", "ls", "--all"])["messages"].as_array().unwrap().is_empty());
    assert_eq!(s.json(&["mail", "ls", "--thread", "th1"])["messages"][0]["item"], id.as_str());
}

#[test]
fn e2_two_of_three_answered_in_one_mail_a_repeat_is_a_duplicate_and_a_mix_is_refused() {
    let s = session();
    let t = agent(&s, &[]);
    let three = [
        "--ask",
        "Merge now?",
        "--option",
        "Yes",
        "--option",
        "No",
        "--ask",
        "Tag?",
        "--option",
        "1.4",
        "--option",
        "1.4.0",
        "--recommended",
        "1",
        "--ask",
        "Notes?",
    ];
    let id = asked(&s, &t, &three);
    let qs = show(&s, &id)["item"]["questions"].clone();
    assert_eq!(
        (qs[0]["recommended"].is_null(), qs[1]["recommended"].as_u64(), qs[2]["options"].as_array().unwrap().len()),
        (true, Some(1), 0)
    );
    let two = [
        "item",
        "answer",
        &id,
        "--question",
        "q1",
        "--pick",
        "1",
        "--question",
        "q2",
        "--pick",
        "2",
        "--text",
        "for npm",
    ];
    let r = s.json(&two);
    assert_eq!(r["item"]["status"], "needs-you");
    let (write, m) =
        (r["events"][0]["id"].as_str().unwrap().to_string(), r["mail"]["id"].as_str().unwrap().to_string());
    wait_mail(&s, &id, &write, "delivered");
    let shown = text(&s, &t);
    for line in ["got:q1 Merge now? → 1. Yes", "got:q2 Tag? → 2. 1.4.0 — \"for npm\"", "Still open: q3.</qc>"] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
    assert_eq!(envelopes(&s, &t, &id), 1, "one mail for both");
    let version = show(&s, &id)["item"]["version"].clone();
    let again = s.json(&two);
    assert_eq!((again["duplicate"].as_bool(), again["events"].as_array().unwrap().len()), (Some(true), 0));
    assert_eq!(again["mail"]["id"], m.as_str());
    assert_eq!(
        refused(&s, &["item", "answer", &id, "--question", "q1", "--pick", "1", "--question", "q3", "--text", "x"]),
        (1, "answered".into())
    );
    assert_eq!(show(&s, &id)["item"]["version"], version, "nothing written");
    pause();
    assert_eq!(envelopes(&s, &t, &id), 1);
}

#[test]
fn e3_a_restarted_agent_gets_the_answer_once_more_until_it_acks() {
    let s = session();
    let program = executable(&s, &format!("#!/bin/sh\n{}", script(&s, AGENT)));
    let config = s.root.join("config/quoterm-core/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, format!("shell = [{program:?}]")).unwrap();
    let t = agent(&s, &["--keep"]);
    let id = asked(&s, &t, &["--ask", "Go?", "--option", "Yes", "--option", "No"]);
    let r = s.json(&["item", "answer", &id, "--question", "q1", "--pick", "1"]);
    let write = r["events"][0]["id"].as_str().unwrap().to_string();
    let m = r["mail"]["id"].as_str().unwrap().to_string();
    wait_mail(&s, &id, &write, "delivered");
    assert_eq!(envelopes(&s, &t, &id), 1);
    // The agent writes in the item before acking: the mail stays unread.
    as_(&s, &t, &["item", "comment", &id, "--text", "on it"]);
    assert_eq!(mail(&s, &id, &write)["state"], "delivered");
    let restart = |s: &Session| {
        let old = get(s, &t)["pid"].as_i64().unwrap();
        unsafe { libc::kill(old as i32, libc::SIGKILL) };
        wait_until("its next program reports", || {
            let now = get(s, &t);
            now["pid"].as_i64().is_some_and(|p| p != old) && now["status"]["state"] == "idle"
        });
    };
    restart(&s);
    wait_until("typed into the new program", || envelopes(&s, &t, &id) == 1);
    assert!(text(&s, &t).contains("again=\"2\""));
    pause();
    assert_eq!(envelopes(&s, &t, &id), 1, "once into the new program");
    as_(&s, &t, &["mail", "ack", &m]);
    restart(&s);
    pause();
    assert_eq!(envelopes(&s, &t, &id), 0, "read: never again");
    assert_eq!(mail(&s, &id, &write)["attempts"], 2);
}

#[test]
fn e4_a_crash_between_the_write_and_its_mail_sends_it_once_as_written() {
    let mut s = session();
    let trigger = s.root.join("crash");
    s.env.push(("QC_ITEMS_CRASH_AFTER_WRITE".into(), trigger.display().to_string()));
    let t = agent(&s, &[]);
    let id = asked(&s, &t, &["--ask", "Go?", "--option", "Yes", "--option", "No"]);
    let core = s.json(&["server", "status"])["pid"].as_i64().unwrap();
    std::fs::write(&trigger, "").unwrap();
    let out = s.hc(&["--json", "item", "answer", &id, "--question", "q1", "--pick", "2"]);
    assert!(!out.status.success(), "the core died before answering");
    wait_until("core died after the write", || !pid_alive(core));
    // The core may be up again already (its outbox ran first): the answer is the last write.
    let line = journal(&s).lines().rfind(|l| l.starts_with("{\"write\"")).unwrap().to_string();
    let written: Value = serde_json::from_str(&line).unwrap();
    let (write, decided) = (written["write"]["id"].as_str().unwrap().to_string(), written["write"]["mail"].clone());
    assert_eq!(decided["to"], t.as_str());
    // The next call starts a core: its outbox sends the mail before taking calls.
    let shown = mail(&s, &id, &write);
    assert!(["queued", "delivering", "delivered"].contains(&shown["state"].as_str().unwrap()), "{shown}");
    let m = shown["id"].as_str().unwrap().to_string();
    wait_mail(&s, &id, &write, "delivered");
    let sent = s.json(&["mail", "ls", "--thread", "th1"])["messages"].clone();
    assert_eq!(sent.as_array().unwrap().len(), 1, "one mail");
    assert_eq!(sent[0]["text"], decided["text"], "byte for byte as written");
    assert!(
        journal(&s).contains(&format!("{{\"sent\":{{\"write\":\"{write}\",\"mail\":\"{m}\",\"thread\":\"th1\"}}}}"))
    );
    pause();
    assert_eq!(envelopes(&s, &t, &id), 1);
}

#[test]
fn e4_a_crash_after_the_mail_before_its_sent_line_keeps_one_mail() {
    let mut s = session();
    let trigger = s.root.join("crash");
    s.env.push(("QC_ITEMS_CRASH_AFTER_WRITE".into(), trigger.display().to_string()));
    let t = agent(&s, &[]);
    let id = asked(&s, &t, &["--ask", "Go?", "--option", "Yes", "--option", "No"]);
    let core = s.json(&["server", "status"])["pid"].as_i64().unwrap();
    std::fs::write(&trigger, "mail").unwrap();
    assert!(!s.hc(&["--json", "item", "answer", &id, "--question", "q1", "--pick", "1"]).status.success());
    wait_until("core died after the mail", || !pid_alive(core));
    // At start the outbox sends it again under its key: mail returns the message it made.
    let write = show(&s, &id)["events"].as_array().unwrap().iter().find(|e| e["kind"] == "answer").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_mail(&s, &id, &write, "delivered");
    let sent = s.json(&["mail", "ls", "--thread", "th1"])["messages"].clone();
    assert_eq!(sent.as_array().unwrap().len(), 1, "one mail: {sent}");
    let m = sent[0]["id"].as_str().unwrap();
    assert_eq!(mail(&s, &id, &write)["id"], m);
    assert_eq!(journal(&s).matches("{\"sent\"").count(), 1);
    pause();
    assert_eq!(envelopes(&s, &t, &id), 1, "typed once");
}

#[test]
fn e6_an_agent_gone_takes_no_answer_and_mail_it_left_comes_back() {
    let s = session();
    let t = agent(&s, &[]);
    let id = asked(&s, &t, &["--ask", "Go?", "--option", "Yes"]);
    s.json(&["kill", &t]);
    s.json(&["rm", &t]);
    let version = show(&s, &id)["item"]["version"].clone();
    assert_eq!(refused(&s, &["item", "answer", &id, "--question", "q1", "--pick", "1"]), (11, "finished".into()));
    assert_eq!(show(&s, &id)["item"]["version"], version, "nothing written");
    let r = s.json(&["item", "comment", &id, "--text", "for the record"]);
    assert_eq!(r["mail"]["state"], "none");
    assert_eq!(r["mail"]["why"], format!("{t} was removed"));
    assert_eq!(r["item"]["agent"]["live"], false);
    // Gone after the owner wrote: the mail bounces, the item shows it, no notice.
    let blocked = run(&s, &["sh", "-c", &script(&s, "stty -echo; r state=blocked; sleep 100")]);
    wait_until("it reports", || get(&s, &blocked)["status"]["state"] == "blocked");
    let other = as_(&s, &blocked, &["item", "add", "--title", "Waits"])["item"]["id"].as_str().unwrap().to_string();
    let r = s.json(&["item", "comment", &other, "--text", "are you there?"]);
    assert_eq!(r["mail"]["state"], "queued");
    s.json(&["kill", &blocked]);
    s.json(&["rm", &blocked]);
    let write = r["events"][0]["id"].as_str().unwrap().to_string();
    wait_mail(&s, &other, &write, "bounced");
    let ls = s.json(&["item", "ls"])["items"].clone();
    let row = ls.as_array().unwrap().iter().find(|i| i["id"] == other.as_str()).unwrap().clone();
    assert_eq!((row["returned"].as_bool(), row["agent"]["live"].as_bool()), (Some(true), Some(false)));
    let gone = ls.as_array().unwrap().iter().find(|i| i["id"] == id.as_str()).unwrap().clone();
    assert_eq!(gone["returned"], false, "never sent is not returned");
    assert!(s.json(&["mail", "ls", "--mailbox", "owner"])["messages"].as_array().unwrap().is_empty());
}

#[test]
fn e8_two_writers_at_one_version_one_wins_one_conflicts() {
    let s = session();
    let t = agent(&s, &[]);
    let id = as_(&s, &t, &["item", "add", "--title", "Race"])["item"]["id"].as_str().unwrap().to_string();
    let before = journal(&s).lines().count();
    let mut runs = Vec::new();
    for n in 0..2 {
        let mut cmd = s.cmd();
        cmd.args(["--json", "item", "comment", &id, "--text", &format!("writer {n}"), "--expected-version", "1"]);
        runs.push(std::thread::spawn(move || cmd.output().unwrap().status.code()));
    }
    let mut codes: Vec<_> = runs.into_iter().map(|r| r.join().unwrap()).collect();
    codes.sort();
    assert_eq!(codes, [Some(0), Some(12)]);
    let journal = journal(&s);
    let added: Vec<&str> = journal.lines().skip(before).filter(|l| l.starts_with("{\"write\"")).collect();
    assert_eq!(added.len(), 1, "one write: {journal}");
    assert_eq!(show(&s, &id)["item"]["version"], 2);
}

#[test]
fn item_help_says_how_to_ask_and_where_the_answer_comes() {
    let s = Session::new();
    let help = String::from_utf8(s.hc(&["item", "--help"]).stdout).unwrap();
    for rule in [
        "Ask the owner with `qc item ask`, never as text on your screen",
        "comes back to you as mail, in this terminal",
        "then run the `ack` command: only that marks",
    ] {
        assert!(help.contains(rule), "{rule}: {help}");
    }
    let skill = String::from_utf8(s.hc(&["--skill"]).stdout).unwrap();
    assert!(skill.contains("`qc item --help` has the rest"), "the manual points to it");
}
