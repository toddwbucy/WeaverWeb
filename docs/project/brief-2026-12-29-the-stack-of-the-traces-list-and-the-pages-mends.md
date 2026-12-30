# Brief: the stack of the trace's list and the pages' mends

**Date:** 2026-12-29. **Branch:** `act/trace-list-and-page-mends`.

## Why one stack

On the operator's ruling of 2026-12-29, small pull requests go into a stack, and one larger pull
request goes to `main`. A review and a merge by hand are then spent once for the whole. Each act stays
a small draft of its own, with this branch as its base.

## The children, in their order

1. **Data retention, number 1** (#576): what each run's file holds in bytes is kept in the catalog.
2. **The coordinator's new name** (#578): the documents follow WeaverAgent's crate, in text alone.
3. **Data retention, number 2**: the trace gets its own section of the database, and the list of save
   points stands in it (`docs/weaver-web-Spec.md`, section 7.13).
4. **The mixed turns**: a turn on the agent's page is known by its run and its name, since the names
   begin again in each run (section 6.5).
5. **The sentence on Talk**: where an answer was too long to send and stands whole on the page, the
   page says so.
6. **The board and the election**: the board reads no state election from a declaration. The schema laid
   on the agent holds it, and the board points to the page that shows it (section 6.3).

## What holds for each child

- Its own gate and its own text, with the word on interfaces that other repositories read.
- It is made from this branch after the child before it is merged down, or takes this branch in by a
  merge. `main` comes into this branch by a merge.
- **No child touches the two connector packages**, `weaver-link` and `weaver-connectors`, while they
  move to WeaverAgent.

## When the stack is whole

The whole gate runs on this branch. Its pull request says what each child does, what an operator must
know before the release that carries it, and every issue it closes.
