//! A LaunchAgent that starts this session's core when the user logs in, so
//! bots' routines run after a reboot with Quoterm closed. It runs
//! `qc connect` with nothing to say: the app's own way in, which starts a
//! core with the login's environment (never the installing shell's) only if
//! none answers, and leaves a running one alone. Installed and removed only
//! by `qc routines login on|off`; the core never installs it itself.

use crate::paths::Paths;
use crate::rpc::RpcError;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The label convention of `macos_launchd.rs` (`tech.quot.core.`). It ends
/// in a word, never a number, so that file's stale-job sweep leaves it alone.
const PREFIX: &str = "tech.quot.core.";
const LAUNCHCTL: &str = "/bin/launchctl";
/// Variables that pick the session and its folders: the agent's core must be the installer's.
const SESSION: &[&str] =
    &["QC_SESSION", "QC_SOCKET", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"];

fn label(paths: &Paths) -> String {
    let session = paths.state.file_name().and_then(|s| s.to_str()).unwrap_or("default");
    format!("{PREFIX}{session}.login")
}

fn plist_path(label: &str) -> Result<PathBuf, RpcError> {
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .ok_or_else(|| RpcError::new("unavailable", "HOME is not set", "run it from your login shell"))?;
    Ok(Path::new(&home).join("Library/LaunchAgents").join(format!("{label}.plist")))
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The agent's plist: `program` at login (in the GUI login only), once.
pub(super) fn plist(label: &str, program: &[String], env: &[(String, String)], log: &Path) -> String {
    let string = |s: &str| format!("<string>{}</string>", xml(s));
    let args: String = program.iter().map(|a| string(a)).collect();
    let env: String = env.iter().map(|(k, v)| format!("<key>{}</key>{}", xml(k), string(v))).collect();
    let log = string(&log.display().to_string());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\
         <key>Label</key>{}\
         <key>ProgramArguments</key><array>{args}</array>\
         <key>EnvironmentVariables</key><dict>{env}</dict>\
         <key>RunAtLoad</key><true/><key>KeepAlive</key><false/>\
         <key>LimitLoadToSessionType</key><string>Aqua</string>\
         <key>StandardInPath</key><string>/dev/null</string>\
         <key>StandardOutPath</key>{log}<key>StandardErrorPath</key>{log}\
         </dict></plist>\n",
        string(label)
    )
}

/// `set`: Some(true) installs, Some(false) removes, None only looks.
pub(super) fn agent(paths: &Paths, set: Option<bool>, dry_run: bool) -> Result<Value, RpcError> {
    let label = label(paths);
    let file = plist_path(&label)?;
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    let service = format!("{domain}/{label}");
    let exe = std::env::current_exe().map_err(|e| RpcError::internal(format!("where is qc: {e}")))?;
    let exe = super::core_executable(&exe);
    let program = vec![exe.display().to_string(), "connect".to_string()];
    let env: Vec<(String, String)> = SESSION
        .iter()
        .filter_map(|k| Some((k.to_string(), crate::legacy::var(k).filter(|v| !v.is_empty())?)))
        .collect();
    let contents = plist(&label, &program, &env, &paths.state.join("login.log"));
    let commands: Vec<String> = match set {
        Some(true) => vec![
            format!("write {}", file.display()),
            format!("{LAUNCHCTL} bootout {service}"),
            format!("{LAUNCHCTL} bootstrap {domain} {}", file.display()),
        ],
        Some(false) => vec![format!("{LAUNCHCTL} bootout {service}"), format!("remove {}", file.display())],
        None => vec![],
    };
    if !dry_run {
        let io =
            |what: &str, e: std::io::Error| RpcError::new("io", format!("cannot {what} {}: {e}", file.display()), "");
        match set {
            Some(true) => {
                std::fs::create_dir_all(file.parent().expect("in LaunchAgents")).map_err(|e| io("create", e))?;
                crate::paths::write_atomic(&file, contents.as_bytes()).map_err(|e| io("write", e))?;
                // Loaded again so a changed plist counts; RunAtLoad starts it now (a running core is left alone).
                let _ = launchctl(&["bootout", &service]);
                launchctl(&["bootstrap", &domain, &file.display().to_string()])?;
            }
            Some(false) => {
                let _ = launchctl(&["bootout", &service]);
                match std::fs::remove_file(&file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io("remove", e)),
                    _ => {}
                }
            }
            None => {}
        }
    }
    let installed = file.is_file();
    let loaded = !dry_run && launchctl(&["print", &service]).is_ok();
    let mut out = json!({"label": label, "plist": file, "installed": installed, "loaded": loaded,
                         "program": program, "dry_run": dry_run});
    if dry_run {
        out["contents"] = contents.into();
        out["commands"] = commands.into();
    }
    Ok(out)
}

/// An agent an older release installed under the old label is replaced by
/// ours (same session, this build), then booted out and removed: one agent,
/// never two cores' worth of starts.
pub(super) fn finish_rename(paths: &Paths) {
    let old = label(paths).replacen(PREFIX, crate::legacy::OLD_LABEL, 1);
    let Ok(file) = plist_path(&old) else { return };
    if !file.is_file() {
        return;
    }
    if let Err(error) = agent(paths, Some(true), false) {
        eprintln!("qc: cannot replace the login agent {old}: {}", error.message);
        return;
    }
    let _ = launchctl(&["bootout", &format!("gui/{}/{old}", unsafe { libc::getuid() })]);
    let _ = std::fs::remove_file(&file);
}

fn launchctl(args: &[&str]) -> Result<String, RpcError> {
    let out = Command::new(LAUNCHCTL)
        .args(args)
        .output()
        .map_err(|e| RpcError::new("unavailable", format!("cannot run launchctl: {e}"), ""))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(RpcError::new("unavailable", format!("launchctl {}: {said}", args.join(" ")), ""));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_agent_runs_connect_at_login_in_the_installers_session_only() {
        let env = [("QC_SESSION".to_string(), "a&b".to_string())];
        let program = ["/Apps/Quoterm Core.app/Contents/MacOS/qc".to_string(), "connect".to_string()];
        let p = super::plist("tech.quot.core.a&b.login", &program, &env, std::path::Path::new("/s/login.log"));
        for part in [
            "<key>Label</key><string>tech.quot.core.a&amp;b.login</string>",
            "<array><string>/Apps/Quoterm Core.app/Contents/MacOS/qc</string><string>connect</string></array>",
            "<key>EnvironmentVariables</key><dict><key>QC_SESSION</key><string>a&amp;b</string></dict>",
            "<key>RunAtLoad</key><true/><key>KeepAlive</key><false/>",
            "<key>StandardInPath</key><string>/dev/null</string>",
        ] {
            assert!(p.contains(part), "{part} missing in {p}");
        }
        // Valid as plutil sees it.
        let file = crate::test_tmp().join(format!("hc-login-{}.plist", std::process::id()));
        std::fs::write(&file, &p).unwrap();
        let lint = std::process::Command::new("/usr/bin/plutil").arg("-lint").arg(&file).output().unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(lint.status.success(), "{}", String::from_utf8_lossy(&lint.stdout));
    }
}
