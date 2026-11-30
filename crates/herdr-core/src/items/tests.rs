use super::store::{Journal, Record};
use super::types::*;
use super::*;
use crate::mail::OWNER;
use crate::rpc::RpcError;

fn here(_: &str) -> Option<String> {
    None
}

fn finished(agent: &str) -> Option<String> {
    Some(format!("{agent} has finished"))
}

/// Applies a write decided against the same book.
macro_rules! take {
    ($book:ident, $w:expr) => {{
        let w: Write = $w;
        $book.apply(&w);
        w
    }};
}

fn take(book: &mut Book, w: Write) -> Write {
    book.apply(&w);
    w
}

fn add(book: &mut Book, agent: &str) -> String {
    let to = Adding { agent: agent.into(), terminal: Some(agent.into()), ..Default::default() };
    let p = ItemAddParams { title: "Release 1.4".into(), done_means: Some("v1.4 tagged".into()), ..Default::default() };
    let w = take(book, book.add(agent, &to, &p, 1).unwrap());
    w.events[0].item.clone()
}

fn asked(prompt: &str, options: &[&str]) -> Asked {
    let options = options.iter().map(|o| Choice { label: (*o).into(), detail: None }).collect();
    Asked { prompt: prompt.into(), options, recommended: None }
}

fn ask(book: &mut Book, by: &str, id: &str, questions: Vec<Asked>, replace: bool) -> Result<Write, RpcError> {
    let p = ItemAskParams { id: id.into(), questions, replace, ..Default::default() };
    book.ask(by, &p, 2).map(|w| take(book, w))
}

fn answers(id: &str, a: &[(&str, &[u32], Option<&str>)]) -> ItemAnswerParams {
    let answers = a.iter().map(|(q, pick, text)| Answer {
        question: (*q).into(),
        pick: pick.to_vec(),
        text: text.map(String::from),
    });
    ItemAnswerParams { id: id.into(), answers: answers.collect(), ..Default::default() }
}

fn answer(book: &mut Book, id: &str, a: &[(&str, &[u32], Option<&str>)]) -> Result<Answered, RpcError> {
    let r = book.answer(OWNER, &answers(id, a), 3, &here)?;
    if let Answered::Write(w) = &r {
        book.apply(w);
    }
    Ok(r)
}

fn kind(r: Result<impl std::fmt::Debug, RpcError>) -> String {
    r.expect_err("refused").kind
}

fn set(book: &Book, by: &str, id: &str, f: impl FnOnce(&mut ItemSetParams)) -> Result<Write, RpcError> {
    let mut p = ItemSetParams { id: id.into(), ..Default::default() };
    f(&mut p);
    book.set(by, &p, 2)
}

fn comment(book: &Book, by: &str, id: &str, text: &str) -> Result<Write, RpcError> {
    let p = ItemCommentParams { id: id.into(), text: text.into(), ..Default::default() };
    book.comment(by, &p, 2, &here)
}

fn line(book: &Book, id: &str) -> String {
    let item = book.item(id).unwrap();
    text::line(item, &book.event(id, &item.last_event).unwrap().event)
}

#[test]
fn u1_events_fold_into_the_item_and_its_last_event() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    assert_eq!((id.as_str(), book.item(&id).unwrap().version), ("i1", 1));
    assert_eq!(line(&book, &id), "Release 1.4");
    take!(book, comment(&book, "t7", &id, "\n  Report attached\nsecond line").unwrap());
    assert_eq!(line(&book, &id), "Report attached");
    ask(&mut book, "t7", &id, vec![asked("Merge without the review?", &["Merge now", "Wait for Monday"])], false)
        .unwrap();
    let item = book.item(&id).unwrap();
    assert_eq!((item.version, item.status, item.questions.len()), (4, Status::NeedsYou, 1));
    // The status change the ask made is not what the list shows.
    assert_eq!(line(&book, &id), "Merge without the review?");
    answer(&mut book, &id, &[("q1", &[2], None)]).unwrap();
    let item = book.item(&id).unwrap();
    assert_eq!((item.version, item.status), (6, Status::InProgress));
    assert_eq!(item.questions[0].state, QuestionState::Answered);
    assert_eq!(line(&book, &id), "q1 → Wait for Monday");
    assert_eq!(item.last_event, "e5");
    let w = book
        .close("t7", &Close { id: &id, to: Status::Done, why: Some("Merged Monday"), expected: None }, 4, &here)
        .unwrap();
    take!(book, w);
    assert_eq!(line(&book, &id), "→ done: Merged Monday");
    assert!(book.item(&id).unwrap().closed_ms.is_some());
}

