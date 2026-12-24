# Brief: H2c, an admin's force-close of an agent's hooks folder

From the Planner, 2026-12-24. For the WeaverWeb Executor. The operator's pick of 2026-12-24,
as the Planner sent it.

## Pick 2: force-close for an admin

The act, call it H2c. Do not start it yet. Order: #513 (S2) through my grade first, then H2c, then H3.

- **Who.** A person with the admin role only. Any other role is refused, with its own refusal text.
- **When.** Only where the switch back to the column refuses because the folder is too big to check (over 4,096 entries or 16 levels deep) or holds a link. Anywhere else the force-close is refused, and the normal switch is the way.
- **What it does.** The folder is closed without the column taking it, under the same reservation as a switch, so it cannot race one. The agent is marked as needing the operator, and the page says so plainly with the remedy. No file in the folder is read, followed or removed by the server.
- **Record.** Its own audit record, naming the admin, the agent, the reason the switch refused, and the outcome.
- **Spec.** A clause in 2.17 and a section 9 row for each new refusal and the record.
- **Tests.** The refusal for a non-admin, the refusal where the switch would succeed, the close under a held reservation, and the mark on the agent. A perturbation for each guard.
- **Base.** main, once #509 is merged. A draft PR and a report, as usual. Hand the build and the gates to a subagent.
