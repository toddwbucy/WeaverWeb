# Brief: the Workbench, one page to make an agent and talk to it

From the Planner, 2026-12-28. For the WeaverWeb Executor. The operator approved the plan and
the start of the build that day.

**Why.** The operator finished the first full walk that day: the pages made, loaded and
talked to an agent on a real machine for the first time. In the operator's words, there was
"a lot of bouncing around between pages ... That whole workflow should have been on the same
page, it feels like, and it should have been moving left to right."

**What.** One page, the Workbench, where parts are put together for a job. It is where human
judgment is applied. The first jobs are Make an agent, Talk, and Look at a turn. Plain names
only.

## The rules of the page

1. The page itself never scrolls. Only a long text or list scrolls, in its own box, one at a
   time.
2. Steps run left to right across the top. A finished step stays there with its result, and
   a click goes back to it.
3. Screens slide sideways, under half a second, and not at all where the browser asks for
   reduced motion.
4. One main button, always in the same corner, names the next act. When a step is done the
   next one opens by itself.
5. A failure is said on its own step, in plain words, with what to do next.
6. It is designed for 1366 by 768 first. A wide window shows more and never only stretches:
   from about 2000 pixels a side panel shows the declaration as it fills in. A small screen
   reaches the same facts by a click.
7. Light theme by default, large text. The dark theme needs stronger faint text and clearer
   edges.
8. A person can do every step with no AI.

## What the operator answered

- "Build it" is one click for the copy and the model check.
- Everyone with a grant on an agent may read its past talk.
- The State step offers Basic alone. A second schema, with its loop, comes in once
  WeaverAgent has merged them, and the list is ready for it.

## Order

One stack, `act/the-workbench`, of five drafts, then a later act:

1. the Spec text and this brief;
2. the page itself, with Pair, Model and Place;
3. Build and State;
4. Loop and Load;
5. Talk with its history, and the wide side panel.

Look at a turn follows in an act of its own.

## Held to in every child

- The page never scrolls at 1366 by 768, and one main button stands in one fixed corner.
- Load shows its results only after they happened.
- The pages stay usable by keyboard.
- No old page is removed before 2027-01-18.

## Out of scope

- No file tree in the side panel. It shows the declaration alone.
- No setting of the temperature or the longest answer.
- No frame, no connector change and no change in another repository.

Room is left for a line of time beside each message in Talk, since a later act hands the
agent the date and time with each message.
