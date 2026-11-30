# Commands

Generated from the built binary's help. Do not edit by hand.
Run `just docs` to refresh it and `just docs-check` to check it.

[Start here](../README.md) for a short tour.

## hc

```text
hc - run programs and coding agents in terminals that stay alive

Usage: hc <command> [options]
       hc               pick a terminal and attach (new… on top)

Terminals
  run <cmd|template> [task]   run it and wait like a shell (--bg: don't wait)
  ls                          list live terminals (--all: finished too)
                              --table prints a table even when piped
  get <t>                     show one terminal
  attach [t]                  put this terminal on it (ctrl+\ detaches)
  read <t>                    print its screen and history
  kill <t>                    end its program
  rm <t>                      remove a finished terminal
  label <t> k=v...            set labels
  keep <t> [--off]            recover lost terminals in place (also run --keep)
                              signal death recovers too; streams end on loss, reattach

Talk to programs
  send <t> <text>             paste text and press enter
  keys <t> <keys...>          press keys: enter, esc, up, ctrl+c
  interrupt <t>               press the stop key, report what happened
  wait <t>                    wait until it stops working (--output X: until it prints X,
                              --children: your helpers). Use it instead of sleep.
  mail send|reply|ack|ls|label|nudge|digest
                              messages kept until read, answers back in their
                              conversation (--skill: Mail)
  item add|ls|show|ask|answer|done|...
                              work cards for the owner, questions it answers
                              (hc item --help)
  bots [show|wake|restart]    bots: a folder, a conversation per piece of work
  routines [run|login]        bots' routines on a schedule; login on: start the
                              core at login so they run with the app closed
  put <t> <file>              send a file beside it, print where it landed

No terminal
  exec [--on m] <cmd>         run it, print exactly what it wrote, exit with its code
                              (-i: feed it what is piped in)
  file read|write|edit [--on m] <path>
                              a file here or there: print it, write what is piped
                              in, or replace exact text (--old X --new Y)

More
  templates                   list templates
  events                      follow changes live
  server start|stop|status|restart
                              stop parks kept terminals; next start resumes them or opens shells
  update [--version X|--from <file>]   latest release, at least X, or a build
  machine add|ls|login|update|rename|rm   other machines, over ssh or a command
                              (--via 'fly ssh console -a x --pty=false -C')
  connect                     the API over stdin/stdout (ssh box hc connect)
  schema                      the API as JSON Schema, for app builders

<t> is an address like t7 or t1b, or a name. In a terminal, attach, read, get,
kill, rm, wait and interrupt pick one when it's left out.
Options: --json (default when piped; run and read print text), -V --version,
--licenses (what hc includes, and their licenses).
Per command: hc <command> --help
Settings: ~/.config/herdr-core/config.toml. notes = false: hc types nothing
on its own (no notes to parent agents, no <hc> tags on messages).
shell = ["nu"] overrides the shell for new terminals and keep recovery.
draft_wait = 60: seconds a draft holds sends and notes after your last key;
0 keeps only the quiet pause. Changes apply to the next delivery.

Examples
  hc run --on vps "cd app && npm test"     like ssh, in a terminal that stays
  hc run --bg claude                       Claude Code in a new terminal
  hc attach t3                             take it over
  hc run reviewer "review src/x.rs"        a template with a task

Agent? Run: hc --skill
```

## hc attach

```text
Put this terminal on a core terminal (detach: ctrl+\)

Usage: hc attach [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json               JSON output even in a terminal
      --observe            Watch only: never type or resize
      --history <HISTORY>  Scrollback lines to show first (main screen only) [default: 0]
  -h, --help               Print help
```

## hc bots

```text
Bots: named agents with a folder, a conversation per piece of work, and routines

Usage: hc bots [OPTIONS] [COMMAND]

Commands:
  show     One bot, with its conversations and routines
  wake     Wake a conversation now (bot, thread): its terminal starts if it has none
  restart  Start a conversation over (bot, thread); on direct, a new direct conversation, the old one archived
  help     Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc bots restart

```text
Start a conversation over (bot, thread); on direct, a new direct conversation, the old one archived

Usage: hc bots restart [OPTIONS] <BOT> <THREAD>

Arguments:
  <BOT>     The bot's id
  <THREAD>  The conversation's thread (`th12`)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc bots show

```text
One bot, with its conversations and routines

Usage: hc bots show [OPTIONS] <BOT>

Arguments:
  <BOT>  The bot's id (its folder under bots/)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc bots wake

```text
Wake a conversation now (bot, thread): its terminal starts if it has none

