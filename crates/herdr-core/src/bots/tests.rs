use super::*;
use std::path::Path;

const CTO: &str = "---\nname: [CTO] Колямба\ndescription: Технический директор\n\
                   command: claude --model sonnet\nagent: claude\nmodel: sonnet\naccount: claude-work\n\
                   permissions: auto\nsome_future_field: x\n---\nТы — бот [CTO] Колямба.\n";

#[test]
fn bot_md_parses_like_a_template_with_the_bots_own_fields() {
    let b = parse("cto", Path::new("/b/cto"), CTO, Some(Path::new("/home/me"))).unwrap();
    assert_eq!(b.name, "[CTO] Колямба");
    assert_eq!(b.description, "Технический директор");
    assert_eq!(b.template.command, "claude --model sonnet");
    assert_eq!(b.template.body, "Ты — бот [CTO] Колямба.");
    assert_eq!(
        (b.agent.as_deref(), b.model.as_deref(), b.account.as_deref()),
        (Some("claude"), Some("sonnet"), Some("claude-work"))
    );
    assert_eq!(b.cwd, Path::new("/b/cto"), "the bot's folder by default");
    assert!(!b.paused);
}

#[test]
fn cwd_expands_home_and_paused_is_only_yes() {
    let with = |extra: &str| CTO.replacen("agent: claude\n", &format!("agent: claude\n{extra}\n"), 1);
    let home = Some(Path::new("/home/me"));
    assert_eq!(parse("cto", Path::new("/b"), &with("cwd: ~/src/q"), home).unwrap().cwd, Path::new("/home/me/src/q"));
    assert_eq!(parse("cto", Path::new("/b"), &with("cwd: ~"), home).unwrap().cwd, Path::new("/home/me"));
    assert_eq!(parse("cto", Path::new("/b"), &with("cwd: /srv/x"), home).unwrap().cwd, Path::new("/srv/x"));
    assert!(parse("cto", Path::new("/b"), &with("paused: yes"), home).unwrap().paused);
    assert!(!parse("cto", Path::new("/b"), &with("paused: no"), home).unwrap().paused);
}

#[test]
fn a_bot_needs_a_name_and_a_command() {
    let err = |text: &str| parse("cto", Path::new("/b"), text, None).unwrap_err();
    assert!(err("---\ncommand: claude\n---\n").contains("no name"));
    assert!(err("---\nname: CTO\n---\n").contains("no command"));
    assert!(err("name: CTO").contains("frontmatter"));
}

#[test]
fn ids_and_conversation_addresses() {
    for ok in ["cto", "a", "qa-2", "0x"] {
        assert!(valid_id(ok), "{ok}");
    }
    for bad in ["", "CTO", "-x", "a_b", "a/b", ".x", &"a".repeat(33)] {
        assert!(!valid_id(bad), "{bad}");
    }
    assert_eq!(address("cto", "th12"), "bot:cto#th12");
    assert_eq!(split("bot:cto#th12"), Some(("cto", "th12")));
    for bad in ["bot:cto", "t15", "bot:CTO#th1", "bot:cto#m4", "owner"] {
        assert_eq!(split(bad), None, "{bad}");
    }
}

#[test]
fn scan_lists_folders_with_a_bot_md_and_says_what_is_wrong() {
    let root = crate::test_tmp().join(format!("hc-bots-scan-{}", crate::platform::random_hex()));
    let paths = Paths {
        socket: root.join("s"),
        holder_socket: root.join("h"),
        state: root.join("state"),
        config: root.join("config/config.toml"),
    };
    let bots = dir(&paths);
    for (id, text) in [("cto", CTO), ("broken", "---\nname: x\n---\n")] {
        std::fs::create_dir_all(bots.join(id)).unwrap();
        std::fs::write(bots.join(id).join("bot.md"), text).unwrap();
    }
    std::fs::create_dir_all(bots.join("empty")).unwrap();
    std::fs::create_dir_all(bots.join("Bad_Id")).unwrap();
    std::fs::write(bots.join("Bad_Id").join("bot.md"), CTO).unwrap();
    let reg = scan(&paths);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(reg.bots.keys().collect::<Vec<_>>(), ["broken", "cto"]);
    assert_eq!(reg.bots["cto"], Ok("[CTO] Колямба".to_string()));
    assert!(reg.bots["broken"].as_ref().unwrap_err().contains("no command"));
}

fn lead(thread: &str, kind: &str, quiet_since: Option<u64>) -> Lead {
    Lead { thread: thread.into(), kind: kind.into(), quiet_since, mail_waiting: false, children: false }
}

#[test]
fn sleep_takes_quiet_conversations_without_mail_or_children_and_never_direct() {
    let now = SLEEP_AFTER_MS + 1000;
    let mut busy = lead("th3", "task", Some(0));
    busy.mail_waiting = true;
    let mut parent = lead("th4", "task", Some(0));
    parent.children = true;
    let leads = [
        lead("th1", "task", Some(1000)),
        lead("th2", "task", Some(1001)),
        busy,
        parent,
        lead("th5", "routine", None),
        lead("th6", "direct", Some(0)),
        lead("th7", "ask", Some(0)),
    ];
    assert_eq!(sleepers(&leads, now, SLEEP_AFTER_MS), ["th1", "th7"]);
}

