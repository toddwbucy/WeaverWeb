# Weaver Web

Weaver Web is the frontend of the WeaverTools suite. This file is the operator's
documentation of the pages, for what a page does not say itself.

## Where things are

**Go to the Workbench first** to make an agent and talk to it. An admin opens `/workbench`,
which leads to `/workbench/make`, or presses Create new agent on the Agents list. Its steps
are Pair, Model, Place, Build, State, Loop, Load and Talk. Anyone holding a grant on an
agent reads its talk at `/workbench/talk/{agent}`, by the Talk link on its row in that list,
and writes to it where the grant carries `turn`.

The older pages still stand:

- **Setup and pairing** (admin): New agent is `/pair`. A paired agent's row in the Agents
  list opens its setup pages: Models, Adapter, Placement, Confirm and Agent.
- **The data cycle**, `/agents/{agent}/cycle`: the agent's loop, trace, filter and state, and
  a chat with it. `/agents/{agent}/loop` leads there.
- **The database**, `/agents/{agent}/loop?database=open`: the system prompt and save points,
  the state entries and Seed. Its Schema tab, `/agents/{agent}/prepare/schema`, holds the
  schema and its tables' rows. `/agents/{agent}/prepare` leads to the database.
- **The board**, `/agents/{agent}/loop?board=open`: the Loop page, below.

## The Loop page

An agent's Loop page shows its loop as a board in the middle. Build is on the left,
Contract and Details are on the right, and the Claude column is at the far right. With
nothing selected, Contract lists the objects; select one, on the board or in the list, and
Contract shows its card, with "All objects" to go back to the list. Details shows what is
set on the selection.

### Build

Build holds the loop's three verbs, numbered, in the order they are used. Each verb is
one button. A disabled verb gives its reason in one short line.

1. **Assemble** puts the tested objects together into one loop and saves it as the
   loop's next version. It builds one wire file from each object's latest version. It
   uses the board's order: first the assembly's objects in calling order, then the
   objects the assembly does not name.
   - An object goes in only when its latest version passed its test.
   - An object whose latest card was written for version 1 of the loop contract is left
     out, passed or not, since Assemble refuses that card.
   - The objects list in Contract and each object's card tell you which objects are left
     out and why.
   - Assemble is for a person holding operator on the agent.
2. **Apply** installs the saved version on the appliance. It does not change a running
   agent until Reload. It asks admin-con for `install-loop` and is offered only when your
   grants and the connection's ceiling carry that verb.
3. **Reload** unloads and loads the agent, so its next turn runs the loop the appliance
   holds. It asks for `unload` and `load`, and is offered to a person holding operator
   whose grants and the connection's ceiling carry both.

| Build says | It means |
|---|---|
| Needs operator on this agent. | Assemble and Reload are for a person holding operator on the agent. |
| No object is saved yet. | Assemble puts saved objects together, and none is saved. |
| No object has passed its test. | No object's latest version has passed its test with a card Assemble takes. |
| No version is saved yet. | Apply installs a saved version. Assemble one first. |
| Your grants lack install-loop. | Your grants on this agent do not carry `install-loop`. |
| Your grants lack unload and load. | Your grants on this agent do not carry both `unload` and `load`. |
| The ceiling lacks install-loop. | The connection's ceiling does not grant `install-loop`. |
| The ceiling lacks unload and load. | The connection's ceiling does not grant both `unload` and `load`. |
| admin-con is not connected. | admin-con is not connected, so nothing can be asked. |
| Not here yet on this agent. | The agent's admin service speaks an earlier version of the operator contract, which carries no loop. This is not a failure. |

### The columns

Build, Contract and Details are side columns. The board and the Claude column are not. Each
column's body scrolls on its own, and each open box keeps its full height, so with every box
open you can still reach every box's foot.

- **Folding.** Each side column folds whole to a 44px rail, using its Fold button at its
  top. The rail shows the word open and the column's name, and on Build and Contract a
  count. Its button opens the column again. The board and the Claude column never fold.
  Details stands folded where the selection has nothing to set, and its rail then says so
  and has no button.
- **Resizing.** Drag the 16px gap beside a column to resize it. The board gives or takes
  the difference.
  - With the gap focused, the arrow keys move it 16px.
  - Home or a double-click puts the column's default width back.
  - Dragging a side column well under its floor folds it.
  - Dragging the gap beside a rail outward opens the column.
- **Floors.** Build is at least 360px, Contract 480px, Details 360px, the Claude column
  892px and the board 1200px.
- **Kept.** Your browser keeps the widths and folds in one cookie of its own, which names
  no person. Without script, the Fold and open buttons still work and the gaps stand
  still.

The page draws as many columns as its width holds. A folded Contract gives back 436px and a
folded Details 316px. The widths below are the page's own width plus what the folded columns
give back.

| Width | What the page draws |
|---|---|
| 3388px and wider | Every column as kept. |
| 3072px to 3387px | As above, but Build is a rail that opens over the board's edge. |
| Under 3072px, the laptop pattern | Each side column is a rail that opens over the board's edge, and the Claude column is the strip under the board. |
| 760px and narrower | One column, which the page scrolls. |

For example, with Details folded the wide grid starts at 2756px. On a 2560px page with
every side column folded, the page draws three 44px rails, a 1440px board and the 892px
Claude column at full height.

## The system prompt and the save points

The first pane of an agent's database is the System prompt box. The Loop page's Build column
holds one line linking to it.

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
