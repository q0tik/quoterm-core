use super::schedule::*;

const H: i64 = 3600;
const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;

/// UTC ms of a civil UTC time.
fn utc(y: i64, mo: u32, d: u32, h: u32, mi: u32) -> u64 {
    ((days_from_civil(y, mo, d) * 86_400 + i64::from(h * 3600 + mi * 60)) * 1000) as u64
}

/// Moscow: always +3.
fn msk(_: i64) -> i32 {
    3 * H as i32
}

/// A zone that moves from +1 to +2 at 2026-03-29 01:00 UTC, like Central Europe.
fn cet(t: i64) -> i32 {
    if t < (utc(2026, 3, 29, 1, 0) / 1000) as i64 { H as i32 } else { 2 * H as i32 }
}

fn every(text: &str) -> When {
    When::Every(parse_every(text).unwrap())
}

#[test]
fn presets_are_cron_lines() {
    let same =
        |preset: &str, cron: &str| assert_eq!(parse_every(preset).unwrap(), parse_every(cron).unwrap(), "{preset}");
    same("hourly", "0 * * * *");
    same("daily 08:30", "30 8 * * *");
    same("weekdays 09:00", "0 9 * * 1-5");
    same("weekly mon 10:00", "0 10 * * 1");
    same("weekly sun 7:05", "5 7 * * 0");
    same("0 0 * * 7", "0 0 * * sun");
    same("*/20 * * * *", "0,20,40 * * * *");
    for bad in
        ["", "daily", "daily 25:00", "daily 10:60", "weekly xyz 10:00", "* * *", "61 * * * *", "* * 0 * *", "a b c d e"]
    {
        assert!(parse_every(bad).is_err(), "{bad:?} parsed");
    }
}

#[test]
fn the_next_run_is_in_local_time() {
    // Monday 2026-11-30 12:00 in Moscow.
    let now = utc(2026, 11, 30, 9, 0);
    assert_eq!(next_after(&every("weekly mon 10:00"), now, &msk), Some(utc(2026, 12, 7, 7, 0)));
    assert_eq!(next_after(&every("daily 08:30"), now, &msk), Some(utc(2026, 12, 1, 5, 30)));
    assert_eq!(next_after(&every("daily 13:00"), now, &msk), Some(utc(2026, 11, 30, 10, 0)));
    assert_eq!(next_after(&every("hourly"), now, &msk), Some(utc(2026, 11, 30, 10, 0)));
    // Friday 2026-12-04 18:00 → Monday 09:00.
    assert_eq!(next_after(&every("weekdays 09:00"), utc(2026, 12, 4, 15, 0), &msk), Some(utc(2026, 12, 7, 6, 0)));
    // A run at exactly its time counts as done: the next is the one after.
    assert_eq!(next_after(&every("daily 13:00"), utc(2026, 11, 30, 10, 0), &msk), Some(utc(2026, 12, 1, 10, 0)));
}

#[test]
fn cron_lists_ranges_steps_and_either_day() {
    let now = utc(2026, 11, 30, 9, 0); // Monday, 12:00 local
    let next = |text: &str, after: u64| next_after(&every(text), after, &msk).unwrap();
    assert_eq!(next("*/15 9-17 * * mon-fri", now), utc(2026, 11, 30, 9, 15));
    assert_eq!(next("*/15 9-17 * * mon-fri", utc(2026, 11, 30, 14, 45)), utc(2026, 12, 1, 6, 0));
    assert_eq!(next("0 0 1,15 * *", now), utc(2026, 11, 30, 21, 0)); // Dec 1, 00:00 local
    // Both day fields set: either matches (13th or a Friday).
    assert_eq!(next("0 12 13 * 5", now), utc(2026, 12, 4, 9, 0));
    assert_eq!(next("0 12 13 * 5", utc(2026, 12, 11, 9, 0)), utc(2026, 12, 13, 9, 0));
    assert_eq!(next("30 4 29 2 *", now), utc(2028, 2, 29, 1, 30));
    assert_eq!(next_after(&every("0 0 30 2 *"), now, &msk), None);
}

