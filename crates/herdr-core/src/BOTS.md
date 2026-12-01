
# Bots: agents with an address, woken by mail, asleep when quiet

A bot is a template with a mailbox: a folder `bots/<id>/` beside
`templates/` in the config home (`~/.config/quoterm-core/bots/cto/`). Its
`bot.md` is read fresh on every use, in the template format: `name` (shown),
`description`, `command` (run by `sh -c`), `cwd` (default: the bot's folder;
`~` works), `ready`, `submit`, `stop`, `paste_gap_ms`, and `paused: yes` to
stop it waking. The body is what a fresh agent of the bot hears first.
Unknown fields are the app's (`agent`, `model`, `account`, `permissions`).

A bot is not a process. Its conversations are: each is a mail thread with an
address, `bot:cto#th12`, led by at most one terminal at a time.

| Kind | How many | Opened by |
|---|---|---|
| `direct` | one per bot | the owner writing to `bot:cto` |
| `task` | one per item | `qc item add` from a bot's conversation, or the owner's "new task" |
| `routine` | one per routine | its first run |
| `ask` | one per request | another agent: `qc mail send bot:cto "…" --new` |

## When you lead a conversation

A fresh agent starts with the bot's body and a tag naming its conversation:

```text
<qc conversation="bot:cto#th13" kind="task" item="i13" show="qc item show i13" history="qc mail ls --thread th13">…</qc>
```

`QC_BOT`, `QC_BOT_DIR` and `QC_CONV` say the same in your environment, and
the terminal has labels `bot`, `conv`, `kind`. Mail to your conversation is
typed into you as usual; answer it with `qc mail reply`. Mail you send without
`--in` stays in your conversation. Its history is in the mail
(`qc mail ls --thread th13`), not in your memory: a woken agent may be new.

## Sleep and waking

- A conversation other than `direct` sleeps after 30 minutes `idle` or
  `done` with no mail waiting and no live terminal it started (`qc run`
  children end with their parent, so a parent with workers stays up). Before
  its terminal ends, the core keeps the resume command its agent reported
  (OSC 7577) in the thread.
- Mail to a sleeping conversation waits (`why: waking`) and wakes it: a new
  terminal runs the resume command if there is one, else the bot's command
  with its body. Mail to any terminal that ever led it goes to the
  conversation, so a worker reporting to its old terminal wakes it.
- A message typed but not answered when the conversation went to sleep goes
  back to the queue and is typed again (`again`) on the next waking; it does
  not wake the conversation by itself.
- At most 4 live conversations per bot, `direct` aside (it never waits). A
  fifth puts to sleep the one quiet longest, if quiet for 2 minutes and
  otherwise free to sleep; else its mail waits (`why: bot_busy`).
- `paused: yes`: nothing wakes, mail waits (`why: paused`).

## Routines

A routine is a file in the bot's folder, `routines/<name>.md` (name like the
bot's id), read fresh each minute:

```markdown
---
every: weekly mon 10:00
missed: once
fresh: yes
notify: attention
enabled: yes
---
Audit the process: what is stuck, what closed, what repeats. Answer this message with the result.
```

- `every`: `hourly`, `daily HH:MM`, `weekdays HH:MM`, `weekly mon HH:MM`, or
  5 cron fields (`*/15 9-17 * * mon-fri`), in local time. Or `once:
  2026-12-12T10:00` (ISO 8601, local unless it says `Z` or `+03:00`).
- `on: forgotten`: also (or only) run when an answer owed by one of the bot's
  conversations is forgotten; the run lists them (`Forgotten answers: m42 (bot:cto#th13)`).
- `check: <shell line>`: run first in the bot's folder; anything but exit 0
  skips the run.
- `missed`: `once` (default) runs the latest run missed while the core was
  away, if it is at most 6 h late; `skip` skips it. A run is on time within 2 min.
- `fresh: yes` (default): each run gets a new agent; `no` continues the last.
- `notify`: `attention` (default: the owner hears only of an answer sent with
  `--attention`), `always`, `never`.
- `enabled: no` turns it off; `paused: yes` in `bot.md` skips its runs.

Each run is a message from the owner into the routine's own conversation
(`kind=routine`, labels `bot`, `kind`, `routine`), never `direct`. The agent
answers it with `qc mail reply <id>`. That conversation is the history: every
run with its state and answer, every skip as a read notice from `mail`
(`routine skipped (missed|check|paused): …`), every failed start as an unread
one (`routine failed: …`). A routine never seen to run counts from when its file
was last written.

`qc routines [--bot cto]` lists them with `next_ms` and `last`; `qc routines run
cto/weekly-audit` runs one now. Events: `routine` with `{routine, thread,
message, skipped}`.

So routines run after a reboot with the app closed, `qc routines login on`
(macOS) installs a LaunchAgent (`tech.quot.core.<session>.login`) that runs
`qc connect` at login: the app's own way in, which starts the core with the
login's environment if none answers. `off` removes it, `status` shows it,
`--dry-run` shows the plist and the launchctl commands without changing anything.

## Commands

```sh
qc bots                      # every bot, its conversations and their state
qc bots show cto --json      # one bot, with its routines
qc bots wake cto th13        # start its terminal now
qc bots restart cto th13     # a fresh agent, no resume
qc bots restart cto th7      # on direct: a new direct conversation, th7 archived
                             # (its agent is told: previous="qc mail ls --thread th7")
```

`state`: `live`, `asleep`, `waking`, `busy` (no room yet), `paused`.
`events.subscribe` sends a `bots` event when a conversation's state changes.
