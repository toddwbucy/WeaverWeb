# Brief: the one agent page, act 3, the columns

From the Planner, 2026-12-15. For the WeaverWeb Executor. This brief is the Planner's rulings of
that day on the Executor's three questions before act 3, under the plan the operator approved
(`brief-2026-12-15-the-one-agent-page.md`, its act 3), written here for the record. Act 2
merged as pull request 449: the agent's loop address draws the ring around the agent's
database, the tables column at its right and the agent's chat at the far right.

## What section 6.3 asks

"At the full width the ring has the middle; the tables column stands at its right by default,
and the agent's chat at the far right (the operator's pick of 2026-12-15). Each side column
folds. Each column is moved by dragging its title, or from the keyboard, and its place and
width are kept per person. A table opens in a wide, centred view for long rows. **On smaller
screens the drawing keeps the middle**: at about 1440 pixels the two side columns become rails
at the edges, each opening as a drawer over the drawing that Escape closes, and on a phone the
ring unrolls into a numbered list of the twelve steps, a step opening its tables under it. No
inline script, as on every surface (section 2.13)."

## What already stands

- **The board's columns** (`src/surfaces/columns.rs`, `assets/surfaces/columns.js`): widths
  and folds kept per browser in one cookie, `__Host-weaver_columns`, which the server draws
  as `/loop/columns.css`. Gaps drag; columns do not move. Its assertion,
  `web-the-loop-pages-columns-are-kept-in-one-cookie-the-server-draws`, is the board's and
  stands until act 7.
- **The board's rails and drawers** at narrow widths (`.loop-rail`, `rail-open`,
  `rail-drawer`).
- **The ring page** (`src/surfaces/ring.rs`, `ring_page.html`): the drawing, the tables column
  and the chat in one grid, two columns from 64rem and three from 100rem.

## The rulings (the Planner, 2026-12-15)

1. **Kept per person, in the store.** Migration 0074, append-only like the rest, read at the
   page's draw: one row per person and page. The cookie stays only as the first
   visit's fallback. The pull request says that the board's one-cookie assertion is the
   board's and stands until act 7.
2. **The ring stays fixed in the middle.** Each side column sits left or right of it, and its
   order among the columns on its side is kept. The keyboard move is a small form per column,
   posted without script, and through htmx with it.
3. **The wide view opens whatever has rows now**: the database view's tables and entries, from
   the tables column and from the database. The behaviour tables open the same way when they
   exist. No waiting.

## Widened (the Planner, 2026-12-15)

After the operator looked at act 2 on a wide screen, act 3 takes the floorplan-weaver hub's
columns and fills them from the selection. The Planner's word of 2026-12-15, on the plan sent
the same day:

- **3a** adds the hub's pattern to the columns: a 44-pixel rail, the 16-pixel gap beside a
  column as its resize, Home for its default width, the ring's floor near 640 pixels, and the
  side columns giving way on a narrow window, the least recently opened first, the order
  opened kept in `0074`. The moves stay.
- **3b** fills the columns from the selection: a selected table's rows, read and changed in the
  column with the existing forms and checks, the selected row's form in a second column like
  the hub's Details; with nothing selected, the whole database. The database view keeps what
  has no table (the schema library and versions, import, Seed, Install state).
- **3c** is smaller screens, as 3b was below.

## The sub-acts

| Sub-act | What |
|---|---|
| 3a | The columns moved and kept per person, with the wide table: the store's rows, the moves (drag by the title, a form per column), the folds and widths, and the wide view. |
| 3b | Smaller screens: rails and drawers at about 1440 pixels, Escape closing a drawer, the numbered list of steps on a phone. |

## Order and acceptance

- Each sub-act is a draft pull request against the stack `act/the-columns`, reviewed by the
  Planner before the next begins.
- Each sub-act enforces the assertions section 6.3's planned block gives it
  (`web-a-columns-place-and-width-are-kept-per-person` and `web-a-table-opens-wide`, 3a;
  `web-a-smaller-screen-keeps-the-drawing-in-the-middle`, 3b), writes their `conforms:`
  headers and their section 9 rows, and shows each guard's perturbation failing.
- A tightened rule says what it does to stored rows; a new table's reader list is in the pull
  request body.
- The gates of `CLAUDE.md`, with the suite run on a fresh database, before each draft.

## Scope boundary

Act 3 removes nothing. The board's columns, its cookie and its assertions stand until act 7.
No migration drops a row.
