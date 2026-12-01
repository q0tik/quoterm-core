An item is a card of your work for the owner: a title, what "done" means, a
status, a feed of what happened, questions with choices, and links. The core
keeps it (`qc item ...`, kept on disk before each command returns). The owner
sees items in their window and answers your questions there; each answer
comes back to you as mail, in this terminal.

Add one when the owner should see the work, or before you ask them anything:

```sh
qc item add --title "Release 1.4" --done-means "v1.4 tagged, CI green" --status in-progress
qc item comment i12 --text "Report in report.md"     # or --text-file report.md
qc item ask i12 --comment "Reviewer is out until Monday." \
  --ask "Merge without the review?" --option "Merge now" --option "Wait | reviewer back Monday" --recommended 2
qc item set i12 --status waiting --note "CI on macOS"
qc item link i12 https://github.com/o/r/pull/7 "PR #7"
qc item done i12 --note "v1.4 tagged"                # or: qc item cancel i12 --reason "..."
```

- Ask the owner with `qc item ask`, never as text on your screen and never by
  `qc mail send owner`. Each `--option` and `--recommended` belongs to the
  `--ask` before it; up to 5 questions, 8 options each; a question without
  options takes a text answer. Earlier open questions stay open unless
  `--replace`.
- Statuses: planned, in-progress, waiting (with `--note`: what for),
  needs-you (asking does it), done, cancelled (with `--reason`). The last
  answer turns needs-you back to in-progress. A closed item takes comments,
  and you reopen it with `--status in-progress`.
- Every text flag has a `-file` twin (`--text-file F`, `-` for stdin).
- `--expected-version N` (the version you read) writes only if nothing changed
  meanwhile; else `conflict` (exit 12): read `qc item show i12 --after e45`
  and decide again.
- You write only your own items (`not_yours`); you read anyone's
  (`qc item ls --everyone`, `--agent t7`, `qc item show i12`).

## When the owner answers

```text
<qc mail="m57" from="owner" thread="th9" item="i12" show="qc item show i12" ack="qc mail ack m57">i12 "Release 1.4": the owner answered.
q1 Merge without the review? → 2. Wait
Status: in-progress, version 6. Nothing else is open.</qc>
```

Read the item (`show`), act on it, then run the `ack` command: only that marks
it read. Until then a restart types it into your next program again
(`again="2"`). `qc mail reply` does not take an item's mail: comment in the
item instead. The owner's comments, and their done or cancel, come the same
way.

After you start, and after mail tagged `again`: `qc item ls` shows your open
items and their questions.

## For the owner

Outside every terminal you are the owner: `qc item ls` shows everyone's,
`qc item answer i12 --question q1 --pick 2` (or `--text "..."`, or both;
repeat `--question` to answer several in one message), `qc item comment`,
`done` and `cancel` reach the agent as mail. An agent whose terminal is gone
takes no answer (`finished`, exit 11): cancel the item or mark it done. For a
bot, the owner adds the item: `qc item add --bot cto --title "..."`.
