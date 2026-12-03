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
//! `-c=key=v`). Arguments go right after the program, before the given ones. Only the CLI applies it, so a client that builds its own
//! argv (the app) never gets them twice.

use serde::Deserialize;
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
    std::fs::read_to_string(config.with_file_name("launch.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Adds what `table` says for `argv`'s program (by its file name) to `argv` and `env`.
pub fn apply(table: &Table, argv: &mut Vec<String>, env: &mut BTreeMap<String, String>) {
    let Some(program) = argv.first() else { return };
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let Some(groups) = table.get(name.strip_suffix(".exe").unwrap_or(name)) else { return };
    let mut seen: Vec<String> = argv[1..].to_vec();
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
    argv.splice(1..1, added);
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
