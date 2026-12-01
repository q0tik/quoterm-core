//! hc became qc (Quoterm Core) in 0.1.22-qt.7. Until [`UNTIL`] (two releases
//! or 30 days) the old names keep working: the `hc` and `herdr-core`
//! commands, HC_* variables, the herdr-core folders (moved to quoterm-core,
//! a link left in their place), Herdr Core.app and dev.herdr.core labels.
//!
//! A line that keeps an old name on purpose names the new one too (qc, QC_),
//! so scripts/quoterm-rename leaves it alone.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

/// The last day the old names work; `hc` says so on every run.
pub const UNTIL: &str = "2026-12-31";
/// The folder our config, state and sockets live in, under each XDG home.
pub const DIR: &str = "quoterm-core";
/// The same folder before qc.
const OLD_DIR: &str = "herdr-core";
/// The executable's old name: older updaters, installers and the cores of
/// other machines run it (a link to qc now).
pub const OLD_EXE: &str = "herdr-core";
/// Commands kept beside qc until the old names go.
pub const OLD_COMMANDS: [&str; 2] = ["hc", OLD_EXE];
/// The macOS bundle's old name (a link to Quoterm Core.app once moved).
pub const OLD_BUNDLE: &str = "Herdr Core.app";
/// The old prefix of our launchd labels (now tech.quot.core.).
pub const OLD_LABEL: &str = "dev.herdr.core.";

// --- Names -----------------------------------------------------------------

/// What `argv0` calls us: "qc", or an older name ("hc", "herdr-core"). A
/// staged copy counts as its name: `.herdr-core.new.123`, `hc.exe`.
fn name_of(argv0: &OsStr) -> &'static str {
    let file = Path::new(argv0).file_name().map(|s| s.to_string_lossy().to_ascii_lowercase());
    match file.as_deref().map(|f| f.trim_start_matches('.').split('.').next().unwrap_or_default()) {
        Some("hc") => "hc",
        Some("herdr-core") => "herdr-core",
        _ => "qc",
    }
}

fn called_as() -> &'static str {
    std::env::args_os().next().map_or("qc", |a| name_of(&a))
}

/// What `--version` calls this build. Older updaters, installers and the app
/// check a candidate for `hc `, so run by an old name it still says hc.
pub fn version_name() -> &'static str {
    if called_as() == "qc" { "qc" } else { "hc" }
}

/// The one line `hc` writes on stderr: never for qc's own runs (a core, a
/// holder, an app's or a machine's connection), whose stderr nobody reads.
pub fn warning(argv0: &OsStr, first: Option<&OsStr>) -> Option<String> {
    let internal = first
        .and_then(OsStr::to_str)
        .is_some_and(|a| matches!(a, "serve" | "hold" | "connect" | "__resume") || a.starts_with("--hc-"));
    (name_of(argv0) == "hc" && !internal).then(|| format!("hc is now qc; hc stops working after {UNTIL}"))
}

// --- Variables -------------------------------------------------------------

/// The older name of our variable: QC_X was HC_X (_QC_X was _HC_X), and
/// QC_RELEASES_URL was HERDR_RELEASES_URL.
pub fn old_var(name: &str) -> Option<String> {
    if name == "QC_RELEASES_URL" {
        return Some("HERDR_RELEASES_URL".into());
    }
    let (lead, rest) = name.split_once("QC_")?;
    (lead.is_empty() || lead == "_").then(|| format!("{lead}HC_{rest}"))
}

/// Our variable `name` (QC_X), else its older name (HC_X).
pub fn var_os(name: &str) -> Option<OsString> {
    pick(name, |key| std::env::var_os(key))
}

/// [`var_os`] as text: None when unset or not UTF-8.
pub fn var(name: &str) -> Option<String> {
    var_os(name)?.into_string().ok()
}

fn pick(name: &str, get: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    get(name).or_else(|| get(&old_var(name)?))
}

