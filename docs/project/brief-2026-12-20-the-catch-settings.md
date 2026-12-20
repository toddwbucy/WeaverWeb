# Brief: the catch's settings, stack 2 of the catcher

From the Planner, 2026-12-20. For the WeaverWeb Executor. This brief records the Executor's
plan for stack 2 as the Planner accepted it that day, with the Planner's seven answers. The
plan was written against Spec section 7.11 as merged with stack 1 (#487, main at
`a09376087e25a1e8d9cb61bd1d416f9f9baeaf6c`) and `weaver-admin-operator-contract` section
8.5 as it stands on WeaverAgent's `main` at `3c1fa48da040ec178f5573f08eb7d5bc2bb1fe22`.
Section 8.5 is unchanged since stack 1's pin `f802e21e`; the contract's one change since
moves `seed_state`'s removal to a later version, which 7.11 already reads.

## The goal

The operator's two settings for each agent's trace (when the agent's buffer fills, and the
buffer's size), the trace's state on the agent's page, the feed's refusals in Weaver Web's
words, and the manual drop of a run's trace, as section 7.11 states them.

## The sub-acts

1. **D0, the Spec.** Section 8 names the `trace_full` ask and its answer frame. Section 7.11
   says who asks it and why, that it runs outside the verb slot, and where its last answer is
   kept and dated. The page's trace state, the settings forms, and the drop's order and grant
   are stated. Section 9 carries a row for each claim.
2. **D1, the link and the store.** A migration keeps each agent's settings and the service's
   last answer. The admin plane carries `trace_full` to a connection whose hello stated
   `feed`, and admin-con sends it on a control connection of its own. The server asks it at
   each new instance and at a person's change. Tests run against the fake service, from the
   recorded fixtures.
3. **D2, the agent page.** The trace's state, the two settings forms, the warning of section
   8.5.5, and the load's refusals in Weaver Web's words. Its layout waits for the operator's
   answer (question 6).
4. **E, the drop.** A migration marks a run dropped. The drop goes through the catch's writer.
   Every reader of a run's file is listed before code, and the list goes in E's pull request
   body. E branches from D2.

## The seven answers

1. **The server asks `trace_full`** at each new instance it meets, audited as its own, and
   again at a person's change. admin-con stays a conduit (Spec 2.14). Section 7.11's sentence
   is amended to say so, and why.
2. **`trace_full` runs on a control connection of its own**, bounded at 10 seconds, outside
   the invocation slot and the drain. A test shows a change going through while a held load
   runs.
3. **The grant is the role `operator` on the agent**, as the alerts' acknowledgment is. No new
   grant line.
4. **The load's refusal.** WeaverAgent's recorded fixture T10
   (`tools/trace-catcher/fixtures/T10-intake_buffer_full_refuses_load.ndjson`, on its `main`
   since `3c1fa48d`) records the refused load as exit 1 with
   `{"kind": "descriptors_unusable"}`, and no member names the service's word, which the
   contract's "naming the service's word" does not match. The Planner takes that to
   WeaverAgent as an issue. Until it is settled, the page says one sentence for
   `descriptors_unusable` (the service refused the load's descriptors, and what the operator
   does next), and names a word only where a member carrying it is present. Both are tested.
5. **The drop** is an `operator` holder's, refused 409 for a run not closed. The row names who,
   when, and the drop's audit record.
6. **Where the state is drawn** is the operator's to rule. D1 is built meanwhile, and D2's
   layout waits for the answer.
7. **The order** is D0, D1, D2, E, each a draft against the stack, with E branched from D2.

## The scope boundary

- No retention rule. The manual drop is its first form.
- No contract moves. The stack is cited from no other repository.
- The server never reaches the agent. No test reaches an agent or a real service.