#[test]
fn u2_status_changes_take_what_they_need() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    let to = |s: &'static str| move |p: &mut ItemSetParams| p.status = Some(s.into());
    assert_eq!(kind(set(&book, "t7", &id, to("waiting"))), "invalid_params");
    assert_eq!(kind(set(&book, "t7", &id, to("cancelled"))), "invalid_params");
    assert_eq!(kind(set(&book, "t7", &id, to("needs-you"))), "invalid_params");
    assert_eq!(kind(set(&book, "t7", &id, to("sleeping"))), "invalid_params");
    assert_eq!(kind(set(&book, "t7", &id, |p| p.note = Some("x".into()))), "invalid_params");
    let w = set(&book, "t7", &id, |p| (p.status, p.note) = (Some("waiting".into()), Some("CI".into()))).unwrap();
    take!(book, w);
    assert_eq!(book.item(&id).unwrap().note.as_deref(), Some("CI"));
    let w = set(&book, "t7", &id, |p| (p.status, p.comment) = (Some("needs-you".into()), Some("look".into()))).unwrap();
    assert_eq!(w.events.iter().map(|e| e.what.kind()).collect::<Vec<_>>(), ["comment", "status"]);
    // The owner closes or cancels, nothing else.
    assert_eq!(kind(set(&book, OWNER, &id, to("in-progress"))), "not_an_agent");
    assert!(book.close(OWNER, &Close { id: &id, to: Status::Cancelled, why: None, expected: None }, 2, &here).is_err());
    let w = book
        .close(OWNER, &Close { id: &id, to: Status::Cancelled, why: Some("Not needed"), expected: None }, 2, &here)
        .unwrap();
    assert!(matches!(&w.events[0].what, What::Status { to: Status::Cancelled, cause, .. } if cause == "cancel"));
    // Nothing changed: nothing written, `canceled` is the same word.
    let w = set(&book, "t7", &id, |p| (p.status, p.note) = (Some("waiting".into()), Some("CI".into()))).unwrap();
    assert!(w.events.is_empty());
    assert_eq!(Status::parse("canceled"), Some(Status::Cancelled));
    let to = Adding { agent: "t7".into(), ..Default::default() };
    let p = ItemAddParams { title: "x".into(), status: Some("done".into()), ..Default::default() };
    assert_eq!(kind(book.add("t7", &to, &p, 1)), "invalid_params");
}

#[test]
fn u3_ask_keeps_its_limits_and_old_questions_unless_replaced() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![], false)), "usage");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked("q", &[]); 6], false)), "invalid_params");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked("q", &["o"; 9])], false)), "invalid_params");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked(&"x".repeat(501), &[])], false)), "invalid_params");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked("two\nlines", &[])], false)), "invalid_params");
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked("q", &[&"x".repeat(151)])], false)), "invalid_params");
    let mut detail = asked("q", &["o"]);
    detail.options[0].detail = Some("d".repeat(501));
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![detail], false)), "invalid_params");
    let mut rec = asked("q", &["a", "b"]);
    rec.recommended = Some(3);
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![rec], false)), "invalid_params");
    assert_eq!(book.item(&id).unwrap().version, 1, "nothing refused was written");
    ask(&mut book, "t7", &id, vec![asked("A?", &["a", "b"]), asked("B?", &[])], false).unwrap();
    ask(&mut book, "t7", &id, vec![asked("C?", &[])], false).unwrap();
    let open: Vec<&str> = book.item(&id).unwrap().open_questions().map(|q| q.id.as_str()).collect();
    assert_eq!(open, ["q1", "q2", "q3"]);
    answer(&mut book, &id, &[("q1", &[1], None)]).unwrap();
    let w = ask(&mut book, "t7", &id, vec![asked("D?", &[])], true).unwrap();
    assert!(matches!(&w.events[0].what, What::Ask { withdrew, .. } if withdrew == &["q2", "q3"]));
    let item = book.item(&id).unwrap();
    let states: Vec<_> = item.questions.iter().map(|q| q.state).collect();
    use QuestionState::*;
    assert_eq!(states, [Answered, Withdrawn, Withdrawn, Open]);
    assert_eq!(item.question("q2").unwrap().withdrawn.as_ref().unwrap().why, "replaced");
}

