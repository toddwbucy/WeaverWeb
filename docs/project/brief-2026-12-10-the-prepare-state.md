# Brief: the Prepare state page

From the Planner, 2026-12-10. For the WeaverWeb Executor. The operator ruled the path and
approved the design on 2026-12-10; the Executor's plan was accepted the same day with three
answers, below.

## Why now

The operator ruled on 2026-12-10 that an agent's path is pairing, then Prepare state, then
the loop. He chose to fill the agent's state store as it stands now, through a widened seed,
and sent this design to briefs as written:

1. **A Prepare state page**, after setup and before the Loop page. The system prompt box
   moves here from the Loop page (the walk 3 polish act's child 2 made it a self-contained
   fragment for this move).
2. **Declared entries.** The person lists the agent's state entries, each a key, a sentence
   on what it holds, and the shape of its value. This is the schema for now.
3. **Filling them.** Each entry is typed, pasted, loaded from a file, or written by Claude
   Code. Drafts are kept in Weaver Web with versions, as the prompt's are.
4. **Both can edit.** The person and Claude Code both change the drafts. Where one would
   overwrite the other's change, a diff shows and asks to confirm.
5. **Seed.** One button sends the prompt and every entry through admin-con while the agent
   is unloaded. Admin's seed writes each entry as a write event in its one run and publishes
   the save point. The loop reads an entry with its normal `read`.
6. **Seeding is the person's button alone.** Claude Code never seeds.

The agent's side bounds a key at 1 to 255 bytes and a value at a JSON value of at most
61,440 bytes in the loop contract's write grammar. The first agent's entries run to tens of
kilobytes each.

## The answers to the plan's questions

- **The diff:** the `similar` crate without its default features. The pull request names
  the lock entry it adds.
- **The shape of a value:** a closed set, `text`, `number`, `true or false`, `list`,
  `object` and `any JSON`, checked by the write grammar and the JSON type. A free sentence
  stays in the entry's sentence.
- **Claude Code's change over a head it did not read** is held for the person, with a diff
  and a confirmation, the operator's own rule of 2026-12-10. It never lands by itself.

## The design, in short

- **Pages and routes.** The setup rail gains Prepare state between Confirm and the Loop.
  `GET /agents/{agent}/prepare` carries three panes: the system prompt box, moved whole with
  its routes under `/agents/{agent}/prepare/...` (the Loop page keeps one linked line), the
  declared entries, each in its own box, and Seed. Every write is a plain form that also
  posts through htmx into its own box. Declaring and saving take the grant line Save takes
  today, re-checked inside the write's transaction.
- **Tables.** One migration, `0068`, since the polish stack holds `0067`: the entries,
  versioned, at most 32 live per agent; the drafts, versioned, append-only, each its value's
  compact spelling with its digest and size; a change held for the person's confirm and the
  acts on it; and the seed's record, digests and sizes alone. Three audit target kinds. No
  value enters a record, a log line or an error.
- **How Claude Code writes a draft:** as the proposal does. Each turn lays the heads in a
  read-only `state/` folder; Claude Code writes `proposed-state.json`, each item naming an
  entry and the head version it read; the server reads it back at the turn's end. A write
  over the head it read lands as the next version; one over a head it did not read is held;
  a refused file is said on the page and in the next turn's facts.
- **Both can edit.** A write lands only over the head it was made from. A person's save
  over a moved head comes back with the diff and lands only by a confirm over the head then
  standing.
- **The facts.** The Loop page's note to Claude Code gains the entries block, placed so its
  tail's cut never takes it; the app prompt gains the Prepare state passage; the fake
  harness gains a pass started with the heads preloaded.
- **The seed.** One button, offered only where every condition holds, each refusal said:
  the grant's line, admin-con connected at the version that speaks the seed with the line
  in its ceiling, the agent unloaded and not in transition, every live entry valued, no
  change held. It sends the prompt's latest saved version and each head as one held ask,
  and keeps the answer's save point. No path from Claude Code reaches it.

## The children

Each child is a draft pull request against the stack, built from `main`
`f323d4793a88ab386a19ad0ca8d8c17d3bd4b697`.

1. **The Spec and the store.** The Spec's Prepare state sections and their section 9 rows,
   migration `0068`, the write grammar's check, the stores' writes and reads, and the audit
   kinds. The child's notes carry the seven interface questions for WeaverAgent's widened
   seed.
2. **The page.** The rail, the page, the prompt box moved from the Loop page, and declaring
   entries.
3. **Drafts.** Typed, pasted and file values with versions, the diff and the confirm.
4. **Claude Code.** The laid heads, `proposed-state.json` read back, the held change, the
   facts block, the app prompt and the fake harness's preload.
5. **The seed**, once WeaverAgent's Spec for the widened seed merges, built on its merged
   text alone. admin-con speaks it too, so a connectors release follows.

If the polish stack (#411) merges to `main` first, the stack merges `main` in before its
migration lands.

## Out of scope

- The seed's wire before WeaverAgent's Spec merges.
- The movable columns and the polish act's child 5 (placing a step): their own acts.
- A schema beyond the closed set of shapes.

## Acceptance

Each child carries the repository's gates, reported with their exit statuses. Each claim
about behaviour has a test that fails without its change. Where no test can run the
behaviour, the claim is carried by a walk on the test host, and the child says so.
