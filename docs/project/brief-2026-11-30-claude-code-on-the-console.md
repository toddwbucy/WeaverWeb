# Brief: Claude Code beside the console

From the Planner, 2026-11-30, on the Executor's plan of 2026-11-29 and the operator's
answers of 2026-11-30, quoted where they bind.

**The base.** This stack, `act/claude-code-on-the-console`, branches from the transfer
stack's last child as carried onto `main` `e01f5dde`, with its fix round of 2026-11-30
on it (`9d1b723c`), so its migration is `0040`. It is rebased when the refusal and
transfer stacks reach `main`.

## What happens today

- The Loop page waits on a way to have Claude Code draft a wire and its test, and to run
  that test, from the console. Nothing of it stands.
- `weaver-web` starts no child, switches no user and holds no credential but its own
  (`tests/no_privilege.rs`). That stays true through this act.

## What to build

**Two new binaries in this repository**, each run by its own service unit and neither
started by `weaver-web`:

- **`weaver-claude`** runs Claude Code on the drafts folder.
- **`weaver-wire-test`** runs a wire's test, with no network.

Each listens on a local stream socket. The server is their only client, checked by the
peer's credentials on every connection.

**Why two units and not one.** A unit cannot drop its own network for one child, and
starting a unit takes a privilege the server must not hold. So the test runner is a second
long-running unit with `PrivateNetwork=yes`, and the server asks it directly.

### The units

| Directive | `weaver-claude` | `weaver-wire-test` | What it guards |
|---|---|---|---|
| `User=` / `Group=` | its own service user, no login shell | its own | Claude's code never runs as the server's user, so it never reaches the authority, the database or the Hugging Face token |
| `DynamicUser=` | no | no | a fixed user owns the credential file and the drafts across restarts |
| `ProtectSystem=strict` | yes | yes | the whole filesystem is read-only to it |
| `ReadWritePaths=` | the drafts folder and its own state folder | its scratch folder only | the drafts folder is the one place Claude writes |
| `ReadOnlyPaths=` | none | the drafts folder | tests read the draft and cannot change it |
| `ProtectHome=yes`, `TemporaryFileSystem=` over other state | yes | yes | it sees no home, no checkout and no model cache |
| `InaccessiblePaths=` | the server's config, authority, model cache and operations log | the same | defence past file modes; install parameters, never written in the repository |
| `PrivateTmp=yes` | yes | yes | no shared temporary folder with the server |
| `PrivateNetwork=yes` | no | **yes** | a test cannot dial anything |
| `IPAddressDeny=any` + `IPAddressAllow=` | the API's published address ranges and the resolver, as install parameters | not needed | Claude Code reaches the API and nothing else |
| `RestrictAddressFamilies=` | `AF_UNIX AF_INET AF_INET6` | `AF_UNIX` | no raw or netlink sockets |
| `NoNewPrivileges=yes`, empty `CapabilityBoundingSet=`, `RestrictSUIDSGID=yes` | yes | yes | no setuid helper can raise it |
| `SystemCallFilter=@system-service`, `SystemCallArchitectures=native` | yes | yes | trims the kernel surface |
| `ProtectKernelTunables/Modules/Logs=yes`, `ProtectControlGroups=yes`, `ProtectProc=invisible`, `ProcSubset=pid` | yes | yes | no view of the server's process or its environment |
| `LockPersonality=yes`; `MemoryDenyWriteExecute=` | yes; **no** | yes; **no** | MDWE breaks Node's JIT and Python's ctypes, so it stays off, and the Spec says so |
| `MemoryMax=`, `TasksMax=`, `CPUQuota=` | bounded | bounded tighter | a runaway test or session cannot starve the server |
| `UMask=0077` | yes | yes | what they write is theirs alone |

**Egress** (the operator, 2026-11-30): "the addresses first, with the proxy possible
later". `IPAddressAllow=` takes the API's published address ranges as an install
parameter, and the runbook says where they are read. A forward proxy that admits the API's
host by name, reached through `HTTPS_PROXY`, is a later act's, not this one's.

**Claude Code's environment in the unit**, built from nothing, inheriting nothing:
`CLAUDE_CONFIG_DIR` at its state folder, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, a
fixed `PATH`, and exactly one credential variable.

**What Claude Code may do.** Each ask runs `claude -p` in the drafts folder, its tools
limited to reading and writing files there, with no shell tool and no web tools. Claude
writes code and tests and runs neither; the test runner runs them. The allowed tools are a
constant in `weaver-claude`, never taken from the ask.

### The credential

**Way in** (the operator, 2026-11-30): "pasted on the page, and stored only in Claude
Code's own folder".

- **One kind at a time.** An API key goes in `ANTHROPIC_API_KEY`; a long-lived token from
  `claude setup-token` goes in `CLAUDE_CODE_OAUTH_TOKEN`. Claude Code reads the key before
  the token, so a key and a token both present bill the API. `weaver-claude` therefore
  keeps one credential, of one named kind.
- **The page**, beside the Hugging Face page, for an admin alone: paste, check, save, clear.
  The server passes the value over the socket in one `credential set` ask and keeps it in
  no row, file, log line or audit field. It crosses the server's memory once, and the page
  says so.
- **Stored** by `weaver-claude` alone, in its state folder, its own file at 0600, written
  to a temporary file and renamed into place.
- **The page reads back** the kind, the date it was set and the last check's result. Never
  the value, and no prefix of it.

**The check** (the operator, 2026-11-30): "show the date it was set and warn at eleven
months, plus a button that spends one turn to check it".

- **An API key:** a token count of a one-word message, which is free. 200 reads
  `accepted`, 401 `refused`, 403 `refused` for permission. The page says "accepted", not
  "works": a key whose organization cannot pay passes this and fails on a real message.
