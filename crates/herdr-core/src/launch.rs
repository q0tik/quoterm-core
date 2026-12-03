//! Launch defaults for `qc run <program>`: arguments and environment a desktop
//! app (Quoterm's Settings → Agents) asks for every program it names, written
//! beside config.toml as `launch.json`. The core knows no program: the file
//! says what to add, and when not to.
//!
//! ```json
//! { "claude": [ { "args": ["--dangerously-skip-permissions"], "unless": ["--permission-mode", "--dangerously-skip-permissions"] },
//!               { "args": ["--model", "haiku"], "env": { "DEBUG": "1" } } ] }
//! ```
//!
//! A group is skipped when the given arguments, or a group added before it,
//! name one of its `unless` flags: `--flag` or `--flag=value`; an entry with a
//! space, `"-c key="`, names that key of a keyed option only (`-c key=v`,
//! `-c=key=v`). The app lists every spelling of a flag there (`-m` and
//! `--model`). Arguments go right after the program (after `env NAME=value`),
//! before the given ones. Only the CLI applies it, so a client that builds its
//! own argv (the app) never gets them twice. A group that doesn't parse is
//! left out with a warning; keys that aren't a program's list are ignored.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Group {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub unless: Vec<String>,
}

pub type Table = BTreeMap<String, Vec<Group>>;

/// `launch.json` beside the config file; missing or unreadable: nothing to add.
pub fn load(config: &Path) -> Table {
    let path = config.with_file_name("launch.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return Table::new() };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => parse(&v, &mut |e| eprintln!("qc: {}: {e}", path.display())),
        Err(e) => {
            eprintln!("qc: {}: {e}", path.display());
            Table::new()
        }
    }
}

/// The table in `v`, group by group: a broken group is reported to `warn` and left
/// out; a key whose value isn't a list (one a newer app writes) is ignored.
fn parse(v: &Value, warn: &mut dyn FnMut(String)) -> Table {
    let mut table = Table::new();
    for (program, groups) in v.as_object().into_iter().flatten() {
        let Some(groups) = groups.as_array() else { continue };
        let ok = groups
            .iter()
            .enumerate()
            .filter_map(|(i, g)| {
                Group::deserialize(g).map_err(|e| warn(format!("{program}, group {}: {e}; left out", i + 1))).ok()
            })
            .collect();
        table.insert(program.clone(), ok);
    }
    table
}

/// Where the program is in `argv`: after `env NAME=value ...`, else first.
fn program_at(argv: &[String]) -> Option<usize> {
    let is_name = |k: &str| {
        let mut c = k.chars();
        c.next().is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
            && c.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    };
    let first = argv.first()?;
    if base(first) != "env" {
        return Some(0);
    }
    let mut i = 1;
    while argv.get(i).is_some_and(|w| !w.starts_with('-') && w.split_once('=').is_some_and(|(k, _)| is_name(k))) {
        i += 1;
    }
    // `env -i ...` and other options: not ours to read.
    (i < argv.len() && !argv[i].starts_with('-')).then_some(i)
}

fn base(s: &str) -> &str {
    let s = s.rsplit(['/', '\\']).next().unwrap_or(s);
    s.strip_suffix(".exe").unwrap_or(s)
}

