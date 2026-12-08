# Brief, 2026-12-08: the board as the harness

**The operator's walk of 2026-12-08** (walk 3, on the board as merged in #370) and his word on
the plan, "yes, build it". The walk notes, in the operator's words:

- "the gate card, the first part of it belongs with the contract card and the second part of it
  we dont need. if we need to move a piece then we just grab and move it where we need it to be."
- "the loop is part of the harness so do we need it represented in the graph?"
- "why do we have this box in the graph called the loop. remove it it is unnecessary."
- "the tee is just another component EXCEPT it only connects to State."
- A column of options for the selected object: the tee's filter fields, a step's script, a
  document, or nothing, folded away; Details renamed Contract. "this is why the columns are
  foldable and resizeable."
- The fixed pieces stand on the map with no lines; Pieces holds only what the operator builds;
  every line on the board is one the operator drew.
- The SPU carries a connector for each feature of the model a loop can call, the decoder, the
  STE100 adapter and every other; and the wires are numbered, since several may come back
  into the decoder.
- The One turn box under the board takes space and its contents do not line up under its
  labels.
- "a change to the agent loop ALWAYS requires a reload"; changing the tee in production "MAY
  change the schema of State"; other changes that need a reload but sit outside the loop "MAY
  NOT affect the loop at all. so let us not get over-zealous".

The planning seat answered the plan on 2026-12-08 with the operator's choices, each recorded in
section 10. Nothing here needs a change in WeaverAgent; what would is named in section 9 and not
built.

## In one paragraph

**The board stands for the harness.** The loop is the harness's business logic (the operator's
ruling of 2026-12-02: never draw the loop and the harness as two parties), so the harness band,
the loop frame and every line nobody drew leave the board. **The fixed pieces are the gate, the
SPU, the tee and state**, drawn from the agent's declaration, moved by dragging, never added or
removed, and out of Pieces. **The SPU carries ports**: the decoder's, the one a wire may end on,
and a dashed port for each declared adapter and for STE100, "not callable yet". **Every line is
the operator's**, a flow, a call, a write, a read or the tee's one line to state, and **every
wire has a number** that never changes and is never reused. **One card for a selection**: the
Contract card takes a piece's facts and a step's turn facts; the move form and the One turn box
go; with nothing selected the column shows the harness. **Details** is a third column beside
Contract, showing the tee's election read only, a step's script, or nothing; staging a change to
the election is held by the planning seat's note of 2026-12-08, pending the operator's decision.
**Claude Code reads the ports and the numbers.**

## 1. What WeaverAgent holds (the copies carried in `tests/fixtures/`, at WeaverAgent 28631568)

- **The loop contract** (`weaver-harness-loop-contract` section 2.2): the only ask that reaches
  the SPU is row 7, `decode(delta, sampling, adapter)`. `adapter: null` decodes under the load's
  adapter, or the base where none is declared; a string names a declared adapter or `"base"`, and
  "until the declared set and the switch land ... `null` is the only value that decodes". `write`
  puts a value into state, and its event crosses the state tee whole; `read` and `recall` read
  back.
- **Classify** (`weaver-harness-spu-classify-contract`) is opened by the harness for its own
  scoring, never by a loop. **STE100** (`weaver-harness-spu-ste100-contract` section 0) names as
  its caller the compiled loop WeaverAgent has retired. **Residency** (`weaver-harness-spu-contract`
  section 2) is admit and release at the load's enter and leave, never a step's call.
- **The declaration** (`src/declaration/mod.rs`): each SPU model is a `decoder` or a `classifier`,
  with at most one adapter. **The state election** (`src/declaration/state_election.rs`) is the
  tee's: `all_kinds`, and per kind the payload key paths that cross beside its envelope. It is
  fixed at load. No page writes it today.
- **The gate's tools** (`sh` or none) run inside a decode's tool rounds, which the loop never
  sees: there is no tool piece.

## 2. The fixed pieces

- **Leave the board:** the harness band, the loop frame with its title and its seam's words,
  and every line nobody drew: the gate's seam, the harness's lines to the SPU, the harness to the
  tee, the tee to state, "prompt at load".
- **The gate, the SPU, the tee and state** are drawn from the declaration as today. A piece the
  declaration does not elect is not drawn as one: state is always drawn with its ends, since the
  store engine `none` was retired on the operator's ruling of 2026-12-02 (as built in round 1;
  the dashed state first written here was removed). They move by dragging and the arrow keys (child 8 of #370), are never added or
  removed, and leave Pieces.
- **The gate keeps its two ends**, the turn in and the reply out, where a flow starts and ends;
  every existing wire from `turn-in` and to `turn-ends` lands there.
- **The least room** of 800 between the gate's side and the pieces on its right, by default
  placement, replaces the frame's least line; a moved piece stands where it is put; the drawing
  grows to hold every step.
- **The tee** is a fixed piece with no port for steps; its one line runs to state. **State** takes
  the tee's line and a step's write in, and gives a read out to a step. The tee's and state's
  Contract cards say that a write's value still crosses the tee whole.
- Stored places of the harness and of the four old connector boxes stay in the record, unread.

## 3. The SPU's ports

| Feature | Drawn | Takes a wire |
| --- | --- | --- |
| each declared decoder | a port, named by its artifact, the load's adapter named on it | yes: the `decode` ask |
| each declared adapter | a port, dashed, "not callable yet" | no |
| STE100 | a port, dashed, "not callable yet" | no |
| each declared classifier | a fact on the SPU's card, "the harness's own scoring" | no port |
| residency | a fact on the harness's card | no port |

A wire ends on the decoder's port, never on the SPU box.

## 4. The cards

- **One card for a selected piece**: its facts join the Contract card below its contracts.
- **The move form goes** from every piece's card (it stood on each fixture's). The arrow keys and
  the drag stay; a piece's place is layout alone, so a person with no script no longer moves one.
