# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this repository is

**Weaver-Web is a new repository: the frontend for the entire WeaverTools suite.** WeaverTools
(the agent framework, a separate repository) stays on the backend: state management, the
trace-content classifier, rerankers, and the agent's organs. Everything a human sees of the
suite is built here.

The tree you are in was pulled out of the WeaverTools monorepo as a starting point (subtree
split #689, destination commit `f2f01d8`) and pushed here as a single fresh root commit
without `deploy/`. **It is a seed, not an authority.** The split's 55 commits carry the
reasoning behind each election. They are kept locally on the `seed-history` branch, which is
**never pushed**, and in WeaverTools' own history. This repository owns its own charter,
stack and editorial rules. Nothing in WeaverAgent's process documents binds it. Its seats
and its pull request path are the suite's, by the citation under "How we work". The suite
`CLAUDE.md` one directory up, at `WeaverTools_Project/`, loads in every session opened here
and describes the suite. The founding
documents are `docs/project/HANDOFF-2026-09-30-weaver-web-session.md` and, beside it, the
second handoff `docs/project/HANDOFF-2026-09-30-the-workspace-turns-to-weaver-web.md`. The
connectors' brief is `docs/project/brief-2026-10-01-the-link-the-registry-and-the-two-connectors.md`.
Issue #6, the role-based identity epic, records the operator's rulings of 2026-10-02 on
privilege and identity and the ordered work after them (admin-con act 6, IAM act 7); the
brief that wrote them into the Spec is `docs/project/brief-2026-10-02-act-4-the-role-shape.md`.
Read them before structural work.

### The big picture (operator's whiteboard, 2026-09-30)

```text
                 WeaverTools (the agent)
                  /                 \
               gate                admin <-> diagnostic
                 |                   |           |
            (gate-con)          (admin-con)      v
                 \                  /      weaver-analysis
                  v                v           |
                     Weaver-Web  <-------------+
```

Weaver-Web has three inputs and no others:

- **gate (the data plane)** carries the work entering an agent and the answers leaving it.
  Contract: `weaver-gate-world-contract`. Reached only through **gate-con**.
- **admin (the management plane)** carries the lifecycle verbs (`show`, `validate`, `load`,
  `unload`, `stop`, `save-point`, `restore` and `force-unload`, each offered on the agent's
  page where the person's grants and the connection's ceiling carry it) and the agent's
  trace. Contract: `weaver-admin-operator-contract`. Reached only through **admin-con**,
  which asks the weaver-admin service on the box's local socket for the grants, the verbs, the
  trace and the admin log (Spec 7.2). From the contract's version 11 the trace is the
  service's feed, which this server keeps (Spec 7.11); below it, the relay's.
- **weaver-analysis** reads the diagnostic record and sends finished records here: a
  per-position series (turn, ordinal, token, entropy, surprisal) and a per-generation summary.
  Contract: `weaver-analysis-web-contract`. They land in this repository's own Postgres store.

**The connectors are WeaverAgent's programs** (operator's ruling of 2026-12-29), written here
first and installed with the agent.
gate-con and admin-con are two binaries that stand on the agent's box and are the one party
that reaches it: gate-con dials the gate socket, admin-con dials the weaver-admin service's
socket. gate-con is the operator's name for what the whiteboard called web-con. Both are
**clients** of this server's listener over a mutually authenticated link, and the server
keeps a register of agents with two credentials per agent. The design is Spec section 8 and
the brief named above. The three contracts live in WeaverAgent
under `docs/crates/contracts/`, not here, and are the pages the connectors build against.

The first concrete consumer is the **HeroBench view**, where a researcher watches and
interviews an agent on a long-horizon benchmark. The suggested order is to render the landed
deposits first (a trace plus its state store, as a replay), then build live views.

## Hard boundaries

- **The server never reaches the agent.** Only gate-con and admin-con do, on the agent's
  box, and only through the two door contracts. The server opens no agent socket and runs no
  agent binary, even during development. A connector's tests use a fake at the socket, never
  an agent; the server's tests use fake connectors holding minted credentials.
- **No credential, box path, or security posture enters the repository.** Credentials are
  minted on the server at registration and dropped into a client's config and key files by an
  install script, or signed for a key the box made (Spec 8.2); the server keeps fingerprints and
  never keys. The connectors authenticate; the gate and admin authorize. A product constant that
  a merged profile or format in the suite repository states is not a box path (operator's ruling
  of 2026-11-17): the appliance profile's two fixed mount points, which `weaver-survey/1` names,
  may stand in the code and its fixtures. The operator's ruling of 2026-12-22 makes
  `/var/lib/weaver/trace`, `/var/lib/weaver/state` and `/var/lib/weaver/models` Weaver Web's
  product defaults (Spec 8.5), which stand in the code, the install's units and the docs alike.
  A real machine's paths, names and readings stay out.
