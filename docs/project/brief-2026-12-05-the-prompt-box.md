# Brief: the prompt box and restore by name, at the operator contract's version 4

The Executor's plan of 2026-12-05, accepted as written by the Planner the same day, with the
Planner's four rulings below. Version 4 of `weaver-admin-operator-contract` (section 8.12) adds
four asks to admin-con's service: `install_prompt`, `prompt`, `save_points` and
`restore_named`. Version 4 is built on WeaverAgent's act 5 stack, its pull request 733, at
tree `9b94a603`.

## Goal

The Loop page's system prompt box, read only today, becomes the place an operator installs the
agent's system prompt and reads it back. Under it, the agent's save points are listed and one is
named for the next load. admin-con carries the four asks at version 4 and falls back on an older
service.

## The rulings

1. **The contract.** Build against WeaverAgent's stack at tree `9b94a603` and name that tree in
   the Spec. Re-pin to pull request 733's merge commit, in a commit of its own, once it merges.
2. **The prompt's text is not kept in Weaver Web.** The audit keeps its SHA-256 and its length,
   and the box reads back from the agent.
3. **Restore by name stands on the Loop page**, under the prompt. The agent page keeps its
   lifecycle verbs as they are.
4. **The branch.** `act/the-prompt-box` holds this brief as its first commit. Until the design
   stack's pull request 339 merges, it branches from that stack's head,
   `363ee404cd7dbf65ec6bb622520975fa3b56fbf3`, and is retargeted to `main` after.

## What today's tree has

- `link::admin_service` speaks up to version 3. The invoker opens at 3 and falls back to the
  highest version the service names. Each sent ask states the version it needs (`Sent::needs`),
  so an older service is never sent an ask it lacks.
- `install_loop` and `loop` are the model: a frame with bytes and a digest, a `loop` capability
  word in admin-con's hello, a grant on the ceiling, a listener ask with its first audit record,
  and the Loop page's install and read-back.
- The prompt box is a read-only textarea in Build's column.
- Role verbs are checked by the store, `role_verbs_are_the_vocabulary`, last widened by migration
  `0041` for the loop's two lines. Version 4's three new lines need a migration.
- The run page restates admin's declared `[restore]` rule. Version 4 retires `[restore]`.

## The system prompt box (Loop page, Build's column, under the three verbs)

**Read back** through `prompt` (the `read-prompt` line), drawing one of four answers:

| Answer | Drawn as |
|---|---|
| the prompt (`length`, `sha256`, `save_point`, then the bytes) | the text in the box; under it "Installed. The next load seats it.", its SHA-256 shortened, and the save point's name |
| `none` | an empty box, and "No prompt is installed. The next load seats none." |
| `unkept` (`sha256`, `save_point`) | an empty box, and a line that a prompt is installed whose text is not kept, with its SHA-256 and save point; installing a new prompt replaces it |
| `unknown` (`save_point`) | an empty box, and a line that the save point does not say, with its name |

A refusal or a fault of the read is one line with the service's word.

**Install.** An operator writes the prompt in the box and presses Install prompt, one form,
`POST /agents/{ag}/loop/prompt`. The server checks UTF-8 with no NUL, 1 to 262,144 bytes, and
computes the SHA-256 over those bytes. The ask goes through the listener as the person's
`install_prompt`, its first record before the frame. `ran` at exit 0 (`prompt_seeded`) is drawn
as installed and the box reads back. A refusal is drawn as its kind in one line, and the typed
text stays in the box.

## Restore by name (same column, under the prompt)

- Save points come from `save_points` (`list-save-points`), drawn as rows in ordinal order,
  newest last: name, `taken` (UTC to the second), `how`, `prompt` (the SHA-256 shortened, or
  "none") and whether it is loadable.
- The last row is marked as what the next load restores. Where `cut` is set, one line says older
  save points are left out.
- Each loadable row has a radio button. **A row that is not loadable shows its reason in place
  of the radio and cannot be picked.** One button, Restore this save point, posts
  `POST /agents/{ag}/loop/restore` with the name, sent as the person's `restore_named` (the
  `restore` line).
- `restore_named` redraws the list. A refusal is drawn as its kind.

## Grants and states

Each disabled verb keeps one reason of at most 36 characters, as Build's verbs do, the first
failing condition shown.

| Verb | Needs |
|---|---|
| Install prompt (`seed`) | a grant whose role carries `seed`; admin-con connected; service at version 4; ceiling carries `seed`; agent unloaded and not in transition |
| the prompt's read (`read-prompt`) | a grant whose role carries `read-prompt` (observer and operator by default); connected; version 4; ceiling |
| the list (`list-save-points`) | the same, with `list-save-points` |
| Restore (`restore`) | a grant whose role carries `restore`; connected; version 4; ceiling carries `restore`; agent unloaded |

The agent's state is read from the register row's load state. A running agent disables Install
prompt and Restore; the box still reads back. The agent is the final judge, and its refusal is
drawn as above.

## Version 4 on the connection

- `admin_service::VERSION` becomes 4, with `PROMPT_VERSION = 4`. admin-con opens at 4 and falls
  back to the highest version its service names.
- admin-con states a new capability word, `prompt`, only where its service opened at 4. The
  server never sends a version 4 frame to a connector that did not state it. The ceiling carries
  the three new lines from the grants answer, fifteen at version 4.
- On a version 3 connection the page draws the box read only and the list replaced by one line
  saying the service is at version 3, both forms disabled, and nothing is sent. A service that
  restarted at an older version between the hello and the ask is refused locally by the invoker.
- The run page's `[restore]` statement goes, replaced by a line that version 4 names the save
  point on the Loop page.

## The shared transcript

WeaverAgent's kept transcript of its service goes in at `tests/fixtures/service-transcript.ndjson`,
byte for byte: 81 lines, SHA-256
`ce6d1b321813389b9c813c2b388e630bd287c24e55c6d27806554a63b612636e`, pinned in a test. A second
test reads every service line through `link::admin_service`'s types, and a third drives
admin-con's own invoker against a server answering from the transcript alone. The Planner
compares the figure at each push word. A change on WeaverAgent's side is a new pin in its own
commit.

## Children (an estimate)

| Child | What |
|---|---|
| **1, the connector** | version 4 in `admin_service` and `service_invoker`; the `prompt` capability word; the frames and their answers; admin-con's mapping; the fake service at version 4 (contract section 8.10); the transcript pinned and replayed; Spec 7.5 and 8 |
| **2, the listener and the store** | the four asks in the listener, each with its first record and ceiling check; migration `0051`, the role vocabulary widened by `seed`, `read-prompt` and `list-save-points`, the operator role given all three and the observer the two reads; the audit's SHA-256 and length for a seed |
| **3, the page** | the prompt box's four answers, Install prompt, the save points list and Restore with their reasons; the version 3 lines; the run page's `[restore]` statement replaced; `README.md`; Spec 6.3, 2.13 and section 9 |

About 32 files in all. Each child is opened as a draft against this stack, gated, and its report
names the transcript's SHA-256.

## Scope

No other repository is edited. Nothing of the root program's answer spellings is copied in
beyond what the contract states.