/// Whether `key` is our variable `name` by either of its names (Windows: any case).
pub fn is_var(key: &OsStr, name: &str) -> bool {
    let eq = crate::platform::environment_key_eq;
    eq(key, name) || old_var(name).is_some_and(|old| eq(key, &old))
}

/// Both names of our variable, new first: what a program the core starts
/// gets, so tools that only know HC_* keep working.
pub fn both(name: &str) -> impl Iterator<Item = String> {
    std::iter::once(name.to_string()).chain(old_var(name))
}

// --- Folders and files ------------------------------------------------------

/// `path` with its quoterm-core folder called by its old name: for names
/// derived from a path that must not change with the move.
pub fn old_path(path: &str) -> String {
    path.replace(&format!("/{DIR}/"), &format!("/{OLD_DIR}/"))
}

/// `base/quoterm-core`, moving `base/herdr-core` there first if it is still
/// a real folder; the old one only when it could not be moved.
pub fn home(base: &Path) -> PathBuf {
    let (old, new) = (base.join(OLD_DIR), base.join(DIR));
    // Silent: a CLI's stderr is its JSON error. What could not move stays in use.
    let _ = move_leaving_link(&old, &new);
    if new.symlink_metadata().is_err() && old.symlink_metadata().is_ok() { old } else { new }
}

/// After `hc update` from an older release put this build where the old
/// one was, in the folders installs put commands in: `herdr-core` becomes
/// `qc` (a link left at the old name), and an `hc` link to it points at qc.
/// Only entries that run this very build are touched.
pub fn rename_commands() {
    let Ok(me) = std::env::current_exe().and_then(|e| e.canonicalize()) else { return };
    let mut dirs: Vec<PathBuf> = var_os("QC_INSTALL_DIR").map(PathBuf::from).into_iter().collect();
    dirs.extend(std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| Path::new(&h).join(".local/bin")));
    dirs.dedup();
    for dir in dirs {
        let (old, new) = (dir.join(OLD_EXE), dir.join("qc"));
        if old.canonicalize().ok().as_ref() != Some(&me) {
            continue;
        }
        let made = match kind(&old) {
            Kind::Real => move_leaving_link(&old, &new),
            // A link (into a macOS bundle): qc beside it, to the same build.
            _ if kind(&new) == Kind::Missing => std::fs::read_link(&old).and_then(|to| {
                let to = to.with_file_name("qc");
                let moved = PathBuf::from(to.to_string_lossy().replace(&format!("/{OLD_DIR}/"), &format!("/{DIR}/")));
                crate::platform::link(if moved.exists() { &moved } else { &to }, &new, false)
            }),
            _ => Ok(()),
        };
        let hc = dir.join("hc");
        let relinked = match std::fs::read_link(&hc) {
            Ok(to) if to == Path::new(OLD_EXE) => replace_link(Path::new("qc"), &hc),
            _ => Ok(()),
        };
        if let Err(error) = made.and(relinked) {
            eprintln!("qc: cannot give {} its new name: {error}", old.display());
        }
    }
}

/// Removes a link (Windows makes a link to a folder a folder of its own kind).
fn remove_link(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))
}

