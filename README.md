# Weaver Web

Weaver Web is the frontend of the WeaverTools suite. This file is the operator's
documentation of the pages, for what a page does not say itself.

## Where things are

**Go to the Workbench first** to make an agent and talk to it. An admin opens `/workbench`,
which leads to `/workbench/make`, or presses Make an agent on the Agents list. Its steps
are Pair, Model, Place, Build, State, Loop, Load and Talk. Anyone holding a grant on an
agent reads its talk at `/workbench/talk/{agent}`, by the Talk link on its row in that list,
and writes to it where the grant carries `turn`.

Other pages:

- **Pair and Adapter** (admin): the Workbench is the one way to make an agent since 2026-12-31,
  and `/pair` and the older setup pages' addresses lead to it. A setup's Pair page,
  `/pair/{setup}`, holds the appliance's report and directories. Its Adapter page,
  `/setup/{setup}/adapter`, reached from the Model step, picks an adapter or none.
- **The data cycle**, `/agents/{agent}/cycle`: the agent's loop, trace, filter and state, and
  a chat with it. `/agents/{agent}/loop` leads there.
- **The database**, `/agents/{agent}/loop?database=open`: the system prompt and save points,
  the state entries and Seed. Its tab Rows and install, `/agents/{agent}/prepare/schema`, holds
  the rows of the schema's tables and the move onto the agent. The schema itself is edited on
  the data cycle. `/agents/{agent}/prepare` leads to the database.

## The system prompt and the save points

The first pane of an agent's database is the System prompt box.

- **The box** holds the latest version saved in Weaver Web, or the shipped default, marked
  as not saved. Under it, the page says which prompt the agent reads back, with its digest
  and the save point that holds it. It can also say that no prompt is installed, that a
  prompt is installed whose text was not kept, or that the latest save point does not say
  which prompt it holds.
- **Save** keeps the text in the box as a new version in Weaver Web. A saved version keeps
  its text; no audit record does. The prompt is at most 32,768 bytes as the agent carries
  it: a quote, a backslash, a tab and each half of a line break count two bytes. A control
  character other than tab and line break is refused. If Save refuses the text, it stays in
  the box.
- **Install prompt** puts the latest saved version into the agent, and the next load seats
  it. It needs the agent unloaded.
- **The save points** are listed newest last. The last one is what the next load
  restores. A save point that cannot be restored shows why in place of its button.
- **Restore this save point** makes the save point you pick the one the next load
  restores. It needs the agent unloaded. The agent page's `restore` verb is unchanged.

| The box says | It means |
|---|---|
| Your grants lack seed. | Your grants on this agent do not carry `seed`, which Save and Install prompt ask. |
| Your grants lack read-prompt. | Your grants do not carry `read-prompt`, so the agent's prompt is not read back. |
| Your grants lack list-save-points. | Your grants do not carry `list-save-points`, so no save point is listed. |
| Your grants lack restore. | Your grants do not carry `restore`, which Restore asks. |
| admin-con is not connected. | Nothing can be asked of the agent. Save still works. |
| The appliance's admin is older. | The agent's admin service speaks an earlier version of the operator contract, which carries neither the prompt nor the save points. |
| The ceiling lacks seed. (and the other lines) | The connection's ceiling does not grant that verb. |
| The agent is not unloaded. | Install prompt and Restore wait for the agent to be unloaded. The box still reads back. |
| The agent is in transition. | Install prompt waits until the agent is at rest. |
| The load state is not read. | Weaver Web has not read the agent's load state yet. |
| No save point can be restored. | No listed save point can be restored. |
