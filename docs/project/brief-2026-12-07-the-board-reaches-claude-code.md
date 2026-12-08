# Brief: the board reaches Claude Code, drawn cards and places in the agent's facts

The Planner's brief of 2026-12-07, on the operator's word of the same day.

## The finding

Claude Code sees the Loop page's board only through the agent's facts, the named text
"this agent, as Weaver Web knows it" that every turn carries (`src/surfaces/claude_context.rs`,
`agent_context`; Spec 2.16). Today that note says the saved objects with their legs and
tests, the saved loop, the state declaration and the selection. It never reads
`loop_sketch` (a drawn card, drawn dashed on the board before its Python exists; migration
`0049`) or `loop_place` (where a person placed an object or a drawn card on the board;
migration `0050`). So a card a person draws never reaches Claude Code, and Claude Code says
nothing is set up.

## Goal

The facts note says the whole board as the store holds it: the objects and the drawn cards,
and where each stands.

1. **Drawn cards.** The note carries each drawn card at its newest version: its name, its
   flow symbol, its two ends and its legs (when | verb | noun | ask | keeps), and that it has
   no code yet. A drawn card whose name is now a saved object is said once, as the object.
2. **Places.** The note carries where each object and drawn card stands on the board, from
   the name's latest `loop_place` row, in plain words: the board's own units, which corner
   is the origin, which way each coordinate grows, and that a place is the centre of the
   item's symbol. An item no person placed is said to stand where the board lays it out.
3. **The selection.** A selected drawn card is said as selected, as a drawn card, the way a
   selected object is said.
4. **The bound.** The note keeps its bound (32 KiB, and never more than the room the
   person's own context leaves) and its order of cutting: it is cut from its tail, and no
   object or drawn card past the bound is written. The code's doc comment and the Spec say
   what is cut first when room runs short.
5. **Tests.** A drawn card reaches the note; a placed one says its place; a drawn card that
   became an object is not said twice; a selected drawn card is said as selected; the bound
   still holds. Each test names a perturbation that makes it fail.
6. **The Spec.** Section 2.16's account of the facts note is brought to what the note says,
   and section 9 gains the row for the new claim.

## Scope

This changes what the facts note says and nothing else: no page, no template, no workflow,
no store schema and no migration. The board's own reads (`Store::sketch_heads`,
`Store::places`) are used as they stand. Where the work would need a migration or a page
change, it stops and says so.
