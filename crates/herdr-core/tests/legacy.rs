//! hc became qc: an update from the previous release, run the way its users
//! run it (`hc update`, the herdr-core folders, HC_* variables), keeps every
//! terminal, mail, item and bot, and leaves the old names working. Needs the
//! previous release's binary in QC_OLD_BIN (scripts/upgrade-test.sh builds
//! it); skipped without one. scripts/quoterm-rename leaves this file alone.

#![cfg(unix)]

mod common;

use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn old_bin() -> Option<PathBuf> {
    let old = std::env::var_os("QC_OLD_BIN").or_else(|| std::env::var_os("HC_OLD_BIN")).map(PathBuf::from);
    if old.is_none() {
        eprintln!("skipped: no QC_OLD_BIN (run scripts/upgrade-test.sh <previous release>)");
    }
    old
}

/// A fake agent: reports idle, then prints each line it gets.
const AGENT: &str = "stty -echo; r state=idle; while read -r l; do echo \"got:$l\"; done";

/// A shell that runs each line it reads, so a program in it can be asked to call qc.
const SHELL: &str = "echo ready; while read -r l; do eval \"$l\"; done";

fn says(s: &Session, t: &str, what: &str) {
    wait_until(&format!("{t} shows {what}"), || text(s, t).contains(what));
}

