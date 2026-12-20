# Brief: the catch, stack 1 of the catcher

From the Planner, 2026-12-19. For the WeaverWeb Executor. This brief records the catcher's
plan as the Planner accepted it that day, with the Planner's five answers and one point added
for the drain, written here for the record. The plan is the Executor's, sent the same day
against Spec section 7.11 (merged as #465) and `weaver-admin-operator-contract` section 8.5 as
merged on WeaverAgent's `main` at `f802e21eb32de43817d83a0231843f6483cc0f96`.

## The goal

Weaver Web becomes the trace's catcher at the operator contract's version 11. admin-con opens
the service's trace connection, carries each line of the agent's feed to the server as its
exact bytes, and reports lines taken only once the server has stored them. The server holds
each line in memory, writes it to storage behind, checks the chain, records each break, and
feeds the live window from the catch. Below version 11 the relay of section 7.2 stands
unchanged.

## Two stacks

1. **The catch** (this stack, `act/the-catch`):
   - **A**, the Spec;
   - **B**, the link and admin-con at version 11;
   - **C**, the server's catch, its catalog and its files.
2. **The catch's settings** (a later stack, built against this one's merged text):
   - **D**, the agent page's trace state and the operator's two settings;
   - **E**, dropping a run's trace.

## What section 7.11 does not yet say, from the merged contract

- **The overlap** (8.5.3): a newer trace connection replaces the older, which closes once the
  line being written to it finishes, within 10 seconds. Until then both receive the feed.
- **`from` within 10 seconds of `open`**, and a `from` above the next line's number, are the
  connector's to keep (`ask_malformed`, section 8.2), beside the `taken` above the highest line
  sent that 7.11 already names.
- **The refusal words of 8.2:**
  - `stopping`: an intake while the service stops;
  - `buffer_full`: an intake, or a `trace_full` that changes `on_full`, with no room for the
    service's own lines;
  - `busy`: on an intake whose worker has closed, after a 5-second wait.
- **After an unload under `hold` with Weaver Web away** (8.5.5), the next load is refused
  `busy` until Weaver Web has taken lines enough for the service to read the run's end.
- **`trace_full` for a name of no agent** is refused `agent_unknown`, and the connection
  stands.

## The bindings, each with its own test

1. **`from` before `taken` on a new connection.** admin-con sends no `taken` until a line at or
   past the number it reports has arrived on this connection.
2. **Each line is kept once, by its number, across the overlap.** A line whose number the catch
   holds is compared byte for byte with the held line. The same bytes are no break.
   **Different bytes at the same number are a break**, said "line {n} came twice with
   different bytes" (the Planner's ruling of 2026-12-19, inside 7.11's rule that every break
   is kept and said).
3. **Loads refused `busy` after an unload under `hold`**, until lines are taken: the agent's
   page says why (stack 2).
4. **`taken` only after the line is whole, checked against the chain, held in memory, and
   written and synced.** "Checked against the chain" means the check ran and its verdict is
   recorded: a line that breaks the chain is kept as received and acknowledged once whole,
   recorded and synced (the Planner's answer of 2026-12-19), since refusing it would hold the
   service under `hold` for ever.
5. **`from` from `open`'s instance**:
   - the server names, at each opening of the plane, the instance it last caught and the next
     number it needs;
   - admin-con opens the trace connection only once it has them;
   - it sends `from` with that number where `open`'s instance matches, and 1 where it does
     not, within 10 seconds of `open`.
6. **The refusal words** `stopping` and `buffer_full` are said in Weaver Web's words, with what
   the operator does (stack 2).

## Added for sub-act B

**The drain before a verb waits for an `idle` whose `next` is one past the last line
relayed.** That wait is bounded, and the Spec says what the verb does when the bound passes.

## The cut-over

**The catcher is released and installed before any paired appliance's service moves to
version 11**, since at version 11 the relay is refused `relay_unreachable` and an older
admin-con would show the trace's door closed. The Planner holds this order. Section 7.11
says it once, as a deployment note, naming no machine.

## The recorded exchanges

WeaverAgent's contract test recorded the real service's exchanges as fixtures on its `main`
at `f802e21e`. The catcher's tests read them from `tests/fixtures/trace-feed/`, in the form
the Planner rules, with a `SOURCE` naming WeaverAgent's commit and folder. No test reaches a
service: admin-con's tests run against a fake at the socket that replays them.

## The scope boundary

- No retention rule; the manual drop of stack 2 is its first form.
- Nothing is shaped for Weaver Analysis's later reading of the store.
- The server never reaches the agent: only admin-con feeds the catch.
