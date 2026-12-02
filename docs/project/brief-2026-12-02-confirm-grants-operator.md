# Brief: Confirm grants the confirming person operator

From the Planner, 2026-12-02, on the operator's word of the same day.

**What was found.** In the first walk of a paired appliance against a server built from
`main` `3dbd79e4`, an admin confirmed a setup, the model copy ended `done` and the tuple
was written, and the agent's loop page then answered "no such agent". The setup pages are
the server-wide admin's (Spec 6.2), and the agent's own pages answer a grant on the agent
alone (Spec 2.13, `reading::readable` over `access::roles_on`). The server-wide `admin`
grant names no agent by schema (migration `0015`), and nothing from pairing through
Confirm writes a grant on the new agent. A lone admin cannot grant themselves one on the
grants page, which refuses a grant whose grantee is the writer, so the only way through
was the host's `grant add`.

**The ruling.** The operator chose: Confirm grants the person who pressed it the role
`operator` on the paired agent.

## The act

1. When the tuple's write moves a setup to `confirmed`, the same transaction grants the
   person who pressed Confirm `operator` on the paired agent.
   - Audited as the other grants are, the author being the confirming person.
   - Where that person already holds a live `operator` grant on the agent, none is
     written and nothing fails.
   - Where the tuple's write is refused, no grant is written.
2. The Spec says who holds a role on a newly confirmed agent: at the setup pages'
   passage of section 6.2, and where section 2.13 needs a line.
3. The tests: an admin pairs and confirms a setup, follows the Build page's loop link as
   that same admin, and the loop page answers 200, failing on `main` and passing on the
   head; a grant held is not granted again; a refused tuple grants nothing.

## Not in this act

- The Build tab's rename to Loop, the loop on the tab itself, and a simple default loop:
  a plan after the walk.
- A backfill for agents confirmed before this change.
- Sign-in.

## Delivery

One branch from `main`, one draft pull request against `main`, the repository's gates on
the head before the push.