Usage: hc bots wake [OPTIONS] <BOT> <THREAD>

Arguments:
  <BOT>     The bot's id
  <THREAD>  The conversation's thread (`th12`)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc connect

```text
Speak the protocol over stdin/stdout (`ssh box hc connect`)

Usage: hc connect [OPTIONS]

Options:
      --json               JSON output even in a terminal
      --session <SESSION>  The hc session to reach, like HC_SESSION (one command that reads the same in sh, cmd and PowerShell)
  -h, --help               Print help
```

## hc events

```text
Follow fact changes as they happen (one JSON line each when piped)

Usage: hc events [OPTIONS]

Options:
      --json                       JSON output even in a terminal
      --terminal <TERMINAL>        Only this terminal
      --children-of <CHILDREN_OF>  Only children of this terminal
      --label <K=V>                Only terminals carrying all of these labels (repeatable)
      --doc <NAME>                 Documents by name (repeatable); a name ending in `*` is a prefix. Naming narrows, so documents alone hear only them — name a terminal for both
  -h, --help                       Print help
```

## hc exec

```text
Run one program without a terminal, here or on a machine: exactly what it wrote, and its exit code

Usage: hc exec [OPTIONS] <ARGV>...

Arguments:
  <ARGV>...  Program and arguments, run as given (no shell)

Options:
      --json               JSON output even in a terminal
      --on <MACHINE>       Run it on another machine (see `hc machine ls`)
      --cwd <CWD>          Working directory (default: where hc runs; through the API, the core's; with --on, that machine's home)
      --env <K=V>          Set on top of the core's environment, key=value (repeatable)
      --timeout <TIMEOUT>  Seconds before it and everything it started are ended (default 60, at most 600)
  -i, --stdin              Feed what is piped into hc to its stdin
  -h, --help               Print help
```

## hc file

```text
Read, write or edit a file here or on a machine: an agent's hands there

Usage: hc file [OPTIONS] <COMMAND>

Commands:
  read   Print a text file, or lines of it (--offset, --limit)
  write  Write what is piped in as the file, making missing folders
  edit   Replace exact text found once (--old X --new Y, repeatable); all or none
  help   Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc file edit

```text
Replace exact text found once (--old X --new Y, repeatable); all or none

Usage: hc file edit [OPTIONS] --old <OLD> --new <NEW> <PATH>

Arguments:
  <PATH>  The file: absolute, or from `cwd`

Options:
      --json          JSON output even in a terminal
      --on <MACHINE>  On another machine (see `hc machine ls`)
      --cwd <CWD>     Where a relative path starts (default: where hc runs; through the API, the core's; with --on, that machine's home)
      --old <OLD>     Exact text found once in the file (repeatable, paired with --new in order)
      --new <NEW>     What replaces it
  -h, --help          Print help
```

## hc file read

```text
Print a text file, or lines of it (--offset, --limit)

Usage: hc file read [OPTIONS] <PATH>

Arguments:
  <PATH>  The file: absolute, or from `cwd`

Options:
      --json             JSON output even in a terminal
      --on <MACHINE>     On another machine (see `hc machine ls`)
      --cwd <CWD>        Where a relative path starts (default: where hc runs; through the API, the core's; with --on, that machine's home)
      --offset <OFFSET>  The first line to give, from 1
      --limit <LIMIT>    At most this many lines (default: all, up to 8 MB)
  -h, --help             Print help
```

## hc file write

```text
Write what is piped in as the file, making missing folders

Usage: hc file write [OPTIONS] <PATH>

Arguments:
  <PATH>  The file: absolute, or from `cwd`

Options:
      --json          JSON output even in a terminal
      --on <MACHINE>  On another machine (see `hc machine ls`)
      --cwd <CWD>     Where a relative path starts (default: where hc runs; through the API, the core's; with --on, that machine's home)
  -h, --help          Print help
```

## hc get

```text
Show one terminal

