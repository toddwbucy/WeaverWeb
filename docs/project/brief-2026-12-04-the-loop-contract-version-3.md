# Brief: the loop contract version 3, write and read

From the Planner, 2026-12-04. Version 3 of the loop contract (`weaver-loop/3`) is merged on
WeaverAgent's `main` at `cffb87ef184e25d85dcc2c5157d8a5b39f313999`, the merge of its pull request
726, its act 8. It adds two asks: `write`, row 8, puts a value into state under a key and is
answered `true` or `false`; `read`, row 9, gives back the newest value written under a key, or
says none was found. A wire file written for version 2 runs under version 3 unchanged, since
every ask of version 2 keeps its form. The version is the runner's and the relay's, not the wire
file's. Weaver Web builds against that merged text.

## Goal

Weaver Web carries version 3. The board fixture and the frames file are WeaverAgent's again,
byte for byte, at `cffb87ef`. The stand-in a draft's test runs against answers `write` and
`read`, and the prompt Claude Code runs under names version 3. Objects may name `write` and
`read` in their legs. Assemble takes them, and the trace template says what each one leaves.

## Where it starts

`act/the-loop-contract-version-3` branches from `main` at
`d7edbfc04d0f544d42d815ef864bfe040468a811`. It holds this brief as its first commit, and its
draft pull request is opened against `main`. Two children stack on it. Child 2 branches from
child 1 and opens against child 1's branch.

## What was measured

- The carried files are WeaverAgent's at `7926684e` byte for byte today.
- At `cffb87ef`:
  - `loop-runner/weaver_board.py` has sha256
    `68a6f1b394a7672fc17574bf707d69f293d2207f4d03a6f64ebaf149956ffb06`;
  - `crates/weaver-harness/tests/fixtures/loop-frames.json` has sha256
    `8df83ed4623a512bd110ee80a25d8f1fb94f92e2827c7d447252b89474d3626f`. It holds 158 cases
    against 127; 31 are added and none removed.
  - `loop-runner/default-wires.py` is unchanged:
    `e11ac41761568afb90e85cb30c0f5b060a45c035d32f88d0bad9294ae5ea9ebe`.
- The new board judges all 158 cases of the new frames file correctly.
- Today's `fake_harness.py` runs a version 2 wire over the new board. A wire that writes makes it
  fail, since it holds no answer for `write`.

## Child 1: the carry

1. **The board and the frames file**, carried byte for byte from `cffb87ef` into
   `tests/fixtures/`.
2. **`src/claude/fixtures.rs`.** Re-pin the board's, the frames file's and the stand-in's
   SHA-256, and name the commit and the version.
3. **The stand-in, `tests/fixtures/fake_harness.py`.**
   - It answers `write` and `read` from one dict held for the stand-in's whole run, not cleared
     per pass. The newest write under a key wins.
   - A write answers `true`. A read answers `{"found": true, "value": v}` for the newest value
     written under its key, else `{"found": false}`.
   - So a draft can test a value read back in a later pass, which is the contract's keyed read
     across passes (the Planner's answer of 2026-12-04, Q2).
4. **The run's prompt, `RUN_PROMPT`**, names version 3 (`weaver-loop/3`). A draft written under
   version 2 keeps working, and nothing stored is migrated.
5. **The Spec** (2.16, 8.4, and 6.3 where it names the fixtures) and section 9's fixture rows.

## Child 2: the asks

1. **The closed list of asks**, `ASKS`, gains `write` and `read`: ten names.
2. **The card's version.** A card is version 3 where a leg names `write` or `read`, version 1
   where a leg names a version 1 ask, and version 2 otherwise.
   - Assemble takes versions 2 and 3.
   - The objects pane and the board's panel mark a version 3 card, as they mark version 1, in
     plain words: it needs an agent whose loop runner is at `weaver-loop/3`. An agent on an
     older carry refuses it at load. Weaver Web cannot see the agent's runner version (the
     Planner's answer of 2026-12-04, Q1).
3. **The trace template.** A `write` leg leaves `state.write`, then `loop.ask`. A `read` leg
   leaves `loop.ask`.
4. **The words that name version 2 as today's seam** name version 3: the assembler's end rule,
   the version 1 refusal and the version 1 mark. The default loop's note cites `cffb87ef`, with
   the same sha256.
5. **The Spec** (6.3) and section 9's rows.

## Not in this act

- The board's palette: Pieces names parts and flow symbols, never an ask, and a line is drawn
  from the card's own ends.
- The declaration's state election: `state.write` crosses the tee whole whatever the election,
  and WeaverAgent's state contract adds nothing to the election's vocabulary for it.
- Any migration of stored objects. Any change to the agent's side.

## Gates and proof

The repository's gates on each child's head, one suite at a time, on a fresh database. Each new
guard is shown to fail when it is removed. At the push word, the Planner compares the two
carried files by sha256 against WeaverAgent's tree at `cffb87ef`.