- **No privileged invocation in this repository** (operator's rulings of 2026-11-26, revising
  the ruling of 2026-10-03 that admin-con's own invoker be the one; #14, Spec 7.2). Nothing
  tracked runs a privilege-escalating program, calls the setuid family, sets a child's user or
  group, or sets a setuid or setgid mode bit, with no exception (`tests/no_privilege.rs`).
  admin-con asks the weaver-admin service on the box's local socket
  (`link::service_invoker`); the service reads the grant itself at every verb and runs the
  fixed lines. The server sends an abstract verb and a principal, never a command; admin-con
  sends the service the verb, under the configured agent's name, and the principal for its
  record. admin-con builds no command and runs no program, and nothing that crossed the link
  reaches a command. A root process parsing arguments that arrived over a network is still
  where a CVE comes from, which is why nothing from the link enters one. The person crosses to
  the box only as the principal the service records. The connectors run as dedicated service
  users, one per agent and plane, never the operator's uid. Every verb passes three gates:
  this server's IAM, the ceiling admin-con takes from the service's `grants` answer and
  declares in its hello, and the service's own read of the grant at the verb (Spec 2.13, 7.2
  and 8). A turn needs a grant too and then passes the gate's own admission. The register
  verbs act on the server and take their own path (Spec 2.13). No group name, socket path,
  mode, uid or sudoers text enters this repository; cite WeaverAgent's documents instead.
- **Do not edit WeaverAgent.** When a door contract lacks something, file an issue on
  `toddwbucy/WeaverAgent`, one issue per interface question, until the operator rules
  otherwise. Say what was measured, what is asked, and which document would have to move. The
  suite's Planner answers there.
- Do not link the agent's interior crates (`weaver-coordinator`, `weaver-spu`, `weaver-admin`,
  `weaver-gate`, `weaver-state`).
- **The remote is `git@github.com:toddwbucy/WeaverWeb.git`.** A different repository,
  `toddwbucy/Weaver-Web` (with a hyphen), is the archived v1 from August 2026. It shares no
  commits with this tree. Never push to it.

## How we work

The seats and the pull request path are the suite's, stated once in
`process/WeaverTools-Suite-Workflow.md` of the suite repository (`toddwbucy/WeaverTools`).
This file cites that document, and it binds this repository from 2026-11-10. Read it
before any act. In the workshop layout the suite repository is a sibling checkout:

@../WeaverTools/process/WeaverTools-Suite-Workflow.md

In short: the Planner sits above the repositories and sends the briefs, an Executor
works here on a branch and pushes only on the Planner's word, and the operator (Todd)
takes every pull request to `main` out of draft and merges everything. An act is a stack,
`act/<name>`, built from sub-acts opened as drafts against it. **A session opened in this
repository is an Executor** unless the operator says otherwise.

What is this repository's own:

- **The brief** lands under `docs/project/` as `brief-YYYY-MM-DD-<name>.md`, the stack's
  first commit. Sub-act branches are `act/<name>-<n>-<topic>`.
- **The gates before a draft**, each run with `--locked` and reported with its exit
  status: `cargo fmt --all -- --check`, `cargo build`, `cargo clippy --all-targets -- -D
  warnings` with and without `--no-default-features`, and
  `cargo test -- --test-threads=8` **with `DATABASE_URL` and `PGUSER` set** (see
  Commands). A report of the tests says how many passed and that nothing was skipped,
  since a run without the variable passes without testing anything. Each worktree builds
  into a target directory of its own, and the report names it.
- **`Implements:`** names sections of `docs/weaver-web-Spec.md`.
- **A tightened check says what stored rows it meets.** A rule that refuses more than
  before (a reserved name, a narrower end, a shorter bound) states what it does to rows
  saved under the older rule. Stored data is read by the rule it was saved under, and a
  test reads old data: it loads, it can be discarded or removed, and what the new rule
  refuses is left out of any new write with its sentence. #384 took five review rounds,
  most of them on stored proposals and drawn cards read by rules written after them.
- **When a change moves who owns a fact, list every reader of it before writing code.**
  When a fact moves from one record to another (in #384 a step's ends moved from its card
  to its wires), every site that reads, checks, hashes, renders or sends that fact is
  listed first: file and line, how it behaves under the new owner, and ok or fix. The
  list goes in the pull request body. A review that finds one site of the class finds the
  rest in the same round.
- **The hard boundaries above bind every brief, report and pull request body** as they
  bind the tree: no credential, box path or security posture in any of them.
- **After an act**, the Executor drops the merged sub-acts' worktrees and target
  directories and keeps `main`'s.

## Commands

The toolchain is pinned to `nightly-2026-02-13` with rustfmt and clippy (the WeaverTools pin,
carried over). The edition is 2024.