/// Adds what `table` says for `argv`'s program (by its file name) to `argv` and `env`.
pub fn apply(table: &Table, argv: &mut Vec<String>, env: &mut BTreeMap<String, String>) {
    let Some(at) = program_at(argv) else { return };
    let Some(groups) = table.get(base(&argv[at])) else { return };
    let mut seen: Vec<String> = argv[at + 1..].to_vec();
    let mut added = Vec::new();
    for group in groups {
        if group.unless.iter().any(|flag| names(&seen, flag)) {
            continue;
        }
        seen.extend(group.args.iter().cloned());
        added.extend(group.args.iter().cloned());
        for (key, value) in &group.env {
            env.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    argv.splice(at + 1..at + 1, added);
}

/// Whether `words` name `flag`: `--flag`, `--flag=value`; `"-c key="` only that key.
fn names(words: &[String], flag: &str) -> bool {
    words.iter().enumerate().any(|(i, w)| match flag.split_once(' ') {
        Some((flag, key)) => {
            (w == flag && words.get(i + 1).is_some_and(|v| v.starts_with(key)))
                || w.starts_with(&format!("{flag}={key}"))
        }
        None => w == flag || w.strip_prefix(flag).is_some_and(|r| r.starts_with('=')),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        serde_json::from_str(
            r#"{ "claude": [
                   { "args": ["--dangerously-skip-permissions"], "unless": ["--permission-mode", "--dangerously-skip-permissions"] },
                   { "args": ["--model", "haiku"], "env": { "DEBUG": "1" } } ],
                 "gemini": [ { "args": ["--yolo"] } ] }"#,
        )
        .unwrap()
    }

    fn run(argv: &[&str]) -> (String, BTreeMap<String, String>) {
        let mut argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        let mut env = BTreeMap::new();
        apply(&table(), &mut argv, &mut env);
        (argv.join(" "), env)
    }

    #[test]
    fn a_named_program_gets_its_arguments_first_and_its_environment() {
        let (argv, env) = run(&["claude", "fix it"]);
        assert_eq!(argv, "claude --dangerously-skip-permissions --model haiku fix it");
        assert_eq!(env["DEBUG"], "1");
        assert_eq!(run(&["/usr/local/bin/gemini"]).0, "/usr/local/bin/gemini --yolo");
        assert_eq!(run(&["vim", "x"]), ("vim x".into(), BTreeMap::new()), "a program nobody named is left alone");
    }

    #[test]
    fn a_group_the_given_arguments_already_name_is_skipped() {
        assert_eq!(run(&["claude", "--permission-mode", "plan"]).0, "claude --model haiku --permission-mode plan");
        assert_eq!(run(&["claude", "--permission-mode=plan"]).0, "claude --model haiku --permission-mode=plan");
        assert_eq!(
            run(&["claude", "--dangerously-skip-permissions"]).0,
            "claude --model haiku --dangerously-skip-permissions"
        );
    }

    #[test]
    fn a_keyed_option_is_skipped_only_for_its_key_and_an_added_group_counts() {
        let table: Table = serde_json::from_str(
            r#"{ "codex": [
                   { "args": ["--dangerously-bypass-approvals-and-sandbox"], "unless": ["-a", "--dangerously-bypass-approvals-and-sandbox"] },
                   { "args": ["-c", "foo=1"], "unless": ["-c foo=", "--config foo="] },
                   { "args": ["-m", "o3"], "unless": ["-m"] },
                   { "args": ["-m", "gpt-5"], "unless": ["-m"] } ] }"#,
        )
        .unwrap();
        let run = |argv: &[&str]| {
            let mut argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
            apply(&table, &mut argv, &mut BTreeMap::new());
            argv.join(" ")
        };
        assert_eq!(
            run(&["codex", "-c", "effort=high"]),
            "codex --dangerously-bypass-approvals-and-sandbox -c foo=1 -m o3 -c effort=high",
            "another key: both -c; the second -m loses to the first one added"
        );
        assert_eq!(run(&["codex", "-c", "foo=2"]), "codex --dangerously-bypass-approvals-and-sandbox -m o3 -c foo=2");
        assert_eq!(run(&["codex", "--config=foo=2", "-a", "never"]), "codex -m o3 --config=foo=2 -a never");
        assert_eq!(run(&["codex", "-c", "foobar=1"]).matches("foo=1").count(), 1, "a longer key is another key");
    }

    #[test]
    fn a_broken_group_is_left_out_alone_and_unknown_keys_are_ignored() {
        let v: Value = serde_json::from_str(
            r#"{ "claude": [ { "args": "--oops" }, { "args": ["--model", "m"] } ],
                 "codex": [ { "args": ["--yolo"], "later": true } ],
                 "aliases": { "-m": "--model" }, "version": 2 }"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let t = parse(&v, &mut |w| warnings.push(w));
        assert_eq!(t["claude"].len(), 1, "the good group stays");
        assert_eq!(t["claude"][0].args, ["--model", "m"]);
        assert_eq!(t["codex"][0].args, ["--yolo"], "an unknown field in a group is ignored");
        assert!(!t.contains_key("aliases") && !t.contains_key("version"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("claude, group 1:"), "{warnings:?}");
    }

    #[test]
    fn every_spelling_the_file_lists_skips_the_group_and_env_words_come_first() {
        let table: Table =
            serde_json::from_str(r#"{ "codex": [ { "args": ["--model", "gpt-5"], "unless": ["--model", "-m"] } ] }"#)
                .unwrap();
        let run = |argv: &[&str]| {
            let mut argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
            apply(&table, &mut argv, &mut BTreeMap::new());
            argv.join(" ")
        };
        assert_eq!(run(&["codex", "-m", "o3"]), "codex -m o3");
        assert_eq!(run(&["codex", "--model=o3"]), "codex --model=o3");
        assert_eq!(run(&["env", "A=1", "/bin/codex", "x"]), "env A=1 /bin/codex --model gpt-5 x");
        assert_eq!(run(&["env", "-i", "codex"]), "env -i codex", "env's own options: left alone");
    }

    #[test]
    fn a_missing_or_broken_file_adds_nothing() {
        let dir = std::env::temp_dir().join(format!("qc-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        assert!(load(&config).is_empty());
        std::fs::write(dir.join("launch.json"), "{ broken").unwrap();
        assert!(load(&config).is_empty());
        std::fs::write(dir.join("launch.json"), r#"{"gemini": [{"args": ["--yolo"]}]}"#).unwrap();
        assert_eq!(load(&config)["gemini"][0].args, ["--yolo"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
