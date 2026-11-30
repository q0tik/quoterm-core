
# Mail: messages that wait, and answers that find their conversation

`hc send` types text into a terminal and forgets it. `hc mail` keeps each
message on disk until it is read, types it into the agent when it can take
it, types it again into the agent's next program if it restarted before
reading, and sends every answer back to the conversation the question came
from. Mail stays on this machine.

Who you are: inside a terminal, that terminal's agent (`t7`), and only while
an agent reports status there: a plain shell in a terminal has no mailbox and
is refused (`not_an_agent`). In a terminal leading a bot's conversation, you
are that conversation (`bot:cto#th12`, below). Outside every terminal (a
person's own shell, a script, the app) you are `owner`, the person.
`hc mail ls --mailbox owner` reads the owner's mailbox from anywhere.

## When mail arrives

It comes as your input, tagged:

```text
<hc mail="m42" from="owner" thread="th7" reply="hc mail reply m42" forward="hc mail send AGENT TEXT --in m42">Is the release ready?</hc>
```

- Answer with exactly the command it names, so the answer lands in the same
  conversation: `hc mail reply m42 "Yes: tagged v1.4, CI green."` Never answer
  the owner with a new `hc mail send owner`: it is refused while the owner
  waits for your answer (`unanswered`), because that answer would land in a
  new conversation.
- Mail that needs no answer: `hc mail ack m42`. A reply also counts as read.
- To pass it on, use the `forward` command it names, with the agent and your
  text: `hc mail send reviewer "Check y.rs" --in m42`. Passing on your own
  message counts as reading it, but its answer is still yours to send, with
  `hc mail reply m42` once the help is back: until then it still counts as
  waiting for your answer (`unanswered`, `reply` without an id). The help
  that comes back is for m42, not a question to you.
- `again="2"`: the same message once more, because your program restarted
  (or another agent began in your terminal, even in `while :; do claude; done`)
  before it was read. If you already handled `m42`, don't do it twice: answer
  or ack it. A second `hc mail reply m42` returns your first answer
  (`duplicate: true`) and sends nothing; `--again` sends another.
- `owed="1"`: your turn ended without an answer or ack, so it comes once more.
  If you did the work, only answer or ack it. Unanswered at your next turn's
  end, or 10 minutes on, it is forgotten: the owner sees it, an agent that sent
  it is told. `blocked` owes nothing yet; `idle` and `error` owe without retyping.
- `from="mail"`: a notice from the core (a message of yours bounced, or went
  unanswered). Ack it.
- `re="m40"`: this message answers your `m40`.

Long answers: `hc mail reply m42 < answer.txt` (an id alone reads the answer
from what is piped in). Write longer text to a file and send its path (at
most 16 KiB per message). Control characters are dropped from messages.

## Send, delegate, list

```sh
hc mail send t7 "Review src/x.rs"                 # a new conversation (th8)
hc mail send reviewer "Same for y.rs" --in m42    # inside m42's conversation
hc mail send owner "Deploy finished" --new        # a new one while you owe an answer
hc mail ls                                        # your mail, with states
hc mail ls --mailbox owner                        # the owner's mailbox
hc mail ls --thread th7                           # one conversation
hc mail ls --label card=12 --all                  # the conversation a card points to
hc mail label th7 card=12                         # mark a conversation (card= removes)
```

States: `queued` (kept, not typed yet; `why` says what it waits for),
`delivering`, `delivered` (typed into the recipient; the owner's arrive at
once), `read` (acked, or passed on with `send --in`), `answered`, `bounced`
(its recipient finished or was removed: it went nowhere else, and the sender
gets a notice). Mail is typed only into the agent that reports status, while
that very process is in front (not its shell, not a wrapper's `sleep`) and not
blocked, after a person's unsent draft, like `hc send`. `reply` without an id,
and the guard on `send owner`, count only mail typed into you (or passed on)
and neither answered nor acked. Mail survives core restarts and crashes;
`attempts` counts how often it was typed. A planned restart finishes the
message it is typing first: only a crash can leave one half typed.

## Bots' conversations

A bot's conversation has an address, `bot:cto#th12` (`hc --skill bots`). Mail
to it is typed only into the terminal leading it, else waits and wakes it; in
that terminal you are the conversation, and mail without `--in` stays in its
thread. Mail to a terminal that leads or led one goes to the conversation.
`hc mail ls --conversation bot:cto#th12`: its thread, and mail to or from it.
Refused, nothing kept, with a hint: `no_conversation` (`bot:cto` alone is the
owner's way to its `direct`: reply, `--new`, or `hc item add`),
`direct_owner_only` (`direct` is the owner's and its bot's alone),
`own_conversation` (a task writes to the owner in itself, never `--new`),
`reserved_label`. The owner: `hc mail nudge m42`, `hc mail ack m42 --for
bot:cto#th12`, `hc mail digest`; a routine's answer reaches them read unless
`hc mail reply m42 "..." --attention`.

## Known limits

- One agent is told from the next by who reads the terminal: its foreground
  group's leader, or the oldest process other than it reading the terminal (an
  agent under a wrapper without job control). A program the agent runs on the
  terminal (an editor) counts as the agent while it runs: mail waits for it.
- Who reported status last (with its start time: a reused pid is another) is
  saved at once. If it is gone when a core starts, mail waits for the next
  report. One that last reported to an older core is whoever reads the terminal
  when this core looks: a wrapper's `sleep` then can get mail, never read.
- Windows has no process groups: two agents in turn under one shell look like
  one. An agent that decided at its start the terminal takes no status reports
  (Claude Code 2.1.332 does if it can't read the answer in 2 s) has no mailbox.
- A turn that ends while the core is down owes nothing (the next one does).
  Owed mail counts from its last typing. Mail retyped as owed whose agent then
  dies goes to the next one marked owed, not `again`, and can be forgotten 10
  minutes after it was owed while that agent still works on it.
