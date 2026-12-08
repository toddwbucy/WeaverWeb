The Loop page is the one surface whose grid is not the workspace's. The operator's walk notes 7 and 8 rename the Build tab Loop and put the loop on the tab itself, and the design of 2026-12-02 gives it five regions. The board in the middle is the only one that pans and zooms (`../Board`). This component is the page's grid and its collapse plan, drawn by act J1 on 2026-12-02 ahead of the page's own acts. No served page uses it yet.

**Served since 2026-12-04** in the unified design's LoopWide pattern (Spec 6.3); the served template, `src/surfaces/templates/agent_board.html`, is its authority, and `preview.html` still draws the grid of 2026-12-02 and waits to be redrawn. The regions, as `.loop-page > .loop-fit > .loop-grid` holds them:

- **The head** (`.loop-head`) runs across the top. Left to right it holds:
  - the agent's name in `title`;
  - the maintenance mark, a `.status` with its word;
  - the deployment tuple's chips (`.tuple`, each a `.pill`);
  - at the right (`.actions`), Run end to end.
- **The left column** (`.loop-left`, `loop-left-w`) holds four boxes in this order:
  - the pieces;
  - Build, the loop's three verbs as buttons, numbered (`.loop-steps`), a disabled one with its reason in one short line (`.why`);
  - the system prompt;
  - the deployment record, read only, as Confirm locked it.
- **The board** (`.board`) fills the middle.
- **The Claude column** (`.loop-strip`, `claude-w`) has two tabs (`.strip-tabs`): Claude Code and Talk to the agent. Under the tabs are the log (`.strip-log`) and the composer (`.strip-compose`). On a wide page it stands at full height; at the laptop width it is the strip under the board (`loop-strip-h`).
- **Contract** (`.loop-contract`, `loop-contract-w`; Todd's walk of 2026-12-07, in the place of an objects column and a panel, named Contract on the operator's walk 3 of 2026-12-08) is one panel for the objects and the selection. With nothing selected its first card is the harness's and the objects list under it (`#object-table`): the object with its symbol's word under its name, its asks and its test. With something selected it holds the selected item's Contract card (its contracts, its facts, its legs, its hash, its test and its Python in `pre.raw`) under "All objects", a plain link back to the list. The drawing form stands under the list or a drawn card.
- **Details** (`.loop-details`, `loop-details-w`; the operator's walk 3 of 2026-12-08) shows what is set on the selection, read only: a saved object's script (`#script`, the head's Python and test, and `#script-passed`, the version whose test last passed, where that is another), or the tee's and state's election as declared (`#election`), with the line that how their schema is set is under decision. With nothing to set it is its rail alone (`.rail-empty`), saying so, and the page draws it folded.

The page names its stage once, at the head of its rail, as every page does, so the head carries no stage mark and no box carries one. The grid fills the window under the masthead's two rows and the rail: on a served page it stands in `main.workspace.full` (`../Workspace`), which drops the workspace's width bound and padding. Each side column's body scrolls within the column, so the board and the strip never move with them, and with every box open the foot of each is reached. A side column's one track is its own width, never its content's. A box's table is compact and wraps its cells, and what still cannot fit scrolls within its box, so nothing in a column is clipped at its edge. The left column's three boxes are sized to fit whole in the preview's first frame, 1440px wide and 820px tall; on a shorter window the column scrolls, and a box the operator does not need folds to its header.

**The boxes.** A box in a side column is `details.loop-box` with a `summary`. It folds to its header with no script: a box the operator does not need folds away and the column keeps the rest. The header is drawn as a pane's header: title in `pane-title`, the backing badge (shown only where the masthead's build-status switch is on), and on a selected object its symbol as a `.pill`. Its fold is the word `show` or `fold` at the right, since the grammar draws no glyph. A box's body is `.body`, or `.body.flush` for a table.

**The system prompt's box** (amendment 2, ruled 2026-12-02) is a field the operator drops the prompt's text on (`.loop-drop`). It has a label saying so, a `textarea` in `mono`, and its border dashed. While a drag is over it, `.over` draws it in the accent. This act gives it its place and its style. Its behaviour comes in a later act: what a drop accepts, how the text is saved, and how it joins the prompt at load.

**The pieces box** holds what the operator builds (the board as the harness, child 5, 2026-12-08): the loop's three shapes and the five kinds of wire (a flow, a call, a write, a read, what the tee keeps), each a swatch in the board's own vocabulary (`.loop-pieces`, `.loop-piece`) and, for an operator, a button marked while picked (`aria-pressed`); no fixed piece and no legend. A kind of wire in hand lights the ends it may join on the board (`.lit`). Library loops are not in January, so the box offers no library swatch. The folded library box is a static style of the Board alone, and what this version does not offer stands in the page's "Not in this version" note, never in the working flow.

**The columns and the bands.** A panel is a whole column and a card a box inside one. Each side column, the left column, Contract and Details, is one pane (the look's walk of 2026-12-07): the panel's ground, a line all round and the floating panel's corner (`r-panel`), its header (`.column-head`) holding its title and its Fold, its body (`.column-body`) scrolling on its own and holding the column's boxes as nested cards; the panes float 16px from each other and from the window's edge, with no rule between them. Each folds whole to a 44px rail (`.loop-rail`, `rail-w`) by its fold form (`.column-fold`) in its header, and each column resizes by the 16px gap beside it (`.loop-gap`, `gap-w`); the floors are `loop-left-floor`, `loop-contract-floor`, `loop-details-floor`, `claude-floor` and `board-floor`. The bands are measured against the page's width and what its folds give back, through `.loop-fit`, the `fit` container:

| the page's width and what its folds give back | the grid |
| --- | --- |
| 3388px and over | every column as kept |
| 3072px to 3387px | the left column its rail by width, opening as a drawer over the board's edge |
| under 3072px | the laptop pattern: each side column its rail and a drawer over the board's edge, covering the board's row alone; the Claude column the strip under the board |
| 760px and under (the `loop` container) | one column, as every served page; the rails and gaps go |

A rail drawn by width is a checkbox inside a label (`.rail-drawer`), so a drawer opens with no script and the focus ring follows the checkbox; a folded column's rail is a plain form (`.rail-open`). Whether a box starts folded is the template's choice, by the `open` attribute, and not the stylesheet's.

What waits on the page's own acts:

- the route;
- the template;
- which boxes start open;
- the head's and the strip's behaviour;
- the system prompt's behaviour.

The board's script, `board.js`, is act J2. The agent's name, the tuple's values, the objects, the hash and the Python in the preview are sample data. None of them is a reading from a store or the shape of any box.
