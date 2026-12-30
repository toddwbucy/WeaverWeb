# Brief, 2026-12-30: programs that talk to an agent

**On the operator's approval of 2026-12-30.** A program of a person's may send messages to one agent
and read the replies. It gets a name, an owner, one agent and a key of its own. It loads and unloads
nothing.

The contract is `docs/project/contract-programs-v1.md`, the first file of this act. A program's
author reads that page and nothing else, so a word of it that the code cannot keep is changed there
first.

## Ruled out before the first line

- **No program is named in this repository,** and no use of one. The contract's example is called
  `example`.
- **No ask of a program reaches a connector by a road of its own.** It takes the ask that a person's
  turn takes, with the same first record, the same places and the same bounds.
- **No text of a message and no reply in a row, a log line or the audit.** A digest of the text is
  kept, and both are read from the agent's trace.
- **No key in an address, a log line or a row.** Its digest alone is kept.
- **The server never sends a message a second time by itself.**

## Who reads what moves

A turn is asked by a browser's session or a hooks session today (`link::listener::Asker`:
`session_id`, and `hooks` beside it). A program is a third. `Asker` gets one member `through` with
the three in it, so no reader can take the session's number of a program. Every reader is listed in
the first pull request's body, file and line, before code: the check under the hold, the audit's
principal, the person's share of places, the hooks' door, the decision's sequence, the playing on,
and the loop's reload.

Under the hold a program's ask checks: the program not ended, its owner enabled, the owner's `turn`
on that agent still held, and the agent the program's own. **An owner who loses the right stops the
program at its next ask,** with no row to change.

## The children, each a draft on the act's branch

1. **The entry.** Migration `0094`: `program` (identity `pg-`, name, agent, owner, the key's digest,
   the day's most, made, ended and by whom) and `program_message` (program, number, run, the text's
   digest and length, turn, state, times). The audit gets a principal `program` with the owner as
   its person and the program's identity beside. The pages: a list on the agent's page for who may
   talk to it, and four writes, make, renew the key, set the day's count, end. A key is shown once
   under `no-store`, as a token is. An admin may end any.
2. **The door.** `/programs/v1/`, by the key in its header alone. **Wrong keys are slowed for each
   address by a rule of the door's own**, since the sign-in slows none by address today: five in a
   minute are answered at once, and each after them waits two seconds. The addresses are counted in
   memory, and so are the answers held back, each up to a bound. The routes stand outside the
   `Origin` check, since no browser asks them and they read no cookie: **a request with a cookie
   and no key is refused as one with no key.** `GET talk` and `POST messages`, with the contract's
   words in the contract's order. The number, the run and the text's digest are written after the
   ask's first record and before its frame, so a message goes once or not at all: a first record
   without its row sent nothing.
3. **What came of it.** `GET messages/<number>` with `wait`. The state's end from the ask's answer,
   from the trace where the answer was lost, and `not_known` else. At a start, the messages without
   an end are looked for in the trace by run, digest and time. **One match alone is taken.**
4. **Who spoke.** Talk, the Analysis tab and the agent's page say "example, a program of Ann's"
   where they say who typed. The daily count and the last message stand beside the entry.

## What must hold

- **The first message of a talk that plays on goes before a program's too**
  (`Listener::waits_first`, Spec 6.8). The word is `later`. A test sends a program's message while
  the first one waits, and finds nothing of it sent.
- A replay under way answers `later`, and a run that never takes a message answers `takes_none`.
- Two asks of one number at the same moment send one message.
- The day is a day in UTC, counted from the rows and not from memory.
- A program that ended, was renewed or lost its owner's right closes a held `wait` within the bound
  that the live view uses.
- The text is counted as the contract counts it, before the gate's own bound.

## Acceptance

The whole gate on each child. Then one real program of twenty lines against a server on this machine
with a stand-in agent: a message, a lost answer sent again, a restart of the server between a
message and its end, a key renewed under it.

## Not in it

Start and stop from the page, a message for more than one agent, a key with more than one agent, an
ask that loads or unloads, showing a reply while it is written.
