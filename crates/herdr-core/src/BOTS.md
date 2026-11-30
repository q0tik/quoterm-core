
# Bots: agents with an address, woken by mail, asleep when quiet

A bot is a template with a mailbox: a folder `bots/<id>/` beside
`templates/` in the config home (`~/.config/herdr-core/bots/cto/`). Its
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
| `task` | one per item | `hc item add` from a bot's conversation, or the owner's "new task" |
| `routine` | one per routine | its first run |
| `ask` | one per request | another agent: `hc mail send bot:cto "…" --new` |

## When you lead a conversation

A fresh agent starts with the bot's body and a tag naming its conversation:

```text
<hc conversation="bot:cto#th13" kind="task" item="i13" show="hc item show i13" history="hc mail ls --thread th13">…</hc>
```

`HC_BOT`, `HC_BOT_DIR` and `HC_CONV` say the same in your environment, and
the terminal has labels `bot`, `conv`, `kind`. Mail to your conversation is
typed into you as usual; answer it with `hc mail reply`. Mail you send without
`--in` stays in your conversation. Its history is in the mail
(`hc mail ls --thread th13`), not in your memory: a woken agent may be new.

## Sleep and waking

- A conversation other than `direct` sleeps after 30 minutes `idle` or
  `done` with no mail waiting and no live terminal it started (`hc run`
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

## Commands

```sh
hc bots                      # every bot, its conversations and their state
hc bots show cto --json      # one bot, with its routines
hc bots wake cto th13        # start its terminal now
hc bots restart cto th13     # a fresh agent, no resume
hc bots restart cto th7      # on direct: a new direct conversation, th7 archived
```

`state`: `live`, `asleep`, `waking`, `busy` (no room yet), `paused`.
`events.subscribe` sends a `bots` event when a conversation's state changes.