**One package here, and two of WeaverAgent's at one exact commit** (Spec section 8): `weaver-link`,
the language both ends of the link speak, and `weaver-connectors`, gate-con and admin-con. Their
sources, guards and own tests stand in WeaverAgent, under `crates/`, and a change to them is made
there. The modules keep their paths (`link::frames`), and the server names `weaver-link`'s by the
same. The server does not use `weaver-connectors`; its tests alone take it, as a
dev-dependency. **To take a newer commit**, write it in the three lines of `Cargo.toml` that name
it, run `cargo update -p weaver-link -p weaver-connectors`, and see that `Cargo.lock` changes in
the two packages' entries alone. The first build after it needs the network, or a
`cargo fetch --locked` done before.

```sh
cargo build --locked                     # the `passkeys` feature is on by default
cargo test --locked                      # DB-backed tests pass by skipping without DATABASE_URL
cargo clippy --all-targets --locked
cargo fmt
cargo run -- --config <config.toml>                                 # serve
cargo run -- --config <config.toml> authority init                  # once, before any agent; needs the store; refuses to overwrite
cargo run -- --config <config.toml> register <box> <name> --out <dir>   # two client configs, written to <dir>
cargo run -- --config <config.toml> revoke <ag-id|box/name> <gate|admin>
cargo run -- --config <config.toml> rotate <ag-id|box/name> --out <dir>
cargo run -- --config <config.toml> agents                          # the register, presence derived
cargo run -- --config <config.toml> person bootstrap <name>         # a person, their admin grant and a token, printed once
cargo run -- --config <config.toml> person token <pe-id|name>       # a token for a person holding no passkey, printed once
cargo run -- --config <config.toml> person reset <pe-id|name>       # clear a person's passkeys, end their sessions and print a token
cargo run -- --config <config.toml> person sign-in-token <pe-id|name>  # printed once
cargo run -- --config <config.toml> person end-sessions <pe-id|name>   # end every open session of a person
cargo run -- --config <config.toml> grant add <person> <role> [--agent <ag-id|box/name>]
cargo run -- --config <config.toml> grant remove <person> <role> [--agent <ag-id|box/name>]
cargo run -- --config <config.toml> role set <observer|operator> [<verb>...]
```

- **DB-backed unit tests** (those that take their store from `store::read::tests::store` or
  `fresh_store`, or read `DATABASE_URL` themselves)
  connect to the database in `DATABASE_URL` and run the migrations. The link's tests run one at
  a time, since a listener's start resets every row's link state, which is the claim. Without that variable they print
  `skipped:` and **pass without testing anything**. To really exercise them, set
  `PGUSER=<role> DATABASE_URL=postgres:///<db>?host=/run/postgresql`. **`PGUSER` is
  required where the URL names no user**: the locked `sqlx-postgres` builds `whoami`
  without its `std` feature, so the default user is the literal `anonymous` and not the
  login name, and a server that authenticates local connections by peer refuses every
  connect (measured 2026-11-10: 357 lib tests failed on that one cause). A URL that names
  the user as a query member does the same (`postgres:///<db>?host=...&user=<role>`); the
  userinfo form `postgres://<role>@/<db>` is refused with "empty host" (both measured
  2026-11-10). The server's own `database` setting needs `&user=` or `PGUSER` in its
  environment for the same reason. Run them at `--test-threads=8`. At the default, one
  thread per core, a many-core machine runs enough fresh stores at once that tests fail
  with `PoolTimedOut` ("pool timed out while waiting for an open connection"), and a test
  whose drop also times out leaves its database for the sweep (measured 2026-11-17: 36 of
  79 in five modules failed at the default, none at eight). A `fresh_store` database is
  named `wwt_<Unix seconds>_<16 hex>` and commented with its test and the latest
  migration it ran. A run's first `fresh_store` drops every database of that shape older
  than six hours that no connection holds (#139), so a stopped suite's leftovers go with a
  later run. The older shape `wwt_<16 hex>` is never swept, and a database kept on purpose
  is renamed out of the shape.
- **The analysis program** (Spec 7.14, `src/analysis.rs`): `install/weaver-analysis.sh <folder>`
  builds `weaver-analysis` from the one commit of WeaverAnalysis that the script pins. Its own tests
  read the program's path from `WEAVER_ANALYSIS` and print `skipped:` without it, so a whole gate
  sets it. A run's trace reaches it as a named pipe, up to the catch's last committed byte.
- **The Analysis tab** (Spec 6.7, `src/surfaces/analysis.rs` over `src/conversations.rs`): `GET
  /workbench/analysis/{agent}`, for whoever holds a grant on the agent, its past turns as the
  program tells them. `src/conversations.rs` alone knows that a conversation is a run. `POST
  /workbench/analysis/{agent}/mark` keeps a person's marks (`analysis_press.rs` does one press,
  `analysis_marks.rs` draws them), each line by the program, in the file of `src/marks.rs`.
  `analysis_plan.rs` says whether a turn marked Replay can be replayed, and nothing starts one.
