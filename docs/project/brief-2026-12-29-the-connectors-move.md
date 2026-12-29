# Brief: the connectors move to WeaverAgent, numbers 1 and 2

From the Planner, 2026-12-29. For the WeaverWeb Executor. The operator approved the move that
day, to be done "very carefully".

**Why.** gate-con and admin-con stand on the agent's appliance and speak with the agent's own
service. They are shipped with the agent and change with it. Their code belongs in the
repository whose release carries them.

**What.** The two programs and the language they share with this server go to WeaverAgent as two
packages. This server then uses the shared one from an exact version. Six numbers, each an act
of its own:

| Number | Repository | What |
|---|---|---|
| 1 | WeaverWeb | Cut the links between the connectors' code and the server's |
| 2 | WeaverWeb | Two packages in this repository, `weaver-link` and `weaver-connectors` |
| 3, 4 | WeaverAgent | Takes the two packages, `weaver-link` first |
| 5 | WeaverWeb | Uses WeaverAgent's packages and removes its copy |
| 6 | WeaverWeb | The release carries no connector, and the documents say where they went |

## Number 1: cut the links

1. No program changes what it does, and every byte on the wire stays as it is.
2. A helper that both ends use goes to a place both may use. The old place keeps its name, so
   no caller in the server changes for it.
3. Tests that need no server make their own certificates. One test stays here that holds the
   server's real certificates to the same client, so that the stand-in cannot drift.

## Number 2: two packages

1. `weaver-link` holds the language both ends speak. `weaver-connectors` holds the two programs.
   Each is as small as it can be. What only the server uses stays with the server.
2. The stand-ins that both sides' tests need are behind a feature named `stand-ins`. No program
   turns it on, and a test holds that.
3. The tests that need no server move with the code. A test that runs both ends stays here.
   A file that holds both kinds is split by whole tests.
4. The programs' names, accounts, folders and units stay as they are. The connectors stay
   without SQLite and without OpenSSL.
5. No improvement comes in with the move.

## With each of the two

- the count of tests before and after, the tests that ran without a database among them;
- the list of what moved, with its checksums;
- every line that differs from what stood before.

## The freeze

From the merge of number 2 to the merge of number 5 nobody changes the connectors' code or the
shared language, in either repository.
