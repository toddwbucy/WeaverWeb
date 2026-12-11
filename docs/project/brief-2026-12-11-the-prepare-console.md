# Brief: the Claude Code console on the Prepare page

From the Planner, 2026-12-11. For the WeaverWeb Executor. The operator asked for it on walk 5
of the Prepare state page and approved it as step s67. The Executor's plan was accepted the
same day, and the operator answered its five questions.

## Why now

Looking at the Prepare state page, the operator ruled that it needs a Claude Code console
as the Loop page has. The same Claude Code session that helps prepare the state is the one
that helps prepare the loop.

## What already stands

The console is one per agent already. Only its drawing belongs to the Loop page.

- `claude_conversation` (migration `0052`) is one row per agent. Its sessions
  (`claude_session`, their mode since `0057`) and turns hang off it, and nothing in the store
  knows a page.
- The routes are page-free: a turn is posted to `POST /agents/{ag}/claude/turn` and re-read at
  `GET /agents/{ag}/claude/turns/{ct}`.
- Every turn carries one fact set (`claude_context::agent_context`): the agent, the prepared
  state, the loop, the system prompt and the board.
- Every turn lays the prepared state before its send, the agent reserved to the send's answer.
- Every turn's end reads back both `proposed-diagram.json` and `proposed-state.json`.
- The column itself is drawn by the Loop page: `agent_board.html`, and `loop_grid.rs`'s
  `Strip`.

## The operator's answers (2026-12-11)

1. **Claude Code alone moves to the Prepare page, never the Talk tab.** There is no agent to
   talk to until its loop is made. The Talk tab on the Loop page is a quick test of changes to
   the loop, not a chat, and it stays the Loop page's.
2. **Each turn's box says the page it was asked from.**
3. **At a turn's end on the Prepare page, a note to read the entries again**, not a redraw of
   the entries pane, since a redraw drops unsaved input (#428).
4. **The panel's width is each page's own**: the Prepare page keeps its own width beside the
   Loop page's. The move of widths to a per-person store is s51's.
5. **The Claude Code tab's label reads "edits the loop and the state"** on both pages.

## The design

- **One conversation, two pages.** Both pages draw the same conversation from the store: the
  same sessions, notices and turn boxes. Nothing changes in `claude_session` or
  `claude_conversation`.
- **The page a turn was asked from** is recorded on `claude_turn` (a new migration,
  `page` from a closed set of `loop` and `prepare`). Rows saved before it stay without one and
  are read as the Loop page's, where every earlier turn was asked. The composer carries the
  page, checked with the form.
- **One fact set**, the union as today, plus a line naming the page asked from and what is
  selected on it: an object or part on the Loop page, an entry on the Prepare page. The
  session is one, and a fact set that switched with the page would leave Claude Code
  reasoning from stale facts about the half it was not shown.
- **Both files are read back whichever page asked.** A turn from the Loop page may propose
  state, which lands over its head or is held for a Confirm on the Prepare page. A turn from
  the Prepare page may propose a drawing, which is drawn on the Loop page until accepted.
  Each turn's box says both outcomes and links to the page where each lives.
- **Moving between pages mid-turn** needs nothing new: a box re-reads itself from the store,
  on either page. A second send while one runs is refused `busy` as today.
- **The panel is one component**, a template and a struct both pages include. It is the
  Claude Code tab's head with its rule line and mode line, the log, "earlier", the composer
  (tie, message, context files, Send) and the memory. The Loop page keeps its tabs, the Talk
  tab, the selection's mapping to a chip and the proposal's drawing.
- **Modes**: one switch for both pages. Both app prompts gain one sentence, as new numbered
  versions: the console stands on both pages as one conversation, and the facts name the page
  asked from.

## The stack

`act/the-prepare-console`, three children in order, drafts only:

1. **The panel, shared.** The template, the struct and its fetch move out of the Loop page.
   The Loop page draws byte for byte as before, shown by a byte check of the page before and
   after. Spec 6.3, 2.16.
2. **The panel on the Prepare page.** Its layout and its own width, the entry chip, the page
   on the composer, the route and the turn (the migration), the facts' page line, the box's
   page and both outcomes, the entries pane's note at a turn's end, and the label on both
   pages. Spec 6.4, 6.3, 2.16, 8.4, 9.
3. **The app prompts**, one sentence each as new versions. Spec 2.16, 8.4.

Each child stays well under 100 files. The panel's second polish (s66) and the movable
columns (s51) are acts of their own after this one, each touching the panel once.

## Scope

Not in this act: the Talk tab anywhere but the Loop page; a redraw of the entries pane or of
the board at a turn's end (#428, #421); widths per person (s51); the panel's polish (s66).
