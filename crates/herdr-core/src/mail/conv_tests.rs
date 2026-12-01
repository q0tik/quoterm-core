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

const KNOWN: &dyn Fn(&str) -> bool = &|bot| bot == "cto" || bot == "qa";

fn route(book: &Book, from: &str, to: &str, within: Option<&str>, new: bool) -> Result<Routed, RpcError> {
    book.route(&Route { from, to, to_live: true, within, new }, KNOWN, 1)
}

/// Routes and sends, as the API does.
fn post(book: &mut Book, from: &str, to: &str, within: Option<&str>, new: bool) -> Result<Message, RpcError> {
    let r = route(book, from, to, within, new)?;
    let s = Send { from: &r.from, to: &r.to, text: "x", within: r.within.as_deref(), labels: BTreeMap::new(), new };
    let (m, change) = book.send_in(s, r.open, 1)?;
    book.apply(change);
    Ok(m)
}

fn bound(book: &mut Book, bot: &str, kind: &str, terminal: &str) -> String {
    let th = open(book, bot, kind);
    let change = book.bind(&th, terminal, 1);
    book.apply(change);
    format!("bot:{bot}#{th}")
}

#[test]
fn the_owner_writes_to_a_bot_in_its_direct_conversation() {
    let mut book = Book::default();
    let first = post(&mut book, OWNER, "bot:cto", None, false).unwrap();
    let direct = book.thread(&first.thread).unwrap().clone();
    assert_eq!((direct.bot.as_deref(), direct.kind.as_deref()), (Some("cto"), Some("direct")));
    assert_eq!(first.to, format!("bot:cto#{}", direct.id), "stored with its thread");
    assert_eq!(post(&mut book, OWNER, "bot:cto", None, false).unwrap().to, first.to, "the same one again");
    let mut archived = direct;
    archived.labels.insert("archived".into(), "1".into());
    book.apply(Change { threads: vec![archived], ..Default::default() });
    assert_ne!(post(&mut book, OWNER, "bot:cto", None, false).unwrap().to, first.to, "a restarted direct is new");
}

#[test]
fn an_agent_writing_to_a_bot_names_a_conversation_or_is_refused() {
    let mut book = Book::default();
    let err = route(&book, "t5", "bot:cto", None, false).unwrap_err();
    assert_eq!((err.kind.as_str(), err.exit_code()), ("no_conversation", 1));
    assert!(err.hint.contains("--new") && err.hint.contains("item add"), "{}", err.hint);
    assert_eq!(book.messages().count(), 0, "nothing kept");
    let asked = post(&mut book, "t5", "bot:cto", None, true).unwrap();
    let ask = book.thread(&asked.thread).unwrap();
    assert_eq!((ask.kind.as_deref(), ask.labels.get("from").map(String::as_str)), (Some("ask"), Some("t5")));
    assert_eq!(asked.to, ask.address().unwrap());
    let err = route(&book, "t5", "bot:nobody", None, true).unwrap_err();
    assert_eq!((err.kind.as_str(), err.exit_code()), ("not_found", 3));
    assert_eq!(route(&book, OWNER, "bot:cto#th99", None, false).unwrap_err().exit_code(), 3);
}

#[test]
fn mail_to_a_terminal_that_led_a_conversation_goes_to_the_conversation() {
    let mut book = Book::default();
    let task = bound(&mut book, "cto", "task", "t15");
    let th = parse(&task).unwrap().1.unwrap().to_string();
    let change = book.unbind(&th, None, 2);
    book.apply(change);
    // A worker reports to t15 after the conversation slept: no `finished`, it goes to the conversation.
    let r = book.route(&Route { from: "t20", to: "t15", to_live: false, within: None, new: false }, KNOWN, 3).unwrap();
    assert_eq!((r.to.as_str(), r.within.as_deref()), (task.as_str(), Some(th.as_str())));
    let err = book.route(&Route { from: "t20", to: "t16", to_live: false, within: None, new: false }, KNOWN, 3);
    assert_eq!(err.unwrap_err().kind, "finished", "a terminal that led none");
    // The conversation's terminal sends as the conversation, in its own thread.
    let change = book.bind(&th, "t21", 4);
    book.apply(change);
    let r = route(&book, "t21", "t20", None, false).unwrap();
    assert_eq!(
        (r.from.as_str(), r.within.as_deref()),
        (task.as_str(), Some(th.as_str())),
        "a worker gets the bot's thread"
    );
    assert_eq!(route(&book, "t21", "t20", None, true).unwrap().within, None, "--new: a new thread");
    assert_eq!(route(&book, "t9", "t20", None, false).unwrap().within, None, "plain mail as before");
}

