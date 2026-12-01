# Quoterm Core (`qc`)

`qc` runs programs and coding agents in terminals that stay alive after you leave.
Agents can start other agents, send them work, and hear back; you can attach to any terminal and take over.

Core draws nothing. Use it from your shell, an agent, or your own app.

## Install

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/q0tik/quoterm-core/releases/core/install.sh | sh
```

Windows (PowerShell):

```powershell
powershell -c "irm https://raw.githubusercontent.com/q0tik/quoterm-core/releases/core/install.ps1 | iex"
```

Builds are available for Linux and macOS on x86_64 and aarch64, and Windows on x86_64.
Linux builds are static. On Windows, templates and quoted shell commands need `sh` on PATH, such as Git for Windows provides.

Run `qc update` to update. Running terminals keep running.
When a command or app starts a stopped core, Linux and macOS load exports from
your non-interactive login shell, including macOS `.zprofile` settings. Login
PATH takes precedence. Directories available only in the calling shell are
appended. Starts through systemd or launchd also keep settings from the user
service manager, with login exports taking precedence. On Windows, programs
use the user and system environment, including PATH.

Updates and `qc server restart` keep the running core's environment.
Use `qc server start` for a stopped core or `qc server restart --fresh` to
adopt the environment of a shell outside Quoterm.
An update that starts the replacement implicitly without a saved environment
uses the platform defaults.

If saving fails, the restart still goes ahead using the start rules above.
Saved settings expire after three minutes and cannot carry over to another boot
on Linux or macOS. On Windows, a restart cut short by a fast reboot can reuse them
once. A plain SIGTERM keeps terminals and screens, but does not save settings.
The new launcher still chooses the session's location and, on macOS, whether it
starts from SSH or launchd.

See [security](docs/security.md) for the trust and signing details.

## Run it and come back

```sh
qc run cargo test                  # stream output and wait for it
qc run --bg --name web bun dev     # start it and return
qc ls                             # see live terminals
qc attach web                     # take over; Ctrl+\ detaches
qc read web --lines 100            # read without attaching
```

Closing your viewer does not end the program.
A waiting run checks in after 180 seconds by default, leaving the program running.
It prints the terminal's address so you can read it or wait again.

For a terminal you want to keep even if its program is lost, use `qc run --keep`.
Recovery starts a fresh shell, never reruns the task.
A normal exit or an explicit kill still ends it.

To show a lost kept program's last saved screen above the new shell, set
`restore_screen = true` in the same config.toml described below. It defaults
to false. Changes apply at the next recovery. A divider marks where the old
program ended; on Windows its screen is in history. `qc read` includes that
old output, so scripts reading it can match text from the lost program. Each saved screen
is consumed or discarded once, even with the setting off. A power cut that
saves nothing starts blank.

## Default shell

With no program, `qc run --bg` starts the machine's shell: `$SHELL` (or
`/bin/sh`) on Unix, PowerShell 7 on Windows if available, else Windows PowerShell.
Override it in `~/.config/quoterm-core/config.toml` (Windows:
`%APPDATA%\quoterm-core\config.toml`, or `$XDG_CONFIG_HOME/herdr-core/config.toml`
when set):

```toml
shell = ["nu"]
# Windows Git Bash (literal strings keep backslashes):
# shell = ['C:\Program Files\Git\bin\bash.exe', '--login', '-i']
```

The list is an executable followed by separate arguments, without extra path
quoting. It must contain a nonempty executable. Changes apply to the next new
shell or `keep` recovery, including recovery after a restart; no restart is
needed. Running terminals, explicit programs, and quoted command lines keep
their behavior. A bad setting reports a config error; a shell that cannot start
reports `spawn_failed`. Recovery stays pending and retries, with errors in
`core.log` (config) or `holder.log` (spawn); it never silently falls back to another shell.

## Draft wait

Sends and parent notes wait for you to send or clear an unfinished draft,
up to 60 seconds after your last key. In the same config.toml:

```toml
notes_quiet = 3 # seconds of quiet before a parent note
draft_wait = 60 # seconds a draft holds sends and notes; 0 keeps only the quiet pause
```

Both settings apply to the next delivery without restarting the core. Values must
be finite seconds that fit in a duration (a negative value means 0). If the config is invalid,
delivery uses defaults and logs the config error once in `core.log`.
Reverse sends allow at least the default 60-second draft hold.
A parent configured above 60 seconds can still outwait a child configured below
that parent's limit and cause its reverse send to time out.

## Agents run agents

Give an agent `qc --skill`. It prints the agent docs in one read, including how to delegate, wait, report back, and clean up.

[Templates](docs/templates.md) give an agent a command and a role.
After saving the reviewer example from that page:

```sh
qc templates
qc run --bg --name review reviewer "Review src/x.rs. Read-only."
qc send review "Focus on the error path."
qc read review --lines 100
```

Agents started inside a qc terminal become its children.
They can report back with `qc send` and wait for their children with `qc wait --children all`.
The parent gets notes when a child needs attention or ends.
Children end with their parent unless started with `--outlive-parent`.
On Unix, ending a terminal hangs up its program and foreground job, rather than
hunting down detached programs. Programs deliberately detached with `nohup` or
`setsid` can keep running, including background servers (their ports stay busy).
An unexpected holder loss still uses inherited cleanup tokens to end abandoned
programs, including detached ones. Windows keeps its job-object cleanup.
Terminals kept alive through an update retain their old holder's behavior until
recreated.

## Every machine

```sh
qc machine add my-ssh-host --name box
qc run --on box --cwd /srv/app cargo test
qc attach box/t3
```

Use the address returned by your run, not the example's `box/t3`.
Programs and files stay on that machine. Your local core brings its terminals into the same list.
[Machines](docs/machines.md) covers SSH, custom connections, remote files, and reconnecting.

## Status comes from the program

An agent can say it is working, done, blocked, or in error through OSC 7501, the Program Status Protocol.
Core stores what it reports. It does not guess from screen text or recognize agent brands.
A program that does not report status has none.

Use `qc get review` for a snapshot or `qc events` to follow changes.

## Build your own client

`qc schema` prints the request/response API as OpenRPC with JSON Schema.
[The API docs](schema/README.md) cover connecting, terminal streams, events, and status.
Use `qc connect` to carry the protocol over stdin and stdout, including through SSH.

## Docs

- [Commands](docs/commands.md): generated from the binary's help.
- [Machines](docs/machines.md): work across machines.
- [Templates](docs/templates.md): reusable agent roles.
- [Security](docs/security.md): access, state, and updates.
- [API](schema/README.md): build a client.

For a quick lookup, run `qc --help` or a command's help, such as `qc run --help`.
For agents, use `qc --skill`.

## Build from source

You need Rust, Zig 0.16, and just. CI pins the Rust version in [.github/workflows/ci.yml](.github/workflows/ci.yml).

```sh
git submodule update --init --depth 1
cargo build --locked -p herdr-core
just check
```

`just install` installs this checkout and restarts your core. Running terminals keep running. A running core keeps its environment; if none is running, the one it starts gets only the login's own variables (PATH, HOME, USER, SHELL, locale, SSH agent and markers, display, session paths; see `scripts/restart-core.sh`), never the rest of the build shell's.

`just docs` refreshes the command reference. `just docs-check` checks it and the examples; CI runs the same tests.

See [CONTRIBUTING.md](CONTRIBUTING.md) for contributor setup and checks.

License: [Apache-2.0](LICENSE). `qc --licenses` prints the included third-party licenses.
After a dependency change, regenerate them with `just notices`.

## Quoterm's fork

This is [q0tik/quoterm-core](https://github.com/q0tik/quoterm-core), the core
Quoterm installs, a fork of [herdrdev/herdr-core](https://github.com/herdrdev/herdr-core).
Its command is `qc`, the macOS bundle `Quoterm Core.app`, its folders
`quoterm-core` and its variables `QC_*`; the crate and its modules keep upstream's
`herdr-core` name, so upstream merges stay easy. What differs is kept in small
separate commits:

- **The rename (0.1.22-qt.7).** Older releases called the core `hc` (`herdr-core`), now `qc`.
  Until 2026-12-31 the old names keep working beside qc: `hc` (it says so on stderr, stdout
  unchanged) and `herdr-core` are links to `qc`; `HC_*` variables (and
  `HERDR_RELEASES_URL`) are read when their `QC_*` names are unset, and programs the
  core starts get both; the `herdr-core` folders (config, state, sockets, the macOS
  install) are moved to `quoterm-core` once, with a link left at the old path;
  `Herdr Core.app` becomes `Quoterm Core.app`; launchd labels `dev.herdr.core.*` become
  `tech.quot.core.*`. Release archives keep `herdr-core` and `Herdr Core.app` links, so an
  older core's `hc update` installs this qc. `legacy.rs` holds all of it;
  `scripts/quoterm-rename` made the mechanical part of the change. Kept on purpose:
  the code signing identifier `dev.herdr.core` (privacy grants and older updaters
  check it) and Windows pipe names (`\\.\pipe\herdr-core-…`: older programs find
  the core by them).

- **Release list.** `releases::FEED` (and the same address in
  `distribution/install.sh` and `install.ps1`; a test checks) is
  `https://raw.githubusercontent.com/q0tik/quoterm-core/releases`: the
  `releases` branch, with `core/latest.json`, `core/<v>/manifest.json` and the installers.
  The archives are GitHub release assets. `QC_RELEASES_URL` still points elsewhere.