#[test]
fn local_time_follows_a_clock_change() {
    let daily = every("daily 10:00");
    // 10:00 at +1 is 09:00 UTC; after the change, 10:00 at +2 is 08:00 UTC.
    assert_eq!(next_after(&daily, utc(2026, 3, 28, 12, 0), &cet), Some(utc(2026, 3, 29, 8, 0)));
    assert_eq!(next_after(&daily, utc(2026, 3, 27, 12, 0), &cet), Some(utc(2026, 3, 28, 9, 0)));
}

#[test]
fn once_is_an_iso_time_local_unless_it_says() {
    assert_eq!(parse_once("2026-12-12T10:00", &msk), Ok(utc(2026, 12, 12, 7, 0)));
    assert_eq!(parse_once("2026-12-12 10:00:30", &msk), Ok(utc(2026, 12, 12, 7, 0) + 30_000));
    assert_eq!(parse_once("2026-12-12T10:00Z", &msk), Ok(utc(2026, 12, 12, 10, 0)));
    assert_eq!(parse_once("2026-12-12T10:00+05:00", &msk), Ok(utc(2026, 12, 12, 5, 0)));
    assert_eq!(parse_once("2026-12-12", &msk), Ok(utc(2026, 12, 11, 21, 0)));
    for bad in ["", "12.12", "2026-13-01T10:00", "2026-12-12T25:00", "2026-12-12T10:00+5"] {
        assert!(parse_once(bad, &msk).is_err(), "{bad:?} parsed");
    }
    let once = When::Once(utc(2026, 12, 12, 7, 0));
    assert_eq!(next_after(&once, utc(2026, 12, 1, 0, 0), &msk), Some(utc(2026, 12, 12, 7, 0)));
    assert_eq!(next_after(&once, utc(2026, 12, 12, 7, 0), &msk), None);
}

#[test]
fn a_run_on_time_goes_and_the_next_is_after_now() {
    let daily = every("daily 10:00");
    let slot = utc(2026, 12, 1, 7, 0);
    let (d, next) = decide(&daily, Missed::Skip, utc(2026, 11, 30, 8, 0), slot + 30_000, &msk);
    assert_eq!(d, Decision::Run { slot_ms: slot });
    assert_eq!(next, Some(slot + 24 * HOUR));
    let (d, next) = decide(&daily, Missed::Skip, utc(2026, 11, 30, 8, 0), slot - 1, &msk);
    assert_eq!((d, next), (Decision::Wait, Some(slot)));
}

#[test]
fn missed_runs_go_once_within_six_hours_else_are_skipped() {
    let hourly = every("hourly");
    let handled = utc(2026, 12, 1, 7, 0);
    // Asleep from 10:00 to 15:20 local: five hours missed, the latest 20 minutes ago.
    let now = utc(2026, 12, 1, 12, 20);
    let (d, next) = decide(&hourly, Missed::Once, handled, now, &msk);
    assert_eq!(d, Decision::Run { slot_ms: utc(2026, 12, 1, 12, 0) });
    assert_eq!(next, Some(utc(2026, 12, 1, 13, 0)));
    // `missed: skip`: late is skipped, all five noted at once.
    let (d, _) = decide(&hourly, Missed::Skip, handled, now, &msk);
    assert_eq!(d, Decision::Skip { slot_ms: utc(2026, 12, 1, 12, 0), slots: 5 });
    // Weekly, asleep a day past it: more than six hours late.
    let weekly = every("weekly mon 10:00");
    let (d, next) = decide(&weekly, Missed::Once, utc(2026, 11, 30, 8, 0), utc(2026, 12, 8, 7, 0), &msk);
    assert_eq!(d, Decision::Skip { slot_ms: utc(2026, 12, 7, 7, 0), slots: 1 });
    assert_eq!(next, Some(utc(2026, 12, 14, 7, 0)));
    // A few seconds late is on time, even with `skip`.
    let (d, _) = decide(&hourly, Missed::Skip, handled, utc(2026, 12, 1, 8, 1), &msk);
    assert_eq!(d, Decision::Run { slot_ms: utc(2026, 12, 1, 8, 0) });
}