#[test]
fn u4_answers_are_checked_in_order_and_a_repeat_is_a_duplicate() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    ask(&mut book, "t7", &id, vec![asked("A?", &["a", "b"]), asked("B?", &["x", "y"]), asked("C?", &[])], false)
        .unwrap();
    let owner = |book: &Book, a: &[(&str, &[u32], Option<&str>)], v: Option<u32>| {
        let mut p = answers(&id, a);
        p.expected_version = v;
        book.answer(OWNER, &p, 3, &here)
    };
    assert_eq!(kind(book.answer("t7", &answers(&id, &[("q1", &[1], None)]), 3, &here)), "owner_only");
    assert_eq!(kind(owner(&book, &[("q9", &[1], None)], None)), "not_found");
    assert_eq!(kind(owner(&book, &[("q1", &[3], None)], None)), "invalid_params");
    assert_eq!(kind(owner(&book, &[("q1", &[1, 2], None)], None)), "invalid_params");
    assert_eq!(kind(owner(&book, &[("q1", &[], None)], None)), "invalid_params");
    assert_eq!(kind(owner(&book, &[("q3", &[1], None)], None)), "invalid_params", "no options: text only");
    assert_eq!(kind(owner(&book, &[("q1", &[1], None)], Some(2))), "conflict");
    assert_eq!(kind(book.answer(OWNER, &answers(&id, &[("q1", &[1], None)]), 3, &finished)), "finished");
    assert_eq!(book.item(&id).unwrap().version, 3);
    // Two of three: one write, still needs the owner.
    let Answered::Write(w) = answer(&mut book, &id, &[("q1", &[1], None), ("q2", &[2], Some("but later"))]).unwrap()
    else {
        panic!("written")
    };
    assert_eq!(book.item(&id).unwrap().status, Status::NeedsYou);
    // The same again, even at an old version: a duplicate naming that write.
    let r = owner(&book, &[("q1", &[1], None), ("q2", &[2], None)], Some(1)).unwrap();
    assert!(matches!(r, Answered::Duplicate(ref at) if *at == w.id));
    // Answered next to open: refused, nothing written.
    let e = owner(&book, &[("q1", &[1], None), ("q3", &[], Some("x"))], None).unwrap_err();
    assert_eq!((e.kind.as_str(), e.hint.as_str()), ("answered", "send only the open ones: q3"));
    // The last one turns it back in progress.
    answer(&mut book, &id, &[("q3", &[], Some("nothing"))]).unwrap();
    assert_eq!(book.item(&id).unwrap().status, Status::InProgress);
    ask(&mut book, "t7", &id, vec![asked("D?", &[])], true).unwrap();
    ask(&mut book, "t7", &id, vec![asked("E?", &[])], true).unwrap();
    assert_eq!(kind(owner(&book, &[("q4", &[], Some("x"))], None)), "withdrawn");
    let w = book.close("t7", &Close { id: &id, to: Status::Done, why: None, expected: None }, 4, &here).unwrap();
    take!(book, w);
    assert_eq!(kind(owner(&book, &[("q5", &[], Some("x"))], None)), "closed");
}

#[test]
fn u5_a_stale_version_is_a_conflict_and_writes_nothing() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    take!(book, comment(&book, OWNER, &id, "stop, wait for legal").unwrap());
    let e = book.close("t7", &Close { id: &id, to: Status::Done, why: None, expected: Some(1) }, 3, &here).unwrap_err();
    assert_eq!(e.kind, "conflict");
    assert_eq!(e.message, "i1 is at version 2, not 1");
    assert!(e.hint.contains("--after e1"), "{}", e.hint);
    assert_eq!(crate::rpc::RpcError::new("conflict", "", "").exit_code(), 12);
    assert!(book.close("t7", &Close { id: &id, to: Status::Done, why: None, expected: Some(2) }, 3, &here).is_ok());
}

