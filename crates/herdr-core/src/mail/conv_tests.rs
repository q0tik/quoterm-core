use super::super::{Notify, OWNER, Send};
use super::*;
use std::collections::BTreeMap;

fn open(book: &mut Book, bot: &str, kind: &str) -> String {
    let route = ThreadRoute { bot: bot.into(), kind: kind.into(), ..Default::default() };
    let (t, change) = book.open(&route, 1);
    book.apply(change);
    t.id
}

fn send(book: &mut Book, from: &str, to: &str, within: Option<&str>) -> Message {
    let s = Send { from, to, text: "x", within, labels: BTreeMap::new(), new: false };
    let (m, change) = book.send(s, 1).unwrap();
    book.apply(change);
    m
}

#[test]
fn a_routines_answer_reaches_the_owner_as_its_notify_says() {
    let cases = [
        (Some(Notify::Never), false, Stage::Read),
        (Some(Notify::Never), true, Stage::Read),
        (Some(Notify::Always), false, Stage::Delivered),
        (Some(Notify::Always), true, Stage::Delivered),
        (Some(Notify::Attention), false, Stage::Read),
        (Some(Notify::Attention), true, Stage::Delivered),
        (None, false, Stage::Read), // a routine's conversation: attention by default
    ];
    for (notify, attention, expected) in cases {
        let mut book = Book::default();
        let th = open(&mut book, "cto", "routine");
        let to = format!("bot:cto#{th}");
        let mut launch = send(&mut book, OWNER, &to, Some(&th));
        launch.notify = notify;
        launch.state = Stage::Delivered;
        book.apply(Change { messages: vec![launch.clone()], ..Default::default() });
        let (answer, _, change) = book.reply(&to, Some(&launch.id), "done", false, attention, 2).unwrap();
        assert_eq!(answer.state, expected, "{notify:?} attention={attention}");
        assert_eq!(answer.attention, attention);
        assert!(change.messages.iter().any(|m| m.id == answer.id && m.state == expected), "in the same change");
    }
}

#[test]
fn an_answer_outside_a_routine_reaches_the_owner_unread() {
    let mut book = Book::default();
    let th = open(&mut book, "cto", "task");
    let to = format!("bot:cto#{th}");
    let mut asked = send(&mut book, OWNER, &to, Some(&th));
    asked.state = Stage::Delivered;
    book.apply(Change { messages: vec![asked.clone()], ..Default::default() });
    let (answer, _, _) = book.reply(&to, Some(&asked.id), "done", false, false, 2).unwrap();
    assert_eq!(answer.state, Stage::Delivered);
}

#[test]
fn a_conversation_remembers_every_terminal_that_led_it() {
    let mut book = Book::default();
    let th = open(&mut book, "cto", "task");
    let t = book.thread(&th).unwrap();
    assert_eq!(
        (t.labels.get("bot").map(String::as_str), t.labels.get("kind").map(String::as_str)),
        (Some("cto"), Some("task"))
    );
    for terminal in ["t15", "t21"] {
        let change = book.bind(&th, terminal, 2);
        book.apply(change);
    }
    let t = book.thread(&th).unwrap();
    assert_eq!((t.terminal.as_deref(), t.terminals.clone()), (Some("t21"), vec!["t15".to_string(), "t21".into()]));
    let addr = format!("bot:cto#{th}");
    assert_eq!(book.conversation_of("t15"), Some(addr.clone()), "a past terminal too");
    assert_eq!(book.terminal_of(&addr), Some("t21"));
}

#[test]
fn sleeping_puts_unanswered_mail_back_and_keeps_how_to_continue() {
    let mut book = Book::default();
    let th = open(&mut book, "cto", "task");
    let addr = format!("bot:cto#{th}");
    let mut m = send(&mut book, OWNER, &addr, Some(&th));
    m.state = Stage::Delivered;
    m.attempts = 1;
    book.apply(Change { messages: vec![m.clone()], ..Default::default() });
    let change = book.bind(&th, "t21", 2);
    book.apply(change);
    let change = book.unbind(&th, Some("claude --resume x".into()), 3);
    book.apply(change);
    assert_eq!(book.message(&m.id).unwrap().state, Stage::Queued, "typed again on waking, with again");
    let t = book.thread(&th).unwrap();
    assert_eq!((t.terminal.as_deref(), t.resume.as_deref()), (None, Some("claude --resume x")));
    let (_, threads) = book.list(&super::super::Filter { thread: Some(th.clone()), ..Default::default() });
    assert_eq!(threads[0].resume, None, "never listed");
}