#[test]
fn the_fifth_conversation_evicts_the_quietest_or_waits_and_direct_never_counts() {
    let now = 10 * 60_000;
    let quiet = |t: &str, ago: u64| lead(t, "task", Some(now - ago));
    let four = [quiet("th1", 3 * 60_000), quiet("th2", 5 * 60_000), quiet("th3", 60_000), lead("th4", "ask", None)];
    assert_eq!(room(&four[..3], "task", now, EVICT_AFTER_MS), Room::Free);
    assert_eq!(
        room(&four, "task", now, EVICT_AFTER_MS),
        Room::Evict("th2".into()),
        "the longest quiet, at least 2 minutes"
    );
    assert_eq!(room(&four, "direct", now, EVICT_AFTER_MS), Room::Free, "direct is outside the limit");
    let mut with_direct = four[..3].to_vec();
    with_direct.push(lead("th9", "direct", Some(0)));
    assert_eq!(room(&with_direct, "task", now, EVICT_AFTER_MS), Room::Free, "direct takes no room");
    let working =
        [lead("th1", "task", None), quiet("th2", 60_000), lead("th3", "task", None), lead("th4", "ask", None)];
    assert_eq!(room(&working, "task", now, EVICT_AFTER_MS), Room::Busy, "nobody quiet for 2 minutes");
}

#[test]
fn conversation_state_words() {
    assert_eq!(state(true, true, Some("bot_busy")), "live");
    assert_eq!(state(false, true, None), "paused");
    assert_eq!(state(false, false, Some("bot_busy")), "busy");
    assert_eq!(state(false, false, Some("waking")), "waking");
    assert_eq!(state(false, false, None), "asleep");
}

#[test]
fn a_crash_inside_item_add_is_repaired_one_way() {
    let t = |thread: &str, item: Option<&str>, created_ms| TaskThread {
        thread: thread.into(),
        item: item.map(String::from),
        created_ms,
    };
    let threads = [
        t("th1", Some("i1"), 0),
        t("th2", None, 0),
        t("th3", None, 0),
        t("th4", None, 100_000),
        t("th5", None, 40_001),
    ];
    let items = BTreeMap::from([("th1".to_string(), "i1".to_string()), ("th2".to_string(), "i2".to_string())]);
    assert_eq!(
        repair(&threads, &items, 100_000),
        [Repair::Label { thread: "th2".into(), item: "i2".into() }, Repair::Archive("th3".into())],
        "th4 and th5 are under a minute old: their item add may still be running"
    );
}

#[tokio::test]
async fn item_add_steps_open_a_task_label_it_and_wake_only_when_not_planned() {
    let root = crate::test_tmp().join(format!("hc-bots-task-{}", crate::platform::random_hex()));
    let paths = Paths {
        state: root.join("state"),
        config: root.join("config/config.toml"),
        socket: root.join("run/core.sock"),
        holder_socket: root.join("run/core.holder.sock"),
    };
    paths.create_dirs().unwrap();
    std::fs::create_dir_all(dir(&paths).join("cto")).unwrap();
    std::fs::write(dir(&paths).join("cto/bot.md"), CTO).unwrap();
    let info = crate::api::CoreInfo { id: "test".into(), name: "test".into() };
    let core = Core::start(paths, info).unwrap();
    let wanted = |core: &Core| core.bots_wanted.queue.lock().unwrap().wake.clone();
    assert_eq!(live::open_task(&core, "nobody").unwrap_err().kind, "not_found");
    let planned = live::open_task(&core, "cto").unwrap();
    assert_eq!((planned.bot.as_deref(), planned.kind.as_deref()), (Some("cto"), Some("task")));
    assert_eq!(planned.labels.get("kind").map(String::as_str), Some("task"));
    assert_eq!(live::task_added(&core, &planned.id, "i1", true).unwrap(), None);
    assert!(wanted(&core).is_empty(), "a planned item does not wake its conversation");
    let started = live::open_task(&core, "cto").unwrap();
    live::task_added(&core, &started.id, "i2", false).unwrap();
    assert_eq!(wanted(&core).into_iter().collect::<Vec<_>>(), [address("cto", &started.id)]);
    let labels = |th: &str| core.mail.read(|b| b.thread(th).unwrap().labels.clone());
    assert_eq!(labels(&started.id).get("item").map(String::as_str), Some("i2"));
    // A crash after the item was written, before its label: the start labels it.
    let half = live::open_task(&core, "cto").unwrap();
    live::restore_tasks(&core, &BTreeMap::from([(half.id.clone(), "i3".to_string())]));
    assert_eq!(labels(&half.id).get("item").map(String::as_str), Some("i3"));
    drop(core);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_failed_start_waits_longer_each_time_up_to_ten_minutes() {
    let waits: Vec<u64> = (1..=9).map(backoff).collect();
    assert_eq!(waits, [10_000, 20_000, 40_000, 80_000, 160_000, 320_000, 600_000, 600_000, 600_000]);
}