#[test]
fn u6_who_may_write_what() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    let to = Adding { agent: "t7".into(), ..Default::default() };
    let p = ItemAddParams { title: "x".into(), ..Default::default() };
    assert_eq!(kind(book.add(OWNER, &to, &p, 1)), "not_an_agent");
    let q = || vec![asked("A?", &[])];
    for by in ["t8", OWNER] {
        let want = if by == OWNER { "not_an_agent" } else { "not_yours" };
        assert_eq!(kind(set(&book, by, &id, |p| p.title = Some("y".into()))), want, "{by} set");
        assert_eq!(kind(ask(&mut book, by, &id, q(), false)), want, "{by} ask");
        let link = ItemLinkParams { id: id.clone(), refs: vec!["x".into()], ..Default::default() };
        assert_eq!(kind(book.link(by, &link, 2)), want, "{by} link");
    }
    assert_eq!(kind(comment(&book, "t8", &id, "x")), "not_yours");
    assert_eq!(
        kind(book.close("t8", &Close { id: &id, to: Status::Done, why: None, expected: None }, 2, &here)),
        "not_yours"
    );
    assert!(comment(&book, OWNER, &id, "x").is_ok());
    assert!(book.close(OWNER, &Close { id: &id, to: Status::Done, why: None, expected: None }, 2, &here).is_ok());
    // Its agent: all of it, but not the owner's answer.
    assert!(comment(&book, "t7", &id, "x").is_ok());
    ask(&mut book, "t7", &id, q(), false).unwrap();
    assert_eq!(kind(book.answer("t7", &answers(&id, &[("q1", &[], Some("x"))]), 3, &here)), "owner_only");
}

#[test]
fn u7_closing_withdraws_questions_and_a_closed_item_takes_comments_and_reopening() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    ask(&mut book, "t7", &id, vec![asked("A?", &[])], false).unwrap();
    let w = book
        .close(
            "t7",
            &Close { id: &id, to: Status::Cancelled, why: Some("Superseded by i15"), expected: None },
            3,
            &here,
        )
        .unwrap();
    assert!(matches!(&w.events[0].what, What::Status { withdrew, .. } if withdrew == &["q1"]));
    take!(book, w);
    let item = book.item(&id).unwrap();
    assert_eq!(item.questions[0].withdrawn.as_ref().unwrap().why, "closed");
    assert_eq!(item.note.as_deref(), Some("Superseded by i15"));
    assert_eq!(kind(ask(&mut book, "t7", &id, vec![asked("B?", &[])], false)), "closed");
    let link = ItemLinkParams { id: id.clone(), refs: vec!["x".into()], ..Default::default() };
    assert_eq!(kind(book.link("t7", &link, 4)), "closed");
    assert_eq!(kind(set(&book, "t7", &id, |p| p.title = Some("y".into()))), "closed");
    assert_eq!(
        kind(book.close("t7", &Close { id: &id, to: Status::Done, why: None, expected: None }, 4, &here)),
        "closed"
    );
    assert!(comment(&book, "t7", &id, "for the record").is_ok());
    let w = set(&book, "t7", &id, |p| (p.status, p.title) = (Some("in-progress".into()), Some("y".into()))).unwrap();
    assert!(matches!(&w.events[1].what, What::Status { cause, .. } if cause == "reopen"));
    take!(book, w);
    let item = book.item(&id).unwrap();
    assert_eq!((item.status, item.closed_ms, item.title.as_str()), (Status::InProgress, None, "y"));
}

