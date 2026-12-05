# Brief: the unified design

From the Planner, 2026-12-04. The design that Weaver Web and the suite's other screens share was
cleared on 2026-12-04, and Todd brought it back the same day. Its colours, type and widescreen
layout come from Floorplan's map viewer. Its pane grammar, marks, controls and voice come from
Weaver Web's design system. Todd's ruling, in its decisions table, is that "the Slate scheme goes,
Floorplan's is much better". The six themes give way to one dark and one light. Weaver Web's role
names stay as aliases, so values change and names do not.

## Goal

Weaver Web wears the unified design: its tokens, its type and its controls on every page. The
Loop page takes the widescreen pattern, with folding, resizing and the laptop width. The board's
staged parts become selectable, and an agent with no loop saved is shown the default loop.

## Where it starts

`act/the-unified-design` branches from `main` at `4b55ac77187838d5cede5f45fd350bd61228401e`, the
merge of #335. It holds this brief as its first commit, and its draft pull request is opened
against `main`. Four children stack on it. They keep the numbers of the plan that was accepted
and land in the order 1, 4, 2, 3: Todd found the two gaps on the test host himself, so they come
right after the restyle. Each is opened as a draft and gated.

## Child 1: the design system, and every page's restyle by it (first)

1. **The tokens.**
   - `docs/design/system/tokens.json` becomes the unified design's tokens, written in ASCII.
   - `tokens.css` carries its dark and its light, with the role names as aliases (`bg`, `panel`,
     `inset`, `line`, `line-soft`, `fg`, `dim`, `faint`, `accent`, `accent-soft`, `ok`, `hold`,
     `fail`), plus `blocked`, the ink pair `on` and `on-text`, `ring`, `focus` and the status
     tints.
   - Dark is the default, and Auto follows the browser's preference.
2. **The fonts, served from the binary.** Atkinson Hyperlegible Next and Mono, four variable
   files with their two licences, are served from `/assets/fonts/`. No font is fetched from the
   web.
3. **The rules:**
   - nothing under 14px, body 17px, running text 18px, and text columns under about 760px;
   - no letter spacing;
   - buttons as 36px pills, the primary solid ink;
   - marks as 28px pills with their word;
   - the focus ring a 2px outline in `ring`;
   - a disabled control at 40% with its reason beside it;
   - `blocked` in its own colour, apart from `fail`, always with the word.
4. **The theme menu becomes Auto, Dark and Light.** A stored choice of an old theme falls back by
   its kind: `slate`, `graphite` and `umber` read as Dark, and `chalk`, `mist` and `paper` read as
   Light.
5. **The check on every other page:**
   - tests on the stylesheet: the floor, no letter spacing, every variable defined, every `url(`
     served;
   - a contrast test computed from `tokens.json`;
   - a census of the templates: no `style=` and no `<style>`, and every class defined or a named
     hook.
   - Pixels are judged on the test host, by a walk of every page at Dark and Light. The child's
     report carries the route list.

## Child 4: the two gaps Todd found on the test host (second)

1. **The staged parts are selectable.** The gate, the decoder, state and the trace are each a
   link with no script, opening a panel in the right column with the facts Weaver Web holds. Each
   panel names where each fact is read from. Where Weaver Web cannot know a fact, the panel says
   so plainly: for example, the version the agent's loop runner speaks.
2. **A board with no loop saved draws the default loop.** WeaverAgent's one-line loop is drawn as
   one object, gate to decoder, marked as the default and not saved, and selectable. Its panel says
   it becomes the agent's once saved. It is a reading of the file, computed on each request, and
   no card, object row or place is written.

## Child 2: the Loop page in the LoopWide pattern (third)

- **Left:** the pieces, then Assemble, Apply and Reload.
- **Middle:** the board, with the one-turn trace timeline under it.
- **Right:**
  - the objects table and the selected panel;
  - the Claude column, 892px wide and full height, with two tabs:
    - **Claude Code**, with the line "Edits this loop's files." and the selection as a chip above
      its input;
    - **Talk to the agent**, marked apart: the gate's symbol and "through the gate" on its tab, a
      band saying it edits nothing, and "Place the turn".

## Child 3: folding, resizing and the laptop width (fourth)

1. **Folding.** Every side column folds to a 44px rail, and the board and the Claude column never
   fold.
2. **Resizing.** A side column resizes by dragging the 16px gap beside it, and the board gives or
   takes the difference.
   - Floors: the Claude column 892px, the board 1200px, the other side columns 360px.
   - Below its floor a column folds to its rail.
   - The arrow keys move a gap 16px, and Home or a double-click puts the default back.
3. **Remembered between visits.** Widths and folds are kept in one cookie, which the server draws
   as three custom properties on the layout grid. The drag and the keys live in a second served
   script, `columns.js`, and `board.js` is unchanged. A page with no script keeps the default
   widths and the fold forms.
4. **The in-between screen:**
   - at 2860px and wider, the columns as stored;
   - from 2544px to 2860px, the left column drawn as its rail by width, not stored;
   - under 2544px, the laptop pattern: side columns as drawers over the board's edge, and the
     Claude column as the bottom strip.
5. **No terminal to tell.** Claude Code runs as a batch run with piped streams, and its answers
   are HTML that reflows at any width.

## Not in this act

- The stand-in's read sentinel, #338, which goes in later as its own small child.
- WeaverAgent's act 5, the prompt box, whose brief goes ahead of any child not yet started once it
  lands.
- The report hub's cockpit, which is the other session's.

## Gates and proof

The repository's gates run on each child's head, one suite at a time, on a fresh database. Each
new guard is shown to fail when it is removed. Each child is under 100 files, and the stack is
under 200.