/// `at` becomes a link to `target` in one step.
fn replace_link(target: &Path, at: &Path) -> io::Result<()> {
    let staged = at.with_file_name(format!(".qc-link-{}", crate::platform::random_hex()));
    crate::platform::link(target, &staged, false)?;
    std::fs::rename(&staged, at).inspect_err(|_| drop(std::fs::remove_file(&staged)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Missing,
    Link,
    Empty,
    Real,
}

fn kind(path: &Path) -> Kind {
    match path.symlink_metadata() {
        Err(_) => Kind::Missing,
        Ok(m) if m.file_type().is_symlink() => Kind::Link,
        Ok(m) if m.is_dir() && std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_none()) => Kind::Empty,
        Ok(_) => Kind::Real,
    }
}

/// One step of a move, each a single atomic call, so a crash between any two
/// leaves a state the next run finishes from. `tmp` is old's hidden sibling.
#[derive(Debug, PartialEq)]
enum Step {
    /// A link to new's name at tmp.
    Link,
    /// tmp and old trade places: old is the link, tmp the data.
    Swap,
    /// tmp (the data) becomes new.
    Finish,
    /// Filesystems that can't swap: old moved to new...
    Move,
    /// ...then the link at tmp into old's place.
    Place,
    /// A link at tmp nothing needs.
    Drop,
    /// An empty new, made by someone before the move: old's data goes there.
    Free,
    Done,
    /// Both hold data: nothing is touched, new is used.
    Conflict,
}

fn next(old: Kind, new: Kind, tmp: Kind, swaps: bool) -> Step {
    use Kind::*;
    match (old, tmp) {
        (Link, Real | Empty) if new == Missing => Step::Finish,
        (Link, Link) => Step::Drop,
        (Missing, Link) if new != Missing => Step::Place,
        (Missing, Link) => Step::Drop,
        (Missing, Real | Empty) if new == Missing => Step::Finish,
        (Real | Empty, Missing) => match new {
            Missing => Step::Link,
            Empty => Step::Free,
            _ => Step::Conflict,
        },
        (Real | Empty, Link) => match new {
            Missing if swaps => Step::Swap,
            Missing => Step::Move,
            _ => Step::Conflict,
        },
        (Real | Empty, _) => Step::Conflict,
        _ => Step::Done,
    }
}

fn tmp_of(old: &Path) -> PathBuf {
    let name = old.file_name().unwrap_or_default().to_string_lossy();
    old.with_file_name(format!(".{name}.qc-move"))
}

/// Takes one step towards `new` holding what `old` held, with a link to it
/// at `old`. False once nothing is left to do.
fn step(old: &Path, new: &Path, swaps: &mut bool) -> io::Result<bool> {
    let tmp = tmp_of(old);
    match next(kind(old), kind(new), kind(&tmp), *swaps) {
        Step::Link => crate::platform::link(Path::new(new.file_name().unwrap_or_default()), &tmp, old.is_dir())?,
        Step::Swap => match crate::platform::exchange(&tmp, old) {
            Err(e) if matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput) => *swaps = false,
            result => result?,
        },
        Step::Finish => crate::platform::rename_noreplace(&tmp, new)?,
        Step::Move => crate::platform::rename_noreplace(old, new)?,
        Step::Place => std::fs::rename(&tmp, old)?,
        Step::Drop => remove_link(&tmp)?,
        Step::Free => std::fs::remove_dir(new)?,
        Step::Done | Step::Conflict => return Ok(false),
    }
    Ok(true)
}