#[test]
fn u8_only_the_owners_writes_carry_mail_fixed_in_the_write() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    assert!(comment(&book, "t7", &id, "mine").unwrap().mail.is_none());
    ask(
        &mut book,
        "t7",
        &id,
        vec![asked("Merge without the review?", &["Merge now", "Wait"]), asked("Tag?", &[])],
        false,
    )
    .unwrap();
    let Answered::Write(w) = answer(&mut book, &id, &[("q1", &[2], Some("after CI"))]).unwrap() else { panic!() };
    let mail = w.mail.unwrap();
    assert_eq!(mail.to, "t7");
    assert_eq!(
        mail.text,
        "i1 \"Release 1.4\": the owner answered.\nq1 Merge without the review? → 2. Wait — \"after CI\"\nStatus: needs-you, version 4. Still open: q2."
    );
    let Answered::Write(w) = answer(&mut book, &id, &[("q2", &[], Some("1.4"))]).unwrap() else { panic!() };
    assert!(w.mail.unwrap().text.ends_with("Status: in-progress, version 6. Nothing else is open."));
    let long = comment(&book, OWNER, &id, &"x".repeat(3000)).unwrap().mail.unwrap().text;
    assert!(long.contains("… (read all: hc item show i1)") && long.len() < 2200, "{}", long.len());
    // Its agent gone: written for the record, no mail, why in the same line.
    let w = book.comment(
        OWNER,
        &ItemCommentParams { id: id.clone(), text: "x".into(), ..Default::default() },
        2,
        &finished,
    );
    let w = w.unwrap();
    assert_eq!((w.mail, w.sent.unwrap().why.as_deref()), (None, Some("t7 has finished")));
    let w = book
        .close(OWNER, &Close { id: &id, to: Status::Cancelled, why: Some("Not needed"), expected: None }, 2, &here)
        .unwrap();
    assert!(w.mail.unwrap().text.starts_with("i1 \"Release 1.4\": the owner cancelled it: Not needed."));
}

