# Brief: the loop's carry

From the Planner, 2026-11-30, on the Executor's plan of the same day, which the Planner
accepted as written.

**Authority.** The operator's word of 2026-11-30 puts the loop's carry ahead of Claude
Code: "Without it no loop reaches an appliance." His rulings of the same talk:

- **A changed loop takes effect by `unload` and then `load` for now.** Two reloads are
  WeaverAgent #685, closer to release.
- **The Python is 3.15 from Fedora.**

His rulings of 2026-11-25 stand: "Pairing is admincon only", and gate-con "is not
started, enrolled or tested at pairing. It is created at loop install, with its config."

**The contract.** WeaverAgent #680 holds version 2 of `weaver-admin-operator-contract`,
section 8.9: `install-loop` and `read-loop` on the weaver-admin service's socket, the root
program behind them, the default loop laid at an agent's creation, and a serving load
with no loop refused. The Spec child was drafted against #680's head `68746e82`. #680
merged on 2026-11-30 as `c247b5bc`, and every citation was checked against that merge,
which moved none of the documents cited. **No code
child builds against an unmerged contract** (`process/WeaverTools-Suite-Workflow.md`
section 7), so the code children wait on that merge.

**The base.** This stack, `act/the-loops-carry`, branches from `main` `40dd96c5`.
Claude Code's stack pauses, its children 1 to 3 kept local.

## What happens today

- admin-con opens the service at version 1 and keeps the eight verbs alone. A grants
  answer naming `install-loop` or `read-loop` would be logged and dropped.
- The connection to the service carries lines alone. Nothing writes or reads the raw
  bytes that section 8.9's frame carries.
- An appliance's gate plane reads `none` from its pairing (migration `0033`), and no
  write moves it to `live`.
- The Loop page (#227) saves an agent's wire file in versions on the console. It stands
  on a parked stack whose migrations collide with `main`'s.
- Claude Code's drafts live in the drafts folder. The server reads one through
  `weaver-claude`'s `read` ask.

## The children

The order is 1, then 2 and 3, then 4, then 5 and 6, then 7. The stack stays under 200
files touched.

| # | Child | What it holds |
|---|---|---|
| 0 | This brief | |
| 1 | **The Spec** | Version 2, its fallback, the ten-line ceiling, and the two asks over the link. Install from a saved version and read back. The two lines in the roles, and the draft's hand-off. Gate-con at loop install, left open on the operator's answer. The section 9 rows, owed. Docs only. |
| 2 | **admin-con speaks version 2** | The opening at 2 and its fallback to 1. The ten grants. The bounded raw-byte write and read. `install_loop` and `loop` in the invoker, each digest checked against its header. |
| 3 | **The link carries the two asks** | Two frames to admin-con and their answers, and a hello capability. The held ask with its first record and outcome. Both lines in the vocabulary and the roles, by migration. |
| 4 | **The Loop page, with Install and Read back** | #227's four heads brought onto this stack, their migrations renumbered then. Install of a saved version, and read back with `laid` and the three digests. Every refusal shown in its own words. |
| 5 | **Gate-con enrolled at loop install** | The gate's request carried over admin and signed under the authority lock. The register write from `none` to `live`, audited, and the hand-off to gate-con's `adopt`. **It waits on the operator's answer** to who runs gate-con's root step. |
| 6 | **A draft to the Loop page** | A draft saved as a new version through `read`, judged as a save, its record naming the draft. After Claude Code's pages. |
| 7 | **End to end on an appliance** | The live measurement, and the after-action review. |

## The acceptance

Each child carries its tests and perturbations, and each perturbation is shown to fail.
For each child:

| Child | Accepted when |
|---|---|
| 2 | **Version 1 and version 2 both work.** A version 1 service is served at version 1. Late bytes are refused `ask_malformed`. A header that disagrees with its bytes is a fault. `busy` and `not_granted` are carried. |
| 3 | **An ask is refused outside the ceiling and without a grant.** No wire file's text enters a log line or a record but its digest and size. |
| 4 | **The page shows the loop and its refusals.** Install takes only a saved version. Read back shows what is laid against what was saved and what ran. A version 1 service reads "not here yet". |
| 5 | **The gate is enrolled once.** It is enrolled only after a `LoopInstalled` and only where it reads `none`, never twice. The server keeps the gate's fingerprint alone. |
| 6 | **A draft is judged as a save.** A draft past the bound, or one that is not UTF-8, is refused. The saved digest is the console's own. |
| 7 | **The loop runs on a real appliance.** The default loop reads back on a fresh agent. A changed loop goes in, reads back, and composes the next load, the `load` event naming its digest. The gate dials, and a first turn passes. |

## What is open

- **Who runs gate-con's root step**, which makes its key, **and its `adopt`**, once a
  loop is installed. admin-con holds no privilege, and the operator contract's socket
  carries no gate (its section 8.10). The Planner put three ways to the operator on
  2026-11-30. Child 5 and its Spec paragraph wait on his answer.
- **Whether a draft needs a passed test before it is saved as a loop.** The Planner's
  reading, not a ruling: the last test's result is shown beside the button and gates
  nothing.

## The scope boundary

- No box path, account, group or address enters this stack: the appliance profile's
  constants alone, as the ruling of 2026-11-17 admits.
- WeaverAgent is not edited. A gap in its contract is an issue on it, worked out first
  in WeaverTools.
- No reload verb, no removal of a loop and no history of loops beyond the console's
  saved versions, as version 2 opens none.
