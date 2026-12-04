# Brief: J2, the read-only board in the new grid

From the Planner, 2026-12-03. The design is the Loop page the operator ratified on
2026-12-02: its layout, the board, how the board is built, and the roadmap's table for
the prototype of 2027-01-18.

## Goal

The Loop tab opens the agent's own loop page in J1's grid, and the board shows the
agent's loop as its objects, drawn by the server. Nothing on the board can be drawn or
moved yet. That is J3.

## Where it starts

J2 needs C4's objects and assemblies, which are on `act/the-checkpoint` and not yet on
`main`. `act/j2-the-board` branches from `act/the-checkpoint` at `11433dcf` as J2's
base, and its draft pull request is opened against `act/the-checkpoint`. Once #312
merges, it is retargeted to `main`. Where J2 needs children, they stack on
`act/j2-the-board` as the checkpoint's did.

## What J2 holds

1. **The Loop tab.** The Build tab is named Loop and opens `/agents/{agent}/loop` in
   the new grid (the walk notes 7 and 8 and the ruling that the Loop tab opens the
   agent's own loop page). Today's panes stay reachable from the page under one plain
   link, since J3 and J4 have not replaced them. Their routes do not change.
2. **The head.** The agent's name, the maintenance mark, the deployment tuple's chips.
   Run end to end and Apply and reload are drawn as J1 styles them. Apply and reload
   posts to today's reload route. Run end to end is drawn disabled, with its reason.
3. **The left column.** The deployment record, read only, from the Confirm record. The
   system prompt box in its place, read only, saying the prompt arrives with WeaverAgent
   act 5. The pieces box with the staged parts and the three symbols as swatches.
4. **The board, drawn by the server as SVG.**
   - The loop is the frame and the gate is the door on its edge. The decoder and state
     sit inside it, and the trace runs along its bottom.
   - The objects are those of the assembly that made the saved head, in calling order,
     each with its symbol, legs, name and hash.
   - An object with no passed test is drawn untested, as the Board README says.
   - A saved head that no assembly made is drawn as the frame and the staged parts,
     with one line saying the loop was saved as text and its objects appear once it is
     assembled.
   - Layout is fixed and computed by the server, the same objects giving the same
     drawing. Stored positions are J3.
   - The frame and any shape J1 did not draw go into the design system first, so the
     stylesheet test keeps passing.
5. **The right column.** The objects table (object and symbol, asks, test) and the
   panel for the selected object: legs, hash, test and its Python in `pre.raw`.
6. **`board.js`**, one plain served script. Pan, zoom, fit and the keyboard inside the
   board's view. Clicking an object selects it and shows its panel. With no script,
   each object is a link that selects it by a query member, so the page reads and works
   without JavaScript. No build step.

## Not in J2

Drawing, dragging or saving positions (J3). The strip's two tabs (J4). The trace
template (J5). The system prompt's behaviour (WeaverAgent act 5). Run end to end. The
limit and exit check.

## Gates and proof

- The repository's gates on a fresh database, one suite at a time.
- Tests at least for: the page draws every object of the head's assembly in calling
  order, an untested object is drawn untested, a text-only head draws the frame and the
  line, the selection by query member shows that object's panel, the page holds no form
  and no script that saves, the stylesheet equals the design system.
- Perturbations measured as before, each restored from a copy checked by `cmp`.
- No rendered screenshot can be taken where the Executor works. The pull request body
  says so, and the Planner renders the head.
- Spec: the Loop page's section and section 9 rows, in the same pull request.

## Report

The Executor reports at each child's draft pull request, with its head read back from
the API. A design question goes to the Planner first.