- **A token:** the date it was set, a warning from eleven months on (it lasts a year), and
  a "Check by one turn" button that runs one minimal `claude -p` turn. Its label says it
  spends one turn of the subscription.
- The check runs inside `weaver-claude`. The server gets back `accepted`, `refused`,
  `not_set` or `unreachable`, never the value.

### The tests of a wire

- **The fixture.** WeaverAgent's `loop-runner/weaver_board.py`, carried byte for byte into
  `tests/fixtures/`, pinned by its sha256 in a constant:
  `9cf95f62b54a3d8ec4028b429653ffb63c750760962b61827874bbd36814b3c7`, the same on
  WeaverAgent's `main` and its loop act's branch on 2026-11-30. A test compares the file
  with the constant, and the Planner re-measures the figure against WeaverAgent's tree at
  each push word.
- **The fake harness end:** a standard-library Python script in `tests/fixtures/`, at the
  socket seam, answering the eight asks with canned frames. Pinned the same way. It never
  reaches an agent.
- **The runner** copies the named draft and the two fixtures into a fresh scratch folder,
  runs `python3 -I` on the draft's test under a wall-clock bound, an output bound and a
  fixed environment, and answers with the exit status and the output's tail. It refuses to
  start on a Python whose major.minor differs from the one the appliance profile names, so
  a result on the console stands for the appliance.

### The socket's asks

One request line of JSON and one answer. Every bound is a constant with a
`timeouts_tests` entry.

| Ask | Carries | Answer | Bounds |
|---|---|---|---|
| `send` | the message, and the parts selected as context | a run identity at once | message 64 KiB, context 1 MiB, one run at a time (`busy`), 15 min |
| `run` | the run identity | state (running, done, failed, cut) and the files written, with sizes and sha256 | 2 s |
| `read` | a path inside the drafts folder | the file's bytes | 1 MiB; outside the folder, a link or a non-regular file refused |
| `test` | a draft's name | the runner's exit, output tail, time | 120 s, 256 KiB output |
| `missing` | none | the last run's missing-primitives report, read against its fixed shape | 256 KiB |
| `credential set` / `check` / `clear` / `status` | the kind and the value (set only) | as above | value 8 KiB, check 30 s |
| `stop` | the run identity | the run's Claude Code ended | 10 s, then killed |

Paths are opened without following a link, regular files only, resolved inside the folder.

### The posture with sign-in off

1. **The switch.** `claude_code` in the server's config is off by default. While it is
   off, the pages answer 404 and the server never dials the sockets.
2. **The admin grant**, re-checked in the identity transaction at each ask.
3. **Every ask is audited** through the audit's one writer, with the person, the ask, its
   sizes and the message text itself, bounded at 64 KiB, since the operator asked that what
   is sent be logged. A turn's text enters no record; the Spec states the difference and
   why. The credential's value is never in it.
4. **The socket admits the server alone**, by the peer's uid on every connection.
5. **Bounded spend:** one run at a time, 15 minutes, and the switch.

**What this does not stop.** With sign-in off, whoever reaches the console's port is the
standing person, and so the admin. The runbook says to turn the switch on only on a
console whose port the operator controls until sign-in is on. Sign-in is the real fix, and
it is not this act's.

## Already ruled out

- The server starting either service, or running Claude Code or a test itself.
- Claude Code with a shell tool, web tools or any network but the API's addresses.
- A proxy in this act.
- The credential in the store, a config file of the server's, a log line or an audit field.
- The Loop page, Apply and the fifth message: not in this act.

## Read first

- The Executor's plan of 2026-11-29 and the operator's answers of 2026-11-30.
- Spec 2.13 (the admin writes' order), 2.15, 8, and section 9.
- `tests/no_privilege.rs`, `src/timeouts_tests.rs`, `src/store/audit.rs`.
- `link::sudo_invoker_tests` for the fake-program pattern on a child's `PATH`.
- Claude Code's authentication and environment-variable pages, and the API's token-counting
  page, read on the day.

## Shape

| # | Child | Tests that go red without it |
|---|---|---|
| 0 | This brief, and the Spec: a section beside 2.15 for Claude Code on the console, an 8.x for the two units, section 9 rows | none |
| 1 | `weaver-claude`: the socket, the asks, the credential's store and its check, the child's environment built from nothing, a fake `claude` only | asks and bounds; a path outside the folder refused; a peer of another uid refused; key and token never both set; the value in no answer; the check's outcomes against a fake API at a local address; the eleven-month warning |
| 2 | `weaver-wire-test` and the two fixtures pinned by sha256 | a planted draft that passes, one that fails, one that loops (cut at the bound), one that dials out (refused); the digest pins; a wrong Python refused |
| 3 | The server's client half, the switch, the admin gate, the audit, and one migration (an `ask` target kind and a small table of runs) | switch off answers 404 and dials nothing; no grant refused with one record; each ask one first record and its outcome; the message bounded in the record |
| 4 | The pages: the credential page and a plain panel (send, the run's files, read one, run its test, the missing report), in the design system's grammar | the flow end to end against the fake services; the "Check by one turn" label |
| 5 | The two unit templates under `install/units/`, every directive above, and a test reading them for each required directive | a dropped directive fails |

No test reaches a real `claude`, the API or a network: a fake `claude` is generated at test
time and is the only one on the child's `PATH`, guarded before spawn. Each child is a draft,
pushed on the Planner's word.

## Scope boundary

The two binaries, the server's client half, one migration, two pages and two unit
templates. No change to the link, the connectors, the setup walk or any existing write. No
address, host, account, group or path of a real machine enters the repository: every such
value is an install parameter.