- **The One turn box leaves the board.** A step's own turn facts, its legs, what it leaves on the
  trace and what it keeps, move onto that step's Contract card.
- **With nothing selected**, the Contract column shows the harness: what it is, the trace, where
  it stays and its door with the live link, what the loop may ask it, the loop contract written
  against, the runner's version (unknown), the prompt seated at load, residency's admit and
  release, and its own classifier scoring; the objects' list stays under it.
- **Ends and legs naming the harness:** a card's end `harness` draws no leg and is said in words;
  the harness's asks stay a step's asks with no line, since the board is the harness.

## 5. Pieces

- **Shapes:** process, decision, in or out, each selectable and shown so, placed by a click on it
  then a click on the board (which opens the drawing form there) or by a drag.
- **Line kinds:** a flow (step to step, or the gate's two ends), a call (a step to the decoder's
  port), a write (a step to state), a read (state to a step), what the tee keeps (tee to state).
  Picking one lights the ends it may join; two clicks draw it. No other line joins two fixed
  pieces.
- **Escape** lets go. Every gesture keeps a keyboard path.

## 6. Ends and numbered wires

- **Ends:** a step's name; `turn-in` (from); `turn-ends` (to); `spu.decoder` (to, from a step);
  `tee` (from, to `state` alone); `state` (to, from a step or the tee; from, to a step). Refused
  with a sentence: `spu`, `harness`, a dashed port, a call not from a step, a tee line to anything
  but state. The kind follows from the ends; no column holds it.
- **The number** is kept in its own append-only table, written in the wire's transaction as the
  agent's highest plus one under a per-agent drawing lock, since the wire table refuses every
  update and could not be numbered in place. Existing wires are numbered in order of addition,
  removed ones included. A number never changes and is never reused: a move moves where it is
  drawn; a changed end is a removal and a new wire with a new number, and the wire's card in
  Contract says which it replaced; a removed wire keeps its number, undrawn; an undo brings it
  back. It shows on the board, on the wire's and the step's Contract cards and in Claude Code's
  drawing. A proposal's wires take
  numbers when accepted.

## 7. Claude Code's view

The note lists the wires by number with their ends and ports, says what a call, a write, a read
and the gate's ends are, and asks for each wire's number in a comment at its call. Its SPU facts
name the ports, solid and dashed, and why. A difference against code is named where a card's
`decode`, `write` or `read` ask has no matching line, or a line has no matching ask. Where the
agent has run, the note says so and asks Claude Code to name what a drawn change touches before
Assemble. The app prompt gains these rules; a proposal may end a wire on `spu.decoder` or `state`.

## 8. Details, the third column

- **The old Details becomes Contract**, and a new column, **Details**, stands beside it,
  foldable and resizable as the other columns, folded where the selection has nothing to show.
- **The tee's and state's Details:** the state election as declared, **read only**, with the
  line that their schema's setting is under decision. **Staging a change to the election is
  held** by the planning seat's note of 2026-12-08, pending the operator's decision: no form
  stages one, and nothing in this act reaches the agent through Details.
- **A step's script:** its object's head Python and test, and the tested version where it differs.

## 9. What WeaverAgent would have to add (not built; the planning seat routes them)

Per-decode adapter selection (the adapter amendment's ADP-7), so each adapter's port is callable;
a loop ask for a declared classifier; a loop ask for the STE100 checker. Each is a port made solid
in a small act after its amendment merges.

## 10. The acts: one stack, seven children

Base `act/the-board-as-the-harness`, this brief its first commit.

| Child | Topic | Waits on |
| --- | --- | --- |
| 1 | The Spec: 6.3, 2.16 and section 9 | none |
| 2 | The board: the harness, the frame and the drawn lines gone; the fixed pieces; the SPU's ports | 1 |
| 4 | The cards: the Contract card, the move form and the One turn box gone, the harness with nothing selected | 1 |
| 3 | Ends and numbers: migration 0063, the routes, the anchors, Details | 2 |
| 5 | The Pieces editor | 3 |
| 6 | Claude Code's view | 3 |
| 7 | Details, the third column | 4 |

Children 2 and 4 go in parallel, then 5 and 6. **The answers** (the planning seat's of
2026-12-08 with the operator's choices): state's lines as in section 2; no other line between
fixed pieces; Details as a third column, the election read only; the One turn box gone; a
changed end makes a new wire; no tool piece; the adapter's and STE100's ports dashed.
