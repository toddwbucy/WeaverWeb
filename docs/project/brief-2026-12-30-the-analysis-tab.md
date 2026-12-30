# Brief: the Analysis tab

**Date:** 2026-12-30. **Branch:** `act/the-analysis-tab`.

## Why

A person who runs an agent wants to know whether it did well, and to say so where it did. The
trace that Weaver Web keeps holds every turn, but no page lets a person read it as a talk and mark
it. The operator approved the design of such a page on 2026-12-29 and its pictures on 2026-12-30.

WeaverAnalysis holds every rule about a conversation, a mark and a plan, in one program. This
stack puts the pages before it. `weaver-analysis-web-contract` sections 2.5, 2.6, 2.8 and 7 are
the text to build against.

## The children, in their order

1. **The program**: started by a fixed path within its bounds, its version pinned by one commit.
2. **The marks file**: one for each agent, with this server as its one writer.
3. **The tab**: an agent's conversations and turns, and the open turn as a talk.
4. **The marking**: Right, Wrong and what else the program names, a note, and taking a mark back.
   One press saves, and the page stays on the turn.
5. **What a mark is for**: the plan of a replay, as the program gives it, and the warning before a
   trace with marked turns is dropped.

## What holds for each child

- Each child is a small draft with this branch as its base. Each stands on the one before it.
- The page never scrolls at 1366 by 768, and one main button stands in one fixed corner. It is
  usable by keyboard alone.
- The page works out no rule of its own. It shows what the program says, as plain text.
- **No replay is started.** The page shows the plan of one and stops there.
- No words of a real conversation enter the repository, a pull request or a picture on it.

## When the stack is whole

The whole gate runs on this branch. Its pull request says what each child does, how the program is
built, pinned and checked, and what a release must carry.