#[test]
fn once_runs_once() {
    let at = utc(2026, 12, 12, 7, 0);
    let once = When::Once(at);
    assert_eq!(decide(&once, Missed::Once, at - HOUR, at + MIN, &msk), (Decision::Run { slot_ms: at }, None));
    assert_eq!(decide(&once, Missed::Once, at + MIN, at + 2 * MIN, &msk), (Decision::Wait, None));
    assert_eq!(decide(&once, Missed::Once, at - HOUR, at - MIN, &msk), (Decision::Wait, Some(at)));
    assert_eq!(
        decide(&once, Missed::Once, at - HOUR, at + 7 * HOUR, &msk),
        (Decision::Skip { slot_ms: at, slots: 1 }, None)
    );
}

mod files {
    use super::super::*;
    use super::{msk, utc};
    use crate::mail::{Book, Change};
    use serde_json::json;

    const AUDIT: &str = "---\nevery: weekly mon 10:00\nmissed: once\nfresh: yes\nnotify: attention\nenabled: yes\n---\n\
                         Проведи еженедельный аудит процесса.\nИтог — в ответ на это письмо.\n";

    fn routine(text: &str, written_ms: u64) -> RoutineFile {
        parse("cto", "weekly-audit", text, written_ms, &msk).unwrap()
    }

    /// A book with the routine's thread th20 and these (id, from, text, state, created_ms).
    fn book(messages: &[(&str, &str, &str, &str, u64)]) -> Book {
        let mut book = Book::default();
        let thread = json!({"id": "th20", "labels": {"bot": "cto", "kind": "routine", "routine": "weekly-audit"},
                            "created_ms": 1});
        let messages = messages.iter().map(|(id, from, text, state, at)| {
            let to = if *from == crate::mail::OWNER { "bot:cto#th20" } else { crate::mail::OWNER };
            serde_json::from_value(json!({"id": id, "thread": "th20", "from": from, "to": to, "text": text,
                                          "state": state, "attempts": 1, "created_ms": at}))
            .unwrap()
        });
        book.apply(Change { messages: messages.collect(), threads: vec![serde_json::from_value(thread).unwrap()] });
        book
    }

    #[test]
    fn a_routine_file_parses_like_the_spec_example() {
        let r = routine(AUDIT, 0);
        assert_eq!(r.every.as_deref(), Some("weekly mon 10:00"));
        assert_eq!((r.missed, r.fresh, r.notify, r.enabled), (Missed::Once, true, Notify::Attention, true));
        assert_eq!(r.body, "Проведи еженедельный аудит процесса.\nИтог — в ответ на это письмо.");
        // Defaults, and keys nobody here reads.
        let r = routine("---\nonce: 2026-12-12T10:00\ncolor: red\n---\nПроверь.", 0);
        assert_eq!(r.when, Some(When::Once(utc(2026, 12, 12, 7, 0))));
        assert_eq!((r.missed, r.fresh, r.notify, r.enabled), (Missed::Once, true, Notify::Attention, true));
        let r = routine("---\nevery: hourly\nmissed: skip\nfresh: no\nnotify: never\nenabled: no\n---\nx", 0);
        assert_eq!((r.missed, r.fresh, r.notify, r.enabled), (Missed::Skip, false, Notify::Never, false));
        let bad = |text: &str| parse("cto", "a", text, 0, &msk).unwrap_err();
        assert!(bad("---\nmissed: once\n---\nx").contains("every"));
        assert!(bad("---\nevery: hourly\nonce: 2026-12-12\n---\nx").contains("not both"));
        assert!(bad("---\nevery: sometimes\n---\nx").contains("sometimes"));
        assert!(bad("---\nevery: hourly\nnotify: loud\n---\nx").contains("notify"));
        assert!(bad("---\nevery: hourly\n---\n").contains("empty"));
        assert!(bad("every: hourly").contains("frontmatter"));
    }