/// `ls --json` without what changes between two calls.
fn listed(s: &Session) -> Vec<(String, String)> {
    let ls = s.json(&["ls"]);
    let mut rows: Vec<(String, String)> = ls["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["address"].as_str().unwrap().to_string(), t["state"].as_str().unwrap().to_string()))
        .collect();
    rows.sort();
    rows
}

/// An item made by this build, and its journal, to put where an earlier dev
/// build kept it: the previous release has no items to make one with.
fn item_journal() -> (String, Vec<u8>) {
    let s = Session::new();
    let t = run(&s, &["sh", "-c", &script(&s, AGENT)]);
    wait_until("the agent reports", || get(&s, &t)["status"]["state"] == "idle");
    let out = s.cmd().env("QC_TERMINAL_ID", &t).args(["--json", "item", "add", "--title", "Kept"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let item: Value = serde_json::from_slice(&out.stdout).unwrap();
    let journal = std::fs::read(s.root.join("state/quoterm-core/test/items.jsonl")).unwrap();
    (item["item"]["id"].as_str().unwrap().to_string(), journal)
}

#[test]
fn hc_update_from_the_previous_release_keeps_everything_and_the_old_names() {
    let Some(old) = old_bin() else { return };
    let (item, journal) = item_journal();
    let mut s = Session::new();
    s.env.push(("QC_QUIET_MS".into(), "100".into()));
    // As the previous release installed it: herdr-core, and hc a link to it.
    let bin = s.root.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(&old, bin.join("herdr-core")).unwrap();
    std::os::unix::fs::symlink("herdr-core", bin.join("hc")).unwrap();
    s.bin = bin.join("hc");
    assert!(String::from_utf8_lossy(&s.hc(&["--version"]).stdout).starts_with("hc "));

    // Terminals, mail, a bot and an item, in the old folders.
    let shell = run(&s, &["sh", "-c", SHELL]);
    says(&s, &shell, "ready");
    let agent = run(&s, &["sh", "-c", &script(&s, AGENT)]);
    wait_until("the agent reports", || get(&s, &agent)["status"]["state"] == "idle");
    let mail = s.json(&["mail", "send", &agent, "before the update"]);
    let mail = mail["id"].as_str().or(mail["message"]["id"].as_str()).unwrap().to_string();
    says(&s, &agent, "before the update");
    let bots = s.root.join("config/herdr-core/bots/cto");
    std::fs::create_dir_all(&bots).unwrap();
    std::fs::write(bots.join("bot.md"), "---\nname: [cto] Bot\ncommand: sh\n---\nYou are bot cto.\n").unwrap();
    std::fs::write(s.root.join("state/herdr-core/test/items.jsonl"), &journal).unwrap();
    let before = listed(&s);
    let socket = s.root.join("run/herdr-core/test.sock");
    assert!(socket.exists(), "the previous release's socket");

    // The update, by the previous release's own updater.
    let new = s.root.join("download/herdr-core");
    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    std::fs::copy(BIN, &new).unwrap();
    let updated = s.json(&["update", "--from", new.to_str().unwrap()]);
    assert_eq!(updated["restarted"], true, "{updated}");

    // qc's names, with the old ones links to them.
    assert!(bin.join("qc").symlink_metadata().unwrap().is_file(), "qc is the binary now");
    assert_eq!(std::fs::read_link(bin.join("herdr-core")).unwrap(), Path::new("qc"));
    assert_eq!(std::fs::read_link(bin.join("hc")).unwrap(), Path::new("qc"));
    for (home, old) in [("state", "herdr-core"), ("config", "herdr-core"), ("run", "herdr-core")] {
        let (old, new) = (s.root.join(home).join(old), s.root.join(home).join("quoterm-core"));
        assert_eq!(std::fs::read_link(&old).unwrap(), Path::new("quoterm-core"), "{}", old.display());
        assert!(new.is_dir() && !new.is_symlink(), "{}", new.display());
    }
    let mut s = s;
    s.bin = bin.join("qc");
    assert!(String::from_utf8_lossy(&s.hc(&["--version"]).stdout).starts_with("qc "));
    let status = s.json(&["server", "status"]);
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));

    // Everything kept, read through the new folders.
    assert_eq!(listed(&s), before);
    assert_eq!(get(&s, &shell)["state"], "live");
    s.json(&["send", &shell, "echo after-$((1+1))"]);
    says(&s, &shell, "after-2");
    assert_eq!(s.json(&["mail", "ls", "--id", &mail])["messages"][0]["id"], mail.as_str());
    assert!(s.json(&["bots"]).to_string().contains("cto"), "the bot in the moved config");
    assert_eq!(s.json(&["item", "show", &item])["item"]["title"], "Kept");

    // hc still works: the same stdout, one line on stderr.
    let hc = s.program(bin.join("hc")).args(["ls", "--json"]).output().unwrap();
    let qc = s.program(bin.join("qc")).args(["ls", "--json"]).output().unwrap();
    assert!(hc.status.success() && qc.status.success());
    let (hc_ls, qc_ls): (Value, Value) =
        (serde_json::from_slice(&hc.stdout).unwrap(), serde_json::from_slice(&qc.stdout).unwrap());
    assert_eq!(hc_ls["terminals"].as_array().unwrap().len(), qc_ls["terminals"].as_array().unwrap().len());
    assert_eq!(
        String::from_utf8_lossy(&hc.stderr).trim(),
        "hc is now qc; hc stops working after 2026-12-31",
        "exactly one line"
    );
    assert!(qc.stderr.is_empty());

    // A program the previous core started knows only HC_TERMINAL_ID: qc reads it.
    let child = shell_runs(&s, &shell, &format!("{} --json run --bg sleep 100", bin.join("qc").display()));
    assert_eq!(get(&s, &child)["parent"], shell.as_str(), "found by its HC_TERMINAL_ID");
    // One the new core starts gets both names.
    let fresh = run(&s, &["sh", "-c", "echo \"ids:$QC_TERMINAL_ID:$HC_TERMINAL_ID\"; sleep 100"]);
    says(&s, &fresh, &format!("ids:{fresh}:{fresh}"));
}

/// Types `line` into the shell terminal `t` and returns the terminal its JSON names.
fn shell_runs(s: &Session, t: &str, line: &str) -> String {
    let mark = format!("{}.json", std::process::id());
    let out = s.root.join(&mark);
    s.json(&["send", t, &format!("{line} > {}", out.display())]);
    wait_until("the shell ran it", || std::fs::read(&out).is_ok_and(|b| serde_json::from_slice::<Value>(&b).is_ok()));
    let started: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    started["address"].as_str().unwrap().to_string()
}

/// Every variable qc reads works by its HC_ name alone, and QC_ wins.
#[test]
fn hc_variables_still_pick_the_session_and_socket() {
    let s = Session::new();
    let clean = |set: &[(&str, &str)]| {
        let mut cmd = std::process::Command::new(BIN);
        cmd.env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &s.root)
            .env("XDG_RUNTIME_DIR", s.root.join("run"))
            .env("XDG_STATE_HOME", s.root.join("state"))
            .env("XDG_CONFIG_HOME", s.root.join("config"))
            .envs(set.iter().copied());
        cmd
    };
    let status = |set: &[(&str, &str)]| -> Value {
        let out = clean(set).args(["--json", "server", "status"]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let pid = status(&[("HC_SESSION", "test")])["pid"].clone();
    assert!(s.root.join("run/quoterm-core/test.sock").exists(), "HC_SESSION picked the session");
    assert_eq!(status(&[("QC_SESSION", "test"), ("HC_SESSION", "other")])["pid"], pid, "QC_SESSION wins");
    let socket = s.root.join("run/quoterm-core/test.sock");
    let socket = socket.to_str().unwrap();
    assert_eq!(status(&[("HC_SOCKET", socket)])["pid"], pid, "HC_SOCKET picked the socket");
    for session in ["test", "other"] {
        let mut cmd = clean(&[("QC_SESSION", session)]);
        let _ = cmd.args(["server", "stop"]).output();
    }
}

/// macOS: an older bundle (Herdr Core.app under herdr-core) updated by its own
/// updater to this build becomes Quoterm Core.app under quoterm-core.
#[cfg(target_os = "macos")]
#[test]
fn an_old_bundle_updated_by_its_own_updater_becomes_quoterm_core_app() {
    let Some(old) = old_bin() else { return };
    let mut s = Session::new();
    let work = s.root.join("work");
    let sign = |app: &Path| {
        let out = std::process::Command::new("bash")
            .arg(format!("{}/../../scripts/mac-sign", env!("CARGO_MANIFEST_DIR")))
            .arg(app)
            .env_remove("APPLE_CERTIFICATE_P12")
            .env_remove("APPLE_CERTIFICATE_PASSWORD")
            .env_remove("QUOTERM_CERTIFICATE_P12")
            .env_remove("QUOTERM_CERTIFICATE_PASSWORD")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    // The previous release's bundle, as its own scripts made it.
    let old_app = work.join("old/Herdr Core.app");
    std::fs::create_dir_all(old_app.join("Contents/MacOS")).unwrap();
    std::fs::copy(&old, old_app.join("Contents/MacOS/herdr-core")).unwrap();
    let plist = std::fs::read_to_string(format!("{}/../../distribution/macos-Info.plist", env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .replace("<string>qc</string>", "<string>herdr-core</string>");
    std::fs::write(old_app.join("Contents/Info.plist"), plist).unwrap();
    for target in [old_app.join("Contents/MacOS/herdr-core"), old_app.clone()] {
        let out = std::process::Command::new("codesign")
            .args(["--force", "--sign", "-", "--identifier", "dev.herdr.core"])
            .arg(&target)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let bin = s.root.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = old_app.join("Contents/MacOS/herdr-core");
    // A PATH without this machine's own hc: else it adds none.
    let mut install = s.program(&exe);
    install.env("PATH", "/usr/bin:/bin");
    let out = install.arg("--hc-install-bundle").arg(&exe).arg(bin.join("herdr-core")).output().unwrap();
    assert!(out.status.success(), "the old install: {out:?}");
    s.bin = bin.join("hc");
    assert!(s.bin.is_symlink(), "the previous release links hc");
    let t = run(&s, &["sh", "-c", "echo ready; while read -r l; do echo got-$l; done"]);
    says(&s, &t, "ready");
    let share = s.root.join(".local/share");
    assert!(share.join("herdr-core/active/Herdr Core.app").is_dir());

    // This build's bundle, as the release scripts make it, beside its old name.
    let new_app = work.join("new/Quoterm Core.app");
    let built = std::process::Command::new("sh")
        .arg(format!("{}/../../scripts/mac-bundle", env!("CARGO_MANIFEST_DIR")))
        .arg(BIN)
        .arg(&new_app)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    sign(&new_app);
    std::os::unix::fs::symlink("Quoterm Core.app", work.join("new/Herdr Core.app")).unwrap();
    let updated = s.json(&["update", "--from", work.join("new/Herdr Core.app").to_str().unwrap()]);
    assert_eq!(updated["restarted"], true, "{updated}");

    let base = share.join("quoterm-core");
    assert_eq!(std::fs::read_link(share.join("herdr-core")).unwrap(), Path::new("quoterm-core"));
    assert!(base.join("active/Quoterm Core.app/Contents/MacOS/qc").is_file());
    assert_eq!(std::fs::read_link(base.join("active/Herdr Core.app")).unwrap(), Path::new("Quoterm Core.app"));
    assert_eq!(std::fs::read_link(base.join("current")).unwrap(), base.join("active/Quoterm Core.app"));
    let qc = bin.join("qc");
    assert_eq!(
        qc.canonicalize().unwrap(),
        base.join("active/Quoterm Core.app/Contents/MacOS/qc").canonicalize().unwrap()
    );
    for alias in ["hc", "herdr-core"] {
        assert_eq!(bin.join(alias).canonicalize().unwrap(), qc.canonicalize().unwrap(), "{alias}");
    }
    s.bin = qc;
    assert_eq!(s.json(&["server", "status"])["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(get(&s, &t)["state"], "live");
    s.json(&["send", &t, "after"]);
    says(&s, &t, "got-after");
    // The next update is this build's own: from Quoterm Core.app.
    let again = s.json(&["update", "--from", new_app.to_str().unwrap(), "--force"]);
    assert_eq!(again["now"], format!("qc {}", env!("CARGO_PKG_VERSION")));
    assert_eq!(get(&s, &t)["state"], "live");
}

/// Another machine still on the previous release, installed its way: this
/// machine's `qc machine update` gives it this build and qc's names, and its
/// terminals keep running. As it would go for a home server updated from here.
#[test]
fn a_machine_on_the_previous_release_updated_from_here_keeps_its_terminals() {
    let Some(old) = old_bin() else { return };
    let mut rohan = Session::new();
    let bin = rohan.root.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(&old, bin.join("herdr-core")).unwrap();
    std::os::unix::fs::symlink("herdr-core", bin.join("hc")).unwrap();
    rohan.bin = bin.join("herdr-core");
    let there = run(&rohan, &["sh", "-c", "echo ready; while read -r l; do echo got-$l; done"]);
    says(&rohan, &there, "ready");

    let mut s = Session::new();
    s.env.push(fake_ssh(&s, &[("rohan", &rohan)]));
    s.json(&["machine", "add", "rohan"]);
    let afar = format!("rohan/{there}");
    assert_eq!(get(&s, &afar)["state"], "live", "reached through herdr-core there");

    let updated = s.json(&["machine", "update", "rohan"]);
    assert_eq!(updated["version"], format!("qc {}", env!("CARGO_PKG_VERSION")), "{updated}");
    assert!(bin.join("qc").symlink_metadata().unwrap().is_file());
    for alias in ["herdr-core", "hc"] {
        assert_eq!(std::fs::read_link(bin.join(alias)).unwrap(), Path::new("qc"), "{alias}");
    }
    assert_eq!(std::fs::read_link(rohan.root.join("state/herdr-core")).unwrap(), Path::new("quoterm-core"));
    rohan.bin = bin.join("qc");
    assert_eq!(rohan.json(&["server", "status"])["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(get(&rohan, &there)["state"], "live");
    wait_until("the line back", || {
        s.json(&["machine", "ls"])["machines"][0]["state"] == "connected"
            && s.hc(&["--json", "send", &afar, "after"]).status.success()
    });
    says(&rohan, &there, "got-after");
}
