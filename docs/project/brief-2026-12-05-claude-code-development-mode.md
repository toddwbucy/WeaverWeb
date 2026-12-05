# Brief: Claude Code's development mode, two app prompts, memory and provenance

The Planner's brief of 2026-12-05, which the operator approved as written, and the Executor's
plan answering it, accepted by the Planner the same day with three answers (below). It builds
on the app prompt and its editor (stack `act/claude-code-conversation`, pull request 352, and
its child 360), and starts from child 360's head, `57e9a2fae5539fff9768e5a268981df3c2c83cd2`.
Its base is retargeted once 352 lands on `main`.

## Why

This is a development deployment of WeaverTools. The Loop page is the work of the coming weeks,
before orchestration, and the operator wants the Claude Code in its column working with full
capability and keeping what it learns between sessions, so that its work is easier to guide.
Its role in development: help develop the loop, help build loops, and help build the workflow
around them. It must know how the development deployment differs from the application an
operator gets, so the two have different app prompts. Provenance and accountability are part
of the operator's papers, and the build demonstrates them: each turn records what Claude Code
knew and was told.

## The decisions

1. **Two modes, development and app,** switched on IAM, Claude Code. Admin only, audited, and
   flipped back and forth. A fresh install starts in app. The Claude column says plainly which
   mode it is in. **A second gate in `weaver-claude`'s config**, `modes`, absent meaning app
   only, so an install runs app whatever the store says.
2. **Two app prompts, one per mode,** each edited and versioned on its own in IAM, as child
   360 does for one. The development app prompt's shipped text is drafted by the Executor: the
   development deployment, Claude Code's role in it, the source it may read, and how it
   differs from the application. The operator edits both in IAM.
3. **Development mode has full capability:** no safe mode, Claude Code's full built-in tools,
   `--permission-mode bypassPermissions` (the Planner's answer 3), with the operating system
   as the boundary: `weaver-claude`'s account and its unit's sandbox. The disallowed list
   stands: WebFetch, every MCP tool, and writes to the source copies, measured as honoured
   under `bypassPermissions` (below). **WebSearch is kept in development mode and denied in
   app mode** (the Planner's answer 2): the search runs on the API's side, so the unit's
   network limit does not stop it, and it returns results only.
4. **Read access to the source the project maintains:** read-only copies of WeaverAgent and
   WeaverWeb on the host, at `main`, their location in `weaver-claude`'s config, refreshed by
   the operator with each release installed. Each copy holds `COMMIT`, the commit it was taken
   from. Claude Code reads them and never writes them.
5. **Memory, development mode only, in two places:** shared, Claude Code's user-level memory
   in its own config folder in `weaver-claude`'s state folder, across every agent; and per
   agent, **Claude Code's own auto memory**, which it keeps per working folder, and the
   working folder is the agent's folder (the Planner's answer 1). Both are in the state
   folder, never in the drafts folder, so app mode's refusal of planted files stands. App mode
   loads neither.
6. **A fresh session at each switch of mode,** so an app run never carries development context.
   The transcript stands, with a notice where the new session begins.
7. **Viewing, no editor yet:** the agent's memory read-only on the Loop page beside the column;
   the shared memory and both app prompts on IAM, Claude Code.
8. **Provenance on every turn,** append-only: the mode, the app prompt's SHA-256, a SHA-256 of
   the shared memory and of the agent's memory folder's manifest, and the two source commits.
   Shown briefly on the turn.

## Boundaries

- **The network stays as the unit has it:** its address allow list reaches only the API and
  the local resolver. Nothing in the unit's address lines changes. The unit gains one line,
  `ReadOnlyPaths=` for the source copies, filled by the install.
- **The route to an appliance is the server, never the network.** Nothing Claude Code sends
  reaches an agent except through Assemble, Apply and Reload, pressed by a person.
- **The store stays out of reach.** `weaver-claude` has no database role, and nothing here
  needs one.
- **Orchestration comes later** (an upstream model working with several agents in one
  context). The Loop page stays one agent at a time, and nothing new binds a conversation,
  its record or its memory to one agent where nothing needs it.

## Measured before the build (Claude Code 2.1.337, 2026-12-05)

**Loading a memory file from beside the working folder:**

| Case | Loaded |
|---|---|
| `--add-dir <beside>` holding `CLAUDE.md`, safe mode or not, with or without `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`, sources `user` or `user,project` | no |
| `CLAUDE.md` in the working folder's parent, sources `user` or `user,project` | no |
| `CLAUDE.md` in the working folder, source `user` | no |
| Claude Code's auto memory for the working folder, in its config folder's `projects/`, source `user`, no safe mode | yes |
| the same under `--safe-mode` | no |
| a memory write asked in a run with writes allowed only under `./**`, no safe mode | written, with no denial: Claude Code allows its own memory folder |
| the same under `--safe-mode` | refused: no memory feature |
| the user-level `CLAUDE.md` under `--safe-mode` | not loaded |

So the file beside the drafts folder was dropped for the auto memory.

**`bypassPermissions` and the disallowed list**, each against a control without the denial:

| Probe | With the denial | Without |
|---|---|---|
| a write to a folder outside the working folder, denied as `Write(//<absolute path>/**)` | refused, the file unchanged | written |
| the same, denied as `Write(/<absolute path>/**)` | written: this form is not an absolute path | written |
| WebFetch, denied by name | the tool is not offered | fetched |
| an MCP tool, denied as `mcp__*` | the tool is not offered, its server never called | called |

So a denial of a source copy names its absolute path with a leading `//`.

## The children, in order

1. **The mode:** migration `0054` (the switch's versions, and `mode` on the app prompt's
   versions), the switch on IAM with its audit, the config's `modes`, the send carrying the
   mode, each mode's command line, the development app prompt's shipped text and both
   editors, a fresh session at a switch, and the mode on the column.
2. **The source copies and provenance:** the config's `sources`, `COMMIT` read at each send,
   the memory digests, migration `0055` (the turn's provenance), the line on each turn, and
   the unit's `ReadOnlyPaths=`.
3. **The memory views:** the `memory` ask, the agent's memory beside the column, the shared
   memory on IAM.

## Acceptance

Each child is gated with `DATABASE_URL` and `PGUSER` set (fmt, build, clippy both ways, the
suite at eight threads), every behaviour named above has a test, and each test has a
perturbation shown to fail it. No test reaches a real Claude Code: the run tests use the
stand-in. The development app prompt's shipped text goes in the first child's report in full.
