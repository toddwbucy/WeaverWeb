# Brief: the checkpoint of 2026-12-15, Spec 6.3 and then C1 to C5

From the Planner, 2026-12-03, on the operator's word of the same day.

**What changed.** The operator ratified the Loop page's design on 2026-12-02. It ends
with a roadmap, whose first milestone is the checkpoint of 2026-12-15. The design
system step for the page (act J1, #310) is merged. WeaverAgent's administrative path,
version 4 of `weaver-admin-operator-contract` (WeaverAgent #715), is merged: the prompt's
install and read-back, the save points listed and restored by name. Version 2 of
`weaver-harness-loop-contract` (WeaverAgent #716) is in review.

## The acts, in order

1. **Spec 6.3 amended to the ratified page.** Documents only, its own draft pull request
   against `main`, before the first code act. It carries:
   - the opening's words of 2026-11-25 giving way to the ruling of 2026-12-02 (the drawn
     board on 2027-01-18, the administrator the only user, a working prototype, the
     release expected in February) and the editor's textarea sentence;
   - the five regions named, with the system prompt's box among the left boxes, and
     which regions each date holds;
   - the loop's file assembled from objects in order, a passed test before assembly, and
     the logic inside each object;
   - each leg's keeps entry named as part of its object, the merge of the entries into
     the loop's file being a later step, after WeaverAgent's act on it;
   - the default loop named as WeaverAgent's, the one-line verification loop once
     WeaverAgent's act on the prompt lands;
   - the draft's test named the pre-push check;
   - section 6.1's board passage reconciled with the object, and section 2.16's line on
     the Loop page.

   Not in it: IAM's roles, the verb search and library loops, and the check that a loop
   inside an object states its limit and its exit (sized later).
2. **C1 to C5, one stack.** The base branch `act/the-checkpoint`, branched from the Spec
   act's head once the Planner accepts it, its own draft pull request against `main`, and
   one child pull request per act against the base, in this order. C4 may start once C1
   stands, and C5 once C2 stands. When the Spec's pull request merges, the base is
   retargeted to `main`.
   - **C1: objects and their hashes stored**, append only, each leg's keeps entry among
     them, so the later merge needs no change of schema. **The addendum of 2026-12-03**,
     for C1 and C2: each object version leaves room for the hash of the prompt Claude Code
     ran under, beside the hashes of the code and the test. Today that prompt is
     `RUN_PROMPT` in `src/claude/run.rs`; a fuller fixed prompt for the chat window, being
     drafted, takes the same field, so no schema change comes later.
   - **C2: a draft pair saved as an object**, its test's pass recorded against the
     object's hashes.
   - **C3: the assembler and its record** of which objects made each file. Today's end
     rule, exactly one object reaching `turn`, is one function, since after WeaverAgent's
     harness takes version 2 of the loop contract it becomes "every pass reaches end or
     refuse".
   - **C4: the object list on today's Loop page**, with Assemble and save.
   - **C5: the strip on today's Loop page**, for an admin, through Claude Code's
     existing `send`, `run` and `read`.

## Done when

On today's Loop page, an operator saves a loop as objects and each object's test
passes. Weaver Web assembles one file and records which objects made it. The file
installs, and a turn goes through the gate and back. The file's hash on the load record
equals the one on the assembly record. The stack's last report says how each sentence
was measured.

## Delivery

Draft pull requests only, the repository's gates on each head before its push. One
suite at a time.
