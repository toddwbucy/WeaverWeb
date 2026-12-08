# Brief, 2026-12-08: the board as the agent's business process

**The operator's word of 2026-12-07** (walk 2 of the look): the Details column shows the
selected thing's contract, or the contracts it touches; the decoder on the board is the SPU,
with its connectors, each under its own contract; "the abstraction we are creating should
Illustrate what is below it not obscure it"; the operator builds the loop "just like they
would in visio and then can have a conversation with claude about that process", so the
human comes first and the code generation where it belongs, and a less skilled user may ask
Claude Code to map it out, which is encouraged second and allowed. The loop is the business
logic of the harness; the rest of the harness and the organs are the fixed platform, the
contracts its rules, the trace its record.

The plan below was answered by the planning seat on 2026-12-08 under the operator's word to
push it through as a stack; the operator may overrule any answer, so each is built to be a
small change. Nothing here needs a change in WeaverAgent; what would is named in section 7
and not built.

## In one paragraph

The board becomes two layers. **The bottom layer is the platform, drawn as WeaverAgent builds
it:** the harness in the middle, with the gate, the SPU and its connectors, the state member and
the trace around it. Each fixture and each connector carries its contract, and the operator can
neither add nor remove them. **The top layer is the loop, the agent's business process:** steps
you drag from Pieces, wire to each other, move, select and remove, as in Visio. Each step's
calls (its asks) are drawn as lines to the harness port that answers them, never straight to an
organ, because in WeaverAgent the loop only talks to the harness. **Claude Code is the
developer.** It reads the diagram and writes one Python step per drawn step. It may propose a
diagram from a conversation, but a proposal is marked as Claude Code's and only becomes the
diagram when you accept it. The board says plainly where the drawing and the code differ. The
work is seven draft PRs in one stack on top of the look (#368).

## 1. What WeaverAgent actually holds (read at its main 28631568, 2026-12-05)

- **The loop** is a Python file run as its own process. It talks to the harness over one socket,
  under `weaver-harness-loop-contract` (a DRAFT, version `weaver-loop/3`). It can do only eleven
  things, the "asks": `seated`, `first_turn`, `fullness`, `flush`, `recall`, `shape`, `decode`,
  `write`, `read`, `end`, and the frame `refuse`. It may not ask `classify` or `score`, and it
  never sees the gate's tool rounds.
- **Where each ask lands** (the loop contract says so):

  | Ask | Answered by | Contract behind it |
  |---|---|---|
  | `decode`, `flush` | the SPU's token seam (the decoder) | `weaver-harness-spu-decode-contract` |
  | `recall`, `shape`, `read` | the state member | `weaver-harness-state-contract` |
  | `write` | the trace record, then state through the tee | `weaver-harness-trace-contract`, state tee |
  | `seated`, `first_turn`, `fullness` | the harness itself | the loop contract |
  | `end`, `refuse` | the harness closes the turn; the reply leaves through the gate | `weaver-harness-gate-contract`, `weaver-gate-world-contract` |

- **The SPU** is the organ that holds the model. It has four seams:

  | Connector | What it does | Contract | Running today? |
  |---|---|---|---|
  | Residency | loads and releases the model | `weaver-harness-spu-contract` | yes |
  | Decoder (token seam) | generates text | `weaver-harness-spu-decode-contract` | yes |
  | Classify (label seam) | scores labels for the harness | `weaver-harness-spu-classify-contract` | launched when declared |
  | STE100 | binds verb to noun, checks templates | `weaver-harness-spu-ste100-contract`, version 0.7 | **no: built but dormant, launched by nothing** |

  - **The STE100 contract exists**, but it sits in `docs/crates/state-management/`, not in
    `docs/crates/contracts/`.
  - **Its caller is out of date.** It names as its caller "the loop compiled into the worker",
    and that loop has since been retired.
  - **Its version disagrees.** The file says 0.7, while its folder's README lists 0.6.
- **The gate and the SPU never meet.** No contract joins them, and each meets only the harness.
  Today's board draws a wire from the gate to the decoder; that wire is wrong and goes.
- **The organ channel** (`weaver-organ-channel`) is the shared mechanics under the residency,
  gate and admin seams. It is not a contract between two parties.
- **What a running agent reports.** Admin's `show` names no organs, seams or contract versions.
  So Weaver Web cannot learn from the agent which seams are open or which contract version it
  runs. The page must say "cannot know" there, not guess.

## 2. The platform fixtures

The board draws the platform the way WeaverAgent builds it, every time, for every agent.

- **The harness** is a band across the board's middle, with a port for each seam.
- **The loop frame** sits above the harness and touches it at one port, the loop seam
  (`weaver-harness-loop-contract`).
- **The gate** sits at the left, between the world and the harness. It has two contracts: the
  world side (`weaver-gate-world-contract`) and the harness side (`weaver-harness-gate-contract`).
- **The SPU** sits below the harness and shows four connectors:
  - **Decoder and residency** are drawn solid.
  - **Classify** is drawn solid but marked "the harness's own, the loop may not ask it", with no
    line from the loop.
  - **STE100** is drawn dashed and marked "built, not launched", with its contract and no line
    to anything. That shows the operator's STE100 connector without claiming the agent runs it
    (answer 2).
- **The state member** is a cylinder, marked "a member, not an organ".
- **The trace** runs along the foot of the board, with the tee into state.
- **Admin is not drawn.** It acts on the agent from outside, through the verbs, not inside a
  turn. Its contracts are named in the gate and harness cards' "beside it" line, so they are
  not hidden.

Every fixture and every connector can be selected, and selecting one shows its Contract card in
Details. Today's staged-part facts (the deployment record, the declaration, the trace door) stay
on the right fixture's card.

## 3. The diagram editor

- **Pieces holds only the loop's symbols:**
  - a step (process);
  - a decision;
  - "turn in" and "turn ends" (the start and end of a pass).

  The platform leaves Pieces and becomes a small legend under it, since nobody places a fixture.
- **Each action, by mouse and by keyboard:**

  | Action | Mouse | Keyboard |
  |---|---|---|
  | Place a step | drag a symbol from Pieces onto the board; the drawing form opens with the symbol and the place filled in, and you name it and save | Tab to a symbol and press Enter. A cursor appears on the board's grid; move it with the arrows and press Enter to drop. The same form opens |
  | Connect two ends | drag from a step's out-port to another step or to "turn ends" | select a step and press C. Tab cycles the ends it may connect to; Enter saves the wire |
  | Ask the platform (a leg) | the drawing form's asks, as today; the board then draws the line to the harness port | the same form |
  | Move | drag (exists today) | arrows move the selected step one grid step |
  | Select | click | Tab or arrows across the board, as today |
  | Remove | the Remove button in the step's card in Details | Delete, then confirm |
  | Undo | the Undo button on the board | Ctrl+Z: undoes your own last act on this agent |

- **Every act works without script.** Each one is also a plain form in Details, so the page
  still works with script off. The browser's script only fills those forms and posts them, as
  board.js does today.
- **Who may edit:** the operator alone, as today for drawing and moving.

## 4. Where the diagram lives

- **A step is today's drawn card**, renamed in the page's words to "step": name, symbol, asks,
  versions, who saved each version and when. A step with code is an object, as today.
- **A wire becomes a record of its own:**
  - its from-end, its to-end, and for a decision's way out a label ("yes", "no");
  - a version, who saved it, and when.

  Today a wire is only text inside one card, so a decision could not have two ways out.
- **The card's existing ends are left as they are.** Its own from and to stay as written; they
  are its history. A step with no saved wire is drawn with its card's own ends, marked "ends
  from the card". Once a wire is saved for it, the wires rule.
- **A removal is a recorded act, never a deletion.** "Removed by X at T" is appended, and the
  thing leaves the board but not the history. Every board table already refuses delete by
  trigger, and that stays.
  - **A removed step that had no code** is gone from the board.
  - **A removed step that had code:** its code stays stored and shows as "code no step drew"
    (section 5) until you take it out of the loop with Assemble. Code is never removed behind
    your back.
- **Undo** appends the opposite of your own last act: a removal is restored, a move goes back,
  an added wire is removed.
- **The history.** The diagram's versions are this sequence of acts, each with who and when.
  Details lists the last acts, and the board can be read as it stood after any one of them.

## 5. The diagram and the code side by side

Each step shows one of four states, in its own words beside its mark:

- **drawn, no code yet:** dashed, as drawn cards are today;
- **drawn and coded:** solid;
- **coded, but the code says otherwise:** for example, the code asks `recall` and the drawing has
  no such leg. This uses the scan that already checks code against a card. Details names each
  difference;
- **code no step drew:** an object whose name no step bears, drawn in a lane at the board's
  edge with a hold mark.

The loop as written is still a straight chain: the assembler calls each step in board order.
A decision drawn with two ways out is therefore not two paths in code. The board says so on the
decision: "assembled as a chain: this branch is inside the step's own code". A branching
assembler would be a later act (answer 3).

## 6. The Contract card

- **For a fixture or a connector:**
  - its document ID (for example `weaver-harness-spu-decode-contract`);
  - its status (merged or draft);
  - its version where the document states one, or "no version stated";
  - what crosses it, quoted from the document;
  - "read from the copy Weaver Web carries, taken from WeaverAgent at <commit>".
- **For a step:** each of its asks with the contract behind it, from the table in section 1.
- **For a wire:**
  - between two steps: "inside the loop: no contract between them; the loop contract governs the
    file";
  - from a step to a harness port: that ask's contract.
- **What "complies" can mean, and what is said instead of guessed:**

  | Weaver Web can check | Weaver Web cannot know, and says so |
  |---|---|
  | the ask is in the loop contract's closed list of eleven | which contract version the running agent holds (`show` does not say) |
  | the step's code asks what its drawing says (the existing scan) | whether a seam is open on the running agent |
  | the step's test passed against the stand-in harness (the existing Test) | how the real harness answered, until the trace shows it |
  | the loop file laid on the agent is the one assembled (its digest) | anything about STE100 at run time: nothing launches it |

## 7. Where Weaver Web gets the contracts

- **Weaver Web carries copies.**
  - It already carries the loop contract, byte for byte, pinned by its SHA-256 in a test.
  - The same is done for the others the board names: harness-gate, gate-world, harness-spu,
    spu-decode, spu-classify, spu-ste100, harness-state, harness-trace and the organ channel.
  - Each is pinned to the WeaverAgent commit it was taken from.
  - A small list in Weaver Web's code holds, for each document: its ID, status, version and
    "what crosses" line.
  - A test fails if a copy's bytes or the list drift.
- **These are public documents** of a public repository, so carrying them crosses no boundary.
- **What WeaverAgent's side would need** (none of it is built here; the Planner coordinates):
  1. The STE100 contract: move it to `contracts/`, settle 0.6 against 0.7, and name its caller
     now that the compiled loop is retired. If the loop should ever reach STE100, that is a new
     ask in the loop contract.
  2. A version line on every contract. Only the loop contract (`weaver-loop/3`) and STE100
     (0.7) state one.
  3. `show`, or the trace's `load` event, naming the seams open and the contract versions in
     force, so the card could say what the agent runs instead of "cannot know".
  4. The loop contract is still a DRAFT. The board will cite it as one.

## 8. Claude Code as the developer

- **The empty board comes first.** For an agent with no steps, the page opens on the platform
  and an empty loop frame, with "Drag a step from Pieces to begin". The Claude column stays
  where it is, as the second path.
- **Claude Code reads the diagram.** Its note of facts (#369 starts this with drawn cards and
  places) gains:
  - the wires;
  - each step's asks and their contracts;
  - the four states of section 5, as a work list: the steps drawn but not coded.
- **It writes from the diagram.** The app prompt says to write one Python pair per drawn step,
  named for it, and nothing for an undrawn step.
- **Code never skips the diagram.** Saving code as an object needs a step of that name on the
  diagram (answer 1). An existing object without a step shows as "code no step
  drew".
- **The second path, allowed but not led with:** Claude Code may write a proposed diagram (steps,
  wires, places) to a file in its drafts folder.
  - Weaver Web reads that file when the turn ends and keeps it.
  - It draws it over the board as a hatched layer marked "proposed by Claude Code, turn N".
  - You accept all of it, accept one piece, edit it, or discard it.
  - What you accept is saved as your own acts, each noting the proposal it came from.
- **The default loop** (WeaverAgent's one-decode file) is offered on an empty board the same way:
  as a proposal marked WeaverAgent's (answer 5).

## 9. The acts: one stack, seven children

The base branch is `act/the-board-process`, made from #368's branch (`act/the-look`). Its first
commit is this plan as the brief. Each child is a draft PR against the base, well under 100
files, in this order:

| # | Child | What it holds | Spec sections | Tests, and the perturbation that fails each |
|---|---|---|---|---|
| 1 | The Spec | Section 6.3 rewritten for the two layers, the editor, the Contract card and the four states; section 2.16 for Claude Code's part; the section 9 rows planned | 6.3, 2.16, 9 | none (docs) |
| 2 | The platform and the carried contracts | Nine copies and their list; the board draws the harness, gate, SPU with four connectors, state and trace; the gate-to-decoder wire goes; each fixture and connector selectable; the Contract card for them | 6.3, 9 | no line joins the gate and the SPU (draw one back: fails); each card names a carried copy whose digest matches (change one byte: fails); STE100 marked not launched (drop the mark: fails); classify has no line from the loop (add one: fails) |
| 3 | The diagram's records | A wire record, a removal record and their routes (wire, remove, undo), each a plain form; the board draws wires, honours removals and lists history | 6.3, 9 | records refuse change and delete (drop a trigger: fails); a removed step leaves the board (ignore removals: fails); undo restores (skip it: fails); a non-operator is refused (drop the check: fails) |
| 4 | The editor | board.js: drag from Pieces, connect by port, keyboard paths for all, Delete, Ctrl+Z; Pieces holds only the loop's symbols | 6.3, 9 | the script's one write per route and nothing stored in the browser (add a second channel: fails); each keyboard path present (drop one: fails); Pieces has no fixture (put one back: fails) |
| 5 | Drawing against code | The four states, the "code no step drew" lane, differences named in Details, the chain note on a decision; an object save needs a step | 6.3, 9 | each state drawn with its words (swap two: fails); a code-only object lands in the lane (drop the lane: fails); a save without a step is refused (allow it: fails) |
| 6 | The Contract card for steps and wires | Asks to contracts from the carried loop contract; the "can check / cannot know" lines | 6.3, 9 | an ask outside the eleven is flagged (allow it: fails); "cannot know" stands for the running version (claim one: fails) |
| 7 | Claude Code from the diagram | The note of facts gains wires, asks and states; the app prompt; the proposal file read back, kept, drawn and accepted or discarded | 2.16, 6.3, 9 | the note carries wires and states (drop them: fails); a proposal is never drawn as the operator's (unmark it: fails); accepting writes the operator's acts with the proposal named (drop the link: fails) |

- **Each child gets its own gate before it is pushed:** fmt, build, clippy both ways, and the
  whole suite on a fresh database.
- **When the seventh child is in,** a test release of the stack's head, on a local merge with
  main, is staged for the operator's walk.
- **Where #369 fits.** #369 (drawn cards in Claude Code's facts) merges to main on its own. Child
  7 builds on its code, so child 7 waits for #369 to merge, and the base merges main in first,
  on the Planner's word. If #369 is still open when child 6 is done, I stop there and say so.
- **What is not built:** anything needing WeaverAgent, a contract or a ruling (section 7's list).
  STE100's live connection waits for WeaverAgent.

## 10. The answers (the planning seat's, 2026-12-08, for the operator to overrule)

1. **Code needs a drawn step, for new saves.** Existing objects without a step show as "code
   no step drew" and are never removed. The refusal says how to go on: draw the step, or accept
   Claude Code's proposed diagram.
2. **STE100** is drawn dashed on the SPU, "built, not launched", with its contract and no line.
   Its card says plainly that nothing launches it today.
3. **Branches** are drawn with two ways out, with the chain note on the decision. A branching
   assembler is a later act.
4. **Removal** is a recorded act with undo, never a deletion.
5. **The default loop** is offered on an empty board as WeaverAgent's proposal.
6. **Classify and residency** are both drawn on the SPU, classify marked as the harness's own.
7. **Carried copies**, byte for byte, pinned to WeaverAgent main
   286315685d0954bda9848a4d9d0b18a2b5c47091, with a drift test.