    #[test]
    fn a_new_routine_counts_from_when_its_file_was_written() {
        // Written Monday 09:00 local; at 10:00:30 its first run is due.
        let r = routine(AUDIT, utc(2026, 11, 30, 6, 0));
        let steps =
            plan(std::slice::from_ref(&r), &|_| false, &Book::default(), utc(2026, 11, 30, 7, 0) + 30_000, &msk);
        assert_eq!(steps, [Step::Run { routine: 0, thread: None, text: r.body }]);
        // Written after this week's run: nothing until next Monday.
        let r = routine(AUDIT, utc(2026, 11, 30, 8, 0));
        assert_eq!(plan(&[r], &|_| false, &Book::default(), utc(2026, 11, 30, 9, 0), &msk), []);
    }

    #[test]
    fn a_run_is_remembered_by_its_mail_and_a_skip_by_its_notice() {
        let r = routine(AUDIT, 0);
        let monday = utc(2026, 11, 30, 7, 0);
        let ran = book(&[("m88", "owner", "Проведи…", "answered", monday + 20_000)]);
        assert_eq!(plan(std::slice::from_ref(&r), &|_| false, &ran, monday + 60_000, &msk), []);
        let shown = info(&Ok(r.clone()), &ran, monday + 60_000, &msk);
        assert_eq!(shown.thread.as_deref(), Some("th20"));
        assert_eq!(shown.next_ms, Some(utc(2026, 12, 7, 7, 0)));
        let last = shown.last.unwrap();
        assert_eq!((last.message.as_str(), last.state.as_str(), last.skipped), ("m88", "answered", None));
        // A week later the Mac slept through it: skipped, said in the routine's conversation.
        let late = utc(2026, 12, 8, 7, 0);
        let steps = plan(std::slice::from_ref(&r), &|_| false, &ran, late, &msk);
        let [Step::Skip { routine: 0, thread, why: "missed", text }] = steps.as_slice() else { panic!("{steps:?}") };
        assert_eq!(thread.as_deref(), Some("th20"));
        assert!(text.starts_with(SKIPPED), "{text}");
        let skipped =
            book(&[("m88", "owner", "Проведи…", "answered", monday + 20_000), ("m90", "mail", text, "read", late)]);
        assert_eq!(plan(std::slice::from_ref(&r), &|_| false, &skipped, late + 60_000, &msk), []);
        let last = info(&Ok(r), &skipped, late, &msk).last.unwrap();
        assert_eq!((last.message.as_str(), last.skipped), ("m90", Some("missed".to_string())));
    }

    #[test]
    fn a_paused_bot_or_a_disabled_routine_does_not_run() {
        let r = routine(AUDIT, 0);
        let monday = utc(2026, 11, 30, 7, 0) + 10_000;
        let steps = plan(std::slice::from_ref(&r), &|bot| bot == "cto", &Book::default(), monday, &msk);
        assert!(matches!(steps.as_slice(), [Step::Skip { why: "paused", .. }]), "{steps:?}");
        let off = routine(&AUDIT.replace("enabled: yes", "enabled: no"), 0);
        assert_eq!(plan(&[off], &|_| false, &Book::default(), monday, &msk), []);
    }

