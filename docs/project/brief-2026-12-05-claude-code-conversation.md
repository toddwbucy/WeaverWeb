# Brief: the Claude column as a conversation, a development switch, the session kept per agent

The Executor's plan of 2026-12-04, accepted as planned by the Planner the same day, with the
Planner's rulings below. It answers three of the Planner's notes of 2026-12-04: the Claude Code
tab as a conversation, Claude Code opened behind a development switch, and the session as the
agent's. The prompt box went ahead of it (`brief-2026-12-05-the-prompt-box.md`), so its
migration is `0052`.

## Goal

Claude Code becomes a conversation in the Loop page's Claude column, one session per agent.
Weaver Web keeps the transcript, and Claude Code keeps the session, both across a restart of
`weaver-claude` and of the host. A switch in `weaver-claude`'s own config opens Claude Code's
normal tools for development; the unit is the same in both modes, and a release ships
contained.

## The rulings

1. **Three children, 5a, then 5b, then 5c**, on the stack `act/claude-code-conversation`. The
   stack branches from the prompt box's stack head,
   `08f88aa3e4f77cf12fe3d305655974785db8a352`, and is retargeted after the operator merges it.
2. **Who writes a turn:** the admin grant, as today. Sign-in is off before release, so every
   person is an admin.
3. **The tester's socket stays the server's alone.** weaver-wire-test admits no other uid, in
   either mode.
4. **One drafts folder per agent.**
5. **WebFetch stays off.**
6. **The migration is `0052`.**

## What today's tree has

- **The reply is never read.** A run is `claude -p` with `RUN_ARGS`; standard input carries the
  message and the context (`src/claude/run.rs`), and standard output is discarded. Weaver Web
  reads only the files a run wrote. Each run is a fresh session.
- **Runs are memory only.** weaver-claude keeps the last 16 runs. The store keeps each ask and
  each run's identity (migration `0040`), and no reply.
- **No agent is named.** An ask names no agent, and there is one drafts folder.
- **Admin only.** The strip's Claude Code tab is for a person holding the admin grant.
- **The session's home.** Claude Code's own config folder is in weaver-claude's state folder,
  which the unit lets it write and which lasts across restarts.

## 1. A conversation in the Claude column

- **A turn is one `claude -p` run.** Its standard output is read as `--output-format
  stream-json --verbose`, one JSON event a line: the reply's text, each tool call and its
  result, and the final result with its session id. weaver-claude keeps each turn's events in
  order, bounded per turn, and the `run` ask gains `since`, answering the events after that
  count.
- **The same session.** The server mints a UUID for the agent's conversation at its first use.
  The first turn runs with `--session-id <uuid>`, every later one with `--resume <uuid>`.
  weaver-claude refuses a value not of a UUID's shape before it builds the command, so the
  session id is the one thing from an ask that enters the command line, and Spec 8.4 says so.
- **On the page.** The column is a log of turns and one composer: the person's message, then
  Claude's reply as it comes, each tool call folded under it (its name, its input in short, the
  first lines of its result), and the files a turn wrote with links to read them. While a turn
  runs its box re-reads every second through htmx, and stops at the turn's end: no new script
  and no new socket. Stop stays, one button on the running turn. The selection's chip rides on
  each message.
- **The boxes go:** the run, Read the run, the drafts folder, Read the file, Run its test and
  Missing primitives. A turn's run, files and test become parts of the conversation, and
  Missing primitives a message where a turn wrote `missing.json`. The drafts' save stays in the
  panel, since it writes an object.

## 2. The development switch

- **A member of weaver-claude's own config**, `tools = "contained" | "development"`, absent
  meaning contained. weaver-claude names its mode in its `credential_status` answer, and the
  page reads it from there.
- **Both modes keep** print mode with the fixed prompt, `--safe-mode`, `--setting-sources user`,
  `--strict-mcp-config`, the denial of every MCP tool and of the settings, `.mcp.json`,
  `CLAUDE.md` and `CLAUDE.local.md` files, `--permission-mode dontAsk`, `--output-format
  stream-json --verbose`, and the session's argument.
- **They differ in two arguments.** Contained: `--tools Read,Edit,Write` and `--allowedTools
  Edit(./**),Write(./**)`. Development: Claude Code's built-in tools, and an explicit allowed
  list, `Bash,Read,Glob,Grep,WebSearch,TodoWrite,Edit(./**),Write(./**)`, since `dontAsk`
  denies anything not on it. WebFetch is on neither.
- **A file Bash plants stays inert**: the working folder's settings are never loaded, safe mode
  loads no memory file or MCP server, and the next send is refused while a planted file stands.
- **The walls stay as installed**, and Spec 8.4 names them as development mode's boundary: the
  service's own account with no sudo rule; a read-only system with writes only under the drafts
  folder, its state folder and its socket's folder; no home, a private temporary folder, no new
  privileges, no capability and the system-call filter; the network fenced to the API and the
  resolver; and the server's private folders inaccessible. **Development mode never widens the
  unit**: the mode is not a unit parameter, and a test holds the unit template's text the same
  whatever the config says.
- **Development mode is said plainly** in one line under the column's title.
- **A release ships contained**: the install writes no `tools` member, and the code's default
  is contained, pinned by a test.

## 3. The test after a turn

After every turn that wrote a draft pair, in both modes, Weaver Web asks weaver-wire-test to
test it and posts the result into the conversation as its own message, which goes into the next
turn's context.

## 4. The session is the agent's, kept

- **One conversation per agent**, not per person. Every message carries its writer's name.
- **Migration `0052`**, append-only by trigger: `claude_conversation` (its `cv-` identity, the
  agent, unique, the session's UUID, its creation), `claude_turn` (its conversation, sequence,
  person, message, the chip, the run, its state, start and end) and `claude_event` (its turn,
  sequence, kind and body, bounded). The server copies each turn's events into the store as it
  reads them, and the page draws from the store.
- **Restarts.** A turn in flight when weaver-claude or the host restarts ends as lost. The
  session's file lasts in the state folder, so the next `--resume` finds it. Where it is gone,
  weaver-claude says so, the server opens a new session UUID for the same conversation, and a
  notice says Claude Code's memory of the earlier turns was lost while the transcript stands.
- **One drafts folder per agent**, a folder of the agent's identity under the drafts folder.
  The drafts' save and weaver-wire-test name a draft by its path under the agent's folder.
- **Who reads it.** A grant holder on the agent reads the whole conversation; writing needs the
  admin grant; a holder without it sees the transcript read only, with a line saying who may
  write; a person with no grant gets the unknown agent's 404, and nothing says a conversation
  exists.

## Children (an estimate)

| Child | What |
|---|---|
| **5a, the service** | the stream read and kept per turn; `run` with `since`; the session id's check, `--session-id` and `--resume`; a lost session answered; the drafts folder per agent; the `tools` member and the two argument sets; the mode in the status; the unit template the same in both modes; Spec 2.16 and 8.4 |
| **5b, the store** | migration `0052`, the conversation, its turns and events; the server's copy of the events; a grant check on reads |
| **5c, the page** | the conversation in the Claude column, the polling turn, the folded tool calls, the test posted after a turn, the development line, the boxes removed, readers without admin, the save and the tester under the agent's folder; Spec 6.3, 2.16, 8.4 and section 9 |

About 35 to 40 files in all. Each child is opened as a draft against this stack and gated. No
test reaches a real Claude Code: a fake `claude` is generated at test time, first on the
child's `PATH`.

## Scope

No other repository is edited. Nothing of a box's paths, accounts or addresses enters the
repository.
