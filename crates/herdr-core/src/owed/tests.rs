use super::*;
use crate::mail::Change;

const BOT: &str = "bot:cto#th1";
const MIN: u64 = 60 * 1000;

/// Mail to `to`, typed into it at `typing` (none: not yet), in state `state`.
fn mail(id: u32, from: &str, to: &str, state: Stage, typing: Option<u64>) -> Message {
    Message {
        id: format!("m{id}"),
        thread: "th1".into(),
        from: from.into(),
        to: to.into(),
        text: "?".into(),
        in_reply_to: None,
        state,
        attempts: typing.is_some() as u32,
        created_ms: 0,
        delivered_ms: typing,
        read_ms: None,
        answer: None,
        why: None,
        into: None,
        passed_on: Vec::new(),
        typing_ms: typing,
        owed_ms: None,
        nudged_ms: None,
        forgotten_ms: None,
        attention: false,
        item: None,
        key: None,
        notify: None,
    }
}

fn book(messages: Vec<Message>) -> Book {
    let mut book = Book::default();
    book.apply(Change { messages, ..Default::default() });
    book
}

fn end(word: &str, started: u64) -> TurnEnd {
    TurnEnd {
        terminal: 1,
        address: BOT.into(),
        ended_on: word.into(),
        started_ms: Some(started),
        ended_ms: started + 1,
    }
}

fn owe(id: &str) -> Action {
    Action::Owe(id.into())
}
fn retype(id: &str) -> Action {
    Action::Retype(id.into())
}
fn forget(id: &str) -> Action {
    Action::Forget(id.into())
}
fn notify(id: &str) -> Action {
    Action::NotifySender(id.into())
}

#[test]
fn the_word_a_turn_ends_on_says_whether_mail_is_owed_and_typed_again() {
    let b = book(vec![mail(1, OWNER, BOT, Stage::Delivered, Some(100))]);
    for (word, want) in [
        ("done", vec![owe("m1"), retype("m1")]),
        ("clear", vec![owe("m1"), retype("m1")]), // it lost its context: the mail itself again
        ("idle", vec![owe("m1")]),                // a person interrupted it
        ("error", vec![owe("m1")]),               // a retry may fail again
        ("blocked", vec![]),                      // waits for a person: not over
        ("exit", vec![]),                         // the next agent gets it again anyway
    ] {
        assert_eq!(decide(&b, &end(word, 200), 300), want, "{word}");
    }
    let unknown = TurnEnd { started_ms: None, ..end("done", 200) };
    assert_eq!(decide(&b, &unknown, 300), vec![], "a turn that never began owes nothing");
}

#[test]
fn only_mail_typed_by_the_time_the_turn_began_and_still_unanswered_is_owed() {
    let mut answered = mail(3, OWNER, BOT, Stage::Answered, Some(100));
    answered.answer = Some("m9".into());
    let mut item = mail(6, "t5", BOT, Stage::Delivered, Some(100));
    item.item = Some("i13".into());
    let mut item_acked = mail(7, "t5", BOT, Stage::Read, Some(100));
    item_acked.item = Some("i13".into());
    let b = book(vec![
        mail(1, OWNER, BOT, Stage::Delivered, Some(200)), // began the turn: typed before `working` came
        mail(2, OWNER, BOT, Stage::Delivered, Some(201)), // typed while it worked: the next turn's
        answered,
        mail(4, OWNER, BOT, Stage::Read, Some(100)),       // acked
        mail(5, NOTICE, BOT, Stage::Delivered, Some(100)), // a notice takes no answer
        item,                                              // a mail item letter, not acked
        item_acked,
        mail(8, OWNER, "bot:cto#th2", Stage::Delivered, Some(100)), // another conversation's
        mail(9, OWNER, BOT, Stage::Queued, None),                   // not typed yet
    ]);
    assert_eq!(decide(&b, &end("idle", 200), 300), vec![owe("m1"), owe("m6")]);
}

#[test]
fn an_answer_owes_nothing_and_tells_no_one() {
    // A worker's answer to the bot ("R1: ack"): not a question, whatever the bot does with it.
    let mut answer = mail(1, "t20", BOT, Stage::Delivered, Some(100));
    answer.in_reply_to = Some("m0".into());
    let mut owed_before = answer.clone();
    (owed_before.id, owed_before.owed_ms) = ("m2".into(), Some(100));
    let b = book(vec![answer, owed_before]);
    assert_eq!(decide(&b, &end("done", 200), 300), vec![]);
    assert_eq!(tick(&b, 100 + 60 * MIN), vec![]);
}

#[test]
fn owed_at_the_next_end_of_a_turn_it_is_forgotten_and_its_sender_hears() {
    let mut from_owner = mail(1, OWNER, BOT, Stage::Delivered, Some(150));
    let mut from_agent = mail(2, "bot:qa#th4", BOT, Stage::Delivered, Some(150));
    let mut done = mail(3, OWNER, BOT, Stage::Delivered, Some(150));
    for m in [&mut from_owner, &mut from_agent, &mut done] {
        (m.owed_ms, m.nudged_ms) = (Some(100), Some(100));
    }
    done.forgotten_ms = Some(120);
    let b = book(vec![from_owner, from_agent, done]);
    assert_eq!(decide(&b, &end("done", 200), 300), vec![forget("m1"), forget("m2"), notify("m2")]);
}

