# Brief: the system prompt card saves drafts in Weaver Web, starting from a short generic prompt

From the Planner, 2026-12-08. For the WeaverWeb Executor. On the operator's word of
2026-12-08: save the system prompt in Weaver Web, and for now start from a simple, short,
generic system prompt.

## Why

The System prompt card is read only on an agent whose appliance runs an admin service
older than version 4 of the operator contract. That is right for installing a prompt,
since only version 4 takes one, and wrong for writing one: writing a prompt must not
depend on the appliance.

## What to build

1. **The box takes text on every agent.** Save keeps the text in Weaver Web, versioned
   per agent, with who saved it, when and its SHA-256, as the Claude Code app prompts are
   kept on IAM. Every save is audited and append-only: a later save is a new version, never
   an edit in place. The byte bound stays as it is, 32,768.
2. **A short generic default.** An agent with no saved prompt opens the box holding this
   text, shipped in the repository and marked "the shipped default, not saved yet" until
   the first save:

       You are a helpful assistant. Answer each request clearly and briefly.
       If you do not know, say so. Do not invent facts.

   The wording changes only if a rule of the repository requires it, and the report says
   so.
3. **Install stays as it is.** Install prompt sends the latest saved version, and only
   where admin speaks version 4 of the operator contract or later. On an older appliance
   the button stays disabled, with the sentence the card already carries.
   - The card shows which saved version, if any, is installed on the agent.
   - It also shows whether the latest saved version differs from it.
4. **Claude Code sees it.** The agent's note to Claude Code names the latest saved prompt
   by its version and SHA-256. It does not carry the text unless the note already carries
   such texts.

## Rules

- A branch from `main` and its own draft pull request aimed at `main`.
- The operator's rule of 2026-12-08: work added after a pull request leaves draft sends it
  back to draft, so everything is finished before the report.
- A migration if needed, append-only.
- The Spec section that holds the card states each rule.
- The full gate, perturbations and a test release.

## Report

The head, the gate, the test release, and where the default prompt's text lives.