Usage: hc get [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc interrupt

```text
Press the stop key and report what happened

Usage: hc interrupt [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json               JSON output even in a terminal
      --timeout <TIMEOUT>  Seconds to watch for an effect (default 10)
  -h, --help               Print help
```

## hc item

```text
Items: work cards for the owner, with questions the owner answers: add, ls, show, ask, done...

Usage: hc item [OPTIONS] <COMMAND>

Commands:
  add      Add an item for work the owner should see (the owner: only for a bot, --bot ID)
  ls       Items: yours (the owner's: all), needs-you first; --everyone, --agent t7|bot:cto, --all
  show     One item with its feed, its questions and the state of each mail it sent
  set      Change your item: fields, status, a comment with it; reopen a closed one
  comment  Comment on an item (the owner's comment goes to its agent as mail)
  ask      Ask the owner: --ask Q --option A --option "B | why" --recommended 2, repeatable
  answer   The owner answers: --question q1 --pick 2, or --text "...", repeatable
  link     Link a URL or a line of text (PR #7, a path) to your item; --remove takes it off
  done     Close an item as done, with an optional --note
  cancel   Close an item as cancelled, with a --reason
  help     Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help

An item is a card of your work for the owner: a title, what "done" means, a
status, a feed of what happened, questions with choices, and links. The core
keeps it (`hc item ...`, kept on disk before each command returns). The owner
sees items in their window and answers your questions there; each answer
comes back to you as mail, in this terminal.

Add one when the owner should see the work, or before you ask them anything:

```sh
hc item add --title "Release 1.4" --done-means "v1.4 tagged, CI green" --status in-progress
hc item comment i12 --text "Report in report.md"     # or --text-file report.md
hc item ask i12 --comment "Reviewer is out until Monday." \
  --ask "Merge without the review?" --option "Merge now" --option "Wait | reviewer back Monday" --recommended 2
hc item set i12 --status waiting --note "CI on macOS"
hc item link i12 https://github.com/o/r/pull/7 "PR #7"
hc item done i12 --note "v1.4 tagged"                # or: hc item cancel i12 --reason "..."
```

- Ask the owner with `hc item ask`, never as text on your screen and never by
  `hc mail send owner`. Each `--option` and `--recommended` belongs to the
  `--ask` before it; up to 5 questions, 8 options each; a question without
  options takes a text answer. Earlier open questions stay open unless
  `--replace`.
- Statuses: planned, in-progress, waiting (with `--note`: what for),
  needs-you (asking does it), done, cancelled (with `--reason`). The last
  answer turns needs-you back to in-progress. A closed item takes comments,
  and you reopen it with `--status in-progress`.
- Every text flag has a `-file` twin (`--text-file F`, `-` for stdin).
- `--expected-version N` (the version you read) writes only if nothing changed
  meanwhile; else `conflict` (exit 12): read `hc item show i12 --after e45`
  and decide again.
- You write only your own items (`not_yours`); you read anyone's
  (`hc item ls --everyone`, `--agent t7`, `hc item show i12`).

## When the owner answers

```text
<hc mail="m57" from="owner" thread="th9" item="i12" show="hc item show i12" ack="hc mail ack m57">i12 "Release 1.4": the owner answered.
q1 Merge without the review? → 2. Wait
Status: in-progress, version 6. Nothing else is open.</hc>
```

Read the item (`show`), act on it, then run the `ack` command: only that marks
it read. Until then a restart types it into your next program again
(`again="2"`). `hc mail reply` does not take an item's mail: comment in the
item instead. The owner's comments, and their done or cancel, come the same
way.

After you start, and after mail tagged `again`: `hc item ls` shows your open
items and their questions.

## For the owner

Outside every terminal you are the owner: `hc item ls` shows everyone's,
`hc item answer i12 --question q1 --pick 2` (or `--text "..."`, or both;
repeat `--question` to answer several in one message), `hc item comment`,
`done` and `cancel` reach the agent as mail. An agent whose terminal is gone
takes no answer (`finished`, exit 11): cancel the item or mark it done. For a
bot, the owner adds the item: `hc item add --bot cto --title "..."`.
```

## hc item add

```text
Add an item for work the owner should see (the owner: only for a bot, --bot ID)

Usage: hc item add [OPTIONS] --title <TITLE>

Options:
      --json                       JSON output even in a terminal
      --title <TITLE>              One line, at most 200 characters
      --description <DESCRIPTION>  Markdown, at most 20 000 characters
      --description-file <FILE>    
      --done-means <DONE_MEANS>    When it can be closed
      --done-means-file <FILE>     
      --status <STATUS>            planned (the default) or in-progress
      --in <ID>                    The message (`m42`) or thread (`th7`) it comes from: its mail goes in that thread
      --bot <ID>                   The owner adds it for a bot (`cto`): it gets its own task conversation
      --link <REF>                 Links: a URL (http, https) or a line of text (`PR #7`, a path, a branch)
  -h, --help                       Print help
```

## hc item answer

```text
The owner answers: --question q1 --pick 2, or --text "...", repeatable

Usage: hc item answer [OPTIONS] --question <QN> <ID>

Arguments:
  <ID>  

Options:
      --json                  JSON output even in a terminal
      --question <QN>         A question (`q1`); the --pick and --text after it answer it
      --pick <N>              The choice (from 1)
      --text <TEXT>           Your own answer
      --text-file <FILE>      
      --expected-version <N>  
  -h, --help                  Print help
```

## hc item ask

```text
Ask the owner: --ask Q --option A --option "B | why" --recommended 2, repeatable

Usage: hc item ask [OPTIONS] --ask <QUESTION> <ID>

Arguments:
  <ID>  

Options:
      --comment <CONTEXT>          What the owner should know first (`--comment` on the command line)
      --json                       JSON output even in a terminal
      --comment-file <FILE>        
      --ask <QUESTION>             A question (one line); the --option and --recommended after it are its own
      --option <LABEL[ | DETAIL]>  A choice of the last --ask: "LABEL" or "LABEL | DETAIL" (at most 8)
      --recommended <N>            The choice of the last --ask you suggest (from 1)
      --replace                    Withdraw the item's open questions (else they stay open)
      --expected-version <N>       
  -h, --help                       Print help

Notes:
  Ask the owner here, never as text on screen or by mail: each --option and --recommended
  belongs to the --ask before it. The answer comes back as mail (<hc mail=... item=...>):
  read it with hc item show, act, then hc mail ack it.
```

## hc item cancel

```text
Close an item as cancelled, with a --reason

Usage: hc item cancel [OPTIONS] <ID>

Arguments:
  <ID>  

Options:
      --json                  JSON output even in a terminal
      --reason <REASON>       Why, one line
      --reason-file <FILE>    
      --expected-version <N>  
  -h, --help                  Print help
```

## hc item comment

```text
Comment on an item (the owner's comment goes to its agent as mail)

Usage: hc item comment [OPTIONS] <ID>

Arguments:
  <ID>  

Options:
      --json                  JSON output even in a terminal
      --text <TEXT>           At most 16 KiB
      --text-file <FILE>      
      --expected-version <N>  
  -h, --help                  Print help
```

## hc item done

```text
Close an item as done, with an optional --note

Usage: hc item done [OPTIONS] <ID>

Arguments:
  <ID>  

Options:
      --json                  JSON output even in a terminal
      --note <NOTE>           The outcome, one line
      --note-file <FILE>      
      --expected-version <N>  
  -h, --help                  Print help
```

## hc item link

```text
Link a URL or a line of text (PR #7, a path) to your item; --remove takes it off

Usage: hc item link [OPTIONS] <ID> <REF>...

Arguments:
  <ID>      
  <REF>...  URLs (http, https) or lines of text (`PR #7`)

Options:
      --json                  JSON output even in a terminal
      --remove                Remove them instead
      --expected-version <N>  
  -h, --help                  Print help
```

## hc item ls

```text
Items: yours (the owner's: all), needs-you first; --everyone, --agent t7|bot:cto, --all

Usage: hc item ls [OPTIONS]

Options:
      --agent <AGENT>    Whose: a terminal (`t7`, a name), a bot's conversation (`bot:cto#th13`) or every one of a bot (`bot:cto`)
      --json             JSON output even in a terminal
      --everyone         Everyone's (an agent sees its own by default, the owner everyone's)
      --status <STATUS>  Only these statuses (overrides --all and --closed-days)
      --all              Every closed item too, however old
      --closed-days <N>  Closed items of the last N days (default 7; 0: none)
      --needs-you        Only items waiting for the owner (= --status needs-you)
  -h, --help             Print help
```

## hc item set

```text
Change your item: fields, status, a comment with it; reopen a closed one

Usage: hc item set [OPTIONS] <ID>

Arguments:
  <ID>  

Options:
      --expected-version <N>       Write only if the item is still at this version
      --json                       JSON output even in a terminal
      --title <TITLE>              
      --description <DESCRIPTION>  An empty one clears it
      --description-file <FILE>    
      --done-means <DONE_MEANS>    
      --done-means-file <FILE>     
      --status <STATUS>            planned, in-progress, waiting (with --note), needs-you (with --comment or an open question), done or cancelled (with --reason). A closed item reopens as planned or in-progress
      --note <NOTE>                Waiting: what for. Done: the outcome. One line, at most 200 characters
      --note-file <FILE>           
      --reason <REASON>            Cancelled: why
      --reason-file <FILE>         
      --comment <COMMENT>          A comment written with it, before the status
      --comment-file <FILE>        
  -h, --help                       Print help

Notes:
  waiting needs --note (what it waits for), cancelled needs --reason, needs-you needs --comment
  or an open question. A closed item reopens with --status planned or in-progress.
  Pass --expected-version (the version you read) to write only if nothing changed meanwhile.
```

## hc item show

```text
One item with its feed, its questions and the state of each mail it sent

Usage: hc item show [OPTIONS] <ID>

Arguments:
  <ID>  The item (`i12` or `12`)

Options:
      --after <EVENT>  Only events after this one (`e41`)
      --json           JSON output even in a terminal
  -h, --help           Print help
```

## hc keep

```text
Keep a live terminal after loss (--off disables)

Usage: hc keep [OPTIONS] <TERMINAL>

Arguments:
  <TERMINAL>  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json  JSON output even in a terminal
      --off   Keep this live terminal after loss. Existing streams end with the loss reason; reattach after `restarted`
  -h, --help  Print help
```

## hc keys

```text
Press named keys (enter, esc, up, ctrl+c, alt+x, f5, a...)

Usage: hc keys [OPTIONS] <TERMINAL> <KEYS>...

Arguments:
  <TERMINAL>  The terminal: `t7`, a name, or `machine/t7`
  <KEYS>...   Key names: enter, esc, tab, up, ctrl+c, alt+x, f5, a, ...

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc kill

```text
End a terminal's program (hangup, then escalate)

Usage: hc kill [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc label

```text
Set labels (key=value; key= removes)

Usage: hc label [OPTIONS] <TERMINAL> <K=V>...

Arguments:
  <TERMINAL>  The terminal: `t7`, a name, or `machine/t7`
  <K=V>...    Labels to set, key=value; `key=` removes one

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc ls

```text
List live terminals

Usage: hc ls [OPTIONS]

Options:
      --all          Include finished terminals
      --json         JSON output even in a terminal
      --label <K=V>  Only terminals carrying all of these labels (repeatable)
      --table        Print a table even when output is piped
  -h, --help         Print help
```

## hc machine

```text
Other machines, reached over ssh

Usage: hc machine [OPTIONS] <COMMAND>

Commands:
  add     Add a machine you reach with ssh: hc machine add vps
  ls      List the machines added here
  login   Log in again (a password or code) after the machine says it needs one. On Windows: reconnect once its SSH keys work
  update  Copy this hc there and restart hc there (its terminals keep running)
  rename  Give a machine a new name here
  rm      Forget a machine (its terminals keep running there)
  help    Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc machine add

```text
Add a machine you reach with ssh: hc machine add vps

Usage: hc machine add [OPTIONS] [TARGET]

Arguments:
  [TARGET]  How ssh reaches it: `vps`, `can@10.0.0.7`, `can@10.0.0.7:2222`, a Host from ~/.ssh/config

Options:
      --json               JSON output even in a terminal
      --via <COMMAND>      Reach it with this command instead of ssh: it is given a shell line to run there as its last argument, like ssh (`ssh -p 2222 -i key user@ip`, `fly ssh console -a app --pty=false -C`). It must pass bytes both ways untouched and ask nothing. Needs --name. On Windows, a program and its arguments (CommandLineToArgvW split, no shell), with the remote line appended as one argument, no console window; Unix stays an sh line. WSL: --via 'wsl.exe -d Ubuntu -e sh -c' --name wsl
      --temp               Mark it short-lived (a sandbox for a task), so clients can show it apart from machines that stay. hc treats it like any other; remove it with `hc machine rm`
      --install            Copy this hc there when it has none or one too old, without asking (for scripts; in a terminal you are asked)
      --name <NAME>        What to call it here (default: the target's host)
      --session <SESSION>  The hc session on that machine (default: its default)
  -h, --help               Print help
```

## hc machine login

```text
Log in again (a password or code) after the machine says it needs one. On Windows: reconnect once its SSH keys work

Usage: hc machine login [OPTIONS] <MACHINE>

Arguments:
  <MACHINE>  The machine's name

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc machine ls

```text
List the machines added here

Usage: hc machine ls [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc machine rename

```text
Give a machine a new name here

Usage: hc machine rename [OPTIONS] <MACHINE> <NEW_NAME>

Arguments:
  <MACHINE>   The machine's name now
  <NEW_NAME>  Its new name. Addresses with the old one stop working

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc machine rm

```text
Forget a machine (its terminals keep running there)

Usage: hc machine rm [OPTIONS] <MACHINE>

Arguments:
  <MACHINE>  The machine's name

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc machine update

```text
Copy this hc there and restart hc there (its terminals keep running)

Usage: hc machine update [OPTIONS] <MACHINE>

Arguments:
  <MACHINE>  The machine's name

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc mail

```text
Messages between agents and the owner, kept until read: send, reply, ack, ls, label

Usage: hc mail [OPTIONS] <COMMAND>

Commands:
  send    Send a message to an agent (t7, a name) or `owner`; --in m42 joins its conversation (and reads your own m42)
  reply   Answer a message: it goes to its sender, in its conversation
  ack     Mark messages read that need no answer
  ls      Messages with their state: yours, --mailbox owner, --thread th7, --label card=12, --all
  label   Set a conversation's labels (card=12; key= removes)
  nudge   The owner asks again: type an unanswered message into its agent once more
  digest  What has waited for the owner more than a day, by bot
  help    Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help

Bots' conversations:
  A bot's conversation has an address, bot:cto#th12. Mail to it is typed only into
  the terminal leading it now; without one it waits (why: waking, bot_busy, paused)
  and wakes it. In that terminal you are the conversation: your mail is from
  bot:cto#th12, and mail you send without --in stays in its thread. Mail to a
  terminal that leads or once led a conversation goes to the conversation.
  hc mail ls --conversation bot:cto#th12 lists its thread and mail to or from it.

Refused, nothing kept (exit 1; an unknown bot is not_found, exit 3):
  no_conversation    bot:cto alone is only the owner's way into its direct
                     conversation: answer in one (hc mail reply), ask in a new
                     one (hc mail send bot:cto "..." --new), or hc item add
  direct_owner_only  direct is the owner's and its bot's alone: a worker started
                     from it reports on screen or with hc send; the bot writes to
                     others from a task
  own_conversation   a task, routine or ask writes to the owner in itself, never
                     --new: a new topic is a new task
  reserved_label     bot, conv, kind, item, routine, from, archived are the core's

The owner: hc mail nudge m42 types unanswered mail again; hc mail ack m42 --for
bot:cto#th12 says no answer is needed; hc mail digest lists what waited a day. A
routine's answer reaches the owner read unless sent with --attention.
```

## hc mail ack

```text
Mark messages read that need no answer

Usage: hc mail ack [OPTIONS] <ID>...

Arguments:
  <ID>...  Messages read that need no answer (`m42`)

Options:
      --for <MAILBOX>  The owner only: ack for this mailbox (`bot:cto#th12`), when its answer is not needed
      --json           JSON output even in a terminal
  -h, --help           Print help
```

## hc mail digest

```text
What has waited for the owner more than a day, by bot

Usage: hc mail digest [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc mail label

```text
Set a conversation's labels (card=12; key= removes)

Usage: hc mail label [OPTIONS] <THREAD> <K=V>...

Arguments:
  <THREAD>  The thread (`th7`)
  <K=V>...  Labels to set, key=value; `key=` removes one

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc mail ls

```text
Messages with their state: yours, --mailbox owner, --thread th7, --label card=12, --all

Usage: hc mail ls [OPTIONS]

Options:
      --json                         JSON output even in a terminal
      --mailbox <MAILBOX>            Whose mail (to or from them): `owner`, `t7` or a name. Default: yours
      --thread <THREAD>              One conversation (`th7`)
      --conversation <CONVERSATION>  A bot's conversation (`bot:cto#th12`): its thread, and mail to or from it elsewhere
      --id <ID>                      One message (`m42`)
      --label <K=V>                  Threads with these labels (`card=12`)
      --state <STATE>                Only these states (queued, delivering, delivered, read, answered, bounced)
      --all                          Every mailbox
  -h, --help                         Print help
```

## hc mail nudge

```text
The owner asks again: type an unanswered message into its agent once more

Usage: hc mail nudge [OPTIONS] <ID>

Arguments:
  <ID>  The message to type again (`m42`)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc mail reply

```text
Answer a message: it goes to its sender, in its conversation

Usage: hc mail reply [OPTIONS] <[ID] TEXT>...

Arguments:
  <[ID] TEXT>...  [ID] TEXT, as typed

Options:
      --again      Answer again although you already answered it
      --json       JSON output even in a terminal
      --attention  The owner should see this one (a routine's answer otherwise reaches them read)
  -h, --help       Print help
```

## hc mail send

```text
Send a message to an agent (t7, a name) or `owner`; --in m42 joins its conversation (and reads your own m42)

Usage: hc mail send [OPTIONS] <TO> <TEXT>

Arguments:
  <TO>    Who gets it: an agent's terminal (`t7` or a name), a bot's conversation (`bot:cto#th12`; the owner may write `bot:cto` for its direct one) or `owner`
  <TEXT>  The message (at most 16 KiB; longer goes in a file)

Options:
      --in <ID>      Join a conversation: a message (`m42`) or thread (`th7`); without it, the conversation's own thread (yours or the recipient's, in a bot's), else a new one. A message of yours passed on this way counts as read (its answer is still owed)
      --json         JSON output even in a terminal
      --label <K=V>  Thread labels, key=value (`card=12`)
      --new          A new conversation: although the owner waits for your answer, or a new ask to a bot (`bot:cto`)
  -h, --help         Print help
```

## hc put

```text
Send a local file beside a terminal (on its machine); prints where it landed

Usage: hc put [OPTIONS] <TERMINAL> <FILE>

Arguments:
  <TERMINAL>  The terminal: `t7`, a name, or `machine/t7`
  <FILE>      The file's name, kept so `.png` stays `.png` (CLI: the local file to send)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc read

```text
Print a terminal's screen and history

Usage: hc read [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json           JSON output even in a terminal
      --lines <LINES>  Lines of history above the screen [default: 0]
  -h, --help           Print help
```

## hc rm

```text
Remove a finished terminal

Usage: hc rm [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]  The terminal: `t7`, a name, or `machine/t7`

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc routines

```text
Bots' routines: list them (--bot cto), or run one now

Usage: hc routines [--bot <BOT>]
       hc routines <COMMAND>

Commands:
  run    Run a routine now, whatever its schedule: hc routines run cto/weekly-audit
  login  Start the core when you log in, so routines run with Quoterm closed (macOS): on, off or status
  help   Print this message or the help of the given subcommand(s)

Options:
      --bot <BOT>  One bot's routines (`cto`)
      --json       JSON output even in a terminal
  -h, --help       Print help

A routine is bots/<bot>/routines/<name>.md beside bot.md, read fresh each minute:
  ---
  every: weekly mon 10:00   (hourly, daily HH:MM, weekdays HH:MM, or 5 cron fields; local time)
  once: 2026-12-12T10:00    (instead of every; ISO 8601)
  on: forgotten             (also run when an answer in the bot's conversations is forgotten)
  check: <shell line>       (run first in the bot's folder; not exit 0 skips the run)
  missed: once              (once: run the latest missed run up to 6 h late; skip)
  fresh: yes                (yes: a new agent each run; no: continue the last)
  notify: attention         (attention: the owner hears only reply --attention; always; never)
  enabled: yes
  ---
  The message each run sends.

Each run is mail from the owner into the routine's own conversation (kind routine),
never direct; the bot answers it with hc mail reply <id>. That conversation is its
history: runs with their answers, skips as notices (hc mail ls --conversation bot:<bot>#<thread>).
In hc routines --json, last.skipped says why a run was skipped (missed, check, paused)
and last.failed why it could not start (its notice stays unread for the owner).
login on|off|status (macOS): a LaunchAgent starts the core at login, so routines
run with the app closed (--dry-run shows it, changing nothing).
```

## hc routines login

```text
Start the core when you log in, so routines run with Quoterm closed (macOS): on, off or status

Usage: hc routines login [OPTIONS] <ACTION>

Arguments:
  <ACTION>  [possible values: on, off, status]

Options:
      --dry-run  Show the LaunchAgent and the launchctl commands; change nothing
      --json     JSON output even in a terminal
  -h, --help     Print help
```

## hc routines run

```text
Run a routine now, whatever its schedule: hc routines run cto/weekly-audit

Usage: hc routines run [OPTIONS] <ROUTINE>

Arguments:
  <ROUTINE>  `bot/name` (`cto/weekly-audit`)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc run

```text
Start a program, or a template by name with its task: hc run reviewer "review src/x.rs"

Usage: hc run [OPTIONS] [ARGV]...

Arguments:
  [ARGV]...  Program and arguments, or a template name and its task. With neither argv nor line: that machine's own shell

Options:
      --json               JSON output even in a terminal
      --name <NAME>        Name, unique among live terminals: 1-32 of a-z 0-9 - _ 
      --cwd <CWD>          Working directory (default: where hc runs; through the API, the core's; with --on, that machine's home)
      --on <MACHINE>       Run it on another machine (see `hc machine ls`); its address is `machine/t7`
      --label <K=V>        Labels, key=value (repeatable)
      --parent <PARENT>    Parent terminal (default: the terminal it is started from)
      --no-parent          No parent, even when started from a terminal
      --no-notify          Don't type notes about it into its parent
      --outlive-parent     Keep it running when its parent's program ends (by default it ends too)
      --rm                 Remove it right after it exits (once a waiting parent has the exit code)
      --keep               Recover a lost terminal in place using its OSC 7577 resume command, if available, or a shell
      --bg                 Start it and come back at once (a server, several workers)
      --timeout <TIMEOUT>  Seconds before a wait checks in, leaving it running (default: config `wait_timeout`, else 180)
  -h, --help               Print help
```

## hc schema

```text
Every API method with its JSON Schema, for app builders

Usage: hc schema [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc send

```text
Paste text into a terminal and press Enter (waits for a person's unfinished draft)

Usage: hc send [OPTIONS] <TERMINAL> <TEXT>

Arguments:
  <TERMINAL>  The terminal: `t7`, a name, or `machine/t7`
  <TEXT>      Pasted, then submitted with Enter

Options:
      --force              Type even if the program is blocked (it may answer its dialog)
      --json               JSON output even in a terminal
      --if <STATUS>        Only type if the status is exactly this [possible values: idle, working]
      --wait               Then wait for the turn this send started
      --timeout <TIMEOUT>  With wait: seconds before it checks in (default: config, else 180)
  -h, --help               Print help
```

## hc server

```text
Start, stop or inspect the core

Usage: hc server [OPTIONS] <COMMAND>

Commands:
  start    Start a stopped core using this shell's environment
  stop     
  status   
  restart  Restart the core with its existing environment. Running programs stay alive
  help     Print this message or the help of the given subcommand(s)

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc server restart

```text
Restart the core with its existing environment. Running programs stay alive.

If the core is stopped, it starts with the platform's default environment. Use --fresh to take this shell's environment.

Usage: hc server restart [OPTIONS]

Options:
      --fresh
          Take this shell's environment for new terminals; run from a terminal outside Herdr

      --json
          JSON output even in a terminal

  -h, --help
          Print help (see a summary with '-h')
```

## hc server start

```text
Start a stopped core using this shell's environment

Usage: hc server start [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc server status

```text
Usage: hc server status [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc server stop

```text
Usage: hc server stop [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc templates

```text
Templates you can run by name (~/.config/herdr-core/templates)

Usage: hc templates [OPTIONS]

Options:
      --json  JSON output even in a terminal
  -h, --help  Print help
```

## hc update

```text
Swap this hc for another build and restart (terminals keep running)

Usage: hc update [OPTIONS]

Options:
      --from <FILE>      A herdr-core binary to use (default: download the latest release)
      --json             JSON output even in a terminal
      --version <X.Y.Z>  At least this release (`0.1.4`): nothing changes when this hc is already that or newer
      --force            Allow an older version (saved state only moves forward), or a release of another protocol generation
  -h, --help             Print help
```

## hc wait

```text
Wait for your children (--children any) or one terminal; a message to you also ends it

Usage: hc wait [OPTIONS] [TERMINAL]

Arguments:
  [TERMINAL]
          The terminal; with `children`, whose children (default: the caller)

Options:
      --children <CHILDREN>
          Wait on children instead: all = until none is working, any = next news or a message to you.
          
          `all`: until none of the children is working (one that hasn't reported yet counts as working). `any`: the parent's unseen news (a turn ended, it blocked, it hit an error, it exited), else the next child to stop working; for the parent itself, also a message typed into it while it worked (reason `message`). A child with a sent launch task counts as working until its turn advances past delivery, or it reports done, blocked, error, or exits. Startup idle does not complete that task in either mode. Without a launch task, idle still counts as stopped.
          
          [possible values: any, all]

      --json
          JSON output even in a terminal

      --output <OUTPUT>
          For programs, not agents: end when output printed after the wait started contains this text (plain text, escape sequences stripped). Blocked, error or exit end it too

      --timeout <TIMEOUT>
          Seconds before it checks in (default: config `wait_timeout`, else 180)

  -h, --help
          Print help (see a summary with '-h')
```