- **macOS signature.** From Herdr's own list (`QC_RELEASES_URL=https://releases.herdr.dev`)
  a bundle must carry Herdr's Developer ID, as before. From Quoterm's list, identifier
  `dev.herdr.core` with Quoterm's own self-signed certificate ("Quoterm Core Signing",
  SHA-1 pinned as `macos_bundle::QUOTERM_CERTIFICATE`), an ad-hoc signature, or any
  Developer ID. `release.yml` signs with a Developer ID and notarizes when the `release`
  environment has the `APPLE_*` secrets, else with Quoterm's certificate
  (`QUOTERM_CERTIFICATE_P12`, `QUOTERM_CERTIFICATE_PASSWORD`), else ad-hoc. With the
  certificate every release has one designated requirement (`identifier "dev.herdr.core"
  and certificate root = H"…"`), so macOS asks for folder access once, not after each
  update as with ad-hoc builds. Cores before 0.1.22-qt.4 don't know the certificate: they
  move to the first signed release with the installer
  (`QC_VERSION=0.1.22-qt.5 curl -fsSL …/core/install.sh | sh`, terminals kept; 0.1.22-qt.4 was a local build only), whose new
  binary checks the signature. The bundle shows as "Quoterm Core" (`CFBundleName`,
  `CFBundleDisplayName`), its folder is `Quoterm Core.app` and its executable `qc`;
  the identifier stays.
  Windows builds are unsigned (Herdr's Azure signing only runs for Can).
- **Versions.** Quoterm releases are `X.Y.Z-qt.N`: the Nth Quoterm release on top
  of Herdr's X.Y.Z. They sort `0.1.22 < 0.1.22-qt.1 < 0.1.22-qt.2 < 0.1.23`
  (`qc update`, `--version`, the installers), so `qc --version` always tells
  ours apart and a core never goes back to an older Herdr one.

### Releasing

1. Set `version` in `crates/herdr-core/Cargo.toml` to the next `X.Y.Z-qt.N` (N counts from 1), and
   write its `## [X.Y.Z-qt.N] - YYYY-MM-DD` section in CHANGELOG.md.
2. Once CI passes, push the tag `vX.Y.Z-qt.N`. `release.yml` builds all five
   targets and publishes a GitHub **pre-release** (archives and `manifest.json`).
   On the release list it writes `core/<v>/manifest.json` and the prerelease channel.
   To try it, point a machine at that channel:
   `QC_RELEASES_URL=https://raw.githubusercontent.com/q0tik/quoterm-core/releases/prerelease`,
   or install one version with `QC_VERSION=X.Y.Z-qt.N`.
   A published release never changes: re-running its tag passes only if the
   build has exactly the published files (`scripts/same-release`), and
   `core/<v>/manifest.json` is never rewritten. To fix a release, release the next N.
3. To give it to everyone, run `gh workflow run promote.yml -f version=X.Y.Z-qt.N`:
   GitHub's latest release, `core/latest.json`, `core/install.sh` and `install.ps1`.

raw.githubusercontent.com caches files for about five minutes. A stale
`latest.json` still names a complete older release (a manifest holds full URLs
and sha256s, and assets never change), so checks and installs keep working
and pick up the new version a little later.

### Catching up with upstream

```sh
git fetch upstream --tags
git switch -c q0tik/upstream-sync origin/master
git merge upstream/master        # conflicts: keep the three changes above
cargo test --locked
```

Open a PR to `master`, and merge it with a **merge commit**, not a squash, so
upstream's commits stay shared history and the next merge only brings new
ones. When upstream releases X.Y.Z, the next Quoterm release is `X.Y.Z-qt.1`.