#[test]
fn direct_is_the_owners_and_its_bots_alone() {
    let mut book = Book::default();
    let direct = bound(&mut book, "cto", "direct", "t15");
    let task = bound(&mut book, "cto", "task", "t16");
    let dth = parse(&direct).unwrap().1.unwrap().to_string();
    // A worker the bot ran from direct reports to t15: refused, with what to do instead.
    let err = route(&book, "t20", "t15", None, false).unwrap_err();
    assert_eq!(err.kind, "direct_owner_only");
    assert!(err.message.contains("t15") && err.hint.contains("qc send t15"), "{err:?}");
    assert_eq!(
        route(&book, &task, &direct, None, false).unwrap_err().kind,
        "direct_owner_only",
        "another conversation"
    );
    assert_eq!(
        route(&book, "t15", "t20", None, true).unwrap_err().kind,
        "direct_owner_only",
        "direct to a worker, --new too"
    );
    let err = route(&book, "t20", OWNER, Some(&dth), false).unwrap_err();
    assert_eq!(err.kind, "direct_owner_only", "joining direct's thread");
    assert!(route(&book, "t15", OWNER, None, false).is_ok(), "the bot to the owner");
    assert!(route(&book, OWNER, &direct, None, false).is_ok(), "the owner to the bot");
    let (notice, _) = book.notice(&direct, &dth, "m1 bounced", 2).unwrap();
    assert_eq!(notice.from, NOTICE, "the core's notices pass");
}

#[test]
fn a_task_answers_the_owner_in_itself_while_direct_waits() {
    let mut book = Book::default();
    let direct = bound(&mut book, "cto", "direct", "t15");
    let task = bound(&mut book, "cto", "task", "t16");
    let mut asked = post(&mut book, OWNER, "bot:cto", None, false).unwrap();
    asked.state = Stage::Delivered;
    book.apply(Change { messages: vec![asked], ..Default::default() });
    let report = post(&mut book, "t16", OWNER, None, false).unwrap();
    assert_eq!((report.from.as_str(), report.thread.as_str()), (task.as_str(), parse(&task).unwrap().1.unwrap()));
    assert_eq!(route(&book, "t15", OWNER, None, false).map(|r| r.from).unwrap(), direct);
    let in_direct = post(&mut book, "t15", OWNER, None, false).unwrap();
    assert_eq!(in_direct.thread, parse(&direct).unwrap().1.unwrap(), "direct answers in itself, its own thread");
    let err = route(&book, "t16", OWNER, None, true).unwrap_err();
    assert_eq!(err.kind, "own_conversation");
    assert!(route(&book, "t15", OWNER, None, true).is_ok(), "direct may start a new one with the owner");
}