/// Moves `old` (a folder or a file) to its sibling `new` and leaves a link to
/// it at `old`, for whatever still knows only the old path. Idempotent, safe
/// to run from several processes at once, and a crash at any point leaves
/// something the next run finishes. Where links can't be made (Windows
/// without the right), nothing moves: the old path stays in use.
pub fn move_leaving_link(old: &Path, new: &Path) -> io::Result<()> {
    // Unit tests run with the machine's own HOME: they move only their scratch.
    #[cfg(test)]
    if !old.starts_with(crate::test_tmp()) {
        return Ok(());
    }
    let tmp = tmp_of(old);
    // Already moved, or never there: no lock, a few stats. A fresh install
    // gets the link too, so an older release (a downgrade) finds the same data.
    if matches!(kind(old), Kind::Link | Kind::Missing) && kind(&tmp) == Kind::Missing {
        if kind(old) == Kind::Missing && kind(new) != Kind::Missing {
            return match crate::platform::link(Path::new(new.file_name().unwrap_or_default()), old, new.is_dir()) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
                _ => Ok(()),
            };
        }
        return Ok(());
    }
    let lock_path = old.with_file_name(format!("{}.lock", tmp.file_name().unwrap_or_default().to_string_lossy()));
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path)?;
    lock.lock()?;
    let mut swaps = true;
    for _ in 0..16 {
        if !step(old, new, &mut swaps)? {
            let _ = std::fs::remove_file(&lock_path);
            return Ok(());
        }
    }
    Err(io::Error::other("the move did not settle"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hc_and_herdr_core_are_old_names_of_qc() {
        let name = |s: &str| name_of(OsStr::new(s));
        assert_eq!(name("/x/.local/bin/qc"), "qc");
        assert_eq!(name("/x/Quoterm Core.app/Contents/MacOS/qc"), "qc");
        assert_eq!(name("hc"), "hc");
        assert_eq!(name("HC.exe"), "hc");
        assert_eq!(name("/x/bin/herdr-core"), "herdr-core");
        assert_eq!(name("/tmp/.qc.new.123"), "qc", "a staged copy is qc");
        assert_eq!(name("/x/bin/.herdr-core.new.42"), "herdr-core", "an older updater checks its staged copy");
        assert_eq!(name("/x/bin/herdr-core.staged"), "herdr-core");
        let warn = |argv0: &str, first: Option<&str>| warning(OsStr::new(argv0), first.map(OsStr::new));
        assert_eq!(warn("hc", Some("ls")).unwrap(), format!("hc is now qc; hc stops working after {UNTIL}"));
        assert!(warn("hc", None).is_some());
        for internal in ["serve", "hold", "connect", "__resume", "--hc-launchd", "--hc-install-bundle"] {
            assert_eq!(warn("hc", Some(internal)), None, "{internal}");
        }
        assert_eq!(warn("qc", Some("ls")), None);
        assert_eq!(warn("herdr-core", Some("ls")), None, "older updaters and machines call this one");
    }

    /// Every QC_ variable named in the source: its old name works, and no
    /// code reads one past [`var_os`].
    #[test]
    fn every_qc_variable_falls_back_to_its_hc_name() {
        assert_eq!(old_var("QC_SESSION").as_deref(), Some("HC_SESSION"));
        assert_eq!(old_var("_QC_RESPONSIBLE_PID").as_deref(), Some("_HC_RESPONSIBLE_PID"));
        assert_eq!(old_var("QC_RELEASES_URL").as_deref(), Some("HERDR_RELEASES_URL"));
        assert_eq!(old_var("XDG_STATE_HOME"), None);
        assert_eq!(old_var("X_QC_Y"), None);
        let mut names = std::collections::BTreeSet::new();
        let mut direct = Vec::new();
        let word = regex_free_names;
        for file in sources(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
            let text = std::fs::read_to_string(&file).unwrap();
            for (n, line) in text.lines().enumerate() {
                names.extend(word(line));
                if ["env::var(\"QC_", "env::var_os(\"QC_", "env::var(\"_QC_", "env::var_os(\"_QC_"]
                    .iter()
                    .any(|d| line.contains(d))
                {
                    direct.push(format!("{}:{}", file.display(), n + 1));
                }
            }
        }
        assert!(direct.is_empty(), "read with legacy::var_os so HC_ still works: {direct:?}");
        assert!(names.len() >= 30, "{names:?}");
        for name in &names {
            let old = old_var(name).unwrap();
            let env = |set: Vec<(&str, &str)>| {
                let set: Vec<(String, String)> = set.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                move |key: &str| set.iter().find(|(k, _)| k == key).map(|(_, v)| OsString::from(v))
            };
            assert_eq!(pick(name, env(vec![(name, "new"), (&old, "old")])).unwrap(), "new", "{name} wins");
            assert_eq!(pick(name, env(vec![(&old, "old")])).unwrap(), "old", "{old} still works");
            assert_eq!(pick(name, env(vec![])), None);
            assert!(is_var(OsStr::new(&old), name) && is_var(OsStr::new(name), name));
            assert_eq!(both(name).collect::<Vec<_>>(), [name.to_string(), old]);
        }
    }

    /// `"QC_X"` and `"_QC_X"` literals on a line.
    fn regex_free_names(line: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (i, _) in line.match_indices("QC_") {
            let start = if line[..i].ends_with("\"_") { i - 1 } else { i };
            if !line[..start].ends_with('"') {
                continue;
            }
            let name: String = line[start..]
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            if line[start + name.len()..].starts_with('"') && name.len() > 3 {
                found.push(name);
            }
        }
        found
    }

    fn sources(dir: PathBuf) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(sources(path));
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
        files
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::test_tmp().join(format!("qc-legacy-{name}-{}", crate::platform::random_hex()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn data(old: &Path) {
        std::fs::create_dir_all(old.join("default")).unwrap();
        std::fs::write(old.join("default/terminals.json"), "[1]").unwrap();
    }

    fn moved(old: &Path, new: &Path) {
        assert_eq!(std::fs::read_to_string(new.join("default/terminals.json")).unwrap(), "[1]");
        assert_eq!(std::fs::read_to_string(old.join("default/terminals.json")).unwrap(), "[1]", "through the link");
        assert_eq!(kind(old), Kind::Link);
        assert_eq!(std::fs::read_link(old).unwrap(), Path::new(new.file_name().unwrap()), "relative");
        let left: Vec<_> = std::fs::read_dir(old.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2, "no temporary or lock left: {left:?}");
    }

    #[test]
    fn a_crash_at_any_step_of_a_move_is_finished_by_the_next_run() {
        for swaps in [true, false] {
            for crash_after in 0..4 {
                let dir = scratch("crash");
                let (old, new) = (dir.join("herdr-core"), dir.join("quoterm-core"));
                data(&old);
                let mut can_swap = swaps;
                for _ in 0..crash_after {
                    step(&old, &new, &mut can_swap).unwrap();
                }
                // Whatever runs next (a CLI, a core) sees one consistent folder or the old one.
                let seen = home(&dir);
                assert!(seen == new || seen == old, "{seen:?}");
                moved(&old, &new);
                move_leaving_link(&old, &new).unwrap();
                moved(&old, &new);
                std::fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn a_move_is_idempotent_and_leaves_fresh_installs_and_conflicts_alone() {
        let dir = scratch("idem");
        let (old, new) = (dir.join("herdr-core"), dir.join("quoterm-core"));
        assert_eq!(home(&dir), new, "fresh: nothing to move, no link made");
        assert_eq!(kind(&old), Kind::Missing);
        // Once the new one exists, the old name links to it (an older release finds the same data).
        std::fs::create_dir(&new).unwrap();
        assert_eq!(home(&dir), new);
        assert_eq!(std::fs::read_link(&old).unwrap(), Path::new("quoterm-core"));
        remove_link(&old).unwrap();
        std::fs::remove_dir(&new).unwrap();
        data(&old);
        std::fs::create_dir(&new).unwrap(); // empty: made before the move, say by `mkdir -p`
        for _ in 0..3 {
            assert_eq!(home(&dir), new);
            moved(&old, &new);
        }
        // Data in both: neither is touched, the new one is used.
        let other = scratch("conflict");
        let (old, new) = (other.join("herdr-core"), other.join("quoterm-core"));
        data(&old);
        data(&new);
        assert_eq!(home(&other), new);
        assert_eq!(kind(&old), Kind::Real);
        // A file moves the same way (a plain install's binary).
        let (bin_old, bin_new) = (other.join("herdr-core.bin"), other.join("qc.bin"));
        std::fs::write(&bin_old, "elf").unwrap();
        move_leaving_link(&bin_old, &bin_new).unwrap();
        assert_eq!(std::fs::read_to_string(&bin_old).unwrap(), "elf");
        assert_eq!(kind(&bin_new), Kind::Real);
        std::fs::remove_dir_all(dir).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn concurrent_moves_end_in_one_folder() {
        let dir = scratch("race");
        let (old, new) = (dir.join("herdr-core"), dir.join("quoterm-core"));
        data(&old);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (old, new) = (old.clone(), new.clone());
                std::thread::spawn(move || move_leaving_link(&old, &new).unwrap())
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        moved(&old, &new);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
