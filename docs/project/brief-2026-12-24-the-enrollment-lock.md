# Brief: the enrollment lock

From the Planner, 2026-12-24. For the WeaverWeb Executor.

Issue #522: two installs of one agent, asked at the same time, can leave its gate live with no
config laid, since nothing holds one agent's enrollment from its request to its adopt.

- Every enrollment of one agent is serialized, from before its row is read to its adopt's end,
  by a lock of the agent's own in the server's memory.
- A second enrollment waits for it as it waits for the authority lock, then reads the row. One
  that does not get it asks nothing and says so.
- A test with two installs at once, against the real listener and a connector that keeps one
  request, as the box does.
- Section 8.2 states the rule as built.
- A small pull request of its own, from main, with the full gates on a fresh database.