    #[test]
    fn a_run_that_failed_to_start_is_shown_failed_with_why() {
        let r = routine(AUDIT, 0);
        let monday = utc(2026, 11, 30, 7, 0);
        let text = format!("{FAILED}: no bot \"cto\"; see hc bots");
        let failed = book(&[("m95", "mail", &text, "delivered", monday + 5_000)]);
        let last = info(&Ok(r.clone()), &failed, monday + 60_000, &msk).last.unwrap();
        assert_eq!((last.message.as_str(), last.skipped), ("m95", None));
        assert_eq!(last.failed.as_deref(), Some("no bot \"cto\"; see hc bots"));
        // A run that started is not failed; neither is a skip.
        let ran = book(&[("m88", "owner", "Проведи…", "delivered", monday + 5_000)]);
        assert_eq!(info(&Ok(r), &ran, monday + 60_000, &msk).last.unwrap().failed, None);
    }

    #[test]
    fn a_broken_file_is_listed_with_its_error() {
        let broken = Err(("cto".to_string(), "x".to_string(), "no every".to_string()));
        let info = info(&broken, &Book::default(), 0, &msk);
        assert_eq!((info.bot.as_str(), info.name.as_str(), info.error.as_deref()), ("cto", "x", Some("no every")));
        assert!(!info.enabled && info.next_ms.is_none());
    }

    #[test]
    fn a_forgotten_answer_runs_the_routine_that_waits_for_it_once() {
        let r = parse("cto", "forgotten", "---\non: forgotten\n---\nКто-то не ответил: разберись.", 0, &msk).unwrap();
        let t = utc(2026, 12, 1, 7, 0);
        let message = |id: &str, to: &str, thread: &str| {
            serde_json::from_value(json!({"id": id, "thread": thread, "from": "owner", "to": to, "text": "?",
                "state": "delivered", "attempts": 1, "created_ms": t - 600_000, "forgotten_ms": t}))
            .unwrap()
        };
        let mut book = Book::default();
        book.apply(Change {
            messages: vec![message("m42", "bot:cto#th13", "th13"), message("m50", "bot:qa#th4", "th4")],
            threads: vec![],
        });
        let steps = plan(std::slice::from_ref(&r), &|_| false, &book, t + 30_000, &msk);
        let [Step::Run { routine: 0, thread: None, text }] = steps.as_slice() else { panic!("{steps:?}") };
        assert!(text.starts_with(&r.body) && text.contains("m42") && !text.contains("m50"), "{text}");
        // Its run, in its own conversation, covers m42: no second run for it.
        let thread =
            json!({"id": "th21", "labels": {"bot": "cto", "kind": "routine", "routine": "forgotten"}, "created_ms": t});
        let run = json!({"id": "m60", "thread": "th21", "from": "owner", "to": "bot:cto#th21", "text": text,
                         "state": "delivered", "attempts": 1, "created_ms": t + 40_000});
        book.apply(Change {
            messages: vec![serde_json::from_value(run).unwrap()],
            threads: vec![serde_json::from_value(thread).unwrap()],
        });
        assert_eq!(plan(std::slice::from_ref(&r), &|_| false, &book, t + 90_000, &msk), []);
        // An item's mail forgotten counts too (mail ls hides items' mail; this does not).
        let mut item = message("m70", "bot:cto#th30", "th30");
        (item.item, item.forgotten_ms) = (Some("i13".into()), Some(t + 60_000));
        book.apply(Change { messages: vec![item], threads: vec![] });
        let steps = plan(std::slice::from_ref(&r), &|_| false, &book, t + 120_000, &msk);
        let [Step::Run { text, .. }] = steps.as_slice() else { panic!("{steps:?}") };
        assert!(text.contains("m70 (bot:cto#th30)") && !text.contains("m42"), "{text}");
        assert_eq!(info(&Ok(r), &book, t + 90_000, &msk).next_ms, None);
        // Events of items wait for items in the core.
        assert!(parse("cto", "x", "---\non: item-idle\n---\nx", 0, &msk).unwrap_err().contains("item-idle"));
    }
}