#[test]
fn mail_is_typed_again_once() {
    let mut m = mail(1, OWNER, BOT, Stage::Delivered, Some(100));
    m.nudged_ms = Some(50); // typed again before (by `qc mail nudge`, say): not by the core twice
    assert_eq!(decide(&book(vec![m]), &end("done", 200), 300), vec![owe("m1")]);
}

#[test]
fn mail_passed_on_is_owed_once_its_help_came_back_and_is_not_typed_again() {
    let mut asked = mail(1, OWNER, BOT, Stage::Read, Some(100));
    asked.passed_on = vec!["m2".into()];
    let mut passed = mail(2, BOT, "t5", Stage::Answered, Some(110));
    passed.answer = Some("m3".into());
    let mut help = mail(3, "t5", BOT, Stage::Delivered, Some(150));
    help.in_reply_to = Some("m2".into());
    let b = book(vec![asked.clone(), passed.clone(), help]);
    assert_eq!(decide(&b, &end("done", 140), 300), vec![], "its help was not back when the turn began");
    // Back: owed, but not typed again (the help typed back is its reminder); the help itself owes nothing.
    assert_eq!(decide(&b, &end("done", 160), 300), vec![owe("m1")]);
    passed.state = Stage::Delivered;
    passed.answer = None;
    assert_eq!(decide(&book(vec![asked, passed]), &end("done", 160), 300), vec![], "still waiting for help");
}

#[test]
fn ten_minutes_after_it_was_owed_unanswered_mail_is_forgotten() {
    let owed = |id, from: &str, nudged| {
        let mut m = mail(id, from, BOT, Stage::Delivered, Some(100));
        m.owed_ms = Some(1000);
        m.nudged_ms = nudged;
        m
    };
    let b = book(vec![owed(1, OWNER, None), owed(2, "t5", Some(1000))]);
    assert_eq!(tick(&b, 1000 + 10 * MIN - 1), vec![]);
    assert_eq!(tick(&b, 1000 + 10 * MIN), vec![forget("m1"), forget("m2"), notify("m2")]);
    let mut answered = owed(1, OWNER, None);
    answered.state = Stage::Answered;
    let mut forgotten = owed(2, OWNER, None);
    forgotten.forgotten_ms = Some(2000);
    assert_eq!(tick(&book(vec![answered, forgotten]), 1000 + 60 * MIN), vec![]);
}

#[test]
fn mail_typed_again_after_its_agent_died_waits_for_the_end_of_the_turn_that_takes_it_up() {
    // Owed, then its agent died or its conversation slept: back in the queue, then typed again.
    let mut waiting = mail(1, OWNER, BOT, Stage::Queued, Some(100));
    waiting.owed_ms = Some(1000);
    let mut typed_again = mail(2, OWNER, BOT, Stage::Delivered, Some(2000));
    typed_again.owed_ms = Some(1000);
    // Its one retype is not that: ten minutes still count.
    let mut nudged = mail(3, OWNER, BOT, Stage::Delivered, Some(1001));
    (nudged.owed_ms, nudged.nudged_ms) = (Some(1000), Some(1000));
    let b = book(vec![waiting, typed_again, nudged]);
    assert_eq!(tick(&b, 1000 + 60 * MIN), vec![forget("m3")]);
    assert_eq!(decide(&b, &end("idle", 3000), 4000), vec![forget("m2"), forget("m3")]);
}

#[test]
fn the_digest_lists_per_bot_what_has_waited_for_the_owner_more_than_a_day() {
    let now = 10 * DIGEST_AFTER_MS;
    let old = now - DIGEST_AFTER_MS;
    let to_owner =
        |id, from: &str, state, created| Message { created_ms: created, ..mail(id, from, OWNER, state, Some(0)) };
    let forgotten = |id, to: &str, at| Message {
        forgotten_ms: Some(at),
        owed_ms: Some(0),
        ..mail(id, OWNER, to, Stage::Delivered, Some(0))
    };
    let b = book(vec![
        to_owner(1, "bot:qa#th4", Stage::Delivered, old),
        to_owner(2, "bot:cto#th1", Stage::Delivered, old - 5),
        to_owner(3, "bot:cto#th1", Stage::Delivered, old + 1), // less than a day
        to_owner(4, "bot:cto#th1", Stage::Read, old - 5),      // read
        to_owner(5, "t7", Stage::Delivered, old - 5),          // not a bot
        forgotten(6, "bot:cto#th2", old),
        forgotten(7, "bot:cto#th2", old + 1),
        Message { state: Stage::Answered, ..forgotten(8, "bot:cto#th2", old) },
        Message { state: Stage::Queued, ..forgotten(9, "bot:cto#th2", old) }, // its conversation slept
        Message { state: Stage::Read, ..forgotten(10, "bot:cto#th2", old) },  // acked
    ]);
    let digest = digest(&b, now);
    assert_eq!(digest.since_ms, old);
    let bot = |bot: &str, unread: &[&str], forgotten: &[&str]| DigestBot {
        bot: bot.into(),
        to_owner_unread: unread.iter().map(|s| s.to_string()).collect(),
        forgotten: forgotten.iter().map(|s| s.to_string()).collect(),
        needs_you: vec![],
    };
    assert_eq!(digest.bots, vec![bot("cto", &["m2"], &["m6", "m9"]), bot("qa", &["m1"], &[])]);
}
