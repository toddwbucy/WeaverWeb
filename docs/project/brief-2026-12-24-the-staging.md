# Brief, 2026-12-24: the staging's code act

**From the Planner, for the Executor of this repository.** The code of Spec 2.17's passage "A
session saves and stages, and a person installs", as
`docs/project/brief-2026-12-24-the-person-installs.md` and its Spec act (#523) wrote it. That
Spec text is this act's specification: where it says "this document's election", the election
is built as written. The act stacks on #523 and is retargeted to `main` once #523 merges.

## What the act does

1. **Off the door.** `install_loop`, `remove_loop`, `loops` and `read_loop` leave the hooks
   door and the text the door gives a session. Their tests go, or are re-aimed where a test
   pins a clause that still holds through another ask. The two perturbations section 9 names
   through a hooks removal are measured again on an ask that stays, or retired as the Spec
   says, and the pull request says which.
2. **The three stagings**: `stage_loop <name> <cap> <version>`, `stage_removal <name>` and
   `stage_withdraw <name>`, each an acting ask under the agent's reservation, the path judged
   again under it, with its grant, its refusals, its audit records (`loop stage`,
   `loop withdraw`) and its one identity transaction, as the Spec says.
3. **The request table** (migration `0086`): its kind, its fields, its one end (`installed`,
   `removed`, `dismissed`, `replaced`, `withdrawn`, `dropped`) and the record naming each end.
   One open request per agent and loop name, which the store holds with a partial unique
   index. `loop_install` gains a column naming the request, null on stored rows, and a
   removal's try is joined to its request by a row beside its first record.
4. **The page.** The Loop lane draws the open requests with Install or Remove, and Dismiss, by
   grant. The post carries the request's identity; the server resolves the request first,
   asks the stored triple and never the posted fields, and answers 409 for a request no longer
   open or a mismatch. The listener's outcome write ends the request `installed` or `removed`,
   after a 202 too. The lane says when a try ran on after its request ended. The Agents list
   shows the count by grant, and to an admin the line "a staged request no one here can carry
   out".
5. **Lifecycle writes**: `replaced` at a later staging; `dropped` at a switch to `column` in
   its version's write (a force-close drops nothing); `dropped` at a retirement, the host's
   and the web's alike, in its own write.
6. **`facts` and `changes`**: the extension section 9 owes. `brief` names save and stage, says
   that a person installs, and lists the open requests and the ten latest ended ones.
7. **Section 9**: each owed row built becomes a row with its instrument, and the owed count
   goes down to match; conformance headers on the files that carry the claims; each new guard
   perturbed once on a fresh database, failing for the reason its doc states.
8. **A tightened check meets stored rows**: the stored hooks audit records of `install_loop`
   and `remove_loop` read as they were saved, with a test that loads one after the change.
9. **Readers first**: the fact "who carries out a loop's install" moves from the session to a
   person. Every reader of the four asks leaving and of the Install and Remove forms is listed
   (file and line; ok or fix) before code, and the list goes in the pull request body.

## Stop and report

Stop where the Spec text contradicts the code in a way its elections do not settle, where a
write's order cannot keep the Spec's guarantees, or where the act passes 100 files, and say
exactly what does not fit.

## Interfaces other repositories read

Expected none: admin-con's `install-loop` and `remove-loop` lines, the contract's frames and
gate-con's enrollment asks are unchanged, and the hooks door, the request table and the
`loop_install` column are this repository's. The pull request checks it.