fn journal(name: &str) -> std::path::PathBuf {
    let dir = crate::test_tmp().join(format!("hc-items-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("items.jsonl")
}

fn replay(path: &std::path::Path) -> (Journal, Book) {
    let (j, records) = Journal::open(path).unwrap();
    let mut book = Book::default();
    for r in records {
        match r {
            Record::Write(w) => book.apply(&w),
            Record::Sent(s) => book.sent(&s),
        }
    }
    (j, book)
}

#[test]
fn u9_the_journal_replays_whole_writes_and_skips_a_cut_one_whole() {
    let path = journal("u9");
    let (mut j, _) = Journal::open(&path).unwrap();
    let mut book = Book::default();
    let to = Adding { agent: "t7".into(), ..Default::default() };
    let p = ItemAddParams { title: "Release".into(), ..Default::default() };
    let mut save = |book: &mut Book, w: Write| {
        j.append(&Record::Write(Box::new(w.clone()))).unwrap();
        book.apply(&w);
    };
    let w = book.add("t7", &to, &p, 1).unwrap();
    save(&mut book, w);
    let q = ItemAskParams { id: "i1".into(), questions: vec![asked("A?", &["a"])], ..Default::default() };
    let w = book.ask("t7", &q, 2).unwrap();
    save(&mut book, w);
    let (_, again) = replay(&path);
    assert_eq!(again.item("i1"), book.item("i1"), "the same item, questions and all");
    let Answered::Write(w) = book.answer(OWNER, &answers("i1", &[("q1", &[1], None)]), 3, &here).unwrap() else {
        panic!()
    };
    assert_eq!(w.events.len(), 2, "answer and status in one write");
    let line = serde_json::to_string(&Record::Write(w)).unwrap();
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&line[..line.len() / 2]);
    std::fs::write(&path, &text).unwrap();
    let (mut j, again) = replay(&path);
    let item = again.item("i1").unwrap();
    assert_eq!((item.version, item.status), (3, Status::NeedsYou), "neither the answer nor its status");
    // The next record starts on its own line.
    j.append(&Record::Sent(Sent { write: "e9".into(), ..Default::default() })).unwrap();
    assert_eq!(replay(&path).1.item("i1").unwrap().version, 3);
    assert!(std::fs::read_to_string(&path).unwrap().ends_with("\n{\"sent\":{\"write\":\"e9\",\"mail\":null}}\n"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn u10_owed_mail_is_the_one_decided_whatever_the_item_became() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    let w = take!(book, comment(&book, OWNER, &id, "use the staging DB").unwrap());
    let decided = w.mail.clone().unwrap();
    take!(book, set(&book, "t7", &id, |p| p.title = Some("Renamed".into())).unwrap());
    let w2 = take!(book, comment(&book, OWNER, &id, "and hurry").unwrap());
    assert_eq!(book.owed(), [(w.id.clone(), 1), (w2.id.clone(), 1)], "oldest first");
    let post = book.post(&w.id).unwrap();
    assert_eq!(post.mail.as_ref(), Some(&decided));
    assert!(decided.text.starts_with("i1 \"Release 1.4\""), "the title as it was");
    book.sent(&Sent { write: w.id.clone(), mail: Some("m3".into()), thread: Some("th2".into()), why: None });
    assert_eq!(book.owed(), [(w2.id.clone(), 1)]);
    assert_eq!(book.item(&id).unwrap().thread.as_deref(), Some("th2"), "the first mail sets the thread");
    book.sent(&Sent { write: w2.id, mail: Some("m4".into()), thread: Some("th9".into()), why: None });
    assert_eq!(book.item(&id).unwrap().thread.as_deref(), Some("th2"), "and it never changes");
    // A write whose agent was gone owes nothing.
    let w3 = book.comment(OWNER, &ItemCommentParams { id, text: "x".into(), ..Default::default() }, 2, &finished);
    take!(book, w3.unwrap());
    assert!(book.owed().is_empty());
}

#[test]
fn u11_mail_keeps_items_mail_to_the_item() {
    use crate::mail::{Book as Mail, Program, Seen, Send, Stage};
    use std::collections::{BTreeMap, HashSet};
    let mut mail = Mail::default();
    let send =
        || Send { from: OWNER, to: "t1", text: "i1 answered", within: None, labels: BTreeMap::new(), new: false };
    let (m, change) = mail.send_keyed(send(), "i1", "i1/e3", 1).unwrap();
    mail.apply(change);
    let (again, change) = mail.send_keyed(send(), "i1", "i1/e3", 2).unwrap();
    assert_eq!((again.id.as_str(), change.is_empty()), (m.id.as_str(), true), "the same key: the same message");
    let program = Program { pid: 9, started_ms: 9, front: 9, agent: 9, agent_started: 0 };
    let seen = |live| Seen { id: 1, address: "t1".into(), live, program: Some(program), not_ready: None };
    let plan = mail.plan(&[seen(true)], &HashSet::new(), &crate::mail::Bots::NONE, 3);
    mail.apply(plan.change);
    let (_, typed, _) = &plan.to_type[0];
    let envelope = crate::mail::envelope(typed, "owner");
    assert!(
        envelope.contains(r#"item="i1" show="hc item show i1" ack="hc mail ack m1">"#) && !envelope.contains("reply="),
        "{envelope}"
    );
    mail.apply(mail.typed(&m.id, program, 4));
    assert!(mail.open_for("t1").is_empty(), "an item's mail waits for no reply");
    // Owed again after a turn: it asks for the ack, as reply takes no item's mail.
    let nudged = crate::mail::Message { nudged_ms: Some(5), ..typed.clone() };
    let owed = crate::mail::envelope(&nudged, "owner");
    assert!(owed.contains(crate::mail::OWED_LINE_ITEM) && !owed.contains(crate::mail::OWED_LINE), "{owed}");
    let e = mail.reply("t1", Some(&m.id), "ok", false, false, 5).unwrap_err();
    assert!(e.hint.contains("hc item comment i1"), "{}", e.hint);
    let all = crate::mail::Filter::default();
    assert!(mail.list(&all).0.is_empty(), "hidden from mail ls");
    let thread = crate::mail::Filter { thread: Some(m.thread), ..Default::default() };
    assert_eq!(mail.list(&thread).0[0].item.as_deref(), Some("i1"), "shown in its thread");
    // Its agent gone: it bounces, and nobody gets a notice for it.
    let plan = mail.plan(&[seen(false)], &HashSet::new(), &crate::mail::Bots::NONE, 6);
    assert_eq!(plan.change.messages.len(), 1);
    assert_eq!(plan.change.messages[0].state, Stage::Bounced);
}

#[test]
fn u12_links_are_urls_or_text_and_kept_once() {
    let mut book = Book::default();
    let id = add(&mut book, "t7");
    assert_eq!(decide::link("https://x.dev/pr/7").unwrap().kind, "url");
    assert_eq!(decide::link("PR #7").unwrap().kind, "text");
    assert_eq!(kind(decide::link(&"p".repeat(201))), "invalid_params");
    assert!(decide::link(&format!("https://{}", "p".repeat(1990))).is_ok());
    let p = |refs: &[&str], remove| ItemLinkParams {
        id: id.clone(),
        refs: refs.iter().map(|r| r.to_string()).collect(),
        remove,
        ..Default::default()
    };
    take!(book, book.link("t7", &p(&["https://x.dev/pr/7", "PR #7", "PR #7"], false), 2).unwrap());
    assert_eq!(book.item(&id).unwrap().links.len(), 2);
    assert!(book.link("t7", &p(&["PR #7"], false), 3).unwrap().events.is_empty(), "already there: no event");
    take!(book, book.link("t7", &p(&["PR #7", "gone"], true), 3).unwrap());
    assert_eq!(book.item(&id).unwrap().links[0].kind, "url");
}

#[test]
fn ub1_a_bots_items_belong_to_every_conversation_of_that_bot() {
    let mut book = Book::default();
    let to = Adding { agent: "bot:cto#th13".into(), thread: Some("th13".into()), ..Default::default() };
    let p = ItemAddParams { title: "Audit".into(), ..Default::default() };
    let w = take!(book, book.add(OWNER, &to, &p, 1).unwrap());
    assert_eq!((w.events[0].by.as_str(), &w.mail, &w.sent), ("owner", &None, &None), "an add sends no mail");
    let id = w.events[0].item.clone();
    assert_eq!(book.item(&id).unwrap().thread.as_deref(), Some("th13"));
    // direct, another conversation of cto, may cancel it; another bot or agent may not.
    assert!(
        book.close(
            "bot:cto#th7",
            &Close { id: &id, to: Status::Cancelled, why: Some("dup"), expected: None },
            2,
            &here
        )
        .is_ok()
    );
    assert_eq!(
        kind(book.close(
            "bot:qa#th7",
            &Close { id: &id, to: Status::Cancelled, why: Some("dup"), expected: None },
            2,
            &here
        )),
        "not_yours"
    );
    assert_eq!(
        kind(book.close("t7", &Close { id: &id, to: Status::Cancelled, why: Some("dup"), expected: None }, 2, &here)),
        "not_yours"
    );
    // Who adds: --bot is the owner's, --in is no bot's.
    assert_eq!(kind(adder("t7", Some("cto"), None)), "owner_only");
    assert_eq!(kind(adder(OWNER, Some("cto"), Some("m42"))), "invalid_params");
    assert_eq!(kind(adder("bot:cto#th7", None, Some("m42"))), "invalid_params");
    assert_eq!(adder(OWNER, Some("cto"), None).unwrap(), Some("cto"));
    assert_eq!(adder("bot:cto#th7", None, None).unwrap(), Some("cto"));
    assert_eq!(adder("t7", None, Some("m42")).unwrap(), None);
    let to = Adding { agent: OWNER.into(), ..Default::default() };
    assert_eq!(kind(book.add(OWNER, &to, &p, 1)), "not_an_agent", "the owner without --bot");
    let f = Filter { agent: Some("bot:cto#".into()), closed_days: 7, ..Default::default() };
    assert_eq!(book.list(&f, 2).len(), 1);
}

#[test]
fn a_bots_item_waiting_a_day_for_the_owner_is_in_the_digest() {
    let mut book = Book::default();
    let day = 24 * 3600 * 1000;
    let to = |th: &str| Adding { agent: format!("bot:cto#{th}"), thread: Some(th.into()), ..Default::default() };
    let p = ItemAddParams { title: "Audit".into(), ..Default::default() };
    let old = take!(book, book.add(OWNER, &to("th13"), &p, 1).unwrap()).events[0].item.clone();
    let young = take!(book, book.add(OWNER, &to("th14"), &p, 1).unwrap()).events[0].item.clone();
    let ask = |id: &str| ItemAskParams { id: id.into(), questions: vec![asked("Go?", &[])], ..Default::default() };
    let w = book.ask("bot:cto#th13", &ask(&old), 10).unwrap();
    take(&mut book, w);
    let w = book.ask("bot:cto#th14", &ask(&young), 2 * day).unwrap();
    take(&mut book, w);
    add(&mut book, "t7");
    let mut digest = crate::owed::Digest {
        since_ms: day,
        bots: vec![crate::owed::DigestBot { bot: "qa".into(), forgotten: vec!["m3".into()], ..Default::default() }],
    };
    needs_you(&mut digest, &book);
    let bots: Vec<(&str, &[String])> = digest.bots.iter().map(|b| (b.bot.as_str(), b.needs_you.as_slice())).collect();
    assert_eq!(bots, [("cto", &["i1".to_string()][..]), ("qa", &[][..])], "only the one waiting more than a day");
}