#[test]
fn a_conversation_lists_its_thread_and_mail_to_or_from_it() {
    let mut book = Book::default();
    let qa = bound(&mut book, "qa", "task", "t4");
    let asked = post(&mut book, "t4", "bot:cto", None, true).unwrap();
    let cto = asked.to.clone();
    let answer = post(&mut book, &cto, &qa, Some(&asked.id), false).unwrap();
    let other = post(&mut book, OWNER, "t9", None, false).unwrap();
    let ids = |c: &str| {
        let f = super::super::Filter { conversation: Some(c.into()), ..Default::default() };
        book.list(&f).0.into_iter().map(|m| m.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(&qa), [asked.id.clone(), answer.id.clone()], "the asker sees both, in another thread");
    assert_eq!(ids(&cto), [asked.id, answer.id]);
    assert!(!ids(&qa).contains(&other.id));
}

fn seen(id: u32) -> super::super::Seen {
    let program = super::super::Program { pid: id, started_ms: 1, front: 0, agent: 0, agent_started: 0 };
    super::super::Seen { id, address: format!("t{id}"), live: true, program: Some(program), not_ready: None }
}

#[test]
fn conversation_mail_is_typed_only_into_its_terminal_and_waits_without_one() {
    let mut book = Book::default();
    let task = bound(&mut book, "cto", "task", "t21");
    let th = parse(&task).unwrap().1.unwrap().to_string();
    let m = post(&mut book, OWNER, &task, None, false).unwrap();
    let why = |_: &str| Some("bot_busy");
    let bots = super::super::Bots { known: KNOWN, why: &why };
    let plan = book.plan(&[seen(15), seen(21)], &Default::default(), &bots, 2);
    assert_eq!(plan.to_type.iter().map(|(t, m, _)| (*t, m.id.clone())).collect::<Vec<_>>(), [(21, m.id.clone())]);
    let change = book.unbind(&th, None, 3);
    book.apply(change);
    let plan = book.plan(&[seen(15), seen(21)], &Default::default(), &bots, 4);
    assert!(plan.to_type.is_empty(), "no terminal leads it: nothing typed anywhere");
    assert_eq!(plan.wake, std::slice::from_ref(&task), "it is woken");
    assert_eq!(plan.change.messages[0].why.as_deref(), Some("bot_busy"));
    book.apply(plan.change);
    let mut again = book.message(&m.id).unwrap().clone();
    again.attempts = 1;
    book.apply(Change { messages: vec![again], ..Default::default() });
    let plan = book.plan(&[], &Default::default(), &bots, 5);
    assert!(plan.wake.is_empty(), "mail it already had does not wake it");
    let gone = super::super::Bots { known: &|_| false, why: &|_| None };
    let plan = book.plan(&[], &Default::default(), &gone, 6);
    let bounced = plan.change.messages.iter().find(|x| x.id == m.id).unwrap();
    assert_eq!((bounced.state, bounced.why.as_deref()), (Stage::Bounced, Some("bot cto was removed")));
}

#[test]
fn the_owner_nudges_unanswered_mail_once_more() {
    let mut book = Book::default();
    let task = bound(&mut book, "cto", "task", "t21");
    let mut m = post(&mut book, OWNER, &task, None, false).unwrap();
    m.state = Stage::Delivered;
    m.forgotten_ms = Some(1);
    book.apply(Change { messages: vec![m.clone()], ..Default::default() });
    let (nudged, change) = book.nudge(&m.id, 5).unwrap();
    assert_eq!((nudged.state, nudged.nudged_ms, nudged.forgotten_ms), (Stage::Queued, Some(5), None));
    book.apply(change);
    assert!(super::super::envelope(&nudged, OWNER).contains(" owed=\"1\" "), "typed marked owed");
    assert!(super::super::envelope(&nudged, OWNER).contains(super::super::OWED_LINE));
    let answered = Message { state: Stage::Answered, ..m };
    book.apply(Change { messages: vec![answered.clone()], ..Default::default() });
    assert_eq!(book.nudge(&answered.id, 6).unwrap_err().kind, "invalid_params");
}

#[test]
fn the_cores_bot_labels_are_reserved() {
    let labels = |k: &str| BTreeMap::from([(k.to_string(), "x".to_string())]);
    for k in super::RESERVED {
        assert_eq!(super::reserved(&labels(k)).unwrap_err().kind, "reserved_label");
    }
    assert!(super::reserved(&labels("card")).is_ok());
}

#[test]
fn forgotten_mail_is_not_typed_again_until_the_owner_nudges_it() {
    let mut book = Book::default();
    let task = bound(&mut book, "cto", "task", "t21");
    let mut m = post(&mut book, OWNER, &task, None, false).unwrap();
    // Owed and forgotten, then put back in the queue when its conversation slept and woke.
    (m.attempts, m.owed_ms, m.forgotten_ms) = (2, Some(2), Some(3));
    book.apply(Change { messages: vec![m.clone()], ..Default::default() });
    let bots = super::super::Bots { known: KNOWN, why: &|_| None };
    let plan = book.plan(&[seen(21)], &Default::default(), &bots, 4);
    assert!(plan.to_type.is_empty(), "a wake must not type it again");
    assert_eq!(plan.change.messages[0].why.as_deref(), Some(super::super::FORGOTTEN));
    book.apply(plan.change);
    let (_, change) = book.nudge(&m.id, 5).unwrap();
    book.apply(change);
    let plan = book.plan(&[seen(21)], &Default::default(), &bots, 6);
    assert_eq!(plan.to_type.iter().map(|(t, m, _)| (*t, m.id.clone())).collect::<Vec<_>>(), [(21, m.id)]);
}

#[test]
fn a_notice_waits_for_a_sleeping_conversation_without_waking_it() {
    let mut book = Book::default();
    let task = bound(&mut book, "cto", "task", "t21");
    let th = parse(&task).unwrap().1.unwrap().to_string();
    let change = book.unbind(&th, None, 2);
    book.apply(change);
    let (notice, change) = book.notice(&task, &th, "t20 ended its turn without answering m4", 3).unwrap();
    book.apply(change);
    let bots = super::super::Bots { known: KNOWN, why: &|_| None };
    let plan = book.plan(&[], &Default::default(), &bots, 4);
    assert!(plan.wake.is_empty(), "a notice does not wake it");
    post(&mut book, OWNER, &task, None, false).unwrap();
    let plan = book.plan(&[], &Default::default(), &bots, 5);
    assert_eq!(plan.wake, std::slice::from_ref(&task), "mail that asks something does");
    assert_eq!(book.message(&notice.id).unwrap().state, Stage::Queued, "the notice waits for that wake");
}
