# Brief: the walk 3 polish of the pages

From the Planner, 2026-12-10. For the WeaverWeb Executor. The operator approved the goal on
2026-12-10.

## Why now

The operator walked the third walk on 2026-12-10, on a freshly sealed appliance paired with
the Weaver Web host, at main `7db6264ee546bb3536c6012a9cfb83cab42a4410`. He liked the adapter
offer on setup: it saw his adapter for the model and offered it. It stays as it is. The rest
are his notes, below. This act answers them, except item 4, which is an act of its own after
this one.

## The notes

1. **An offline agent is a status, not a warning.** On the setup confirmation page, a banner
   at the top said that another agent (an older appliance, switched off) was not connected.
   That is a status of that agent: it is shown on that agent's own rows, not as a banner on
   other pages.
2. **Colour on the next step.** The pairing and setup pages mark neither the next step nor
   the confirming buttons, so the whole presentation reads flat. The operator asked for
   colour. How it is drawn waits on his ruling, since the design system rules no brand hue.
3. **No detour for the system prompt.** On the Loop page, saving the system prompt from its
   card leads to a separate System prompt page with the same information, with no way back
   but through the agent's page. Save, Install and Restore answer on the Loop page itself,
   with the outcome shown in the box. A later goal moves the system prompt to a Prepare
   stage before the loop. That is not planned here, and nothing is built that the move
   would have to undo.
4. **Movable columns.** The order of the Loop page's columns is the person's choice, kept
   per person, with their widths. This is its own act, after this one.
5. **The Claude Code column reads as text.** Tool lines look like the reply. Tool lines are
   set apart and folded, and the reply's markdown (headings, bold, lists, tables, code) is
   rendered in the reading font.
6. **The message box.** It cannot be resized, so past a few lines the operator cannot see
   what he typed. It grows with the message, or is resized. The separate files box goes: a
   file is named in the message itself.
7. **Placing a step is plain to see.** Placing works (pick a shape, click the board, a dashed
   pending shape and a small name box appear, Enter saves), but the pending shape is faint,
   the name box small, the only words are in the bar above the board, and a click elsewhere
   drops it. The pending shape and its name box are plain to see, with the words beside
   them, and they stay until named or let go on purpose.
8. **A refused proposal is said.** Claude Code wrote a proposed diagram twice, and Weaver Web
   refused it both times for a wire's label (a call wire labelled `decode, T=0`). The
   refusal went only to the server's log, so the board drew nothing, the operator saw
   nothing, and Claude Code believed it had proposed. A refused proposal is said on the
   board and to Claude Code, with its reason.

## The answers to the plan's questions

- **The banner.** It is drawn only on the agent's own pages (its agent page, its Loop page,
  its setup pages). Everywhere else the agent's rows carry its status: "offline" where
  neither plane is connected, "admin-con down" or "gate-con down" where one is. The nav's
  open-alert count is unchanged. A Better way on Spec 2.14.
- **The markdown crate.** `pulldown-cmark`, without default features, its raw HTML events
  escaped and never passed through. The pull request names the one new lock entry.
- **A label on a wire that is not a way out** (not a flow) is dropped with a word, and the
  proposal is kept. A way out's label keeps its rule. Stored wires keep their labels and are
  read as saved (rule B). The app prompt gains the label's character rule.
- **The files box.** Claude Code's read tool over its drafts folder is measured before the
  box leaves the Loop page. The admin panel's box is left as it is.
- **The app prompt** also gains three sentences: an ask written in a comment or a string
  counts as made; every line of a long string is indented, or it counts as top level; and
  the only way between objects is state's `write` and `read`.
- **The columns** are kept per person, order and widths together, in their own act.

## The children

Each child is a draft pull request against the stack, built one at a time from `main`
`81592ae1c8892d55a787e8ef65aed4b5e5610503`.

1. The agent's status on its rows, and the banner on its own pages alone (item 1). Item 2
   joins it, or a later child, once the operator rules on colour.
2. The system prompt answers on the Loop page (item 3).
3. The Claude Code column reads (items 5 and 6).
4. A refused proposal is said (item 8), with the label rule and the app prompt's sentences.
5. Placing a step is plain to see (item 7), once the board's script split (#407) merges.

## Out of scope

- The movable columns (item 4): their own act.
- The Prepare stage and the system prompt's move to it.
- Letting the operator and Claude Code both change the board before the loop is saved, with a
  diff and a confirmation. That changes the proposal rule and belongs to the Prepare stage's
  design.
- Claude Code's other notes: no `hashlib` (the loop contract's imports), and no documented
  way to hand data between steps beyond state.

## Acceptance

Each child carries the repository's gates, reported with their exit statuses. Each claim
about behaviour has a test that fails without its change. Where no test can run the
behaviour (the board's script), the claim is carried by a walk on the test host, and the
child says so.