- **Single test:** `cargo test --lib store::read::tests::<name>`. Add `-- --nocapture` to see
  skip notices.
- **Compile-fail pins** are doctests in `src/store/key.rs` and `src/store/experiment.rs`. Run
  them with `cargo test --doc`.
- **Startup acceptance** (`tests/startup.rs`) is `#[ignore]`d. It spawns the real binary and
  needs `curl` plus a **never-migrated** disposable database:
  `DATABASE_URL=... cargo test --test startup -- --ignored`.
- **Passkeys and OpenSSL**: the `passkeys` feature (default on) carries `webauthn-rs` 0.5 and
  its OpenSSL, and the `weaver-web` binary requires it. **The connectors' package does not know it**: its
  dependency graph holds no `openssl-sys` (WeaverAgent's
  `crates/weaver-connectors/tests/connectors_link.rs` checks both that and `ldd` on the test
  build's binaries). Clippy runs both ways (`--no-default-features` too). The passkey tests use
  `webauthn-authenticator-rs`'s soft passkey, a dev-dependency. `GET /enroll` is the page where a
  person pastes their enrollment token to register their first passkey (`surfaces::enroll`,
  `src/passkeys.rs` for the ceremony table: 64 in flight, five minutes, used once); it opens no
  session. `GET /sign-in` is the sign-in page; Record links to it without a session.
  `GET /passkeys` (`surfaces::keys`) is a signed-in person's own passkeys: adding one is a
  fresh assertion whose verified answer is a one-time grant (in the ceremony table, bound to
  the session and person), spent by the registration that starts with it; removing one is
  never of the last, counted under the identity exclusion. The
  library's `danger-credential-internals` feature is on for typed read access to a stored
  passkey's counter. The surfaces answer `Content-Security-Policy: script-src 'self'`, so no inline script
  and no `hx-on`.
- **Run the server:** `cargo run -- --config <config.toml>`, where the config sets `listen`
  and `database`, with `link_listen` (`127.0.0.1:8081`), `authority_dir`
  (`/var/lib/weaver/state/authority`), `silence_bound_secs` (60), `link_address` and
  `server_name` (`weaver-web`) optional (see
  `ServerConfig` in `src/config.rs`). The server refuses to start without an authority at
  `authority_dir`; `authority init` makes one.
  Optional `tls_certificate` and `tls_key` (PEM paths) make the browser's listener serve TLS
  only, no plain listener beside it; optional `origin` is the listener's serialized origin
  (`https`, or `http` on `localhost`), and the certificate must be valid for its host;
  optional `rp_id` is the relying party's domain, configured with `origin` or not at all, the
  origin's host or a domain it is under; `session_idle_secs` (3600) and
  `session_absolute_secs` (43200) are a session's limits, the idle one never under 300, since
  the last use is written at most once a minute, and the absolute never over 604800 (seven
  days). `operations_log` is required, with no default: the file the server appends one JSON
  line per failure to (`src/alerting.rs`; the install sets it under `/var/log`, and no path
  enters the repository); the server refuses to start where it cannot be opened for appending.
  `trace_store` (`/var/lib/weaver/trace`) is the directory the trace's catch writes its lines
  to, a folder per agent (Spec 7.11, `src/link/catch.rs`), and `model_cache`
  (`/var/lib/weaver/models`) the models pulled from Hugging Face (Spec 2.15); unset means the
  default, with no off, and the start refuses either where it is not an absolute directory
  the server can write (`ServerConfig::storage`). Nothing reads, counts or asks about a backup
  (Spec 8.5). `trace_catch_agent_bytes` (64 MiB) and `trace_catch_total_bytes` (1 GiB) are the
  catch's bounds in memory. The server opens the catch before a door of the link accepts
  (`Listener::start_catching`). The install makes the authority with
  `weaver-web-authority-init.service`, a oneshot started once by hand before the server's
  first start; the server never mints at its own start (Spec 8, 8.1). The daily dump
  (`weaver-web-dump.service` and `.timer`) needs a Postgres role named as the server's
  account, a `local` peer line for it, and the same database in the stage's
  `[server] database` and the config's `database`; nothing compares the two (Spec 8.1).
  The start refusals are
  `src/listen.rs`'s, design section 3. Keep configs, certificates, keys,
  authorities and client configs out of the repository. Logging uses `RUST_LOG`,
  which defaults to `weaver_web=info,sqlx=warn`.
- **gate-con** reads the file `register` wrote (`server`, `server_name`, `agent`, `agent_id`,
  `plane`, `server_certificate`, `certificate`) plus two required box facts with no default,
  `key_file` (its key, absolute) and `gate_socket` (the agent's gate socket), and optional
  `local_address` and `turns_in_flight` (4). `--config` has no default either. It refuses to
  start on a config or key that fails the connector's trust rule (`client::read_trusted`: one
  another party could write, swap or, for the key, read), or on a config minted for the admin
  plane. Its tests (`link::client_tests`) run it in-process against a fake gate and the real
  listener; no test reaches an agent.
- **admin-con** reads the file `register` wrote plus `key_file` and one box fact with no
  default, `admin_socket` (the weaver-admin service's socket, absolute; absent with no agent
  laid, when the ceiling is empty, nothing is asked and no admin log is read), and optional
  `models_dir` (where a model transfer lays files), `local_address`, `backfill_bytes` (1 MiB,
  at most 256 MiB, the tail relayed after a server restart and what an opening holds to replay
  without reading again), `verb_bound_secs` (960, set above the box's load bound),
  `check_bound_secs` (7200, the model's check) and `stop_grace_secs` (1080, the load bound,
  the unload bound and a margin). A config naming the retired `trace_socket`, `weaver_admin`
  or `admin_log` is refused. Same trust rule as gate-con's. It reads `admin.log` through the
  service (`link::admin_log`). It reads the trace through the service too: at the contract's
  version 11 as the feed (`link::feed`, `link::feed_door`), and below it through the relay
  (`link::relay`: one request line, the header's identity, the whole-record digest). On the
  relay it reports the trace door in its hello and in `door` frames, takes every opening as an
  admission of the trace (boundary at the first position at or past the header's `length`, or
  at the relay's first heartbeat under a header naming none, an earlier heartbeat or the
  read's deadline ending it sooner; then replay, `show`, `caught_up`; only while no invocation
  is in flight), drains to a heartbeat before a verb, and relays with replay and marked
  discontinuities. It asks verbs through `link::service_invoker` (over `link::admin_service`),
  one control connection per ask, the hello's ceiling from the service's `grants`; after a
  verb's connection drops, but for a `show`, it asks the service `run` for what came of it,
  holding admin-con's one invocation slot, across reconnections, until the run is settled or
  can no longer be read. **A conduit** (Spec 2.14,
  ruling 3, of 2026-10-14): an orderly stop waits for that slot within the grace and invokes
  nothing, `unload` granted or not, and admin-con parses no refusal class of admin's. **The
  trace header's `length`** (`toddwbucy/WeaverAgent#174`, read as optional so one admin-con
  serves an older relay too) is the measure of an opening's boundary, from which the
  backfill's start is taken (the first record boundary within `backfill_bytes` of it); the
  drain before a verb stays on the heartbeat, since the contract places a reader's own act by
  the trace's events and never by the length. A writer that never idles gives the relay no
  heartbeat, so under a header naming no length an opening takes its boundary when its read's
  deadline passes, 25 s after its start (the 30 s opening bound less the 5 s reserved for
  verifying the server's position), and a
  drain invokes at 10 s (`BOUNDARY_BOUND`, `VERIFY_RESERVE`, `DRAIN_BOUND`;
  `toddwbucy/WeaverAgent#88`). Its tests run it against the real listener, a fake relay
  (`link::fake_relay`) serving a temporary trace file and a fake service (`link::fake_service`)
  (`link::admin_con_tests`, `link::service_invoker_tests`, `link::feed_tests`); no test reaches
  an agent or a real service.
- **Register verbs** answer one JSON object on stdout with the exit status agreeing, the shape
  `weaver-admin` uses. `revoke` closes a live connection in a running server through the
  store's notification channel; nothing else links the verb's process to the server's.
  **Each is audited as the host's** through `src/store/audit.rs`, the audit's one writer
  (migration `0014`, append-only by trigger): a first record before it acts, an outcome
  naming it after, and no act where the first cannot be written; `authority init` needs the
  store for this. The answer names its first record under `audit`.
- **The host's identity commands** (`src/host.rs`, over `src/store/identity.rs` and
  migration `0015`): `person bootstrap`, `person token`, `person reset`, `person sign-in-token`,
  `person end-sessions`, `grant add`, `grant remove` and `role set`, each audited as the host's
  like the register verbs (an `--author` of a person's whole `pe-` shape refused before any
  record, at every host command) and each writing under the identity exclusion, one advisory key
  (`IDENTITY_LOCK_KEY`). A token is
  printed once and stored as its digest; its lifetime is the config's
  `enrollment_token_hours` (24, at most 168) or `--hours`, and a sign-in token's is
  `--minutes` (10, at most 60). A person is named by `pe-` or by
  name, matched in its canonical form (Unicode's compatibility caseless match). The
  last-admin rule binds the host. `store::identity_tests` and `host_tests` each run on a
  database of their own (`fresh_store`, named `wwt_...`, dropped at the end), since the
  last-admin rule is store-wide.
- **The admin's page** (`GET /admin/persons`, `src/surfaces/admin.rs` over
  `src/store/admin.rs`; act 11, PR 5a) stands beside the host's commands, which remain: for a
  session whose person holds a live admin grant, every person and five writes, `enroll`,
  `token`, `disable`, `enable` and `rename`, each a form's post audited with the admin as
  principal by `session`, each in one identity transaction that first re-checks the session
  and the admin grant. An admin never writes their own row; a disable revokes the person's
  outstanding token (migration `0018`, ending `revoked`) and never leaves no enabled admin; a
  token is shown once under `no-store`. **Every admin write takes one order** (Spec 2.13):
  parse identities to their shape (`identity::is_person_id` and its three siblings), then the
  admin gate with its one refusal record before any reference is looked up (no oracle for a
  non-admin), then resolve every reference by the store (unknown: 404, no record), then the
  audited write. The audit checks every target by its kind (`0018`).
- **The admin's grants page** (`GET /admin/grants`, `src/surfaces/grants.rs` over
  `src/store/grants.rs`; act 11, PR 5b) beside it: every live grant, every role and the
  register's agents, with the shared-conversation note where more than one person holds
  `turn` on an agent, and three writes, `grant add`, `grant remove` and `role set`, of the same
  shape. No admin grants or revokes their own grant or edits a role they hold, refused before
  any record and again under the exclusion; a lone admin uses the host's `grant` and `role`
  commands, which remain.
- **The admin's agents page** (`GET /admin/agents`, `src/surfaces/agents.rs`; act 11, PR 5c):
  the register's rows (names, credential states, presence; not the door, load state or trace),
  and `register` and `rotate` through the server in the same four steps, under the authority
  lock, the identity exclusion held shared inside the register's transaction, which re-checks
  every fact step three resolved (a rotation's row still live) before it mints. The two client
  configs a write mints wait in the server's memory alone (`agents::Handover`: 32-byte
  handles, taken once, five minutes, the minting session only, `no-store`, at most 64 held or
  reserved, a write reserving its two at step three), never
  in the store, a file, a log line or the audit; a restart drops them and the admin rotates.
  The server mints under the authority it loaded, so restart it after `authority rotate`.
  `revoke` (one plane) and `retire` (every live plane in one write) take the same steps, re-read
  the row inside their transaction and close the live connection in the act; a retired row is
  never live again, and the grants page marks a grant on one. The register verbs are host
  commands and web writes alike; `authority init`/`rotate` stay host commands. The nav names it
  Register. `admin_tests`,
  `grants_tests` and `agents_tests` run each test on a `fresh_store` (`agents_tests` with its
  own listener and an authority in a temporary directory).

- **Reading an agent** (`src/surfaces/reading.rs` over `src/store/access.rs`; act 11, PR 6a),
  for every signed-in person (Agents in the nav): `GET /agents` lists the agents the person
  holds a live grant on and no other, and to an admin every agent and open setup;
  `GET /agents/{ag}` shows the register row and the
  person's roles; `GET /agents/{ag}/trace` is the live view, an SSE stream of the listener's
  window (`Listener::windows`), not a record. An agent without a grant answers exactly as an
  unknown one (404); the identity is parsed first (400). The grant check runs at every read
  under the identity exclusion held shared for the check alone; reads are not audited. The
  live view re-checks its session (`gate::session`, as every use) and the grant every
  `reading::RECHECK` (15 s; `reading_tests` set it short through the rig's seams) and closes
  with its reason at the first failure. `POST /agents/{ag}/verb` (PR 6b2) asks a lifecycle verb
  through `Listener::ask_as_person`, offered on the page as plain forms, admitted first
  (`Listener::admit_ask`: 64 outstanding, 4 per person, never waited for; shed 503 with no
  record, before the agent is resolved): the slot reserved
  before the shared hold, the session, the per-agent grants and the ceiling checked under it
  with each refusal one record (no grant 404 as unknown, no verb 403, ceiling 403, not
  connected 503), the first record and the enqueue before its commit, all in a task a
  dropped request cannot cut; at most `PERSON_SLOTS` (16, admin-con's `VERB_QUEUE`) slots per connection (busy, 503,
  past them) and `HELD_ASKS` (3) holds at once; one deadline, the silence bound, from the
  place to the commit (a stall answers 503); 202 past the silence bound. `POST
  /agents/{ag}/turn` (PR 6c) places a turn through the same held ask on the gate plane (the
  grant must carry `turn`, no ceiling), its text in the frame and in no record, log line or
  error; its forms stand on Talk and the data cycle, which say when more than one enabled
  person holds `turn`.

- **Alerts and the operator's decisions** (`src/alerting.rs`, `src/store/alerts.rs`,
  `src/surfaces/alerts.rs`, migration `0019`; act 12, PR 1; Spec 2.14): the listener raises
  an alert for a failed or unknown outcome at either door (not the server's own `show` in
  flight at a teardown), a person's ask refused for a system reason once its authorization
  stood (never before the grant check, an authorization refusal or a shed request), and lost contact (any teardown
  but revocation, rotation, retirement, the halt or a replaced row), through a bounded queue
  (256, `try_send`, drops counted and logged at error) to a worker that upserts the alert (one
  open per agent, kind and subject) and appends the operations log's line. Every grant holder
  sees an agent's alerts on its page, `GET /agents` counts them, and the reading pages' nav
  shows the person's total; `POST /agents/{ag}/alerts/{al}/ack` takes the version read, by an
  `operator` holder alone, in the admin writes' order, stale 409. An `unload` refusing
  `save_point_not_taken` with the run at rest raises the prompt, a `<dialog open>` on the
  agent page and the verb page; `POST /agents/{ag}/alerts/{al}/choose` runs "save point, then
  unload" (the `unload` only on exit 0 `save_point_taken` with its report's digest) or
  `force-unload` as the person's own asks, and never acknowledges. **The connectors'
  entries** (act 12, PR 2; `link::entries` in `weaver-connectors`, migration `0020`): each line of
  `admin.log` (with `own`, the service's `through_service`)
  and each connector's own failure is an `entry` frame (run drawn at start, sequence),
  sent by the connection's pump (`Connection::carry`, 16 unacknowledged at most), kept
  until `entry_ack` (1024 entries, 1 MiB, oldest dropped and counted), taken once by the
  run's mark (`entry_run`) and acknowledged only once its row is in `entry_inbox`, which a
  drainer in `src/alerting.rs` claims row by row (`FOR UPDATE SKIP LOCKED`), applies and
  deletes, the drainer and the alerts' worker stopping with their listener; every entry is a line of the operations log, and an alert
  only for a line not own (the doors' allow-lists: the S9 prompt from the box too) or a
  connector's failure; a trace `load` event carrying `reset` raises `data_lost` once per
  prior run. `entries_tests` run against the real listener and fake connectors. A plane the server cannot
  reach (live credential, not connected) is a banner on every signed-in page for the agent's
  grant holders ("agent unavailable, admin-con down", "turns unavailable, gate-con down"),
  state from the register (`Store::unavailable_for`, `surfaces::Chrome`, which also carries
  the nav's open-alert count), re-fetched every 15 s through htmx (`GET /availability`, and the
  agent page's connectors with their in-memory "last heard", `GET /agents/{ag}/availability`);
  a re-fetch reads the session without refreshing its last use
  (`gate::session_in_background`). `alerts_tests` run each
  test on a `fresh_store` with a real listener and an operations log in a temporary directory.

## The tree

**The store and the read path.** This is where weaver-analysis's arrow lands.
- `src/store/` is Postgres through `sqlx` runtime queries, not compile-time macros.
  `Store::connect` applies `migrations/` at startup. sqlx checksums every applied migration, so
  editing a migration that has already run makes the server refuse to start on that database.
  `read.rs` and `plan.rs` hold the six reads. `key.rs` holds typed identities (`RunId`,
  `TurnId`, `PositionKey`, `ArmId`, `PlanId`). `experiment.rs` holds staged and registered
  experiments; a registered one is immutable by type.
- `src/surfaces/` holds the browser surfaces: Record, enrollment, sign-in, one's own
  passkeys, reading an agent and its pages, a setup's Pair and Adapter pages, the Workbench, and the
  admin's
  pages. **The Workbench** (`GET /workbench`, `setup/workbench.rs` and `talk.rs`; Spec 6.6) is
  where an admin makes an agent from Pair to Load (`/workbench/make`), and where a person with
  a grant on an agent reads its talk and, where the grant carries `turn`, writes to it
  (`/workbench/talk/{agent}`). It is the one way to make an agent (2026-12-31): the older setup
  pages' addresses lead to it. The router's
  state is `Store` alone. A surface reads the store and never writes the recorded half, since
  runs and positions land only by ingest. A surface that needs a seam takes it as its own
  argument rather than widening the router state.
- `surfaces/gate.rs` is the session gate. A session is a person's (migration `0017`): it
  carries the person and the passkey it was opened with (none where a sign-in token opened it),
  under the `__Host-weaver_session`
  cookie (`Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`), its bearer stored only as a
  SHA-256 digest. Each use checks it closed, its person disabled, its passkey removed, open
  past `session_absolute_secs` or unused past `session_idle_secs`, closing the row where it
  ended, and refreshes its last use at most once a minute; `POST /sign-out` closes it. Every
  request but `GET` and `HEAD` must carry `Origin` equal to the configured `origin`, over the
  whole app (`gate::guard`). An authored row's author is the person's `pe-` identity, and
  `Store::author` renders it. A session is opened by sign-in (`GET /sign-in`,
  `surfaces::sign_in`): name-first, the library's verification, the counter rule
  (`passkeys::count`, a locked read, merge and write committed first), then `gate::open`; or,
  where `sign_in` names `token`, by a token the host issued; or as the standing session of
  `no_sign_in_as`, for development. Per `docs/project/design-2026-10-07-iam.md`
  section 6 and Spec 2.8.
- The rendering approach is server-rendered askama templates (dirs in `askama.toml`) with htmx
  vendored into the binary via `include_bytes!`. There is no node toolchain and no
  SPA, and the browser is a display engine. This is inherited. The handoff leaves the stack to
  this repository, so treat it as the current choice, not a ruling.

**The link's server half landed on 2026-10-01** under `src/link/`: the durable authority
and the register verbs (`authority.rs`, `verbs.rs`), the register of agents at the store
(`register.rs`, migration `0010`), the mutual-TLS listener with its admission, heartbeat,
startup reset, epoch and observation landing (`listener.rs`), and the frame vocabulary the
connectors build against (`frames.rs`). The seed's one dialed link, `wire.rs` and
`src/bin/weaver-web-connector.rs`, left with it. **gate-con landed on 2026-10-01** (act 3):
the program over `link::gate_con`, relaying through `adapters/gate.rs`, on the
shared client half `link::client` (dial, verify, hello, heartbeat, bounded reads and writes,
the reconnect policy of Spec 8). **admin-con landed on 2026-10-02** (act 6):
the program over `link::admin_con`: the replay and `caught_up`, and the verb
plane, one verb at a time with its answer placed at the invocation, behind an `Invoker`.
**The sudo invoker landed in act 9a** (#17): `link::sudo_invoker` and the process-wide
slot; act 12 made the orderly stop invoke nothing. On the operator's rulings of 2026-11-26
that invoker left for the client of the weaver-admin service (`link::service_invoker`), and
the slot stands. **The relay client replaced the file tailer in act 9b**
(#17): `link::relay`, the door and its openings. The listener holds each connection's
ceiling, asks `show` only where it is granted and at every opening of the door,
each `show` audited as the server's (its first record committed before the frame, the
outcome naming it at the answer; the server asks `show` only, PR 6b1); every frame on
either plane, verb or turn, now has its first record before it (6b2, 6c), and records
the ceiling and the load state's source on the row (migration `0011`), the tuple's own source
(`0012`, since a turn moves the state and not the tuple), and the run's constituents from
`show` and the trace door's state (`0013`); `0010` through `0013` are frozen. A `show`
answering `in_transition` claims no state: the row keeps its last state and tuple and
records the transition beside them (`in_transition_at`, migration `0021`, its constituents
in `constituents`), ended only by a `show` answering `state` or a live load or unload, a
turn's events keeping it. `traceview.rs` keeps the rings, the listener's live window; its seed
tailer and `lifecycle.rs` (which ran the verbs through sudo) left the tree.

`deploy/` was left out of the fresh root because it held box paths and a sudoers rule, both
of which the hard boundaries forbid.

## Inherited documents

- `docs/weaver-web-Spec.md` and `docs/weaver-web-PRD.md` were written inside WeaverTools
  (2026-09-04). They describe the store and the read path well, and since 2026-10-01 the
  Spec's sections 2.12, 7 and 8 carry the register of agents, the connectors and the link.
  The handoff's step 2 rewrites the charter for this repository and trims the Spec to the
  store, the read path and the link. Until then, use them as reference; where they conflict
  with the handoffs or the brief, the later document wins.
  `README.md` is the operator's documentation of the pages, for what a page does not say
  itself. The repository's standing positions are in `docs/project/positions-weaver-web.md`.
- `docs/design/` holds the frontend design: the 2026-09-30 canvas under `canvas/`, and since
  2026-11-06 the design system under `system/`, whose README is the brand book, `tokens.json`
  the two themes (Dark, the default, and Light, since 2026-12-04), `tokens.css` the same as
  custom properties, and `palettes.md` the palette and its measured contrast. The rulings are PRD
  section 3.0. Its two working copies are private artifacts named in `docs/design/README.md`.
- `docs/project/inventory-weaver-web-code.md` is a register of the code against the Spec.
  `docs/project/issues-carried-2026-09-26.md` holds five frontend issues carried whole from
  WeaverTools.
- Issue and PR numbers in inherited code and docs (`#499`, `#585`, `#689`, ...) are
  WeaverTools numbers.
- **Conformance headers.** Files written to the Spec open with `//! conforms: web-<assertion>`
  lines, naming the claims in the Spec's section 9 table that the file is enforced against. A
  perturbation instrument must be shown to fail when its guard is removed. Keep the headers
  and the table in sync when moving an enforced claim.
- Inherited house style: ASCII only; absolute dates; each election's reasoning stated where it
  is made; superseded text removed, since git is the archive; and commit subjects like
  `code: ...`, `docs: ...`, `process: ...`. This repository may keep or change these.
