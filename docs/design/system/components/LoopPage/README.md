The Loop page is the one surface whose grid is not the workspace's. The operator's walk notes 7 and 8 rename the Build tab Loop and put the loop on the tab itself, and the design of 2026-12-02 gives it five regions. The board in the middle is the only one that pans and zooms (`../Board`). This component is the page's grid and its collapse plan, drawn by act J1 on 2026-12-02 ahead of the page's own acts. No served page uses it yet.

The five regions, as `.loop-page > .loop-grid` holds them:

- **The head** (`.loop-head`) runs across the top. Left to right it holds:
  - the agent's name in `title`;
  - the maintenance mark, a `.status` with its word;
  - the deployment tuple's chips (`.tuple`, each a `.pill`);
  - under 1100px, the drawers' toggles;
  - at the right (`.actions`), Run end to end, then Apply and reload, a `.verb.primary` since it changes the agent.
- **The left column** (`.loop-left`, `loop-left-w`) holds what was declared, in three boxes in this order:
  - the deployment record, read only, as Confirm locked it;
  - the system prompt;
  - the pieces.
- **The board** (`.board`) fills the middle.
- **The bottom strip** (`.loop-strip`, `loop-strip-h`) sits under the board with two tabs (`.strip-tabs`): Claude Code and Talk to the agent. Under the tabs are the log (`.strip-log`) and the composer (`.strip-compose`).
- **The right column** (`.loop-right`, `loop-right-w`) holds a table of every object on the board, then a panel for the selected object: its legs, its hash, its test and its Python in `pre.raw`. The objects table has three columns, the object with its symbol's word under its name, its asks and its test, so it fits the narrow column.

The page names its stage once, at the head of its rail, as every page does, so the head carries no stage mark and no box carries one. The grid fills the window under the masthead's two rows and the rail: on a served page it stands in `main.workspace.full` (`../Workspace`), which drops the workspace's width bound and padding. Each side column scrolls within itself, so the board and the strip never move with them. A side column's one track is its own width, never its content's. A box's table is compact and wraps its cells, and what still cannot fit scrolls within its box, so nothing in a column is clipped at its edge. The left column's three boxes are sized to fit whole in the preview's first frame, 1440px wide and 820px tall; on a shorter window the column scrolls, and a box the operator does not need folds to its header.

**The boxes.** A box in a side column is `details.loop-box` with a `summary`. It folds to its header with no script: a box the operator does not need folds away and the column keeps the rest. The header is drawn as a pane's header: title in `pane-title`, the backing badge (shown only where the masthead's build-status switch is on), and on a selected object its symbol as a `.pill`. Its fold is the word `show` or `fold` at the right, since the grammar draws no glyph. A box's body is `.body`, or `.body.flush` for a table.

**The system prompt's box** (amendment 2, ruled 2026-12-02) is a field the operator drops the prompt's text on (`.loop-drop`). It has a label saying so, a `textarea` in `mono`, and its border dashed. While a drag is over it, `.over` draws it in the accent. This act gives it its place and its style. Its behaviour comes in a later act: what a drop accepts, how the text is saved, and how it joins the prompt at load.

**The pieces box** draws each staged part and each flow symbol as a swatch (`.loop-pieces`, `.loop-piece`), in the board's own vocabulary. Library loops are not in January, so the box offers no library swatch. The folded library box is a static style of the Board alone, and what this version does not offer stands in the page's "Not in this version" note, never in the working flow.

**The collapse plan.** The page is a container (`container: loop`), so its steps follow its own width. That lets the preview draw each step side by side.

| the page's width | the grid |
| --- | --- |
| 1400px and over | the side columns at `loop-left-w` and `loop-right-w` |
| under 1400px | the side columns narrow, to `loop-left-w-narrow` and `loop-right-w-narrow` |
| under 1100px | the side columns become drawers: the board and the strip take the width, and each column opens over the board's edge from its toggle in the head, covering the board's row alone, so the strip's tabs and log stay clear |
| 760px and under | one column, as every served page: the head, the left column, the board at a fixed height, the strip, the right column; the page scrolls and the drawers are blocks |

A drawer's toggle (`.drawer-toggle.left`, `.drawer-toggle.right`) sits in the head, so an open drawer never covers it. It is a checkbox inside a label, drawn as a button, the accent while open. A drawer therefore opens with no script, and the focus ring follows the checkbox. Whether a box starts folded at one column is the template's choice, by the `open` attribute, and not the stylesheet's.

What waits on the page's own acts:

- the route;
- the template;
- which boxes start open;
- the head's and the strip's behaviour;
- the system prompt's behaviour.

The board's script, `board.js`, is act J2. The agent's name, the tuple's values, the objects, the hash and the Python in the preview are sample data. None of them is a reading from a store or the shape of any box.
