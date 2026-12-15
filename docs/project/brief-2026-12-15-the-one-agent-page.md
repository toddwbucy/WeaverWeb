# Brief: the one agent page, act 2, the page and its ring

From the Planner, 2026-12-15. For the WeaverWeb Executor. This brief is the Planner's note of
that day that started the work ("The one agent page: the operator's four picks, start act 1")
with the Executor's plan, which the operator approved, written here for the record. Act 1, the Spec, merged as
pull request 448: `docs/weaver-web-Spec.md` section 6.3 opens with the page and names the
assertions each act enforces.

## The operator's picks (2026-12-15)

The operator ran a design session on 2026-12-15 and picked on its page the same day:

1. Acts 1 to 7 of the plan are approved as written. Act 8, Claude Code as a paired session,
   is held until a contract exists.
2. The loop file is kept. Weaver Web still installs a loop file. The wire file stays as an
   advanced pane under the database, so act 7 removes the free board but not the wire file's
   save, `install_loop` or `read_loop` (section 7.4 stays).
3. Chat history is the open page only. Turn text is still never recorded.
4. The model panel may change a confirmed agent: an operator may change the context length
   and the cache precision, which writes a new setup record. "Think of that last one as part of
   the itteration of developing an agent." The Planner's reading, told to the operator and not
   corrected: the earlier setup record is never overwritten, the agent's page shows which setup
   each iteration ran, and a change lands at the next load, never under a loaded agent. Cache
   precision and two contexts are not declaration members today: their choices are drawn, off,
   with the reason, until WeaverAgent offers them, and a fit check waits too.

The page's address is the Planner's ruling: the agent's loop address, `/agents/{agent}/loop`,
and the Prepare address answers 303 to it.

## What already stands

- **The sub-tabs** are `setup::Page` (`src/surfaces/setup.rs`). Prepare state and Loop (variant
  `Build`) link to `/agents/{agent}/prepare` and `/agents/{agent}/loop` once the setup is
  confirmed. "Declare" is the stage named at the head of each rail, not a tab.
- **The Loop page** (`loop_grid.rs`, `loop_board.rs` and the modules beside them, `board.js`)
  is the free board. Its install and read-back of the loop file to the agent are apart from it
  (`loop_install.rs`, `loop_page.rs`, section 7.4).
- **The Prepare page** has three panes: the system prompt and save points (`prompt_box`), the
  state entries, and Seed. Its Schema tab holds the library, structure, file, rows, import,
  staging and the move (section 7.9).
- **Claude Code on the agent pages** is one component, `claude_panel.html`, on the Loop strip,
  on Prepare and on Schema.
- **The person's turn through the gate** is `POST /agents/{agent}/turn`: one held request, no
  stream, its text in no record. The live trace `GET /agents/{agent}/trace` is SSE.
- **Columns** (`columns.rs`): widths and folds, kept per browser in one cookie. Gaps drag;
  columns do not move.
- No fixed list of the twelve steps existed before act 1; section 6.3 now carries it.

## The acts

| # | Act | Sub-acts | What |
|---|---|---|---|
| 1 | The Spec | 1 | Merged (pull request 448). |
| 2 | The page and its ring | (a) the shell; (b) the ring and selection; (c) the chat | **(a)** The Agent sub-tab replaces Prepare state and Loop in `setup::Page`. The page stands at `/agents/{agent}/loop`; `/agents/{agent}/prepare` answers 303 to it with the database open, so existing links hold. The board stays reachable until act 7. **(b)** The ring, server-drawn SVG of the twelve steps around the database, readable with no script; a step opens its tables in the side column, a table lights its steps, "Draw every link" shows the whole map. **(c)** The chat column. |
| 3 | The columns | (a) moved and kept per person, with the wide table; (b) smaller screens | Each column moves by its title, or from the keyboard, kept per person; rails and drawers at about 1440 px, the steps as a list on a phone. |
| 4 | Where it runs | 1 | The second view, the same selection. |
| 5 | Save tables and Push | (a) Save tables; (b) Push; (c) the model's iteration | Push is the move, drawn off while Install state is off. |
| 6 | Claude Code leaves the agent page | (a) the panel goes; (b) proposals as proposed rows | |
| 7 | The free board goes | 2 or 3 | The wire file's save, install and read back stay. The migrations' tables stay. |
| 8 | Claude Code as a paired session | held | Waits for its contract. |

## Act 2's order and acceptance

- Each sub-act is a draft pull request against the stack `act/the-one-agent-page`, reviewed by
  the Planner before the next begins.
- Each sub-act enforces the assertions section 6.3's planned block gives it, writes their
  `conforms:` headers and their section 9 rows, and shows each guard's perturbation failing.
- The gates of `CLAUDE.md`, with the suite run on a fresh database, before each draft.

## What waits on WeaverAgent

The behaviour tables, the vocabulary, risky words, the tools table and the settings are not
defined. Their steps are drawn with their tables named and empty, and the column says so.
Build the prompt reads the system prompt now; the three model passes read the model and its
contexts from the confirmed setup. Which row a turn hit needs a trace event that does not exist.

## Scope boundary

Act 2 removes nothing. The board, Claude Code's panel and the Move pane stand until the acts
that replace them. No migration drops a row.
