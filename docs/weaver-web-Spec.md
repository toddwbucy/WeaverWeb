# weaver-web - Spec

**Status:** MERGED. In `main` and the source of truth. **Merged is not
ratified.** This text inherits no ratification from the Spec it replaces,
and takes whatever ratification the rewritten `weaver-web-PRD` is granted,
which is the operator's to say.

**A rewrite of this crate's Spec, not a new one.** Authored 2026-09-04 from
the thinkpad seat beside the rewritten `weaver-web-PRD` of the same date.
The prior text is replaced whole rather than amended, and git is its
archive.

**Date filed:** 2026-09-04
**Document ID:** `weaver-web-Spec`
**Parent:** `weaver-web-PRD`
**Editorial:** Per the Working Rules. ASCII, absolute dates.
**Landing PR:** #628

## 0. What this document is

The charter says what this crate is for. This document says what it is made
of, in the order a reader needs it: the store first, because every surface
reads from it, then the paths into and out of that store, then the seams,
then what holds each claim.

**Where this document elects something the charter left open, it says so.**
Where it leaves something open, section 10 names it rather than letting
silence settle it.

## 1. The crate

```text
src/
  store/        the store: schema, migrations, the reads of section 4, the
                identities, the audit and the alerts
  surfaces/     the browser surfaces of sections 6, 2.13 and 2.14, one module
                each
  link/         the link of section 8, both halves: the listener and the
                register verbs the server runs, and the client each
                connector runs, admin-con's client of the weaver-admin
                service among them. The link of this entry is a connection and
                not the seam kind the clause below names
  adapters/     gate.rs, gate-con's client of the gate (section 7.1)
  claude/       weaver-claude, Claude Code beside the console (sections 2.16
                and 8.4): its socket, its asks, the drafts folder, the one
                credential and the run; and weaver-wire-test's runner, a
                draft's test run with no network, with the two fixtures it
                carries; and the server's client half of both
  bin/          weaver-web, the server, gate-con and admin-con, the two
                connectors of section 8, and weaver-claude and
                weaver-wire-test (section 8.4)
  alerting.rs   the alerts' worker and the operations log of section 2.14
  config.rs     each process's configuration
  fault.rs      the one answer to a fault, shared by every surface
  host.rs       the host's identity commands of section 2.13
  listen.rs     the browser's listener of section 2.13
  passkeys.rs   the passkey ceremonies' server half of section 2.13
  traceview.rs  the live window of the trace
  *_tests.rs    the tests beside the modules they exercise
```

**The box-bound reaches are linked by the two connector binaries and never
by the server**, which is how the server's never reaching an agent is a
build fact rather than a sentence. The reaches live in `adapters/gate.rs`,
gate-con's client of the gate socket per section 7.1, and in
`link/relay.rs` and `link/service_invoker.rs`, admin-con's reader of the
trace relay and its client of the weaver-admin service for admin's verbs
per section 7.2. The two connectors are named as binaries under `bin/`
because the split between them is a split of posture and not of module:
admin-con runs as a service user the weaver-admin service admits on its
socket and the trace relay admits as its one reader, and gate-con as one
the gate admits, and a module tree cannot say which process carries which.
This crate holds no privileged invocation, per section 7.2. The ingest of
section 3.1 and the staged experiments' queue of section 5 are unbuilt and
hold no module. The authored writes of section 3.2 that are built are
section 2.13's identity writes, which are `store/`'s, and section 2.12's
register writes, which are `link/register.rs`'s.

**This crate links no crate of the agent** and reaches it exactly as an
outside consumer does: a socket dialed by path, a binary run by the
operator's verb, and a record read where the operator keeps it. **The party
that does each of those is one of the two connectors of section 8 and never
the server**, per the design session of 2026-09-30 and the operator's ruling
of 2026-10-01: the connectors are this crate's, they stand on the agent's
box, they reach the server, and the server reaches nothing past them. That
property is load-bearing and is not spent by the seam of section 7.3, which is a stream
this crate reads rather than a crate it links.

**The line is the agent's process boundary and not the cargo workspace**, as
of 2026-09-07. `axiom-floor-is-vocabulary-behavior-is-socket` forbids "a
behavior reached by path dependency across a process line, not a crate
calling a crate inside one binary", and it names the library boundary as a
seam in its own right, tagged `link` rather than `socket` so the difference
is stated. Two such seams already stand in the base set, the harness to
`weaver-trace` and the harness to `weaver-diagnostic`, each under its own
contract, and `weaver-trace` is the standing proof that a crate outside the
floor may be linked.

**So what this crate may not link is the agent's interior**, whose crates
run behind a process line this one never crosses: `weaver-harness`,
`weaver-spu`, `weaver-admin`, `weaver-gate`, `weaver-state`. Linking any of
them would make this crate a compile-time dependent of the interior, which
is the reading `weaver-analysis-Spec` section 6 gives the same axiom for
itself.

**A crate that also runs outside the agent is not the interior.**
`weaver-analysis` parses a finished record as an operator principal on the
operator's own storage, which is this crate's own posture, so a link to it
crosses no process line and takes nothing from the agent. **This document
does not take that link.** It states that the axiom permits it, so a later
act that wants it argues about whether the work belongs there rather than
about whether the boundary allows it, and such an act owes a `link`-tagged
seam and the contract half that governs it.

**The earlier sentence said "the agent workspace" and its own reason said
the agent.** A cargo workspace is a build fact and the interior is a
process fact, and the scope this property protects is the second.

## 2. The store

The grain is the grain the interface clicks at.

**The store has two halves and they are written by different paths.** What the
instrument recorded is sections 2.1 and 2.2, the position and the run, landed by the
ingest of section 3.1 and never by a surface. What the engineer authored is sections 2.3
through 2.5, the artifact, the declaration and the staged experiment, landed by the
authoring path of section 3.2 and never by the ingest. Section 2.6's recorded query is
the read's own trace and belongs to neither, written by the read that serves it and by
nothing else. **Section 2.7 is not a table**: it is how the rows above are reached, and
it carries the rule that a derived value is derived once at ingest rather than at any
read. **Section 2.8's session belongs to neither half either**, and it sits after the
indexes because it is the only row here that is about the operator rather than about the
instrument or the work. It is admitted on the same ground section 2.6 was: a rule stated
elsewhere needs somewhere to land. **Sections 2.9, 2.10 and 2.11 are authored rows
sitting outside their half**, the plan, the refs and the batch, appended after the
session rather than placed among 2.3 through 2.5 because renumbering would break every
citation of sections 2.6 through 2.8 in this document and outside it. **Section 2.12 is
the registered agent**, appended 2026-10-01 on the same reasoning: an authored row the
register verb of section 8 writes and the link reads, about an agent rather than about
the work, sitting outside both halves as the session does. **Section 2.13 is identity and
access**, appended 2026-10-02 on the same reasoning: the person, the role and the grant,
and the audit record of every verb asked, about who may act on an agent rather than about
the work. **Section 2.15 is the Hugging Face account and the model pulls**, appended
2026-11-16 on the same reasoning: a console setting and the record of what the console
fetched, about the models an agent will declare rather than about the work. **Section 2.16 is
Claude Code beside the console**, appended 2026-11-30 on the same reasoning: the record
of what the console asked Claude Code and its runs, about drafting a wire rather than
about the work. **The
grouping is stated here rather than carried by the numbering**, which is the cost of a
document whose sections are cited by number.

**An authored row's identity says what it addresses.** A key this store generates is
spelled as two letters naming the kind and sixteen hex: `pl-` a plan, `ar-` an arm,
`rf-` a ref. **A row this crate received keeps the identity the record spelled** -
section 2.2's run, whose identity is the record's and never this store's to respell.
So a key's shape says whether its row was authored here or landed here, and says it in
the one place a reader always has, which is the value itself.

**Section 2.3 is the case that shows the rule has two axes and not one.** The artifact
is an authored row, landed by the import of section 3.2, so the rule above reaches it -
and the *record identity* it carries is a digest the SPU computed, which is a member
rather than a key and is not this convention's business. **A row's half and a member's
provenance are different questions** and the answer to one is not the answer to the
other.

**The prefix is what a bare sequence could not do.** Every authored key here was one
before 2026-09-11, so the integer `3` was a valid plan, arm, artifact, experiment and
declaration at once and nothing caught one handed where another was owed - not the
compiler, not the schema, and not a link. The kind is in the value now: the schema holds
it through a domain per kind, and the crate's key types hold it at the boundary a caller
meets, so a key of the wrong kind is refused before a read answers `None` and a reader
takes that for a row that is not there.

**What the shape holds and what it does not.** It holds the kind. **It does not hold
that this store generated the key**: a text key with a default is one a writer may
supply, where the sequence it replaced could be overridden only explicitly. That is a
real loss against what was there before, and it is stated rather than papered over,
since the kind in the value is what the change buys and provenance is not.

**The name is not the key**, for the rows that carry both. Section 2.9's arm has a name
the operator gives and relabels, and a key that changes when a label changes is a key
that cascades through every row referring to it. **It is stated here because it cannot
be retrofitted cheaply**: a key's shape is the one decision every reference to a row
depends on, which is the same reasoning section 3.2's author member was landed under.

**Three authored tables do not carry it yet.** Sections 2.3, 2.4 and 2.5 - the artifact,
the declaration and the staged experiment - were built before this convention and keep
their sequences, so the rule above describes four of the seven authored rows and not all
of them. **A convention with an undeclared exception is worse than none**, so the
exception is declared and the act that closes it is owed.

**The halves differ in what a rewrite means.** A recorded row is a fact
about a run that happened, so a second write of it is a replay and must be
idempotent. An authored row is a thing a person is still making, so a
second write of it is an edit and must be ordered. Section 3 states each.

**They differ in a second way, and this document carried only the first
until 2026-09-07.** A recorded row is about an instrument, so it names a run
and no person. An authored row is about a person's work, so **it carries who
is making it, or says it could not be named**, per section 3.2. The recorded
half needs no such member and carries none.

### 2.1 The position

**The address is the run, the turn, and the position**, and the composite of
the three is the primary key.

```graph
node: web-position-is-addressed-by-run-turn-position
kind: assertion
tag: compile-pin

edge: asserts
from: weaver-web
to: web-position-is-addressed-by-run-turn-position
```

**This corrects the two-part key this document first carried.** The record's
own spelling is what settles it: turn keys repeat across a serving record's
runs, so an address without the run answers one line per run, which is why
`weaver-analysis field` takes `<turn>:<position>` and an optional `--run`.

**And `position` is the resident length at the draw, not an ordinal within
the turn.** The first generated token of a sixty-token prompt is position
sixty. Verified 2026-09-05 against a field-bearing record on the pool, whose
first `model.field` event carries `position: 60`. A surface that treats the
two as one word will address the wrong token, and section 6 states the
conversion.

Each row carries:

- the emitted token, by identifier and by surface text
- the surprisal and the entropy at that position
- the ranked alternatives with their probability mass
- the raw residual where the capture holds one

**`realized` is a rank and not a token.** It names which rank the draw
landed on, so a row carries `realized` as the record spells it and the drawn
token resolved beside it, and neither is presented as the other.

**The alternative count is the declaration's field election, not this
crate's parameter.** `model.field` carries the ranked candidates under
`field-election: { depth }`, and the records on hand carry forty and fifty.
The depth is the operator's ruling, open at the charter's section 9, and
this crate stores what the election kept rather than choosing a number.

**Raw residual rides alongside rather than a projected readout**, so a lens
refitted later can read a run captured earlier. This is the standing
raw-residual ruling and this document does not disturb it.

### 2.2 The run

Everything identifying the conditions lives in the run's own row:

- **the record identity** at a grain fine enough to catch a quantization
  difference, which is the weights hash the SPU computed
  at admit per `weaver-spu-Spec` section 3, taken from the summary the
  analysis seam carries per `weaver-analysis-web-contract` section 2.2 and
  never from the declaration, a declaration naming a path and being editable
  after the run
- seed, and the full sampler configuration, both taken from the effective sampling the
  record's `model.request` carries, per `weaver-analysis-web-contract` section 2.2
- **the device**, the device model a deposit names, per that contract's same section,
  **absent where the caller named no deposit** and never defaulted, a run whose silicon
  nobody recorded being a run this store holds rather than refuses. **Precision is not
  here and was until 2026-09-09**, having no producer anywhere in the corpus, and
  section 2.3 carries it as the artifact's label because the record identity above
  already catches a quantization difference
- **the engine's identity at build grain**: the libraries the decode ran through, each
  by name and digest, with the build that produced them. **It has two sources and is
  absent for neither half where one is missing**: the record's `load` event carries the
  organ binaries in its `stack`, and a deposit the caller names carries the engine
  libraries, the commit, the toolchain and the driver, per
  `weaver-analysis-web-contract` section 2.2. A run ingested with no deposit named
  carries what the record held and says the rest is absent
- **the field election's depth**, because it sets the length of every
  position's alternative list and the charter's section 4 compares them
- **the task, by source and identity**, which nothing upstream produces and which this
  crate asserts the reader's half of, as it does for the forced mark below. The task is
  a first-class element the charter's section 3.3 gives four sources, and it is composed
  here rather than recorded: no organ reports it and no seam carries it, so a run
  ingested from a record alone carries none and says so. **It is filled where a staged
  experiment produced the run**, that row naming the task the operator composed, which
  is the one path either member has today
- **the declared boundary set**, which is empty on every run this document can be
  written against and complete rather than short. Every organ in the base is reached by
  kernel peer identity over a Unix socket, per `weaver-admin-PRD` section 4.3, so no
  organ owes a boundary and a declaration naming a loopback or off-host organ is refused
  by the floor's parse. **The set stops being empty at the first act that charters a
  reachable organ**, which carries the declaration member from birth and which the load
  event then records, per issue #438
- **the prompt file's digest, `identity_file`**, the identity the agent was given to
  hold, which the load event records per `toddwbucy/WeaverAgent#57`, so two runs under
  different prompts are never one condition
- **the state-management values in effect**, the agent's `[state-management]` settings
  as the load event records them at that load, per `toddwbucy/WeaverAgent#1` and `#58`,
  so two runs under different state-management settings are never one condition
- the parent run reference and branch position, where the run is a branch,
  **which are lineage and stand outside tuple equality**
- **the parting position** where the run is a branch, the first at which its
  token path left its parent's, derived at ingest per section 3.1 and
  absent where the paths never part, which is also lineage and also outside
  the compound
- **the emission's signature**, a set of shingles over the emitted text
  derived once at ingest, **which is a property of the result and stands
  outside tuple equality with lineage**, per section 5.4
- **the record's session**, the identity the trace's runs share per
  `weaver-trace-PRD` section 2.1, which is not section 2.8's session, that
  one being a person's, and which stands outside tuple equality with
  lineage since it says which conversation the run belongs to and not what
  it ran under
- **the record's digest**, sha256 over the run's own lines of the record as
  the emitter drained them, per `weaver-analysis-web-contract` section 2.2,
  which stands outside tuple equality with the signature since it says
  which bytes the row descends from, and is absent where the emitter did
  not drain the run whole
- **the task's verdict**, the predicate the task answered and the ratio over the task's
  denominator where the task supplies one, per issue #523's ruling of 2026-09-09, which
  stands outside tuple equality beside the signature since it says how the run was
  scored and not what it ran under, and which is absent where no task scored the run
- **the seated prefix's length**, the resident length before the run's
  first turn's input, per `weaver-analysis-web-contract` section 2.2, which
  stands outside tuple equality as an address on the run's tape and not a
  condition, the prefix's content being the declaration's, and which is
  what section 5 makes a whole-run arm's branch position
- whether a token was forced, and which

**The verdict is the task's and this crate scores nothing.** The task supplies the
predicate and the denominator, per the charter's section 9 and issue #523, and a verdict
is a fact about a run that happened rather than a reading taken over it, which is why it
lands on this row and not in section 2.6. **It reaches the record on a trace event the
task authors at the run's close**, so a record carries its own score. **The seam that
carries it exists as of 2026-09-09** and `weaver-analysis-web-contract` section 2.2
states its shape, crossing on the entry for the generation the close names and once per
run in this row. **The kind that produces it does not**, being `weaver-trace`'s to add
per issue #523, so this crate asserts the reader's half and not the writer's, as it does
for the forced mark of the paragraph above. The shape is fixed on both sides so that act
lands the kind rather than electing it.

**The column arrives with the kind and not before**, which is the same rule that took
the batching election and precision off this row: a member nobody can fill is a reserved
slot, and the apex refuses one whether it is an interface or a column. So this row's
member is stated here and the schema gains it in the act that gives it a producer, which
is when a reader could first meet one.

So a reader asking this row for a verdict before that act finds the member is not there
to ask for, which is what a member with no producer honestly is, and section 3.1 lands
it from the day it crosses. **Absent
says no task scored the run or no path yet carried what it said**, and never that the
run failed its predicate. A verdict the task recorded as failed is present and says so,
which is the whole distinction this member exists to keep.

**It lands with the run row and takes that row's rules, not rules of its own.** The
verdict crosses once per run beside the record's session, its digest and the seated
prefix's length, so it is written when section 3.1 writes the row, a replayed ingest
writes what it wrote before, and **a run whose generations disagree on it is the defect
the reader names** exactly as they are for the three beside it. There is no second write
path for a verdict and none is owed: a member that arrived on its own would need an
ordering against the row it belongs to, and this one has none to need. **A scorer
that is not the task's is a second verdict beside this one and never a change to it**,
per section 10.

```graph
node: web-verdict-is-landed-and-never-scored-here
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-verdict-is-landed-and-never-scored-here
```

**The row names the record it came from, twice, because the store is a
projection and never the record.** Section 3.1 says so of every row in this
half. The session says which family of runs the row belongs to, so a
session's runs are one read rather than a walk up parent references, and
the digest says which bytes, so a reader holding the operator's record can
recompute it and a row that does not match is a row to refuse rather than
to trust. Neither is derived here: both are read from the emitter that
drained the record, which is the only party on this seam that saw the
bytes.

**Three members of this row had no producer and two of them have left it.** The batching
election is gone: every use of the word in the corpus outside this document is
continuous batching as a serving technique the architecture refuses, `weaver-spu-Spec`
having one forward per prompt and never a batch, so **a member recording a choice the
program does not offer is a member nobody can fill**. Precision is gone to section 2.3
as a label on the artifact, the record identity above already being at a grain fine
enough to catch a quantization difference, so the tuple loses no distinction by losing
the word. The boundary set stays and is empty for the reason its own bullet gives. All
three were found by issue #532 while the ingest was being written, and the operator
ruled them on 2026-09-09.

**The prompt's digest and the state-management values joined the tuple on
2026-10-03**, per WeaverAgent's answer to question 3 on
`toddwbucy/WeaverAgent#59`: both are run conditions. Both come from the
load event and neither crosses yet, so **their columns arrive with the
load event that carries them and not before**, by this section's rule for
a member with no producer: the schema gains them in the act that meets
WeaverAgent's load event carrying both, and until then a reader finds the
members are not there to ask for.

**The engine is in the compound, so the row holds it.** The tuple is a model
on a device under a kernel, and a divergence between two rows
differing in both silicon and library revision names neither cause unless
both are recorded. **The regime that deposits these identifiers is
`weaver-analysis-PRD` section 3's**, which carries code identity beside the
device model, the commit by hash, the toolchain and driver by pinned
version, and the binaries and engine libraries by the driver's sha256. This
row carries the same fact so a reading drawn from the store needs no
deposit beside it to be read.

**The forced member is read and never inferred.** Whether a token was forced
is the record's to say, and **no agent-side document says it yet**: the
forcing has no home in `weaver-spu-Spec`, the decode contract, `weaver-trace`
or the harness, which is the documents act issue #442 still owes. **So this
crate asserts the reader's half and not the writer's.** A run whose record
does not carry the mark is ingested as a run whose forcing is unknown, never
as an unforced one, absence refusing rather than defaulting, which is section
6's rule applied at the ingest. When #442 lands the writer's half, the claim
that the mark is written belongs to whichever document defines it.

```graph
node: web-absent-forced-mark-does-not-default
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-absent-forced-mark-does-not-default
```

**The row holds more than the tuple, and the difference is lineage and the signature.**
The parent run reference and the branch position say where a run came from rather than
what it ran under, per the charter's section 4, so **two rows differing only in them
hold the same tuple** and remain comparable. **The signature is outside it for the
opposite reason and the same effect**: lineage is not a condition because it says where
the run came from, and the signature is not a condition because it says what the run
produced. Two runs under one tuple whose emissions differ hold different signatures and
**the same tuple**, which is the whole of what a sweep and the device arm both measure,
and a branch holds its parent's tuple where the diff moved nothing. The record's
session, its digest and the seated prefix's length are outside it on their own bullets'
grounds, and nothing else in this list is. Were lineage inside it, a branch could never
be reproduced against its parent, which is the comparison the staging surface exists to
make.

**The signature is derived and the similarity is not.** A signature is a
property of one run and is derived once at ingest, which section 2.7
requires. **A similarity is a property of two runs and of which one a reader
chose as the baseline**, so it can be derived neither at the read, which
section 2.7 forbids, nor at the ingest, which would need every pair before
the second run exists. Storing the signature moves the cost: the comparison
becomes a set operation over two stored values rather than a walk over two
emissions, and section 4's fourth read records it where section 2.6 records
any other, which is what section 4 already says keeps section 2.7's rule
rather than spending it. **What section 2.7 forbids is a derivation nobody
can find**, and a similarity computed from two stored signatures and recorded
beside its query is findable by anyone holding the runs.

**A reading without its tuple is a reading of an unnamed compound.** The
task is in this list for the same reason the artifact is: two runs of the
same benchmark item under different suite versions are not the same task,
and nothing else in the row would say so.

### 2.3 The artifact

The catalog the charter's section 3.6 surfaces. **Keyed by the artifact's
weights identity rather than by a path**, because a path is where a file
sits and an identity is what it is, and the same weights under two paths on
two boxes are one artifact.

**The identity is the corpus's existing one and this document defines no
second**, because a catalog that dedupes on one rule while a lens refuses
on another is two rules for one subject. **Its identity is the set of
per-file content digests keyed by file name**, which is the shape
`weaver-analysis-Spec` section 3 gives `fitted_for`'s
`model_safetensors_sha256`: one digest for a model kept in one file, and a
digest per shard keyed by shard name for a sharded one.

**What the complete set is depends on the container, and both cases are
named.** A safetensors model enumerates its shards in its own index,
`model.safetensors.index.json`, which the analysis reader follows. **A
sharded GGUF carries no index.** Its set is the siblings matching the
`-NNNNN-of-NNNNN` pattern, which is how `weaver-spu-Spec` section 3's pin
collects them, and a single-file GGUF is the one-file case unchanged. This
catalog holds GGUFs, so the rule that names only an index would leave the
format the box actually runs without one.

**Equality is set equality and no order is imposed**, the map being keyed
rather than sequenced. **A set missing a file the index names is unequal to
the complete set** and therefore joins to nothing, which is the whole of
what the incompleteness rule needs and asks for no rolled-up digest of this
crate's own devising. The catalog dedupes on that set and on nothing else,
and **this document calls it the weights identity** to keep it apart from
the record identity beside it, which is the SPU's hash and is what section
2.2's tuple holds. The weights identity is fine enough to separate two
quantizations because their files differ.

```graph
node: web-incomplete-shard-set-joins-to-nothing
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-incomplete-shard-set-joins-to-nothing
```

**The provenance chain is recorded and is not an identity.** A conversion
or a quantization records its source artifact with the converter and the
pin, so the chain says what an artifact was made from. It does not version
a lens: `weaver-analysis-PRD` section 3 owns that and versions by the
weights content hash, which a conversion changes. The chain is what makes
an elected reuse across a conversion legible after the fact, per the
charter's section 5, and this crate records the election rather than
deriving it.

Each row carries:

- **the weights identity**, this table's key, derived as above
- **the precision label**, the word an operator reads to tell one row from another,
  authored by Models at import because that surface is the one that knows and no organ
  reports a dtype. **It is a label and never an identity**: section 2.2's record
  identity is at a grain fine enough to catch a quantization difference, so two
  artifacts are told apart by their hashes and this member is what a person calls the
  difference. It is nullable, an import that did not say carrying none.
- **the record's identities**, the
  weights hashes `weaver-spu-Spec` section
  3 states, one computed at each import over the files that import
  registers and each unique across rows, a renamed split GGUF excepted per
  section 10: the member is a set because the same weights imported again
  from a directory differing in a file the index never names compute a new
  value, and that value joins this row rather than opening one.
  **The sentinel is never a record identity here**: an import that cannot
  compute the value registers nothing, per the charter's section 3.6, and
  a run carrying the empty string joins to nothing and is named as one
  whose identity the SPU could not compute, which is a different fact from
  a run no row carries
- the identity **per file**, following the model's own index, each shard
  under its own name and verified against it
- the provenance: a repository and revision, or a source artifact with the
  converter and pin that produced it
- where it is present, by box, as an observation rather than a fact
- the lens artifacts fitted to these weights, each versioned as
  `weaver-analysis-PRD` section 3 versions them, by the weights content
  hash
- the reference trials taken against it
- **the author**, per section 3.2, which is not presence's reporter: the
  reporter says who saw these weights on a box, the author says who
  imported the row
- **the row's version**, per section 3.2

**Two identities name one artifact and the table carries both**, as of
2026-09-06 per issue #465. **The weights identity is this table's key**, the
per-file digest set above, at the grain of the weights alone, and it is what
a lens refuses on. **The record identity is the SPU's weights hash**, at the
grain of everything the binding named, and it is what section 2.2's run row
holds and what a measurement carries.

**The join from a run is a lookup on the record identity, not on the key.**
The row carries every record identity its weights have been admitted under,
so the lookup is against that set and the key is what the row is stored by.
**The record identity determines the weights identity and not the reverse**,
because a directory's hash fixes its shards. **So one record identity names
at most one row for a file or a directory artifact, and a renamed split GGUF
is the one exception, where it may name two**: the split's hash covers its
shards' bytes and not their names, per `weaver-spu-Spec` section 3, so two
sets of identical bytes under different stems are one record identity and
two weights identities. **The lookup reports that as ambiguous rather than
picking**, per section 10, which is where the exception is held open. The
conformance row of section 9 watches the rule with its exception rather than
the rule alone.

```graph
node: web-record-identity-names-one-row-a-split-excepted
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-record-identity-names-one-row-a-split-excepted
```

**A run whose record identity no row carries joins to nothing and registers
nothing**, a record being a fact and not an import, until an import on that
box registers the files.

```graph
node: web-sentinel-joins-to-nothing
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-sentinel-joins-to-nothing
```

**What does hold is the catalog's own shape.** A lookup by this table's key
resolves to the complete file set or to nothing, so a lens relation and a
reference trial relation each name one unambiguous artifact and never a
shard of one, and an elected lens reuse is legible here with the fitted
weights and the read weights both resolving by the same rule.

**Presence is a dated observation by a named reporter, and it is advisory.** Each entry
carries the box, the reporter, and when it was last confirmed. A box that has not
reported is unknown rather than empty, because this crate runs on one machine and the
agents on others, and silence from a box that is merely offline is not evidence about
its disk.

**No load consults it.** The load resolves the artifact on the box it runs
on and is refused there under that box's own rules. Presence here is an
index for an operator choosing where to place a run, never the thing
deciding whether the run may proceed: a gate built on a stale observation
refuses a box that holds the artifact and admits one that lost it.

```graph
node: web-presence-never-gates-a-load
kind: assertion
tag: review

edge: asserts
from: weaver-web
to: web-presence-never-gates-a-load
```

**Nothing in this section fetches.** An entry says an artifact was seen, not that it can
be obtained. Whether a missing one is fetchable is the provenance's question, answered
by the repository and revision the row already carries. The console's fetch for the
model store is section 8.3's, on the operator's ruling of 2026-11-14, and whether a
fetched model enters this table is section 10's.

### 2.4 The declaration

The saved declarations the charter's section 3.6 lists under Agents,
**loadable at any time**, which is what makes them a table rather than a
draft buffer. **A row is one saved version of a declaration**, written by
the declaration screen of section 6.1 and by nothing else. **The screen
retired on 2026-11-28** (the Planner's brief of the workflow round, part
5), so no surface writes a row now: the rows it saved stay, untouched, and
the agent page's Declare pane reads them (section 2.13). A row carries:

- **the declaration as authored, whole, in this console's own document**,
  the grammar section 6.1 states. It is a superset of the agent's grammar,
  `weaver-types-Spec` section 2, and **the agent's file is derived from it**
  at the corpus commit below, never stored beside it. **Better way, elected
  by this document on 2026-11-11**: the row held the agent's grammar whole
  until then, and that grammar has no place for what the operator's
  rulings of 2026-11-11 put on the declaration screen, a GPU requirement or
  a further model function. So the console's document holds them, and what
  the agent's grammar has no place for is shown as such (section 6.1)
  rather than dropped
- **its identity, `de-` and sixteen lowercase hexadecimal digits**, minted
  by the server before the save's first audit record, as an agent's `ag-`
  is at register, so the record can name the row it is about to write
- **the agent's name**, in the grammar `register` holds a name to (section
  8), the declaration naming no box, which is Provision's. One lineage's
  root holds a name (migration `0023`), so a name finds no lineage or
  exactly one, and every register row of the name finds the same one: its
  head is "the declaration saved under the name", which the agent page
  shows (section 2.13)
- **the corpus commit its derived file was written against**, which is
  this row's staleness rule per section 7.2: when the agent's grammar
  moves, the pin says so, and the draft is named stale before it is offered
  for install. It is the WeaverAgent commit whose `weaver-types-Spec` the
  rendering of section 6.1 follows, a constant of the build, and not the
  row's version below. **The pin is WeaverAgent
  `5ec7ecf8fe9cb37a45e2d65298a02fc395aa4291` since the act of 2026-11-12**,
  moved from `a3543b31f264b269f66ab55d8767f25290ec9d61` when the agent
  began to require the sampler's six defaults at every serving load. A row
  saved under the earlier pin is named stale, and its reopen refuses its
  save until the eight tunable values of section 6.1 are filled, this
  document's election of 2026-11-12. A row saved under this pin before the
  act of 2026-11-13 lacks the three elections of section 6.1 and is not
  named stale, since the pin did not move; its reopen refuses its save
  until the residual readout's election is chosen. A row saved under this
  pin before the second act of 2026-11-13 lacks the state election of
  section 6.1 and is not named stale either; since the agent reads its
  absence as the default election, its save asks for nothing new, and a
  save beside the store `sqlite` writes the default. No row is migrated,
  since the body is stored whole and no member of the schema moves
- **its parent, the row it was opened from**, none for the first save of a
  declaration, and **its lineage's root**, none for the root itself, so a
  lineage is identified by its root row
- **its version, the row's ordinal in its lineage**: 1 at the root and one
  more than its parent's at every later save, assigned by the store
- **when it was saved**, the store's clock at the save
- **what moved**: the field paths of section 6.1's document whose values
  differ from the parent's, computed by the server and never authored,
  empty at a root
- **the one thing that moved**, the member the charter's section 3.6 draws
  and the ablation matrix of section 2.9 reads, one parent's arms side by
  side: set to the one path where exactly one moved, and none otherwise
- the last answer `validate` gave, with when it was given, **meaningful only
  where the operator installed this row's declaration**: `validate` judges
  the declaration placed on the box and never a draft, per section 7.2. No
  act writes it yet
- **the author**, per section 3.2

**Every save appends a row, and a row's authored half
never changes**, on this document's election of 2026-11-11
following the operator's ruling 9 of that date, that a
wire edit is a new link in the lineage and not a reload
of the same agent; the operator's ruling on this is open (section 10). A
trigger refuses every update to a row's authored members and every delete,
the last `validate` reading being the one member a later act may write
onto a row. **A save is made from the row it was opened from**, and the
store's save refuses a save from a row that is no longer its lineage's
head, so the lineage stays linear in this act. **The refusal is the
save's and not the schema's**: the schema admits a second child of
one parent, since the ablation matrix draws one parent's arms side by side
and the parent and the one thing that moved were chartered for that, and a
later act opens that door without a migration.

**Section 3.2's version is, for this table, the row's ordinal.** A row never
moves, so whether it has moved since it was read becomes whether its
lineage has moved, which the head check answers. It still has nothing to do
with the corpus commit: one says whether the derived file's shape is
current, the other where the row stands in its lineage.

**No two lineages share a name while both exist, and a lineage keeps its
name**: a save that would give a second lineage a name another lineage
holds is refused, and so is a save that changes its lineage's name, a new
name being a new declaration. Since no act retires a declaration yet,
"exist" is every row the table holds.

**Nothing is migrated.** The table was built by migration `0001` and, as of
2026-11-11, no code reads or writes it; its one reference is the staged
experiment's parent declaration of section 2.5. The act of that date adds
its members by an additive migration and moves no row.

**The last answer is a reading and not a verdict.** It is what the verb said
at a moment against a corpus commit, so a surface presents it with its date
and re-asks rather than treating it as current. **A declaration this crate
holds is not a declaration a box will load.** Admin stores none and takes
none in: its verbs read a configuration file the operator placed, and what a
box will load is that file, judged by `validate` and then by the SPU at
admission, per `weaver-admin-PRD` section 4.3. This table is where an
engineer keeps what they are composing, and the two agree only where the
operator has placed one.

**The setup and the deployment tuple stand beside the lineage, not in it** (section
6.2). The setup pages keep a mutable setup row until Confirm, then one immutable
deployment tuple naming each model's repository, commit and each file's path, digest and
size, the base's identity, the context length, the turn context, the devices and the
box's members, each with its source, which is every member the box is laid from. Neither
is a declaration row: a setup writes none, the document's grammar is not extended, and
the lineage's rows are untouched. Which source wins when Provision renders a loadable
declaration, the screen's artifact text or the tuple's repository, commit and digests,
is open (section 10).

### 2.5 The staged experiment

The claims the charter's section 3.5 registers and section 3.6 lists, in the
five states of section 5.1. Each row carries:

- the state, and when it last changed
- the parent run reference and the branch position
- the forced alternative token where one is forced
- the parent declaration and its diff, split by when the diff takes effect
- **the swept member and its values where the diff is a sweep**, one member
  of the tuple and the set of values it takes, per section 5.4
- **the question the engineer meant to ask**, which nothing upstream knows
  and nothing else in this store holds
- the runs it produced, where it ran
- **the author**, per section 3.2, which is who the question above was
  meant by
- **the row's version**, per section 3.2, frozen with the rest at
  registration

```graph
node: web-registered-question-is-immutable
kind: assertion
tag: compile-pin

edge: asserts
from: weaver-web
to: web-registered-question-is-immutable
```

**Registration freezes the row and not the table.** A registered experiment
is immutable per section 9's pin, and the rows around it go on being
edited, which is why the state is a member rather than a table each.

**A sweep's value set freezes with the rest of the row.** Section 5.4 states
the ruling and argues it from the freeze above, and this section carries the
consequence rather than the argument.

```graph
node: web-registered-experiment-is-immutable
kind: assertion
tag: compile-pin

edge: asserts
from: weaver-web
to: web-registered-experiment-is-immutable
```

**An experiment that never ran keeps its row.** That is pre-registration
falling out of the interface rather than being imposed on it, per the
charter's section 3.5, and it is the one thing here that would be lost by
storing only what returned.

### 2.6 The recorded query

Section 4 admits an open query surface on the condition that the query is
recorded beside its result, and that condition needs somewhere to land.
Each recorded query is its own row under its own identifier, carrying:

- the query text as issued, verbatim
- the runs it addressed, each by identity
- the reader that served it, by name and version
- **the lens artifact it read through, where it read one, and the weights
  that lens was fitted to**
- when it was taken

**The result is not stored beside it.** A stored result would be a second
truth about positions section 2.1 already holds, and it would go stale the
moment a later ingest completed the run. The row stores what reruns the
query, and the rerun is what produces the result again - which is the whole
of what a quotable reading claims.

**An elected reuse is recorded here and is visible in the reading.** Where
the weights a lens was fitted to are not the run's own artifact, the
operator elected the reuse rather than the tool inferring it, per the
charter's section 5, and both identities stand in the row so a reader
downstream sees an election rather than a fit. The catalog resolves each of
them, which is what makes the election legible after the fact. **A reading
whose lens was fitted to other weights and does not say so is the one thing
this row exists to prevent.**

**The reproduction verdict is one of these rows and not a column on a run.** Section 10
has it as the projected comparison of two rows this crate holds, on the fields the
charter's section 4 names, so it is a property of two runs and of which two a reader
chose, which is the shape section 2.7's exception exists for and the shape a sweep's
similarity already has. **A surface that renders it renders a recorded query's rerun**,
naming both runs, and a matrix reading it names the parent and the arm. Storing
it on a run would be the second truth this section refuses, and would go stale the
moment either run was re-ingested.

**A recorded query serving a reproduction verdict names exactly two runs**, which is
narrower than the rule above and is this reading's own. Section 10 has the verdict as
the comparison of two rows, so a query naming one has nothing to compare and a query
naming three has not said which comparison it made, and neither produces the one verdict
the reading claims. **The cardinality is the verdict's and not this section's**: a
sweep's similarity is recorded here too and names as many runs as the sweep had arms.

**A query that cannot name every run it addressed is not recorded and not
quotable.** Section 4's condition is that a second person can rerun it, and
a reader that cannot say what it read cannot be rerun by anyone.

```graph
node: web-recorded-query-names-every-run
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-recorded-query-names-every-run
```

### 2.7 The indexes

```text
primary       (run, turn, position)
secondary     (run, surprisal)
artifact      run (record_identity)
family        run (record_session)
lineage       run (parent_run_id)
ingest order  run (ingested_at DESC, run_id DESC)
plan roots    plan (parent_run_id)
ref roots     ref (run_id)
queued roots  staged_experiment (parent_run_id)
```

**The last three carry section 2.10's reachability**, whose roots are a ref, a plan's
parent run, and the parent run of a staged experiment that has not returned. A root that
had to be found by a walk is a root a sweep would skip rather than honor.

**The lineage index is not the third of them and this section said it was.** That one is
on the run's own parent and answers a branch's siblings; the third root is the staged
experiment's parent, which had no index, a foreign key constraining without indexing.
**That is the finding of PR #540 made twice** - once against the lineage reference in
0007, and once here by the review of PR #547, in the same act that cited the first as
settled.

The secondary index exists so the largest spikes in a run are reachable without pulling
the run down. The family index exists so a session's runs are one read rather than a
walk up parent references, per section 2.2, the session being the identity the trace's
runs share.

**Four of these carry section 4's fifth read - the artifact, the family, the lineage and
the ingest order - and this list named one of the four until 2026-09-11.** The artifact
index has stood since the first migration and was missing here. The lineage index is
new: a foreign key constrains and does not index, so a branch's siblings were a
sequential scan under a clause that called them an index hit.
The ingest order is new and **carries the run's identity beside the clock because the
clock is not a total order**: `ingested_at` defaults to the transaction's, so every run
of one ingest shares a value and a page keyed on it alone drops the rest of a tie. Found
by the review of PR #540. **Nothing is computed at
read time except where the query is recorded.** A value that must be
derived is derived once at ingest and stored, because a value computed in
the interface is a value nobody else can reproduce.

**The exception is section 4's and it is not new**, only made live by the
fourth read of 2026-09-08. Section 4 admits an open query on the condition
that the query is recorded beside its result, and says in its own words that
**what this section forbids is a derivation nobody can find**. A sweep's
similarity is that case exactly: it is a property of two runs and of which
one a reader chose, so it can be derived neither here nor at the ingest, and
what makes it reproducible is section 2.6 holding the query rather than this
section holding the value. **Section 2.6 stores no result**, so nothing
computed under the exception becomes a second truth about a run.

```graph
node: web-nothing-is-computed-at-read-time-unless-the-query-is-recorded
kind: assertion
tag: review

edge: asserts
from: weaver-web
to: web-nothing-is-computed-at-read-time-unless-the-query-is-recorded
```

### 2.8 The session

**Admitted on the same ground section 2.6 was: a rule stated elsewhere needs
somewhere to land.** Section 3.2 gives every authored row a nullable author,
and **HTTP carries no identity between requests**, so a surface can only know
who asks if something holds it, and that something is this row.

**A session is a person's**, as act 11 built it on 2026-10-08 to its design
(`docs/project/design-2026-10-07-iam.md` section 6): it is opened at sign-in
by one of the two methods section 2.13 names and the server's config admits,
a passkey of the person's or, since 2026-11-10, a sign-in token the host
issued them, and carries the person, the method that opened it and, where a
passkey opened it, that passkey. It is what a surface reads to know who asks,
and what an authored row's author member takes its value from.

```graph
node: web-session-carries-a-person
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-session-carries-a-person
```

Each row carries:

- the session's own identifier
- **the bearer's digest and never the bearer.** The value the browser holds
  is hashed before it is stored and the lookup is on the digest, so a read of
  this table is not a set of live sessions. The rule binds every token the console
  issues and checks, and the one credential it presents outward, the Hugging Face
  token, is its stated exception, sealed rather than digested (section 2.15)
- **the person**, whose identity section 3.2's author member takes
- **the method that opened it**, `passkey assertion` or `sign-in token`, the
  audit's own names for the two (section 2.13), so the session and the
  record of its opening say the same thing
- **the passkey it was opened with, where a passkey opened it**, by the
  passkey's own identity (`pk-`, drawn at random and never reused) and not
  its credential ID, and with no foreign key: removing a passkey deletes its
  row, which a key would refuse or cascade into the session, and the session
  sees the absence at its next use; the same credential re-enrolled after a
  host reset is a new row with a new identity, so it revives no session
  opened before the reset. **A session a sign-in token opened names no
  passkey**, and the store refuses a row whose method and passkey disagree:
  a passkey's method with no passkey, or a token's with one
- when it opened, when it was last used, and when it closed where it has

**The digest rule was stated before there was a token to migrate.** The
prior schema stored the bearer in the clear and the fix would have wanted a
migration and an invalidation path for everything already issued, per
issue #336. That table retired with the conversation half at PR #499, so this
document stated the shape while it was free, on the same reasoning section
3.2's author member was landed under: the cheap moment is before the first
row exists.

```graph
node: web-bearer-is-stored-as-a-digest
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-bearer-is-stored-as-a-digest
```

**The cookie is `__Host-weaver_session`**: `Secure`, `HttpOnly`,
`SameSite=Strict` and `Path=/` with no `Domain`, the prefix making a browser
refuse it otherwise, so no script reads it, no other site's request carries
it, and no other host can set it. The bearer is drawn under section 2.13's
rule for every bearer the server issues. **The one name serves every origin
the server may run on**: measured on 2026-10-08, Chromium 153 and Firefox 156
keep a `__Host-` `Secure` cookie on `http://localhost`, which they treat as a
secure context, and drop it on a plain origin elsewhere, which section 2.13's
scheme rule already refuses. A cookie under the claimed-name session's old
name, `weaver_session`, names nothing.

**Each end is checked at every use**, in one read on the database's clock:
the session closed, its person disabled, the passkey it was opened with
removed where a passkey opened it (the host reset among the ways, clearing
the person's passkeys), open past the absolute limit, or unused past the
idle limit. **A session a sign-in token opened has no passkey to lose**: it
ends at sign-out, at either limit or at its person's disable, and a
passkey's removal or the host reset leaves it standing, as neither changes
what opened it. **The limits are
twelve hours open and one hour idle**, the server's config
(`session_absolute_secs`, `session_idle_secs`) with those defaults, **the
absolute limit never past seven days** (`SESSION_ABSOLUTE_MAX_SECS`, refused
at load past it), since an absolute limit longer than a week stops being one
and the bound keeps every limit an interval the database can represent; the
idle limit is never past the absolute, so it is bounded too. The use that
finds a session ended closes its row, **the close restating the reason it
found in its own condition**, so a close decided on a read another request
has since overtaken, a refresh above all, moves no row; the use then reads
the session once more and serves or refuses it on that read. Sign-out closes
unconditionally, the person having asked. So **no end needs a write to
every session**, and **nothing but the surface writes a session**: a
disable, a passkey's removal and the host reset change the person or the
passkey, and the session sees it at its next use. An open live view counts
as use while it streams and is re-checked every 15 seconds, per section 2.13.
**Its re-check refreshes the session's last use, by the operator's ruling in
the design's section 6** (`docs/project/design-2026-10-07-iam.md`), so a
person watching a long run is not signed out mid-run; the twelve-hour limit
and sign-out still bound an unattended view.

**The last use is written at most once a minute**: one conditional update on
the database's clock, `last_used_at = now()` where the stored time is a
minute old or more, so concurrent uses refresh it once, the writes stay
bounded whatever a page polls, and it never moves backwards. **Idle expiry is
honoured to within a minute**, which an hour's limit needs no finer than, and
**the idle limit is never under five minutes** (`SESSION_IDLE_FLOOR_SECS`,
refused at load below it): a limit near the refresh's one-minute grain would
end a session in active use, so it must be several times that grain, and
five minutes is that with margin.

**Every request that changes state carries an `Origin` equal to the
configured origin**, exactly one such header, or is refused before its
handler: every method but `GET` and `HEAD`, over the whole app, the
fallback included, beside `SameSite=Strict`. **With no origin configured,
nothing that changes state is served**, since nothing can sign in without
one. **The refusal has a way back** (the Planner's brief of 2026-11-28, on
the operator's walk of 2026-11-27, where Weaver Web opened at another
address refused every post with no hint why): a page of no tab under the
masthead, at 403, saying in plain words that Weaver Web changes nothing for
a page opened at another address, naming the address the browser sent, or
that it sent none or more than one, and the address Weaver Web expects, the
configured origin, with a link to it; with no origin configured, it says so
and links nowhere. An htmx request is answered the refusal alone, the
fragment its pane swaps in. The refusal carries the surfaces' script
policy, set from the policy's one source although the check stands outside
their layers, and the address sent stands escaped as page text (the review
of the stack on 2026-11-28). The check itself is as strict as before.
**Sign-out** is a `POST` that closes the session's row, clears the
cookie and sends the browser to the sign-in page. **A signed-in page's
navigation** is the bar, and carries the sign-out as a plain form; a page
without a session names Agent Operations and sign-in, and has no second
row, since The Record answers a reader without a session with the way to
sign in. **The bar stands in two rows** (the operator's words of
2026-11-13; `docs/design/system/components/Masthead`). The top row holds
three tabs, in this order:

- **Agents**, the agents' work, and one sub-tab, **Agents**, the Agents
  list below. Every page the list opens marks it: New agent and its Pair
  pages, the declaration's pages and the agent's page.
- **Agent Operations**, holding The Record, the record of the whole
  lifecycle and no stage's own. The operator's word of 2026-11-13 places
  experiments, the conversation with an agent, multi-agent workflow
  coordination and foundation-model support under this tab later, and puts
  the work outside it first: none of them is built here.
- **IAM**, identity and access: Persons, Grants, Register and Hugging Face
  for an admin, Register the register of agents (section 2.13), where an
  admin registers an agent and rotates, revokes and retires its
  credentials, and Hugging Face the console's account at Hugging Face
  (section 2.15), then Claude Code where its switch is on (section 2.16),
  then Passkeys, the person's own. Claude Code is named on its own pages,
  and on every page of a server whose start mounted them.

A tab opens the first of its sub-tabs the person may open. At the right of
the top row stand who is signed in, the open-alert count, a status and not
a tab, linking to the agents, and the sign-out. The second row holds the
sub-tabs of the tab the page belongs to, the current one marked and the
row named by its tab. **Every page declares its sub-tab** by the one field
it already carried, `here`, and one table (`surfaces::tab_of`) names each
sub-tab's tab, so no page names both and none can name a pair that does
not stand. A person who is not an admin sees Agents, The Record and
Passkeys, the sub-tabs they may open.

**The theme selector stands last at the top row's right**, on every page,
with a session or without (the operator's words of 2026-11-27, "can you add
a theme selector, perhaps a dropdown on the upper right corner"; the
Planner's brief of 2026-11-28, part 6): one drop-down naming the design
system's six themes, Slate, Graphite, Umber, Chalk, Mist and Paper, with
Auto first. **The choice is kept per browser**, in the cookie
`__Host-weaver_theme` (`Secure`, `HttpOnly`, `SameSite=Strict`, a year),
holding one of the six and nothing else; Auto clears it. `POST /theme`
keeps it, for whoever asks, since it writes nothing but the browser's own
cookie, passes the `Origin` check as every post does, refuses any other
value 400 keeping nothing, and answers htmx 204 with `HX-Refresh` and the
form alone with a redirect to `/`. **The server draws the choice**: the
layer every surface passes through (`surfaces::script_policy`) sets
`data-theme` on a page's root and marks the choice selected before the page
leaves, so no page is drawn in one theme and repainted in another. Auto sets
no attribute, and the stylesheet's own rule holds: Slate, or Mist where the
browser prefers light. A fragment carries neither. No script is added: htmx
posts on change and reloads on the answer, and without htmx the form's
button, drawn in `noscript`, posts it. The stylesheet and its tokens are
unchanged.

**Build status stands behind a switch, off by default** (the operator's design of
2026-11-29, its grammar item 2, ratified by the operator the same day; it revises the
ruling of 2026-11-16 that every pane carries its backing with healthy states included).
The masthead's "Show build status" box stands before the theme selector, on every page,
with a session or without. **A pane's backing and each stage's on the agent page's step
bar stay in the page's text**, and the stylesheet hides every backing mark under a root
that does not carry `data-build-status="shown"`. **The choice is kept per browser**, in
the cookie `__Host-weaver_build_status` (`Secure`, `HttpOnly`, `SameSite=Strict`, a
year), holding `shown` and nothing else. `POST /build-status` with `show=on` keeps it
and without `show` clears it. Like `POST /theme` it passes the `Origin` check, refuses
any other value with 400, keeping nothing, and answers htmx with 204 and `HX-Refresh`
and a plain form post with a redirect to `/`. **The server draws it** in the same layer
as the theme (`surfaces::build_status`). It sets the attribute on the root and checks
the box before the page leaves. A browser without the cookie gets a page with neither,
so every page opens with build status hidden.

**A page names its stage once** (the operator's design of 2026-11-29, grammar item 1).
The mark stands at the head of the rail on a setup page and in the agent page's step
bar, which names each of the eight stages once. On a page with no rail it stands once
above the title: New agent and the Pair page (1 Declare), the register's pages and the
handover (2 Provision), and an answer's page (3 Run). No pane's header and no tab
carries a stage mark. **What a version does not offer is gathered in one quiet "Not in
this version" note** below the page's panes, on the page that would offer it (grammar
item 3), never as a pane in the working flow.

**The Agents list** (`GET /agents`) is the Agents tab's one page, on the
operator's words of 2026-11-27: "on the first tab we should have a list of
agents and teh create new agent button that is all. if you click the create
agent button THEN you go to what is currently called the new agent tab, if
you pick an agent that already exists then you should be sent to the
declaration for that agent with all its information there." For an admin it
names every agent the register holds and every setup still waiting for its
appliance, sorted by name, an agent by its box and name and a waiting setup
by its name, each with one plain state word, and holds one button, Create
new agent, which opens New agent (section 6.2). Nothing else stands on it.
**A paired agent is one row**: a setup its pairing linked stands on its
agent's row and is never a row of its own. **A name retired and registered
again is two rows** of one box and name: the live row first, and the retired
one saying `retired` and its identity beside its label, so an admin tells
them apart (the review of the stack on 2026-11-28). An admin's row opens the agent's declaration: a waiting setup's Pair page,
and once paired its directories page, confirmed or not; an agent no setup
names opens its own page where the admin holds a grant on it, and its row
on the register where not. **The state word**, in this order: `retired`,
no plane's credential live; `in transition`; the load state where it is not
`unloaded`; the setup's step, `waiting for its appliance`, `paired`,
`declaring` once a model is picked or the placement kept, `confirmed`;
`unloaded`; `registered`. **A load state or a transition is said only
under a grant**, as the register page shows no agent's state (section
2.13): without one, the word comes from the register and the setup alone.
An agent's open alerts stand beside its word as a fail status under a grant,
since the open-alert count of the top row links here. A person who is not
an admin sees the agents they hold a grant on and no other, each opening its
own page, and no button. `GET /setup`, which was Declarations, the start
page, leads here.

**A refusal is drawn at its own status** (this document's election of
2026-11-13, for the operator's ruling by the merge). The page's htmx
configuration, one `htmx-config` meta in the frame and no script, swaps a
2xx or 3xx answer and 400, 401, 403, 404, 409 and 503, and leaves the
target as it stood on every other error, a fault (500) among them. So an
ask's refusal is drawn in the pane that asked it (section 2.13), and a
poll's in the pane it re-fetches: Run's panes and the agent page's
connectors answer an agent without a grant with a fragment saying so, at
404, rather than keep what they last drew. The status stays the truth: an
htmx answer is never 200 with a refusal inside it.
**`GET /` sends the browser on**: to `/sign-in` where the request names no
session that serves, and where it names one, to the Agents list, `/agents`,
for every person, an admin's Create new agent leading on from it (the
operator's words of 2026-11-27). **Every sign-in lands where `GET /` sends
its session**, a passkey's and a sign-in token's alike (the Planner's ruling
of 2026-11-25). It reads the session as any use does, and is a redirect
(`303 See Other`) and never a page of its own.

**Sign-in by passkey is name-first**, as built on 2026-10-09 (`/sign-in`): the person
gives their name, found by its canonical form, and answers a challenge for
their own passkeys alone; an unknown name, a disabled person and one holding
no passkey get one answer, the name's existence being all a name-first
sign-in tells. **The ceremony records the passkeys it challenged, by
credential ID to their own `pk-` identities**, and the finish uses that
mapping alone: the counter rule reads and writes the passkey by its
identity, the session opens naming it, and every audit of the attempt names
it. A passkey removed between the start and the finish (a reset) refuses the
sign-in as removed, a possible clone still audited against the challenged
identity; a credential re-enrolled meanwhile is a new row under a new
identity the ceremony never challenged, so nothing is counted or opened on
it. **The library verifies the assertion**, and a failed
signature is refused unaudited, proving no principal. **Then the counter
rule, in a transaction of its own committed before the session's opening**:
the stored passkey read under its row's lock, a nonzero returned counter not
greater than that fresh copy's refused as a possible cloned credential
(audited, the person by `passkey assertion`, nothing opened, the passkey left
standing), otherwise the assertion merged into the fresh copy and written
back, always where the returned counter is zero. **Then the session's
opening, in a transaction of its own**: the person checked again as enabled
and the passkey as standing under share locks, a bearer drawn under section
2.13's rule and stored as its digest, the session naming the person and the
passkey's `pk-` identity, the `__Host-` cookie set, audited by `passkey
assertion` on the passkey it began with, its first record before the write. A surface that finds no
session links to `/sign-in`. **A ceremony's state is held in the server's memory**, in the ceremony table
built with enrollment on 2026-10-08 (`src/passkeys.rs`): keyed by a ceremony
identity drawn as every bearer the server issues is, for at most five
minutes, used once, **with at most 64 ceremonies in flight**, a new one
beyond that refused, since a ceremony starts before anyone is authenticated
and an unbounded map would be a crash. A restart drops what is in flight.

**Sign-in by token**, as built on 2026-11-10 (`POST /sign-in/token`), is
served only where the config's `sign_in` names `token`, and is otherwise no
route at all: the sign-in page then carries a second pane, a plain form
taking the person's name and the sign-in token the host printed for them,
which needs no script. **One answer refuses every token that cannot sign
in**, unaudited, whether the token is unknown, expired, ended or another
person's, the name's canonical form not the token's person's, or the person
disabled: a wrong token proves no principal, as a failed signature does not,
and auditing it would let anyone fill the audit. **Then the session's
opening, in a transaction of its own**, its first record written before it
(the person, by `sign-in token`, on the person, the action `session open`):
the token ended `redeemed` by one conditional update that matches only a
token still live and unexpired, so of two redemptions at once one opens a
session and the other is refused; the person checked again as enabled under
a share lock and the name again as theirs; a bearer drawn under section
2.13's rule and stored as its digest; and the session naming the person,
the method `sign-in token` and no passkey, its outcome committed with it.
The browser is sent where `GET /` sends the session (`303 See Other`) with the
`__Host-` cookie set. **The session it opens is an ordinary session** in every other way:
the `Origin` check, the cookie, both limits, the grants and the audit of
everything done in it hold as for one a passkey opened.

**Before release, development runs with sign-in off.** The operator ruled on
2026-11-21, and again on 2026-11-24, that sign-in gets in the way while
Weaver Web itself is still being built. Where the config names a person in
`no_sign_in_as`, the server serves every browser request as that person, and
anyone who reaches the listener is that person. The member is unset by
default. Sign-in procedures are taken up closer to release, and what becomes
of this member is ruled then. **As built on 2026-11-24** (section 2.13 has
the reasons), the person is named by name or by `pe-` identity, and **every
browser request is served through one standing session**, with no cookie
read or set. The server opens it by the sign-in token's own path: the host's
`person sign-in-token` for that person, one minute long, issued under the
author `no_sign_in_as` and audited as the host's command is, then redeemed
and audited as the sign-in by token above redeems one, the session naming
the method `sign-in token` and no passkey. Its bearer is held in the
server's memory alone, so a restart drops it. Each use checks it as every
session is checked, and where it has ended (closed, its person disabled,
past the absolute limit, or idle) the next use opens another. Everything
past the gate stands as it is: the grants, the authors, the audit of what is
done, and the session a write is held to. **The config names `token` in
`sign_in`**, or is refused at load, as is an empty name. **The start refuses
a person who cannot stand**: a name no person holds, or a disabled person,
is refused where the store is first open, with the remedy named; a person
holding no grant passes, and is served and sees nothing. **A refusal while
the server runs is held by a read**: each opening first reads the person,
with no record, and runs no issue for a name no one holds or a disabled
person, so a person disabled while the server runs adds nothing to the audit
at each use and is served at the first use after an enable, the log carrying
one line per change of reason; a disable that lands between that read and
the issue's transaction writes the issue's one refused pair, once. **An
opening ends the person's other tokens**, by section 2.13's rules for the
sign-in token: their live enrollment token ends `revoked` and a sign-in
token the host printed for them ends `superseded`, and from the first
opening an admin's enrollment token is refused for them, so a passkey for
the standing person takes the host's `person token`, redeemed before the
next opening. **The lock covers the opening alone**: a use the held session
serves waits on no other, and two uses that find none serving open one
session between them. Sign-out and the sign-in page stand as they are while
the switch is on, and this act does not treat them.

**A session is not an authored row and takes no version.** Section 3.2's
ordering rule answers two engineers editing one declaration, and nobody edits
a session: its one writer, the surface, opens it once and closes it once, and
between the two writes only its last-used time, at most once a minute under
section 3's writer model, which no two writers can race. **Nor is it a
recorded row**, carrying no run and no position, which is why it stands here
after the indexes rather than in either half.

### 2.9 The plan

**A run row says what a run did and a staged experiment says what was registered, and
the matrix of `docs/project/sketch-ablation-matrix.md` needs a row for what an operator
is still composing.** One parent run, a set of arms, and a disposition for every
member of the tuple in every arm. **An arm that is never registered leaves no
staged experiment**, and without this row it would leave nothing at all, which is the
ablation's own throwaway problem read one level up: a plan an operator trimmed is a fact
about what was considered.

Each plan carries:

- **its identity**, spelled `pl-` per section 2's convention
- the parent run it ablates, which every arm branches from
- **the author**, per section 3.2, and **the row's version**, being an authored row like
  the three above it
- its arms, **each with an identity spelled `ar-` and a name the operator gives and may
  change**, and each of which becomes at most one staged experiment and holds a nullable
  reference to the one it became

Each entry of a plan carries:

- **its arm's identity**, which with the member below is its address, and not the plan's
  identity paired with the arm's name, since a name the operator relabels would carry a
  rename into every entry beneath it
- the member of the tuple it names
- **its disposition**, which is held or freed and is the entry's own, per the sketch's
  section 5
- the value where it is held, and the value set where it is freed, which registration
  freezes as section 5.4's sweep

**An entry carries a disposition and an arm carries a status, and the two are
different facts about different objects.** An entry that carried both could not say what
a freed entry in a queued arm is, which is both at once. The disposition is above and
the status is section 5.1's, per the paragraph this act adds there.

**An arm reaches its runs through its staged experiment and never directly**, per
section 2.5, which carries the runs it produced, one per value where the arm freed a
member. So an arm is never one run row.

**An arm frees at most one member and holds the rest, and an arm that frees none is
not a sweep.** Section 5.4 has a sweep name one member and its value set, so one freed
member is the ceiling and the staged experiment an arm registers carries it as the
swept member. **An arm that frees none registers a staged experiment with no swept
member and produces one run**, which is the ordinary point experiment and not a sweep of
one value, a phrase this section carried until the review of PR #534 and which read a
sweep onto a row that has none. **How many members an arm holds away from the parent
is not bounded here**: one is section 6's generated default and the matrix's interaction
arms move two or more on purpose, and section 5.2 says what a compound arm's
divergence is attributable to.

**An arm that moves no member at all is refused at authoring**, per section 5.3's
refusal of a sweep naming the parent's own value, read one level up: such an arm
declares the run the parent already is, and section 5.4 has the parent as the control
rather than as an arm.

**Declared and achieved are two facts landing at two times.** The entry carries what was
intended and keeps carrying it. The run row carries what ran, and where the two disagree
**the run row is right and the entry is a plan that did not survive contact**, which is
a reading worth having rather than a row to correct.

```graph
node: web-an-authored-identity-says-what-it-addresses
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-authored-identity-says-what-it-addresses

node: web-an-arm-registers-at-most-once
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-arm-registers-at-most-once

node: web-an-arm-frees-at-most-one-member
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-arm-frees-at-most-one-member

node: web-entry-states-the-value-its-disposition-names
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-entry-states-the-value-its-disposition-names
```

**Two of these three are the schema's and one is the write's**, which is why they land
at two acts. The bound on freed members and the entry's value are properties of a row,
so migration 0009 holds them and its watches perturb them. **Registering at most once is
a property of a transaction** - section 5.1 has the reference set only where it was null
and in one commit with the staged experiment - so the constraint 0009 builds is what
that write leans on and the record is claimed at the act that writes.

### 2.10 The refs

**A named reference from a person to a run, and the one thing this document takes from a
commit graph.** The ablation's runs are scaffolding by default: a batch that establishes
a bound produces arms whose value was to be measured once, and the schema should make
discarding them cheap rather than guard against it. **What must survive is what the
bound cites**, and a ref is how a run says so.

Each ref carries:

- **its identity**, spelled `rf-` per section 2's convention
- its name, which is the operator's word for why this run is kept
- the run it pins
- **the author**, per section 3.2, and **the row's version**
- when it was made

**A run reachable from no root is scaffolding**, which is what a sweep of the store may
discard, and the question of what to keep reduces to reachability rather than to
judgment exercised twice. An exemplar tag is a ref. A citation from a published bound is
a ref. **Nothing in this document deletes a run**, and this row exists so that a later
act which does can tell what it is deleting.

**A ref is not the only root, and reading it as the only one would discard work in
flight.** A plan names a parent run and a staged experiment names one too, and neither
is a ref, so a sweep rooted on refs alone would collect the parent of a plan an operator
is composing or of an arm already queued, and the queue would drain against a run that
had gone. **The roots are three**: a ref, the parent run of any plan, and the parent run
of any staged experiment that has not returned, per section 5.1's five. A plan the
operator discards stops being a root by being discarded, which is the same reachability
answering both questions.

**A ref names a run and never a plan or an arm.** A bound cites what ran, and an arm
that was registered and never queued has nothing to pin, which section 5.1's
registration already records without a ref's help.

### 2.11 The batch

**Registering freezes an arm and queueing runs it, and the order it runs in is
neither the plan's nor the runner's.** Section 5.1 already has those as two acts.
This row is what the second one writes: an ordered list of staged experiments handed
to a runner together.

Each batch carries:

- **the author**, per section 3.2, and **the row's version**
- when it was composed

Each entry of a batch carries:

- its batch and its **position**, which are its address together
- the staged experiment it queues

**The order is authored and is not a property of the plan.** Section 2.9's arms are
generated from the closed tuple space rather than placed by an operator, so their
order carries no intent and a batch that ran them in it would be running them in the
generator's order. The operator's intent arrives when they choose what to run, which
is queueing, so that is where the order is recorded. **Ruled 2026-09-11.**

**A batch spans more than one parent run.** A staged experiment carries its own
parent per section 2.5, so a set of them may come from several plans and several
agents, and nothing here constrains them to one. That is the whole reason this is a
row rather than a flag on a plan.

**So a batch is a scheduling unit and not a comparison unit.** Section 5.4 has the
parent as the control arm for its own matrix, and a batch holding arms of two parents
holds two controls. A reader who compared across a batch would be reading two
baselines as one, which is the error this paragraph exists to forbid rather than to
repair later.

**The position is a member and not a timestamp.** A clock looks sufficient and is
not: `now()` is the transaction's, so arms queued in one gesture share a value and
carry no order at all, which is the same tie section 2.7's ingest order was rebuilt
around after PR #540. A position that a re-queue does not disturb is a number the
author supplies.

**The word is taken and this row does not take it back.** The sketch's section 6 uses
"batch composition" for the co-resident sequences a run is drawn alongside, which is a
member of the tuple and not this. **Nothing here is that**, and a later act that finds
the collision costly renames this row rather than that field, the tuple's vocabulary
being the older of the two.

```graph
node: web-a-batch-orders-what-it-queues
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-batch-orders-what-it-queues
```

**This row has no migration yet.** It is stated here because section 5.1's two acts
already implied it and nothing wrote it down, and because the interface that queues is
act 4's and act 5's at issue #434. The act that builds the queueing gesture builds the
table, and its assertion above gets its instrument there.

### 2.12 The registered agent

**The register of agents, which is not what section 1's tree calls the
registry.** That entry names the whole store, every table and the reads over
them, and the word stood there before any agent was registered here. This
section is the one table that holds agents, and the operator's word for it on
2026-10-01 was the registry too, so the two readings are told apart here
rather than left to collide: the store is the registry, this row is the
register of agents, and section 8's verbs are the register verbs.

**It exists because the server serves many agents at once and must tell them
apart positively.** Per the operator's ruling of 2026-10-01, a row says which
agent this is, where it runs and what it declared, and the two credentials of
section 8 are bound to it, so that a connection is an agent's connection and
never a bare socket's. Each row carries:

- **the agent's identity, `ag-` and sixteen hex**, generated here under the
  convention this section opens with, since the row is authored here and the
  name is not the key, for the reason section 2.9's arm gives
- **the agent's name**, the name admin knows it by on its box, which is what
  every verb of section 7.2 takes
- **the box it reports from**, as registered or as an appliance's pairing claimed it,
  **and the address the server observed** its connectors connecting from, with its date.
  The two are kept apart because one is a claim the operator made at registration or the
  box made at its pairing and the other is a fact the listener saw. **A row keeps every
  box it has held as history**, on this document's election of 2026-11-17: the box's
  claim, when it began and ended, and which credentials it held, so the record shows
  each machine the agent ran on (section 8.2)
- **the declared tuple as the agent's side reported it, and when**, kept
  exactly as its source gave it: the `load` member of a `show` answer,
  which is admin's word, or the payload of the load event the trace
  carries, which is the agent's own record, per section 7.2. **It is
  opaque**: the two sources give different shapes and stay so, per
  `toddwbucy/WeaverAgent#59`, so the row's shape differs by source, which
  the tuple's source member below records (migration `0012`), and nothing compares
  it with a run. **The run's tuple of section 2.2 is the compared one**, written only
  by ingest, and the two are not the same thing. Nothing on the data plane
  may fill it, per section 8. **The agent page reads it by its source**
  (section 2.13, as built on 2026-11-13): `show`'s facts or a load event's
  payload, of either shape the agent authors, each member read by its
  presence and set beside the same member of the declaration saved under
  the agent's name. That is a definition set beside a definition, never a
  run's progress
- **the two credentials**, each as the fingerprint of its client certificate
  and never the key, each with its plane, gate or admin, its state, live or
  revoked, and the date the state was set. Registration mints them (section
  8), and for an appliance its enrollment signs the admin plane's over a
  public half made inside it (section 8.2). **The gate plane of an enrolled
  appliance is not enrolled** until the loop's install enrolls gate-con
  (section 8.2): its state reads `none`, it holds no fingerprint and no
  authority, it is neither live nor revoked, and no verb revokes or rotates
  it, each refused `not_enrolled`; retiring the row leaves it `none`.
  Migration `0033` carries the state, since a migration that has run is
  never edited. **The one write that moves it to `live`** is the console's
  signing of gate-con's request after the agent's first loop install
  (section 8.2), which writes the gate's fingerprint and authority with it.
  Gate-con's own steps on the box are weaver-admin's two root lines, which
  admin-con asks as `gate_request` and `gate_adopt` among the last acts of
  the loop's install, on the operator's ruling of 2026-11-30
  (`weaver-admin-operator-contract` section 8.11, at WeaverAgent
  `d18e1ec2`, the merge of #699). The posture is section 2.8's
  digest rule applied to a certificate: a read of this table is not a set of
  credentials anyone can present
- **each connector's link state**, connected or not, with the date it last
  changed, which is what a surface renders where the agent is not present:
  the plane that is missing, per section 8. **It is the listener's word
  about its own connections and is therefore reset when the listener
  starts**: a persisted flag outlives the process that set it, so a server
  that died with both planes connected would otherwise restart reading both
  connected with no socket behind either, and the heartbeat cannot clear
  what no connection holds. Section 8 states the reset, and it binds every
  link-state write to the connection it describes, so a stale teardown
  cannot mark a plane missing after its replacement was admitted. **A row
  an appliance's pairing wrote reads "paired, setup running" until
  admin-con's service is first admitted**, on this document's elections of
  2026-11-17 and 2026-11-25, so a box in setup never shows as not present:
  the setup connection counts for nothing in presence and admin-con's
  service starts once the setup script has adopted its config (section
  8.2). It carries its status as every label does, healthy states included
  (section 6.2): `ok` while the setup runs, and once the service is admitted
  "admin alone" while the gate plane is not enrolled (section 8), then the
  row's presence of section 8, each with its own healthy and fault forms
- **the trace door's state**, open or closed, with the date it last
  changed: admin-con's word at admission, in its hello, and at every change
  after, in a frame on the live connection, each write bound to the
  connection that reports it like a link-state write, per section 7.2. The relay runs
  only while the agent runs, so a closed door beside an `unloaded` load
  state is the normal state, and a closed door while a run stands is shown
  for the operator to read and is never a fault this crate raises. The door
  never gates a verb. **Trace events the agent writes while the door is
  closed write no member of the row**: they are replayed at the next
  opening, per section 7.2. Verb answers during that interval land at
  receipt, as section 7.2 says, so a `show` asked while the door is closed
  still refreshes the tuple and the load state. Its columns are written at
  admission from the hello and at every change from admin-con's `door`
  frame (migration `0013`)
- **the load state, with its date**, which is section 7.2's rule restated at
  the row: the state is what `show` last answered, admin's word, or what the
  trace last carried, the agent's own record (a load, an unload, or a turn's
  start as `active` and its close as `idle`), never an inference from a
  socket's existence, and never fresher than its date says. **An unclean
  stop writes no `unload`**, and the trace writer's queued tail can be lost
  with it, per `toddwbucy/WeaverAgent#59`, so a state from an event can
  outlive the process: a turn's start and close keep it no older than the
  agent's last turn, and the full answer, the reset event of
  `toddwbucy/WeaverAgent#58`, is owed until that lands. **Every close of
  the trace door asks `show`** where the ceiling grants it (section 7.2),
  so a run's end is read by admin's word however it came, and while a
  state by event stands under a door that closed at or after it, the agent
  page says so (section 2.13)
- **which source each of the tuple and the load state stands on**, one
  source per member, a `show` answer or a live trace event, each dated with
  its member. The load state's source lets a surface say a state is
  unconfirmed since the last admission where the agent's ceiling grants no
  `show`, per section 7.2. **The tuple's source says which shape the opaque
  tuple has**, so it moves only with the tuple: a turn's start or close
  moves the load state and its source and leaves the tuple and its source
  as they were (migration `0012`)
- **the ceiling admin-con declared**, the verbs the weaver-admin service's
  `grants` answer names for it as its hello named them, with the date, per section 8. It is the box's word
  about itself and an upper bound, never a grant, and this copy is what
  surfaces read: the server authorizes against the live connection's own,
  per section 8
- **the run's constituents as the last `show` named them**, by process id,
  with that answer's date, per section 8: a fact for the operator and for
  the install's one-time check after the first load (section 8.1), which drives no behaviour of
  admin-con's. A `show` that names none writes none, so the member reads
  null where no run holds the agent's run lock, dated still (migration
  `0013`)
- **a transition standing beside the last state**, the date a `show`
  answering `in_transition` was seen (migration `0021`), its constituents
  in the member above. **`in_transition` claims no state**: the load state,
  its source, the tuple and its source are kept as they were, and the
  transition is recorded beside them; **only a lifecycle state ends it**, a
  `show` answering `state` or a live load or unload event. A turn's start
  or close moves the load state and keeps the transition, neither set nor
  cleared: it says where the turn stands, not that the invocation holding
  the agent ended, a graceful unload waiting for a turn (S3) among them. A transition
  takes the load's arrival sequence and leaves its state, so it stands only
  over states older than itself and the next state, newer by the same
  sequence, ends it. The surfaces say it as it is: with no constituents,
  another command is in progress; with them, the processes still stand, a
  run starting or ending or an ended run's processes still being ended,
  which the wire does not tell apart, so the page names both and picks
  neither, and never says loading. **A transition raises no alert**: it is
  state and not a failure, and a stuck one is the operator's to judge from
  the page and the trace

**It is an authored row and takes section 3.2's members.** Registration is a
write the operator makes, so the row carries the author member and the
store's version like sections 2.3, 2.4, 2.5, 2.9 and 2.10, and an edit to
what registration authored is ordered on the version like any edit. **The
edits the register permits are a credential's state and, through one write
alone, the box, and never the name**: admin knows the agent by that name on
its box and both connectors' configs carry it, so a renamed row would refuse
its own connectors at the hello of section 8, and a different name is a
different registration. **At most one row per box and name holds live
credentials**, held at the schema by a partial unique index over the rows
whose credentials are live, so one physical agent cannot be registered twice
into two rows with independent credentials; re-registering a live pair
retires the previous row by revoking its credentials in the same act, and an
appliance's pairing that names a live pair is refused instead (section 8.2).
**A row's box changes only through the replace-box write of section 8.2**,
one audited write after the fingerprint and the code, on this document's
election of 2026-11-17, which keeps the box the row held, and the schema
refuses any other write that moves it. **A row holding no
live credential is retired, and never live again**: an admin retires one
through the server by revoking every live plane in one write, **a rotation
refuses one, the host's `rotate` as the web's**, read under the row's lock
inside the rotation's transaction, and the agent comes back only as a new
registration, a new row with a new identity. The host's recovery of a
replacement row's staged pair, asked by the retired row's identity,
publishes a pair already committed to the replacement and revives nothing.

```graph
node: web-one-live-row-per-box-and-name
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-one-live-row-per-box-and-name
```

**What the link observes is not an edit.** The observed address, the link states, the ceiling, the tuple, the load state
and the source those two stand on are facts the listener and the agent's side reported, and the link writes them as it
learns them, each with its own date, so a reader can tell when the server
last knew each one. **Observations are ordered on the server's own arrival
sequence and never on their source date.** The sequence has two members
ordered lexicographically: the listener's epoch, a counter the server
persists and increments once at every listener start, and the arrival
number within that epoch, which the listener assigns to every observation
in the order it arrived over the link. A member takes the observation with
the higher sequence, and an observation from a later epoch always orders
above one from an earlier, so a restarted server's first `show` answer
supersedes whatever the last process left and nothing persisted is reset.
A process-local counter alone would begin below the sequences already on
the row after a restart and reject every new observation until it caught
up. The epoch is the server's own and is written once per start, in the
same act as the startup reset of section 8. The source date stays on the
row for display and decides nothing, because the server's own epoch and
counter cannot step backward or collide and a date from the box can do
both. **A gap named 2026-10-01 by the act that built the listener**: a
trace event carries its own time, the harness's `wall_ms` on a clock that
is not monotonic, and the row takes it as the event's date, but admin's
`show` answers carry none, so for those the date stored is the server's
receipt and not admin's until the answer carries one, which
`toddwbucy/WeaverAgent#52` asks. **A replayed event never writes a
member of this row at all**: every event admin-con relays from behind the
file's tail, at a reconnection or a backfill, is marked as replayed on the
link per section 7.2 and feeds the server's live window and nothing else.
The tuple and the load state are written only by `show` answers and by
events relayed live, which the arrival sequence orders, and the arrival
sequence carries the source's own order because admin-con sends
everything on its connection as one ordered stream, per section 7.2, so a
`show` answer can never overtake a lifecycle event that followed it. A rule
that
only kept replayed events behind what this process observed would still
let a backfilled load event after a restart overwrite the state a newer
`show` answer had set before it, which is why the rule is absolute rather
than ordered. **And on every admission of an admin-con connection whose
door is open, and at every later opening of the door, the server first
fixes the replay boundary and then, where the agent's ceiling grants
`show`, asks `show` for that row**, per section 7.2's rule for the door. An
admission whose door is closed carries no boundary and is admitted with the
replay ended at once; where the ceiling grants `show` it is still asked,
and its answer lands at receipt. Where the door is open:
the boundary is the file position admin-con reports as its tail at that
moment, every event beyond it is live and every event behind it is
replayed, "beyond" and "behind" read as section 7.2's sentence on a
position fixes them, and `show`'s answer, taken after the boundary, is admin's word
from after it, so a change before the boundary is in the answer and a
change after it arrives as a live event. Asked before the boundary, a load
or unload landing between the answer and the boundary would be classified
replayed and could never reach the row. So where `show` is granted the
row's tuple and load state are admin's current word at the moment the
window reopens rather than whatever the last process left; where it is not,
they stand on the last live event, and the row names that source and its
date until the next one arrives. Section 8's startup reset is excepted from the ordering: it
is the listener's own act on its own state and lands unconditionally. They are observations rather than the operator's
authorship, which is why each carries its date in the row rather than riding
the row's version.

**The row keeps which loop ran at its last load** (migration `0043`, the
loop page's act of 2026-11-26): **written wherever the tuple is written with
a load** (the Planner's ruling of 2026-11-26), from a live load event's
`composer` or from a `show` answer's `load.composer`, read by one allow-list
(`store::loop_text::loop_ran_of`) into one member, `loop_ran`, with its
date. `show`'s `composer` carries the same three members as the event's,
`binary`, `file` and `sha256`, filled from the run's own loop identity, the
one its load event names, `file` a path there and a string in the event and
both JSON strings (the dated copy, `src/declaration/reported-5ec7ecf8.md`). A `composer` holding
`file` holds the wire file's digest in `sha256`, 64 lowercase hex, the one
the runner sent and the relay accepted, and the member keeps that digest; a
`composer` holding no `file` is the compiled loop, `{binary: "worker"}`,
and the member reads `compiled`. The form is the Planner's ruling of
2026-11-26 to the agent's side, and both members are in the trace's
vocabulary as built (`weaver-harness-loop-contract` section 6). **A load
whose `composer` is absent, or holds `file` with no digest of that shape,
clears the member and writes the date**, so the row says the last load named
no loop it reads; nothing guesses the compiled loop from a silence, and no
older load's loop stands for a newer load. **A tuple cleared or kept leaves
the member**: an unload, or a `show` answering with no `load` (the agent at
rest), says nothing of the last load's loop. It is written in the tuple's own
write, under the same arrival sequence, so a replayed or older observation
never moves it. Without `show`, a reload whose connection dropped while the
model loaded would land its load event replayed, which writes nothing, and
`show` would move the tuple to the new load with the member left on the
older one. **The date is a live load event's always, and a `show`'s only where
it changes the member** (the Planner's decision of 2026-11-26), an empty
member included, or where the row holds no date yet: a `show`'s date is its
arrival, so a connection opening a day after the load would otherwise date a
load that did not run that day. A load the server never saw as an event, of
the same loop as before, leaves the date.

**The row holds no key material and no path of the agent's own.** The server
holds fingerprints and the agent's box holds keys, per section 8, and the box
is named by the name the operator registered rather than by a host or a path
the repository would have to carry, which is the publish boundary every
document here stands under.

### 2.13 Identity and access

**Who may act on an agent, chartered 2026-10-02 at the level the store needs
and without electing the mechanism.** Per the operator's rulings of that
date every verb asked of a registered agent passes three gates, section 8
names them, and the first is this crate's: a person authenticated to the
server, holding a role on the agent, may ask a verb or place a turn that
role permits. **A turn is an action like a verb**: it prompts the agent, and
an agent with tools can act on its box, so placing one needs a grant as much
as `stop` does; it passes this section's gate and then the gate's own
admission, per section 8. The register verbs act on the server and not on an agent, and take the path the
last item below states. How people authenticate and what
the roles are called were section 10's open elections, and the operator
closed both on 2026-10-07: **people authenticate by passkey (WebAuthn) and
by nothing else**, and the roles are the ones the item below names. **The
operator relaxed the first for the pre-release stage on 2026-11-10**: a
sign-in token the host issues is a second method where the server's config
admits it, and the passkey stays the method a config naming none admits;
the sign-in token's item below states the ruling, its reasons and what
release decides. **This
section charters identity and access at the level the store needs, and no
further**: the act that builds it, act 11, owed its full design before any
code, including a threat model of the person, the session, enrollment and
recovery. That design is `docs/project/design-2026-10-07-iam.md`, which
holds the threat model and the measurements the choices rest on; the rules
it decides are stated here and in section 2.8, and the reasons are there.

- **The person**: an identity authenticated to the server, whose session,
  section 2.8, carries the person, the method that opened it and, where a
  passkey opened it, that passkey. A person row
  carries its own identity under the convention section 2 opens with, the
  name it is known by, and whatever the authentication mechanism keeps,
  never a secret in the clear, which is section 2.8's digest rule carried to
  the person. Section 3.2's author member takes its value from the
  session's person's identity, the surfaces rendering the person's current
  name. **The person authenticates by a passkey, or by a sign-in token where
  the server's config admits one, and by nothing else**:
  no password, no second factor and no external identity provider, the
  relying party's identity and origin coming from the server's config and
  never from the repository. **The browser's listener serves TLS before any
  passkey is enrolled**, WebAuthn running only in a secure context and a
  relying party's identity being a domain and never an address, and **the
  server refuses to start, where passkeys are on, on the faults the design's
  section 3 lists and on nothing beyond them**: the relying party
  missing or an address, or not its domain's ASCII serialization (refused
  rather than normalized, as the origin is, naming the form to configure),
  an origin that is not a serialized origin, not
  `https` (bar `http` on `localhost`) or not under the relying party, a
  certificate and key that are missing, do not load or do not pair, or a
  certificate not valid for the origin's host or not valid at the clock at
  start, nothing being promised about its expiry while the server runs. Any
  other fault of the configuration, a public suffix as the relying party's
  identity or a certificate unfit for server authentication among them,
  shows at the first connection or ceremony as the browser's failure, which
  the server logs. **The listener's own refusals, the origin's and the
  certificate's, hold wherever an origin or a certificate is configured**,
  passkeys on or not: with a certificate and key the listener serves TLS
  alone and no plain listener beside it, and without them plain HTTP, which
  only an absent origin or `http://localhost` admits; a certificate with no
  origin has its pair and its period checked, its name check waiting for an
  origin. **The TLS handshakes in flight are capped at 256**, each bounded at
  ten seconds, and a connection past the cap waits in the kernel's backlog
  for a permit rather than in memory, so the memory held before a byte is
  authenticated is bounded whatever a client opens; denial of service stays
  out of scope, as with the ceremonies' cap. **A handshake a client ends
  with a certificate alert is logged at warn**, naming the alert, being the
  browser's refusal the design promises the server logs, and at most once a
  minute with a count of those not logged, since any client can send one;
  every other failed handshake is a scanner's noise, logged at debug. **The
  origin is parsed by the WHATWG URL Standard**, as a browser parses one,
  and must equal its origin's ASCII serialization, the browser's own
  algorithm, so no rule of the standard is approximated by hand. HSTS and a
  redirect from plain to TLS are not built. The ceremonies are the library the design's section 2 measured,
  `webauthn-rs` 0.5, **carried by the server binary alone**: the `passkeys`
  cargo feature, on by default, carries it and its OpenSSL, the server binary
  requires it, and the connectors are built for agent boxes without it
  (`--no-default-features`), their dependency graph then holding no
  `openssl-sys` at all; measured on 2026-10-08, `ldd` finds no `libcrypto` in
  either connector under that build or the default one, where the linker
  drops the library the connectors never call. The browser's half is one
  vendored module doing the two ceremonies and nothing else, under 4 KiB and
  served from the surfaces' own asset route, and **the surfaces answer with
  `Content-Security-Policy: script-src 'self'`**, carrying no inline script
  or inline handler, every script a file of the binary's (htmx, the passkey
  module and the trace module of the live view below);
  measured on 2026-10-08, htmx's own `hx-get` and `hx-post` hold under it in
  Chromium 153 and Firefox 156, its evaluating attributes (`hx-on`) being
  what no surface may use while it stands. **A person's name is
  unique among persons in one canonical form**, Unicode's compatibility
  caseless form of the name trimmed of surrounding white space, since
  sign-in finds the person by it: checked at enrollment and at rename under
  the exclusion below, and a name whose form another person's already has is
  refused. **A person is named by their identity only in its whole shape**,
  `pe-` and sixteen hex, and by name otherwise, and **no name takes that
  shape**, so no name shadows the person whose identity it spells. **A credential ID belongs to one passkey of one person**: unique
  across every person's passkeys in the store, and a registration whose ID is
  already held, by anyone, the registering person included, is refused
  atomically at its insert. **A counter that did not rise refuses the
  assertion, for every assertion the server verifies**, the sign-in, the
  fresh assertion that authorizes adding a passkey, and any later one alike:
  where the returned signature counter or the stored one is nonzero, a
  returned one not greater than the stored one authorizes nothing, opening
  no session and adding no passkey, and is audited as a possible cloned
  credential, the passkey staying enrolled so a clone cannot lock its owner
  out. **After every assertion the stored passkey is updated by one locked
  read, merge and write**, in a transaction of its own that commits before
  the authorized action's begins, an action that then fails leaving it
  updated, since the authenticator did advance: the stored passkey is read
  under its row's lock; where the returned counter is nonzero and not
  greater than that fresh copy's, the assertion is refused, which is the
  refusal of a concurrent use; otherwise the library's update of the
  credential (its counter, backup state and backup eligibility) is applied
  to that fresh copy and written back, always where the returned counter is
  zero, as synced passkeys report, two concurrent assertions of such a
  passkey both succeeding. So concurrent assertions serialize on the row,
  each merging into the other's result, and none erases another's update. **A person may hold
  several passkeys**: adding one takes a fresh assertion with a passkey the
  person already holds, so a session alone never adds one. **The assertion
  and the registration are two ceremonies, bound by a one-time add grant**:
  the verified assertion yields a grant held with the ceremonies, bound to
  that session and that person, expiring within the ceremony's five minutes
  and counting toward its cap, and the registration requires and consumes it
  at its start, a failed registration consuming it too, so one assertion
  serves one registration from the session that made it. A person removes
  any of their own passkeys but the last, the count taken under the
  exclusion below so two concurrent removals of the last two cannot both
  land, and every session opened with the removed passkey ends at its next
  use. **As built on 2026-10-09** (`/passkeys`): the page lists the
  session's person's own passkeys alone, which one opened this session, and
  their labels; the fresh assertion records its challenged passkeys by
  their own identities as sign-in does, falls under the counter rule, and
  is audited by `passkey assertion` on the asserting passkey; the addition
  is audited by `passkey assertion` on the new passkey, its insert under the
  exclusion refusing a credential ID held by anyone; a removal is audited
  by `session`. **The person row is authored
  through section 3.2, and its writes split three ways**: enrolling,
  disabling, enabling again or renaming a person is written by a holder of
  the server-wide admin grant, an enable under the same rules as a disable;
  the bootstrap person, the first admin, is written by the host
  principal below; and a person may write only their own authentication
  material on their own row, enrolling or removing their own passkeys, and
  never their name, their state or their grants, so an admin writes no
  other part of their own row either.
  Every one of those writes is audited as a verb is. **As built on
  2026-10-09** (`/admin/persons`): the page, for a session whose person
  holds a live admin grant and is enabled, lists every person, enabled or
  not, whether they hold a passkey, whether a token is outstanding and
  whether they hold the admin grant, and nothing of an agent; it offers no
  write on the admin's own row. Each write is a form's post under the
  `Origin` check, audited with the admin as principal by `session` and the
  person as target, its action `person enroll`, `person token`, `person
  disable`, `person enable` or `person rename`, its first record before and
  its outcome after; a session whose person holds no live admin grant is
  refused at the page and, at a write, with one record carrying the refusal;
  an admin's write to their own row is refused before any record. **Every
  admin write, here and on the grants page below, takes one order.** (1)
  **Parse**: every identity it submits is parsed into its exact shape at
  the surface's boundary, and a role's name into a name's, as at a
  passkey's removal too; a malformed one is refused as the ask's fault and
  recorded nowhere, so a request's text never becomes an audit target, and
  the audit, which checks every target by its kind, never turns a
  malformed ask into the server's failure. (2) **The first gate**: a
  session whose person holds no live admin grant is refused with one
  record carrying the refusal, **before any reference is looked up**, so a
  non-admin learns nothing of which persons, agents, grants or roles
  exist: this is why such a refusal names a reference unresolved, and why
  it answers alike for a known reference and an unknown one. (3)
  **Resolve**: every reference the write names is resolved for the admin
  by the store, the person, the role, the agent and the grant; an unknown
  one is answered as not found and a role whose scope disagrees with the
  agent named or not as the ask's fault, each recorded nowhere, and the
  own-row and self-change rules are refused here too. (4) **The audited
  write**: its first record, the write in its transaction, which
  re-checks under its locks the authority and **every fact step three
  resolved**, since step three read them before the lock, and mints or
  writes anything only once they pass, and **its `ok` outcome, written in
  the same transaction, so the effect and its outcome commit together or
  not at all**. **Where the commit's answer is lost, the write reads back
  that one record, once its transaction has ended**: the act holds a
  transaction-level advisory lock keyed by its own first record from
  before its COMMIT is sent until the COMMIT ends (the two-key form, under
  a class of its own beside the identity exclusion's, the listener's and
  the authority's keys), and the read-back takes the same lock on a fresh
  connection before it reads, so a backend still completing the COMMIT is
  waited for. An `ok` outcome answering its first record then stands, and
  the write answers its success; none, and it failed, its `failed` outcome
  written after. **The wait is bounded at thirty seconds**, far past any
  commit and short of a browser's patience; past it the act's fate is
  unknown, answered as the server's failure with no outcome written, so a
  later read of the audit, once the original transaction ends, settles
  it. A `failed` outcome written there would not stand beside the `ok`
  its commit writes, the one-outcome index refusing it once the commit
  lands, but the write would wait on the original until then and record
  an error; leaving it unwritten spares both. An error may come after PostgreSQL applied the commit, and
  an act that landed recorded as failed could never be put right, a retry
  meeting step three's refusal; and reading back the act's effect instead
  would read state a later act may already have overwritten (a rotation
  over a revocation, another admin's edit past the version), where the
  audit is append-only and its record cannot be.
  **Step four runs in a task the request cannot cancel** (#150), from its
  first record through its outcome and, for a register or a rotation, the
  hand-over of its two client configs, and for a pull's cancel, the puller's
  signal, as a person's ask runs (below) and as an entry runs (section 8.2).
  The request awaits what the task answers, so a closed tab or a proxy's
  timeout leaves no first record without its outcome, save one its bound cut
  short (below), or one whose COMMIT's answer was lost and could not be read
  back (above). The refusals of steps
  one to three stay in the request's own future, where a dropped request loses
  at most one refusal record and no act. What an answer carries past its
  commit, a token or a hand-over's handles, goes with a request dropped before
  it is read, and the admin's remedy stands: another token, which supersedes
  the first, or a rotation. Of the writes that take this order, an alert's
  acknowledgement (section 2.14) alone is not run so, filed with a person's
  own writes to their passkeys and sessions as #159.
  **Step four is bounded from its place until its COMMIT is sent, by the
  silence bound** (section 8), as a person's ask is (below), and as section
  7.2 bounds a committing write: never polled at or past its deadline while
  its COMMIT has not gone out, so a COMMIT not sent by then is never sent. A
  step still short of its COMMIT at the deadline, waiting on the pool, the
  identity exclusion, a row's lock or the store's answer to an earlier
  statement, is dropped where it stands. Its transaction never commits, and
  the request is answered 503, saying the write was not made, which is then
  true. No outcome is sent past the deadline, so its first record stands
  with none, as a crash leaves one, save a `failed` outcome whose own
  statement went out before the deadline and answers after it, one
  statement's flight (section 10), beside a 503 that is still true. The
  connection a dropped step held goes
  back to the pool once the statement it had in flight answers, so a step
  dropped while it waits for the exclusion holds its connection until the
  exclusion is let go (#162). The COMMIT is marked sent in the poll that
  writes it, never after: the act's last statement has answered, so the
  store's client writes the COMMIT in that poll, entered before the
  deadline, or one turn of the scheduler later where the socket's write
  yields, inside the same flight. **Once its COMMIT is sent the step runs to
  its end**, its deadline read no more: the COMMIT's answer and the read-back of
  a lost one (`store::commit`), then what the write owes the admin after its
  commit, the token shown once, the two configs held for the hand-over and
  the puller's signal of a cancel. So a write that may have landed is never
  answered as not made, and nothing it owes is dropped at the deadline. A
  COMMIT whose answer never comes, on a connection that never fails, holds
  the step and its request, the one statement's flight section 10 holds
  open. A dropped request's write then lands at most one bound after its
  place, its COMMIT's flight aside, so a retry or a removal made past the
  bound is never undone by it. A write that carries no version (a token, a
  register, a rotation, a grant add and a key add) can still land after a
  retry or a removal made inside the bound. The bound narrows that window,
  and #161 closes it. Step four runs in a task of its own, which a graceful
  shutdown does not wait for once its request has gone: the shutdown drops
  it where it stands, as a crash would (#162).
  Each write
  lands in one transaction under the exclusion below that first re-checks
  its authority, the session standing and its person still holding a live
  admin grant, and a disable, an enable and a rename carry the version the
  page read, refusing on a stale one. An enrollment's token, and a token
  issued, is shown once, in the write's answer and under `Cache-Control:
  no-store`, never in a URL or a log, and lives the config's
  `enrollment_token_hours`. **A person's first
  credential comes by a one-time enrollment token**, neutral to the
  mechanism: an admin, or the host principal for the bootstrap, issues a
  single-use, expiring token bound to one person row, **living 24 hours by
  default, configurable and never more than seven days**, **and only for a
  person row with no authentication material**: redemption refuses if
  material has appeared on the row since, so a token can never replace a
  credential, which would let an admin take a person over. **Every bearer the
  server issues, the session bearer, the enrollment token, the sign-in token
  and the ceremony identity alike, is 32 bytes from the operating system's cryptographic
  random source**, never derived from a counter, a time or a row identity. **Every token
  the console issues is kept as its digest, and the Hugging Face token is the stated
  exception**, the one credential the console presents outward rather than checks,
  which a digest cannot serve, so it is sealed (section 2.15). **A lost passkey is
  recovered by another passkey the person holds, or by the host reset**: a host command
  that, in one write under the exclusion below, clears the person's passkeys and issues
  an enrollment token, so the token still goes to a row with no credential. **It writes
  no session**, the session being the surface's alone under section 3: each session
  opened with a cleared passkey ends at its next use, as one whose passkey is removed
  does, and an open live view at its next 15-second re-check. **There is no admin
  reset**, which would be the takeover this rule exists to prevent, so no
  token is ever issued for a row that holds a passkey. It is held on that
  person row, only as a digest beside its expiry, under section 2.8's rule, and it is consumed by that person's first
  write of authentication material, which is the one write a person makes
  before they have authenticated otherwise. **A valid token authenticates the
  person it is bound to, for that one write and nothing else**: the
  redemption is attributed to that person, who is its principal, and its
  audit record notes that the authentication was the token. No fourth
  principal stands behind it; the token is how the person proved who they
  are, once. Issuing a token is an identity write like
  any other, audited and taken under the exclusion below. **A disabled person
  acts on nothing**: every authenticated operation checks that its person is
  enabled, so a disabled person's open sessions authorize nothing, and the
  disable writes no session: the surface closes such a session at its next
  use, as the session's own writer under section 3. Disabling a person does
  revoke their outstanding enrollment tokens and sign-in tokens in the same
  write, under the same exclusion, the tokens being part of the person row,
  each ending `revoked`. Redeeming a token
  checks that its person is enabled too, so a token issued before a disable
  can never land a credential on a disabled row. **Redemption, as built on
  2026-10-08**: the page `/enroll` takes the token pasted, never in a URL;
  its options endpoint checks the token (unexpired, not ended, its person
  enabled and holding no passkey) and starts a registration ceremony; its
  finish verifies the registration, writes the first audit record (the
  person, by enrollment token, on the passkey by its `pk-` identity), and in
  one transaction under the exclusion checks the token again, refuses a
  credential ID already held, inserts the passkey and ends the token
  `redeemed`. **It opens no session**: the person signs in with the passkey
  afterwards.
- **The sign-in token, a second method for the pre-release stage, by the
  operator's ruling of 2026-11-10.** In his words: "the passkey should be
  optional not manditory at this stage. we can always tighten this stuff up
  before release". Earlier the same evening: "I already have way too many
  ways to log into way to many ... services ai WILL NOT STAND TO ADD
  ANOTHER." **The reasons.** The ruling reads with his standing statement
  that WeaverWeb is "the operator's console at the same abstraction level as
  a Proxmox console, and never faces the public". A console of that kind is
  reached by the people who run the machines it manages, from the network
  they run, and its trust root is already the host: whoever holds a shell on
  the server's host writes any grant, as the host's item below says. And the
  passkey did not carry a person through sign-in when it was tried on
  2026-11-10: a password manager extension answered enrollment's `create`
  and a passkey was stored, three times, and at sign-in the extension never
  offered the credential and the browser fell through to its cross-device
  prompt, so no session opened. A method whose trust root is the host's adds
  no new root and nothing for a person to remember, and lets the work on an
  agent's lifecycle go on while the passkey's path is settled. **What it
  is**:
  - **Selected by the server's config**: `sign_in` lists the methods the
    server admits, `passkey` and `token`, and is `["passkey"]` where the
    config names none, so a server configured as before behaves as before:
    the sign-in page byte for byte, no route for the token, and the token's
    host command refusing. A list that is empty or names a method twice is
    refused at load. A config naming `token` alone serves no sign-in by
    passkey, while enrollment and a person's passkeys stay served.
  - **Issued by the host alone**, by `person sign-in-token <person>`, for a
    named person who is enabled, holding passkeys or not, and refused before
    any record where the config does not name `token`. **No surface issues
    one**: an admin able to issue a sign-in token could sign in as any
    person, the takeover the enrollment token's rule above exists to
    prevent, and the host is already trusted with every grant.
  - **A bearer like the others**: 32 bytes under the rule above, printed
    once in the command's answer and held only as its digest beside its
    expiry, **living ten minutes by default** (`--minutes`) **and never more
    than an hour**, the store refusing a row past it, since a token is
    redeemed by the person standing at the host's side and a short life
    leaves a lost one little time; **one live per person**, a new one ending
    the earlier `superseded`; ended `redeemed` at its one use, `revoked` by a
    disable, and `reset` by the host reset, so a reset leaves no token
    printed before it to sign in after. **A session a token already opened
    the host reset leaves standing**, as it opened by no passkey the reset
    clears: the person's disable ends it at its next use, and the idle and
    absolute limits bound it meanwhile, which release reviews with the
    method.
  - **A person issued one takes an enrollment token from the host alone.**
    Such a person may hold no passkey and still hold access, which the
    enrollment token's rule above did not have to foresee: an admin's
    enrollment token for them would let the admin enroll their own
    authenticator onto that person and sign in as them, the takeover that
    rule exists to prevent. So **an admin's enrollment token is refused for
    a person ever issued a sign-in token**, and **issuing a sign-in token
    revokes the person's live enrollment token**, so one an admin issued
    before cannot be redeemed after. The host's `person token` still issues
    one, the host being trusted with every grant. A server whose config
    never named `token` holds no sign-in token, so neither rule moves
    anything there.
  - **Redeemed at sign-in** with the person's name, by section 2.8's sign-in
    by token, opening an ordinary session that names its method and no
    passkey. **It authenticates its person for that opening and nothing
    else**: what the person then does is done by `session`, as after a
    passkey's sign-in, and a session it opened adds no passkey by itself,
    adding one taking a fresh assertion with a passkey the person holds.
  - **Audited**: its issue as the host's command, on the person; its
    redemption as the session's opening, the person by `sign-in token`, the
    audit's fourth method for a person.

  **What it gives up**, stated so nobody reads more into it: a passkey's
  assertion is bound to the server's origin and to a challenge, and a
  sign-in token to neither, so a look-alike page that collects one, or
  anyone who reads it, signs in as its person within its minutes; and the
  path that carries it from the host's shell to the person's browser is part
  of what it trusts. **Release tightens it**: before release the operator
  decides whether the method stays, and under what config, with the
  passkey's own path settled beside it.
- **Before release, development runs with sign-in off.** The operator ruled on
  2026-11-21, and again on 2026-11-24, that sign-in gets in the way while
  Weaver Web itself is still being built. Where the config names a person in
  `no_sign_in_as`, the server serves every browser request as that person, and
  anyone who reaches the listener is that person. The member is unset by
  default. Sign-in procedures are taken up closer to release, and what becomes
  of this member is ruled then. In the operator's words, 2026-11-21: "Take
  down the user authentication. Just come to an empty page. No sign in right
  now. When we have everything built out and we're ready to do a release, then
  we can look at a sign in page and add all that authentication security." And
  on 2026-11-24: "the removal of the sign-in method is a development
  requirement. it gets in our way. we will introduce log in procedures when we
  get closer to release." **What it is**: the config's `no_sign_in_as`, naming
  one person every browser request is served as, through section 2.8's
  standing session. It needs `sign_in` to name `token`, since the standing
  session opens by that method's path, and it moves nothing else in this
  section: the grants, the admin's writes, the host's commands and the
  identity exclusion hold as they are. **Audited**: each opening's issue as
  the host's command, under the author `no_sign_in_as`, and its redemption as
  the session's opening by `sign-in token`; what is done after is done by
  `session`, as in any session. **What it gives up**, stated so nobody reads
  more into it: nobody proves who they are, and anyone who reaches the
  browser's listener is that person, so the listener's exposure is the box's
  to hold.
- **The server, one of the two principals that are not a person**, for the
  asks the server makes itself, of which the admission's `show` of section 7.2 is the
  one today. It may ask `show` only, the one observation verb, and never a
  lifecycle verb or a turn. It holds no grant and needs none, and it is
  still bounded by the agent's ceiling, the second gate, like any ask. Its
  asks are audited as a person's are, the first record naming the server as
  the principal, and the link frame's principal names the server too, per
  section 8, a member that never reaches the box. **As built on 2026-10-13**
  every verb frame the server sends, the admission's `show`, each opening's
  and a `show` through `Listener::verb`, has its first record (principal and
  method `server`, the agent its target, the verb its action) committed
  before the frame enters the channel, through one record step held to the
  silence bound; a record not written sends no frame, and at an admission
  or an opening closes the connection refused as the store unavailable.
  **The duty to answer a first `failed` is owned from before its insert
  until its frame is in the channel**: the server draws the record's
  identity, its insert runs in a task its asker cannot cancel and takes the
  record's outcome lock, and an ask ended anywhere between, its caller gone
  or its insert's answer lost among them, leaves no entry and has its
  first, where it landed, answered `failed` under the same lock once the
  insert's transaction has ended. The
  outcome names it when the answer lands: `ok` for admin's answer (exit 0),
  `failed` for admin's refusal (exit 1) or a fault whose kind proves the
  verb never ran (`busy`, `not_started`, `outside_ceiling`, `not_granted`,
  an allow-list),
  and none for any other exit status or none, any other fault, known or
  not, nor where the connection ends with the frame in flight: only the
  contract's evidence writes an outcome. **An answer's shape is checked
  once, at the door, against the contract and the ask it answers**:
  exactly one of an outcome and a fault, and an outcome of the verb asked
  and the connection's agent, exit 0 or 1 with one answer object; the
  audit, the landing and the asker read that one classification, an answer
  outside it or to no ask is refused as malformed with its first given no
  outcome, and only admin's answer (exit 0) lands as an observation. Any other verb asked as the server is refused before any frame,
  as one refusal record. **It needs no person behind it because it acts on nothing**:
  it re-confirms state the row already holds, so its asks change no agent,
  and every lifecycle verb, which does change one, has a person behind it.
- **The host, the other principal that is not a person**, for the writes an
  operator makes by command on the server's host: the bootstrap's three
  writes, the bootstrap person row, its admin grant below and its enrollment
  token; the host reset above; the sign-in token below, where the config
  admits it; **any grant, and any per-agent role's verbs**, which is how a server's only admin comes to hold a role on an
  agent and can still change what a role they hold carries, a person never
  writing a grant on themselves or a role they hold, save the one grant Confirm
  writes, `operator` on the agent they confirmed (section 6.2); and the register verbs
  while they stay host commands. **The identity commands are `person
  bootstrap`, `person token`, `person reset`, `person sign-in-token`, `grant
  add`, `grant remove` and `role set`**, each under the exclusion below, and **the last-admin rule
  binds them too**: the host's removal of the last enabled admin's grant is
  refused like anyone's. It asks no
  verb of an agent and never places a turn. It is
  authorized by access to the store and the authority's directory and not by
  this section's grants, since it is how the first grant comes to exist. Its
  audit records name the host as the principal and carry the name the
  command was given with `--author` as an unverified claim, as the link
  frame's principal is one, per section 8. **It is the one path that writes a grant
  without holding the admin grant, which is why no surface can reach it**: a
  surface writing as the host would land a grant with no admin behind it.
  **These two are the only principals that are not a person**, and each is
  bounded by its reach: the server to observation, the host to the server's
  own host.
- **The role and the grant**: a role is a named set of actions, the verbs of
  section 7.2 and `turn`; a grant binds a
  person to a role on one agent of section 2.12, or server-wide for
  registering agents with the verbs of section 8. A grant names actions only
  through its role, so there is no per-person action list to drift from the
  vocabulary. **The roles, per the operator's ruling of 2026-10-07**: per
  agent, `observer`, seeded with `show`, and `operator`, seeded with `show`,
  `validate`, `load`, `unload`, `stop`, `save-point`, `restore`,
  `force-unload` and `turn`, the last three added by migration `0016` on the
  operator's ruling of 2026-10-08 to mirror the box's operator rule (where
  an admin had already written `operator`, it is left as written); at the
  operator contract's version 2 (section 7.4) a migration of the loop's carry
  (`0041`) adds `read-loop` to `observer` and both `install-loop` and
  `read-loop` to `operator` on the same rule, mirroring the box's role
  split, where an operator's rule adds its lines to an observer's as
  `operator` already carries `show`, each an authored row whose
  verbs the admin may change within the vocabulary above; server-wide,
  `admin`, which governs the connections (the register verbs), the who and
  how (persons, enrollment, passkeys, disabling, grants) and the what (the
  per-agent roles' verbs), and **grants no action on any agent by itself**,
  acting on an agent taking a per-agent grant. **"One observer per agent, one
  operator per agent" is read as one role of each kind per agent, held by any
  number of people**; that reading is the operator's to confirm, and the
  other, at most one holder of each, would add a uniqueness rule to the grant
  and move nothing else. **Reading is not a verb, and reading an agent takes
  a grant on it**: any grant on an agent, `observer` or `operator`, permits
  reading everything the server holds of that agent (its register row, its
  presence, its ceiling and door, its load state and the run it names, and
  its live trace window), `show` staying the verb that asks the agent
  afresh; a person with no grant on an agent sees nothing of it, not even
  its name. **The admin sees the register for the connections it governs**,
  each agent's name, presence and credentials' state, and not its door, its
  load state or its trace, which are the agent's and take a grant like
  anyone else's. **Per-agent roles and every grant are authored rows** under
  section 3.2, carrying the author member and the version, so two concurrent
  edits of one grant refuse on the stale version rather than one silently
  winning. **The server-wide admin role is fixed by the store and is the one
  role that is not an authored row**: the act's migration seeds it, nobody
  writes, edits or deletes it, and the bootstrap grant names it, which is
  how the first grant can be formed before any admin exists to author a
  role. The rule below against editing a role one holds therefore has
  nothing to guard for the admin role, since nobody can edit it.
  **Writing a role or a grant requires the server-wide admin grant**, the
  same grant the register verbs need, and each write is audited as a verb
  is: a first record before the write and the outcome as the second. Without
  this a person could grant themselves the operator role and pass the first
  gate. **The first admin is the bootstrap**, written by the host principal
  above, by an operator command on the server's host, authorized as the
  host's register verbs are, by access to the store and the authority's
  directory; no surface can create it. **No person writes a grant whose
  grantee is themselves**, granting or removing, save the one grant Confirm
  writes, `operator` on the agent they confirmed (section 6.2), so an
  admin cannot widen their own grants and the last admin cannot remove their
  own admin grant; a grant a lone admin needs is the host's to write. **Nor does a person
  write a role they hold a grant of on any agent**, because widening a role
  widens every grant of it, theirs included, without a grant row being
  written. **As built on 2026-10-09** (`/admin/grants`): the page, for a
  session whose person holds a live admin grant, lists every live grant
  (its person, its role, and its agent by register name or server-wide),
  every role with its verbs and version, and the register's agents, and
  beside an agent on which more than one enabled person holds a role
  carrying `turn` it says their turns interleave in the agent's one
  conversation. It offers no revocation of the admin's own grants and no
  edit of `admin` or of a role the admin holds, and says a lone admin who
  needs either goes to the host's commands. Its three writes are 5a's
  shape, audited with the admin as principal by `session`: `grant add` (a
  person by `pe-`, a role, and an agent by `ag-` or none for `admin` alone,
  one live grant per person, role and agent), `grant remove` (a grant by
  `gr-` at the version read, the last-admin rule counted first) and `role
  set` (a per-agent role at the version read, its verbs within the
  vocabulary). Each takes the four steps the person item states, the role
  named by the store at step three with its scope checked against the
  agent named or not; the self-change rules are refused at step three, before
  any record, and checked again in the write's transaction under the
  exclusion, so a grant of the role landing on its editor mid-edit refuses
  the edit. **Every write to a person row, a role or a grant takes one
  store-wide exclusion for identity and access exclusively**, one
  transaction-level advisory lock on a key of its own (`IDENTITY_LOCK_KEY`,
  beside the listener's and the authority's), held for the write's
  whole check and commit; every act a principal is authorized for takes the
  same exclusion shared, as the next item says. Such writes are rare, so serializing them all costs nothing, and it
  closes the class of race that serializing only some of them leaves open.
  Two rules are checked under it. **At least one enabled person holding a
  live server-wide admin grant remains**: every write that disables a
  person or removes or narrows an admin grant counts what would remain and refuses if none would, so two admins
  disabling or removing each other at once serialize and the second finds
  itself the last, and the last admin grant is never stranded on a disabled
  person. **And the self-change rules above are checked under the same
  exclusion**, so a grant of a role to its editor cannot land between the
  check that the editor holds no grant of it and the edit. **And the host principal can always
  write a new bootstrap admin grant**, so even a store edited outside this
  crate is recoverable from the server's host and never needs a surface.
- **Server-side authorization**: a verb is asked of an agent only if its
  principal may ask it, the person's grants on that agent permitting it or,
  for the server's own asks, the verb being an observation verb, and the
  ceiling declared at the hello of the connection the frame will be
  enqueued on, held with that live connection per section 8, contains it.
  **A connection's ceiling is fixed for its life**, so a reconnection that
  narrows it cannot race an ask; the row's copy of section 2.12 is the
  observation surfaces read and never the authorization input. **A turn frame leaves the server only if the person's
  grants on that agent permit `turn`**; no ceiling applies to a turn, the
  data plane's box gate being the gate's own admission per section 8, and
  neither principal that is not a person ever places one. Otherwise either
  is refused on the server before any frame leaves it, and the refusal is
  audited. **Every act a principal is authorized for holds the
  identity-and-access exclusion shared, from its check to its commit point**,
  and releases it there; identity writes hold it exclusively, as the item
  above says. For a verb or a turn the commit point is the enqueue of the
  frame on the connection's ordered stream, after the first audit record is
  written; for a register verb asked through the server it is the store
  commit and, for `authority rotate`, the switch of the authority's files.
  So a revocation or a disable either commits before the check and is seen,
  or waits until the commit point, and without the hold one could commit
  between the two and the act would land on authority that no longer stood.
  **Every write a session authorizes re-checks its authority inside its own
  transaction**, under the identity exclusion: the session as standing
  (open, its person enabled, and where a passkey opened it, that passkey
  still theirs),
  and any passkey that earned the write, as an addition's grant was earned,
  as still standing. Otherwise the write is refused as its authority gone,
  audited as failed, and nothing lands, so a disable, a removal or a host
  reset committed after the request read its session refuses the write
  rather than landing beneath it: an addition never plants the device a
  reset meant to cut off, nor strands the reset's token.
  **For an ask the guarantee is about order**: an ask is authorized at its
  enqueue, and a revocation or disable that commits after that is ordered
  after the ask, exactly as it is for an ask already in flight at the agent,
  and governs every ask authorized after it. **The hold never spans I/O with
  a peer**, neither the socket write nor any wait on the agent, because a
  peer's backlog must not block identity writes: one slow connector would
  otherwise hold every revocation on the server, and a long turn never
  blocks one. **The host path is exempt**, being authorized by access to the
  server's host rather than by grants, so it holds no grant that a
  concurrent identity write could take away. **The check is the server's and never a surface's**: a surface may
  hide what a person cannot do, and hiding is presentation and not the gate.
  **A read of an agent is checked the same way**, against a grant on it, at
  the read. **An open live view is one request**, so it re-checks its
  session and its person's grant on its agent every 15 seconds and closes at
  the first check that finds either ended, a disable, a removed passkey or
  grant, or the session's expiry, the twelve-hour limit included. **As
  built on 2026-10-12**: `GET /agents` lists the agents the session's
  person holds a live grant on, any role, by box and name, and no other, a
  person with none seeing an empty list; since 2026-11-28 it is the Agents
  list (section 2.8), which names every agent to an admin and says a load
  state only under a grant;
  `GET /agents/{ag}` shows one agent's register row (presence per plane,
  the declared ceiling, the trace door, the load state with its source and
  date, the run's tuple and constituents) and the person's roles on it.
  As built on 2026-11-13 it also carries the way on, at the foot of its
  main column: for every reader, a link to The Record that says it is the
  whole record, not filtered by the agent, since a landed run names no
  register row yet. **No way back to a declaration stands since
  2026-11-28**, when the declaration screen retired (section 6.1): an
  agent's declaration is its setup, which the Agents list opens.

  On its stage rail, for an admin, Provision links to the register. Every
  other mark is a span, Declare among them.

  **The page's Declare pane** (the operator's word of 2026-11-13, "yes the
  agent page should show its declaration"; as built that day) shows the
  declaration saved under the agent's name, the head of the one lineage of
  that name (section 2.4). It is matched by name and never by digest. The
  console writes no file an agent loads, and records no digest of one, so
  the pane never says which version the agent was loaded from; that waits
  on Provision. Its truth line has three states:
  1. no lineage of the name: the pane says so, and that the screen that
     saved declarations is retired, an agent's declaration being its setup,
     which the Agents list opens; no reader is offered a new one;
  2. a lineage, and no load on the register's row: the head's parts, as
     declared;
  3. a lineage, and a load the row holds from `show` or a load event: the
     report's declaration digest, and each member the agent reports set
     beside the head, reading "equal", "differs (declared X, reported Y)"
     or "not in this report", with the sentence that a difference may only
     mean an older version was the source.

  **The page links to the agent's loop page** (section 6.3) under its
  Declare pane, for every grant holder. **A loop's save is a person's
  write on one agent, taken by a person holding `operator` on it** (the
  Planner's decision of 2026-11-26), in the admin writes' one order above, with
  the target kind `loop` naming the version the save makes (`lp-`, minted
  before the first record). **The audit holds the version's digest and its
  byte count, never its text**: the action reads `loop save sha256 <64 hex>
  bytes <n>`, the refusal and the outcome copying it, as a turn's text and an
  SSH key's line enter no record. **A reload is taken by a person holding
  `operator` on the agent** (decision 6 of the loop page's brief), its two
  refusals recorded before any frame leaves, each with the target kind
  `agent` naming it and the action `loop reload`, as a verb's refusal names
  its agent with the verb (no grant answered as an unknown agent, no
  `operator` refused); then it is two of the person's own asks, `unload` then
  `load`, each passing every gate a verb passes.

  A row that holds a tuple and names no source (one written before
  migration `0012`) is set beside nothing, and the pane says it holds a
  load from a source the page does not read. **The head is read as a saved
  row is read** (section 6.1): a head saved before
  2026-11-14 keeps the withdrawn placement, and the pane reads it with that
  member discarded, showing no part of it. **The pane fails by itself**
  (this document's election of 2026-11-13): a head this build does not read, a
  row saved by a newer build and read after a rollback among them, is
  named by its version, and the pane says it does not read in this build
  and shows no parts; a store read inside the pane that fails (the head
  lookup, the other rows of the name, the head's author) is logged and
  said in the pane, which offers no new declaration, since that would state
  what was not read. Neither is an error
  for the page, so the page that unloads an agent stands whatever the
  declaration's state. The members set beside a
  report are the decoder's artifact, the residual
  readout, the surprisal, the turn context, the state election and the
  store. `show` reports no turn context, and a load event no artifact; the
  serving flow's load event carries neither the tee's election nor the turn
  context. A declared absence is read as the agent reads it. **A state
  election is compared by its structure** (Codex on #108, 2026-11-14): the
  flag, the first entry for each kind as the agent's tee takes it, the
  kinds in any order, and each kind's paths as a set, never by the words
  the pane shows, since a path may hold ", " or read "no paths" and two
  elections would read alike. Where two that differ read alike, the
  difference shows the two structures compared. **The first entry for a
  kind** (Codex on #109, 2026-11-14): the tee finds a kind's entry by its
  first match and never reads a later one (WeaverAgent
  `crates/weaver-trace/src/tee.rs`, `distill`), and admin refuses no kind
  named twice, so a report from a file the console did not write may
  carry one. A document the console saves cannot, since its parse refuses
  a kind named twice, so both sides are read by one rule. Where a report
  names a kind again, the pane compares its first entry and says the kind
  was named again, the later entry unused, on an equal verdict as on a
  difference, so it hides nothing the report carried. Every other
  part (each box's GPU requirement, a classifier, an adapter, the tunable
  values, the gate's tools and the prompt) is shown as
  declared and marked "not reported by the agent". **The shapes are held
  to a dated copy** of the agent's passages at the pin
  (`src/declaration/reported-5ec7ecf8.md`). **Access, which the operator
  rules by the merge:** every holder of a grant on the agent sees the
  declared parts, and no reader is linked to the retired declaration
  screen; the prompt's text is on no agent page, and the prompt is
  shown by its length in characters, and to an admin alone by the sha256 of
  its text. **The digest was every grant holder's until a security review
  of 2026-11-13 found it**: an unkeyed digest of a text handed to a reader
  who may not read the text lets them confirm a guess at it, and on this
  page it compares with nothing, so this document corrected the line
  the same day. The other live register rows of the name are listed:
  every one to an admin, and to a person only those they hold a
  grant on, since an agent without a grant answers to them exactly
  as one that does not exist, and the sentence listing them claims
  only what was read of the head: the same declaration behind them
  where one is saved under the name, none saved under it where
  none is, and nothing of a declaration where the head could not be read;
  `GET /agents/{ag}/trace` is the live view, an event stream of the
  listener's window, which says it is that window and not a record. Each
  event carries the window's members as the listener landed them and its
  `replayed` member, the listener's verdict against the opening's boundary
  (section 7.2), set from the replay's end and never from admin-con's flag:
  a mark behind the boundary is the replay's as a record is, and the
  server's own two marks, a reconnection and a lost link, are live. **The
  agent page renders the stream in its Live trace pane** through the trace
  module, a file of the binary that opens the stream the pane's list names
  in `data-stream` and places each event's members as they came, a row the
  listener judged the replay's marked `replayed`, a mark with its reason,
  an absent member as an absent pill, and the view's closing reason in the
  pane's footer, the pane bounding the list and keeping the newest row in
  view while the reader is at its end, and holding at most the ring's
  10,000 events, the oldest leaving as they leave the window; a stream the
  browser reopened sends the window again, and the pane shows it once,
  cleared at the window's word that opens every connection; it computes
  nothing the stream did not send, and the stream itself is unchanged. The
  identity is parsed to its shape first (400); an agent the person holds no
  grant on answers exactly as one that does not exist (404), page and view
  alike, so neither is an oracle for agent identities. The grant check
  runs at every read in a short transaction holding the identity
  exclusion shared, released before the row is read and before any byte of
  the stream; no read is audited. The live view re-checks every fifteen
  seconds by reading its session as every use does, the last use refreshed
  at most once a minute, and the grant, and closes with its reason at the
  first that fails. **No wait in the view outlasts its re-check**: every
  send races a slot's reservation against the re-check's tick and the
  viewer's going, so a reader that does not read cannot hold the view
  open, and an event pending when access ends is dropped, never sent.
  **And the response's body is gated by the view's cut**: once the
  re-check finds access ended, the body yields the closing line and ends,
  the events already queued for it dropped unread, so nothing reaches the
  reader after the cut, whenever it reads. The admin's register page is unchanged, showing no
  agent's door, load state or trace. **As built on 2026-10-13, a person's
  verbs**: `POST /agents/{ag}/verb` parses the identity and the verb, the
  roles' vocabulary without `turn` (400, no record), then **admits the ask
  before anything is resolved**, a place among sixty-four outstanding asks
  and within four of the person's, taken without waiting: past them the
  request is not taken (503), a known agent and an unknown one alike, and
  **shedding writes no record**, being the server not taking a request and
  no refusal of authority, where a record per shed request would rebuild
  the growth the bound prevents. It then answers an agent the register
  does not hold as unknown (404, no record). The ask then runs in a task
  the request cannot cancel, carrying its admission until it ends: its slot on the admin connection's
  stream reserved first, held to the silence bound, which decides nothing,
  and at most sixteen persons' slots on one connection, admin-con's own
  queue, so they never take
  the channel the connection's own frames need (an ask past them is
  refused as busy, 503, after the grant check); a place among three held
  asks, so held asks never take every connection the store has; and from
  the place to the commit one deadline, the silence bound, so a stalled
  store answers the ask as the server's failure (503) and frees its place;
  then the hold, the identity exclusion shared in one
  transaction, under which the session standing and the person's grants on
  the agent, the per-agent ones alone, are checked, then the connection the
  slot is on and its ceiling, each refusal one record (no grant, or a
  session no longer standing, answered exactly as an unknown agent, 404; a
  grant without the verb 403; outside the ceiling 403, naming it; not
  connected 503); then the first record, durable; then the enqueue through
  the reserved slot, and the hold's commit. **A refusal's record is held to
  the ask's one deadline, read before the record is sent** (section 7.2, and
  this document's election of 2026-11-12). Recorded, the person is answered
  the refusal itself, as above. Refused by the store, they are answered the
  server's failure (500). Not recorded when the deadline comes, they are
  answered the bound's failure (503, the ask not made within its bound),
  and its statement was never sent, so the audit holds no refusal the
  person was not told of, one statement's flight excepted (section 10).
  Past the grant check either failure is an alert besides (section 2.14),
  and before it neither is. The frame names the person by
  their `pe-` identity. The page offers the verbs the person's grants carry
  and the connection's ceiling grants, and after an ask waits for admin's
  answer to the silence bound and shows it. **The answer is drawn in the
  pane that asked** (the operator's words of 2026-11-13, and this
  document's election of that day): each verb form, the decision prompt's
  two options and the turn form post through the vendored htmx, which sends
  `HX-Request`, and the server answers that request with one fragment
  (`answer.html`, the decision's `decision_steps.html`) drawn in a slot
  below the pane that asked; a post without htmx gets the same fragment on
  a page of its own with the way back, so the two cannot drift. The
  fragment carries admin's answer as JSON, pretty-printed and escaped, its
  exit status as a mark, "admin's answer" or "admin's refusal", admin's
  stderr as below, the first record's identity, and the decision an
  `unload` stopped at its save point leaves (section 2.14); for a turn, the
  close's text, marked truncated at `finish = length`, or its stopped or
  refused reason; gate-con's or admin-con's fault; or that the connection
  ended with the ask in flight. A refusal is the same fragment, marked "not
  asked", at its own status (section 2.8), and carries no agent's label and
  no record, so an agent without a grant still answers exactly as an
  unknown one; without htmx it is its bare words, as before. A turn's
  refusal names gate-con and the turn, not admin-con and a verb. **At the
  press**, htmx disables the pressed verb's button, the turn's button or
  the decision's two buttons for the request's life, drops a second submit
  of the same form while its request is in flight, and shows the asking
  line of the form's own slot, which names the page's wait. **Each verb
  has a queue and a slot of its own** (this document's election of
  2026-11-14): a different verb is never held behind another's request,
  so `stop` or `force-unload` pressed during a long `load` leaves at once
  and is answered in its own slot, for a hung or wrong load is what those
  two verbs exist for. admin-con still runs one invocation at a time and
  queues the second behind the first, which is the box's order and not
  the page's. htmx tracks one request per element a request syncs on, so
  a queue the verbs shared would hold every verb behind the first; the
  15 s re-fetch of Run's panes therefore runs while a verb is in flight,
  abortable and dropped only behind a re-fetch of its own, and never
  redraws a pending form: each verb form carries its id and
  `hx-preserve`, so the swap keeps the form element itself, with its
  request, its disabled button and its listeners, in place of the one the
  re-fetch drew. Every lifecycle verb has its slot below Run's panes,
  offered or not, so a verb a re-fetch offers later has one. The re-fetch
  settles at once, so the forms it draws are htmx's in the swap's own
  task: under htmx's default 20 ms settle, a press in that window posted
  the plain form and left the page (measured in the browser check of
  2026-11-13). **Past the
  silence bound** the answer is 202, drawn in place as on the page: when
  the server took the ask, its first record, that it was not answered
  within the wait and the connection still holds it, a connection that
  ended having answered it unanswered instead, and that its outcome is
  written to the audit when admin or the gate answers, the agent page's
  load state following the agent's trace. No answer is kept for a later
  read. **The console holds a second identical verb itself** (this document's
  election of 2026-11-13): while the listener holds a person's verb on an
  agent in flight, from the check that claims it on its connection to its
  answer, a second ask of the same verb from the same person on the same agent
  is answered at once past the grant check, 409, naming when the first was
  taken and its first record (or that the record is still being written), with
  no frame sent, one refusal record, `already_asked` naming the first, and no
  alert (section 2.14). The claim is taken under the live map's lock with the
  check, and moves into the connection's map of asks at the enqueue under the
  same lock, so of two identical asks at once one is claimed and the other
  held. It lives in the listener's memory and goes with the connection, so a
  teardown or a restart strands no hold. Not held: a different verb, another
  person's same verb (an option for the operator), the server's own `show`,
  and a turn, since two turns are two turns. **Beside the answer, admin's own
  words** (this document's election of 2026-11-12): the outcome's stderr, cut
  at 2048 bytes at a character boundary as an alert's reason cuts it (section
  2.14), the page saying where it cut. They are escaped as every value on the
  page is, shown and never parsed or read for meaning, so a refusal's remedy
  that admin writes on stderr, a stale `[restore]`'s among them, is read where
  the verb was asked. **Beside `load` and `restore`, admin's `[restore]`
  rule** (this document's election of 2026-11-12): a declared `[restore]`
  loads only while the save point it
  names is the manifest's latest; any save point or unload publishes past
  it, and admin then refuses the load (`config_invalid`, naming `restore`)
  until `restore` runs again or the key is removed on the box. The page
  restates it from `weaver-admin-Spec` section 4 at the corpus commit
  section 2.4 pins, which the admin-operator contract does not yet carry,
  and names the commit it was read at; a test holds that commit to the
  build's pin, so the pin does not move until the rule is reread. It was
  reread at `5ec7ecf8` on 2026-11-12, every line of that section naming
  `[restore]` unchanged. The page guards nothing on it: whether a
  declaration carries a stale `[restore]` is the box's, and nothing the
  console reads says so. **Beside a verb
  admin's state table refuses, a warning** (this document's election of
  2026-11-12, and the operator's "warn, do not refuse" of 2026-11-11): where
  every state of the admin-operator contract's section 4.1 table that the
  row's last reading covers refuses an offered verb, the page names the
  refusal, the reading and its date beside the verb's form, and the verb stays
  offered. The row reads one of four things, each covering the states whose
  `show` prints it: unloaded (S0, S0d and S8b once nothing of the agent
  stands), idle (S2 and S9), active (S3), or in transition while one stands
  (section 2.12), the transition being the reading then, a turn's events
  keeping it (S0d and S8b while processes stand, S1, S4 to S8a, S10, S11, any
  state while another command holds the agent, and a command killed
  mid-command). Six cells warn: `load` read idle or active (`AgentRunning`) or
  in transition (`InvocationInFlight` where a command holds the agent,
  `AgentRunning` where none does), and `save-point` read unloaded
  (`OutOfOrder`), active (`ActivityNotAtRest`) or in transition
  (`InvocationInFlight` where a command holds the agent, `OutOfOrder` where
  none does). `unload`, `force-unload` and `restore` are answered in some
  state of every reading, and the table gives `show`, `validate` and `stop` no
  column, so none of them is warned of. The table is read at the corpus commit
  section 2.4 pins, and the repository holds the table and the two
  paragraphs beneath it as read; a test derives every cell from that copy
  and holds the commit to the build's pin, so the pin does not move until
  the table is reread. It was reread at `5ec7ecf8` on 2026-11-12, the table
  and its two paragraphs byte-identical to the copy. Where the contract and
  the page differ, the contract wins. A reading is the row's and can be older than the agent's
  state, which is why the warning carries its date and the box's own rule
  decides last. **A state by event under a closed door says so** (this
  document's election of 2026-11-14): where the load state's source is a
  trace event and the trace door closed at or after the state's date, no
  event can move the state, so the page writes the load state and the
  warning beside a verb each with the state's date and the door's close,
  both to the millisecond, and says that no event has moved it since and
  that `show` reads it; the run's constituents, where they were read at or
  before the close, carry their date and the close the same way, and say
  that nothing has read them since. Where admin-con's live ceiling does not
  grant `show`, nothing is asked at the close, and the line says that
  `show` is outside the live ceiling rather than claim a read. Where the
  ceiling grants it and the live admin-con's hello stated no `close_show`
  (section 8), as one built before that capability states none, nothing is
  asked at the close either, and the line says that this admin-con is
  asked no show at a close, so nothing reads the state until the door opens
  or admin-con is admitted again. The page reads which of the three holds
  from the live connection, so it needs no column on the row. A
  transition standing beside the state is the warning's reading, by
  `show`, and takes no line there. The close's own `show` (section 7.2),
  once it answers with a state, ends the line. **Run's two panes re-read by
  themselves** (this document's election of 2026-11-12): the load state and
  the verbs are one fragment, `GET /agents/{ag}/run`, which the vendored htmx
  re-fetches every 15 s with no inline script, so a state that a load answered
  past the silence bound writes reaches the page without a reload, and a
  warning never outlives the reading it was drawn from. It is read as
  section 2.14's fragments are: through the session gate without
  refreshing the session's last use, an ended session answering 401, and
  through the grant scoping as at the page's load, an agent without a
  grant answered as an unknown one (404) and a malformed identity 400.
  **As built on
  2026-10-14, a person's turn** goes the same way, one mechanism serving
  both planes: `POST /agents/{ag}/turn` parses the identity and the text,
  not empty and its request line within the gate's own bound (400, no
  record), then the session, the admission, the resolve, and the held ask
  on the gate plane, where the grant must carry `turn` and no ceiling
  applies; its first record names the person, `session`, the agent and
  `turn`, and **never the text, which goes into the frame and nowhere
  else**, no record, log line or error. The gate's answer is checked once
  at the door against the ask and the contract's shape, and only the
  contract's evidence writes the outcome: `ok` for an `answered` close,
  `failed` for a `stopped` or `refused` close and for a fault that proves
  the turn never reached the gate (`busy`, `not_started`, `unloaded`,
  `line_too_long`), none otherwise. A socket write that cannot complete
  within the silence bound is the peer gone silent, on either plane.
- **The audit record, append-only**: every record names its principal, the
  person, the server or the host, how that principal was authenticated (a
  session, an enrollment token or a passkey assertion for a person, the last
  marking any assertion whose signature verified, whatever ceremony asked
  for it, the session's opening and a counter's refusal among them, an
  assertion whose signature failed proving no principal and being audited
  never; `server` for the server
  acting on its own behalf, access to the host for the host, each method
  belonging to one principal alone), its target and its action, and when.
  **The records are rows of a table of their own that store triggers keep
  append-only against this crate's code paths**: no statement this crate
  issues, the server's or a host command's, can update, delete or truncate a
  record. A process that drops the triggers with the table owner's rights is
  a compromised server, outside the threat model as the host is; a migration
  role owning the table, the server connecting with `INSERT` and `SELECT` on
  it and never `UPDATE`, `DELETE` or `TRUNCATE`, would close it, and is the
  operator's provisioning decision outside act 11. For
  a verb asked of an agent, or a turn placed with it, the target is the
  agent and the action the verb or `turn`;
  for a write to a person row, a role or a grant the target is the row's
  kind and identity and the action the mutation: enroll, issue an enrollment
  token, disable, enable, rename, set authentication material, write a role, grant,
  or revoke; **a host command's action is the command**, `person bootstrap`,
  `person token`, `person reset`, `person sign-in-token`, `grant add`,
  `grant remove` or `role set`,
  its target the person, the grant or the role, as a register verb's action
  is the verb; a register verb's target and action are the last item's. **A record
  holds no secret**: a write of authentication material records that it
  happened, never the material, and **a turn's text is not in the audit
  record**: the agent's trace on its box is the record of what was said.
  This crate writes the first record before
  the ask leaves or the write lands, so no ask or write exists without one.
  **The outcome is a second record naming the first**, written when the
  answer lands, the write commits, or either fails, so nothing is ever
  rewritten and an act whose outcome never came is visible as a first
  record with no second. **Where the act is one store transaction**, every
  admin write through the server, a person's own (a token's redemption, a
  session's opening at sign-in, a passkey's addition and its removal), the
  host's identity commands and the host's `revoke`, **its `ok` outcome
  commits with it**, in the same
  transaction, and a lost commit answer is read back by that record; its
  `failed` outcome is written after, a rolled-back act having taken
  nothing with it, so one outcome per first record holds. An act whose
  commit point is not one store transaction, the host's `register` and
  `rotate`, which publish their client configs to files after the store
  commits, the authority's verbs, and the fresh assertion's add grant,
  whose effect is a one-time grant in the ceremony table in memory and no
  store transaction, has its outcome written after it, and
  the host's `register` and `rotate` read back a lost commit by the new
  fingerprint, which decides whether the staged configs are published. A refusal at the first gate is one record
  carrying the refusal as its outcome, since no ask left, and **a refusal
  whose record cannot be written is answered as the server's failure**,
  logged at error, never as the ordinary refusal, which would read as one
  the audit holds: the refusal's half of the rule that an act whose first
  record cannot be written does not act. **Nothing about
  the person crosses to the box but as a claim**: admin-con sends the
  weaver-admin service the principal for the service's record alone, never
  as an authorization input, and the service grants on admin-con's account,
  per section 7.2, so these records are this crate's one record of who
  asked. **Audit records are written by this crate's
  own processes alone, the server or a host command, and never edited**: they are not authored rows and take no version,
  and they are not observations of an agent, so they sit outside both halves
  as the session does.
- **The register verbs take their own path.** `authority`, `register`,
  `revoke` and `rotate` act on the server, its authority and its store, and
  nothing they do crosses to a box, so the three gates do not apply: there
  is no box ceiling and no grant of the service's for them, and registering an
  agent could not pass gates that need a registered agent. **Today they are
  the operator's commands on the server's host**, written as the host
  principal above and audited as its writes are, authorized by access to
  the authority's directory and the store, per section 8: each writes its
  first record before it acts and does not act where it cannot, and
  `authority init` reaches the store for it, refusing before it writes
  anything where the store cannot be reached. **Once this section's
  identity stands, a register verb asked through the server requires the
  server-wide admin grant**, is checked under the shared hold the
  server-side authorization item states, its commit point the store commit
  or the authority's file switch, and is audited the same way. **A register verb's
  audit target is the server's authority for `authority init` and `authority
  rotate`, and the agent's row for `register`, `revoke`, `rotate`, `pair` and
  `replace box`, and its action is the verb**, in the host's records as in a
  person's. **As built on 2026-10-09** (`/admin/agents`, on the operator's ruling
  of that date that everything done with agents belongs in the web page): the
  page, for an admin, lists the register's rows, each agent's box and name, its
  identity, each plane's credential state and presence, and not its door, load
  state or trace. `register` (a box and a name, parsed to section 2.12's rule) and
  `rotate` (an `ag-`, resolved by the store, a row holding no live credential
  refused as retired) take the persons item's four steps; the audited write
  takes the authority lock as the host's verbs do, refuses where the
  config's name moved or the authority on disk is not the one the server
  loaded (the server is restarted after an authority rotation), and holds
  the identity exclusion shared, inside the register's own transaction,
  from the admin's re-check to the store's commit; a rotation re-reads its
  row there under the row's lock and refuses one retired since step three
  read it, rather than making it live again, and the credentials are minted
  only once both re-checks pass. **The store keeps
  fingerprints only, and the two client configs and the two connectors' key
  files are handed over and kept nowhere**: held in the server's memory alone, each under a 32-byte handle
  from the operating system's random source, taken once, within five
  minutes, by the session that minted them, under `Cache-Control:
  no-store`, never in the store, a file, a log line or an audit record;
  at most 64 wait or are reserved, a write reserving room for its four at
  step three atomically and releasing what it does not hold on every path,
  so the bound counts the writes in flight; and a restart drops any not
  taken, after which the admin rotates. The
  page says each key file holds its connector's private key, in a file of
  its own (section 8), and that the four go to the box with the install,
  each key root's and read through its connector's own group alone at 0640,
  and that the install adds `key_file` to each config. `register` and
  `rotate` from the host write the same four files, `gate-con.toml`,
  `gate-con.key`, `admin-con.toml` and `admin-con.key`, staged and renamed
  into place one by one, **each plane's key before its config**, so a
  failure between two renames never leaves a config standing without the key
  it names, nor on a rotation a new certificate beside the old key; a failure
  names what stands published and what stands staged, and a later run
  discards part of a staged pair, whether its run stopped between its
  creates or partway through its publish.
  **The way forward**, as built on 2026-11-13: the hand-over page's last
  line is the next step.
  - Where the admin holds a live grant on the agent, it is a link to the
    agent's page.
  - Where the admin holds none, it says that the page answers only to a
    grant and that the admin holds none, and links to Grants. Another admin
    adds the grant there, or the host's `grant add` does.
  - Where the grant could not be read, it says so and links to both: the
    agent's page, which answers if the grant is held, and Grants. A page
    never states a grant it did not read (CodeRabbit on #102, and this
    document's election of 2026-11-13).

  Either way it says, in one sentence, what is done on the box between the
  two steps, since no console verb installs the file: the configs and the
  file derived from the declaration, the connectors started, then
  `validate` from the agent's page. **The register's form reads `name` from
  the query** (`GET /admin/agents?name=`), so a saved declaration's link
  fills it. A name out of section 2.12's grammar fills nothing, and the
  register judges what is posted either way.
  **`revoke` (one plane) and `retire` (every live plane in one write)**, as
  built on 2026-10-09, take the same four steps: the `ag-` and the plane
  parsed, the first gate, the agent resolved for the admin (unknown: not
  found; a plane revoked already, or a retire of a retired row: refused),
  and the audited write, which holds the identity exclusion shared and
  re-reads the row under its lock inside its transaction, refusing a plane
  or a row revoked since step three, and tells the running listener each
  credential it revokes, so the live connection closes in the act, and a
  setup connection's pull in flight ends with it (section 8.3). **A
  grant on a retired agent stands**: the row is never live again, so the
  grant names an agent that will not answer, and the grants page marks it
  for an admin to revoke. `authority init` and `authority rotate` stay host
  commands, being the server's own authority. **`pair` and `replace box`,
  an appliance's enrollment** (section 8.2, this document's election of
  2026-11-17), are admin writes through the server alone, with no host
  command, and take the same four steps: the setup's identity parsed, and
  for `pair` the code read in section 8.2's form (malformed: answered as
  malformed, no record and no miss), the first gate, the setup resolved for
  the admin (unknown: not found, no record) and the code compared with each
  waiting connection's, then the audited write under the authority lock,
  which holds the identity exclusion shared and re-reads the row under its
  lock inside its transaction. **A code that matches no waiting connection
  is one refusal record**, naming the setup and never the code, unlike an
  unknown reference, since the misses are what the fifth counts. `replace
  box` re-reads the row it replaces and refuses one retired since step
  three, as a rotation does.

**An agent holds one conversation.** Every gate connection lands in the
agent's one session working structure, per `toddwbucy/WeaverAgent#59`, so
turns granted to two people on one agent interleave in one context, and
each person's turns are read by the agent beside the other's. **The console
says so wherever more than one person holds `turn` on an agent**, beside
the grant and wherever a turn is placed. This is a rule for the surfaces,
and no grant is narrowed for it. **As built on 2026-10-09** the admin's
grants page says so beside each agent on which more than one enabled person
holds a role carrying `turn`, which `src/grants_tests.rs` shows appearing
and not otherwise; **as built on 2026-10-14** the agent page's turn form
says so too, by the grants page's own query, which `src/verbs_tests.rs`
shows appearing with two enabled holders and not with one or once the
second is disabled.

```graph
node: web-verb-refused-before-an-ask-unless-granted
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-verb-refused-before-an-ask-unless-granted
```

```graph
node: web-every-verb-asked-is-audited
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-every-verb-asked-is-audited
```

```graph
node: web-the-servers-asks-are-audited
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-servers-asks-are-audited
```

```graph
node: web-a-bounded-write-is-never-sent-once-its-deadline-has-come
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-bounded-write-is-never-sent-once-its-deadline-has-come
```

### 2.14 Alerts and the operator's decisions

**What the server does with a failure, ruled by the operator on
2026-10-14** while reading `toddwbucy/WeaverWeb#43`. Five rulings, each
binding this crate:

1. **Any failure that could lose data becomes a prompt to the operator**:
   the problem, the current status and the immediate options, and the
   operator chooses. **Nothing retries in the background and nothing picks
   a recovery on its own**, since what to do after a possible loss depends
   on context only the operator has.
2. **An `unload` stopped at its save point**, refusing `SavePointNotTaken`
   naming a leg other than `published` (the contract's S9, per section 7.2:
   the run standing at rest, its gate lowered, nothing lost yet), gets a
   prompt with two options: **save point, then unload**, and **force-unload**,
   which loses the state since the last published save point.
3. **A connector is a conduit**: it makes the pipe and passes traffic along,
   and never acts on the agent on its own initiative, per section 8. A
   connector's exit and a broken route look the same to the server: **lost
   contact, raised to the operator, the agent possibly still running**.
4. **Why a thing failed reaches the operator**: the server writes each
   failure's reason to an operations log and shows it on the agent's page.
5. **Everyone holding a grant on the agent, any role, sees its alerts, and an
   alert stays until acknowledged** by a person holding `operator` on that
   agent, the acknowledgement audited.

**An alert** is a row of its own (migration `0019`), its identity `al-` under
the convention section 2 opens with: the agent, its kind, its subject (the
act, a verb or `turn`, or the plane for lost contact), its source (the
server's own door and teardown, `admin` for a line of the box's `admin.log`,
`admin-con` or `gate-con` for a connector's own failure, `trace` for the
agent's trace, migration `0020`), a summary of at most
1024 bytes and a detail of at most 8192, the first record of the act it
concerns where there is one, the options of a prompt, when it was raised and
last occurred, how many times, when contact was restored where it was lost,
a version, and its acknowledgement, when and by whom. The first record is
named by its `au-` shape and no foreign key, since a key on the audit would
let a `TRUNCATE audit` be refused by the key before the audit's own trigger,
which is the guarantee. **Never a turn's text and never a secret**: the reason
is admin's refusal object and stderr, bounded to 2048 bytes, a connector's
fault, the gate's close kind and reason, or a teardown's reason.

**The kinds, and what raises each**, at the door where the outcome is
written or at the teardown:

- `failed`: admin refused a verb (exit 1), a fault proving the act never ran
  (the door's allow-list of section 7.2), the gate stopping or refusing a
  turn, or a save point answered without its confirmation in the prompt's
  sequence below;
- `unknown`: a fault or a cut connection leaving the act's outcome unknown,
  each act still in flight at a teardown among them, **an act whose answer
  the door refused as malformed included** (its ask stays in flight, since
  what the agent did cannot be said), **the server's own `show` excepted**: it acts on nothing, and the teardown's lost contact
  stands for the connection;
- `refused`: a person's ask refused for a system reason, no connection, the
  persons' slots taken, a stalled wait, the audit unwritable, the connection
  lost, outside the ceiling, or a fault of the server's own, **and only where
  the act's authorization stood**, the session standing and a grant carrying
  the act. A failure before that check, a stall or a store error on the way
  to it, is the server's log line at error and never an alert, so **no alert
  is ever raised on behalf of a person holding no grant on the agent**. No
  connection, the slots taken, outside the ceiling and the connection lost
  are reached only past the check. **Not** an authorization refusal (no
  grant on the agent, a grant without the verb), which is the audit's and
  not an operational failure, and **not** a shed request, which by design
  leaves no trace;
- `lost_contact`: a connection on either plane ending for any reason but the
  server's own act. Revocation, rotation, retirement and the halt (one
  reason, "closed by revocation, rotation or halt") and a row naming another
  connection raise nothing; a duplicate's refusal is never admitted and has
  no teardown. The connector dropping, a silent peer, a malformed frame, the
  store unavailable and an admission left incomplete each raise it. An
  admission of the plane notes the restoration on the open alert, which
  stays until acknowledged. **The loss is raised where the connection's
  entry comes out, under the row's lock**, and a new admission of the plane
  is decided under that lock too, so a restoration is queued after the loss
  it restores and the one worker applies them in that order; a note dropped
  on a full queue drops alone and reorders nothing;
- `save_point_missed`: the prompt of ruling 2, read from admin's object by
  allow-list: an `unload` refused `save_point_not_taken` whose `missed` is
  `answer`, `finished` or `member_dead`;
- `data_at_risk`: a refusal that could have lost data and leaves no web
  option, `save_point_not_taken` naming `published` and `boundary_unverified`,
  each explaining the problem and the status, cleared on the box;
- `data_lost`: **a loss that already happened**, on the operator's ruling of
  2026-10-15, with no options: the trace's `load` event carrying `reset`,
  the load having reset the agent to its latest save point, its reason
  (`no-clean-unload`, or `forced-unload` where a forced unload ended the prior
  run without its leave save point) named. Read by allow-list from the
  event's payload, live or replayed, and **raised once ever per prior run**,
  so a replay or a backfill of the same event raises nothing again. The load
  verb's own answer carries no reset, and the trace's `unload` event's
  `forced` says by its own definition nothing of a save point lost, so a
  forced unload's loss is the `forced-unload` reset of the load after it and
  is not inferred from the unload.

**The connectors' entries** (act 12, PR 2; the operator's rulings of
2026-10-14 and 2026-10-15): a connector sends log entries, not logs, so
that alerts can be generated for the operator; what it meets is written to
its own log first and then sent upstream as an `entry` frame, identified by
the connector's run, drawn at its start, and a sequence, and acknowledged by
`entry_ack`. **Every entry is one line of the operations log**; **an alert is
raised only for an entry that did not come through WeaverWeb**:

- **admin-con reads the box's `admin.log` through the weaver-admin
  service**, on one `log` connection on the service's socket (section 7.2,
  `weaver-admin-operator-contract` section 8.6 at WeaverAgent `265a332d`),
  and reads no file. Each message is one entry: a line passed along as
  admin wrote it, a line that is not one JSON object as text, `unparsed`, a
  line past the service's bound as an `oversized` marker, and the service's
  truncation or replacement of the file as a discontinuity. **Every gap is
  marked**: any close of the connection is a discontinuity, and so is an
  opening admitted after a refusal or a failed opening, since lines
  appended meanwhile were not read. A reopening backs off on steps from 1
  to 30 seconds, waiting between half of each step and the whole, and only
  a connection that proved itself, one that carried a message or stood for
  30 seconds, starts the steps again, so a service that admits and closes
  at once is reopened on the growing wait. `log_behind`, the service's word
  that admin-con fell behind, is reopened at once, unless no line was read
  since the last `log_behind`, when it waits on the backoff. **A malformed
  message closes the connection and is marked**: a line that does not
  parse or passes the bound raises `service_malformed`, and any other
  refusal on the standing connection (`ask_malformed` among them) raises
  `service_<word>`, each with a discontinuity and a reopening on the
  backoff. A refusal of the opening by `log_unread`, or by a word that says
  admin-con or its config is at fault, raises one failure entry per change
  of word and not one at every retry, an admission clearing it; `full` and
  `opening_late` raise none. **Every refusal of the opening is retried on
  the backoff**, the three defect words `version_unknown`,
  `purpose_unknown` and `name_refused` among them, so a service upgraded or
  a name mended while admin-con runs is taken at the next opening, at the
  cost of one opening every 30 seconds. Beside each line stands one field **the
  service judges and admin-con carries: `own`, the message's
  `through_service`**, true where the line names the service's account as
  its caller or peer, an act that came through WeaverWeb. A
  line that is not own is an act on the box by another party, the operator
  using admin directly, and its refusal is classified by the doors' own
  allow-lists: **an `unload` stopped at its save point on a leg at rest
  raises the save-point prompt**, `published` and `boundary_unverified`
  raise `data_at_risk`, any other refusal `failed`, and the relay's refusal
  of another party `failed` too. An answer, by its kind, raises nothing. An
  own line raises nothing, the act asked through WeaverWeb having raised its
  alert at the door, so **no act raises twice**. **The alert says what
  happened and admin's own word on it, and no more**: the verb, admin's
  refusal object or outcome, and admin's time, and for the relay that a peer
  other than admin-con was refused; never the line's caller uid, command
  line or boundary digest, facts about the box every grant holder's panel
  has no need of, which the operations log keeps whole;
- **a connector's own failure** raises `failed` from its source, its subject
  the failure's kind: admin-con's `ceiling_not_read`, `trace_relay_refused`,
  `service_<word>` for a word of the service that says admin-con or its
  config is at fault, or for `log_unread`, and `service_word_unknown` for a
  word outside a kind's shape (lowercase letters and underscores, 64 bytes
  with its prefix), the word quoted in the message and cut at 48 bytes,
  since the door refuses a kind outside that shape and closes the link, and
  either connector's `link_outage` (the outage's
  length, once the link is back) and `entries_dropped`.

**At least once, taken once, bounded.** An entry stays in the connector's
backlog until acknowledged, and is resent on the next connection; the
server holds the highest sequence it took of each run (migration `0020`), so
a resend after a lost acknowledgement, a reconnection or its own restart is
acknowledged and taken no more, and **an entry the store did not take closes
the connection**, so no later entry moves the run's mark past it. **An entry
is acknowledged only once durable**: its row enters an inbox in the
transaction that moves its run's mark, and a worker applies it from that
copy, **each row claimed in a transaction of its own** (`FOR UPDATE SKIP
LOCKED`, so no two drainers, of one process or two, ever apply one row) and
held to the store's bound: its alert raised and kept on the row, then its
line written, then the row deleted, all committed with the claim; a drainer
that fails, dies or passes the bound mid-row ends the transaction, its
commit never sent once the bound has come (section 7.2), the claim and any
raise rolling back and the row due again. A row's back-off is bounded and
read the same way: logged as not backed off, it was not sent, and the row is
due again as it stood. **The worker and the drainer live and
die with their listener**, ended at its stop before its lock is released, **in
the order the work flows**: the connections closed and drained, their
teardowns raising, then the worker writing what was queued, held to a
bound, then the drainer, its unfinished row standing for the next start; a step that fails leaves the row for the next look, the alert
never raised twice, the line written at least once, and a restart drains
what stands. **A row that keeps failing holds no other**: its next try backs
off, doubling to five minutes, and the drain goes on past it; it is kept,
never deleted. **The drain is fair**: due rows are taken by when each is
due, a fresh row's take or a failed row's backed-off try, so a row that
failed is never chosen ahead of one not tried since, however slowly its
failures come. **The row keeps the entry as the text of its JSON**, as the
door's parser rendered it, so no second parser refuses what the door took
(`jsonb` refuses a NUL escape the door's takes), and an alert's text
carries U+FFFD for a NUL, which PostgreSQL's text holds none of. The server's own raises from the doors and teardowns stay
best-effort, dropped and counted, being its observations and no delivery. The
backlog holds at most 1024 entries and 1 MiB, the oldest dropped first, the
drops counted and reported as one entry once there is room. **An
acknowledgement the server dropped never holds a window**: the server sends
it without waiting and drops it where its write queue is full, and a
connector whose window has waited a silence bound with nothing acknowledged
sends it again, which the server's mark takes once and acknowledges again;
the bound runs from the last acknowledgement or resend, an instant no push
moves, so a steady stream of entries never postpones it.
**Every shape a connector sends is one the door takes for its source**, its
fallbacks included: an `admin_log` entry past the bound is `admin_log`'s own
`oversized` marker, and a connector's own entry past it the failure shape. **Nothing on a
connector waits on an entry**: `admin.log` is read by a task of its own
over the service's `log` connection,
an entry is queued without waiting, and the connection's pump sends at most
sixteen unacknowledged at once on the write path every frame takes. **The
door checks an entry once**: its run and sequence, its source on the
plane's allow-list (`admin_log` and `admin-con` on the admin plane,
`gate-con` on the gate plane), an object within 16 KiB, and its source's
shape; anything else is refused as malformed.

**One open alert per agent, kind and subject**: a unique index over the
three where the alert is unacknowledged, and one insert that resolves its
conflict on that index, so raisers at once leave one alert counting them all,
and a flapping link raises one alert and not hundreds. A repeat takes the
latest reason, moves the last occurrence, the count and the version, and
clears a restoration; an occurrence after an acknowledgement opens a new
alert. The subject is in the key so that a refused `load` and a refused
`stop` stand as two alerts rather than one rewritten.

**Raising never waits.** The connection task, the teardown and an ask hand a
failure to a bounded queue of 256 and go on; a worker of its own writes the
alert, its store write bounded at ten seconds, then the operations log's
line naming it. A full queue drops the failure and counts the drops, the
count logged at error, so a stalled store or a full disk never holds a
connection, a teardown or an ask. **The line and the store agree in each
outcome of the raise** (this document's election of 2026-11-12):

- **Raised**: the line names the alert, and the alert stands.
- **Refused by the store**: the line names none (`"alert": null`), no
  alert stands, and the worker logs the refusal at error.
- **The bound passes first**: the raise is never sent, its deadline read
  before it is polled (section 7.2). The line names none, no alert stands,
  and the worker logs the bound at error, one statement's flight excepted
  (section 10).

The worker's note of a restoration on the open lost-contact alert is
bounded and read the same way: logged as not noted, it was not sent.

**The operations log** is a file the server appends one JSON line to per
failure: the time, the agent, the plane, the act, the first record, the
principal, the outcome or refusal, the alert's kind and summary, the
reason's fields and the alert's identity. Its path is the config's
`operations_log`, **with no default in the code**: the install sets it under
`/var/log`, and no host path enters the repository. The server refuses to
start where it is missing or cannot be opened for appending, and opens it
per write with append, so a rotation needs no signal. A line that cannot be
written is logged at error.

**Seen by any grant, acknowledged by `operator`**: the agent page lists the
agent's alerts, open first, newest first, each with its reason; `GET
/agents` shows each agent's open count; the reading surfaces' nav shows the
person's open alerts across the agents they hold a grant on. **An
acknowledgement names the version it read** (`POST
/agents/{ag}/alerts/{al}/ack`) and takes the admin writes' order of section
2.13: the identities parsed; the session; the grant check, no grant answered
as an unknown agent (404) and a grant without `operator` refused (403), each
with one refusal record; the alert resolved on that agent (unknown: 404, no
record); the first record, target kind `alert`, action `acknowledge`; then
one transaction under the identity exclusion re-checking the session and
the `operator` grant and acknowledging only where the version still stands
and nothing acknowledged it first, with its outcome. **A repeat landing
between the page's read and the acknowledgement is refused as stale**
(409, the outcome `failed`), so nothing is acknowledged unseen.

**A plane the server cannot reach is state on every page, not a record**,
on the operator's ruling of 2026-10-14 on `toddwbucy/WeaverWeb#15`: how
the agent behaves when its connector goes away is the box's, and what this
crate owns is what it shows when it cannot reach a connector, whatever the
cause (the connector stopped, a route or firewall changed, the box down).
For each live agent the person holds a grant on (any role, an enabled
person's, as the alerts are scoped), a plane whose credential is live and
whose link is not connected, one never connected since registration
included, is a banner above every signed-in page naming the agent by box
and name: **"agent unavailable, admin-con down"** for the admin plane and
**"turns unavailable, gate-con down"** for the gate plane, with since when
where the row knows it. A retired agent's planes hold no live credential
and show none, and nothing shows of an agent the person holds no grant on.
The banner is derived from the register at the read and clears by itself
once the plane is admitted again; the lost-contact alert stands beside it
until acknowledged. **The page re-reads it by itself**: the banners are a
fragment (`GET /availability`) that the vendored htmx re-fetches every 15
s with no inline script, the agent page's connectors are another
(`GET /agents/{ag}/availability`), and its load state and verbs a third
(`GET /agents/{ag}/run`, section 2.13), each through the session gate and the
grant scoping as at the page's load, an agent without a grant answered as
an unknown one. **A re-fetch is not the person's use**: it checks every end
of the session but leaves its last use as it was, so an open tab never
holds an idle session open, and an ended session's re-fetch answers 401,
which the page's htmx configuration swaps in, its banners going. **"Last
heard"**: the agent page shows, for a plane whose connection stands, how
long since the server last read any frame from it, heartbeats included,
kept per live connection in the listener's memory and never written per
heartbeat; for a plane that is down, since when. The connector's heartbeat
and the silence bound of section 8 stay the check; the page only reflects
what the listener knows, within its 15-second re-fetch.

**The prompt** is shown on the agent page as a `<dialog open>` with the
problem, the status and **only the options the person's grants and the
connection's ceiling carry**, server-rendered with no script, and on the verb
page that met it, which states the same and sends the person to the agent
page to choose, the alert landing through the worker. **Choosing an option
does not acknowledge the alert.** A choice (`POST
/agents/{ag}/alerts/{al}/choose`) is admitted as any ask, answers a person
without a grant on the agent as an unknown agent before the alert is
looked up, resolves the open prompt carrying the option, and runs in a task
the request cannot cancel:

- **save point, then unload** is the person's two asks through section
  2.13's path, each admitted, held, recorded and audited as any ask. The
  `unload` is asked **only on the save point's hash-confirmed answer**:
  exit 0, kind `save_point_taken`, and a report naming its save point's
  digest, of at most 256 bytes, no space and no control. Since
  `toddwbucy/WeaverAgent#158` that answer means the published copy was read
  back and digests to its manifest line, per the contract's section 5, and
  **the prompt promises no more**: the read-back is served from the page
  cache, so durability on the device rests on admin's syncs before it. Any
  other answer stops the sequence with no `unload`; a refusal or a fault has
  raised its alert at the door, and an exit 0 without the confirmation
  raises one of its own;
- **force-unload** is the person's one ask.

**A recovery holds exactly one of the person's places for its whole life**:
the choice's one admission is handed to each of its asks and back, held
across the wait for each answer and the next ask, and given back when the
choice ends. Released at an ask's enqueue, a choice would wait on its
answer, unbounded, holding nothing, and a person could pile such waits up
past their share; admitted again for each step, one recovery would take
two places, and the person's other asks could shed its own steps.

The page shows each step's status, or, past the silence bound, that the
choice runs on and its outcomes are written when admin answers; through
htmx the steps are drawn below the decision pane (section 2.13), a refusal
at its own status. **A step the server refused to ask takes the status an
ask in place takes** (section 2.8), with or without htmx: the same rule
answers both. A sequence stops at its first refusal, so the steps carry at
most one: a grant's or the ceiling's refusal at 403, the same verb held in
flight at 409, admin-con not connected, busy, lost or the ask stalled at
503, and no grant answered as an unknown agent, at 404 with no steps.
admin's own refusal is an asked verb answering, at 200. **A fault is not a
state to draw**: a step that met the server's own failure answers 500, and
htmx leaves the pane as it stood; what was taken before it is in the audit
and the row. **A held second verb is no alert**: a person's second press
is not a system reason, and its refusal record is its trace.

**`show` cannot tell S9 from S2 on the wire**, a run at rest after a missed
save point and an idle one both answering `State { state: Idle }`; **an S9
entered on the box raises the prompt from its `admin.log` line** since act
12's PR 2, the refusal of another party's `unload` being classified by the
same allow-list as the door's.

```graph
node: web-raising-an-alert-never-waits
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-raising-an-alert-never-waits
```

```graph
node: web-one-open-alert-per-agent-kind-and-subject
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-one-open-alert-per-agent-kind-and-subject
```

```graph
node: web-an-acknowledgement-names-the-version-it-read
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-acknowledgement-names-the-version-it-read
```

```graph
node: web-unload-follows-only-a-confirmed-save-point
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-unload-follows-only-a-confirmed-save-point
```

```graph
node: web-an-alert-only-for-what-did-not-come-through-weaverweb
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-alert-only-for-what-did-not-come-through-weaverweb
```

```graph
node: web-a-connectors-entry-is-taken-once
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-connectors-entry-is-taken-once
```

```graph
node: web-a-connector-never-acts-on-the-agent
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-connector-never-acts-on-the-agent
```

### 2.15 The Hugging Face account and the model pulls

**Hugging Face is the one model source**, on the operator's rulings of 2026-11-16 (setup
pages), and its layout is the declared standard for an agent's models. This section
holds the console's side: the account, the client, the pull, its record and the cache.
What the console serves an appliance from the cache, the size a box asks for and each
file of its picks, is section 8.3's, where Weaver Web moves the model to the appliance
and the appliance contacts no model source. The cache is read to serve a box, by blob,
and never written by one. The decisions this section takes are this document's election
of 2026-11-16.

**The account is one row, a console setting, written by an admin alone** (migration
`0024`). It holds the account's name and the token's role as Hugging Face's `whoami-v2`
answered them, the token sealed, when it was set and by whom, when it was last checked,
when Hugging Face last refused it, and a version every write checks against the page's
read. An admin connects it, checks it again and disconnects it at
`GET /admin/hugging-face`, three writes in the admin writes' order of section 2.13, each
audited with the admin as principal and the target kind `hugging_face`, which names no
row. **A connect checks the token against `whoami-v2` after the admin gate and before
its audited write**, so a token Hugging Face refuses saves nothing and is one refusal
record, as the admin gate's refusal is, and a person without an admin grant causes no
request to Hugging Face. A check asks `whoami-v2` again with the stored token: an answer
records the account and role and clears a refusal, and a refusal records when, and the
setting stands until a disconnect. The page sits among IAM's sub-tabs for an admin,
named Hugging Face (section 6.1). A read-only or a read-write token is taken and shown
as what it is, and a fine-grained one as fine-grained. The console writes nothing to
Hugging Face, which the rulings keep for an explicit push in Train, and no write path
exists. The version is drawn from a sequence, so it is never repeated across a
disconnect.

**The token is sealed, the stated exception to the digest rule** of sections 2.8 and
2.13. Every token the console issues is kept as its digest, because the console only
checks it. The Hugging Face token is the one credential the console presents outward,
which a digest cannot serve. It is sealed with ChaCha20-Poly1305 (`ring`) under a
32-byte key in `authority_dir`, with a fresh nonce for every seal, and the store holds
the ciphertext and the nonce alone. `authority init` writes the key, `authority rotate`
carries it into the new set, and for an authority made before it, the host command
`authority seal-key` writes it under the authority lock, audited as the host's, and
refuses to overwrite. The server reads the key where it uses it, so a key written while
it runs serves without a restart. **A lost key means the operator enters the token
again**: the row's seal no longer opens, and the page says so and offers the connect. A
dump of the store holds no usable token. The token enters no page, log line, audit
record or error, and the form that carries it is answered under `no-store`.

**The client** (`src/hugging_face/`) speaks to `https://huggingface.co` alone, fixed,
with no mirror key. It reads a repository at a revision through `GET
/api/models/<repo>/revision/<revision>?blobs=true`, which answers the commit, `gated`,
and every file with its size, its git blob id and, for a file kept in LFS, its SHA-256.
**Every download names the 40-hex commit and never a branch**
(`/<repo>/resolve/<commit>/<path>`). It follows the redirect Hugging Face answers, to a
CDN host for an LFS file and to a relative path for a file kept in git (both measured
2026-11-16), and **`Authorization` goes to `huggingface.co` alone**, never to a host a
redirect names. Whether the account may fetch a gated repository is read from a `HEAD`
of one of its files through the commit, its redirect not followed: Hugging Face refuses
a gated file the account lacks with `x-error-code: GatedRepo`, and the console shows
the repository's page, where the terms are accepted, and a check again. **The client
reads no proxy from the environment**: reqwest reads `HTTP_PROXY`, `HTTPS_PROXY` and
`ALL_PROXY` whatever its features, and the client speaks to its one fixed endpoint
directly, so the token reaches no host the operator did not name.

**A pull is one row, and each of its files another** (migration `0025`). The pull's row
names its identity, `mp-` and sixteen lowercase hex, the repository, the commit, the
account's name as `whoami-v2` gave it, the person who asked, when it was asked and when
it finished, and its state, `queued`, `running`, `verified`, `failed` with its reason,
or `cancelled` naming the admin who cancelled it. Each
file's row names its path, its size, its SHA-256, its git blob id, the bytes done and
its source, `downloaded` or `found`. That is the rulings' record: the repository, the
commit, every file's SHA-256 and size, the account that pulled and the time. Hugging
Face publishes a git blob id and no SHA-256 for a file kept in git, so for such a file
the console computes the SHA-256 as it writes and compares the git blob id. An admin
asks a pull, audited with the target kind `model_pull`, through the connected account
or, with none connected, with no token, as a public repository allows. **A pull asked
through an account never runs without its token**: where the account is disconnected or
replaced, or its seal no longer opens, the pull fails saying so before any request.
**The account is read again before each file and before each retry**, so a pull whose
account is disconnected or replaced while it runs stops there and fails saying so. **An
admin cancels a running pull** on the Hugging Face page (`POST
/admin/hugging-face/pulls/{mp}/cancel`), in the admin writes' order of section 2.13,
audited with the target kind `model_pull`: the identity is parsed to its `mp-` shape, a
pull no one knows is not found and one that has ended is the ask's fault, each recorded
nowhere, and the write ends the pull `cancelled`, naming the admin. The running file
stops at its next read or wait, and **its partial stays**, so a later pull of the same
file resumes from it by range. A blob's check or a partial's hash already under way
finishes first, and the file then stops before its blob takes its name, its link is
written or it is recorded. A cancel whose answer was lost still stops the running file,
since it may have landed, and where it had not, the puller takes the pull again from its
partial. A queued pull is cancelled the same way and never runs. **An ask is queued and
never waits for the work that runs** (migration `0035`; the operator's words of
2026-11-29: a pick made while work runs is "an acknowledgement and that task is put in a
queue for the background process to take care of while the operator continues"): every
pull is asked `queued`. The queue holds eight pulls, queued and running together
(`model_pull::QUEUE_BOUND`), and an ask past them is refused saying so, writing no row.
**Several pulls run at once** (migration `0037`; the operator's words of 2026-11-29: "So
why can't we download more than one thing at once? That should be possible. This is
Weaver Web, not an agent we're talking about here."), up to the config's
`model_pulls_at_once`, 3 by default and refused at load outside 1 to 8; each running pull
holds one download slot. **A pull's found parts are checked first, apart from the
download slots**, at most `model_pulls_at_once` checks at once, so a long check never
holds back another pull's download: a queued pull's check stage runs step 1 and step 2 on
each part, records each found part, and marks each other part to be fetched (its blob
missing, or its check failed); a pull whose every part was found ends verified there and
never takes a slot. **The oldest checked pull, by when it was asked, takes the next free
slot**, counted and written under one advisory lock (`PULL_SLOTS_LOCK_KEY`), since a
unique index cannot count to three, and taken only where its row is still queued, so a
cancel that lands first is never undone. It waits queued, saying why, where:

- **another pull still downloads one of its files**, the same blob of the same
  repository, its row running or its task still holding it (a re-pick writes the pull
  it replaces `cancelled` before its task hears the cancel), since its partial is the one
  file both would write: once that pull ends, this one finds the blob and fetches
  nothing;
- **the space**: the free space, less the bytes the running pulls still owe (each file
  not yet verified, less its partial), does not cover its own ("waits for space: N GB
  still owed to the downloads that run"); with nothing running it is never held back,
  and its step 3 refuses it where the disk is too small.

**A waiting pull holds no other back**: the dispatcher passes over a checked pull that
waits and gives the slot to the next one that can run. The page says what a queued pull
waits for: its check, the space or another's file in the words above, or a download
slot, all of them taken; never a count of the downloads ahead, which misleads where
several run (the fix round of 2026-11-29).

The download stage takes up each part not yet verified: its blob's kept check is read,
and **a blob standing at the part's size is hashed even where the check stage found the
part wanting**, so a blob another pull renamed into place meanwhile is found, its kept
check written or not, and never fetched from zero; a blob standing as it stood at a
failed check, by the fingerprint that check read, is not hashed again, the puller
remembering each failed check in memory. **One writer per partial**: a
download takes an exclusive lock on its partial, never waiting for it, and holds it to
the rename; where another holds it, the pull stays running and is taken up again after
a pause. A task's hold on its pull is given back however the task ends, a panic
included, and a stopped puller spawns no task. **A re-pick cancels the pull it
replaces** where it still waits or runs and no other setup's role names it (the
Planner's reading of 2026-11-29), in the pick's transaction, and the puller is told
before it is woken for the new pull; an adapter's drop leaves its pull as
it stands (section 6.2). The pages draw a part marked to be fetched as its download with
its bar, never as found. A pull running when the server stops resumes at the next start,
and the queued ones are checked and wait their turn. An idle puller reads the store again at least every 15 s, so a pull whose
ask's answer was lost, and which landed after the ask had returned, still runs. The
Hugging Face page's section on the cache shows whether `model_cache` is set, its free
space, and the latest twenty pulls with their record and progress, a queued or running
pull with its cancel, re-fetched every 15 s through the session's background read. The models page
that asks a pull is a later act's.

**The cache is the directory `model_cache` names**, optional and with no default. Unset,
a pull is refused and the page says why. Set, the server refuses to start where it is
not an absolute path to a directory the server can create a file in. The install sets
it, inside the Weaver Web install on an appliance's console and to the user's Hugging
Face cache on a host, so a host's models already pulled there are found, and no path
enters this repository. On a host the console is the only account that talks to Hugging
Face and the only writer of that directory, and agents read the model in place,
read-only, through a group (the operator's rulings of 2026-11-16 (setup pages), items 11
and 13 of their addendum). **The console writes Hugging Face's cache layout itself**, so
no Hugging Face tool is needed on the machine:

- `models--<owner>--<name>/blobs/<id>`, where `<id>` is the SHA-256 for an LFS file and
  the git blob id for a file kept in git, and `<id>.incomplete` beside it while the file
  downloads
- `snapshots/<commit>/<path>`, a relative symbolic link to its blob, written under a
  random name beside its place and renamed over it, so a reader meets the old link or
  the new, and no file of a fixed name the repository holds is replaced by the staging
- no `refs/`, since the console reads by commit and a branch's ref would move what
  another tool on a host reads as that branch
- no lock file, since the one puller never runs two pulls that write the same blob at
  once, and on a host the console is the only writer
- no file mode: every file is created under the process's umask, and a host's group read
  comes from the directory's group and the service's umask, which the host's setup sets
  outside this repository

**A file's pull takes six steps.**

1. The repository's identity and every component of the file's path are checked first:
   no `..`, no absolute path, no empty component, no NUL. A refusal comes before any
   write.
2. Where the file's blob stands and hashes to the expected identity, the file is
   recorded as found and not fetched, and its snapshot's link is written again, so a
   blob another snapshot of the repository holds serves. A blob that does not hash to it
   is not trusted and is fetched again. The blob is opened without following a symbolic
   link and without waiting, so a FIFO at its name opens at once and is refused as not a
   regular file, and the one puller never waits on it. **A blob's check is remembered by
   blob** (the operator's walk notes of 2026-11-29: "Cut the reads"; migration `0036`):
   each check that verifies a blob keeps its SHA-256 with the fingerprint the check read
   before it hashed (the file's device, inode, size, modification time and change time),
   and a later step 2 that reads the same fingerprint takes the kept SHA-256 and reads
   no byte of the blob. Any other fingerprint hashes the blob again and keeps the new
   check, so a write to the blob, its replacement or a moved modification time is read
   again; a write during a hash leaves a fingerprint the next check does not match. A
   model a second setup picks costs one stat and one row per blob, not a read of every
   byte. The base's identity is already computed once per repository, commit and choice
   (section 6.2), never once per pull.
3. The free space is checked against the bytes this run has yet to write: the file at
   hand and the files after it, each less what its partial holds, a later file whose
   blob stands at its size counting nothing, since step 2 finds it, and a blob two
   paths share counting once, since its partial and its name are its identity's. A file
   verified earlier in the run is not counted again. Too little refuses before any
   byte, and the page says how much is needed.
4. The file is fetched through the commit, following the redirect, with `Authorization`
   sent to `huggingface.co` alone.
5. `<id>.incomplete` is opened without following a symbolic link and written while it is
   hashed. An interrupted file resumes by range, after the bytes already on disk are
   hashed again, and a server that answers the range with the whole body restarts the
   file from its first byte. A read that brings no byte within 60 s is a stall. A stall
   or a cut is retried by range after a pause of 5 s times the setbacks so far, and the
   sixth setback fails the pull.
6. The digest is compared. Only a match renames the file to `<id>` and links the
   snapshot, and the blob's check is kept, its fingerprint read after the rename, so the
   next pull of it reads none of it. A mismatch removes the partial and fails the pull
   with its reason. A check that cannot be kept is logged and costs a later read, never
   the file.

### 2.16 Claude Code beside the console

**Claude Code drafts a wire and its test beside the console, and a second service runs
that test**, on the operator's answers of 2026-11-30 to the Executor's plan of
2026-11-29 (`docs/project/brief-2026-11-30-claude-code-on-the-console.md`). That test is
the **pre-push check**, a quick check of function before code reaches an agent and never
a test of one (section 6.3). The Loop page is their first reader and is not this
section's: from the checkpoint of 2026-12-15 it carries Claude Code's strip, through the
same asks and for an admin as every page of this section is, the operator's rulings of
2026-12-02 having everyone sign in as the administrator for now. **The chat window is the
fixture, and the coding model in it the operator's choice**, Claude Code the first: any
model in it runs as its own user, headless, writes only to the drafts folder, hands back
each draft as a pair, the code and its test, and has its test run as the pre-push check
with no network. The two services, their units and what each directive guards are
section 8.4's. This section holds what the console sees: the asks, the credential, its
check, the switch and the record.

**Neither service is the server's child.** `weaver-claude` runs Claude Code on the drafts
folder, and `weaver-wire-test` runs a draft's test with no network. Each is a binary of
this repository run by its own unit, and each listens on a local stream socket whose one
client is the server. The server starts no program, switches no user and reads neither
credential, so section 9's privilege row holds unchanged and the two binaries are files
it scans like any other.

**The asks.** One request line of JSON, its `ask` member naming it, and one answer line whose one
member names its kind (`sent`, `run`, `file`, `missing`, `credential`, `tested` or `refused`), over
a connection the service admits only where the peer's uid, read from the socket at its
accept, is the one its config names; any other is answered `refused` with the word
`not_admitted` and closed. A refusal carries a word and a message, and a message never
repeats what the ask carried: a line not of its shape is `malformed`, naming the line and
column alone. At most eight connections are served at once, and one ask line is at most
2 MiB, read within 10 s, and **whole only at its newline**: a line cut before it, its
writer gone, is refused `malformed` and never done, since its client records an ask whose
line was not written whole as not sent. Every bound is a constant with its entry in `src/timeouts_tests.rs`.

| Ask | Served by | Carries | Answer | Bounds |
|---|---|---|---|---|
| `send` | `weaver-claude` | the message, and the context: named files of the drafts folder or texts the server sends | a run's identity, `cr-` and 16 hex digits, at once; the run goes on in the service | message 64 KiB, context 1 MiB in all, one run at a time (a second is `busy`), 15 min |
| `run` | `weaver-claude` | a run's identity | its state (`running`, `done`, `failed`, `cut`, `stopped`), the files it wrote, each with its size and SHA-256, and the SHA-256 of the fixed prompt it ran under (`prompt_sha256`; absent from a service built before it), which an object saved from the run's pair names (section 6.3) | 2 s |
| `read` | `weaver-claude` | a path relative to the drafts folder | the file's bytes, base64 | 1 MiB; a path leaving the folder, a link on the way, or a file that is not regular is refused |
| `missing` | `weaver-claude` | nothing | the missing-primitives report the last run wrote, read against its shape | 256 KiB |
| `stop` | `weaver-claude` | a run's identity | the run ended | 10 s, then its process group is killed |
| `credential_set`, `credential_check`, `credential_clear`, `credential_status` | `weaver-claude` | the kind and, for `credential_set` alone, the value | the status below, never the value | value 8 KiB, check 30 s |
| `test` | `weaver-wire-test` | a draft's name: a lower-case letter, then lower-case letters, digits and `_`, at most 64, neither `test_` first nor a fixture's module (`bad_name`) | `tested`: the draft, its end (`passed`, `failed`, `cut`), its exit, its time in milliseconds, its output's tail, standard output and error together, the count of every byte it wrote, the Python version the runner checked (`python`, major and minor) and the SHA-256 of the wire and of the test it ran (`wire_sha256`, `test_sha256`), each absent from a runner built before them, what an object's pass is recorded against (section 6.3); refused `wrong_python` where the Python is not the version the config names, `no_isolation` where the test cannot be held apart (section 8.4), and `failed` where it cannot start for another reason | 120 s, 256 KiB of output kept, one test at a time (a second is `busy`); a draft file 1 MiB, read as `read` reads one; **the answer's line at most 1,573,888 bytes** (`ANSWER_BOUND`): JSON escapes a control byte to six, as `\u0001`, so the kept output answers in at most six times its bytes, and 1 KiB holds the rest, so a client reads the answer within that and not within 256 KiB |

A run asks Claude Code once, `claude -p`, in the drafts folder, with its tools limited to
reading and writing files there: no shell tool and no web tool. Claude writes code and
tests and runs neither; `weaver-wire-test` runs them. **That holds because nothing in the
drafts folder can make Claude Code run a command**: its project settings carry hooks,
which run shell commands, and its MCP configuration and memory files carry servers and
instructions, so the run reads none of them. It runs in safe mode, which loads no hook,
MCP server, memory file, skill or plugin; it reads the user's settings alone, those in
its own config folder in the service's state folder, never the working folder's; it
takes no MCP configuration but one named on its command, and none is; its writes are
allowed under the working folder alone and denied to `.claude/`, `.mcp.json`,
`CLAUDE.md` and `CLAUDE.local.md` there; and `weaver-claude` refuses a `send`, as
`planted`, while any of those four stands at the drafts folder's root. The tools allowed
are a constant of `weaver-claude`, never taken from an ask. **The missing-primitives report** is the file
`missing.json` at the drafts folder's root, one JSON object whose one member `missing`
is a list of objects each holding `primitive` and `why`, both strings; a file of any
other shape is answered as unreadable, never as an empty list. This is this document's
election of 2026-11-30, and the Loop act may widen it.

**The credential is one, of one named kind** (the operator, 2026-11-30: "pasted on the
page, and stored only in Claude Code's own folder"). Claude Code reads an API key from
`ANTHROPIC_API_KEY` and a long-lived token from `CLAUDE_CODE_OAUTH_TOKEN`, and where both
stand the key wins and the work bills to the API. So `weaver-claude` keeps one credential
of one kind, `api_key` or `oauth_token`, in its own state folder: a file of its own at
0600, written to a temporary file in that folder and renamed into place, holding the
kind, the value, when it was set and the last check's outcome and time. A `set` replaces
whatever stood, of either kind. `clear` removes the file. **The value crosses the
server's memory once**, in the `set` the admin's post becomes, and lands in no row, file,
log line, audit field or answer of the server's. The page says so. Its other way in, the
file placed at install with root's authority, is the runbook's.

**The status** answers, under its `state`, `not_set` where no file stands; `set` with the
kind, the date it was set, the last check's outcome and time, and `warn`, true for a token
eleven months or more after it was set; or `unreadable` with the reason, where a file
stands that is not the service's own, may be read by a group or others, or is not of its
shape. Never the value or any part of it.

**The check** (the operator, 2026-11-30: "show the date it was set and warn at eleven
months, plus a button that spends one turn to check it"):

- **An API key** is checked by a token count of a one-word message, which the API does
  not bill: 200 is `accepted`; 401 and 403 are `refused`; no answer within the bound, or
  any other status, is `unreachable`. The page says "accepted", never "works", since a key
  whose organization cannot pay passes this check and fails on a real message.
- **A token** has no free check. The status carries the date it was set and, from eleven
  months after it, a warning, since such a token lasts a year. Its check is the one turn:
  a minimal `claude -p` turn with no tools, whose exit 0 is `accepted` and whose refusal
  for authentication is `refused`. The page's button says it spends one turn of the
  subscription.
- The check runs in `weaver-claude`. The server sees `accepted`, `refused`, `not_set` or
  `unreachable` and the time.

**The posture.** These gates hold in order, and each is tested:

1. **The switch.** `claude_code` in the server's config is off by default. While it is
   off, every page of this section answers 404 and the server never opens either socket.
2. **The admin grant**, read in the identity transaction at each ask, as an admin write
   reads it (section 2.13).
3. **Every ask is audited** through the audit's one writer: a first record before the
   ask and an outcome after, with the person, the ask and its sizes, and for `send` **the
   message text itself, bounded at 64 KiB**, since the operator asked that what is sent to
   Claude Code be recorded. A turn's text enters no record (section 2.13); a message to
   Claude Code is the console's own act, spending the console's credential, so it does.
   The credential's value enters no record.
4. **Each socket admits the server alone**, by the peer's uid at every accept.
5. **The spend is bounded:** one run at a time, 15 minutes each, and the switch.

**The server's half** (`src/surfaces/claude_code.rs`, `src/claude/client.rs`,
`src/store/claude.rs`, migration `0040`). Where the switch is on, the config names both
sockets, `claude_socket` and `wire_test_socket`, each absolute, or the server refuses to
start; while it is off they are not read, the surface is not mounted, and no client is
made. The surface is one path, `POST /admin/claude-code/ask`, whose body is one ask of
the table above as JSON, at most 2 MiB; its answer is the service's answer line, as JSON,
under `no-store`. The two pages of the paragraph below ask the same asks through forms,
over the one core, and the Loop page's draft route (section 7.4), mounted with them,
asks `read` through it too. An ask takes the admin
writes' order (section 2.13): **the body is parsed and measured first**, a body not of the
vocabulary answered 400 and a message past 64 KiB, a context past 1 MiB, a value past
8 KiB or a line past 2 MiB answered 413, each before any record, so the record holds
every message whole; then the admin gate, whose refusal is one record; then, in a task a
dropped request cannot cut, the ask's first record, with the target kind `ask` naming the
ask's own identity (`ca-` and 16 hex digits), and **the ask's row in the identity
transaction that re-checks the grant**, a grant gone since the gate refused there with
the first record's `failed` outcome and no socket dialed. The row (`claude_ask`) holds the
ask's word, its line's size, for `send` the message whole and the context's count and
bytes, for `run` and `stop` the run named, for `read` the path, for `test` the draft, and
for `credential_set` the kind and the value's size alone. Only then is the service
dialed. **The outcome is `ok` where the service answered with anything but `refused`**,
a `send`'s run (`claude_run`, its `cr-` identity, the ask and the person) committed with
it; **`failed` where it answered `refused`**, its answer carried to the admin as it came;
and `failed` where the ask was not sent, its socket unreachable or its line not written,
answered 502 naming the step that failed and never the ask. **An ask sent and given no
readable answer has an unknown outcome**: the service may have acted, so no outcome is
written, as section 2.13's store leaves an unknown commit's, the first record standing
alone as a crash leaves one, an error logged, and the 502 saying it is unknown. A `send`
answered with a run not of its shape is no readable answer: its outcome is unknown and
unwritten, and the 502 says so. **An ask the service answered is never `failed`**: where
its record then cannot be written, the service has acted, a run started or a credential
set among its acts, so no outcome is written either, an error logged, and the 500 saying
the service answered the ask (a `send`'s naming its run) and the server could not record
it, or, where the commit's answer was lost, that whether it was recorded is unknown.
`failed` is for a refusal and an ask not sent. Both tables are append-only by trigger, as the audit is. The client gives each
step its own bound: the connection 2 s, the ask's line 10 s, and the answer's wait by the
ask, 10 s, the run's stop grace and 10 s for `stop`, the check's bound and 10 s for
`credential_check`, and for `test` the Python's version read, the test's bound, its
group's grace and its output's drain and 10 s (147 s). **An answer line is read within
4 MiB** (`ANSWER_LINE_BOUND`), past the tester's `ANSWER_BOUND` and a `read`'s 1 MiB in
base64; a line past it is answered as unreadable, never cut. A run's listing has no bound
of its own in bytes; one past 4 MiB is answered so too.

**The two pages** (`src/surfaces/claude_code_pages.rs`), mounted with the ask's route
where the switch is on and nowhere else, for a session whose person holds a live admin
grant, a person without one refused 403:
- **The panel**, `GET /admin/claude-code`: send a message with paths of the drafts
  folder as its context, one a line; read a run, its state and the files it wrote, each
  with its size and SHA-256, a running run with its stop; read one file, drawn as text
  where it is UTF-8 with no NUL; run a draft's test, its output's tail and how much of
  what it wrote that is; and read the missing-primitives report. A file of a run is
  offered its test only where it is `<name>.py` at the folder's root and its name is
  one the runner takes.
- **The credential**, `GET /admin/claude-code/credential`: its status, a form to set it
  (its kind and its value, posted once), and in the status its check and its clear. A
  token's check is the button "Check by one turn", which says it spends one turn of the
  subscription, and a token eleven months old or more is warned of. A key's is "Check",
  which says "accepted" means the API took the key and not that it works.

**A page's load makes no ask and dials nothing.** Every ask is a form's post, one per
path (`/admin/claude-code/send`, `run`, `stop`, `read`, `test`, `missing`, and
`credential/set`, `check`, `clear`, `status`), taken through the ask's core and so
recorded as every ask is. The credential's status is the page's own post at its load,
which its htmx makes, and a button without it, so each reading is one record. **A run is
read when asked and never polled**, so its readings are as many as the admin's clicks.
**Each answer is drawn in the pane that asked**: through htmx a fragment at 200, a refusal
before the ask or a failure to have the service's answer naming its status in the
fragment, since the page's htmx swaps no 413 or 502 and the admin would see nothing;
without htmx, the answer as a page of its own with the way back, or a refusal's bare words
at its status, as every surface's. A 401 is left as it came, for the page's frame. A post
whose fields are not its form's is answered 400 with words naming none of them, so a
credential in a malformed post is never read back. The value enters no page.

**What this does not stop.** With sign-in off, whoever reaches the console's port is the
standing person (section 2.8) and so the admin. The runbook says to turn the switch on
only where the operator holds the port, until sign-in is on. Sign-in is the fix, and it is
not this act's.

## 3. The write path

**Seven writers, and each owns its tables, one table being owned at the member by two
of them as the paragraph below explains.** Section 3.1's ingest lands what the
instrument recorded. Section 3.2's authoring path lands what the engineer authored.
**The read path writes too**, one row and only one: section 4 admits an open query on
the condition that the query is recorded, so the read that serves it writes section
2.6's row and nothing else. That is why 2.6 belongs to neither half. **And the surface
writes one row of its own**, section 2.8's session, at the open and at the close and,
once act 11's session stands, **its last-used time at most once a minute per session**:
an ordinary request refreshes it when the stored time is a minute old or more, and an
open live view at its 15-second re-check under the same rule, each by one conditional
update on the database's clock (`last_used = now()` where it is a minute old or more), so
concurrent requests refresh it once and it never moves backwards. The writes stay bounded
whatever a page polls, and idle expiry needs no finer grain than a minute against an
hour's idle limit. That is the fourth writer, and why that table belongs to neither half
either. **The fifth is queueing**, which writes section 2.11's batch and its entries and
touches nothing else: section 5.1 has registering and queueing as two acts, and the
second of them is the one that records an order, so it is a writer rather than a state
change on a row another writer owns. **It was four until 2026-09-11**, the batch having
had no row and queueing having had nothing to write. **The sixth is the link**, as of
2026-10-01, which writes the observed members of section 2.12's registered agent, the
address it saw, each connector's link state, the ceiling admin-con declared in its
hello, the tuple and the load state as admin reported them, and the source those two
stand on, and touches nothing else. It is a
writer rather than an author because nobody authored what it writes: a link state is
what the listener saw and a tuple is what admin said, each with its own date, and
section 2.12 keeps them off the row's version for that reason. **Its writes are ordered
on the listener's own arrival sequence, its epoch and its number within it, rather than
on the row's version or the observation's date**, and a replayed event writes no member
of the row at all, per section 2.12. **The seventh is the audit writer**, as of
2026-10-02: this crate's own processes alone, the server for what is asked through it
and a host command for the host principal's writes, writing section 2.13's append-only
audit records and nothing else. It is neither an author nor an observer: nobody composes an audit record,
and what it records is not an agent's state but what the server was asked to do and
what came of it, written before and after the fact, which is why section 2.13 keeps
the records off any version and never edits them. The register verb is not an eighth:
it authors the row's other members, the name, the box and the credentials, through
section 3.2 like any author, and so do the writes of section 2.13's person rows,
per-agent roles and grants, which is why they add no eighth writer either; the
server-wide admin role is seeded by the migration that builds section 2.13 and written
by no writer after. **So one table has two writers at disjoint members**, and the rule below
holds at the member for that row rather than at the table, which is stated here rather
than left for a reader to find: the register verb never writes what the link observed
and the link never writes what the operator registered. No writer otherwise touches
another's tables, and **no surface writes through 3.1**, which is what section 6's rule
means and all it means.

### 3.1 The ingest

**The ingest is a consumer rather than a step in the loop.** The
analysis emission leaves over its own socket, a process on this side reads
it and lands it in the store, and **the decoder never waits on the store.**

**And the source of that emission is the trace, read after the fact, which
this document assumed until 2026-09-08 and now states.** The harness writes
the trace. `weaver-analysis` reads the finished record, "parses a finished
record outside the agent as an operator principal" and "drains a file or a
stream" in `weaver-analysis-web-contract`'s own words, and emits derived
readings over the analysis seam this crate consumes. **Nothing on that path
reaches the agent**, which the contract states of both parties, and the kinds
the readings are named against are `weaver-trace-PRD` section 3.1's.

**The harness's tee is a different surface and is not this one.** It feeds
the state member under the declaration's `state-election`, its parties being
the harness and `weaver-state`, and it has fed a member live. It is named
here only to be set aside, because a document that says "the trace" without
saying which reader would leave two candidate producers standing.

**Stating it is not a formality, because the store is a derivative and reads
as a source.** The trace is the program's primary artifact and every row in
section 2's recorded half descends from it through that reader. A reader
meeting this section without that sentence could take the store for a second
record of the same events, and two records of one fact is the shape the
corpus refuses everywhere else. **This crate holds a projection of the trace and never a
rival to it**, which is also why section 2.6 stores a query rather than its
result: a stored result would be a second truth about positions the trace
already fixed.

**And this crate's ingest of that seam has not run.** The emission is
chartered and its shape is contracted, and no deposit in the record was
produced by consuming it into a store. **The act that builds the ingest is
integrating rather than consuming something proven, and the producer it
integrates against is `weaver-analysis`**, which is worth naming because a
first consumer that goes looking for faults in the wrong crate spends the
difference. That is a fact about the schedule and not a defect.

- Writes are **bulk per turn or per window**, never per token.
- Writes are **idempotent on the run, turn and position key**, so a replayed
  or partially failed ingest cannot produce two truths about one position.
- **The run row is written first and closed last**, carrying a status a
  surface can read, so a partially ingested run is visibly partial rather
  than quietly short.

```graph
node: web-ingest-is-idempotent-on-the-key
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-ingest-is-idempotent-on-the-key
```

**The position is derived here and nowhere later.** The stream is addressed
by the ordinal within a generation and section 2.1's key is the position,
the resident length at the draw. Where `R` is the generation's resident
count at close, `O` its output token count, and `j` the ordinal, the
position is `(R - O - 1) + j`, the subtracted one being the turn terminator
the SPU makes resident before the answer returns.

**The rule is measured rather than reasoned**, checked on 2026-09-05 against
three records across nine generations, two precisions and two finish kinds,
each derivation compared to the position `model.field` reports directly. The
alternative that suggests itself, the previous generation's resident count
plus the turn's input delta, is exact from the second generation and wrong
on the first by the session prefix, which the first turn's delta does not
carry. **This crate takes the first rule and states the second's failure so
no later act rediscovers it.**

```graph
node: web-position-is-stored-at-ingest
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-position-is-stored-at-ingest
```

**The parting position is derived here too, and only for a branch.** A run
carrying a parent reference has its parent already in the store, so the
ingest walks the two token paths once and stores the first position they
differ at, or stores nothing where they never part. **Deriving it here is
what makes section 4's fourth read a read.** A comparison of two token paths
is a walk whatever else it is called, and a walk at the read is the thing
section 2.7 refuses: doing it once at the ingest costs one pass over a run
that is being written anyway, and doing it at every read costs one pass per
reader.

**It is absent rather than zero where the paths never part**, per section
6's rule, because a branch that changed nothing draws what its parent drew
and an arm that reproduced its parent is a different fact from one that
parted at position zero.

**The run row's members land from the emission, and the two derivations here are
named.** The run identity keys every row this ingest writes and crosses on the summary
per `weaver-analysis-web-contract` section 2.2, with the field election's depth, the
device model, the code identity the row calls the engine, and the task's verdict where
one crossed, each stored as it crossed. **The verdict has no column until the act that
lands its kind gives it one**, per section 2.2, so this clause binds that act rather
than describing a write available today.

**The effective sampling becomes two columns and that is a derivation this section
permits.** The row's seed is the sampling's `seed` member as the record spells it, which
crosses as text because the record spells it unsigned and the column holds it exact, and
the row's sampler is the sampling whole, the seed among it, so a reader that wants what
the sampler was reads one member rather than reassembling it. **A sampling that names no
seed leaves the seed absent and the sampler present**, a declared seed being a condition
a run may not have had.

**The lineage becomes the parent reference and nothing else.** Its `through` is a turn,
per `weaver-trace-Spec` section 3, and the branch position of section 2.2 is a position
in section 2.1's coordinate, so **the ingest never writes `through` as a branch
position**: it would name a place in the parent's tape the number does not mean. Section
5 says what a branch position is and the authoring path writes it, this ingest writing
the parent reference alone and leaving the branch position to the row that authored the
branch.

**The lineage's shape moves with `toddwbucy/WeaverAgent#58`, and this ingest's change is
owed until it merges.** Per WeaverAgent's answer to question 1 on
`toddwbucy/WeaverAgent#59`, once #58 lands the parent is read from the lineage's
`built_from` only, and a lineage without it is a continuation of its run and names no
parent. **A restore from a save point is a new run, and its turn keys restart at 1**,
per the operator's ruling of 2026-10-02 on the same issue, so `weaver-gate-world-contract`
does not move and the turn keys of section 2.1 hold. The rules above stand until the act
that meets #58 rewrites them.

**The boundary set is written empty**, per section 2.2, which is a fact about every run
this ingest can meet rather than a default standing in for one. **Precision is written
nowhere**, being section 2.3's label on the artifact the record identity resolves.

**The record's session and digest land here and are not derived here.** The
emitter carries both per generation and this ingest stores them once per
run, per `weaver-analysis-web-contract` section 2.2, refusing a run whose
generations disagree on either as the defect the contract names. **The
digest is the emitter's to compute because the emitter drained the bytes
and this crate never sees them**, which is section 3.1's own first
paragraph applied to a hash: a digest this crate computed over its own
rows would be a digest of the projection and would vouch for nothing. Both
are absent rather than defaulted where the emitter sent none, per section
6's rule, so a row landed from a record cut short says so.

```graph
node: web-record-members-are-absent-where-unsent
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-record-members-are-absent-where-unsent

node: web-record-members-agree-across-a-run
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-record-members-agree-across-a-run
```

**The seated prefix's length lands here and is derived by the emitter, not
here.** The emitter forms it from the run's first generation per
`weaver-analysis-web-contract` section 2.2, and this crate could not: the
summary's two counts reach the first draw's position and no earlier one,
which the rule above measured on 2026-09-05. It lands once per run, absent
rather than defaulted where the emitter sent none, per section 6's rule,
and **absent is what a whole-run arm reads as a branch position it cannot
yet take**, section 5.3 refusing the arm at authoring rather than the
ingest inventing a floor.

```graph
node: web-prefix-length-is-landed-and-never-derived
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-prefix-length-is-landed-and-never-derived
```

**A generation whose closing count the record does not carry has no
position, and its points do not land, though its summary entry does.** The
count is absent rather than derived where no `model.output` reported one, so
the address section 2.1 requires cannot be formed, and this crate stores
nothing it cannot address rather than storing rows under an invented key.
The run's row carries the status, so a run short of a generation is visibly
partial by the rule above rather than quietly short. **This is
absent-not-empty at the write path**: the same discipline that forbids
drawing a missing surprisal as zero forbids addressing a position that was
never established.

Deriving here rather than at the read is section 2.7's rule and not a
preference: a value derived once at ingest and stored is one a second reader
reproduces, and one computed in a view is one nobody can.

### 3.2 The authoring path

**A surface that authors writes the rows it authors and nothing else.** Compose writes a
declaration. Models writes an artifact row on import. Stage writes a staged experiment,
and since the plan of section 2.9 it writes that row with its entries and the refs of
section 2.10, all four being what one surface composes and registers. **The register
verb of section 8 writes the authored members of section 2.12's registered agent and
nothing else**, as of 2026-10-01, the observed members being the link's as section 3's
opening counts them. It is the operator's verb on the server rather than a surface: its
author member holds the name the verb was given, or names none, which is the rule below
with no session behind it. **Section 2.13's person rows, per-agent roles and grants are written through this path
too**, as of 2026-10-02, the server-wide admin role excepted, which the store fixes and
nobody writes: roles, grants, and enrolling, disabling or renaming a person by
a holder of the server-wide admin grant; the bootstrap admin by the host principal; and
a person's own authentication material by that person alone, as section 2.13 states.
Each write is audited by the audit writer. **Each writes only tables of the authored half**, and **none
of them may write a position or a run**, which is the whole of what keeps a recorded
fact a recorded fact and is what the pin below holds. The sentence read that each
writes one table until 2026-09-09, which was true while Stage authored one.

```graph
node: web-no-surface-writes-the-recorded-half
kind: assertion
tag: compile-fail

edge: asserts
from: weaver-web
to: web-no-surface-writes-the-recorded-half
```

- **Every authored row carries a version, and it is the store's own counter rather than
anything the author supplies.** Sections 2.3, 2.4, 2.5, 2.9, 2.10 and 2.12, and section
2.13's person rows, per-agent roles and grants, each carry it. It
has nothing to do with the declaration's corpus commit, which pins the floor's field
shape and answers staleness against `weaver-types-Spec`: **one says whether the shape is
current, the other says whether this row has moved since you read it.**
- **Every authored row names its author, and the member is nullable.** Sections 2.3,
  2.4, 2.5, 2.9, 2.10 and 2.12, and section 2.13's person rows, per-agent roles and grants, each
  carry it. **Null means the store could not
  name an author when the row was written, and it never means the
  operator**, because a default that guesses writes a fact nobody can
  correct later and an unknown that says so can be filled by anyone who
  knows. **The member holds the identity of the person whose session wrote
  the row, and section 2.8 says where the surface had it from**: the session,
  which carries the person. **It holds the identity (`pe-`) and never the
  name**, since a person can be renamed and an author must not move with
  them, and a surface renders the person's current name. **A host's
  `--author` claim of the whole `pe-` shape is refused** at every host
  command, the register verbs and the identity commands alike, before any
  record is written, since an identity is never a claim: so a stored `pe-`
  author can only have come from a person's session, and a claim merely
  starting `pe-` stays a claim. **A member written
  before persons stood keeps the claimed name it carries**, which reads as a
  claim because it resolves to no person; the store's `author` read answers
  a person with their current name, a claim, or no author, which is how a
  surface renders the member. It is stated in two places because the member
  is in one section and its source in another. **The identity act of the
  charter's section 6 changed what fills it and not whether it exists**,
  attaching authentication to the roles that already stood rather than
  rearchitecting around them.

```graph
node: web-authored-row-names-its-author-or-names-none
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-authored-row-names-its-author-or-names-none
```
- **The column carries no default, so every write passes the member and a
  null is passed rather than fallen into.** A nullable column with a null
  default cannot tell an author nobody could name from an author nobody
  asked for, and those are the two facts this member exists to keep apart.
  A write that omits it is refused at the boundary and names the member,
  which is the same refusal shape as the stale version below. **No sentinel
  is added**: a second unknown value would be the absent-not-empty failure
  moved from the view into the store.

```graph
node: web-author-member-is-passed-and-the-column-has-no-default
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-author-member-is-passed-and-the-column-has-no-default
```
- **It is stated now because it cannot be added later**, which is the
  charter's section 4 and is restated here rather than argued. A row's
  author is knowable while the row is being written and unknowable
  afterward, so a schema that omits the member is not deferring the
  question, it is answering it as no for every row written before it changes
  its mind. Section 2.5's question is the case that shows it: **the question
  the engineer meant to ask is not a whole fact without the engineer.**
- **Before the identity act a named author is asserted and not proved.** A
  session is continuity rather than a proof until the act the charter's
  section 6 names, so where a row written before it carries a name, that
  name is who claimed the row and a reader treats it as a claim. **A null is
  not a weak claim, it is no claim**, and the two do not collapse into each
  other before the act any more than after it. **The act changes what the
  member is worth and not whether it is there**, which is the same shape as
  the null rule above: an unknown that says so and a claim that says so are
  both correctable, and a value presented as more than it is is not.
- **Writes are ordered on the row rather than idempotent, and the order is
  the version's.** An authored row is a thing a person is still making, so a
  second write is an edit. **An edit carries the version it read.** Where
  that version is the stored one the write is accepted and **the stored
  version advances by one**. Where the stored version has moved on the write
  refuses, naming both versions, and the surface says so rather than
  merging. The recorded half's idempotence answers a replay and there is no
  replay here, and a last-write-wins rule would lose the case this one is
  for, two engineers on one declaration.

```graph
node: web-stale-version-edit-refuses
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-stale-version-edit-refuses
```
- **Registration freezes the row at the version it holds and advances
  nothing.** It is a state change rather than a write of its own: the row
  moves from draft to registered and becomes immutable per section 9's pin,
  and what made it immutable is a member the row already carried. An edit
  arriving against a registered row refuses on the state and not on the
  version, which is a different refusal and says so.
- **Import registers what is present.** An artifact row names weights already on a box,
  its identity computed by the rule of section 2.3 rather than accepted from the
  operator. The console fetches models for the model store on the operator's ruling of
  2026-11-14 (section 8.3), and whether that fetch is an import is open at the charter's
  section 9.

```graph
node: web-import-computes-the-identity
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-import-computes-the-identity
```

**Nothing here reaches an agent.** The authoring path writes this crate's
own store, and a declaration becomes something a box will load only where
the operator places it as that box's configuration file, which is an act
outside this crate and outside admin's verbs. **Writing a declaration here
changes no agent**, which is what makes composing safe and what makes the
last `validate` answer a reading rather than a promise.

## 4. The read path

Six queries, and the schema of section 2 exists to make each an index hit.

1. **One position's alternatives**, by run, turn and position. This is the
   click, and it is `weaver-analysis field` served from the store rather
   than re-derived.
2. **A contiguous range of positions** carrying the emitted token, surprisal
   and entropy. This is the timeline and the transcript.
3. **The run's tuple.** This is the label on every reading taken from it.
4. **One staged experiment's value set, each value with its run where one
   exists.** The unit of this read is the **value and not the run**, because
   section 5.4 has an arm that never ran keep its place in the set, and a
   read whose unit were the run would return six rows for eight values and
   erase the absence the frozen set exists to record. A value with no run
   returns itself and nothing else, which is the answer.

   **An arm that frees nothing returns one arm whose value is absent.**
   Section 2.9 has such an arm register with no swept member and produce one
   run, so there is no set for this read's unit to walk. It returned nothing
   at all until 2026-09-11, which left that run reachable only by a reader
   who already held its identity - **the one reader this section says it does
   not serve**, and the sketch calls an arm that moves two or three members
   and frees none "the ordinary hypothesis", so it is not a case the matrix
   may decline to draw. The value is **absent and not null**: a point arm was
   produced under no value, which is a different fact from a sweep whose
   value is JSON null, and section 6 has the view name the absence rather
   than draw it. The swept member is absent for the same reason and is not an
   empty string.

   Where a run exists it carries its tuple, its signature per section 2.2,
   and **its parting position where it has one**, the first at which its
   token path left its parent's, derived once at ingest per section 3.1 and
   stored beside the branch position. **An arm whose path never parted
   carries none**, which the read returns as the absence it is. All three
   are index hits: the arms by their parent reference, and the other two by
   their own columns.

   **Neither the similarity nor the parting position is computed here.** A
   similarity is the open query of the condition below, computed over what
   this read returns and recorded in section 2.6. **The parting position is
   not computed at all**, being stored, which is what a comparison of two
   token paths must be for this to be a read rather than a walk.

**For a per-generation sweep the parting position is the reading and the
signature is not needed.** Same weights and same window mean the arms are
comparable byte for byte, so the parting position section 3.1 stored says
everything the arm was authored to ask.

**An arm with no parting position is the strongest reading the set can
return, not a missing one.** It means the arm moved a value and reproduced
its parent anyway, which for a per-generation sweep is the finding rather
than the absence of one, and the charter's own control arm is why: a branch
that changes nothing draws what its parent drew, so an arm that changed
something and still drew it says the value it moved reached nothing. Read as
a gap it would look like an arm that failed to run, which section 4's value
unit already keeps apart. **The signature earns its place
on a load-time sweep**, where section 5.2 has the comparison structural
rather than byte-exact and a parting position says only that two different
models wrote different essays.

5. **Every run's tuple, filtered.** This is The Record, and it is the one read whose unit
   is the set rather than a member of it. The charter's section 3.6 has that surface
   hold every run and branch with the tuple that produced it, and a chip narrows the set
   rather than naming a place, so what the surface asks for is the rows a filter admits
   and never a run it already knows. **The four above answer a reader who has a run or
   an experiment, and this one answers a reader who has neither**, which is why none of
   them could serve The Record and why no arrangement of them would: read three takes a
   run's identity as its argument and read four takes an experiment's.

   **The filters are four and section 2.7 indexes each.** The record identity for the
   runs admitted under one, the record's session for a session's family, the parent
   reference for a branch's siblings, and the ingest's order for the newest first. **Two
   of those indexes did not exist until this act** and section 2.7 named only one of the
   two that did, which is the state a claim of an index hit would have been false
   against. **A filter this document does not index is not a chip this crate offers**,
   which keeps section 2.7's rule where the surface would otherwise spend it.

   **An artifact's runs are a join and not this filter.** Section 2.3 has an artifact
   carry every record identity its weights have been admitted under, so a chip naming an
   artifact resolves that row's identities first and filters on the set of them. **The
   filter here is one record identity**, and a surface that folded the two would show
   one identity's runs where the operator asked for an artifact's and read the rest as
   absent, which is what the act of 2026-09-06 separated the two identities to prevent.

   **The page is a bound and not a reading.** A list is walked rather than quoted, so
   this read takes a limit and a cursor and records nothing. **The cursor is the
   ingest's order and the run's identity together**, because `ingested_at` defaults to
   the transaction's clock and a whole ingest shares one value: a cursor on the
   timestamp alone drops the rest of a tie larger than the page, and the identity breaks
   the tie into a total order the index carries.

   **Section 2.6's condition reaches a derivation and not a list.** A chip is a query in
   the charter's sense of naming what is not being seen, and section 2.6 makes quotable
   a reading a second person reruns, which is a value derived over runs rather than the
   rows themselves. **This read derives nothing**: every column it returns is one
   section 2.2 already holds. So it records no row, and **a reader who wants to quote
   what a list showed quotes the runs it named**, each by the identity this read
   returned. The condition below is stated for the surface that derives.

```graph
node: web-a-chip-filters-only-on-an-indexed-column
kind: assertion
tag: review

edge: asserts
from: weaver-web
to: web-a-chip-filters-only-on-an-indexed-column

node: web-the-run-list-is-paged-and-records-nothing
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-run-list-is-paged-and-records-nothing
```

6. **One plan whole**, by its identity: the parent run every arm branches from, its
   arms, and for each arm the members it names with the disposition it gives each.
   This is the matrix of `docs/project/sketch-ablation-matrix.md` reading what an
   operator is still composing, and it is the read section 2.9's row exists to be the
   subject of.

   **The arms come back in a stated order and not an authored one.** Section 2.9
   gives a plan its arms and records no order, because the sketch generates them from
   the closed tuple space rather than having an operator place them - so there is no
   authoring order to return and the store holds none. What this read owes instead is
   the *same* order on every box, which a collation does not give: an ICU collation
   sorts `col-10` before `col-2` and ignores punctuation, so two boxes would render one
   plan two ways. The order is the arm's key in byte order, which is a total order.
   **Whether the matrix owes an operator an order of its own is open at issue #549**,
   and the queue's order is a second question that issue names and does not settle.

   **An arm's status is not a member and is not computed.** Section 5.1 has the arm
   take the five states of the staged experiment it became, so the status is that row's
   state read across the arm's reference, and an arm whose reference is null has
   not been registered - which the null records rather than a sixth word this document
   would have to name. **The read joins and does not derive**, which is the difference
   between reading a fact stored once and inventing a vocabulary for the absence of one.

   **An arm is not a run and this read reaches none.** Section 2.9 has an arm reach
   its runs through its staged experiment, so a matrix that wanted the arms of a
   registered arm asks read four with that arm's experiment. Folding the two here
   would return a plan whose unregistered arms looked like experiments that had not
   run, which is the absence section 4's fourth read already keeps honest.

   **It records nothing**, section 2.6's condition reaching a derivation rather than a
   plan an operator is editing.

**The fourth read is this document returning rather than a surface proceeding.** The
three before it stood alone until 2026-09-08, when the rule below was met rather than
bypassed: the tuple ablation and the essay exemplars were assembled by hand from
deposits because no query answered them, and a sweep that cannot be read is a sweep
nobody would author.

**The fifth is that rule working twice.** This document counted four reads sufficient
for The Record until 2026-09-11, and the seat that came to build it found the store
could not list. The surface returned here before it was built and the read landed first,
which is the whole of what the rule below asks.

**The sixth is the rule working a third time, and from the other direction.** The fifth
was found missing by a seat that came to build a surface. This one was named owed by
this section before the schema it reads existed, and it landed in the act that built
that schema rather than in the act that wants it, which is the cheaper of the two ways
the rule can be met.

A surface that needs a seventh query is a surface this document has not described, and
it returns here before it is built. **The ordinal moves with the count**, this sentence
having read fifth until the fifth landed and sixth until the sixth did, where a rule
naming an ordinal that has arrived binds nothing.

**One is owed and named rather than discovered.** **The Experiments list**: read four
takes an experiment's identity, so the surface that holds every experiment has no query,
and its read is owed at the act that builds it. **Naming it here is this rule met rather
than deferred**, and section 6 counts these six against the surfaces they serve rather
than against all of them. **Two were owed until 2026-09-11**, the plan's read being the
sixth above.

**A deposit is not a row here and The Record holds one through its run.** The charter's
section 3.6 says every run, branch and deposit, and section 2.2 has a deposit reach this
store as the device and the engine a run's row carries, per
`weaver-analysis-web-contract` section 2.2. **So a deposit is shown where its run is
shown**, and a deposit beside no ingested run is outside this store entirely, which is a
fact about the ingest's reach rather than a read this section owes.

**An open query surface is admissible on one condition: the query is
recorded beside its result.** A reading is a thing a second person reruns,
so a result whose query text was not stored is not quotable and this crate
does not present it as one. **Section 2.6 is where it lands.** That keeps
section 2.7's rule rather than spending it: the derivation is recorded
rather than absent, and what section 2.7 forbids is a derivation nobody can
find.

## 5. Staged experiments

**This crate has no model behind it and forks nothing.** A click authors a
staged experiment holding the parent run reference, the branch position, the
forced alternative token where one is forced, and the parent declaration
with its diff. A runner drains the queue, and each result returns as a run
in the schema of section 2 carrying its parent reference and branch
position, so the comparison needs no reconstruction.

**Two features share this row, and a branch is a load in both**, per the operator's
ruling of 2026-09-09 on issue #524. Section 5.4's **sweep** moves one member of the
tuple and runs each arm whole from the load. **An arm's branch position is stated in the
parent's coordinate and is one of two things.** An arm restored at a turn carries the
resident length at the end of the turn the load's lineage stops at, per
`weaver-types-Spec` section 4's `through`. An arm run whole from the beginning, which is
the ruling's own case and the matrix's, is a fresh load whose parent the store alone
remembers, and its branch position is the resident length of the parent's identity
prefix, the position its first turn's input begins at, which is the first at which the
arm's tape can differ from its parent's by the run's own doing. The figure is read from
the parent's row, where section 2.2 holds it as of issue #527's act, and never stated in
its place: a branch position written as zero where the row holds a larger figure would
say the arm departs before a prefix it shares, so section 5.3 refuses a stated figure
that is not the row's and refuses an absent row figure as a branch position the arm
cannot yet take. A parent whose seated prefix's length is zero, having no prefix, yields
a branch position of zero read from the row, which is the row's figure and stands. **The
mechanism carries the cut and not the continuation**: a restoring load stands the
session at the turn the lineage names, and the re-issue of the parent's turns to a fresh
arm is the queue runner's, which issue #442 holds open. The charter's section 3.5
**fork** forces a token at a position inside a turn and continues from it, so its branch
position is that position and the forced token is the member section 2.5 holds for it.
**No contract yet carries a cut inside a turn**, which section 10 holds open, so the
fork waits on that contract. **The charter's sentence that section 5.4 grounds on, "fork
the same position many times under fresh seeds", covers both features at their own
grain**: the sweep forks the run at its branch position and the fork forks a position
inside a turn, so 5.4 stands on it as a sweep does. Section 3.1 derives the parting
position for the sweep's arms, which the mechanism makes, and leaves it absent on a fork
until the fork has one, per section 6's rule. The row's members are not narrowed for the
wait. **A branch at a turn is made on the box**: WeaverAgent's offline builder rebuilds the
record up to the cut and writes it as a save point, which the agent then restores, per
`toddwbucy/WeaverAgent#59`. So a staged arm that branches is a proposal for the operator,
as a declaration is per section 7.2, and this crate places nothing on the box.

### 5.1 The five states

```text
draft       editable in every field
registered  frozen, the claim on the record, eligible for a batch
queued      handed to a runner, waiting
running     a runner holds it
returned    results in the store
```

**Registration is the freeze**, not the launch. A draft is a draft and
editing one is what drafts are for, because a draft has no result its author
could have seen. Registering puts the claim on the record whether or not it
ever runs, and queueing is a separate act. **What was registered and never
run stays in the record**, which is what makes pre-registration a property
of the interface rather than a discipline imposed on it.

**A plan's arm has no state of its own and takes these five.** Section 2.9's arm
holds a nullable reference to the staged experiment it became, and **the arm's status
is that row's state**, which is why this document names no sixth vocabulary for the
matrix to render. An arm whose reference is null has not been registered, which the
null itself records.

**So the matrix's two acts are this section's two acts and not one.** Registering a plan
freezes each arm as a staged experiment and puts the claim on the record. Queueing hands
them to a runner, **in an order the operator gives and section 2.11 records**. An
interface that registered and queued in one gesture would spend the pre-registration
this section buys, because an arm an operator registered and then thought better of
queueing is exactly the case the paragraph above exists to keep.

**Registering one arm is one transaction and registering it twice writes nothing the
second time.** The staged experiment is written and the arm's reference to it is set
together or neither is, so a registration that fails part way leaves an arm
unregistered rather than leaving a frozen experiment no arm points at. **The arm's
reference is what holds the claim at most once**: it is unique and it is set only where
it was null, so two registrations racing on one arm leave one staged experiment and
the loser finds the arm already registered. Without that, one arm would carry two
frozen experiments and the matrix would read two arms where the operator authored one,
which is what section 9's row for this claim perturbs.

### 5.2 The diff is split by when it takes effect

Both kinds reach the agent through a reload, since the load boundary is the
only change boundary. They differ in **what the result licenses**:

- **Per generation** - seed, temperature, top-p, top-k, repetition,
  maximum tokens. Same weights, same window. The recorded prefix re-feeds to
  the state the parent had, so divergence below the branch position is
  attributable to the one value moved.
- **Load-time** - artifact, devices, context capacity, and the elections. **Precision
  left this list on 2026-09-09 with the tuple**, per issue #532: an arm that freed it
  would differ in no column the run's row holds, the record identity being what
  distinguishes one quantization from another and section 2.3's label being what a
  person reads. **An arm that moves the quantization moves the artifact**, which this
  list already names. The prefix re-feeds **under different weights or a different
  window**, so the parent's internal state is not reproduced. The text upstream matches
  and the state does not, and **the comparison is structural rather than byte-exact.** A
  load-time move also derives a declaration, which stands in Agents beside its parent.

The interface states both consequences where the change is made.

### 5.3 Validation at authoring

An experiment is refused when it is authored, not when it is drained.

```text
the parent record is readable, and holds the branch position
the context capacity holds the prefix
the forced token is present in the capture at that position
every artifact the diff names resolves
```

**The third check is the fork's alone.** A sweep's arm forces nothing, so
the check holds vacuously on it, and a fork is refused here where the token
it would force is not in the parent's capture at that position, before any
contract carries the cut that would run it.

**Each check holds per value of a sweep's set**, per section 5.4, because a
load-time sweep over the artifact or the context capacity resolves a
different value at each arm and a check read once would pass on the first and
say nothing about the rest.

**A sweep naming the parent's own value is refused here, naming the value.**
Section 5.4 has the parent as the control, so such an arm declares a run the
store already holds. **The refusal is the honest answer of the three**:
admitting it writes a second row for one run, and dropping it silently leaves
the frozen set differing from what the author registered, which spends the
freeze that section 5.1 buys pre-registration with. An author who meant the
control meant the parent, and the interface says so before the row is frozen
rather than after.

**A runner cannot ask.** A refusal discovered at three in the morning costs
a batch window, and the same refusal at authoring costs nothing.

### 5.4 A sweep is one member and its values, in one row

**The charter describes a sweep and this document gave it one diff.** Section
3.5 of the charter has an operator fork the same position many times under
fresh seeds so the result is the distribution one repeatable line was drawn
from, and section 5.2 above names the members a per-generation diff moves and
states what a divergence below the branch position is attributable to. What
was missing is a row that can hold **one member and the set of values it
takes**.

**A sweep is one row.** It names the member, it names the values, and
registration freezes both with the rest of the row per section 5.1.

**The alternative is what rules it out.** A sweep held as many rows sharing a
parent is the same experiment with a different property: an engineer can
register three arms, read how they land, and add a fourth. **That is fitting
after the fact**, and section 5.1's freeze exists to refuse exactly it,
saying that what was registered and never run stays in the record so
pre-registration is a property of the interface rather than a discipline
imposed on it. A discipline can be forgotten. **One row whose value set is
frozen cannot be added to**, so the interface holds the property rather than
the person holding it.

**An arm that never ran keeps its place in the set**, which is section 5.1's
rule about a registered experiment applied one level down, and it is what
makes a sweep's absences legible: a set of eight values with six runs against
it says two arms did not run, where six rows say nothing about the two that
were never written.

**The two kinds of diff sweep differently and section 5.2 already says why.**
A per-generation sweep holds the weights and the window, so the recorded
prefix re-feeds to the state the parent had and every arm is comparable to
the parent byte for byte. A load-time sweep re-feeds under different weights
or a different window, so the comparison is structural rather than
byte-exact, and the interface states that consequence where the sweep is
authored rather than where its results are read.

**The control arm is free and is not an arm.** The charter's section 3.5 has
the seed drawn per generation from the declared seed, the turn's reference
and the ordinal, so a branch that changes nothing draws what its parent drew.
A sweep therefore needs no arm at the parent's own value: **the parent is the
control**, and a sweep that lists the parent's value among its own is
declaring a run the store already holds. **Section 5.3 refuses it at
authoring** and says why the refusal is the honest answer of the three.

## 6. The surfaces

One module each, the Experiment view and Models included: each is a surface
with its own destination rather than a mode of a list beside it. Their
destinations are the charter's section 3 and are not restated.

**The surfaces serve their own assets from `/assets/surfaces/`**: the
stylesheet `instrument.css`, the vendored htmx, the passkey module and the
trace module of section 2.13's live view, four assets. The
stylesheet is the design system's: `docs/design/system/tokens.css` followed
by `docs/design/system/components/bundle.css` without its import line, and
nothing else, pinned byte for byte by a test in `src/surfaces/mod.rs`, so
the served pages wear the pane grammar of PRD section 3.0 and the copy
served cannot drift from the copy that is the record. Each
is a file of the binary, each is served under section 2.13's
`Content-Security-Policy: script-src 'self'`, and no other asset route
stands.

**A surface that renders what is kept reads the store and nothing else** - Open a trace,
The Record, Experiments, the matrix, and the returned half of Stage. **Section 4's six reads
serve Open a trace, The Record, the matrix and the returned half of Stage, and not
Experiments.** That surface is a list and read four takes an experiment's identity, so
it has no query, and its read is owed at the act that builds it.

**Three surfaces author, and one of them writes more than one table.** Compose writes a
declaration and Models writes an artifact row on import, each one table. Stage writes
the staged experiment, the plan with its entries, and the refs, per section 3.2, because
a plan and the experiments it registers are one composition. Each writes through section
3.2 and into the tables section 2 gives it. **Models is the only one of the three that
is not on the path**, which is why the group of section 3.6 is named for how it is
reached rather than for what it does.

**A surface that authors or exchanges also holds an exchange outside this
crate**, a call out and an answer back rather than a write left for someone
else to drain. Compose keeps versioned declarations and shows the file
each will become (section 6.1); the operator installs that file, and
reading `validate`'s judgment of what is installed is section 7.2's.
Live carries a
turn to the gate and reads the measurement that comes back. Agents drives
the lifecycle verbs and reads the observation exchange. Section 7 names
each of those reaches. The gate is section 7.1 and the charter carries no seam
record for it, and `validate`, the lifecycle verbs and the observation
exchange are section 7.2's, reaching admin through admin-con, which asks
the weaver-admin service on the agent's box to run its fixed command lines,
never as a process the server runs, and carrying no record either. Section 7's third is the analysis
stream, which no surface reaches and section 3.1's ingest does, and the
charter records no seam for it either: the reach is into this crate rather
than one of its own, so the record is the emitter's and sits in
`weaver-analysis-PRD` section 1, as of 2026-09-16. **Stage submits a registered
experiment to the queue, and section 7 names no queue exchange**, the
queue being the harness's per the charter's section 3.5 and this crate's
part in it a write the runner drains rather than an exchange it holds
open. **None of them writes the recorded half** - section 3.1's ingest is
the only writer of a position or a run - and each writes only the authored
table it owns, through section 3.2. None reads the agent except where
section 7 names the reach.

**The state a surface holds is a query, never a location.** A filter chip is
a clause, and clearing it widens the list in place. A card carries the
operator into a list with a chip already set, and no surface has a variant
that differs only by a pre-applied filter.

**A timeline is drawn on ordinals and a click addresses a position, and the
surface converts between them.** The per-generation series is indexed by the
ordinal within its generation, and the field is addressed by the resident
length at the draw. They are different coordinates and the record spells
both, so the conversion is the surface's to make and to make once. A view
that passes an ordinal where a position is expected reads a different token
and says
nothing about it.

**Absence renders as absence.** Entropy rides every generation
unconditionally, and surprisal rides only where its election stands. A
surface that plots an absent surprisal as zero is lying about the election,
so where the election did not stand the surface says so rather than drawing
a floor.

**The rule is every member's and not surprisal's alone.** A member the record
did not carry renders as absent and never as a zero, a blank cell or an empty
string, on every surface and for every member section 2 admits a null in: the
device and the engine a deposit did not send, the record's session and digest,
a seed nobody recorded, an author the store could not name. **A blank is
indistinguishable from a value that happens to be empty**, and the two are the
fact and its absence, which is the distinction sections 2.2 and 3.2 spend
columns and constraints to keep apart in the store. A view that spends it at
the last step has thrown away what the store was built to hold.

**It is stated here rather than left to each surface**, because the
alternative is one surface at a time deciding, and the first one that draws a
blank teaches every reader that a blank means zero. The record identity's
sentinel is the case that shows the shape: an empty identity is a hash the SPU
could not compute, so The Record draws what it is rather than an empty cell, per
section 2.3.

```graph
node: web-the-view-names-an-absent-member
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-view-names-an-absent-member

node: web-absent-surprisal-renders-as-absent
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-absent-surprisal-renders-as-absent
```

**A reading is produced only where the record's own bracket permits it.** A
serving record carries no gate. A diagnostic record carries one, and a
reading from an uncertified replay is a picture of an unknown run. This
crate honors that gate rather than re-deciding it.

```graph
node: web-uncertified-diagnostic-record-is-not-drawn
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-uncertified-diagnostic-record-is-not-drawn
```

### 6.1 The declaration's document

**Declare is the setup pages and the build page, each agent's opened from the Agents list (section 2.8)**, on the operator's
rulings of 2026-11-16 (setup pages) and their addendum, which replace the two screens of
the rulings of 2026-11-11 as the stage's path (`weaver-web-PRD` section 3.0), and on the
operator's rulings of 2026-11-23: "Pairing is its own page", "the agent is named at
pairing", and "The declaration starts at directories, not drives". **Pairing comes
before the declaration, on New agent, the first page of stage 1** (section 6.2): it asks the agent's
name, says what to do at the appliance, shows the box waiting and takes the short
one-time code the box shows once the operator has compared the fingerprint, with a
checkbox saying whether the box is a virtual machine or a host and a warning where the
address is localhost and the checkbox says virtual machine (section 8.2). The Agents
list opens each paired agent's declaration. The setup pages follow in this order.
The directories page shows the two directories as the box reports them mounted, from the
report, the operator having laid the disks before pairing (the report itself shows on
the Pair page, section 6.2), and on a host the
models directory alone, marked unbuilt (section 6.2), with the host form planned beside
it: the state directory and the models directory the operator named, with free space
against the need, the models directory prefilled with that user's default Hugging Face
cache and a command granting the console's account read-write on that cache and a models
group read (section 8.3). The models page takes the models from Hugging Face and states
the models directory's need (section 8.3). The placement page places each model on a
device with its context length, and the confirm page shows the deployment tuple in full,
which Confirm closes. The build page holds the board and the prompt tuple panel, both
held, and is a one-pane stub marked unbuilt. **Section 6.2 states the pages as built**,
each part live or held, and what a held part waits on.

**The declaration screen retired on 2026-11-28** (the Planner's brief of the workflow
round, part 5). It was the first of the two screens of the rulings of 2026-11-11, built
on 2026-11-16 and reached at the end from the build page's stub; its routes, its pages
and every link to it went that day. **The rows it saved stay**, untouched (section 2.4),
and the agent page's Declare pane reads them, read only (section 2.13). No surface
writes a row now. **This section keeps the document those rows hold**: its grammar, what
it refuses and warns of, what each field waits on, and the agent's file derived from it,
all kept in `src/declaration/`. Where a passage below names the screen or its form, it
states the document's rule as the screen applied it until it retired. **What the setup
pages take in place of the document's fields** (section 6.2):

- The model's source. The models page takes a Hugging Face repository and a pick from
  its files, pinned by commit with every file's SHA-256 and size (section 2.15), where
  the document holds an artifact as text in the agent's grammar. Which of the two a
  loadable declaration reads is section 10's.
- The placement. The placement page places each model on a device, placement on the CPU
  drawn and unbuilt, where the document holds each box's GPU requirement as a card, a
  class or a pair.
- Two tunable values. The placement page chooses the context length against the model's
  maximum, read from the file's header, and the six sampling values live in the prompt
  tuple, where the document requires all eight.
- The roster offered. The models page offers one decoder and at most one adapter on it,
  and extra models, adapter roles beyond the one decoder adapter and a classifier-only
  agent are drawn and marked unbuilt.

**The store stays open.** The state mount is required for every agent (section 8.3), and
whether the store `none` the document admits stays is not ruled (section 10).

**The board** draws what was declared and the objects between them, and nothing else.
It is the Loop page's (section 6.3), on the operator's rulings of 2026-12-02, and the
loop contract it draws against is `weaver-harness-loop-contract`. A staged part is a
compiled primitive the harness is pre-wired to; **a wire is one ask and one return**,
the leg of an object; and **an object**, a line with its flow symbol, is where several
wires meet, one piece of Python with one test and one hash. Until the board is drawn, the
Loop page carries the loop's Python as text and, from the checkpoint of 2026-12-15, lists
its objects. **An agent is binaries by hash plus wires by hash**, and the pages render
that card. **The trace is the record and not a component**, so no page declares a
component for it.

**The trace's destination is a field set when the agent is created**, on the operator's
ruling of 2026-11-15, which amends the rulings of 2026-11-11 for the destination alone
(`weaver-web-PRD` section 10.6). The field is not built, and no ruling places it among
the setup pages (section 10).

**The document**, the body section 2.4 stores, in this grammar and no
other: a JSON object whose every member is listed here, an unknown member
refusing.

```text
name        text: letters, digits, _ and -, the grammar register holds a name to
boxes       one or more SPU boxes, each
              {"models": [model, ...], "gpu": requirement}
model       {"function": "decoder" | "classifier",
             "artifact": text,
             "format": "gguf",
             "adapter": {"artifact": text, "sha256": hex64,
                         "base_blake3": hex64, "scale": number}}   adapter optional
requirement {"card": text}
          | {"class": {"family": text}}
          | {"class": {"models": [card model, ...]}}
          | {"pair": [card-or-class, card-or-class]}
sampler     {"temperature", "top_k", "top_p", "seed",
             "repetition_penalty", "repetition_window",
             "max_tokens_per_turn", "context_capacity"}, each a number,
             every one required
store       "none" | "sqlite"
gate        {"tools": [] | ["sh"]}
prompt      text, or null for no prompt
turn_context               "continuous" | "independent", optional
residual_readout_election  true | false, required at save
surprisal_election         true | false, optional
state_election  {"all_kinds": true | false,
                 "keys": [{"kind": kind, "paths": [path, ...]}, ...]},
                optional, both members and both of each entry's required,
                absent beside the store "none"
```

**The fields**, and what each may hold:

- **The agent's name**, required. It names the lineage and never changes
  within it (section 2.4).
- **SPU boxes**, one or more, ruling 3: one box stands for the models it
  holds, so four models declared apart are four boxes and one decoder with
  its adapter is one box, spread out or collapsed as the operator chooses.
  **Each model** has a function from the roster the framework charters,
  carrying no enumeration of its own (PRD section 3.1): the decoder, exactly
  one across every box, and the classifier, at most one. Its artifact is
  text in the agent's artifact grammar, resolved by admin and read by the
  SPU. **Its format is GGUF**, ruling 4: the engine follows from the format,
  GGUF is offered first and the screen names the other formats as later
  without offering them. A decoder may carry one LoRA adapter in the four
  members of the agent's grammar (`weaver-types-Spec` section 2, ADP-1): the
  adapter's artifact, its SHA-256 and its base's BLAKE3, each 64 lowercase
  hexadecimal digits, and a finite scale.
- **Each box's GPU requirement**, required, ruling 6: a requirement and not
  a device. **A card** is one physical card, named by an identifier the
  operator types and held as opaque text, as typed: nothing the console
  reads reports a card, and what checks the identifier against the card it
  names is left open (section 10). **A class** is the card models any one
  of which may be drawn, given in one of two forms, and the stored form says
  which was typed: **a family**, a name the capability table below lists
  models under, standing for every model the table lists under it, or **a
  list of models**, each named once. A class is one form or the other and
  never both, so no class names a model twice over, once through its family
  and once by name: the operator's examples need no mixed class, and a mixed
  one would need a rule for that double naming which nothing asks for. A
  family the table does not know is admitted with the same word for unknown
  as a model. **A pair** is two requirements, each a card or a class, in
  shard order, the order the agent's `devices` hold. The operator's examples
  of 2026-11-11 were one of each: one named card every time, any card of one
  family, and two named cards as a pair. **Start satisfies the requirement
  or refuses; it never substitutes** a card the requirement does not admit,
  and it stamps the card drawn on every load event. **A host may reserve a
  card for itself**, its display card for one, and a reserved card
  satisfies no requirement and belongs to no class, whatever the table
  lists it under (the operator's clarification of 2026-11-11); the
  reservation is the host's fact, and this screen declares nothing of it
  (section 10).
- **The tunable values**, ruling 8 and the act of 2026-11-12: every name a
  serving load requires in the agent's `tunable-values` at this build's
  corpus commit (section 2.4), eight at WeaverAgent `5ec7ecf8`, **each
  required**. That is this document's election of 2026-11-12, following the
  operator's ruling of that date that a missing name refuses the load on
  the agent's side as built and WeaverAgent adds no default, so the console
  saves no serving declaration lacking one. The document's member keeps
  its name, `sampler`, from the act of 2026-11-11, so a row saved before
  this act still reads. The eight are two groups:
  - **the sampler's six defaults**: the temperature, top-k, top-p, the
    repetition penalty, the repetition window and the seed. Since
    WeaverAgent's carrier (#539), the harness reads the six from the
    declaration at every serving load and refuses the load naming the
    first missing or out of range, and every generation carries its own
    six values, the record stating them per generation
    (`weaver-harness-Spec` section 6.1, `weaver-spu-Spec` section 8). What
    still waits is a turn carrying values of its own: the console sends
    none (question 6).
  - **the session's two parameters**: the maximum tokens per turn, the
    session's ceiling, fixed at load, under which each generation carries
    its own bound (`weaver-spu-Spec` sections 4.2 and 8); and the context
    capacity, the positions the session opens with, which sizes each
    device's share of the KV cache at the SPU's admit.

  **Five start filled in a new declaration's form**, this document's election:
  temperature 0.7, top-k 40, top-p 0.95, repetition penalty 1.1 and
  repetition window 64. These are the constants the SPU froze until the
  carrier, at WeaverAgent `a3543b31f264b269f66ab55d8767f25290ec9d61`,
  `crates/weaver-spu/src/main.rs` lines 177 to 181, unchanged at
  `61d99dce`, the last commit before #539. They are visible and editable,
  and they are written because the operator saves them, so the file states
  every value. **The seed, the maximum tokens per turn and the context
  capacity start empty**, and the operator enters each (section 10). A
  reopened row shows what it holds, a member it lacks empty.

  **The ranges are the agent's at the pin, and no further**, judged at
  save, so a value the load would refuse is refused there, naming its
  field. A count is a whole number. A real is judged as written, and again
  as the agent narrows it to a 32-bit float: a nonzero value that narrows
  to zero is refused, and so is one that narrows past the float's range.

  | name in the file | the document's member | kind | the screen admits |
  | --- | --- | --- | --- |
  | `temperature` | `temperature` | real | finite, 0 or more |
  | `top-k` | `top_k` | count | 0 to 2147483647, below 2^31 |
  | `top-p` | `top_p` | real | more than 0 and at most 1 |
  | `repetition-penalty` | `repetition_penalty` | real | finite, more than 0 |
  | `repetition-window` | `repetition_window` | count | 0 to 2147483647, below 2^31 |
  | `seed` | `seed` | count | 0 to 9223372036854775807 |
  | `max-tokens-per-turn` | `max_tokens_per_turn` | count | 0 to 9223372036854775807 |
  | `context-capacity` | `context_capacity` | count | 1 to 4294967295, below 2^32 |

  - **Two counts are bounded tighter than the agent bounds them.** The
    seed and the maximum tokens per turn stop at 9223372036854775807, the
    largest integer TOML 1.0 holds, since the agent's file could not hold
    a larger one. The agent admits either below 2^64. The bound is kept,
    and a value past it is refused naming its field.
  - **A context capacity of zero is refused**, as both of the agent's
    engines refuse it when the session opens.
  - **Two edges are stated and not solved**, on this document's election:
    - a seed above 2^53 is rounded, since the agent holds every tunable
      value as a 64-bit float;
    - a temperature below the 32-bit float's least normal value, about
      1.18e-38, narrows to a subnormal and is in range by the table.
  - **The screen judges no relation between the values**, since the agent
    judges none: not between the two session parameters, nor between a
    session parameter and a model. One judgement is the agent's alone:
    whether the devices drawn at start hold the context capacity's KV
    cache, which the SPU's admit judges against the model and those
    devices.
  - **The `top-k` rule of a field election**, a `top-k` of zero or above
    the field's depth refusing, is not mirrored, since the screen declares
    no field election.

  **The test of membership.** The required set is read from the agent at
  the pin, in three places:
  - `SAMPLING_DEFAULT_NAMES` in `crates/weaver-types/src/config.rs`;
  - `SESSION_PARAMETERS` in `crates/weaver-spu/src/main.rs`, whose
    `Disposition::OperatorTunable` members are required, under the names
    `SessionParameters::tunable_names` in `crates/weaver-spu/src/sampling.rs`
    gives them;
  - the conditional field-election rule in `judge_sampling_defaults`,
    `crates/weaver-harness/src/lifecycle.rs`, which the screen cannot reach.

  The repository links no crate of the agent (section 1). It carries those
  three passages as read at the pin, a dated copy named for its commit, and
  a test fails where the screen's set and the copy's differ, so a reread at
  a new pin is a diff of the copy. **The screen composes no diagnostic
  declaration**: the file writes no `binding-kind`, whose absence the
  agent reads as serving, so every row is a serving declaration and needs
  the eight. **The sampler's mechanism and every setting fixed at load
  beyond the session's two parameters** are shown read-only beside the
  model once an agent reports them. Until then the screen says what that
  waits on (question 5).
- **The store**, required: `none` or `sqlite`, the engines the agent's
  grammar names.
- **The gate**: its tool election, no tool or `sh`. Who it admits is its
  gate-con, filled at Provision; the access rule names the box's accounts
  and is not asked here.
- **The three elections**, on this document's election of 2026-11-13, each a
  member of the agent's grammar at this build's corpus commit, in
  `crates/weaver-types/src/config.rs`:
  - **the turn context**, `turn-context` at the file's top level:
    `continuous`, the session's context accumulating turn by turn, or
    `independent`, each turn answered from the prefix the open seated and
    its own request alone. The agent reads its absence as `continuous`, so
    the document admits it absent;
  - **the residual readout's election**, `residual-readout-election` in
    `[spu-instruction.decoder]`, true or false. The agent's grammar gives
    it no default and a serving load refuses its absence, so **a save
    requires it**, judged after the tunable values;
  - **the per-position surprisal's election**, `surprisal-election` beside
    it, true or false. The agent reads its absence as false: the vector is
    not produced and the generation's perplexity stands in its place.

  **The form writes all three at every save**: the turn context is a choice
  of the two, the readout's election a choice of the two that starts
  unchosen, and the surprisal's a box, unchecked writing false. **A new
  declaration's form starts with the turn context at continuous and the
  surprisal unchecked**, the agent's readings of their absence, and the
  readout's election unchosen, since nothing reads its absence. A reopened
  row shows what it holds; one saved before the act shows the turn context
  at continuous, the surprisal unchecked and the readout unchosen, and its
  file says each absence in a comment. **The test of membership**: the
  three passages that declare them (`AgentConfig`'s head, its
  `turn_context` and the enum `TurnContext`; `DecoderInstruction`'s head
  through `surprisal_election`) are carried as read at the pin, a dated
  copy named for its commit, and a test fails where the screen and the
  copy differ: a member's name, its table in the file, whether a serving
  load requires it, what its absence means, or the turn context's values.
  The copy's commit is held to the build's pin, so the pin moves only with
  a reread.
- **The state election**, on this document's election of 2026-11-13: the
  tee's election, `[state-election]` in the agent's file, a member of
  `AgentConfig` at this build's corpus commit. **Which kinds cross to
  the store**: every kind with its envelope (`all_kinds` true), or only
  the kinds named. **Its rows**, each a kind and the payload key paths
  that cross beside that kind's envelope, each path dotted from the
  payload root:
  - **the kind is closed** to the twenty-five kinds that can cross: the
    trace's canonical kinds, twenty-six by ruling, less `save_point`, which
    the tee never sends whatever the election. The agent's own parse
    admits any text there, an entry naming another kind electing nothing;
    the screen refuses it, since nothing it could mean is lost. A kind is
    named once: **a kind named twice is refused**, since the agent would
    take the first entry for a kind and drop the rest;
  - **the paths are open**, at most 32 for a kind and 256 characters
    each, with no empty segment and no control character. **A kind with
    no paths is admitted and written**: with every kind crossing it adds
    nothing, and with only the kinds named crossing it makes that kind
    cross with its envelope alone, presence itself being state.

  **What the rows cannot state**, by design: a path is not checked
  against its kind's payload, so a mistyped path saves and elects
  nothing, as it does at the agent, since checking it needs every kind's
  payload shape copied from the trace; a payload key holding a dot cannot
  be spelled, as the agent's dotted spelling cannot spell it either; and a
  kind outside the twenty-five cannot be named, which could never match.
  **The agent reads the table's absence as the default election**, every
  kind with its envelope and no paths, which admin resolves at inventory,
  so the document admits it absent. **Admin refuses a present table
  beside the store `none`**, the default's spelling among them, so the
  screen refuses an election beside `none` and writes no table there: the
  screen saying at save what the agent refuses at load, as the tunable
  ranges do. **The form** is a choice of which kinds cross and a row for
  each kind, its kind a choice of the twenty-five or none and its paths a
  text of one path per line, each line trimmed and a blank line none;
  rows are offered one past the last filled, at least two, and `?kinds=`
  asks for that many in all, at most twenty-five. Beside `sqlite` it
  writes the election at every save; beside `none` its default writes
  nothing and anything else is refused. **A new declaration's form starts
  at the default**, every kind and no rows; a row saved before the act
  reopens at the default and its save asks for nothing new. **The test of
  membership**: the passages that declare it (`AgentConfig`'s head and
  its `state_election`; `StateElection`, its default and
  `ElectedKindConfig`; the trace's `Kind`; the tee's refusal to send
  `save_point`; admin's refusal beside `none`) are carried as read at the
  pin, a dated copy named for its commit, and a test fails where the
  screen and the copy differ: the kinds a row may name, each member's
  name and place in the file, whether a present table requires it, the
  default's spelling, or the refusal beside `none`. The copy's commit is
  held to the build's pin.
- **The system prompt**, ruling 7: text, or none. The declaration act writes
  it into whatever state was declared; from then on it is read from state
  and never from a file, and it is locked for the session, a change being a
  reload.

**What the form refuses on its own, saving nothing and naming the field**:
a missing required field (the name, a box, a box with no model, a model's
function, artifact or format, a box's GPU requirement, the store); a
requirement that names nothing (a card with no identifier, a class giving
neither a family nor a list, a family with no name, a list with no model or
a model with no name, a pair that is not two, a pair inside a pair, a list
naming a model twice,
judged with case and spacing folded); a class giving both a family and a
list; a requirement naming more than one of a card, a class and a pair; a
roster the framework would not load (no decoder, a second decoder, a
second classifier, a function the roster does not hold, an adapter on a
classifier); a format other than GGUF; an adapter missing a member, with a
digest of another shape or a scale that is not finite; a name outside its
grammar; a control character in any text, the prompt alone admitting a
line feed and a tab, since a prompt is lines; a tunable value missing,
outside its kind or outside its range in the table above; the residual
readout's election missing; an election outside its values (a turn
context other than `continuous` or `independent`, a boolean election that
is not true or false, null among them); a state election out of its
shape (a member missing, a kind outside the twenty-five, a kind named
twice, a path with an empty segment or a control character, more than 32
paths for a kind or a path over 256 characters), or present beside the
store `none`; a tool other than `sh`; and an
unknown member. **A refusal names its
field by the document's path**, its box and model, and a state election's
row, numbered as the screen numbers its slots. At save it also refuses, as section 2.4 rules, a name another lineage holds, a
changed name within a lineage, and a save from a row that is not its
lineage's head. **A class spanning more than one compute capability is not
among these refusals**, under any of them: on the operator's word of
2026-11-11, "warn, do not refuse".

**What it warns of, saving all the same**: a class whose models span more
than one compute capability, a family's models being those the table lists
under it. The capability comes from a small table in this repository, each
card model with its family and its compute capability, taken from the
vendor's published documentation with the source cited beside each row; a
model whose capability no citable source confirms is left out of it. The
table is the vendor's page as read on 2026-11-11, kept beside it and
checked against it row for row. **A family is the vendor's architecture
name**, and one name may span capabilities, as Ampere spans two in the
vendor's guides, which is the warning's commonest cause. Each row records
which rule gave its family: a statement in the vendor's compatibility
guide tying its capability to the architecture, cited to that passage, or
the architecture's word in the vendor's own model name; a model neither
rule ties to a family has none, and a list may still name it. **The
table's lookups fold case and runs of spacing**, of a model and of a
family alike.
**A model or a family the table does not know is admitted**, named on the
screen with the word that its capability is unknown, so the screen cannot
warn for it; an unknown is a word and never a blank (section 6).

**What each field waits on before it takes effect**, shown beside the
field:

| field | takes effect when |
| --- | --- |
| the name | Provision's register names the agent's row; the box's accounts are the box's |
| the boxes, models, artifacts, formats and adapters | the declaration reaches the agent (interface question 2), then `validate` and the SPU's admission; a second box has no place in the agent's grammar (question 1) |
| a GPU requirement | the agent's grammar holds device ordinals, not requirements (question 1); start satisfies the requirement or refuses, never substituting, and stamps the card drawn on every load event; what checks a card's identifier is left open (section 10) |
| the tunable values | they derive into the agent's `tunable-values`, every name a serving load requires at the pin, so no file is refused for a missing one; the harness reads the sampler's six at load and every generation carries them, the record stating them; values a turn carries of its own wait on the console sending a turn with them (question 6) |
| the sampler's mechanism and the other settings fixed at load | an agent reports them (question 5) |
| the store and the gate's tools | the declaration reaches the agent (question 2); the gate admits its gate-con, filled at Provision |
| the three elections | they derive into the agent's `turn-context`, `residual-readout-election` and `surprisal-election` at the pin; the declaration reaches the agent (question 2) |
| the state election | it derives into the agent's `[state-election]` at the pin; the declaration reaches the agent (question 2) |
| the system prompt | the declaration act writes it into declared state (question 3), and a declaration with no store has no answer yet (question 4); on the agent's side today the prompt is seeded by a turn through the gate |

**What a row reads back as.** A row's document derives two readings, never stored
(`src/declaration/render.rs`), which the declaration screen showed beside a reopened row
until it retired:

- **The agent's file**: `agent.toml` in the agent's grammar,
  `weaver-types-Spec` section 2 at this build's corpus commit, the pin
  section 2.4 records on every row the build saves, which the file's
  header names; derived from the document and never stored. A row saved
  under another pin is named stale, its own pin shown beside this build's,
  and its file is this build's rendering of it, its header naming this
  build's pin and never the row's. What the document places is
  written as the grammar's members: the decoder's and the classifier's
  model bindings with their artifacts, the adapter, the eight tunable
  values as `tunable-values`, every one, the store's engine, the tool
  set, the turn context, the decoder's two elections and the state
  election, its keys an array of inline tables in the rows' order. A
  row lacking the state election beside `sqlite` is rendered with a
  comment saying that admin resolves its absence to the default election,
  and beside `none` with a comment saying that no table is written there,
  admin refusing one. A stale row
  lacking a tunable value is rendered with a comment
  naming each name it lacks, since that file is one the load would refuse
  and its save is refused until they are filled. A row lacking an election
  is rendered with a comment for each it lacks and never the member: the
  turn context's and the surprisal's saying what the agent reads their
  absence as, and the readout's saying that a serving load refuses the file
  and the row's save is refused until it is chosen. A member the grammar
  requires and the screen does not declare is written as a comment naming
  what fills it (the session, the trace sink and the gate's access rule at
  Provision, each binding's devices at start from the requirement, and any
  member the screen does not declare). **The file is not loadable
  by itself, by design**: the session, the trace sink, the gate's access
  rule and each binding's devices stay such comments, Provision's and
  start's to fill, and requiring the tunable values changes none of them.
  **As built on 2026-11-15 the trace sink is such a comment, filled at
  Provision** (`src/declaration/render.rs`). On the operator's ruling of
  2026-11-15 the trace's destination is a field set when the agent is created, and the act
  that builds the field writes the member from it (section 10).
  A trailing block of comments lists what the grammar has no place for,
  each naming its interface question: each box's GPU requirement, and
  every box beyond the first. **A last block
  names what the grammar holds and the screen does not declare**:
  `binding-kind`, whose absence the agent reads as serving, every
  declaration the screen saves being serving; and the decoder's
  `field-election`, whose absence is the ordinary posture, no probability
  field elected, with no default read into it. Neither is written. The file is TOML
  1.0, the grammar every reader of a declaration shares, and it is checked
  by a TOML parser; the agent's `weaver-types` is not linked, since this
  crate links no crate of the agent (section 1).
- **The prompt**: the text the declaration act will write into declared
  state, with its waits-on line, or the word that there is none.

**The document reaches no agent and no host.** Nothing derived from a row
leaves on the link: no verb is asked, no file is written, and nothing is
installed, validated or seeded.

### 6.2 The setup pages

**Declare's path is New agent, the setup pages and the build page**, opened from the
Agents list (section 2.8),
on the operator's rulings of 2026-11-16 (setup pages) and items 1 to 20 of their
addendum, and on the operator's rulings of 2026-11-23. The decisions this section takes
are this document's election of 2026-11-16, revised the same day after the appliance
flow was walked by hand. The pages light what exists and draw the rest held. Live: New
agent, the Pair page's checkbox, link address and port, its waiting boxes, fingerprint
and code where the console's build serves the enrollment (section 8.2), the survey's
report, the directories as the box mounted them, the models page and its
need for the models directory, the placement page's context length, turn context and
devices, and the box's members of the deployment tuple. The survey's report, the
directories as mounted, the devices and the box's members come from the box's reports
(section 8.3). Held: the placement's planned fit, waiting on WeaverAgent's terms.
**Weaver Web lists and formats no disk, and no page waits on the appliance's setup
script**, which the operator runs at the appliance (the operator's rulings of
2026-11-23). **So the pages reach a confirmed tuple only from a box that has paired and
reported**, and the rulings' first test (download fresh, set up a virtual machine
through the pages, confirm the tuple) waits on the appliance's setup script, which
another act builds against the box commands as they stand (the Planner's ruling of
2026-11-24 on the plan).

**Pairing is New agent's, the first page of stage 1, and the declaration starts at
directories**, on the operator's rulings of 2026-11-23, in their words: "Pairing is its own page"; "the agent
is named at pairing. The agent must be identified at every level where it interacts.";
"The declaration starts at directories, not drives"; and "The operator lays the disks
before pairing, with our help: a models disk at least 10 GB larger than the model, and a
state disk, mounted at our default paths unless they choose others." And on his ruling
of 2026-11-25: "A. Eight stages stay. New agent is the first page of stage 1." New agent
opens from the Agents list's one button, Create new agent (section 2.8; the operator's
words of 2026-11-27), its one stage mark above its title and none on a pane (the
operator's design of 2026-11-29, section 2.8), and its page no setup rail. The agent is named there, so the setup row a pairing links is made
when the agent is named, and no migration moves: the row stays the pairing's record (the
Planner's ruling of 2026-11-24 on the plan). One box carries one setup, and the
replace-box write of section 8.2 stays as it is, since "One agent per VM is the
recommendation" (the same rulings). The directories page names each directory at the
place the report gives, `weaver-survey/2` carrying the two places as the operator chose
them, and names no default (the brief of 2026-11-25).
The steps after `paired` are the appliance's setup script's (section 8.2).

**The operator's rulings of 2026-11-24**, in the operator's words: on where the report
shows (#181), "After a pairing succeeds, the Pair page shows the hardware report, read
only. The next page carries it into the declaration. This replaces my ruling of
2026-11-20."; on how the declaration begins, "A. The Pair page leads straight into the
next page for that agent."; on the margin, "C. The 10 GB margin is guidance only, stated
on the requirements page. No page warns."; on Confirm's image version reading "the
appliance's version", "Yes."; on the fingerprint in four rows of four groups, "Yes."; on
the Pair page's checkbox, "A. The checkbox starts checked."; and "'Create new agent'
opens a requirements page first. It covers VMs only at this stage. No host install is
offered. One note: GB10 Spark-class devices are hardware we want to deploy to and do not
have yet." **The directories page keeps the directories as mounted** and no longer shows
the report in full, which is the Planner's reading of "The next page carries it into the
declaration", put to the operator.

**The operator's rulings of 2026-11-25** move the requirements and the name onto New
agent: "New agent is the first page of stage 1"; his yes to "The first tab holds the
requirements, then the name and Begin, with no click before them"; the setup script,
"One script, run by command over SSH. No auto-run at first login.", whose last steps
are "Ask for Weaver Web's address on the management plane.", "Dial Weaver Web. Weaver
Web lists the appliance as awaiting final initialization. The SSH session shows the
code." and "The operator pastes the code into Weaver Web, picks the appliance, names the
agent, and finalizes the pairing."; and the network's premise, a trusted network, "the
same place you would deploy a hypervisor". The script runs at the appliance's console
since the Planner's brief of 2026-11-28, the appliance shipping with SSH off (section
8.2). **New agent is built to the brief of
2026-11-25** (`docs/project/brief-2026-11-25-the-first-tab-and-the-first-page.md`),
whose nine points the Planner accepted: no setup stands before a code matches, the
first page offers no replacement (acting on the operator's lean of 2026-11-24, not on a
ruling), its setup is a virtual machine, the outcomes and the names in the brief's
words, a plain link to refresh the list, appliance and never box in what the operator
reads, and neither the starting user nor the first password named until the operator
rules. **A setup begun before New agent named agents in one form**, by a name alone,
keeps its Pair page as built, the code's field and the replacement among it; no page
makes one now and New agent does not list one, and nothing is deployed, so no data
moves.

**The pages are an admin's**, the server-wide admin grant: a setup comes before the register row its pairing writes, so no agent row
exists for a per-agent role. The agent's own pages answer a grant on the agent alone
(section 2.13), so **Confirm grants the person who confirmed `operator` on the paired
agent** (below), and the Build page's link to the loop page opens for them. Every route stands under section 2.13's session gate and
`Origin` check, a session whose person holds no live admin grant is refused at every
route, and every write is an admin write in section 2.13's one order, audited with the
admin as principal by `session`. Reads are not audited.

**The routes:**

- `GET /pair`, New agent: what an agent needs, the steps at the appliance with Weaver
  Web's management address, Weaver Web's fingerprint, the appliances awaiting final
  initialization, and the one form, with no click before them. No other page names an
  agent.
- `POST /pair`: the agent named and the chosen appliance's code entered (section 8.2),
  where the console's build serves the enrollment, landing on the agent's Pair page once
  paired
- `GET /pair/{su}`, the Pair page: once the box is paired, the pairing stage's report,
  read only, and the way on to the declaration; for a setup begun the old way and not
  yet paired, its pairing as built: what to do at the appliance, Weaver Web's address,
  the checkbox and the waiting box
- `POST /pair/{su}`: the checkbox
- `POST /pair/{su}/code`: a code's entry for a setup begun the old way (section 8.2),
  where the console's build serves the enrollment
- `GET /setup`: leads to the Agents list (section 2.8), which opens each agent's
  declaration
- `GET /setup/{su}/{page}`, where `{page}` is `directories`, `models`, `adapter`,
  `placement`, `confirm` or `build`
- `POST /setup/{su}/models`: a pick, an adapter's carrying its scale
- `POST /setup/{su}/models/drop`: the adapter's pick dropped
- `GET /setup/{su}/models/header`: one choice's header, a fragment, with the pick's form
  for the role of the page that asked (`role`, `decoder` or `adapter`)
- `GET /setup/{su}/models/pull`: the setup's downloads, each file's progress and the
  progress in all, and the base's identity, a fragment Models and Adapter re-fetch every
  3 s through the session's background read, answered 286 once no pull runs and no
  verified decoder's identity is owed, which stops the poll
- `POST /setup/{su}/placement`: the context length, the turn context and the devices
- `POST /setup/{su}/confirm`: Confirm

The Agents list (section 2.8) opens New agent by its one button and each agent's
declaration by its row, and Register stands under IAM. The declaration screen of section 6.1
retired on 2026-11-28, its rows untouched, and no page links it. **Once the box is
paired, the Pair page's way on is the directories page of that agent's setup**, the
declaration's first page, and the agent leaves New agent's list, the Agents list naming
it paired.
**A declaration opens once its box is paired** (the Planner's ruling of 2026-11-24 on
the review): a declaration page of a setup whose box is not paired leads to its Pair
page, and a pick, the adapter's drop, the placement and Confirm on it are refused 409
(`SetupUnpaired`, whose words point to the setup's own Pair page, which New agent
lists), as a confirmed setup's writes are, before any record and with nothing
written. The models page's two fragments, a choice's header and the pulls, are refused
the same way, before Hugging Face is asked (the Planner's ruling of 2026-11-24 on the
second review). A pairing is never undone, so the check stands outside the write's transaction
as the confirmed state's does. **After pairing the operator sees and changes "virtual
machine or host" from the declaration**: Confirm's member links to the Pair page, whose
checkbox writes it and whose loopback warnings read it, while the setup is open (the
same ruling). It is recorded in the tuple and read by those warnings alone; the laying
`setup describe` answers carries no such member, and the survey's `machine`
`virtualization` reports the machine's kind as the box detects it.

**A refusal on a setup page stays on the page** (the operator's walk of 2026-11-29: a
refused pick "sent me to a blackscreen", and Back was the way to the page; the Planner's
brief of that day). Every write posted from New agent, the Pair page or a setup page,
the pick, the adapter's drop, the placement, Confirm, the Pair page's checkbox and code,
and New agent's Finalize, answers a refusal on the page it was posted from. A refusal the
write answers as bare text, the store's refusal, a malformed form, the admin gate, the
write's bound or a fault, is drawn in the design system's notice, a fail status and an
alert a reader announces, in a notice region each such page draws empty below its
heading. To a form posted by htmx the notice alone is the answer, swapped into that
region, so the page and its fields stand as they were; to a plain post the page is drawn
again with the notice in that region, at the refusal's own status. A success is the
page it leads to, by htmx's redirect where the post was htmx's. An answer that is
already a page, as the Pair page's exchange and Finalize draw their own refusals,
stands. Where the page cannot be drawn, for a person without the admin grant among
others, the notice stands on a page of its own with a link back to the page, so no
refusal is ever a bare body. The pick, the drop, the placement, Confirm and the Pair
page's checkbox post by htmx; the Pair page's code and Finalize, whose answers are
pages, post plainly.

**How the declaration begins after a pairing**, on the operator's ruling of 2026-11-24:
"A. The Pair page leads straight into the next page for that agent." The Pair page's
success leads into the directories page for that agent, and the Agents list opens it
there, while its declaration is open and after.

**The name New agent takes is the name admin derives the agent's identities from.** On
the operator's rulings of 2026-11-16 (setup pages) the appliance names its directories
and its admin entry after the agent, and admin derives the agent's accounts, groups,
cgroup and scope from `weaver-<name>`. **So New agent refuses every name
`weaver-admin-Spec` section 4 refuses**, read at WeaverAgent's `6b91747e` (merged
2026-11-15): its characters, its reserved suffixes and its two reserved names, which
this document cites and does not restate, since they name a box's accounts. **It refuses
too every name WeaverAgent's `create-agent.sh` refuses** at the same commit: a lowercase
letter, then lowercase letters and digits, 2 to 16 characters in all. That rule is the
stricter, and the only one of the two that bounds the length, since the name becomes an
account, a group and a directory. A name either rule refuses could not stand on a box,
so New agent takes neither. **It refuses too every name beginning `admin`, and
`stack`**, as WeaverAgent's `create-agent.sh` refuses them at `623fef40`: the appliance
keeps its administrative configuration in folders whose names begin `admin`, and a
folder named `stack`, beside the folder it makes for each agent, named after the agent,
so an agent of such a name would collide with one. The operator ruled `admin` refused
and `stack` refused on 2026-11-26 ("75 (e). Yes, refuse stack."); migration `0044`
holds both in the store's CHECK, beside admin's two names, `admin%` holding `admin` and
`admincon`. The rule keeps its name, the start page's rule
(`store::setup::agent_name`), unchanged, since the start page held it until the
operator's rulings of 2026-11-23 moved the naming to the pairing. The register's own
grammar (section 2.12) is wider and does not change here. **The agent's own account
takes the name** (the operator's word of 2026-11-16), named from `weaver-<name>`, and
**it is laid right after the pairing**, on the operator's words of 2026-11-25: "The
agent's own account is laid right after the pairing, over admincon, once the name
returns from Weaver Web." `admin-con pair` answers `paired` with the name (section 8.2),
and the appliance's setup script then lays the account at the appliance's screen, as
it lays the disks; Weaver Web asks nothing for it, on the operator's ruling of
2026-11-26: "Yes. The script creates the agent's account and folders at the screen,
and the trace directory with them." The connectors' two accounts are not the agent's:
"The admincon and gatecon accounts are in the template, made on the development side.
Their names never change. The script does not make them." **With the account the
script lays the agent's folder of per-agent files**, laid once the name is known, on
the operator's words of the same day. It holds the loop's directory and gatecon's
destinations file; root owns both, and the agent's group reads them. The file is the
operator's, by his words of 2026-11-26: "Each install puts the digest of gatecon's
destinations file in the trace." That it sits in this folder is the Planner's reading of
his words of 2026-11-25, and his to change. gate-con's config and its key file are not in that
folder's sentence: they are laid by section 8's trust rule, root's and gate-con's group's. The
folder's location is the appliance's, and no document here names it. What the box lays from the tuple once
Confirm stands is the rest of the agent (below). On the state drive each agent has a directory of its own under the state mount,
named for it, which holds the agent's folder and its home side by side.

**Every pane carries its backing and its status**, healthy states included: its backing
(`built`, `partly` or `unbuilt`), shown only where the browser's "Show build status"
switch is on (section 2.8), and a status word in a status mark (`ok`, `hold` or `fail`,
the design system's Marks). **A setup page names its stage once, at the rail's head**
(the operator's design of 2026-11-29, grammar item 1, which revises the walk notes of
the same day that dropped the "1 Declare" marks). New agent and the Pair page name it
once, above the title. No pane's title and no rail's tab carries one. **No pane is
unbuilt.** What the version does not offer stands in the page's one "Not in this
version" note below its panes (grammar item 3): the roster beyond one decoder and one
adapter on Models, another shard order and the fit on Placement, an agent on a host on
Directories, the board and the prompt tuple panel on Build, and the enrollment where
this build does not serve it on New agent and the Pair page. **A confirmed setup's
pages are its record** (grammar item 4). Models, Adapter and Placement draw the picks,
the context length, the turn context and the kept cards as records, with no input, no
browse, no pick and no "no pick" mark, since a confirmed setup never changes.
**Every page of the setup carries its foot** (the same notes): the previous page on the
left, or Start on New agent, which has none, and the next page on the right where its
condition holds. The Pair page's previous is New agent; the directories page's is its
setup's Pair page; each later page's is the page before it on the rail. The foot is the
design system's `pager`. **A
held pane says in its footer what it waits on and shows no value it did not read**: no
blank field passed off as a value, no input holding a value, no default device, and no
precision taken from a file's name.

**The setup is one row, mutable until Confirm** (migration `0026`), made when New agent
box names the agent, before its box pairs. It names its
identity, `st-` and sixteen lowercase hex, the agent's name by the start page's rule
above, the checkbox, the person who began it and when, its state, `open` or `confirmed`,
and a version every write checks against the page's read, a stale write answering 409
and writing nothing. One open setup holds a name at a time. Beside it, one row per model
role holds the role, the repository, the commit, the choice, the pull of section 2.15
that fetched it and the facts read from its header, and the setup holds the context
length, the turn context and the devices the placement page keeps (the devices since
migration `0029`). **The pages write no declaration row**, and the document's grammar of
section 6.1 is not extended. Every write is audited with the target kind `setup`, naming
the row. **An appliance's pairing links the setup to the register row** its exchange
writes, or whose box a replacement sets, and keeps which of the two it was (section
8.2), and **the setup keeps one survey report**, at the stage `pairing`, the one stage
of `weaver-survey/2`, verbatim with the time it arrived; a second run's report replaces
the row (section 8.3, the operator's ruling of 2026-11-25). A row kept under version
1's stage `drives` before that ruling stays in the store, frozen by migration `0031`,
is named by its arrival on the Pair page and feeds nothing.

**The identity's prefix is `st-` and not `su-`**, since the repository's privilege scan
(section 7.2) reads `su` standing as a word as the name of a privilege-escalating
program. **A new setup's checkbox starts checked**, which says virtual machine (the
operator's ruling of 2026-11-24): the setup's insert names it, so migration `0026`'s
default stays as merged and no migration is added. A setup saved unchecked stays
unchecked, since each state is an answer the operator sees on the Pair page and changes
there. **A confirmed setup's Pair page shows the machine's kind as text**, with no
form, and a post of it is refused as a confirmed setup's other writes are, with no
record (the Planner's ruling of 2026-11-24 on the second review).

**Each page:**

| page | live | held, and on what |
| --- | --- | --- |
| New agent | in order: "New agent"; "This page pairs an appliance with Weaver Web and names its agent."; the trusted network; **What an agent needs**: an agent runs in a VM made from the appliance, this version covering VMs only, one agent per VM the recommendation; the operator's part, "The operator holds the hypervisor, the cards, the disks and the network between VMs." (the operator's words of 2026-11-23); the two disks, on the operator's rulings of 2026-11-23, 2026-11-24 and 2026-11-25: the appliance comes with neither, "It comes with itself.", the operator adds both in the hypervisor, sized to their need, a models disk at least 10 GB larger than the model and a state disk of at least 10 GiB, the margin guidance and never judged; the setup script lists the drives, the operator picks each, its mount path preset to the default and another typed if the operator chooses, and a disk holding data kept or erased at the script's ask; the note, "GB10 Spark-class devices are hardware we want to deploy to and do not have yet."; **At the appliance**, five steps: start it with its two disks and sign in at its console as its starting user, its first password changed at the first login, neither named until the operator rules (`STARTING_USER`, `FIRST_PASSWORD`); run the command (`SETUP_COMMAND`, the script's name at the WeaverAgent seat's head and written in one place); the script prepares the disks, marks the cards and asks for Weaver Web's address on the management plane; step 4, that address, `link_address` else `link_listen` and never the data door's, with "Both planes share one door." where one door serves both (section 8); the script asks the appliance's name and dials, and the console shows the fingerprint and the code; the loopback and unspecified warnings of the Pair page on that address, the setup being a virtual machine; **Weaver Web's fingerprint** in four rows of four groups and the comparison's box; **Appliances awaiting final initialization**, each by the name typed in its setup script, its peer address and its wait, a choice by its handle, a loopback peer warned, "No appliance is waiting." with none, and "Refresh the list", a plain link to `/pair` with no polling; **Name the agent**, its field bounded by the start page's rule with the number from `NAME_MOST` stated, the code's field and Finalize the pairing, a button only once an appliance is listed, its footer saying that once paired the appliance's setup script lays the agent's account and its folder under that name. The last three panes are one form, its choice, comparison's box, name and code each `required`. After the form, **Setups not yet paired**, drawn only where an open setup's box is not paired, each such setup by its name with a link to its own Pair page, the one way to pair a setup begun before New agent; it releases and deletes nothing (the Planner's decision of 2026-11-26 on the review of pull request 214, the operator's to overrule). It names no CPU requirement and offers no host install and no replacement | the appliances, their form and the fingerprint, where the console's build serves no enrollment: the enrollment |
| Pair | for a setup begun the old way and not yet paired, as built, reached from New agent's list of setups not yet paired: what to do at the appliance: log in at its console, where the setup prompt at the first console login starts the appliance's setup script, which ends in pairing, give the script Weaver Web's address and port, and compare the fingerprint row by row before entering the code, naming no command until the script is merged; the checkbox, virtual machine or host, starting checked; the console's link address and port (`link_address`, else `link_listen`), which the box's setup asks for, and that the box must reach them; the warning where that address is a loopback address and the checkbox says virtual machine, and where it is an unspecified address, `0.0.0.0` or `::`, for a host and a virtual machine alike, since a listener binds it for every interface and it names no machine to dial (RFC 1122 admits `0.0.0.0` as a source alone, and RFC 4291 refuses `::` as a destination); the waiting boxes, each by the name it claims, its peer address and its wait, the console's fingerprint in four rows of four groups, the fingerprint's confirmation and the code's field, where the console's build serves the enrollment (section 8.2); once the box is paired, the paired line, saying the appliance's setup script now lays the agent's account and its folder under its name, then finishes the box's side; the survey's report at the `pairing` stage in a pane that holds no form, read or refused by section 8.3's reader and shown as below, saying before it arrives that none has and that the appliance's setup script sends it, and the way on to the directories page; before the box is paired, no report pane | nothing on the console's side; a box that dials: the appliance's setup script |
| Directories | the two directories as the operator lays them before pairing; the directories as mounted, from the report, with the judgments below; the host's form drawn and marked unbuilt, its models directory prefilled from `model_cache` where set | nothing on the console's side: Weaver Web lists and formats no disk, and the box reports its directories |
| Models | the repository and its branch, where a tag or a 40-hex commit is taken too, resolved to a commit; each choice by name, a `<details>` opening on a click to its parts, each by name and size, and its header's facts, read when it first opens; a gated repository with its accept link and a check again; the decoder's pick, which asks a pull (section 2.15) and lands on Adapter; the decoder's pane; the downloads' progress and record; the base's identity, computed from the cache; the models directory's need, the bytes of the picks' distinct blobs, judged against the models directory as the report shows it; the roster beyond one decoder and its one adapter drawn and marked unbuilt | nothing on the console's side; the picks' files moved to the appliance by `admin-con setup pull` (section 8.3), what runs it on an appliance being an ask upstream (`toddwbucy/WeaverTools#39`) |
| Adapter | the step right after Models, with a look of its own: a lead pane titled "Choose an adapter for this model, or none", naming the model picked (its choice, repository and commit) and, while no adapter is picked, a plain "No adapter, go on" to Placement; the adapters this server already holds for the model picked, each with its pick form; a repository asked and listed as on Models; the adapter's pick, which asks a pull and carries its scale; the adapter's pane, `ok` with none picked, saying the agent then loads its base alone and that the operator may go on to Placement with none, and a picked adapter's Drop; the downloads' progress and record, and the models directory's need, as on Models | nothing on the console's side |
| Placement | the context length, bounded below by the box's max-tokens-per-turn and above by the header's maximum; the turn context; the block count and the parts in shard order, from the header; the devices, a set of the reported cards by ordinal, held until a report brings them | the fit, drawn "planned, from the box's room plan": the room plan's answer over TLS, an ask on WeaverAgent |
| Confirm | every member of the tuple with its source, read or held, the box's members from the report; the survey's `image` members named the appliance's version; where no adapter is picked, "none picked: the agent loads its base alone" in the adapter's place, and no scale row; once asked, the transfer's file rows with each file's bar and result | nothing on the console's side; Confirm stands only once every member is read, the box's members once the box reports its directories mounted, and writes the tuple only once the transfer puts every file on the models disk (section 8.3) |
| Build | one pane, marked unbuilt, saying the appliance's setup script lays the agent's account and its folder at the pairing and the box lays the rest of the agent from the tuple once Confirm stands, and saying plainly that the console does not declare the fields no setup page asks yet, such as the sampler's values, the elections and the prompt, and that a load does not need them (the Planner's brief of 2026-11-28, part 5), and, where Confirm stands and the setup is paired, linking the agent's loop page (section 6.3) | the board and the prompt tuple panel, held by the rulings |

**In the Pair page's visible text the server is "Weaver Web", and "console" is the
appliance's alone** (the Planner's ruling of 2026-11-24 on the review): the appliance's
console, where the setup prompt stands, and Weaver Web's address, fingerprint and
config. So do the answers to its forms: a console serving no pairing answers "this build
of Weaver Web serves no pairing", and a code entered unconfirmed asks for the
fingerprint to be compared with Weaver Web's (the same ruling of the second review).
This document and the code's names keep "the console" for the server.

**The declaration runs in the order of the work** (the operator's words of 2026-11-27:
"the adapter should come right after the choosing of the model, infact there is no
reason why you can declare the model then immeidately go to declareing the adapters adn
then let them download and dont forget the download/progress indicator"; the Planner's
brief of 2026-11-28, part 4): directories, Models, Adapter, placement, confirm. Models
picks the decoder and its pick lands on Adapter, which picks an adapter from a
repository or goes on with none; a choice's header offers the pick for the role of the
page that asked it alone, and says on which step the other role is picked. **A file's
download starts at its pick**, so the decoder's runs while the adapter is chosen. Both
pages show the downloads: for each pull and each of its files by name, the bytes done
of its size, a whole percentage rounded down and a bar, a `<progress>` element, and the
same in all, re-fetched every 3 s, with no script. A queued pull says how many
downloads are ahead of it. **A part found on this server is marked at once, provisionally**
(the operator's ruling of 2026-11-29: "background that and give a provisional green
checkmark"): a file still to verify of a queued or running pull, whose blob stands in
the cache as a regular file of its size, read from its metadata alone, shows `found` in
the ok status, "provisional: on this server, its SHA-256 being checked", and never a
download's bar; a pull whose every file still to verify is such a part reads `checking`
in the ok status, found on this server with nothing to download, and Confirm waiting for
the check. A found part whose check passed reads found and checked. The panes poll
**until nothing on them can move**: the fragment answers 286, which htmx swaps and polls
no more after, once no pull is queued or runs and no verified decoder's identity is
still owed by its hash (the Planner's review of
part 4, 2026-11-28). The hasher retries a failure and records none, so an identity still
unread 30 minutes after the download ended is owed no longer: the fragment says the hash
has not finished in that time and to reload the page, and stops the poll. The byte
counts sum saturating. **A repository's choices are listed
by name**, each a `<details>` that opens on a click to its parts and its header's facts,
the header read by range when the choice first opens rather than when the page loads,
and read again at the next opening where a read failed and drew nothing. **A read that
answers with a failure says why and offers "Read again"**, a button asking the same
header, whose answer takes the fragment's place.

**The models page's roster is one decoder and at most one adapter on it**, the adapter
optional, on the operator's ruling of 2026-11-18. Extra models, adapter roles beyond the
one decoder adapter, a classifier-only agent and placement on the CPU are drawn and
marked unbuilt, never live, and a post that names any of them is refused, saving
nothing. A pick for a role the setup holds replaces that role's row, and the files the
earlier pick pulled stay in the cache. **An adapter's pick carries its scale**, a finite
number with no default, as the adapter binding's ADP-1 at WeaverAgent's `6b91747e`
admits it: a pick without one, or with one that is not finite, is refused, saving
nothing. **The scale's field carries one line beside it** (the operator's walk notes of
2026-11-29): "The scale is a volume knob on the adapter's change to the model: 1.0 is the
adapter as trained, 0 is the base alone. No default: every adapter pick sets it."

**The adapter's page has a look of its own** (the same notes): its own title, a line
naming the model picked, and a plain "No adapter, go on" while no adapter is picked.
**The adapters this server already holds for the model picked are offered there** (the
operator's addendum of 2026-11-29), each pickable with no download: every adapter a
setup picked while its decoder was of the same repository, commit and choice, with its
pull verified (the adapter's row names that base, migration `0038`, so a decoder re-pick,
which keeps the adapter's row, never offers it for the new decoder), and every adapter a confirmed tuple holds for that decoder, each choice once,
offered only where every file of its pull still stands in the cache, and never the one
the setup has picked. Its pick is an ordinary pick, at the setup's version with its
scale, and its pull finds every file in the cache. A drop removes a setup's adapter row,
so an adapter picked and dropped in a setup that never confirmed is not offered again.
**A confirmed setup's adapter keeps no base where it was picked before migration
`0038`**: the migration backfills an open setup's adapter from its decoder and leaves a
confirmed setup's rows as they stand, since a confirmed setup never changes (0029's
trigger refuses the write, and a migration that tried would stop the server's start).
Nothing changes for that setup; its adapter is offered through its tuple, which names
the decoder it was confirmed with, as before.

**The adapter is optional**, on the operator's ruling of 2026-11-18, within the scope of
the ruling of 2026-11-16: at most one adapter, from Hugging Face alone. A setup with no
adapter's pick reaches Confirm and confirms a tuple with none, and the agent is laid on
its base alone. **An adapter's pick is dropped by a write of its own**,
`POST /setup/{su}/models/drop`, which posts the setup's version alone. The form is
parsed to its shape before the admin gate, any other field answering 400. After the gate
the setup must stand (404), be open (409) and hold an adapter's pick (409), each refusal
recording nothing. The write deletes the adapter's row under the version check, a stale
version answering 409 after the first record, as every admin write's does, and its step
four runs in the task, and under the bound, that every admin write's runs in (section
2.13). A confirmed setup's model rows refuse the delete at the store too, by the trigger
below. A pull of the dropped pick's files still running runs on, shown with its cancel
on the account's page (section 2.15). The dropped pick's files stay in the console's
cache as every pulled file does, a replaced pick's too, nothing removing them, and are
laid nowhere, since the laying reads the tuple and `describe`'s `models` the setup's
picks. A later pick of the same adapter asks a pull that finds each blob standing,
records it found and fetches nothing, and resumes a cancelled pull's partial by range
(section 2.15). Only the adapter's pick is dropped, since every tuple holds a decoder.

**A choice is a model, not a file.** Files named `<stem>-NNNNN-of-MMMMM.gguf` with one
stem and one count group into one choice listing every part and their total size,
offered only where every part from 1 to the count stands at the commit. Every other
`.gguf` file is a choice of its own. The pick's form carries the repository, the commit,
the choice and the role, and the console takes the sizes and digests from Hugging Face's
listing at that commit, never from the form. **A pick asks Hugging Face for the listing
and the header after the admin gate and before its audited write**, so a person without
an admin grant causes no request to Hugging Face. No cache, and a connected account
whose token does not open, are refused before Hugging Face is asked. Each answer of
Hugging Face's that refuses the pick is resolved before the first record and records
nothing: no such repository or choice, a part missing, a gated repository the account
lacks, a header not read, a split count the names contradict, and a type that does not
admit the role. A token Hugging Face refuses is one refusal record, as on the account's
page (section 2.15). **The pick asks a pull** of the choice's parts through section
2.15's puller, **taken and queued while another pull or check runs**, so nothing
refuses the next pick because work runs and the operator goes on with every other page
(the operator's rulings of 2026-11-29); only a full queue refuses it, saying so on the
page it was posted from. The setup's role row names the pull. The role's row and the pull's rows land in one transaction.

**Each choice's header is read before any download**, by a range read of its first
part through the commit with section 2.15's client and its `Authorization` rule. The
read stops at the end of the metadata or at **16 MiB**, whichever comes first, a header
running past it being "not read". Each choice's header is its own fragment, so a
repository of many choices costs a read per choice shown, at most four reads in flight
across the console, and the facts read are kept in the server's memory by repository,
commit and path for the process's life, at most 1024 entries, the oldest dropped first,
since a file at a commit never changes. An answer of the file's own is kept, its header
or "not read" with the reason, and a fault of the read is not, a gated file or a refused
token included, since it holds for the read and not for the file. A 404 is not kept
either, since a private repository answers 404 to an account that cannot see it, and the
page and the pick show it "not read" as they show an answer of the file's own. The read
follows a redirect as a pull's fetch does (section 2.15), at most five, the token on the
base's origin alone. The pick reads its choice's header again where none is kept, and
the role row keeps its facts.

**The header is read by a GGUF reader of the console's own** (`src/gguf.rs`), linking
no crate of the agent (section 1). It reads versions 2 and 3, and every value type,
arrays included, an array of arrays one level deep and no deeper. **Every length and
count is checked against the bytes held before anything is read or allocated for it**,
so a string's length or an array's count past the buffer, and a header cut short, are
refusals and never a panic or an unbounded allocation. **What it keeps is bounded too**,
by this document's election of 2026-11-16, since the headers read are held in memory:
it keeps the general keys and the three under `general.architecture`'s own prefix, each
key's last value alone, a string of at most 256 bytes and a list of at most 4096
entries, a kept fact past either being a refusal. **A named fact of another kind than
its own is a refusal, never read as absent**, a float `general.type` or a negative
block count among them, and since a key's last value stands, an invalid value after a
valid one refuses too. Every other value is read past. It answers:

- the precision, the word for `general.file_type` in llama.cpp's file types, or "file
  type N" for a number it does not name, never a word guessed
- the maximum context, `<general.architecture>.context_length`
- the block count, the KV heads, `split.count` and `split.no`
- `general.type`, so a decoder's pick of an adapter's file, or an adapter's pick of a
  model's, is refused

**`general.type` admits a role** by this document's election of 2026-11-16: `model`, or
no type at all, admits the decoder, `adapter` admits the adapter, and any other type
admits neither, with that reason. A fact the header does not carry is shown "not read",
and a choice whose header's split count differs from its file names is shown with that
reason and offered no pick. A file that names no part counts as one, and so does a
header without `split.count`.

**Each file is named by its path under the models mount, in Hugging Face's layout**, the
layout of the console's cache (section 2.15) and the one a box keeps its models in:
`models--<owner>--<name>/snapshots/<commit>/<file>`, a relative link to the repository's
`blobs/<blob>`, which the agent follows to the blob and beside which it finds a split
model's later parts. The decoder's artifact is its choice's first part, and the
adapter's is its one file. The mount is the box's and enters no text of the console's:
the box's setup joins its own mount to each path. **The models page shows the models
directory's need**, the bytes of every pick's distinct blobs, a blob two paths share
counted once, judged against the models directory as the report shows it (below).

**The base's identity is computed from the cache.** An adapter binds to its base by
`base-blake3`, which weaver-spu takes as one BLAKE3 hasher over every byte of the first
part, then of each later part in split order (its `weights_hash` at WeaverAgent's
`6b91747e`). Once the decoder's pull is verified, the console hashes its cached parts
the same way, one hash at a time on a thread of its own, and keeps the digest in one
immutable row per repository, commit and choice (migration `0028`), since a file at a
commit never changes. Each part is read from its blob as the cache names it, the name
taken from the pull file's `lfs` flag (section 2.15), since a verified file's row holds
the console's computed SHA-256 for a file kept in git too. The row names the verified
pull it hashed and the bytes hashed. It is the server's own write, about a pull an
audited pick began, and carries no audit record. A start that finds a verified pull with
no row hashes it again, a stop of the server ending a hash between two reads, and the
page shows the identity "not read" while its hash runs. A drift between this hash and
the agent's fails closed, since admission computes the hash again and refuses a
mismatch. **The identity is computed for every verified decoder**, an adapter picked or
not, and the tuple records it either way, so Confirm waits on it either way. **What the
identity does not show** is that the adapter was converted against this base: it pins
the box's files to the console's pull, and the pairing of adapter and base stays the
operator's pick (section 10).

**The context length** is an integer from the box's max-tokens-per-turn to the header's
maximum. One below the bound or above the maximum is refused, saving nothing, and one at
either is kept. It is the declaration's `context-capacity`. The box's agent-creation
tool writes `max-tokens-per-turn` as 4096 into every declaration it lays and refuses a
capacity below it (`toddwbucy/WeaverAgent#580`), since a capacity under the per-turn
ceiling makes an agent whose turn can exceed its whole context, which an appliance fixes
only by taking the agent down and creating it again. The bound is one named constant
(`MAX_TOKENS_PER_TURN`, 4096), and the tuple carries it beside the context length, its
check refusing a context length below it, so a later per-agent value replaces it in one
place. Where the maximum was not read, the placement page holds the field with that
reason. Where the maximum is below the bound, no length fits: the page draws no field
and says why, and every post is refused.

**The turn context** is `continuous` or `independent`, each drawn with what it means in
plain words (the Planner's brief of 2026-11-28, part 4): continuous, "the conversation
carries over from turn to turn"; independent, "each turn starts fresh from the starting
prompt". Neither is drawn checked. A
post without one, or with another word, is refused, saving nothing. The agent reads its
absence as `continuous`, so the page never leaves the election to that default.

**The devices** are a set of the reported cards (which report, below), each named by the
ordinal the report gives it in PCI bus order, the order the agent numbers its devices
in. No card is drawn checked. An empty set, an ordinal the report lacks and a repeated
ordinal are each refused, saving nothing, since the agent's declaration refuses an empty
set rather than default to a device. The checked ordinals in ascending order are the
shard order, the first card holding the first layers, and another order is drawn
unbuilt. Until a report brings the cards, the field is held with that reason, and a
report that carries no card says the box reported none, a reading and not a fault. **A
kept device that a later report lacks** is named on the placement page, status fail, and
refused at Confirm, naming the ordinal, so the tuple never names a card the box no
longer reports (this document's election of 2026-11-17).

**The placement's save writes the three fields together**, each held to its source, and
a field the page holds is written none. The form is parsed to its shape before the admin
gate, and each refusal of its shape answers 400: a field the page does not take, a field
other than a device given twice, a context length that is not a positive whole number, a
turn context missing or other than the two words, and a device that is not a card's
ordinal or is given twice. After the gate the setup must stand (404) and be open (409),
and each field is held to its source, each refusal answering 409 and recording nothing:
a context length posted while no decoder is picked or while its maximum was not read,
any post where the maximum is below the box's max-tokens-per-turn, none posted once the
maximum is read, one below that bound or above the maximum, a device posted before the
survey's report, an empty set once it has reported, and an ordinal it lacks. A stale
version answers 409 after the first record, as every admin write's does.

**What the box reports reaches the pages through one source** (`src/box_report.rs`):
the cards and the box's members, read from the reports the setup keeps by the survey's
reader (`src/survey.rs`, section 8.3). The setup pages' tests supply a report through
the same seam. A store that fails to answer is a fault, never an absent report. Each
pane a report feeds carries its status, healthy included: read, refused, or waiting on
the report. The placement page's devices name the report as the source of the cards,
or why it brings none. Every value a report chose is
drawn through the templates' escaping, and none is drawn raw.

**What the report feeds**, this document's election of 2026-11-17, revised on the
Planner's rulings of 2026-11-24 on the plan and on its review, and on the operator's
ruling of 2026-11-25 that `weaver-survey/2` has one stage:

- The directories page shows the directories as mounted, from the report. The report
  itself shows on the Pair page, below.
- **One tuple stands on one report**: the cards the placement page offers and Confirm
  checks the kept devices against come from the report, as the box's members do
  (`box_report::Reports::cards`). Where it does not read, no card is offered and the
  devices pane names why. **Where the page offers no card, its save leaves the kept
  devices as stored**, the context length and the turn context saving as before, and
  the devices pane says the kept devices stand and that Confirm checks them once a
  report reads (the Planner's ruling of 2026-11-24 on the second review). Confirm's
  devices line then names the report's state (`box_report::Reports::cards_or_why`).
- Every box member Confirm reads comes from the report. The operator lays the disks
  before pairing (the operator's ruling of 2026-11-23), so the survey sees them mounted;
  an appliance whose drives were laid after its first report sends a second run's
  report, which replaces the row. Until the report stands and reads, Confirm holds and
  names why.
- A report that is absent or refused feeds nothing, and each page and member it would
  feed is held, naming it.
- **A row kept under version 1's stage `drives`** feeds nothing: no card, no member and
  no directory, though it arrived later and reads under version 1. The Pair page names
  its arrival, "not read", so the operator sees why it counts for nothing.

**Where the pairing stage's report shows** (#181), on the operator's ruling of
2026-11-24: "After a pairing succeeds, the Pair page shows the hardware report, read
only. The next page carries it into the declaration. This replaces my ruling of
2026-11-20." Once the box is paired, the agent's Pair page shows the report in a pane
that holds no form. **The report rides the pairing** (the operator's ruling of
2026-11-25 that "the survey's report is the receipt"; section 8.2): the exchange keeps
it with the row in the one write that pairs, so a page that says paired holds the
report, and the pane says that none has arrived only for a row paired before this
build. An unpaired setup's Pair page shows no report pane, and nothing of a report a
waiting box carries is drawn before its code matches, since until then it is the box's
claim. The directories page keeps the
directories as mounted, below, and does not show the report in full.

**The report on the Pair page**, this document's election of 2026-11-17: the report's
arrival and `taken`, then its members grouped: the image, the kernel, the machine, the
CPU (its flags as a count, the list folded), the memory, the driver and whether it is
loaded, the CUDA runtime, and the cards, each with its ordinal, model, PCI address and
memory. A box with no card says so, a reading and not a fault. **The network** follows,
as a group (the brief of 2026-11-25): the management plane's address as the report
spells it and its prefix length, the data plane's, and "separate" or "shared", read only
and judging nothing. A report whose drives are both not mounted is a valid report, read
whole. **A blank appliance pairs**, and the pane says what it lacks after the report's
arrival, one sentence per case, each place as the report names it (working text the
operator may reword): the state drive alone, "The appliance reports no drive mounted at
`<state place>`, where its state drive goes."; the models drive alone, "The appliance
reports no drive mounted at `<models place>`, where its models drive goes."; both, "The
appliance reports no drive mounted at `<state place>` and none at `<models place>`,
where its state and models drives go." Where both are mounted, no sentence stands. The
directories page then shows each drive not mounted, and Confirm holds until a later
report shows both mounted.

**The directories as mounted**, on the operator's rulings of 2026-11-17 (the survey's
reading) and 2026-11-23: each drive of the report, with its role, its directory (the
mount point, as the operator chose it), label, filesystem, size, free space and project
quota. Three judgments, each shown on the directory:

- A drive not mounted holds Confirm, naming it.
- A state drive whose filesystem's size is under 9 GiB (9663676416 bytes) holds Confirm,
  naming its size, on the operator's ruling of 2026-11-17 (the state drive's figure).
  The state mount is required for every agent at a minimum of 10 GiB of disk (section
  8.3), and the judgment is made at 9 GiB of filesystem because a filesystem reports
  less than its disk: a 10 GiB disk formatted ext4 with its defaults reports about
  9.75 GiB, which clears the figure.
- A models directory whose free space is under the models directory's need is a warning
  and not a hold, since moving the model to the appliance is an act of its own: `admin-con
  setup pull` refuses before any byte where the free space is short of what it has left
  to write (section 8.3).
- **No page judges the models disk's margin**, on the operator's ruling of 2026-11-24:
  "C. The 10 GB margin is guidance only, stated on the requirements page. No page
  warns." No judgment, warning, footer or held state names it, and a models directory
  whose filesystem is short of the margin and holds the need is judged by its free
  space alone. The models page shows the models directory's judgment
  beside its need too, and where none is judged it says which: no report, or the report
  refused. A report that reads always names the models directory, since section 8.3's
  reader refuses one whose drives are not state then models.

**A refused report**, this document's election of 2026-11-17: its pane names the
arrival and the cause by its number and in the format's words, with the status
refused. Neither the verbatim text nor the refusal's detail is drawn, the detail being
for the console's log (section 8.3). Each page and member the report would feed stays
held, naming the refusal.

**Confirm writes the deployment tuple**, one row, immutable (migration `0029`): a
trigger of the kind migration `0023` uses refuses any update and any delete, and a
second Confirm of a setup is refused. It names its identity, `dt-` and sixteen lowercase
hex, the setup, the pulls, the person who confirmed and when, and every member with its
source:

| member | source |
| --- | --- |
| the model's repository, commit, and each part's path under the models mount, blob, SHA-256 and bytes | the pull's record, verified (section 2.15) |
| the adapter's, likewise, where one is picked | the pull's record, verified |
| the adapter's scale, where one is picked | the setup, the adapter's pick |
| the base's identity | the console's hash of the cached parts, above |
| the context length | the setup, bounded by the box's max-tokens-per-turn and the header |
| the box's max-tokens-per-turn | the console's constant, `MAX_TOKENS_PER_TURN`, 4096 |
| the turn context | the setup |
| the virtual machine or host | the setup's checkbox |
| the appliance's version and its manifest's SHA-256, the survey's `image` members | the report |
| the driver's version and the CUDA runtime's version | the report |
| the cards, each by its ordinal in PCI bus order, its model, its PCI address and its memory | the report |
| the guest CPU: its vendor, model name, family, model, stepping, logical CPUs and flags | the report |
| the machine: its virtualization, vendor, product and version, the memory total and the kernel release | the report |
| the drives, each by its role, label, filesystem, size and project quota | the report |
| the report read, by its stage and `taken` | the report |
| the devices | the placement page, from the reported cards |

**Confirm shows one hash per part** (the operator's design of 2026-11-29, grammar item
5). A part kept in Git LFS is named in the cache by its SHA-256, so its row shows the
hash once, labelled as the blob's name too. A part whose blob is named by Git's blob
identity shows both rows. The tuple keeps both members either way.

**A tuple holds an adapter's members whole or not at all** (migration `0032`): its
repository, commit, choice, parts, pull and scale stand together, each held by its own
check, or are all absent where no adapter was picked. The base's identity is required
either way.

**The box's members are typed**, on the operator's rulings of 2026-11-17 (the survey's
reading). The tuple takes the report's facts of the machine and none of the moment's,
so not a drive's free space, which moves with use, and not whether the driver is
loaded, which the cards imply. The memory total and the kernel release are kept, since
they describe what the agent ran on.

**Confirm's image version**, on the operator's ruling of 2026-11-24 ("Yes."): the
confirm page names the survey's `image` members "the appliance's version" and "the
appliance's manifest SHA-256", read from the report as before, and the
tuple's member keeps its name, `image`, since the appliance is an image the suite
ships.

**Confirm's way forward stands only where every member is read**: the decoder's pull
verified, and the adapter's where one is picked, **Confirm waiting for every queued
and running pull** and saying so in words (a queued download waits in the queue, a
running one's files are still being downloaded or checked) and naming a failed one with
its reason, which names the part (the operator's ruling of 2026-11-29: "if the check
fails we catch it at confirmation page which WILL wait till all checks have passed"), the base's identity computed, the
context length and the turn context kept, the devices chosen and each among the reported
cards, and the box's members read from the report, every drive
mounted and the state drive's filesystem at 9 GiB or more. Until then Confirm holds and
says which members it waits on, naming the report, the drive or the ordinal. A post to
Confirm with a member unread is refused, writing nothing. Confirm then goes to the build
page.

**Confirm runs the transfer as its last check** (the operator's ruling of 2026-11-29,
"on the ticketed side connection, yes confirmed"; the transfer itself is section 8.3's).
Once every member is read, Confirm's post asks admin-con, over the admin connection it
holds, to copy every file of the picks onto the models disk, and **writes the tuple only
once every file stands there and matches its SHA-256**. The operator initiates nothing at
the appliance. In order:

1. Every member is read as above, every queued and running pull and check on the server
   among them. Otherwise Confirm holds, and its post is refused naming what it waits on.
2. The post's first record is written, then the `transfer` frame is sent. Where the
   agent's admin connection is not live, the post is refused saying the admin link is
   down, and writes nothing. Where the connection offers no transfer, the post is refused
   naming the reason admin-con gave and the way on: its models directory set and
   admin-con restarted, then Confirm again. Confirm writes the tuple only through the
   transfer, which finds a file already copied into that directory by hand with
   `admin-con setup pull` at the appliance's console and moves no byte of it.
3. The transfer runs in a task the request cannot cut, and the page answers at once.
   Confirm's pane re-fetches a fragment every 3 seconds that draws one row per file:
   its path, its bytes, a bar while it is written, and its result (`found`, already on
   the disk; `pulled`; or `failed`, with its reason).
4. A transfer that ends with every file `found` or `pulled` writes the tuple as above,
   under the version the post named, and the outcome record names the first. A failed
   file is named, the setup stays open and the outcome is a refusal. Confirm again
   resumes from the partials the box kept and skips every file already right. A setup
   whose version moved during the transfer is refused as stale, writing no tuple. A
   post naming a version the setup no longer holds is refused as stale before step 2,
   with no record and no transfer asked, so a stale page runs no copy to a refusal at
   its end. **A tuple refused after a `done` transfer reaches the page**: the refusal
   is recorded on the transfer's row (`tuple_refused`), and the pane draws it, stops
   re-fetching, and links back to the Confirm page read again, whose Confirm finds
   every file already right.
5. One transfer runs per setup at a time. A post while one runs is refused saying so,
   with no record, before step 2; the transfer row's index refuses a post that races
   it. A server restart ends a running transfer `ended`, and Confirm again resumes it.

**The tuple's write after the transfer re-checks the person's live admin grant and that
they are enabled, and not their session** (this document's election of 2026-11-29,
which the Planner accepted): the post that asked the transfer checked the session, and
a copy of 58.6 GB can outlast an idle hour, while the transfer's fragment is read
without refreshing the session's last use, as the downloads' fragment is. A grant
withdrawn or a person disabled while the transfer runs writes no tuple, and the
outcome is `failed`. While the transfer runs, the pane holds Confirm's
button back; once it ended, the button reads "Confirm again". Once the setup is
confirmed the fragment leads to the build page. A `done` transfer of a setup still
open is re-fetched 30 seconds more for the tuple's write, and the pane then says to
Confirm again. Where the agent's admin link is down or its admin-con takes no
transfer, the pane says so beside the button before any post.

The transfer row and its file rows are the record of what the box reported (migration
`0039`). The tuple's members stay the pull's record: the box's report proves the copy,
it does not replace the console's SHA-256.

**Confirm reads the box's reports inside its transaction**, this document's election of
2026-11-17, once its update holds the setup's row. A report's write holds that row
shared, so Confirm reads every report written before it, and a report written after it
is refused `setup_closed`.

**Confirm posts the setup's version alone**, every member read from its source and never
from the form. Its order is section 2.13's: the version parsed (400 for any other
field), the tuple's identity minted, the admin gate, the setup standing (404) and open
(409), and every member read, a member unread refused naming it (409) and recording
nothing. The write moves the setup to `confirmed` under the version check, reads every
member again inside its transaction and writes the tuple from what it read, so the tuple
holds what the sources held at its commit. Each part's path is relative to the models
mount, in Hugging Face's layout (`models--<owner>--<name>/snapshots/<commit>/<path>`),
and its blob is the cache's name for it (section 2.15). The tuple references its setup,
the decoder's pull and the adapter's where it holds one, the person who confirmed and
the base's identity row it read, by that row's digest too. **The same transaction grants
the person who confirmed `operator` on the paired agent** (the operator's ruling of
2026-12-02), authored by them and audited as every grant is, a `grant add` whose target
is the grant, its first record and its `ok` outcome committing with the tuple; where
they hold a live `operator` grant on the agent already, it writes none. A refused tuple
grants nothing. **A confirmed setup never
changes**: a trigger refuses any update or delete of the setup, and any write of its
model rows, once it is confirmed. A truncation fires no row trigger, so a statement
trigger refuses a truncation of the model rows while any setup is confirmed, and a
truncation of the setups is refused by the references to them and, cascaded, by the
tuple's guard. So a second Confirm meets a confirmed setup, and the tuple's
one-per-setup constraint stands behind it. **The confirm page's way forward is Confirm
itself**: the next page is offered only once the setup is confirmed, and a confirmed
setup's page draws the tuple from its row alone. **Where no adapter is picked, the
confirm page reads "none picked: the agent loads its base alone"** in the adapter's
place and draws no scale row, from the setup before Confirm and from the tuple's row
after it.

**The box is laid from the tuple.** The tuple holds every member the agent is laid from:
the decoder's artifact, the devices, the context length and the turn context, and where
it holds an adapter, the adapter's artifact, SHA-256 and scale with the base's identity
it binds to. A laying with no adapter carries no base identity, since the box checks the
base's digest only against an adapter's, and an absent adapter is a base-only load (the
adapter binding's ADP-1 at WeaverAgent's `be56d8c2`). They are read from the tuple's row
alone (`Store::laying`), so none stands before Confirm. The max-tokens-per-turn the
tuple carries is not among them, since the box's agent-creation tool writes its own.
`admin-con setup describe` answers them to the box's setup, as `laying`, only once the
setup is confirmed (section 8.3), so nothing the box lays is chosen after Confirm or
left to a default of the box's own tooling. That tooling's taking the devices, the
context length and the turn context is WeaverAgent's (section 10).

**No SSH key goes down** (the Planner's brief of 2026-11-28, part 5): the appliance
ships with SSH off, so the console holds no SSH key setting a page writes. The page that
held the operator's SSH public keys (migration `0027`, as built on 2026-11-16) retired
that day with its route, its sub-tab and the directories page's pane; the table and the
audit's target kind `ssh_key` stay, the rows it wrote untouched, and `setup describe`
sends its `ssh_keys` member always empty (section 8.3).

**The pages reach no agent and no box.** A write lands in the store and, for a pick, in
the puller's queue: no frame leaves on the link, no verb is asked, and nothing is
installed. The box's side of each held part is stated in sections 8.2 and 8.3, and what
they leave open is section 10's.

### 6.3 The loop page

**The loop the agent runs is one the operator creates in Weaver Web**, on the operator's
words of 2026-11-25: "January runs a loop the operator created in Weaver Web. Any
loop." A loop is one wire file, the grammar of `weaver-harness-loop-contract` section 7:
one UTF-8 Python file of at most 256 KiB defining `on_turn(board, text)`. Weaver Web
keeps its text, versioned per agent; the agent's side runs it. The loop is a component
of the harness, not a second party beside it. **Test**, whether the loop is functional,
and **evaluate**, the agent's behaviour in context, are his two later words: create and
test are on the January path, and evaluate follows.

**The page for January is the drawn board**, on the operator's rulings of 2026-12-02,
which ratified the Loop page's design: on 2027-01-18 the board is drawn and fully
working, the administrator its only user, a working prototype to show other engineers
and not a code release; the release is expected in February. This replaces his words of
2026-11-25, "The loop page for January is a text editor on the wire file, plus reload."
**The checkpoint of 2026-12-15 takes the shorter route**, by the same rulings: today's
page shows the agent's objects as a list, with Claude Code's strip beside it, and the
board follows. The operator saves a loop as objects, each object's test passes, Weaver
Web assembles them into one file and records which objects made it, and that file is the
next saved version, installed and run as every version is.

**This section holds three things.** The page as ratified and what each date builds of
it; the objects and the assembler, which the checkpoint builds first; and the page as it
stands, which the checkpoint builds on. Today's page builds create and reload. Laying a
saved version on the appliance and reading it back are section 7.4's, on the page as
Install and Read back (the loop's carry, child 4), and so is saving a draft of Claude
Code's as a version, the page's From a draft pane where Claude Code's switch is on
(child 6).

**The page as ratified has five regions**, with only the board panning and zooming:

- **The head** runs across the top: the agent's name, the maintenance mark, the tuple's
  chips, Run end to end, and Apply and reload, which is an unload and a load until two
  reloads exist (WeaverAgent #685).
- **The left column** holds three boxes, each folding to its header, in this order: the
  deployment record as Confirm locked it, read only; the system prompt's box; and the
  pieces, the staged parts and the flow symbols to draw with.
- **The board** fills the middle. It draws the loop as a frame, the gate the door on its
  edge, and the staged parts and the objects inside it, the decoder one station the loop
  may visit once, several times or not at all. The trace runs along the frame's foot as
  the harness's own work, and what state holds is teed off it. A staged part is drawn
  with double side bars and state as a cylinder; an object is a line with its flow
  symbol on it.
- **The bottom strip** has two tabs: Claude Code, which writes each object and its test,
  and Talk to the agent, the test prompt through the gate.
- **The right column** holds the per-turn trace template, what one turn will leave on
  the trace, and under it the panel of whatever is selected.

With the board, the tab named Build becomes Loop and opens the agent's own loop page.
The server draws the board as SVG, so it reads with no script; one served script,
`board.js`, adds pan, zoom, select and drag under `script-src 'self'`, and saves go
through htmx as everywhere else. The grid, its collapse plan and the board's vocabulary
are the design system's (`docs/design/system/components/LoopPage` and `Board`, act J1).

**The system prompt's box** sits between the deployment record and the pieces. The
operator drops the prompt's plain text in it. It can be changed only while the agent is
unloaded, and while the agent is loaded the box is locked and says why. Setting up an
agent is administrative, so the prompt goes in through admin-con and never the gate, by
version 4's `install_prompt` of `weaver-admin-operator-contract` (section 8.12, at
WeaverAgent `e06f1f09`, the merge of #715), and the harness seats it at the front of the
context at every load. Its hash belongs to the load-time prompt tuple, beside the loop
file's. The box's behaviour is an act of its own.

**What each date holds.**

| Date | Holds |
|---|---|
| 2026-12-15, the checkpoint | none of the five regions: today's page gains the object list with Assemble and save, and Claude Code's strip |
| 2027-01-18, the prototype | all five regions, the administrator the only user: the board drawn and drawn on, the left boxes, the strip's two tabs and the right column; the per-turn trace template is the first to go to February if drawing slips |
| February, the release | the verb search in the pieces box, the check that each leg can be said as a verb and a noun, and library loops, a folded box that hides wires on the board and never on the trace |

**Objects.** A connection the operator draws is an **object**: a line with a flow symbol
on it, the line and the symbol one object with parts. Its **symbol** is one of three, a
process, a decision, or an in or out for a turn arriving or a reply leaving, and says
what is done and to what. Its **ends** say where it comes from and where it goes. Its
**legs** are its asks: **each leg is one ask and one return** from the loop contract's
closed list, section 6.1's wire, and an object is where several wires meet. A leg names
its condition, its verb, its mechanical noun, its ask and its **keeps entry**, what of
the event its ask writes to the trace stays in state. **The whole object is one piece of
Python with one test and one hash**: its Python and its test are the pair Claude Code
writes (section 2.16), and the object is selected, tested and hashed as one. **Weaver
Web keeps the objects**, each version append only, with its symbol, legs, ends, Python
and test and a hash of each, and the digest of the prompt Claude Code wrote the pair
under (how an object is stored, below), and the appliance keeps running one file. Saving
an object
takes a loop save's order and grant (below), and an object's Python and test enter no
audit record, log line or error, as a version's text does not.

**A leg's keeps entry is part of its object** and covered by its hash, on the operator's
ruling of 2026-12-02 that what stays in state is declared in the loop, on each write to
the trace, when the loop is made. Weaver Web stores each entry from the first act that
stores objects, though nothing reads it yet. **Merging the entries into the loop's file**
is a later step, after WeaverAgent's act that defines that table in the loop and its
reading at load; until then the assembled file carries none, and the agent keeps what its
declaration elects. The harness keeps the system prompt's text whatever a loop declares.

**Objects do not go on the trace.** The trace records the asks, and it is given no field
naming an object. To get from a trace back to the code, the load record names the file
by its sha256, and Weaver Web names the objects that made it.

**How an object is stored** (migration `0046`, `src/store/loop_object.rs`; the
checkpoint's act C1). One row of `loop_object` per version of an object, its identity
`ob-` and 16 hex digits, written by that module alone and never changed or removed, an
update, a delete and a truncate refused by trigger:

- **Its name** is its Python function's name and its draft's: a lower-case letter, then
  lower-case letters, digits and `_`, at most 64, never `test_` first (section 2.16's
  draft names), never a Python keyword, and never a name the assembled file or its
  runner already holds: `on_turn`, the loop's own entry; `board` and `text`, the
  entry's two parameters; `json`, `re` and `weaver_board`, the file's imports; and
  `fake_harness`, the runner's other fixture, whose name the runner refuses (section
  2.16). An object of one of those names would rebind it in the one file, or its test
  could never run. An object's versions count from 1 under its name on its agent.
- **Its card** is its declaration in one canonical text: a `symbol` line (`process`,
  `decision` or `in_out`), a `from` line and a `to` line for its ends, then a `leg` line
  per leg, from 1 to 64, its five members split by tabs in the order condition, verb,
  noun, ask, keeps entry, every line ended by a line feed. Each member and each end is
  1 to 256 bytes with no control character and no space at either end, and each ask is
  one of the loop contract's closed list on today's seam (`seated`, `turn_context`,
  `first_turn`, `fullness`, `flush`, `recall`, `shape`, `turn`). The store writes the
  card from its parts and refuses any text it would not write, so a card has one
  spelling; at most 16 KiB.
- **Its Python** is at most 262,144 bytes, a wire file's bound, and **its test** at most
  1 MiB, a draft file's (section 2.16), neither empty, each judged as a wire file is.
- **Its digests**: the card's, the Python's and the test's, each the SHA-256 of its
  text, and **the object's hash**, the SHA-256 of those three in that order, each
  followed by a line feed. The schema checks all four, each by a constraint of its own
  name. **The prompt's digest** stands beside them and outside the object's hash, since
  it says how the pair was written and not what the object is: the digest of the fixed
  prompt Claude Code ran under when it wrote the pair, today `RUN_PROMPT`
  (`src/claude/run.rs`), and the fuller fixed prompt for the chat window in the same
  field when it comes, with no change of schema (the Planner's addendum of 2026-12-03);
  none where no coding model's prompt is known.

**An object's save** takes the loop save's order (above): the identity minted, the
first record, then one transaction under the identity exclusion held shared that
re-checks the session and the `operator` grant and inserts the version at that object's
head plus one only where the head is the version the person read (0 for a new name),
otherwise stale, its outcome committed with it. The record's target kind is `object`,
naming the version, and its action is `object save <name> sha256 <hash> python <n> bytes
test <n> bytes`, never a text or a leg's members.

**Claude Code's strip on today's Loop page** (the checkpoint's act C5; section 2.16).
Where the `claude_code` switch is on, the page ends with the strip. For a person holding
the admin grant it holds three forms, Send (a message and the drafts folder's files to
read with it), Read the run and Read the file, each posting to the panel's own route
(`/admin/claude-code/send`, `/run` and `/read`) through the one ask core, recorded as
the panel's asks are, its answer drawn in the strip through htmx, or as the answer's
page without it. For any other grant holder the strip says it is for a person holding
the admin grant, and holds no form. A page's load asks nothing. The strip writes no
object: the operator saves the pair Claude Code wrote through A draft as an object
(below).

**A draft pair saved as an object** (`src/surfaces/loop_object.rs`; the checkpoint's act
C2). The pane A draft as an object, on today's Loop page, and its route, `POST
/agents/{agent}/loop/objects`, stand only where the `claude_code` switch is on, mounted
with Claude Code's asks as the From a draft pane's are (section 7.4), so off the route
answers 404 and dials nothing. Its form names the object, its card (the symbol, the two
ends, and the legs, one a line, the five members split by `|`), the version of that
object the person read, and, optionally, the run that wrote the pair. It takes the
save's order, then the asks', then the save's again: the form parsed and the card
checked with no record (400); the session; the grant as a loop's save reads it, none
answering as an unknown agent (404) and one without `operator` 403, each one refusal
record of the kind `object` with the action `object save from a draft`, before the agent
is resolved and before any ask; then `weaver-claude`'s `read` of `<name>.py`, its `read`
of `test_<name>.py`, and, where a run is named, its `run` of that run, each through
section 2.16's core with its own admin gate and records. **A Python or a test holding a
carriage return is refused**, never folded: the object's test runs the drafts as they
stand, so a CRLF the save stored as LF would never match the bytes tested, and the
version could never pass. The Python is judged as a wire file is and the test within
1 MiB. **Where a run is named, it must have written both
files at the digests of the bytes read**, and the object takes the digest of the prompt
the run answered (section 2.16); a run that wrote other bytes, or a service that names
no prompt, saves nothing. **The Python and the legs are read against each other** (the
Planner's rider of 2026-12-03), by a static scan of the Python's text: it defines `def
<name>(board, text):` at a line's start, and the asks it makes, each a call of the
board's method of that name or of `board.ask` whose first argument is that one string
literal alone, whitespace allowed between the tokens as Python allows it, are the asks
its legs name, none missing and none extra; a `board.ask` whose first argument is
anything else is refused, since the scan cannot read it. The scan reads the text as
written, comments and strings included, so it is the checkpoint's check and not a parse.
Each refusal is 422, says what failed and that nothing was saved. Then the save above,
its outcome answered as a loop's save's: 303 to the page, stale 409, authority gone 403.

**An object's test** (`POST /agents/{agent}/loop/objects/{object}/test`, mounted beside
it) takes the same grant before the version is resolved (an unknown version 404), its
refusal's action `object test`, then
asks `weaver-wire-test` to test the draft of the object's name, which runs the drafts
folder's two files as they stand. **A test is recorded only against the version's own
files** (migration `0047`, `loop_object_test`, append only): its row names the version,
the `test` ask that ran it, the runner's end, exit and time, the Python version the
runner checked, and the digests of the two files it ran, written only where those
digests are the version's Python's and test's, which a trigger checks again at the
insert; a pass is exit 0 and only exit 0 is a pass, by a named constraint. A test of
other bytes, the drafts folder changed since the save among them, records nothing and
is answered 409; a runner that names no Python or digests records nothing and is
answered 502; a recorded pass is answered 303 to the page, and a recorded failure 200
with the output's tail. An object version's last pass is what assembly reads (C3).

**A passed test before assembly**, on the operator's ruling of 2026-12-02. An object's
test runs as the **pre-push check**: `weaver-wire-test` runs it on the console's host
against a stand-in that answers the loop's asks with fixed values, with no network
(sections 2.16 and 8.4). It is a quick check of function, close to a lint, and says
nothing of a real agent; the real test is the end to end run through the gate. A pass is
recorded against the object's exact hashes and the Python version the runner checked the
test's Python against, **the version the runner names** in its `tested` answer (section
2.16; an object's test, above), since the runner refuses `wrong_python` on a mismatch and
so holds the version, and the server's config names none. **An object whose current
hashes have no passed test is not assembled**, and neither is one whose leg names an ask
outside the loop contract's closed list. That the operator read the test, which Claude
Code wrote too, is a mark and blocks nothing.

**The assembler** is Weaver Web's, written in Rust. It builds the one loop file in a
fixed template, **the same objects in the same order giving the same bytes**:

- **It puts objects in order and writes no logic**, on the operator's ruling of
  2026-12-02 that a decision's `if` stays in the object's own Python. It calls every
  object, in order, on every turn, and **stops calling once the pass has ended**
  (`board.ended`), so an object after the one that ends the pass is not called that turn.
- **A decision is a branch inside one object**, not a fork in the order of objects. A leg
  not taken costs nothing, since the object's `if` skips it, and a retry lives inside one
  object, since the assembler does not loop.
- **It keeps the grammar of section 7 of the loop contract**: it names each object's
  function itself, never with two leading underscores, so two objects cannot collide;
  an object's constants live inside its function; and it never edits an object's own
  text.
- **One end rule, in one place.** On today's seam, version 1 of the loop contract
  (`weaver-loop/1`), a board where no object reaches `turn`, or where more than one does,
  is refused, an object reaching `turn` where one of its legs names that ask. The rule is
  one function, since once the harness takes the loop contract's version 2 it becomes:
  every pass reaches `end` or `refuse`.
- **The file is the agent's next saved version** (`agent_loop`), so a save's bounds and
  its judgment of the text, Install, Read back, Reload and Which loop ran stand unchanged.
  **Its record names the file's sha256 and every object version that made it**, in
  order, and the file's docstring names them too (how the file is written, below).
  **A load of an assembled file therefore resolves, by its load event's digest (section
  2.12), to exactly one list of object versions**, the objects the loaded file was
  assembled from, which the page names (Assemble and save, below). That list is not
  which objects ran on a turn, since a pass that ends at one object calls none after
  it: which asks ran is the trace's. A load whose digest no assembly record bears, a
  version saved as text or a file laid from elsewhere, has no list: the page says which
  loop ran as for any saved version, or that no saved version here has the digest, and
  names no objects.

**How the file is written** (`src/store/loop_assembly.rs`; the checkpoint's act C3).
`assemble` takes the object versions in the order the operator gave and writes, in this
order: a docstring naming each version's name, number, `ob-` identity and hash, one a
line in calling order, so one digest resolves to one list even while a keeps entry is
not yet in the file's code; the three imports the loop contract allows, `import json`,
`import re` and `import weaver_board`; each object's Python as saved, never edited, two
blank lines before each; and `on_turn(board, text)`, calling each object's function in
order with `if board.ended: return` before every call after the first. Before it
writes, it checks what the file needs of each object: 1 to 64 objects, each name once;
each card as stored; **each Python's top level holds only those imports and its one
`def <name>(board, text):`** (the loop contract's grammar, section 7, for a file that
holds many objects: an object's constants and helpers live inside its function, and no
object brings a second docstring), read by lines, so a string whose continuation lines
are not indented is refused; the scan of its asks against its legs (C2); the end rule,
one function (`end_rule`); and the file within a wire file's 262,144 bytes. Each refusal
names what failed.

**The record** is migration `0048`, `loop_assembly`, append only: one row per assembled
version, its `lp-` identity, the file's sha256 and its object versions in calling order,
inserted in the loop save's own transaction (`Store::save_assembled`, which shares
`save_loop`'s session, grant and head checks and its outcome), so a version and its
record land together or not at all. Its trigger checks, at the insert, that the version
is the agent's own with that digest, that no object version is named twice, and that
**every object version is the agent's own with a test recorded as passed against its
own Python and test** (C2's `0047`); a refusal fails the save. The save's action is a
loop save's, followed by `assembled from` and the object versions in order, never a
text. A version saved as text has no record.

**Assemble and save on today's Loop page** (`src/surfaces/loop_assemble.rs` and the
Objects pane; the checkpoint's act C4). The Objects pane lists every object's head: its
name, number, symbol, ends and hash, each leg as `condition | verb | noun | ask | keeps
entry`, and its tests said (never tested, last test and last pass, each with the Python
and the time), with a Test button where Claude Code's switch is on and the person holds
`operator` and the admin grant (C2's route). Every grant holder reads it. A person
holding `operator` assembles: the form names objects in calling order, one a line, and
starts with the saved head's assembly's names, or every object's. `POST
/agents/{agent}/loop/assemble` asks no service and stands whatever the switch says. It
takes a loop save's order: the form parsed with no record (400: 1 to 64 names, each once
and of a name's shape, and the version of the loop read); the session; the grant, none
answering as an unknown agent (404) and one without `operator` 403, each one refusal
record with the action `loop save assembled`; the agent resolved; then, in the save's
bounded step, each name resolved to its object's head (unknown 422), each head's last
pass read (none 422, naming the head), the file assembled (its refusal 422), the first
record, and `Store::save_assembled`, answered as a loop save is. **The page names what
made a file**: under the saved head and under Which loop ran, where an assembly of the
agent's has that digest, "Assembled from" and each object version's name, number and
identity in calling order.

**The default loop is WeaverAgent's**, the one every new agent is laid with (section
7.4), and the board a new agent opens on shows it. On the operator's rulings of
2026-12-02 it is the bare loop, the gate, the decoder and out, a verification loop: it
shows the model running, WeaverAgent and a basic loop running, and the gate operating,
and its state holds only a short, generic system prompt installed at setup. It manages no
context and keeps nothing else in state, since both are the operator's choices. It
becomes the one-line loop with WeaverAgent's act that installs the prompt through
admin-con, or right after it. Weaver Web's copy of it is the first draft below.

**The page as it stands**, which the checkpoint builds on, follows. The checkpoint's
acts add their panes to it and state them here.

**Where it sits.** `GET /agents/{agent}/loop`, one page per agent, in stage 1 Declare,
in the Build page's place once Confirm stands: Build's pane links to it where the setup
is confirmed and paired, and the agent page links to it under its Declare pane (section
2.13). Its text panes carry `1 Declare`; its reload pane carries `3 Run`, since reload
is Run's verbs. The eight stages stay. **Every grant holder reads it**, and an agent
the person holds no grant on answers exactly as an unknown one (404), the identity
parsed first (400), as every reading page does (section 2.13). Reads are not audited.

**Its panes, in order:**

1. **The wire file** (`1 Declare`). The stored head's text, in a `<textarea>`, with the
   head's version number, its sha256, its byte count, its author and its time. **With
   no version stored**, the text is Weaver Web's copy of WeaverAgent's default loop
   (above), offered as the first draft and not saved, and the pane says so: "No loop is
   saved for this agent. The text below is today's compiled loop written as wires,
   offered as a first draft; it is not saved until you save it." It is the file
   `tests/fixtures/loop-wires-today.py`, carried byte for byte from the agent's side and
   pinned by its sha256, and the binary serves it from that file. **The copy has drifted
   from WeaverAgent's default since it was carried**, and it is replaced once, when
   WeaverAgent's default becomes the one-line loop: by that file byte for byte from a
   named WeaverAgent commit, pinned by its sha256, the pane's sentence then naming it the
   default loop every new agent is laid with. **Beside the stored
   digest, one sentence says what a save does not do**: "A saved loop is kept in
   Weaver Web and is not on the appliance until it is installed. An install changes no
   running agent: a reload runs the loop the appliance holds, the one the last install
   laid." For a
   person holding `operator` on the agent the textarea is a form with Save, carrying
   the version read (0 where none is stored); for every other holder it is drawn read
   only, with no form. The surfaces answer `script-src 'self'`, and today's editor is the
   browser's own textarea; the board's one served script comes with the board (above),
   under the same policy.
2. **Which loop ran** (`3 Run`): the register row's `loop_ran` (section 2.12), read at
   the page's read. "The compiled loop ran at the last load."; "The wires ran at the
   last load, sha256 `<hex>`," followed by "the saved version `<n>`." where a stored
   version of this agent has that digest, else "a digest no saved version here has.";
   "The last load named no loop this page reads." where the last load named
   none; "No load event is recorded for this agent." where none has landed. The
   header names the date the member carries, a live load event's or the `show`
   that changed it (section 2.12), and the footer says so. It says nothing
   of what the appliance holds now, which Read back reads (section 7.4).
3. **Install** (`3 Run`): one button laying the stored head, the form naming its
   version by its `lp-` identity, and saying an install changes no running agent;
   offered where the person's grants carry `install-loop`, a version is saved, admin-con
   is connected and stated `loop`, and its ceiling grants `install-loop`; otherwise drawn
   disabled with the reason of the first that fails. A connection that stated no `loop`
   reads "not here yet", never a failure (section 7.4).
4. **Read back** (`3 Run`): one button, offered on the same terms with `read-loop` and
   no saved version needed.
5. **Reload** (`3 Run`): one button, offered where the person holds `operator` on the
   agent, their grants carry `unload` and `load`, and the connection's ceiling grants
   both; otherwise drawn disabled with the reason, since the agent page offers or
   disables a verb and never hides one (section 2.13).

**A save** (`POST /agents/{agent}/loop`, the form's `text` and `version`) takes the
admin writes' one order of section 2.13:

1. **Parse**, with no record: the identity to its shape (400); the form read from its
   raw bytes, each value percent-decoded and then read as UTF-8, so a byte sequence
   that is not UTF-8 is refused and never replaced; **each CRLF stored as LF**, since a
   browser sends a textarea's line breaks as CRLF (HTML's form submission), so the
   fixture saved through the page keeps its digest; then the text refused, each with
   one sentence (400), where it is empty ("The file is empty."), longer than 262,144
   bytes ("The file is 262,145 bytes; a wire file is at most 262,144."), holds a NUL
   ("The file holds a NUL byte."), holds a carriage return left after the line breaks
   are stored, a lone one or the first of `\r\r\n` ("The file holds a carriage return
   that is not part of a line break."; refused and never folded, since a browser's
   parser draws each as a line feed and a save with no edit would change the digest,
   the Planner's decision of 2026-11-26), or is not UTF-8 ("The file is not UTF-8."); the
   version a whole number of at most 2^31 - 1 ("The version is not a whole number of
   at most 2,147,483,647."); a form that does not carry the text and the version once
   each, or carries another field, or a `%` not followed by two hex digits (`%+5`),
   refused too ("The form is not the loop page's: it carries the text and the version
   once each."). The bound is the contract's, counted
   after the line breaks are stored. **The route reads its form under a bound of
   2 MiB** (2,097,152 bytes; a body past it is refused 413 before any parse): the
   largest file the contract admits, in its longest form, is 262,144 line breaks, each
   sent as `%0D%0A`, 1,572,864 bytes of value, so the bound admits it with the field
   names and the largest version beside it. The grammar is not judged: it is the runner's and
   the laying line's, and Weaver Web runs no Python.
2. **The session**, then the version's identity (`lp-`) minted, then **the grant**: no
   grant answered as an unknown agent (404), a grant without `operator` refused (403),
   each with one refusal record.
3. **Resolve** the agent on the register (unknown: 404, no record). **No request
   reaches this answer today**: a live grant names an agent row (migration `0015`'s
   reference), no code path deletes a row of the register, and the reference
   refuses deleting one a grant names, so an unknown agent holds no grant and step 2
   answers first, with its record. The check stands as the order's step, not as a
   case.
4. **The first record**, target kind `loop` naming the minted version, the action
   naming the digest and the byte count (section 2.13), then one transaction under the
   identity exclusion held shared that re-checks the session and the `operator` grant
   (gone: 403, outcome `failed`), checks the version read is the head's (otherwise
   stale, 409, outcome `failed`, so nothing is saved unseen; a version read of
   2,147,483,647, which no version follows, is stale the same way), and inserts the
   version at the head's number plus one, its outcome committed with it. It answers
   303 to the page. **Step 4 runs in a task the request cannot cut, bounded until its
   COMMIT is sent by the silence bound**, as an admin's write's step four does (section
   2.13): a closed tab leaves no first record without its outcome, and a save still
   short of its COMMIT at the bound is never made, answered 503.

**A version is never changed or removed** (migration `0042`, by trigger), and its text
enters no audit record, log line or error.

**Reload** (`POST /agents/{agent}/loop/reload`) is today's `unload` then `load`, as two
of the person's own asks under one admission, as section 2.14's "save point, then
unload" runs: the identity parsed, the session, the admission (shed: 503, no record),
**then the role** (decision 6 of the loop page's brief): no grant answered as an unknown
agent (404), a grant without `operator` refused (403), each with one refusal record
naming the agent with the action `loop reload` (section 2.13), before any frame leaves,
whatever verbs another role carries; then a task the request cannot cut asks
`unload` through `Listener::ask_under` and, **only where it exits 0**, `load`; any other
answer ends the reload with no `load`. Each ask passes every gate a verb passes and is
recorded and audited as one (section 2.13), and each answer is drawn as it came (section
7.2), a refusal in its words, its `kind` and each member as it came, so a `load` refused
`ConfigInvalid` names what to fix after the unload ran, the page showing each step, or that the reload runs on past the silence bound
(202). **A refusal is answered at its own status, and a step asked before it is
drawn**, 500 included, so the page never hides an unload that ran; no grant answers as
an unknown agent with no page. **A reload left half done raises an alert** (section
2.14): where the `unload` exited 0 and no `load` was sent, and the door raised no alert
for the refusal (`Listener::ask_under_raising` says whether it did), the reload raises
one, kind `failed`, subject `reload`, naming the unload's first record, its summary
saying the reload unloaded the agent and the load was not sent, with the reason; none
where the refusal is that a `load` of the person's is already asked, since one is then
under way. It runs in the reload's task, so a refusal after the page answered 202 is
alerted too. An agent at rest is loaded from the agent page; an `unload` refused because the
agent is not loaded ends the reload, its refusal drawn. **Once the load event lands**,
the Which loop ran pane names the loop by its digest.

**A loop that breaks ends the agent's service**, as a refusal from today's loop does
(the agent's side's plan for its third act), and its reason is not yet a feed Weaver
Web reads (section 10). The page draws no break's reason.

```graph
node: web-a-loops-text-enters-no-audit-record
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-loops-text-enters-no-audit-record
```

```graph
node: web-a-wire-file-is-refused-past-its-bound-empty-with-a-nul-or-not-utf8
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-wire-file-is-refused-past-its-bound-empty-with-a-nul-or-not-utf8
```

```graph
node: web-a-loop-save-against-a-stale-version-refuses
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-loop-save-against-a-stale-version-refuses
```

```graph
node: web-only-an-operator-holder-saves-a-loop
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-only-an-operator-holder-saves-a-loop
```

```graph
node: web-a-loop-version-is-never-changed-or-removed
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-loop-version-is-never-changed-or-removed
```

```graph
node: web-the-first-draft-is-todays-loop-as-wires
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-first-draft-is-todays-loop-as-wires
```

```graph
node: web-the-loop-page-says-a-saved-loop-is-not-on-the-appliance
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-loop-page-says-a-saved-loop-is-not-on-the-appliance
```

```graph
node: web-the-loop-that-ran-is-the-composer-where-the-tuple-is-written
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-loop-that-ran-is-the-composer-where-the-tuple-is-written
```

```graph
node: web-a-reload-asks-load-only-after-unload-exits-0
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-reload-asks-load-only-after-unload-exits-0
```

```graph
node: web-only-an-operator-holder-reloads
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-only-an-operator-holder-reloads
```

```graph
node: web-a-reload-left-half-done-is-drawn-and-alerted
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-reload-left-half-done-is-drawn-and-alerted
```

```graph
node: web-an-objects-text-enters-no-audit-record
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-objects-text-enters-no-audit-record
```

```graph
node: web-an-object-save-against-a-stale-version-refuses
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-object-save-against-a-stale-version-refuses
```

```graph
node: web-an-object-version-is-never-changed-or-removed
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-object-version-is-never-changed-or-removed
```

```graph
node: web-an-objects-hash-covers-its-card-python-and-test
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-objects-hash-covers-its-card-python-and-test
```

```graph
node: web-a-draft-pair-is-saved-as-an-object-only-where-its-asks-are-its-legs
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-draft-pair-is-saved-as-an-object-only-where-its-asks-are-its-legs
```

```graph
node: web-an-objects-name-is-never-one-the-file-or-its-runner-holds
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-objects-name-is-never-one-the-file-or-its-runner-holds
```

```graph
node: web-an-objects-tests-are-said-with-each-tests-python-and-time
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-objects-tests-are-said-with-each-tests-python-and-time
```

```graph
node: web-an-objects-pass-is-recorded-only-against-its-own-files
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-objects-pass-is-recorded-only-against-its-own-files
```

```graph
node: web-the-same-objects-in-the-same-order-assemble-the-same-bytes
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-same-objects-in-the-same-order-assemble-the-same-bytes
```

```graph
node: web-a-board-ends-in-exactly-one-object-reaching-turn
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-board-ends-in-exactly-one-object-reaching-turn
```

```graph
node: web-an-assembly-names-the-passed-objects-that-made-it
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-an-assembly-names-the-passed-objects-that-made-it
```

```graph
node: web-a-loop-is-assembled-from-the-heads-named-each-passed
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-loop-is-assembled-from-the-heads-named-each-passed
```

```graph
node: web-claude-codes-strip-stands-on-the-loop-page-for-an-admin
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-claude-codes-strip-stands-on-the-loop-page-for-an-admin
```

## 7. The seams

### 7.1 The gate

A turn crosses at the gate as any client's does. The gate does not stream,
so a whole-turn answer is presented whole and an in-flight state is clear
rather than simulated. Closes render by kind. **A close that names no turn
is the agent's own stop where it is `stopped` and carries a `reason`**: the
agent closes that way when its working structure holds a hole, and stopped
and refused closes carry `reason` in place of `text`, per
`toddwbucy/WeaverAgent#59`. It renders as the agent's stop with that reason.
A close that names no turn and is not a stop the agent explains is this
crate's own defect and surfaces as an application error rather than as an
agent's words.

**"As any client's does" is the whole of the relation and the charter carries
no seam record for it**, as of 2026-09-16. `weaver-gate-world-contract` names
one party in the graph, `weaver-gate`, and signs the world in prose because the
graph carries no node for it, so a record naming that page as a `via` claimed
this crate was a signatory in its own name. It is not: a crate that happens to
be a client is an instance of the world rather than a party beside it, per that
page's section 0. What this crate builds against here is that page, which is
what an external contract is for, and **the reach is a seam that carries no
seam edge**, the far end having no node for an edge to reach. The channel is a
named local Unix socket, per `weaver-gate-PRD` section 2 and that page's
section 0, so the client end stands on the box the agent runs on by
construction rather than by a placement clause.

**gate-con is that client, and it is this crate's binary**, per the design
session of 2026-09-30 and the operator's ruling of 2026-10-01 that the two
connectors are this crate's. It is the operator's name for what the
whiteboard called web-con. It stands on the agent's box, dials the gate's
socket by path once per turn as the seed's gate adapter does, carries one
request line in and one close line out, and is admitted by the kernel's peer
credential. **What gate-con needs on the box is what the box grants it for
the gate, as `toddwbucy/WeaverAgent#70` rules**: an entry in the
declaration's allow list alone does not reach the socket, and this document
names no group, mode or path for it. Everything it carries crosses the link
of section 8 to the server, which never dials the gate itself.
**The server sends a turn to gate-con only for a person whose grants on the
agent permit `turn`**, per section 2.13, and gate-con relays what it is sent
and checks nothing of the person, the box's own gate for the data plane
being the gate's admission of gate-con's user. **As built on 2026-10-14 the
server sends a turn only through a person's path** (section 2.13),
admitted, checked and recorded under the shared hold, its text in the
frame and in no record or log line.
**It learns nothing of the interior and the server learns nothing through
it**: the tuple and the load state come by admin-con alone, per sections 7.2
and 8, and a gate-con that reported either would be reporting what the
contract's section 6 says it cannot know. **A turn whose request has crossed
to the agent runs to its end whatever becomes of its caller**, per
`toddwbucy/WeaverAgent#59`, so a turn gate-con abandons at its shutdown, or
one in flight when the link ends, has an unknown outcome: the server
answers it as sent and never answered, never as not connected, and the
agent's trace, relayed by admin-con, is where its outcome is read. **A turn
the gate admitted just before an unload closes unanswered**: the gate drops
every connection it serves as it is lowered, the turn recorded on the trace
as refused, per `weaver-gate-world-contract` section 5 at `43ba391`
(`toddwbucy/WeaverAgent#94`), and gate-con answers it as it answers any turn
whose connection closed after it crossed, unknown, the trace again being
where its outcome is read. **A turn
still waiting behind gate-con's in-flight bound at its shutdown never
reached the gate**, so gate-con answers it `not_started`, its own fault like
`busy`, while the link still stands, and its caller knows it did not run
and may ask again. On a link loss the connector cannot answer and the
server cannot tell a turn started from one queued, so every turn the link
held answers unknown, which is the conservative answer. **Every
gate connection lands in the agent's one conversation**, per the same
issue: turns from different callers interleave in its one session working
structure, which section 2.13 carries to the surfaces.

### 7.2 The admin verbs

**There is no admin socket as of 2026-10-02.** It retired on 2026-08-05, per
`weaver-admin-operator-contract` section 1, and nothing crosses into admin by
a channel. Each verb answers one JSON object, a `lifecycle-answer` or a
`lifecycle-refusal`, per `weaver-admin-Spec` section 2. A refusal is
admin's answer about the verb and never a load state: `no_such_agent` means
the agent is not registered on that box, never that it is unloaded, per
`toddwbucy/WeaverAgent#59`. **Eight are command lines as of 2026-10-08**, per
`weaver-admin-operator-contract` section 2 at `43ba391`
(`toddwbucy/WeaverAgent#94`): `show`, `validate`, `load`, `unload` and
`stop`, and `save-point`, which takes a save point of the running agent and
publishes it at once, `restore`, which names the save point the next load
restores, the one the agent's declaration names and never one the caller
chooses, and `force-unload`, the unload that completes without its leave
save point and records the loss. **`unload` refuses `ActivityNotAtRest`**
while a turn runs or gate traffic stands, touching nothing, and
**`SavePointNotTaken` naming the leg its leave save point missed**, per the
contract's section 5 since 2026-10-09: **only `published` ends the run**,
its save point standing unpublished and the next load recording the loss;
every other leg leaves the run standing at rest with its gate lowered and
nothing lost yet (the contract's S9), for a `save-point` and then an
`unload`, or a `force-unload`, which section 2.14's prompt offers the
operator. A `save-point` whose publication does not land, or whose copy does
not read back to its manifest line, refuses `SavePointNotTaken` naming
`published` too, the run still open. **`BoundaryUnverified` is refused at
every verb that publishes**, a `load`, an `unload` and a `save-point`, where
a save point's boundary cannot be verified, until the operator clears it on
the box (`toddwbucy/WeaverWeb#43`). Both are section 2.14's `data_at_risk`
alerts, with no web option. **`list` was retired by `toddwbucy/WeaverAgent#45`**,
because enumerating agents is this crate's register of section 2.12 and
weaver-admin is one agent's organ. **admin-con runs them, and it is this
crate's binary**, the management plane's one reach, and the server asks
admin-con over the link of section 8 rather than running anything. **admin-con
also reads the agent's `admin.log`**, admin's NDJSON record of the
boundary's activity (`weaver-admin-Spec` section 8: refused and read-only
verbs, `show`, a `stop` at rest, the relay's connects and refusals, each
line naming its caller's uid and its outcome as the answer or refusal
object), through the weaver-admin service's `log` connection, as the
paragraph on the log below states; each line it reads is an entry of
section 2.14.

**admin-con holds its connection with no agent laid**, on the Planner's word of
2026-11-25 accepting the plan, since an appliance pairs before any agent stands on
it and its loop is installed over admin-con (section 8.2). **Its one box
fact is `admin_socket`**, the service's socket, an absolute path: absent,
no agent is laid; present, an agent is. A config naming a member an older
admin-con read, `weaver_admin`, `trace_socket` or `admin_log`, is refused
at load naming it, so a config laid before the service's socket never
starts silently unlaid. One fact, the agent laid or not
(`AdminConConfig::laid`), chooses the invoker and the start line. **With no agent
laid** the door reads closed for that reason and admin-con opens no trace, the
ceiling is empty and admin-con asks the service nothing, so the server asks no verb, and no
`admin.log` is read and no entry raised, so an appliance with no agent shows no
alert for a log that does not yet exist. A config the
pairing's `adopt` completes holds no `admin_socket`; the act that lays the agent
adds it and restarts the service, whose next hello declares the ceiling the
service's `grants` answer then names. The staging tool of section 8.1 still requires the two
box facts for an agent it stages, `gate_socket` and `admin_socket`, since it
stages an agent's connectors.

**admin-con asks the weaver-admin service for the grants and the verbs,
and this crate holds no privileged invocation**, on the operator's rulings
of 2026-11-26, which revised the ruling of 2026-10-03 that admin-con's sudo
invoker be the one (`toddwbucy/WeaverWeb#14`), per
`weaver-admin-operator-contract` section 8 at WeaverAgent `265a332d`. The
service stands on the agent's box, admits admin-con's service user on its
local socket, reads the grant itself at every verb, and runs the fixed
lines; admin-con builds no command and runs no program. An observer's grant
names `show`, and an operator's adds `validate`, `load`, `unload`, `stop`,
`save-point`, `restore` and `force-unload`. At the contract's version 2
(section 7.4) an observer's also names `read-loop` and an operator's
`install-loop`, the role split of `weaver-admin-Spec` section 2 at
WeaverAgent `c247b5bc`, #680's merge. **The agent's page offers each
lifecycle verb that both the person's grants on the agent and the
connection's ceiling carry**, `save-point`, `restore` and `force-unload`
among them; the prompt of section 2.14 asks `save-point` then `unload`, or
`force-unload`, as the person's own asks; and every ask is authorized per
section 2.13 before it is sent. **The operator's reason holds**, that a root
process parsing arguments which arrived over a network is where a CVE comes
from: the server sends admin-con an abstract verb and a principal, and
admin-con sends the service the verb among the eight, the ten at version 2 or
the twelve at version 3 (section 7.4), and the principal for its record, which the service runs as fixed lines alone. The invoker is one
module, `src/link/service_invoker.rs`, over the socket's client of the
paragraph below, and `tests/no_privilege.rs` pins that nothing in the
repository invokes privilege, per section 9.

**One control connection per ask, and every word placed.** The hello's
`grants`, each verb, and each `run` poll after a drop open their own
control connection, so at most three stand at once, under the service's
eight. A verb holds its connection until its final line: `ran` is the
outcome (its exit code, its object, its standard error; a `stderr_cut` is
logged and not carried) and `fault` is admin-con's `fault`. **Every refusal
before a start is `not_started`**, the message naming the service's word,
since nothing ran: the opening's words, `ask_unknown`, `ask_malformed`,
`verb_unknown`, `grant_unread` and `not_started` itself. A word that says
admin-con or its config is at fault (`opening_malformed`,
`version_unknown`, `purpose_unknown`, `name_refused`, `ask_unknown`,
`ask_malformed`, `verb_unknown`) adds a connector failure entry of section
2.14, its kind `service_<word>`; `opening_late`, `full`, `grant_unread` and
`not_started` add none. Two words keep kinds of their own: **`busy`**, the
message naming the service's run, and **`not_granted`**, the service's read
of the grant at the verb, a fault kind of section 8 that the audit writes
`failed`, never run. At the hello, every refusal of the grants, the
opening's or `grants_unread`, declares the empty ceiling with the
`ceiling_not_read` entry naming the word, within the hello's 10-second
bound over the opening and the ask together.

**The connector after a drop.** admin-con asks one verb at a time, and
**before every verb but `show` its own connection first asks `run`**: that
answer's `ended` and `standing` are the baseline, what the service held
before the ask, so nothing admin-con remembers between asks (a `show`, its
own restart, an earlier exit of the table below) can make the reading
stale. A failure of the baseline is `not_started`, the verb never asked.
Where a verb's connection closes before its final line (or the service
refuses it `ask_outstanding`, refuses it after `started`, refuses it with a
word no verb's refusal holds, or sends a line no verb's), the invocation
keeps admin-con's slot and asks the service `run` every 2 seconds on a
fresh connection, reading its own run by the id `started` named or, with
none held, as a run of its verb that the baseline did not hold:

| The `run` answer | admin-con |
|---|---|
| same `instance`, its run standing, `started_ms` null or not | polls on; at the verb's bound admin-con answers `unknown`, and the slot is held until the run ends |
| same `instance`, `ended` its run | answers that `ran` or `fault`, and frees the slot |
| same `instance`, nothing of its own | answers `not_started`, and frees the slot |
| another `instance` | answers `unknown`, and frees the slot; the next `show` settles it |
| no socket answering for the verb's bound | answers `unknown`, and frees the slot |
| a poll refused `full` or `opening_late` | waits for the next poll |
| a poll refused with any other word | answers `unknown`, with an entry, and frees the slot |

**The first row holds the slot only while admin-con can read the run.**
Where the service stops answering, or refuses the polls for good, the run
may still stand, and the slot is freed: holding it on a service admin-con
cannot reach would hold every verb with no end, and the service's own
machine guards the run, refusing the next verb `busy` while it stands.
**A `show` is never listed as standing nor kept as ended** (section 8.4),
so a dropped `show` is `unknown` at once, never polled and never
`not_started`.

An orderly stop waits, within its grace, for the slot that such an
invocation holds, and invokes nothing. **The person never crosses to the
box** but as the principal the service records: which person asked is
section 2.13's audit record, and the service's own. The seed's
`lifecycle.rs`, which ran the verbs through an unscoped sudo, left the tree
with the act that built admin-con, and the sudo invoker that followed it
left with child 3 of `act/the-connectors-side-of-the-socket`.

```graph
node: web-a-verb-asks-the-service-and-reads-its-run-after-a-drop
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-verb-asks-the-service-and-reads-its-run-after-a-drop
```

**The service's socket has its client, ahead of admin-con's move onto it**
(`act/the-connectors-side-of-the-socket`, child 2, 2026-11-27), per
`weaver-admin-operator-contract` section 8 at WeaverAgent `265a332d`. On the
operator's rulings of 2026-11-26 the sudo rule moves to the weaver-admin
service's account, and admin-con asks that service for the grants, a verb,
the trace and the admin log's lines on the box's local socket. The grants
and the verbs moved onto it in the stack's third child, the trace in its
fourth and the log in its fifth, as the paragraphs above and below and
section 2.14 state.
The client is `src/link/admin_service.rs`. Each connection opens with one
line naming the contract's version, 2 where the service speaks it and 1
otherwise (section 7.4), its purpose and the configured agent,
and the service answers `open` with its `instance`, or one `refused` line
naming one of the contract's eighteen words. **Every line is read within its
bound and never past it**: the opening's answer at 4096 bytes with its
newline, within 11 seconds (the service's 10 and one more); a control line
at 256 KiB, the contract's own bound; a log line at 64 KiB, this crate's
bound over the contract's 8 KiB line escaped. A line past its bound, one cut
before its newline, or one that does not parse is the service's malformed
answer, never read further, and the connector's own lines are checked
against their 4096 bytes before a byte is sent. The client's tests run
against a fake service written from the contract's section 8.10
(`src/link/fake_service.rs`), which reaches no agent and no privileged
program, per section 9.

```graph
node: web-the-service-socket-bounds-every-line
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-service-socket-bounds-every-line
```

**The admin log comes through the service** (child 5 of
`act/the-connectors-side-of-the-socket`, 2026-11-27): admin-con's reader,
`src/link/admin_log.rs`, is a task of its own on the runtime that holds the
service's `log` connection, never a thread polling a file, so a slow or
silent service holds neither the trace nor the verbs. What each message
becomes, how every gap is marked and where each refusal word lands is
section 2.14's account of the connectors' entries.

```graph
node: web-the-admin-log-comes-through-the-service
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-admin-log-comes-through-the-service
```

**The ceiling is what the service's grants answer names, and a verb is
asked whenever the ceiling grants it.** admin-con asks the service
`grants` at each hello and declares exactly the verbs it names, among the
eight, the ten at version 2 or the twelve at version 3 (section 7.4), per section 8; a verb the answer names
outside the lines of the version the connection was opened at is logged and left out. The service reads the grant again at every verb, so a rule
changed since the hello answers `not_granted`. **The trace door's state never gates a verb.** The relay
of the paragraphs below runs only while the agent runs, so a closed door
while the agent is unloaded is the normal state, and `load` must be askable
while the door is closed. The door's state is shown on the row, per section 2.12. The
ordering of `show` answers against trace events, the four clauses of section
9, holds while the door is open. While it is closed, verb answers land at
receipt with their source, and nothing the agent writes to the trace while
it is closed ever writes the row, per the rule for a door's opening below.

```graph
node: web-ceiling-is-what-the-services-grants-name
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-ceiling-is-what-the-services-grants-name
```

```graph
node: web-no-privilege-in-the-repository
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-no-privilege-in-the-repository
```

`show` answers the agent's load facts, the observation exchange of
2026-09-04. Load
state is therefore **the agent's side's own word rather than an inference
from a socket's existence**: a `show` answer is admin's word, a trace event
is the agent's own record, and no surface labels either as inferred.

**What crosses out of the agent is the trace, and admin-con reads it
through the trace door, the relay the agent's start step launches.** The
trace crosses as NDJSON, one event per line, to a sink admin opens at load
under root, per `weaver-admin-Spec` section 5, and the contract's section 3
names a file as a conforming sink and the record behind it as the
operator's own. **A file is one destination an operator may choose, and
`/dev/null` is another**, on the operator's ruling of 2026-11-15: the
destination is a field set when the agent is created, not built (section
6.1), what
stands behind it is the operator's, and where it is not a file on the
agent's machine the trace door has nothing to serve, so the console holds
no trace for that agent (`weaver-web-PRD` section 10.6). Section 8.3 says
where WeaverAgent's documents as merged refuse a sink outside the agent's
territory. **Where the operator
chooses a file, the sink is root-owned and append-only**, per the
operator's ruling of 2026-10-01, whose reason stands: a file sink loses
nothing to an admin-con restart, a load needs nothing of this crate's to
succeed, and the file is the durable record itself, so nothing needs
teeing. What follows is the trace door where the destination is a file.
**Per the
operator's rulings of 2026-10-03, admin-con reads that file through the
relay and never by a grant of its own**, per `weaver-admin-operator-contract`
sections 1 to 3 and `weaver-admin-Spec` section 6. The relay runs beside the
worker for the run's life, holds the run's file by descriptor, and listens
on a socket only the agent's access group can reach, admitting exactly one
reader: admin-con's own service user, declared as the agent's
`trace-reader` in its boundary file. **The relay replaces the tail** because
a reader of the record through the relay reads it through no grant of its
own, so the territory's layout gives admin-con nothing, and because one
declared reader is the whole of the box's fan-out: more readers are this
crate's to serve, from the server, never the box's. The stream is one-way
and nothing behind the sink reaches back; what admin-con decides from
reading it comes back by running a verb, per the contract's section 6.
**admin-con reaches the relay through the weaver-admin service** (the
stack's fourth child, 2026-11-27), per `weaver-admin-operator-contract`
section 8.5 at WeaverAgent `265a332d`: it opens a `trace` connection on the
service's socket naming its agent, and after the service's `open` the
connection is the relay's wire, which the paragraphs below describe
unchanged. admin-con sends its whole request within one second of reading
`open`. **Every refusal of the opening is a closed door, never a refusal of
the position**: `relay_unreachable`, `full` and `opening_late` alike, the
door retried on the backoff; a word that says admin-con or its config is at
fault (`opening_malformed`, `version_unknown`, `purpose_unknown`,
`name_refused`) adds a connector failure entry, its kind `service_<word>`,
once per change of word and not at every retry. **A close before the
header has three causes**: the relay's refusal of the position, a relay
that died after the service dialed it, or a request that reached the relay
after its window. admin-con confirms it once, opening again at the same
position where at least two seconds of the opening's deadline remain (the
second opening stopping one second short of it), and always on the
stream's redial, which has no deadline: a relay whose window passed admits
the second opening, and the stream goes on unmarked; a relay that died is
refused `relay_unreachable`, a closed door; and a second close is read as
the refusal, which is not proof. **A second opening with no header by its
cut-off is a closed door**, as a first opening past its deadline is, with
no mark and the position kept: a timeout is not a close, and it comes just
when a late request is the likely cause. With less of the deadline left,
the first close is the refusal, as before.
**The load event in that stream, and its `wall_ms`, are the harness's**,
written on the harness's clock, which is not monotonic, and carried by the
sink admin opens, per `toddwbucy/WeaverAgent#59`. It carries the
declaration's digest, so the trace and `show` are the two sources of
section 2.12's tuple: a `show` answer is admin's word, a trace event is the
agent's own record, and both are the agent's side and never the data
plane's.

**The relay's stream, per `weaver-types-Spec` section 3.1.** admin-con
sends one `TraceRequest` line, an offset on a record boundary and the digest
of the record ending there, within five seconds of connecting and at most
4096 bytes. The relay refuses a position whose prior record does not hash to
that digest, before a byte is sent, so **only a clean close before any byte
is a refusal**: a partial header or a read error is a closed door, and the
next opening applies the admission's rule. Otherwise it writes a `TraceHeader` line
naming the file's identity, its device, inode and birth time in nanoseconds
where the filesystem reports one, and its `length`, the measure below,
then the trace's own lines byte for byte from that position, and at the
end of the file it keeps following, with a heartbeat line while idle. Every line the relay adds is a `TraceLine` whose
one member is `trace_stream`: `header`, `heartbeat` or `truncated`. **After
`truncated` the stream ends**, and admin-con requests again from offset
zero. The newest connection from the reader replaces the old. **One sink
serves every run**: each run appends to the same file and opens with its
`load` event, and a stream resumes across runs within the file, per
`weaver-admin-Spec` section 6. **The relay runs only while the agent
runs**, so the door is closed while it is unloaded, which is the normal
state: admin-con redials on its backoff. A relay that accepts a request
and drops it before carrying anything opens and closes the door on that
backoff, each opening asking `show`. **The door's state is admin-con's
word at admission and at every change**: the hello carries it at
admission, and because the connection outlives loads and unloads, every
change after crosses on the live connection as a frame from admin-con with
its date, and lands on the row like a link-state write, bound to the
connection that reports it, per section 2.12. That frame is `door`, with
its date, and at an opening the boundary the opening took. **A frame and
not a fresh hello**: the ceiling is fixed for a
connection's life as a security bound, while the door's state carries no
authorization, so it moves as the replay's marks do. A closed door while the load state is `unloaded` renders
as the normal state. A closed door while a run stands is shown as such for
the operator to read, and is never a fault this crate raises.

**Every opening of the door is an admission of the trace, and a closed door
writes nothing to the row.** At each opening, at the hello or later on the
live connection when the relay is reached, admin-con takes a boundary at
the opening and relays everything from the server's acknowledged position,
or from the backfill's start after a server restart, to that boundary,
marked replayed, which feeds the window and writes no member of the row.
It ends that with `caught_up`, and events after the boundary are live.
**Where the ceiling grants `show`, the opening asks it exactly as at
admission, including when it is asked**: the server asks it at the
opening, and admin-con serves it during the replay with no drain, per the
paragraph below on the server principal's `show`, so its snapshot is taken
after the boundary and every live event written before its invocation is
relayed after its answer. The opening completes only when both that answer
and `caught_up` have arrived. **An opening on the live connection serves
its own `show` before any ordinary verb**: from the opening, where the
ceiling grants `show`, admin-con serves only a `show` the server asked, as
during a replay, so a person's verb queued at the opening cannot hold that
`show` past the opening's deadline and close the connection
`admission_incomplete`, losing that person's answer. **The hold is set at
the hello as at every opening**: the hello is an admission, and where the
ceiling grants `show` its `show` is owed whatever the door's state, so a
hello with the door closed, which has no replay to restrict it, holds
ordinary asks the same way; one rule decides the hold at both. **The hold
ends when the server reports landed any `show` admin-con served under it,
or with the connection, and runs on no clock of admin-con's.** admin-con
keeps every `show` the server asked that it served under the hold, since
a close's `show` or its re-ask met while an opening is measured waits
behind the measure and is served under the hold ahead of the opening's
own, and the server reports no landing of it: a hold kept for its first
`show` alone would wait on that landing for the connection's life, and
with it every ordinary verb and the door's next opening (found in review
of #113 on 2026-11-14). The opening's own `show` is always among those
served, so its landing ends the hold. The report is section 8's `landed`
frame, sent only once the store took the observation, so a
`show` that faults, answers anything but a state, or whose landing fails or
stalls keeps the hold until the server closes the connection. Sending the
answer is not the end of it, since a send only queues the frame and the
server may still fail to land it, and no deadline admin-con could compute
is proven to outlast the server's own, which is the one clock. A new opening waits
until that hold resolves, so an earlier opening's `show` never clears a
later one's. **An opening is taken only while no invocation of this
crate's is in flight.** The door opens during a `load`,
since the start step launches the relay before the load's command exits,
and admin-con may reach the relay at any time; but it takes the opening's
boundary, reports the door open, and runs the opening's replay and `show`
only once the invocation slot is free, so the opening's deadline starts
when the opening is reported and never while a verb runs. The invocation
that opened the door is the one the opening's `show` would wait behind, and
a load may run far past the silence bound, so an opening taken at once
would close a normal long load's connection as incomplete and answer its
caller unknown. Nothing is lost by waiting: what the agent wrote meanwhile
stands behind the opening's boundary, and the opening's `show`, asked once
the load has answered, reads the state the load left. This is the admission rule below applied at every opening, not a
new mechanism, and the boundary's measure is the one elected below, the
header's `length` where the header names one. **A hello while the door is closed carries no
boundary**: the server admits it with the replay ended at once, `caught_up`
with nothing behind it, serves verbs per the ceiling, and their answers land
at receipt. So `load` is askable while the agent is unloaded, and nothing
deadlocks: the door opens after the load, that opening runs the rule above,
and the file's earlier contents never arrive as live events. **While a run
stands and the door is closed**, as when the relay died, which keeps it
closed until the next load per the contract's section 5, the agent may
still be writing. Verbs still serve per the ceiling and their answers land
at receipt, but **nothing the agent writes to the trace while the door is
closed ever writes the row**: at the next opening every event from the acknowledged position to
that opening's boundary stands behind the boundary and is marked replayed,
so it reaches the window and never the row, and the opening's `show`
re-establishes the row. That is the same discipline as a server
outage, and it is why landing at receipt is safe: the stale-event inversion
the four clauses of section 9 guard against needs an event from the closed
interval to land live, and none can. The drain before a verb applies while
the door is open. With the door closed there is nothing to drain, and the
row says the door is closed, so an operator reading a `show` answer knows
the trace behind it is not being followed. **One rule serves both seams**:
the acknowledged position and the replay boundary already exist to separate
what the server holds from what is new, and a door's opening is the same
seam as a reconnection, so it takes the same rule rather than a second
ordering regime.

**Every close of the door asks `show`** (this document's election of
2026-11-14), where the ceiling grants it and admin-con's hello stated
`close_show` (section 8), as the server's own ask, audited as the opening's
is, and holding nothing: no deadline closes the
connection on it, and no hold of admin-con's waits for its landing. A
run's end closes the door however it came, and the trace's `unload`
reaches the row only where the relay carried it before ending. On
2026-11-13 a relay ended without carrying it, and the row kept the
wind-down turn's `idle`, by event, while the agent was unloaded. A run
ended from the box's own shell ends the same way, and a crashed run writes
no `unload` at all. Only `show` and a live event write the state, and no
verb's answer but `show`'s writes it, so the close's `show` is what makes
the row true in each. **It leans on one thing: admin-con serves it right
after the close.** admin-con reads the door only while no invocation is in
flight, so it sees the close only once the verb that ended the run has
answered, and with the door closed there is nothing to drain; a slot still
held by a timed-out verb's process holds it as it holds any ask. **Where
it answers `in_transition`** and the door stays closed, the server asks
again 5 s after that answer (`CLOSE_REASK`), at most three times
(`CLOSE_REASKS`). Past them the row keeps its transition, dated, and
nothing asks again until the next admission or opening, whose own `show`
ends the re-asks. A state, a refusal or a fault ends them as well. A
re-ask resumes the connection's read without starting its silence window
again, so the re-asks never stretch the silence bound. **An admin-con that
states no `close_show` is asked nothing at a close**, and its closes land
the door's state alone, as before this rule: one built before the
capability ends its hold only at the landing of the first `show` it served
under it, so a close's `show` met during an opening would hold its verbs
for the connection's life. Its row is made true at its next admission or
opening, and the agent page says so (section 2.13). A console is routinely
newer than the admin-cons it talks to, so an agent's admin-con is replaced
with one that states the capability before the close's `show` reads its
row.

**The trace is replayed from an acknowledged position, and this is this
document's election of 2026-10-01 and not a ruling.** A reader that relays
what it reads and sends none of what it read while the link was down leaves
the server's copy of the trace permanently short of every outage. So the
server answers admin-con's hello with the last position it holds for that
row's trace, admin-con resumes the relay from there, and the server
acknowledges as it lands, so the position advances. **The acknowledged
position has three members, and together they are exactly what the relay
verifies**: the file's identity, as the relay's header names it; a byte
offset that is always a record boundary, per the rule stated below, so that
no offset in this document names the inside of a record; and **the sha256
hex of the record that ends at that offset, over the record's bytes from the
start of its line through its terminating newline**, absent only at offset
zero, which is the relay's own digest rule. A resumption is a
`TraceRequest` of the offset and the digest, and a check of the header's
identity against the position's. **admin-con's position is the relay's**:
it names a file by the identity the header gives, its device, inode and
birth time, `-` where the filesystem reports none and never zero, and
digests the whole record, in pieces where it passes the record bound, so a
position after any record is one the relay verifies. **The identity and the
digest each close what the other leaves open.** The identity tells a file
rotated between runs from the old one, which an offset alone could not: a
replacement grown past the acknowledged offset would otherwise resume past
its own prefix with no mark. The digest catches a file truncated in place
and regrown past the offset, which keeps its identity, and the relay refuses
that position before a byte is sent. **The bound is stated**, as the
relay's own documents state it: a file with no birth time rests on device,
inode and the digest, and a replacement reusing the inode that repeats the
record at the same offset reads as the old file. The identity and the
offset are admin-con's and the relay's, never a trace field, so resuming
reads none of the event schema this document restates none of. The
position crosses the link with every event, the server acknowledges it, and
the hello's answer carries it; **an acknowledgement never blocks the
server's read**, and one that finds the connection's write queue full is
dropped, since each names a later position than the last and the hello's
answer carries the position the server recorded rather than the last frame
it sent. **An acknowledgement never names an event the store does not
hold**, which the act that built the listener reads as a rule on the
connection: a store failure while landing anything on a connection closes
it with a typed refusal, the acknowledged position standing at the last
success, so the reconnection's replay resends the failed event and
everything after and the admission's `show`, where the ceiling grants it, is
asked again, and a pending ask whose answer could not be landed answers an
error and never the outcome.

**The acknowledged position lives for the life of a server process and is
not persisted**, per the operator's ruling of 2026-10-01: the server's copy
of the live trace is a live window and not a record, and durability stays
on the agent's box where the destination is a file, per the contract's
section 3 and the file sink above, and is the operator's where the
destination is another (`weaver-web-PRD` section 10.6). **The live trace
has no durable copy here, and that is scoped to the
live trace**: series derived from the record reach this crate's store
lawfully through `weaver-analysis-web-contract`, per section 7.3. A
persisted position would outlive the events it names, since the server
holds relayed events in memory and section 3.1's store holds a projection
and not the trace, so admin-con would resume past a hole no mark covers.
So within one server process a reconnection resumes from the acknowledged
position as written here. **A server that restarts answers the hello with no
position, and admin-con then relays a bounded tail**, with a discontinuity
mark at the front saying what was not relayed. **The tail's shape is this
document's election of 2026-10-05**: the relay cannot start mid-file
without a digest, and admin-con no longer reads the file, so admin-con
reads from offset zero, discards locally until it stands within
`backfill_bytes` of the file's end, and relays from the first record
boundary there; the file's end is the opening's boundary, the first of the
measures below. The link and the server's window stay bounded, while the
local read is not, which is the price of reading only through the door.
This is right because the record is the file on the box and the Replay
surface renders landed deposits through the analysis seam of section 7.3,
so the server's window owes completeness only to the process that holds it.
**Truncation and rotation are marked, and nothing is smoothed.** A
`truncated` line ends the stream, and admin-con requests again from offset
zero, marking the discontinuity. A rotation is invisible within a run,
since the relay holds the run's file by descriptor, and reaches admin-con as
a new identity in the next run's header, or as a position the relay refuses:
either way the old file's unrelayed tail is lost to the reader, sent as a
marked discontinuity, and the new file is relayed from its start. That is
the contract's rule in section 3 that nothing is shed silently. **Three
measures, each "everything the file held at that moment"**: the opening's
boundary, the backfill's start and the drain before a verb. **The first
two are taken at the header's `length`** where the header names one
(`toddwbucy/WeaverAgent` PR #174): the end of the last record complete at
the relay's size read for the request, read once the position verifies, a
record boundary like every position on the wire. The member is required
upstream and read as optional here, so an older relay's header, which
names none, takes both on the relay's heartbeat, which comes only once the
relay has sent everything the file held and has stood idle; one admin-con
serves either relay with no order of rollout. **The opening's boundary**,
the hello's or a later opening's, is the position the read reaches when
its offset is at or past the length, and the dialed position itself where
that already is, nothing read; under a header naming no length it is the
position at the first heartbeat after the opening's request. A heartbeat
before the length is the relay's word that the file ended first, and the
boundary is taken there, logged. **The length is a lower bound**: a
record completed after the size read, before the header reaches
admin-con, lies past it and is relayed live after `caught_up`. A redial
after a truncation reads under its new header's length. The opening reads from
admin-con's last relayed position, or from offset zero where the relay
refuses it or serves another file, and keeps the last `backfill_bytes` of
what it read, so the replay behind the boundary is sent from what it holds
where that covers the span from the server's position, and read again from
that position where it does not. **A position the server holds past a
boundary taken at its bound, or at the length, is caught up already**, once verified before
the replay ends, the verification running beside the connection's reads so
the admission's `show` is served meanwhile: the opening dials the relay at it, and where the relay
answers, nothing is behind it, `caught_up` goes at once, and the stream
resumes live from there. Where the relay refuses it, the position names
nothing the file still holds, so a mark goes at the replay's front and the
replay is a backfill to the boundary, the file's history staying behind it. **The backfill's start** is the first
record boundary within `backfill_bytes` of that boundary. **The drain
before a verb** reads the stream until a heartbeat dated at or after the
drain's start, never to the length: the contract places a reader's own
act by the trace's own events, never by the length alone, and takes a
boundary mid-stream by a new request, which would replace the live stream
for a lower bound. **Each falls back to a bound**: a relay that stalls
mid-read reaches neither measure, and a writer that never idles, or a file
that ends inside a record, gets no heartbeat, since the relay heartbeats
only at the file's end and never mid-line, which leaves the drain, and an
opening under a header naming no length, without one. **Where the
opening's read reaches neither by 30 seconds from the opening's start, the
boundary is taken at the position read so far**, the bound
covering the opening whole, its dials and its verification included, the
last part of it, 5 seconds, reserved for verifying the server's position,
and on the hello's opening the server connection's handshake and hello
not counted against it, since they fall between its read and its
verification,
so a relay that holds its header past it leaves the door closed, retried on
the backoff; and a verification that fails leaves the next opening reading
on from the boundary this one measured, so each attempt moves toward the
server's position: an earlier
boundary only makes more of the backlog live, the agent's own record in
order, so the row may read a transient older state and converges to the
trace's tail, and the opening's `show` re-establishes it. **Where none
dated at or after the drain's start comes within 10 seconds, the verb is
invoked anyway**: what is unread then is read after the answer and ordered
behind it. The inversion that matters, an unload written before a `show`'s
snapshot and relayed after its answer, cannot pass through that gap, since
an unload holds the box's invocation lock for its whole run and a `show`
meeting it answers `InTransition`, which claims no state (`toddwbucy/WeaverWeb#38`:
`{"kind":"in_transition"}` where another invocation holds the agent or the
harness answers it, and with `constituents` where a run holds the run lock
and no worker answers `Idle` or `Active`, or, per `toddwbucy/WeaverAgent#161`,
where the run lock is free and an ended run's processes still stand in the
agent's cgroup, `Unloaded` printed only once none stands; landed beside the
last state per section 2.12); a turn's event
ordered behind an answer is a transient the next event corrects. So a
writer that never idles never holds the link down or a verb back, and the
operator can always unload a runaway agent. **The residue narrows to the
order inside those windows**: the drain's, and an opening's under a header
naming no length or behind a relay that stalls. Section 8's one-connection
paragraph refers here for what a reconnection carries. **Every event
relayed from behind the file's tail at a reconnection is marked as replayed
on the link, and the replay ends with a frame admin-con sends when it
reaches the boundary**, immediately after the hello's answer where there
is nothing to replay; the server classifies every event before that frame
as replayed and every event after it as live, the boundary's offset rule
and the client's flag standing as checks that log a disagreement. **A
position is the byte after its record, so the event whose position equals
the boundary is the last one behind it, and an event beyond the boundary
is one whose position is past it**; the offset rule holds marks to this as
it holds records, since a mark carries the position relaying resumes at.
The
frame decides because the stream's order cannot: a file rotated after the
hello before any event of the boundary's generation reached the boundary
would leave every live event of the new generation looking like an older
generation's tail. Replayed events reach the server's live window only,
which says of each event whether it was replayed: they write no member of section 2.12's row, whose tuple and load state come
from `show` answers and live events alone. On every admission of an
admin-con connection whose door is open, and at every later opening of the
door per the rule above, the server first fixes the replay boundary, the
file position admin-con reports as its tail at that moment, so that every event
beyond it is live and every event behind it is replayed, in the reading of
a position above, and then,
where the agent's ceiling grants `show`, asks `show` for the row, so the
answer is admin's word from after the boundary and nothing that lands in
the file between the two can be classified as history, per section 2.12.
**The admission's `show` is required only where the ceiling grants
`show`**, per the operator's rulings of 2026-10-02 and section 8. Where it
does, it must land a usable observation within the silence bound: until it
does the row carries the last process's tuple and load state, and an
admitted connection standing on them is presence asserted on stale facts,
so a connection whose `show` errors, answers no state, or has not answered
by the bound is closed with a typed refusal (`admission_incomplete`) and
the reconnection asks again. **A landing is never polled once its
deadline has come**: the listener reads the deadline, kept as an instant,
at every poll of the landing and before it, since a single-statement write
that goes out after the deadline commits whether or not its answer is
waited for, and the row would carry a `show` whose admission the server
refused. That holds for a landing handed a deadline already past and for
one still waiting when the deadline comes, on the pool for a connection or
anywhere short of its statement. A connection closed as incomplete has
written none of that answer, and the reconnection's `show` lands in its
place. A statement that goes out before the deadline and is answered after
it still commits under a connection closed as incomplete, a window of one
statement's flight that section 10 holds open. **The rule is every bounded
write's** (this document's election of 2026-11-12, after a sweep of the server's
store writes under tokio's timeouts): each first record, outcome and refusal the
listener writes under a bound (section 2.13), the `failed` outcome of a first whose
frame never left among them, and each write of the alerts' worker and drainer
(section 2.14) reads its deadline before its write is polled, through one helper
(`crate::deadline::before`). A write still waiting when its deadline comes, on the
pool, on a lock or on an earlier statement's answer, is then dropped unsent, so a
caller that reports a write as not made at its bound is telling the truth, the same
one statement's flight excepted. Where the ceiling does not grant `show`, the
server asks nothing, admission completes at `caught_up`, and the row's
tuple and load state stand on live trace events alone, the row naming that
source and its date per section 2.12, so a surface says the state is
unconfirmed since the reconnection rather than presenting it as current.
Asking a verb outside the ceiling to complete an admission would be the
defect section 8 refuses. **admin-con emits everything it
sends over its connection, verb answers and trace events alike, as one
ordered stream**, and a verb answer takes its place in that stream at the
invocation rather than at the receipt: before invoking a verb admin-con
drains the relay's stream to its next heartbeat, per the measure above,
emitting every event read, then invokes with the stream unread, receives,
emits the answer, and reads on. The drain
is what makes "every event read before the invocation is ahead of the
answer" true of every event written before it and not only of those
admin-con happened to have read: without it an unread older load event
behind the tail would be emitted after a newer `show` answer and overwrite
it. Every event read after the receipt is behind the
answer, and nothing is read in between, so the snapshot the verb took somewhere inside that
span is newer than everything ahead of it and older than everything
behind. This holds for every verb answer and not only the admission-time
`show`. **Only a `show` asked by the server principal is served during the
replay**, the admission's among them, at once and between the replay's
frames, so it waits behind at most one, with no
drain, since held behind a long backfill it would miss the admission's
deadline. Its snapshot is taken after the boundary, and every live event
written before its invocation is relayed after its answer, in order: the
row may briefly read a state older than the snapshot, but it converges to
the snapshot's state, because the last of those events is what the
snapshot saw. A transient regression in a re-confirmation is acceptable,
and an inversion around a person's load or stop is not, so **every other
ask waits for `caught_up` and then takes the drain**: before `caught_up`
nothing live has been read, but a record appended after the hello is live
and merely unread, and an ordinary verb answered during the replay could
overtake it. admin-con knows the exempt ask by the frame alone, a `show`
asked by the server principal, which may ask only observation verbs: any
such re-confirmation acts on nothing and converges the same way, so the
rule needs no knowledge of where the admission's `show` falls among the
asks. The connector's socket holds a bounded number of
bytes unsent, so on a slow link the answer waits behind no send buffer
grown to megabytes either. **admin-con runs one verb at a time**, in one
invocation slot per admin-con process and not per connection, each from
its pre-invocation drain, where it takes one, through the emission of its
answer, and a second
ask that arrives while one is in flight waits its turn in arrival order,
so invocation spans never overlap and the ordering above holds for every
answer; two verbs run at once would let an older answer be emitted after a
newer one. The gate contract's rule for the data plane, one turn in flight
per agent and a second request waits, is the same shape on this plane. The
pause and the wait are bounded because the invocation is, the invoker's
bound capping it, and the drain by the relay's next heartbeat, which only
the measures' residue withholds. A relay that drops admin-con while it
reads nothing, during a verb, costs nothing: admin-con redials from its
position, which the relay verifies, and reads on.

**The answer and the invocation have named bounds**, per
`weaver-admin-operator-contract` section 3. A command line prints one JSON
object on standard output, at most 64 KiB. Exit 0 is an answer and 1 a
refusal; any other status, or a status with no object, is a fault the caller
answers by reading the next `show`. Standard error carries diagnostics no
caller parses. **`load` answers once the agent is up or refused**, within
the box's own bound, 900 seconds unless the agent's root names another, and
**`unload` takes at most 105 seconds**, per `weaver-admin-Spec` sections 2
and 3. **admin-con's verb bound is a member of its config that the install
sets above the box's load bound**, `verb_bound_secs`, 960 unless set, not a
constant of this crate. **A verb runs to completion**, per the operator's rulings
of 2026-10-03 on `toddwbucy/WeaverWeb#14`: an invocation finishes even when
its caller disappears, so at its bound admin-con leaves the run to the
service, answers `unknown`, and the next `show` reads the real state. **The
invocation slot stays occupied while admin-con can read that run standing**,
by the drop table above, even after its caller was answered `unknown`: verbs that arrive meanwhile
queue behind it under the existing bound and `busy`, and admin-con's
orderly stop waits for it too, per section 8. Answering at the bound and freeing
the slot would end the one-verb-at-a-time span while the verb still ran, so
the next verb could run beside it. **The slot is admin-con's own, one per
process, and is held across connection attempts**: a link that drops while
a timed-out verb's run still stands leaves the slot occupied, so a verb
asked on the fresh connection, admitted at once with a closed door, queues
behind it under the same bound and `busy` and never runs beside it. **The
bound counts ordinary asks only**: a `show` the server asked is never
answered `busy`, since it completes an admission or an opening and the
server asks at most one for each. The box has its own guard beside this
one: weaver-admin holds an invocation lock for the whole of every verb but
`show` and refuses a concurrent one `InvocationInFlight`, per
`weaver-admin-Spec` section 3, so the box would refuse the overlap, and
admin-con's slot is what keeps this crate's ordering of answers against the
trace. A dropped verb
answers `unknown` and never a guess at what admin did, and a verb lost with
the link answers unknown too, since it may have run. **A verb counts as
started only once its invocation begins.** So a verb still waiting behind
the one in flight at admin-con's stop, or one taken from the queue and still
in its pre-invocation drain, was never invoked, and admin-con answers it
`not_started` while the link still stands, and its caller knows it did not
run. The invocation checks the stop as its first act, so a verb pushed but
not yet begun when the stop came is declined rather than run, and only a
verb whose run began is waited for, within its bound, and, outlasting it,
answers unknown; on a link loss nothing can answer it and the server cannot
tell it from the verb in flight, so it answers unknown. **Every position admin-con records
or acknowledges is a record boundary, the byte after a delimiter**, so the
drain before a verb ends at the end of a complete record, since the relay
heartbeats only between records, and a record still unterminated at that
moment is read after the answer and ordered behind it. That order
is right rather than a concession: an event is in the file only once its
delimiter is, so a record unterminated at the invocation was not yet
written when the verb ran and is concurrent with the snapshot rather than
before it, which is what the gate contract's own framing rule says of a
line without its delimiter, and what the seed's `traceview.rs` already
says of an unterminated tail. A byte tail recorded inside an unfinished
record would make neither draining through it nor resuming from it well
defined. Placed at the receipt
instead, a trace event read between the verb's snapshot and the
answer's arrival would stand ahead of the answer and the older snapshot
would overwrite it. The server's arrival number then carries the source
order, so a `show` answer still in flight when a load or unload lands
after the boundary cannot reach the row after the live event and overwrite
it, which two sources ordered only by server arrival would allow.

```graph
node: web-trace-file-is-replayed-from-the-acknowledged-position
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-trace-file-is-replayed-from-the-acknowledged-position
```

**The observation answers from any position, a running turn included**, as
of 2026-09-05. It is served from inside the turn between tokens, touching no
bracket and cancelling nothing, and the one bound is the single token whose
decode is in progress. So **a roster may read while an agent is answering**,
and a surface has no reason to withhold a status read during activity or to
present a stale one as current. A view built against the earlier posture
would have designed around a refusal that no longer stands.

No verb chains another. This crate offers each as a separate act and nothing
composite.

**`validate` judges only what is placed on the box**, per the operator's
ruling of 2026-10-02 on `toddwbucy/WeaverAgent#59`: declarations are the
operator's to place, `validate` takes only an agent's name and judges the
declaration installed for it, and no verb judges a supplied declaration. So
the Compose surface keeps drafts and produces a declaration file for the
operator to install, judging nothing itself, and **a `validate` answer is a
reading of the installed declaration and never of a draft**, meaningful for
a row of section 2.4 only where the operator installed that row's
declaration. What it can answer is bounded: it transitions nothing, refuses
an incoherent declaration naming the field, and reaches **the box facts
admin holds custody of**, per `weaver-admin-PRD` section 4.3 as ruled
2026-09-05 on issue #456: admin adjudicates what it provisions, asks the
owner where one can be asked before a process exists, and leaves to the
organ what only the organ can judge. **A clean `validate` is acceptance for
filing rather than approval to load.** Whether the artifact resolves,
whether the family exposes the taps the declaration elects, and whether
these weights load at this precision are answered at admission under the
agent's identity and not here. **This crate therefore carries no second
copy of the rules**, only a copy of the declaration's field shape written
against `weaver-types-Spec` section 2 **at a named corpus commit**, which is
the draft's staleness rule: when the floor moves, the pin says so, and a
draft written against the old floor is named stale before it is offered for
install. **The one presence it judges is the tunable set** (section 6.1):
every name a serving load requires at the pin, read as a dated copy of the
agent's three places and held to the screen's set by a test, with each
value's range, so the derived file is never refused for a missing or
out-of-range tunable value. Every other rule stays the organ's.

### 7.3 The analysis stream

The emission this crate ingests. **Its shape is
`weaver-analysis-web-contract`**, landed 2026-09-05 per issue #418, and this
document names the seam and restates none of it. Two of that contract's
clauses reach back into this document and are worth naming where a reader
of this section stands.

**The series is addressed by the ordinal and this crate's store by the
position**, per section 2.1, and the conversion is this crate's to make at
ingest, section 3.1's, which is unbuilt. **What it converts from crosses on
the summary stream**: the contract's summary carries the resident count at
a generation's close and its output token count, and the emitter writes
both. **Where a generation's resident count is absent, its positions cannot
be keyed**, and what crosses is stored without an address derived from a
figure that did not answer.

**A diagnostic record whose bracket did not close certified is not drawn**,
the refusal naming the outcome. A serving record has no gate and none is
owed.

### 7.4 The agent's loop, in and out

**An agent's loop goes in from the console and is read back from it**, on the operator's
words of 2026-11-29, "On the loop one, it needs to be in and out", through version 2 of
`weaver-admin-operator-contract`, section 8.9, **at WeaverAgent `c247b5bc`, the merge of
#680 on 2026-11-30**. This section was drafted against #680's head `68746e82` and checked
against the merge before any code child of the loop's carry builds on it, since no code
builds against an unmerged contract (`process/WeaverTools-Suite-Workflow.md` section 7).
The documents it cites, the operator contract, the harness contract and
`weaver-admin-Spec`, are the same at both.

**The contract's two asks.** Version 2 adds two control asks, run through two fixed
root lines beside the eight, `install-loop` and `read-loop`:

- **`install_loop`** puts the agent's wire file in. It is one line naming `length`, from
  1 to 262144, and `sha256`, the digest of the bytes, with the principal. Then exactly
  `length` raw bytes follow, within 10 seconds of the line.
- **`loop`** reads the wire file back. It is answered by a line naming `length`, `sha256`
  and `laid`, the file's modification time in UTC, then exactly `length` raw bytes. Or it
  is answered `{"loop":{"none":{}}}`, where no loop is laid.

**admin-con opens at version 3, and falls back below it.** Each control connection
opens naming version 3 (the loop's carry, child 5). A service that speaks an earlier
version alone refuses `version_unknown`, naming the versions it speaks. admin-con then
opens at the highest of them below 3 for the life of that service's start, which is the
`instance` that connection opened under: a later connection that meets another `instance`
asks 3 again, since the restarted service may speak it. A refusal naming no version
below 3 stands as the refusal. At 2 admin-con asks the ten lines and leaves the `gate`
capability out of its hello; at 1 it asks the eight verbs alone and leaves `loop` out too
(section 8), so the console reads the loop, or gate-con's enrollment, as "not here yet"
on that agent, never as a failure. **A trace or log connection opens at 1**, which every service speaks and which
version 2 leaves unchanged, so neither waits on a refusal at a service of version 1 (the
loop's carry, child 2).
At version 2 the grants answer names ten lines, the eight and then `install-loop` and
`read-loop`; at version 3 twelve, the ten and then `gate-request` and `gate-adopt`; and the
hello's ceiling carries every one the answer names.

**The bytes are carried, and checked at each end.**
- **On the link, the bytes are base64 in a frame.** The server sends admin-con an
  `install_loop` frame naming the ask's id, the principal, the digest and the bytes. The
  answer frame carries the root program's object, or admin-con's fault. A `read_loop`
  frame names the id and the principal, and its answer carries `none`, or the digest,
  `laid` and the bytes, or the refusal. Either way the bytes are at most 349,528 in
  base64, well within the link's 4 MiB line.
- **admin-con checks the digest before it writes a byte to the service.** It sends
  section 8.9's frame and then the bytes, each step bounded.
- **admin-con waits for each line of a read's answer within 11 seconds**
  (`ANSWER_WAIT`, the opening's own wait): a read changes nothing and has no run to poll,
  so a service that answers `started` and then nothing has the read answered `unknown`
  and its connection closed, and admin-con's invocation slot is freed for the next ask.
- **On a `loop` answer, admin-con reads exactly the bytes its header names, and no more.**
  It checks them against the header's digest before anything goes to the server. A short
  count, bytes past it, or a digest that differs is admin-con's `fault`.
- **The server checks the digest again** against the version it sent, or on a read
  against what admin-con carried.

**What each ask answers, and how it is shown.** `install_loop` is a verb ask by the
verb `install-loop` in everything (section 7.2). Its grant is read at the request, it is
`busy` beside any run but a `show` or a `read-loop`, it answers `started` and then `ran`
or `fault`, and a drop is followed by the `run` poll. The cases:

| Ask | Answer | Shown as |
|---|---|---|
| `install_loop` | `ran`, exit 0: `LoopInstalled`, naming `sha256` and `bytes` | installed; the digest equal to the saved version's |
| `install_loop` | `ran`, exit 1: `LoopRefused`, naming `frame`, `digest` or `encoding` | the root program's refusal, in its words |
| `install_loop` | `ran`, exit 1: `BoundaryUnverified`, naming the piece | the root program's refusal, in its words |
| `install_loop` | `ran`, exit 1: `InvocationInFlight` | the root program's refusal, in its words |
| `loop` | answered at once, never listed as standing | read back, with `laid` |
| `loop` | the root program's refusal | the root program's refusal: why a load would refuse |
| either | the service's `not_granted`, `grant_unread`, `busy`, `ask_malformed`, `not_started` | section 7.2's words for them |

**An install changes no running agent.** A load reads the wire file once, and the next
load composes with what the install laid. **A changed loop takes effect by `unload` and
then `load`**, on the operator's ruling of 2026-11-30, and two reloads are WeaverAgent
#685. The page offers the two verbs it already has (section 7.2). **What runs is
compared, never assumed**:
- the read names what is laid;
- the trace's `load` event names what the running load composed with, its composer's
  `file` and `sha256`, which every serving load names (`weaver-trace-Spec` at
  `c247b5bc`; a diagnostic run composes no loop and writes no `load`);
- the console's version names what was saved.

The page shows the three digests side by side. **A serving load with no loop laid is
refused `ConfigInvalid` naming `loop`** by the root program, which the page shows as the
root program's refusal. Every agent laid since #680 carries the product's default loop,
laid at its creation, so a fresh agent reads back the default loop.

**The wire file runs under the agent's one Python**, 3.15 from Fedora, on the operator's
ruling of 2026-11-30.

**The console installs a saved version, never free text.** The Loop page (section 6.3,
which the loop's carry brings from #227 as its child 4) saves an agent's wire file in
versions. Its Install takes one saved version, so every install names a stored `sha256`,
its author and its time. Read back shows what is laid, when it was laid, and how it
stands against the saved and the ran digests. **Each ask is audited as a verb is**
(section 2.13): a first record before the frame and an outcome after. The record carries
the version's identity, the digest and the size, and **never the wire file's text**, which
the console's saved version already holds: an install's first record is answered beside it
by a row of `loop_install` (migration `0041`), written before the frame, **checked
against the saved version itself** at its insert by migration `0045`'s trigger: the
agent's own version, with its digest and size, so the store refuses a row naming anything
else and the first record with it. A check at insert and not a key, since a key into
`agent_loop` would make its TRUNCATE fail on the key before `0042`'s trigger refuses it;
a version is never changed or removed, so one found at the insert stands. A read is
audited as `show` is.

**On the page** (section 6.3). **Install** (`POST /agents/{agent}/loop/install`, the
form's `loop`, one `lp-` identity once; anything else 400) takes the identity parsed (400),
the session, the admission (shed: 503, no record), then the grant: no grant answered as an
unknown agent (404), one refusal record naming the agent with the action `loop install`.
Then the version is resolved among the agent's own (none, another agent's among them:
404, no record), and the install is asked through the console, which enrolls gate-con
after it (section 8.2). The held ask checks `install-loop` in the person's grants, the
ceiling and `loop`, each refusal one record. **Read back** (`POST
/agents/{agent}/loop/read`) takes the same steps to the grant, action `loop read`, and asks
`read-loop`. Each ask runs in a task the request cannot cut; the page answers at the
refusal's status, or that the ask runs on past the silence bound (202). An install's page
names the digest laid, "the saved version `<n>`'s digest", or admin's refusal in its words
(its `kind`, then each member as it came), and what came of gate-con. **An install sent and
not confirmed**, its connection ended before the answer, admin-con answering `unknown`
at its bound or `fault` (the verb ended with no answer to read), or the server answering
`not_landed`, is said "not confirmed" (502), never "not installed": admin may have laid
the file, so the page points to Read back, and gate-con is not asked. A read's page names
what is laid and when, or that none is laid ("A serving load is refused ConfigInvalid
naming loop until one is installed."), or admin's refusal in its words, **what is laid
then said unknown**, since a refusal establishes nothing of it; and sets three
digests side by side: what is laid, naming the saved version it is where one has its
digest; the saved head; and what ran at the last load (section 2.12), each of the last two
marked "the same as laid" or "differs from laid". The laid text is drawn read only. **A loop's ask goes only to an admin-con whose
hello stated `loop`**, whose ceiling carries the line and where the person's grant does;
otherwise it is refused as outside the ceiling with its record, and never framed. The
console's plain lifecycle forms never offer either line, and admin-con answers a `verb`
frame naming one `not_started`. **The server checks each answer at its door**: an
install's `loop_installed` must name the digest and size sent, and a read's laid loop
bytes that are their digest, or the frame is refused as malformed, the ask's first left
with no outcome.

**A draft of Claude Code's becomes a loop only as a saved version** (section 2.16). The
server reads the draft's wire file through `weaver-claude`'s `read` ask and judges it as
the Loop page judges a save (section 6.3): at most 262,144 bytes after each CRLF is
stored as LF, not empty, UTF-8, no NUL and no carriage return left after the fold, each
refusal the save's own sentence and nothing saved. It saves the draft as the agent's
next version, its digest computed by the console from the bytes read. **On the page**
(`src/surfaces/loop_draft.rs`; the loop's carry, child 6): the From a draft pane is drawn
only where the `claude_code` switch is on, and its route, `POST
/agents/{agent}/loop/draft`, is mounted with Claude Code's asks and nowhere else, so off
it answers 404 and dials nothing. Its form names one path of the drafts folder and the
version the person read. It takes the save's order, then the ask's, then the save's
again: the form parsed with no record (400); the session; the grant as a save reads it,
none answering as an unknown agent (404) and one without `operator` 403, each one
refusal record with the action `loop save from a draft`, before the agent is resolved
and before any read; the `read` ask through section 2.16's core, its admin gate, first
record, row (naming the path) and outcome; the bytes judged; then the save, landing
only where the version read is still the head (stale 409), its first record's action
the save's, `loop save sha256 <digest> bytes <n>`, followed by `from the draft read by
<ca- identity>`, so the record names the ask whose row names the draft, and never the
text. The pane is offered to a person holding `operator` on the agent and the admin
grant, the two the save and the `read` take, and otherwise says which is missing. The
read and the save are two acts and two records: the read is `ok` where the service
answered with the file, whatever the save then makes of it, and a service's refusal of
the read is drawn in its words. **Open: whether a draft needs a passed test before it
is saved as a loop.** The Planner's reading of 2026-11-30, not a ruling, is that the
last test's result is shown beside the button and gates nothing. The pane shows none:
a page's load makes no ask (section 2.16), and the result of a test is read only by
asking one. **An object is ruled**: on the operator's ruling of 2026-12-02 its test
passes before it is assembled (section 6.3).

**Not carried, as version 2 opens none:** a reload verb, a removal of a loop, a list of the
loop folder, and any history of loops beyond the console's saved versions.

```graph
node: web-the-loop-goes-in-and-out-at-version-2
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-loop-goes-in-and-out-at-version-2
```

```graph
node: web-the-console-installs-a-saved-version-and-reads-it-back
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-the-console-installs-a-saved-version-and-reads-it-back
```

```graph
node: web-a-draft-is-saved-as-a-loop-only-as-a-saved-version
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-draft-is-saved-as-a-loop-only-as-a-saved-version
```

## 8. Placement and the link

**Three processes: the server, and two connectors beside each agent.** The
server holds the presentation stack, the store and the listener. gate-con and
admin-con hold the box-bound reaches of sections 7.1 and 7.2 and stand on the
box the agent runs on, by the construction section 7.1 names. The server
never reaches an agent, so the one party that does is a client of this
crate's own, and **both connectors are clients of the server**: they connect
and the server listens, per the operator's ruling of 2026-10-01. Nothing of
the interior crosses by either plane. The seed's one dialed link between two
colocated processes, which this section described until 2026-10-01, is
superseded. **This is the bulk of the backend**, on the operator's word of
the same date: everything after it is presentation of what comes out of the
two connectors.

**Each connector runs as a dedicated service user**, one per agent and plane
and never the operator's own uid, per the operator's rulings of 2026-10-02
and 2026-10-03, and holds only what its plane needs. **admin-con's user is the one the
weaver-admin service admits on its local socket for the agent, and holds
nothing of the agent's own**: the user and the grant the service reads for
it are WeaverAgent's, per `weaver-admin-operator-contract` section 8. **gate-con's user holds what the box admits it
by for the gate, and nothing else**, as `toddwbucy/WeaverAgent#70` rules: an
entry in the declaration's allow list alone does not reach the gate's
socket. This document names no group, socket path, mode or uid for either.
**No privileged invocation stands in this crate**, per section 7.2: no
privilege-escalating program, no root wrapper and no setuid binary stands
anywhere in it, per section 9's row.

**Each connector reads its config and its key from two files, under one
trust rule** (child 6 of `act/the-connectors-side-of-the-socket`, the brief
of 2026-11-27): the config names `key_file`, an absolute path, a box fact
the install writes, and the key file holds the key's PKCS #8 PEM alone, one
ECDSA P-256 block. The connector opens the key only once the config has
passed, and checks the config's certificate over the key at every load, as
`adopt`'s `key_mismatch` does. Each file is opened by descriptor under its
folder's descriptor, without following a symbolic link and without blocking,
and both descriptors are judged, the file's first, before a byte is read:

| | Config | Key file | The folder holding each |
| --- | --- | --- | --- |
| Owner | root | root | root |
| Group | the connector's own effective group | the same | the connector's own group, or root's |
| Mode | no bit outside 0640 | no bit outside 0640 | no write for group or others, nothing for others |
| Access list | named entries grant read alone | none beyond the three base entries | not read |
| Kind | a regular file | a regular file | a directory |
| Bound | 1 MiB | 64 KiB | none |

**Each refusal names what it found**: the file's or the folder's owner,
group or mode, and for a file whose group is not the connector's, the
effective group the connector runs with and the group to run it with.

**The access list is read as well as the mode**, from the file's descriptor,
since on a file that carries one the mode's group bits show the mask and not
the owning group's rights. A key carrying any entry beyond its owner, owning
group and others is refused, since an entry is exactly how the service's
account would read it; a config is refused where a named entry, the owning
group's entry or the mask grants write or execute, the service's account
reading it through an entry of its own where the agent's folder of settings
lays one. A filesystem that keeps no access lists has none to carry; any
other failure to read the list refuses the file. A config carrying its key
inline, `key`, is an old one and refused with one sentence naming the member,
so a connector never starts keyless. The test build takes its own uid as the
owner, since a test makes no file of root's, and a test of root's rule names
owner 0 itself. Laying the files is the install's, and carries no box path
into the repository; the shape of each is the brief's list for the other
repository.

```graph
node: web-a-connectors-key-is-a-file-of-its-own
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-a-connectors-key-is-a-file-of-its-own
```

**Nothing in the read or write path is box-bound to the agents.** The reader
is a store client, the runner is a queue consumer, and the front end with
its store runs on one machine while the agents run on others. That crossing
is a declared boundary under the charter's section 5 rule and appears in the
trial record like any other.

**The link is mutual TLS with the server as its own certificate authority**, on every
connection that speaks on a plane. Registration mints one client certificate per
connector, two per agent, each bound to the agent's row of section 2.12 and to its
plane, so a gate-con credential cannot speak as admin-con. The client's config carries
its own key and the authority's certificate, in its member `server_certificate`. The
server stores the fingerprint of each client certificate and never the key, per section
2.12. On a plane connection the client holds the server's identity and the server holds
the client's, which is the operator's two-way confirmation, and the traffic is encrypted
by the same handshake, so **nothing crosses the link in the clear** and no plaintext
accept path exists. The ruled exception is an appliance's enrollment exchange (section
8.2), the one connection the link admits before its party is known, TLS from its first
byte. That it presents no client certificate is this document's election, not the
ruling's words. The listener tells it from a plane connection by the protocol its
ClientHello offers, before the handshake (section 8.2). Where a certificate and key are
configured, the browser's listener serves TLS only, per section 2.13. The link's
encryption is its own and holds without configuration.

**The link has two doors, one per plane**, on the operator's words of 2026-11-25:
"GateCon is going to handle all outward facing communication from the agent. So even to
Weaver Web, when we talk directly to the agent, it should be through GateCon", and "When
we're managing the agent and messing with its internals, that should happen through
AdminCom." So a person's turns stay on gate-con and the gate plane, and the lifecycle
verbs, the trace and the setup's asks on admin-con and the admin plane, as built.

- **The management door is `link_listen`**: admin-con's connections and an appliance's
  enrollment (section 8.2). Its address in a client config is `link_address`, else
  `link_listen`.
- **The data door is `gate_listen`**: gate-con's connections. It is optional. Its
  address in a client config is `gate_address`, else `gate_listen`, and `register` and
  `rotate` write it into gate-con's config. `gate_address` without `gate_listen` is
  refused at load. Its port is 8082 by convention, beside the management door's 8081, on
  the Planner's word of 2026-11-25, and the code holds no default for it; the operator's
  network admits that port on the data card's network.
- **Where `gate_listen` is absent or equal to `link_listen`, one door serves both
  planes, and says so**: the server's line at start names "one door for both planes",
  and so do the register page and the agent page. This is the operator's line "one card
  only on purpose, and it shows", carried to Weaver Web's own door.
- **One listener, one store lock, one register and one epoch serve both doors**, with
  one accept loop per door. Each accepted connection carries its door. **After the
  handshake and the register's lookup, before the first frame is read, a live credential
  whose plane is not its door's is refused `wrong_door`**, logged at error as the
  connector's defect, and the connector retries at its backoff's cap and reloads its
  config, as it does on `not_live`. A shared door admits both planes.
- **The data door never serves the pairing protocol.** A ClientHello there that offers
  `weaver-pair/1` meets the mutual-TLS configuration as every other does, and with no
  client certificate its handshake fails. The browser's listener (`listen`) is neither.
- **Each connector may name its card, by `local_address`**, an IP literal, optional in
  both connectors' configs, and `--local-address` on `admin-con pair`. The connector
  binds it, port zero, before it dials, so its connection leaves by that card's address
  whatever the machine's routes. Where it is absent the connector dials by the routes, as
  built. **It is a box fact appended after each adopt, by whoever appends it**: `adopt`
  writes the config back to its key and writes its tail again from the answer (section
  8.2), so a member appended after one adopt is gone after the next, as `admin_socket`
  is. The appliance's setup script appends admin-con's from the management card after
  every adopt, and gate-con's from the data card at the loop's install.

**The server's authority is durable state and is never minted at start.**
Its key and certificate are created once by an explicit register verb, the
first of them, run before any agent is registered; they are stored at a
path the server's config names and never in a repository, loaded before
the listener starts, and **the server refuses to start rather than mint a
new one when they are absent**. An authority minted at start would strand
every installed connector after the first restart, since each client
config pins the authority's certificate and each credential is signed by that
authority. Rotation of the authority is its own register verb and, because
every client config pins the old certificate, it is by definition a
re-registration of every agent, said plainly rather than hidden.

```graph
node: web-servers-authority-is-loaded-and-never-minted-at-start
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-servers-authority-is-loaded-and-never-minted-at-start
```

```graph
node: web-nothing-crosses-the-link-in-the-clear
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-nothing-crosses-the-link-in-the-clear
```

```graph
node: web-client-credential-stored-as-fingerprint-never-key
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-client-credential-stored-as-fingerprint-never-key
```

**Keys are made on the server at registration and handed to the client
through its config file at setup**, per the operator's ruling of 2026-10-01.
Registration is a register verb run on the server: it writes the row of
section 2.12, mints both credentials, and writes a client config to a path
the operator names. An install script carries that config to the agent's
box, and nothing of it enters any repository. **A rename is a new
registration**, the name being immutable per section 2.12, and the old row's
credentials are revoked by it, as they are by any re-registration of a live
box and name, so one agent never holds live credentials on two rows. **A
credential is bound to one instance of this server**: it names the server
whose authority signed it and no other, so moving an agent to another
instance is a re-registration there rather than a copy. **For an appliance,
an appliance's enrollment replaces this** (section 8.2): its connectors make their
keys inside it and the server signs the public halves, so no key leaves the server for
it, and the exchange answers a config's other members (section 8.2).

**The hello is refused before its roster is read when the credential is not
live in the register.** A plane connection presents its certificate at the
handshake; the server looks the fingerprint up in section 2.12 and refuses
one that is absent or revoked at that layer, before any byte of the
connector's roster, its agent name and plane, is read. The order is the
point: a roster read first is a claim the server has to hold while deciding
whether to believe it, and the gate's own contract refuses a failed peer
before any content is read for the same reason. **The lookup has a setup ask's
deadline, whatever the connection's purpose** (section 8.3): the silence bound or 20
seconds from the connection's accept, whichever is shorter, and a register that fails
or is not read by then is refused `store_unavailable`. The purpose is known only at
the first frame, which the order above reads after the lookup, so the bound cannot
wait for it. The handshake has already checked the certificate's chain, the refusal
names nothing of the register, and a connector retries it on its normal backoff, as it
does a connection that ends.

**Identity is the certificate's binding, and the hello carries no identity
claim the server acts on.** Registration bound the certificate to one row
and one plane, so the server knows which agent and which plane is connecting
before the roster arrives, and the roster's name and plane are a check and
not a source: a hello naming an agent or a plane other than its credential's
is refused as a mismatch and logged against the row. The seed's link took a
names-only hello and let the first one win, which is the failure this
sentence keeps out: a credential in two hands could otherwise name any
agent, and the register would hold a fact the certificate never vouched for.

```graph
node: web-link-identity-is-the-certificates-binding-never-the-roster
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-link-identity-is-the-certificates-binding-never-the-roster
```

```graph
node: web-link-refuses-a-credential-not-live-before-the-roster
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-link-refuses-a-credential-not-live-before-the-roster
```

**Every verb asked of a registered agent passes three gates**, per the
operator's rulings of 2026-10-02 and 2026-10-03, and each is held by a
different party; the
register verbs, which act on the server and reach no box, take section
2.13's own path. **First, this crate's identity and
access**: a person authenticated to the server, holding a grant on the agent
whose role permits the verb, or the server itself asking an observation verb
for its own purposes, per section 2.13, checked on the server before any ask
leaves it. **Second, the ceiling**: the verbs the weaver-admin service's
`grants` answer names for admin-con, which admin-con declares in its hello
and the server never exceeds. **Third, the service's own read of the grant
at the verb**: a verb not granted never runs, the service answering
`not_granted`, per `weaver-admin-operator-contract` section 8.4. **A turn on the data plane
passes the first gate and then the gate's own admission**: the person's
grants on the agent must permit `turn`, and on the box gate-con's user is
admitted as `toddwbucy/WeaverAgent#70` rules, which is the box's gate for
the data plane. No
verb ceiling applies to a turn, since gate-con declares none. Each gate bounds what the one before it can
reach, so a fault in one is caught by the next rather than becoming the
box's. The link between them is already cryptographic per agent and per
plane by the rules above: the server knows which agent and plane each
connection is, and each connector knows it is talking to its own server.

**The ceiling is declared in admin-con's hello.** admin-con's hello names
exactly the verbs the weaver-admin service's `grants` answer names for it,
among the verbs it knows, the eight, or the ten where its service opened at
version 2, per sections 7.2 and 7.4. admin-con keeps no list
beyond the verbs it knows, so the service's grant is the single source, and
**the server has no `grants` ask of admin-con and none will be added**, per
`toddwbucy/WeaverWeb#14`. **An agent whose grant names nothing declares an
empty ceiling**: the server asks nothing, and admission completes at
`caught_up` per section 7.2. The empty ceiling is the honest declaration and
not a placeholder: it is what the grant names today. **The server holds it with that live
connection, fixed for the connection's life, and checks every ask against
the ceiling of the connection the frame will be enqueued on**, so a
reconnecting admin-con that narrows its ceiling cannot race an ask. It also
stores a copy on the row as an observation with its date, per section 2.12,
which is what surfaces read and never the authorization input. It **treats
the ceiling as an upper bound and never a grant**, and never asks a verb outside it: a person's grant
cannot widen the ceiling, and the ceiling grants no person anything. **An
ask outside it reaching admin-con is the server's own defect, and admin-con
answers it**: a typed error on its verb answer naming the ceiling, the ask
logged against the row, nothing run, and the connection kept. It is not a
refusal frame, which is the server's typed close of a connection and travels
from the server only, and closing would put a compromised server's connector
into a reconnect loop and gain nothing, the ask having been refused already.
**The reason is the server's position**: the
connectors trust their server by design, so a compromised server reaches
whatever a connector can do, and the ceiling, which the box sets and the
server only reads, bounds that to the verbs the box chose. The declaration
is the box's statement about itself and not its authorization, which stays
the service's read of the grant at the verb: a ceiling that over-declares is
still refused at the third gate, `not_granted`.

**A connector states its capabilities in its hello**, as `capabilities`,
a list of names, on the admin plane alone so far. **A capability name says
that the connector can take something from the server that a connector
built before the name existed cannot, and the server offers that thing only
to a connector that states the name.** An absent list is read as none, and
a name the server does not know is ignored, as is a member of the hello it
does not know, so a console and a connector of different builds each meet
the other where both stand. The first name is `close_show`: the connector's
opening hold ends at the landing of any `show` it served under it, so the
server may ask `show` at a close of the trace door and again while it
answers `in_transition` (section 7.2). The second is `loop`: the connector
takes the `install_loop` and `read_loop` frames of section 7.4, and states
it only where its service opened at version 2 or later, so a connector whose
service speaks version 1 is never sent either. The third is `gate`: the
connector takes the `gate_request` and `gate_adopt` frames of section 7.4's
gate-con enrollment, and states it only where its service opened at version
3. The fourth is `transfer`: the connector copies a transfer's files into its
models place, and states it only where that place stands, the hello's
`no_transfer` saying why where it does not (section 8.3). The server holds
the answers with the live connection, fixed for its life, as it holds the
ceiling.

**The server reports a `show` it asked landed, in a `landed` frame naming
the ask's id**, at an admission and at every opening, sent only once the
store took that `show`'s observation, and **delivered or the connection
closes**: it is enqueued as an ask is, held to the silence bound, and a
write path still full at the bound closes the connection, so admin-con's
hold ends with it and the reconnect admits again rather than holding every
ordinary verb on a connection the server keeps. A landing that fails or stalls, or an
answer that carries no state, gets no `landed`, and the connection closes
`store_unavailable` or `admission_incomplete` instead. It is the one signal
that ends admin-con's hold on ordinary asks, per section 7.2, since a
connector's own send of the answer only queues it and says nothing of
whether the server took it. admin-con ignores a `landed` for any other id.

**A connector's entries ride the link as their own frames** (section 2.14):
`entry`, from either connector, carrying its run, drawn at the connector's
start, a sequence from one, its source and the entry's object, and
`entry_ack` from the server, naming the run and the sequence it took
through. An entry is resent until acknowledged and taken once; its pump is
the connection's own task, so no read of the trace, no answer and no turn
waits on it, and an acknowledgement never blocks the server's read loop.

```graph
node: web-server-never-asks-a-verb-outside-the-ceiling
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-server-never-asks-a-verb-outside-the-ceiling
```

**Each verb ask names its principal, as a claim**: the requesting person, or
the server for its own asks, per section 2.13. **The frame keeps the member,
and admin-con passes it to the weaver-admin service for the service's record
and nothing of it to admin**: it serves admin-con's own log, the row and the
service's record, per section 7.2. `toddwbucy/WeaverAgent#51`, which would have carried it to
admin, is closed as superseded. **It is never an authorization input
anywhere on the box**, and section 2.13's audit is the one record of who
asked.

**One connection at a time per connector, ever.** A second connection on a
credential already connected is refused rather than replacing the first, per
the operator's ruling of 2026-10-01. Replacement would let a credential in
two hands displace the live connector silently, with the row reading
connected throughout; refusal makes the second hand visible as a refusal the
server logs against the row. A reconnection on the admin plane carries the
replay of section 7.2: within one server process the hello's answer names
the acknowledged position and admin-con resumes from it, so a link drop is
a delay in the server's window and never a hole in it, and across a server
restart the window begins at a marked discontinuity.

```graph
node: web-one-live-connection-per-credential
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-one-live-connection-per-credential
```

**A heartbeat on the link lets the server close a silent connection after a
bounded interval**, so a dropped connector can reconnect under the rule above
rather than being refused against its own dead connection. **The silence
bound is the one tunable, a member of the server's config and set nowhere
else**: the server tells each connector its send cadence in the answer to
its hello, and the cadence is the bound divided by four, so an operator who
changes the bound changes both and a client can never be configured to send
slower than the server tolerates. **The answer names the bound itself too**,
`silence_secs` beside `cadence_secs`, which a connector checks the cadence
against; an answer naming a cadence and no bound, or a bound under four
cadences, is a protocol fault. No connector times an opening's hold by it,
since that hold runs on no clock of the connector's. The server refuses a bound under four
seconds or over four days, so the cadence lies between one second and the
one day a connector accepts, both ends holding the ceiling as one constant. **This document elects the bound at sixty
seconds, its own election of 2026-10-01 and not the operator's ruling**,
which puts the cadence at fifteen. The reason: a turn through the gate takes
seconds to minutes and never rides the heartbeat's path, so the bound answers
only how long a dropped connector shows as present on every surface. A minute
is short enough that a surface is not wrong for long and long enough that a
link's brief loss does not churn the row. The operator confirms or resets it
in review.

**A connector reconnects on its own and never exits on a refusal**, the
client side of the rules above, elected by the act that built gate-con on
2026-10-01 and not a ruling. After any end of its connection, a loss or a
refusal, a connector closes every exchange that connection carried, since
none of them can answer on it anymore, and dials again after a backoff
that starts at one second and doubles per failure, with jitter, capped at
sixty seconds; a connection that stayed admitted for one cadence resets
the count, so a server restart is met at once and a server that drops
every connection at admission is backed off. **`not_live` and
`roster_mismatch` mean the credential is revoked or wrong, and a server
certificate the pinned authority did not sign means the server's authority
was rotated; all three are retried only at the cap and never faster**, each
logged with what the operator must do, which is to re-install the agent's
config and key from a registration or a rotation. **The connector re-reads its
config and its key file before each retry at the cap**, under the same trust rule as at
start, so a config and key re-installed at their paths are dialed with at the next
attempt and no restart is needed; without the re-read the guidance could
never take effect. **Only the link's members change at a re-install**: a
re-read config naming another agent or plane than the one the connector
runs for is refused and logged, and the credential in hand kept, since the
rest of the connector (gate-con's socket, admin-con's relay socket and
invoker) stays bound to the agent it started for, and dialing as another
would file one agent's traffic under another's row. **A client config
names its row by identity**: `register` and `rotate` write the row's
identity beside the agent's name, rotation keeps it since it keeps the row,
and the re-install check compares that identity and never the name, which
another box may share. Every other refusal retries on the normal backoff,
`malformed` and `wrong_plane` logged as the connector's own defect. **It
does not exit**, because a supervisor would restart it into the same loop;
it ends only on its own shutdown, which lets exchanges in flight finish
within a short grace before closing the link; asks still waiting are
answered `not_started` before the grace begins, and a turn still in flight
at the grace's end is answered to its caller as unknown, per section 7.1;
admin-con's stop is the orderly stop below. **gate-con's turns in flight
are bounded, and so are the asks waiting behind them**; an ask arriving to
a full queue is answered at once with the fault `busy`, gate-con's own
back-pressure and not one of the gate's kinds of section 7.1, so a surface
renders it as the connector's load and never as the agent's word. **A dead server is noticed within a bound and
not only by its close**: every write the connector makes, its heartbeats
included, is held to the cadence, and TCP keepalive with a user timeout of
two cadences ends a connection whose peer stopped acknowledging. A
connection that is merely quiet is not dead: the server sends nothing
unasked on the gate plane, and its kernel still answers.

**The agent's lifetime is its own scope's, and admin-con's end ends neither
the agent nor a load's start step**, on the operator's ruling of 2026-11-07
on `toddwbucy/WeaverAgent#166`, per `weaver-admin-operator-contract`
sections 2 and 3. That ruling replaced the binding of 2026-10-03 on
`toddwbucy/WeaverWeb#15`, under which stopping an agent's admin-con stopped
that agent: admin's start step now makes a scope of root's for the load,
delegated, and the agent lives there until `unload`, `force-unload`, root
stopping that scope, or its own processes ending, whoever invoked the load.
Each agent still has its own admin-con. **admin-con's service no longer
contains the agent**: the limits of its control group do not reach the
agent, and what does reach it is admin-con's execution context, which no
move between control groups changes (the contract's section 2), so section
8.1 names what admin-con's unit leaves unrestricted. An upgrade of
admin-con is a stop, the upgrade and a start, with the agent running
throughout. **admin-con is a conduit, and its stop asks nothing of the
agent**, on the operator's ruling of 2026-10-14 (section 2.14, ruling 3),
which retired the orderly stop's `unload` and its retry until rest of
2026-10-08: admin-con answers its waiting asks `not_started`, waits for the
verb in flight, until its run ends at the service, within the stop's
grace, and exits, invoking nothing. It parses no
refusal class of admin's. A verb whose run outlasts the grace runs on at
the service, which admin-con never stops. **The stop's grace is a member of admin-con's config**,
`stop_grace_secs`, 1080 unless set: the box's load bound, the unload bound
and a margin, timed from the stop's signal, so a stop that meets a `load`
in flight waits for it, and the unit's stop timeout stands above the grace
(section 8.1). The server sees admin-con's end as lost contact, raised to
the operator, the agent still running. An operator who wants the agent at
rest before a stop unloads it first, through section 2.14's path.
**The containment is a property of how the box is provisioned, and
admin-con enforces none of it**, on the operator's ruling of 2026-10-05.
admin-con is a connector that abstracts the agent's primitives and polices
nothing on the box: it does exactly three things, runs a granted line when
asked, reads the relay, and passes the lines of `admin.log` and its own
failures upstream as entries, and acts on its agent on its own initiative
never. There is no adversary between admin-con and weaver-admin, both being
the operator's; the one adversary is a hijacked management plane, which the
containment answers by provisioning: the agent's scope and every containment
above it are root's, so no account but root, admin-con's included, can move
a process of the agent out of it (`toddwbucy/WeaverAgent#166`'s guard, the
operator's ruling of 2026-10-15), and admin's start step refuses
`BoundaryUnverified` where the host does not let it make that scope (the
contract's section 2, `weaver-admin-Spec` section 6.1). A check at runtime
in admin-con would guard only against a misprovisioned box, which is the
install's question, so **the install checks once, after the first load**,
that every constituent `show` names sits in the agent's own scope and none
in admin-con's service, as the contract's section 2 asks of the invoker
(section 8.1). `show`'s pids reach the row as a fact for the operator and
for that check, per section 2.12, and drive no behaviour of admin-con's;
`show` carries them on WeaverAgent's side, per `weaver-types`
`LifecycleAnswer::State`. **Without a service manager that makes such a
scope, there is no containment and no load**: admin's start step refuses
rather than start an agent nothing contains. The gap is the box's, and is
stated rather than imitated.

**A lost link never unloads an agent**, on the operator's confirmation of
2026-10-03 on `toddwbucy/WeaverWeb#15`: a network disruption must never
cause an agent failure, so the management plane is admin-con's process and
not its connection, and a server restart takes no agent down. The trace is
the record of what the agent did meanwhile, and the server catches up from
the acknowledged position when the link returns, per section 7.2. **Recovery
decisions are the operator's**, made through this crate's surfaces and
never chosen on their own, per section 2.14's ruling 1, and reach admin-con
as ordinary verbs, `show` and then `unload` and `load`.

**At listener start the server sets every plane recorded as connected to
disconnected, with the start's date, before it accepts a connection.** A
plane already disconnected keeps its date, so a surface still shows how long
a connector has been gone. The listener's epoch of section 2.12 is
incremented in the same act, so every observation this process lands orders
above every one the last process left. **The reset is not an observation and is not
subject to section 2.12's ordering rule**: it is the listener's own act on
its own state and is unconditional for every plane recorded as connected,
so a wall clock that moved backward across the restart, leaving the reset's
date no newer than the stored connected date, cannot leave a row connected
with no socket behind it.
The link state of section 2.12 is persisted in the row and presence is
derived from it, so without the reset a server that died and restarted
would find both planes recorded connected with no socket behind either,
and the heartbeat cannot clear a connection that does not exist to go
silent. With it, **presence is only ever asserted by a connection this
server process admitted**, and a connector that was up through the restart
reconnects under the heartbeat's rule and is recorded again by the process
that is actually holding it. **One listener per store, held at the store**:
before the epoch and the reset the listener takes a session-level advisory
lock on a constant key of this crate's, holds it for its life, and refuses
to start when it is held, naming the other listener. The one-connection
rule lives in a process's live set, so two listeners on one store would each
admit the same credential, and the second's reset would mark the first's
connections disconnected; the lock is what makes the rule a store's and not
a process's.

```graph
node: web-link-state-is-reset-when-the-listener-starts
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-link-state-is-reset-when-the-listener-starts
```

**An agent is present only when both its connectors are connected from
credentials on its row.** An agent must have both connectors on the same
server and they must match, per the operator's ruling of 2026-10-01:
positive identification of an agent to a server is both keys. Each
connection is bound to one row by its certificate, so the server never has
two planes of one agent to correlate across rows: a gate credential of one
row and an admin credential of another are, to the server, two rows each
missing a plane, and nothing authenticated says they were deployed
together. So there is no cross-row mark to set. The row says which plane is
missing, with the date, and every surface renders that rather than
presence. One plane alone is not presence: an agent with a live gate-con
and no admin-con has a tuple and a load state nobody has confirmed since
the link last dropped. The address each connection came from stands in
section 2.12 as an observation a surface may show, and never as a mark.

**A row whose gate plane is not enrolled reads "admin alone", and never
present**, on the Planner's ruling of 2026-11-25 on the plan: an appliance
paired and not yet given its loop holds the admin plane's credential alone
(section 8.2), and presence keeps its meaning, both planes connected, so an
appliance with no agent laid never reads as an agent that is present. The
word carries its status as every label does (section 6.2): `ok` while
admin-con is connected, and "admin alone, admin-con down" as a fault while
it is not. No surface counts a plane that is not enrolled as missing, so
no "turns unavailable" banner (section 2.14) and no gate-con fault is shown
for it, and the turn form is drawn held, saying that gate-con is created at
the loop's install.

```graph
node: web-agent-present-only-when-both-planes-match-one-row
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-agent-present-only-when-both-planes-match-one-row
```

**The tuple and the load state arrive through admin-con only**, by `show`
and by the trace's events, per section 7.2. gate-con is forbidden by its
contract from learning any of it, so a server that accepted either from the
data plane would be writing a fact from a party that cannot know it, and
section 2.12's row would carry a value with no source. The row's tuple and
load state are the agent's side's: a `show` answer is admin's word and a
trace event is the agent's own record, each with its own date, and neither
is ever the data plane's. The node below keeps its identifier, since its
claim, that the tuple comes by admin-con and never by gate-con, has not
moved.

```graph
node: web-tuple-is-admins-word-and-never-gate-cons
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-tuple-is-admins-word-and-never-gate-cons
```

**Revocation is per credential and server-side, and rotation mints a fresh
pair.** Both are register verbs, run as the host's commands or through the
admin's register page per section 2.13, and retire runs through the page
alone; each is an authored edit under section 3.2, ordered on the
row's version, so a concurrent revoke, rotate or re-registration refuses on
a stale version rather than overwriting a fingerprint or a state. Revoking
sets one credential's state in section 2.12 and the next hello on it is
refused before its roster is read, and rotating mints two new credentials
for the row, revokes the old two, and writes a new client config for the
install script to carry. Per the founding handoff's rule that credentials are
revocable one at a time, and the operator's ruling that both connectors must
match, which is why rotation is a pair and not one.

**Revoking a credential closes its live connection at once, and this is
this document's election of 2026-10-01 and not a ruling.** The reason: a
revocation is the operator saying a credential is no longer trusted, and a
connection that stays up until the heartbeat's sixty seconds expire, or
until the connector chooses to reconnect, is sixty seconds or longer of a
party the operator distrusts still relaying. So the server closes the link
in the revoking act, the row's link state for that plane reads disconnected
with the act's date, and the agent is no longer present under the rule
above. Rotation therefore drops both planes until the install script carries
the new config, and the row reads disconnected on both planes in between.
The operator confirms or resets this in review. **Admission and revocation
are serialized per credential**: a connection is installed as the
credential's live connection under the same exclusion the revoking act
takes, so the revoking act either finds the connection installed and
closes it, or runs first and the admission rechecks liveness after
installing and closes itself. Without that, a revocation racing a
connection that had passed the live-fingerprint lookup but was not yet
installed would find nothing to close, and the admission would complete on
a revoked credential and relay until the next hello. No interleaving leaves
a revoked credential relaying. **The exclusion is the store's own row lock,
and the revoking act's close rides the store's notification**, as built on
2026-10-01: the host's register verbs run as the operator's process, the
page's in the server's own, and the listener as the server's, and the one
exclusion every path shares without a second channel is the agent's row
they all write, so every admission, teardown and revocation takes the
agent's row for update and mutates the listener's live set while it holds
it, and every revocation raises the notification the listener hears and
closes on. A second channel between the
two processes would be a second thing to configure and secure for one
message the store already carries.

**A hello's admission is bounded from its connection's accept** (#151). A
connector gives its hello up 10 seconds from its dial (`HELLO_SECS`), its
handshake, its hello and the answer inside that bound, and keeps 3 of them
for its dial and its read of the answer, so the admission commits within 7
seconds of the accept (`HELLO_ANSWER_SECS`, `HELLO_ANSWER_MARGIN_SECS`). The 7
seconds are the server's, counted from the accept, and the 3 are an allowance
for the dial before the accept and the answer's delivery after it, not a
promise of either: a connection the server accepts more than 3 seconds after
its dial meets the connector's own bound first, and the connector closes and
dials again while the admission ends at its own deadline, as below. The
accept's instant is taken where the listener accepts the connection, not
where the connection's task starts, so a busy server's late start spends the
bound and does not extend it. The admission is a committing write, never
polled past its deadline, as section 7.2's bounded writes are. Past the
deadline, and where the admission's write fails, the hello is refused
`store_unavailable`, which the connector retries on its backoff. The entry
the admission's install put in comes out at once and is logged, without the
row's lock, since the store did not answer, as a setup ask's claim comes out
past its deadline (section 8.3). A commit sent before the deadline that
lands after it, or a commit whose answer was lost, leaves the row connected
under an incarnation with no socket, which the reconciliation writes
disconnected. The register's lookup before the hello is a read and installs
nothing. It has a setup ask's deadline whatever the purpose (above), so a
lookup that stalls past an ordinary connector's 10 seconds meets that
connector's own bound, which closes and dials again, and leaves no entry. So
a stalled store holds no admission past its connector's bound, and the
connector's next hello meets no entry of the first.

**A link-state write is bound to the connection it describes, under the
same exclusion.** Every connection the listener admits carries an
incarnation of the listener's own, a link-state write names the incarnation
it describes, and a disconnect lands only while that incarnation is still
the credential's live connection; admission, the connected write, teardown
and the disconnected write all run under the per-credential exclusion the
paragraph above takes. Without the binding, a dropped connection removed
from the live set and replaced before its socket's teardown finished would
have the replacement record connected and the old teardown then land
disconnected with a higher arrival number, so the row would read the plane
missing while it was relaying.

### 8.1 The install

**This repository carries the install's units and a tool that stages them,
and nothing that applies them.** Until 2026-11-11 the server and both
connectors had only run as units typed by hand at a shell, so their
properties were written down nowhere here and nothing survived a restart of
the machine; the act of that date (`docs/project/brief-2026-11-11-the-install.md`)
writes them down. Three rules from the hard boundaries shape it. **No
location, account, group or socket is written into the repository**: each is
a named parameter with no default, read from a file the operator keeps
outside it. **No privileged program stands in it**: the staging tool runs as
the operator's own user, refuses to run as root, and writes a directory the
operator applies; no privileged invocation stands in the repository, per
section 7.2 and section 9's row. **No account, group or sudo
rule is created**: those are WeaverAgent's (`create-agent.sh`), so the
install requires them and refuses by name where one is missing at apply.
Whether the repository's own locations may become overridable defaults, and
whether a script the operator runs as root to apply the staged files stands
outside the one-privileged-invocation rule, are the operator's, named in
section 10.

**Four units, three of them templates.** `weaver-web.service` runs the
server. `weaver-web-gate-con@.service` and `weaver-web-admin-con@.service`
run the connectors, the instance being the agent's name, so one file per
plane serves every agent on a box and each agent's connectors start, stop
and fail apart. `weaver-web-gate-con@.path` starts gate-con's service when
its config appears, which the loop's install lays (section 8.2). A template is one text to review and to verify, where
units generated per agent would need a generator and its tests for no gain
while the connectors' accounts are the box's and not the agent's (this
document's election of 2026-11-11, recorded as such and not as the
operator's ruling). The templates stand under `install/units/` with each
location and account as a placeholder the staging tool fills, and it
refuses a template carrying a placeholder it does not fill, so none stages
half-rendered.

**What every unit carries, and why:**

- **`User=`, the unit's account parameter, never the operator's uid**, per
  the operator's rulings of 2026-10-02 and 2026-10-03 for the connectors;
  the server takes the same rule as a system unit under its own account
  (this document's election of 2026-11-11), so the console survives a restart
  of the machine with nobody signed in. **A connector's unit sets `Group=`,
  its plane's group parameter**, the group its config and key file are read
  through under section 8's trust rule, which checks the file's group
  against the connector's own effective group (the brief of 2026-11-27,
  child 6); its account's other groups stay its own, which the box gives
  it. The server's unit sets no `Group=`.
- **`UMask=0077`**: every file a program creates is its own alone, the
  server's authority and operations log among them.
- **`Wants=` and `After=network-online.target`**: the server listens on
  configured addresses and reaches its store, and each connector dials the
  server. Where the store is local, ordering after it is the box's, by a
  drop-in.
- **`Restart=on-failure` with `RestartSec=5`**, a new behaviour for the
  operator's ruling (section 10): a connector that exits on a fault comes
  back on its own, and its own reconnect policy (above) carries it from
  there; a stop asked of the service manager is not a failure, so a stopped
  unit stays stopped.
- **`WantedBy=multi-user.target`**: an enabled unit starts at boot, the gap
  the brief measured.
- **`ExecStart=`** the program under the binaries location with `--config`
  naming its config: the server's at `<config root>/config.toml` with
  `serve`, gate-con's at `<agents root>/<agent>/gate/gate-con.toml`, the
  agent's own gate part on its box (below), and admin-con's at
  `<config root>/connectors/<agent>/admin/admin-con.toml`, each plane in a
  folder of its own, since the trust rule's folder is of the connector's
  group and one folder carries one group.

**What admin-con's unit adds, and why:**

- **`KillMode=mixed`**: a stop signals admin-con alone, so the one process
  that knows a verb is in flight decides how long to wait, within its
  grace (section 8). What remains in the unit after admin-con exits is a
  verb that outlasted the grace, which the box's own bounds limit; the
  service manager's final kill reaches it there, and never the agent, which
  runs in its own scope (section 8). A `load`'s admin has left the unit for
  the agent's scope at its start step (`weaver-admin-Spec` section 6.1);
  any other verb's admin runs in the unit until it ends. **Measured
  nowhere yet**: the moment the final kill lands, when admin-con exits
  before its stop timeout with a process left in the unit, is the service
  manager's and is to be measured on a box before the operator rules on the
  restart policy.
- **`TimeoutStopSec=`, the agent's `stop_grace_secs` plus 60 seconds**, so
  the service manager's timeout never cuts admin-con's own grace short.
  The grace is a member of each agent's config, so the staging tool writes
  the timeout as a drop-in per instance,
  `weaver-web-admin-con@<agent>.service.d/stop-timeout.conf`, from the
  value it stages into that agent's config (1080 unless the parameter
  file sets it, so 1140), and the template carries 1140 for an instance
  started without one.
- **`Environment=PATH=`, admin-con's path parameter.** It was set while
  admin-con invoked sudo, for the reason then that "the invoker finds sudo by
  `PATH` and a path to it is a box path this repository does not carry
  (section 7.2), so the unit's environment is part of what the invocation
  trusts". admin-con now runs nothing (section 7.2), and the unit is
  unchanged since the weaver-admin service replaced the invoker: whether it
  keeps the parameter is section 10's election.
- **No `Delegate=`.** `toddwbucy/WeaverWeb#46` asked for it on
  2026-10-14, when admin made the agent's control group beneath the
  invoker's, which then had to be delegated. Since `toddwbucy/WeaverAgent#166`
  admin's start step leaves the invoker's control group for a scope of
  root's that the service manager makes, and the invoker's containment is no
  longer judged (`weaver-admin-Spec` section 6.1), so admin-con's unit needs
  no delegation and asks for none.
- **Nothing the contract forbids.** These were left out while admin-con
  invoked sudo, because `weaver-admin-operator-contract` section 2 requires
  the invoker's execution context to leave admin and the agent what they
  need (the operator's ruling of 2026-11-09 on `toddwbucy/WeaverAgent#166`),
  and calls providing it the invoker's install's. admin-con now runs nothing
  (section 7.2), and the unit is unchanged since the weaver-admin service
  replaced the invoker: it still sets none of these, and a test reads the
  rendered unit for each. Whether it keeps setting none waits on the
  contract's section 2 (section 10). Each item's reason below is the one
  given while the invoker stood:
  - **no new privileges**, left out because "under which sudo cannot gain
    root":
    `NoNewPrivileges`, and every directive the service manager documents as
    implying it for a unit that runs as an account other than root:
    `SystemCallFilter`, `SystemCallArchitectures`, `RestrictAddressFamilies`,
    `RestrictNamespaces`, `PrivateDevices`, `ProtectKernelTunables`,
    `ProtectKernelModules`, `ProtectKernelLogs`, `ProtectClock`,
    `MemoryDenyWriteExecute`, `RestrictRealtime`, `RestrictSUIDSGID`,
    `DynamicUser` and `LockPersonality`;
  - **no capability bounding set narrower than root's**:
    `CapabilityBoundingSet`, `SecureBits` and `PrivateUsers`;
  - **no system call filter** (`SystemCallFilter` and its siblings above,
    and `SystemCallLog`), and **no address family filter** at all, which
    admits `AF_UNIX` by setting none;
  - **no private or read-only view** of `/sys/fs/cgroup`, `/run`, the
    agent's territory, the admin config root or the stack's prefix:
    `ProtectSystem`, `ProtectHome`, `ProtectControlGroups`, `ProtectProc`,
    `ProcSubset`, `ReadOnlyPaths`, `InaccessiblePaths`, `TemporaryFileSystem`,
    `BindReadOnlyPaths`, `RootDirectory` and `RootImage`;
  - **no resource limit**: no `Limit` directive of any kind. It was left
    out while admin-con invoked sudo, "since a limit set on admin-con passes
    through sudo and admin to the agent, whose model loading it must not
    cut, so the box's defaults apply". admin-con now starts no process for
    admin, and the unit is unchanged since the weaver-admin service replaced
    the invoker.

  gate-con's unit and the server's take none of these either. They need
  none, and hardening them is security posture, which the hard boundaries
  keep out of this repository.

**The parameters**, one TOML file the operator writes and keeps outside the
repository, read by the staging tool alone:

- **`[locations]`, always required**: `binaries`, the directory the
  programs are placed in; `units`, the directory the unit files and their
  drop-ins are placed in; `config_root`, the directory holding the server's
  `config.toml` and `connectors/<agent>/admin/` beneath it; `agents_root`, the
  folder holding each agent's own folder of settings on its box (below).
- **`[server]`, where the server's unit is staged**: `account`, and
  `binary`, the built `weaver-web` to place.
- **`[connectors]`, where the connectors are staged**: `gate_account`,
  `admin_account`, `gate_group` and `admin_group` (each connector's unit's
  `Group=`, and the group of its folder, config and key file),
  `admin_path` (admin-con's `PATH`), `gate_con_binary`,
  `admin_con_binary`, and `handover`, the directory `register` wrote into
  (its `--out`), given with an agent and only then.
- **`[[agent]]`, one per agent on the box**: `box` and `name` as registered,
  the two box facts the connectors' configs require (`gate_socket` and
  `admin_socket`), and optionally
  `stop_grace_secs`, `verb_bound_secs` and `backfill_bytes`, which default
  as admin-con's config does. **`backfill_bytes` is bounded as admin-con
  bounds it**, on this document's election of 2026-11-13: at most 268435456
  (256 MiB), zero admitted, refused above that naming the agent's
  parameter before anything is written. It is composed into that agent's
  admin-con config alone. It sizes what a server restart refills the live
  window from, 1 MiB where absent, which one measured 86-turn run of
  1,025,719 bytes barely fits.

**gate-con reads its config in the agent's own gate part**, on the Planner's decision of
2026-12-01, so the units find what the box lays. WeaverAgent's deploy lays each agent's
folder of settings beside the admin base, and in it gate-con's part, `<agent>/gate/`,
holding `gate-con.toml` and `gate-con.key`, of a group gate-con's account holds and with
its own access list; `gate-adopt` lays the config there at the loop's install
(WeaverAgent's weaver-admin-Spec section 4, at WeaverAgent #705's head `6568cc7c`, which
names the folder's parent; this repository names it by the parameter `agents_root`
alone). **Both gate-con units read `<agents root>/%i/gate/gate-con.toml`**: the path
unit's `PathExists=`, and the service's `ConditionPathExists=` and its `--config`, one
rendered path in all three. The template names stay `weaver-web-gate-con@.path` and
`weaver-web-gate-con@.service`, instanced by the agent's name.
- **For an agent enrolled through admin** (section 7.4), the stage writes no gate-con
  config, no key and no per-agent unit. The root step lays the config, and the agent's
  deploy enables the path unit's instance by the agent's name where the service manager
  lists the template (WeaverAgent's `create-agent.sh` at the same head).
- **For a host-staged `[[agent]]`**, whose handover carries gate-con's config and key,
  the stage lays those two files in the agent's gate part, root's, of `gate_group`, at
  0640, the composed `key_file` naming the key there, and **names no entry for the
  folder**, which the agent's deploy lays with its group and access list; it makes no
  `connectors/<agent>/gate/`. The manifest's rule that a file follows its folder holds for
  every other file.

**An appliance image stages the connectors' half and nothing of an
agent**, on the operator's written rulings of 2026-11-14, that the
appliance is a locked-down image and nothing of an agent rides it, and
their word of the same day that the image's binaries are compiled inside
it from a named commit. `[connectors]` with no `handover` and no
`[[agent]]` stages the two programs, the two templates rendered with the
image's accounts and groups, `binaries`, `config_root`, `agents_root` and `admin_path`, and the
directories `binaries`, `units`, `config_root` and
`<config root>/connectors`. It stages no handover, connector config or
drop-in, and enables no instance, since an instance is an agent's name. A
handover with no agent is refused, so none rides an image, and an agent
with no handover is refused; the full path, each agent with its handover,
stays the single-host install's. The image's accounts and locations are
parameters with no default, as every location here is, and this repository
fixes none of them.

**An appliance's pairing changes nothing in the units** (section 8.2), on this
document's election of 2026-11-17: `adopt` writes the config each unit reads, so the
templates and the stage's checks of every directive stand as staged. **The connectors'
build for a box holds neither `openssl-sys` nor `x509-parser`**: its dependency graph
under `--no-default-features` holds no `openssl-sys` (section 2.13) and no
`x509-parser`, which parses a certificate request on the server's side of the exchange
alone.

**What each must be**, refused otherwise: every path absolute, not the root
directory, with no empty, `.` or `..` component and no trailing separator,
and of printable ASCII outside the characters a unit or a `PATH` list would
read (whitespace, quotes, the backslash, `%`, `$`, `;` and `:`), so each is
written into a unit as it stands; `admin_path` one or
more such directories joined by `:`; every account a portable user name (a
lowercase letter or `_`, then lowercase letters, digits, `_` or `-`, at most
32); `name` letters, digits, `_` and `-`, and `box` those and `.`, not `.`
or `..`, the grammar `register` holds them to, so a name is also a systemd
instance name that needs no escaping; no `name` twice; no member
the tool does not know, so a misspelled member is a refusal and not a
default; and no file's destination may be a directory's or lie above
another destination, since a program is not copied into the staged tree and
the manifest would list one path as both, which no order applies.

**The staging tool**, `weaver-web-stage --params <file> --out <dir>`,
built without default features so it runs on an agent's box as the
connectors do. It runs as the operator's own user and refuses to run as
root. It reads and checks every parameter, and renders every unit and
composes every connector config in memory, before it writes anything; it
then writes, loads each staged connector config through that connector's
own loader, and where any step refuses removes everything it wrote, so a
refusal leaves `<out>` as it found it. It makes `<out>` where absent, makes
the tree under it, `files/`, by an exclusive make, and on a refusal removes
only what that run made, so a second run on the same `<out>`, whose check
passed before the first wrote, is refused at the tree's make and removes
nothing of the first's. It writes, under `<out>`:

- **`files/`**, a tree mirroring each destination: the four units, each
  admin-con instance's stop-timeout drop-in, and each agent's two
  connector configs, each beside its key file in its plane's folder. **A
  connector config is its handover file, unchanged, then the box facts from
  the parameter file and `key_file`, the destination of its key**; the key
  file is the handover's key, unchanged, refused before anything is written
  where it is not one PKCS #8 ECDSA P-256 block or the config's certificate
  is not over it. The tool loads the staged config through that connector's
  own loader of the config alone (`load_unkeyed`: section 8's trust rule
  with the invoking user's uid and group, the staged copy being the
  operator's, then the plane, the members, the bounds and the absolute
  paths), since the key stands at `key_file` only once the manifest is
  applied, refusing where it does not load, where its `agent` is not the
  parameter's `name`, or where a handover file is missing or is not a
  regular file. A refusal names the member, never the file's text, nor a
  key. Each handover file and each program is opened without following a
  symlink and judged and read through the descriptor that open gave, so the
  check and the read are one look at the name. **A handover file is held to
  a rule of its own**: the invoking user's, at `0600` or tighter, since a
  config names the server the connector will trust and a key file is the
  connector's key, and the staged copy must not stand for a source anyone
  else could have written or read. The
  cost is the operator's: a handover downloaded through a browser from the
  admin's agents page arrives under the browser's umask, often `0644`, so
  the operator tightens it (`chmod 600`) before staging, and the refusal
  names the mode found.
- **`manifest.tsv`**, one line per directory and file in the order they are
  applied, parents first: the kind (`dir` or `file`), the source (the staged
  file, or for a program the built binary the parameter names), the
  destination, the owner, the group, the mode, and the SHA-256 of the source
  (`-` for a directory). The binaries, units and directories are `root`'s,
  the directories and binaries at `0755` and the units at `0644`; **each
  connector's config and key file are `root`'s, of its plane's group, at
  `0640`, in a folder of `root`'s, of that group, at `0750`**, as section
  8's trust rule requires, under an agent directory of `root`'s at `0755`.
  A group of `-` is the owner's primary group.
- **Its answer**, one JSON object on stdout with the exit status agreeing,
  the register verbs' shape (section 8): `verb` `stage`, `ok`, and on
  success the manifest's path and its line count, or on refusal the reason.

**`<out>` holds keys**, the connectors' key files, so it must not exist or be
an empty directory of the operator's own at `0700` or tighter, and the tool
makes it `0700` (a relative `<out>` is taken against the working
directory, and its `.` components and repeated or trailing separators are
dropped, lexically, with no symlink resolved; a `..` is refused as in any
path); the operator removes it after applying, as the handover
copy is removed once both planes connect.

**Applying is the operator's, as root, in the manifest's order**: each
directory made where it is absent, with its owner, group and mode, and left
as it stands where it is present, since a location may be a directory the
box already keeps; each file placed with its
owner, group and mode, a program only where the binary still has the
manifest's sum; then the service manager reloaded and each unit enabled and
started, the connectors as `weaver-web-gate-con@<agent>`, with its `.path`
unit, and `weaver-web-admin-con@<agent>`. Placing a file where one stands is a
replacement, so a running connector is stopped before its program or config
is replaced. This repository carries no script that does it.

**The check after the first load.** After the first `load` through
admin-con, the operator reads the constituents the register holds for the
agent (section 2.12, the `agents` verb), and for each process id reads its
control group as the kernel reports it in `/proc/<pid>/cgroup`, which needs
no privilege where `/proc` is mounted without hiding other users'
processes. Each must lie in the agent's own scope, as `weaver-admin-Spec`
section 6.1 names it, and none in `weaver-web-admin-con@<agent>.service`. A
constituent anywhere else fails the install, named: the operator unloads the
agent and examines the box's provisioning before another load. The check is
the install's, once, and drives no behaviour of admin-con's (section 8).

**Not in this act**, each waiting on what is named: the locations as
overridable defaults, and a script that applies the staged directory
(the operator's rulings, section 10); the restart policy (the same);
squashing the migrations into one schema file, which epic #18's install
item carried under the operator's ruling of 2026-10-08 that no deployment
held data before it, and which waits on his ruling now that one does; and
section 8's sentence on a service user per agent and plane, which
WeaverAgent's layout of two connector accounts per box would change, waiting
on `toddwbucy/WeaverAgent#533`'s merge, since no repository builds against
an unmerged contract.

### 8.2 An appliance's enrollment

**An appliance's enrollment is how a machine made from the sealed image comes under the
console**, chartered at `weaver-web-PRD` section 10 on the operator's rulings of
2026-11-14 and 2026-11-15 and the operator's rulings of 2026-11-16 (setup pages), the
appliance being one deployment profile for a Weaver agent. The rulings of 2026-11-16
move the pairing from a line the operator ran over SSH to a short one-time code the box
shows and the operator enters on the console's Pair page, and on their addendum the
pairing belongs with the connectors and serves a host too, the drive setup being the
appliance's script alone. An appliance is the case this section works through, and what
it says of pairing holds for a host. This section states it to the level those rulings
fix and says what the built link holds beside it. **The enrollment's mechanisms are this
document's election of 2026-11-17**, each stated below: how the link port tells a
pairing apart, the fingerprint, the code, the waiting box, the exchange, and the
commands the box runs. Where neither a ruling nor that election fixes a point, section
10 carries it with what settles it. It is never a person's enrollment of section 2.13,
and this document writes "an appliance's enrollment" wherever the two could be confused.
**It is built** by the enrollment's code act: the link port's split and the waiting box
in `link::pairing`, the box's half in `link::pair_client`, the exchange in
`link::exchange`, the Pair page in `surfaces::setup` and `surfaces::setup::pair`, and
the commands on the box in `link::key_config` and `link::box_commands`.

**A pairing enrolls admin-con alone; gate-con is enrolled later, through admin** (section
7.4). The install's stage writes no gate-con config, key or per-agent unit for an
appliance's agent (section 8.1): the root step that adopts the console's answer at the
loop's install lays the config in the agent's own gate part, which both gate-con units
read.

**How it stands against registration as built on 2026-11-15:**

- **What stays.**
  - The register row of section 2.12 with every member, and its rule of one live row per
    box and name.
  - The authority, durable and never minted at start. As built it makes each client's
    key pair and signs its certificate in one step (`link::authority`, `mint_client`).
    For an appliance it signs a public half the appliance presents, which is new: a
    certificate request whose own signature proves that the box holds the key (the
    exchange, below).
  - Fingerprints stored and never keys.
  - Every rule of section 8 for a plane connection whose credential is live: the hello
    refused before its roster where the credential is not live, identity by the
    certificate's binding, one connection per credential, the heartbeat, the ceiling,
    the capabilities, and revocation per credential, which closes the live connection.
  - The reconnect policy, except its guidance on `not_live`, `roster_mismatch` and a
    rotated authority. That guidance tells the operator to re-install the config from a
    registration or a rotation, and an enrolled appliance has neither. What its
    connectors tell the operator then is section 10's, with rotation.
  - Revoke and retire on the register page, as built.
  - The server never reaches an agent, since an enrollment is the appliance dialing in.
- **What it replaces, for an appliance.** Section 8's making of keys on the server at
  registration, the operator's ruling of 2026-10-01, and with it the register page's
  handover of the two client configs (section 2.13) and the staging tool's `handover`
  member, which an image refuses (section 8.1). **No key leaves the console for an
  appliance**, since the console never holds one. A built config's other members still
  have to reach each connector: the server's link address, the name the server's
  certificate is verified under, the agent's name, the row's identity, the plane, and
  the authority's certificate (`link::client::LinkConfig`). The operator's rulings of
  2026-11-16 (setup pages) have the operator enter the console's address and port,
  localhost allowed, in the appliance's setup script, and the code on the console's
  Pair page. The exchange answers the rest (below). admin-con stands on the adopted
  config with none of its box facts, since no agent is laid yet (section 7.2), and the
  act that lays the agent adds them on the box, as for a registered agent.
- **What coexists.** Registration and its handover stand as built (section 8.1). Both
  paths write the same row, registration with its two credentials live and the pairing
  with admin-con's live and the gate plane not enrolled until the loop's install. The setup flow serves a host as
  it serves a virtual machine, on the operator's rulings of 2026-11-16 (setup pages),
  and on their addendum the pairing belongs with the connectors and serves a host, a
  Spark-class machine or the console's own machine, as it serves an appliance, a host's
  own setup script being later. That supersedes the rulings of 2026-11-14 that kept
  registration for the single-host install of the Spark class alone. Whether
  registration and its handover stay beside the pairing for a host is not ruled (the
  charter's section 9, and section 10). The Spark-class machine is later, on the
  operator's ruling of 2026-11-15.
- **What is open where the two meet**, each in section 10 with what settles it:
  - rotation of an enrolled appliance
  - rotation of the authority, which section 8 makes a re-registration of every agent.
    For an enrolled appliance, whose certificates nothing but an enrollment issues, that
    is a new pairing on every machine until an act gives it another path.
  - whether registration stays beside the pairing for a host

An enrollment whose box and name match a live row, and the row's author with the
exchange's audit principal, are settled below.

**The pending enrollment is New agent's post**, on the operator's rulings of 2026-11-25
and the brief of that date (section 6.2): the agent's name, the waiting appliance the
operator chose by its handle, and the code, entered in one form, so the one-time code is
bound to one connection the operator chose and cannot enroll an appliance the operator
did not expect. **No setup stands before the code matches**: the exchange's step 6 makes
the setup row of section 6.2 with the register row, a virtual machine begun by the
admin who entered the code, already linked to the row, so a miss, a refusal or a lost
word writes no setup and no named agent stands without an appliance. A setup begun the
old way, by a name alone before 2026-11-25, is the pending enrollment of its Pair page as
built, on this document's election of 2026-11-17, and its code's field binds the code
to it. **As built, a
pending enrollment cannot be a register row**, because a row holding no live credential
is retired and never live again (section 2.12), so it stands apart from the register
until its exchange writes the row with admin-con's credential live. It is an admin's, as the
setup pages are (section 6.2) and as registration is (section 2.13). **Entering a code
is an admin write** in section 2.13's order. On New agent: the name read by the start
page's rule, the handle, the code and the comparison's box read to their shapes, each
refused with no record; the admin gate with its one refusal record; the name checked
free of an open setup, one refusal record where it is not, and the handle resolved to a
listed connection, an unlisted one answered with no record, as gone or, where its ten
minutes passed lately, as its wait ended; then the chosen connection's code compared
alone, never another's. **A code that does not match the chosen connection is one
refusal record**, naming the setup the post would have made and never the code, and a
miss; `pairing::TRIES`, three, misses on one connection close it, the box told
`code_missed`, and its setup script dials anew. The misses are counted in the server's
memory by the connection's own task, where its code is compared, and end with it; the
count rides the connection's answer, so every compared miss the entry learns of leaves its
record, even where the connection ends as it answers, and a miss compared after its entry gave
up still counts. **A chosen connection that takes no probe or gives no answer within five
seconds** is answered 503, "The appliance you chose did not answer in time. Enter the
code again.", with the name and the choice kept and no record: it is still listed, so it
is never called gone, and whether its code was compared is not known. The form marks the
choice, the comparison's box, the name and the code `required`, the server's checks
standing beside, and offers Finalize the pairing only once an appliance is listed. On a
setup begun the old way, a code that
matches no waiting connection is one refusal record. **An entry runs from the field's lock to its outcome's
record in a task the request cannot cancel**, as a person's ask does (section 2.13), so
a box whose code matched is answered and its act recorded though the request that
entered it is gone. **The page reads an entry in Crockford's form** before
it compares: it uppercases the entry, drops spaces and hyphens, and reads I and L as 1
and O as 0. An entry that is not then ten characters of the code's alphabet (the
one-time secret, below) is refused at section 2.13's first step and answered as
malformed, so the operator knows to retype it, and it writes no record and is no miss.
**On New agent a malformed entry is drawn back into the page** (the review of pull
request 214, finding 7): a refused name, no appliance's handle, a code not of its
alphabet and an unticked comparison each answer New agent drawn again at 400, with the
words, the name as typed and the chosen appliance kept and the code's field empty, as
every later refusal is drawn. To stay no miss it reads the admin's session as New agent's
own page reads it, mints no setup key, writes no record and asks no connection, and
whoever is not an admin is answered as that page answers. **Every refusal New agent
draws stands at the top of its form**, in a fail status, the form posting to
`/pair#finalize` so the browser lands on it with no script, **and every one is logged**:
one line at warn naming the refusal, the admin who posted, the agent's name as typed and
the words the page draws, the line's own time saying when, and never the code (the
Planner's brief of 2026-11-28, part 2: a refusal the operator did not notice could not
be read afterwards). The log line is the record of a refusal that writes no audit
record, and stands beside the audit record of one that writes it. On a setup begun the old way, five misses close its code field for ten minutes from the
fifth, the life of a waiting connection. A pending enrollment ends with its exchange, which links the
setup row to the row it writes. A waiting connection that expires leaves the setup in
its pairing step, and the box dials again.

**The waiting box is held in the server's memory alone**, on this document's election of
2026-11-17. The pairing connection's first frame carries the box's name, as the box
claims it, and admin-con's certificate request alone, on the operator's ruling that
pairing is admin-con's only (2026-11-25). **A first frame that is not this hello**,
among them the earlier hello that carried a gate request too, is refused
`frame_refused`, and the box prints `refused` with that reason: the protocol keeps its
name `weaver-pair/1` (the Planner's ruling of 2026-11-25), since one appliance stood
built to the earlier frame. **The first frame carries the survey's reports**, the
receipt (the operator's ruling of 2026-11-25): one, at the stage `pairing`, the one
stage of `weaver-survey/2`, by its stage and the text as the survey wrote it. The
console checks it at the first frame, before the box is listed and before any code:
a frame with no `pairing` stage report is refused `no_report`, and one whose report is
not one JSON object within 64 KiB, or that names the stage twice, is refused
`report_refused`, so the box hears either at once. A report at version 1's stage
`drives` makes the frame one the console does not parse, refused `frame_refused`.
**The report's version is read at the frame** (the Planner's rulings of 2026-11-25):
its `format` member alone (`survey::format_taken`), and a report whose `format` does
not read as `weaver-survey/2` is refused `format_refused`, whatever the cause: another
version, version 1 among them; a `format` missing, of another type or given twice at
the report's top; or a report from which the reader reads no member, though the
frame's check took it as one JSON object (whitespace past one newline after it). A
report opening with a byte-order mark is refused `report_refused` first, since the
frame's check takes no U+FEFF as white space. The console cannot say such a report is version 2, so the box is
not listed. Nothing else of the report is judged at the frame: a report of version 2
the reader refuses for another cause pairs, and the Pair page shows its cause. A
report's text is the frame's JSON string, so it is UTF-8 by the frame's own grammar;
a lone surrogate escape in it leaves the frame unparsed, refused `frame_refused`. **The
detail is written nowhere, and the box hears the word alone** (the Planner's ruling of
2026-11-25): the check answers one thing, whether the `format` reads as
`weaver-survey/2`, builds no detail, and logs nothing, as no refusal before a code
matches does. The box knows which version it wrote, and the setup script says so in
its own words. The reader's detail under cause 4 stays where it is read, on a stored
report. Nothing of a report is shown or
written before the code matches. Nothing reaches the store before a code
matches: no row, no audit record and no log line per connection. At most 16 connections
wait in all and 4 from one peer address, and a connection past either is refused `busy`.
The first frame arrives within 10 seconds and holds at most 288 KiB, a bound set while
the frame could carry two reports of 64 KiB each escaped as JSON strings with room for
the request, and kept, since one report needs less, so the table holds at
most 16 such frames; a longer line is closed unanswered. The server sends a
heartbeat while the box waits, and ten minutes from the dial it closes the connection
`expired`, the life the rulings name. **New agent lists the appliances waiting**, under
"Appliances awaiting final initialization", each by the name typed in its setup script,
its peer address and how long it has waited, marked as the appliance's claim, beside the
console's fingerprint and the form. **Each is chosen by its handle**: sixteen lowercase
hex drawn from the operating system's random source when its connection takes its
place, which names the connection to the form and is never its code. The latest 64
handles whose wait ended are kept in memory, so a post choosing one says so. The Pair page
of a setup begun the old way lists them as built. **The localhost warning of section 6.2
reads the pairing connection's peer address** once a box has dialed: a box on a
loopback address is the console's own machine, and with the setup a virtual machine, as
New agent's always is, the page warns and never refuses.

**The pairing.** The operator signs in at the appliance's console as its starting user,
since the appliance ships with SSH off (the Planner's brief of 2026-11-28, on the
operator's walk of 2026-11-27, revising the SSH session of his rulings of 2026-11-25),
and runs the setup script by one command, with no auto-run at the first login (the
operator's rulings of 2026-11-25, superseding the console prompt of his ruling of
2026-11-23). The script walks the operator through finishing setup, the cards and the
disks included, and ends in pairing with Weaver Web. It asks for the console's address
on the management plane, and for the appliance's name. The box dials the console over TLS and shows a short one-time code and the
fingerprint of the certificate it met, on the operator's rulings of 2026-11-16 (setup
pages) and their addendum, which supersede the line the operator ran in the appliance
over SSH; the script itself runs at the console. On New
agent the operator compares the fingerprint with the console's own, chooses the
appliance, names the agent and enters the code. **New agent says what to do at the
appliance** in five steps: start it with its two disks and sign in at its console as its
starting user, run the command, the script's work, Weaver Web's management address and
port at step 4, and the script's dial, which lists the appliance below. The command is
the WeaverAgent seat's script's name as it stands, written once (`SETUP_COMMAND` in
`surfaces::setup`), and the starting user and the first password are named nowhere until
the operator rules, each written once beside it, so his answer changes one line. The
Pair page of a setup begun the old way says what it said as built. The pairing belongs
with the connectors and serves a host too. The members are ruled: the console's address and port, the code,
and the console's certificate fingerprint, which the operator compares. **As built, the
link address `register` writes into admin-con's config is `link_address`, else
`link_listen`, and into gate-con's `gate_address`, else `gate_listen`, else admin-con's**
(`ServerConfig` in `src/config.rs`, the two doors of section 8), and that is the address
a connector dials. The pairing dials the management door alone. **The fingerprint is the authority's**, on this document's election of
2026-11-17: the certificate every connector pins (`link::authority`, `certificate_pem`)
and `authority init` answers. As built the listener's handshake presents the server's
own certificate alone (`server_tls`), so the pairing's configuration presents a chain of
the server's certificate and the authority's. The box reads the authority's certificate
from the handshake, checks that the server's certificate chains to that authority
certificate presented with it, and checks no name: before the exchange's step 4 the box
knows no name the certificate carries and holds no trust anchor, so a name check at
pairing is neither possible nor needed. It prints the authority's fingerprint,
sixty-four hex digits in sixteen groups of four. **Trust at the pairing comes from two
things**: the operator's comparison of that fingerprint with the console's, and the
code, which differs at the two ends if anything sits between them (the one-time secret,
below). The box learns `server_name` from the answer at step 4 and checks it on every
plane connection after, as section 8 does. The Pair page shows the console's own, read
from the authority it loaded, its sixteen groups in four rows of four.

**How the Pair page shows the console's fingerprint**, on the operator's ruling of
2026-11-24 ("Yes."): four rows of four groups, as the appliance's setup script shows
it, so that the two are compared row by row. `pair`'s
`waiting` line carries the fingerprint in its sixteen groups as before.

The authority's certificate
reaches the box this way and is pinned at `adopt`. **The operator's comparison of the
two is a step the Pair page asks the operator to confirm before its code field takes
a code, and never skipped**, since the code alone does not stop a party between the box
and the console (the one-time secret, below). The appliance's setup script is an ask
upstream (`weaver-web-PRD` section 8), and the pairing is the connectors', this crate's.

**The one-time secret.** The rulings fix three bounds (`weaver-web-PRD` section 10.1):
it is single-use, it is short-lived on the order of ten minutes, and it is bound to one
pending enrollment. It is the only secret the operator carries by hand, the operator's
single exception of 2026-11-14, which the rulings of 2026-11-16 (setup pages) and their
addendum move from a command line to a short one-time code the box shows and the
operator enters on the Pair page. **The box shows it, and section 2.13's rule does
not reach it**, on this document's election of 2026-11-16: a confirmation code bound to
a TLS connection the box already opened, and not a bearer the server issues, which
section 2.13 makes 32 bytes from the operating system's cryptographic random source.
**Both ends derive it from that connection**, on this document's election of 2026-11-17.
Each computes the TLS exporter (RFC 8446 section 7.5) of the one pairing connection,
which is TLS 1.3 alone (below), under the label `EXPERIMENTAL-weaver-pair-code` with an
empty context and a `key_length` of 32 bytes. It takes the first 50 bits of that output,
most significant bit first, cuts them in order into ten groups of 5 bits, and writes
each group as one character of Crockford's base32 (`0123456789ABCDEFGHJKMNPQRSTVWXYZ`),
shown in two groups of five. The length is fixed because `key_length` enters the HKDF
label (RFC 8446 sections 7.1 and 7.5), so an export of another length begins with other
bits and every entry would miss. The example after this paragraph shows the encoding
from made-up bytes. **The label is private to this link**, so it takes the prefix RFC
5705 section 4 reserves for private use without registration, `EXPERIMENTAL`, since
every other label must be registered with IANA under Specification Required. That
section's advice that a label begin with `EXPORTER` guards against a collision with the
TLS 1.2 PRF's own labels, which the TLS 1.3 exporter, derived from a secret of its own,
does not meet. Under TLS 1.3 no context computes the same value as an empty one (RFC
8446 section 7.5). Nothing of the code crosses the link, so the console holds no code:
at an entry it computes each waiting connection's code and compares. **The code defeats
a relay** because the exporter's output is bound to one TLS session's secrets: a party
that terminates TLS between the box and the console holds two sessions whose codes
differ, so the entry matches nothing, and a relay that does not terminate TLS forwards a
session it can neither read nor alter. **The code alone does not stop such a party if it
grinds**: acting as the server toward the box, it can choose its own handshake values
offline until the code the box derives matches one from its own session with the
console. Fifty bits make that grinding costly within ten minutes and not impossible,
which is why the fingerprint's comparison is never skipped: such a party holds no key of
the console's, so it presents a chain of its own, and the fingerprint the box prints is
not the console's. The code is single-use, since a match spends its connection, its life
is its connection's ten minutes, and its attempts are three misses on its connection
when chosen on New agent, or five on a setup begun the old way (the pending enrollment,
above). Every token the store holds as built is kept as its digest
(sections 2.8 and 2.13), and the code is never held. **A match spends its connection
only once its entry holds it**: a comparison the entry stopped waiting for, past the 5 s
it gives each waiting connection, spends nothing, and the box waits on.

**The code's encoding, illustrated** from made-up bytes, the encoding step alone:

```text
first 7 of 32 bytes:  8f 3a 5c 01 e7 22 b4
first 50 bits:        10001 11100 11101 00101 11000 00000 01111 00111 00100 01010
as numbers:           17 28 29 5 24 0 15 7 4 10
as shown:             HWX5R 0F74A
```

**The link port tells a pairing apart by ALPN, before the handshake**, on this
document's election of 2026-11-17. The listener reads each ClientHello before it chooses
a configuration. One that offers the protocol `weaver-pair/1` meets the pairing
configuration: TLS 1.3 alone, no client certificate asked, and the chain of the server's
certificate and the authority's. Every other ClientHello, the connectors' among them,
meets the mutual-TLS configuration as built (`server_tls`), so section 8's refusal of a
credential that is not live, before its roster is read, binds every plane connection
exactly as it stands. With one port, the address and port the operator types at the box
are the console's link address, which the Pair page shows.

**The exchange**, on this document's election of 2026-11-17. The box dials the link port
under the pairing protocol, sends its first frame, and shows the code and the
authority's fingerprint at its console. Once the operator has compared the fingerprint
and entered the code on the Pair page, and the console has matched it to one waiting
connection, the console takes six steps under the authority lock:
1. It refuses `setup_closed` where the setup has left its pairing step since the entry,
   or, for New agent's entry, where a setup of its identity stands or an open setup now
   holds the name, and `box_and_name_live`, with the register's retire offered, where a live row holds
   the box the connection claims and the setup's name. **The check is a register write
   of the exchange's own**, sharing the register's insert and taken under the row's
   lock, so registration's re-registration, which retires a live row of the same box and
   name (section 2.12), stays registration's alone.
2. It verifies the certificate request's own signature, the proof that the box holds
   the key, and takes ECDSA P-256 with SHA-256 alone, the kind `mint_client` makes, else
   it refuses `request_refused`.
3. It signs the request's public half as `mint_client` signs a certificate: the subject
   the agent's name and the admin plane, client authentication alone, and every member
   but the key the console's own.
4. It sends the answer: the agent's name, the row's identity, minted here, the box,
   `server_name`, the authority's certificate and admin-con's certificate.
5. It waits, bounded, for the box's word that it wrote the answer.
6. It writes the register row of section 2.12 with admin-con's fingerprint live and the
   gate plane not enrolled, the first frame's reports on the setup, each the latest of
   its stage, and the setup
   row's link to it, for New agent's entry the setup itself made in the same write and
   refused `setup_closed` where an open setup took the name since step 1, in one identity transaction that first re-checks the session and
   the admin grant, with the audit's outcome naming the first record, and then sends its
   last word.

**The box hears a heartbeat at the link's cadence from the match until the answer, and
again while step 6 runs**, so a box whose exchange waits on the authority lock or the
store never reads four cadences of silence. A heartbeat that cannot be sent within the
write bound ends the exchange with nothing written. **The exchange waits for the
authority lock within the box's life**, ten minutes from its dial, and where another
write holds the lock past it the console refuses the box `busy` and writes nothing, so
`busy` names a console that cannot take the box, whether at its dial or at its exchange
(this document's election of 2026-11-17).

**One single-use code enrolls admin-con alone**, on the operator's rulings of
2026-11-25: "Pairing is admincon only", and gate-con "is not started, enrolled or tested
at pairing. It is created at loop install, with its config." The row's gate plane reads
not enrolled until then (section 2.12), and the row reads "admin alone" (section 8).
**Nothing crosses in the clear**, since the exchange is TLS from its first byte, so
section 8's claim holds as written. **The exchange's audit principal is the admin who
entered the code**, by session, its action `pair` and its target the agent row the
exchange writes, and the row's author is that admin's `pe-` identity (section 3.2),
since a pending enrollment is an admin's act and the server acts on the admin's entry.
**A lost word at step 5 writes nothing.** The box then holds an answer whose
certificates are not live, for a row that does not exist or, on a replacement, a row
whose live credentials stay the old box's, and its connectors' hello meets them as not
live (section 8), so a failed pairing fails loud. **The recovery is a second pairing**:
a box that adopted an answer whose word was lost pairs again, and the second pairing's
configs replace the first's. **On `unknown` the Pair page says what the write made**,
and not whether the row stands, since a replacement's row stands whether its write
committed or not. Either write makes the answer's certificate the row's live admin
credential, `pair` on the row it writes and `replace box` on the row whose box it sets
to the new box's claim, so the page shows the row's box and its live credentials by
their fingerprints, each as the register keeps it (section 2.12) in the authority's
fingerprint's grouping. Where the write did not commit, the page shows no row or the old
box's credentials, which match nothing the box holds. `pair`'s `unknown` line carries
`admin`, the fingerprint of the answer's certificate, the setup script shows it and asks
the operator whether the page shows the same, and it adopts only where the operator
confirms it. Otherwise the box pairs again, so `pair` and `replace box` resolve one
way. **New agent's unknown answer draws the same rows**, the register's live rows holding
the name below its words, each by its agent, its box and its live credentials'
fingerprints, since no other page shows a row's admin fingerprint (the review of pull
request 214, finding 8). The rows are as read when the page is drawn, and the write's
COMMIT may still be running then, so the words say a row this write makes may appear a
moment later; with no row of the name the page says the register held none when it was
drawn, that the write may still land, and to load New agent again before dialing anew,
never that nothing was written (the Planner's second round of 2026-11-26).

**Gate-con at the loop's install** (the loop's carry, child 5), on the operator's ruling
of 2026-11-30: "setting up GateCon is one of the last acts that the loop or installing
the loop does." **Gate-con's root step**, the `request` that makes its key and its
certificate request, **and its `adopt`**, which writes its config as gate-con's own
account, **are run by a fixed root program of weaver-admin's**, among the last acts of a
loop install. WeaverAgent owns that program and the contract's amendment that names it.
**admin-con only carries**: the request out to the console and the certificate back,
holding no privilege and building no command, as for every verb (section 7.2). The
console enrolls gate-con once, after the first `install_loop` an agent answers
`LoopInstalled` (section 7.4), and only where the row's gate reads `none`. It signs the
request under the authority lock, as step 3 of the pairing signs admin-con's, in one
audited write that moves the gate from `none` to `live` with its fingerprint and
authority (section 2.12), and the certificate and the authority go back over admin to the
root step that adopts them. A later install enrolls nothing, and a gate already `live` is
rotated or revoked by the register verbs alone. **Admin's half is the operator
contract's version 3**, `weaver-admin-operator-contract` section 8.11 at WeaverAgent
`d18e1ec2`, the merge of #699:
- **Two fixed root lines of weaver-admin**, `gate-request <agent>` and `gate-adopt
  <agent>`, which admin-con asks as `gate_request` and `gate_adopt`. Versions 1 and 2
  stand unchanged, and on an older connection both asks are `ask_unknown`.
- **`gate_request`** is a verb ask of the contract's section 8.4 by the verb
  `gate-request`, in everything: its grant, `busy` beside any run but a `show` or a
  `read-loop`, `started`, then `ran` or `fault`. The root program runs this repository's
  `gate-con request` as root. `ran` at exit 0 is `GateRequest`, naming `request`, the
  PKCS #10 request in PEM within that command's bound of 16 KiB; at exit 1 it is a
  refusal: `GateEnrolled`, `GateRefused`, `BoundaryUnverified`, `InvocationInFlight`, or
  one a root line answers before it reaches gate-con. A request asked again replaces the
  key, so the console signs the latest request it was answered.
- **`gate_adopt`** is the contract's section 8.9 frame at its own bound: `length` from 1
  to 65536 and the `sha256` of the bytes, which arrive within 10 seconds of the ask line
  or the connection is refused `ask_malformed`. The bytes are the console's answer
  exactly as sent, judged only as one UTF-8 JSON object holding no NUL, and handed to
  `gate-con adopt` untouched. `ran` at exit 0 is `GateAdopted`, naming `agent`,
  `agent_id` and the `sha256` of the config laid; at exit 1 it is `GateRefused`, naming
  what failed (gate-con's own refusal and reason among them), `GateEnrolled`,
  `GateNotRequested`, `BoundaryUnverified` or `InvocationInFlight`. **The adopt is
  committed once the config's rename lands**: from then on it answers `GateAdopted`,
  whatever fails after.
- **What the adopt lays** is `gate-con adopt`'s config with the agent's gate socket
  appended as `gate_socket`, root's, of gate-con's group, at 0640. `local_address` is not
  appended: gate-con dials by the machine's routes until a later ruling places it.
- **The console's install is three asks on one connection:** `install_loop`, then, while
  the row's gate reads `none`, `gate_request` and `gate_adopt`. A later install skips the
  two gate asks. **When the console asks is the console's**: the Planner's reading of
  2026-11-30 is open in both documents, and the contract binds the asks alone.
- **admin never starts a connector.** This repository's install lays a `.path` unit
  beside `weaver-web-gate-con@.service` whose `PathExists=` on gate-con's config, in the
  agent's own gate part (section 8.1), starts the service when the adopt lays it, and the service keeps `ConditionPathExists=` on
  the same file, so a start with no config is skipped and not failed (the Planner's
  decision of 2026-12-01: a condition alone is read only when a start job runs, so a
  service started at the install, before the adopt, is skipped and nothing starts it
  after). A test reads both units for these directives.
- **The console's answer in the `gate_adopt` frame** is the gate plane's answer in the
  grammar above: the console's link address and server name, the agent's name and
  identity, the box's name, and two certificates in PEM, the authority's and gate-con's,
  each over a P-256 key (the only kind `request::verify` takes), and no admin-con
  certificate. It is a few kilobytes, within the 64 KiB `adopt` reads and the frame
  carries, and admin carries it unread.

**As built** (the loop's carry, child 5), on this document's elections of 2026-12-01:
- **The two enrollment asks are the installing person's.** Each is framed with the
  person's principal and audited as theirs, a first record before the frame and an
  outcome at the answer, as every person's ask is (section 2.13), and the server still
  asks `show` alone as its own. **No role names `gate-request` or `gate-adopt`**: they
  are the install's last acts, so the person's grant must carry `install-loop`, while
  admin-con's ceiling must carry each line itself and its hello must have stated `gate`;
  otherwise the ask is refused as outside the ceiling, with its record, and never framed.
  The role vocabulary is unchanged.
- **"Three asks on one connection" is read as one admission**: the install and the two
  enrollment asks hold one place of the person's (section 2.13) from the first to the
  last, each asked as the person's on the admin connection that stands when it is asked.
  The box keeps its request across a reconnection, and an adopt against an earlier
  request is refused `key_mismatch` by `gate-con adopt` itself.
- **The order is the brief's**: `install_loop` answered exit 0, which the door has
  checked names the digest and size sent; the row read, a gate not `none` asking
  nothing; **admin-con's ceiling read for both enrollment lines**, one lacking either
  asking nothing, since a ceiling carrying the request and not the adoption would see the
  gate written `live` and no config laid (each ask is checked against the live ceiling
  again as it is asked); `gate_request`, whose `gate_request` the door checks names one certificate
  request in PEM within 16 KiB; `request::verify`; under the authority lock, the
  authority checked against the config and the disk as every register write is, the
  request signed as the gate plane's, and `enroll-gate`, a first record and then one
  identity transaction that re-checks the person's session and their `install-loop`
  grant, locks the row, reads its gate `none`, its admin plane `live` and **its admin
  credential the one whose connection answered the request**, the fingerprint the ask
  took where it was enqueued (refused `admin_replaced` otherwise, since a pairing before
  or after the row's read replaced the box the request came from and set the gate
  `none`), and moves
  the gate to `live` with the certificate's fingerprint and the authority's, the person
  the row's author, its `ok` outcome committed with it; only then `gate_adopt`, whose
  `gate_adopted` the door checks names the connection's agent, its identity and a
  digest. **The certificate leaves after the row holds its fingerprint**, so a gate-con
  that dials is known.
- **The answer's bytes are `AnswerFile`'s text**, pretty JSON and a newline, as
  `adopt` reads it, its `server` the gate's address (`gate_address`).
- **What each stop leaves.** Before the write, the gate reads `none` and a later install
  that lands where admin-con states `gate` enrolls it, and the install's page says so. A
  write refused or failed writes its `failed` outcome and the gate stays `none`; one whose
  commit answered unknown says so. A stop at the row's read or at the write promises
  nothing on the page: it says the credential's state is not confirmed and points to the
  Register page. **An adopt that does not answer
  `gate_adopted` leaves the gate `live`** with no config laid as far as the console
  knows, and the stop says so: from then on the register's verbs alone move the gate.
  **Open:** the register's `rotate` mints both planes for a host's install, and a
  revoked gate is never enrolled again by an install, so an appliance whose adopt failed
  has no console path back to an enrolled gate-con; the operator rules on it.
- A gate already `live` or `revoked`, an admin-con that stated no `gate`, and an install
  admin refused each ask nothing of gate-con, and the install's answer says which.

```graph
node: web-gate-con-is-enrolled-at-the-loops-install
kind: assertion
tag: perturbation

edge: asserts
from: weaver-web
to: web-gate-con-is-enrolled-at-the-loops-install
```

**Each connector's key is made inside the appliance and never leaves it**: admin-con's
at the pairing, gate-con's at the loop's install. The console
receives the public half alone, **as a certificate request**, PKCS #10 in PEM, whose own
signature proves that the box holds the key (this document's election of 2026-11-17), so
the row's fingerprints are of certificates whose keys the console never held, and
section 2.12's rule that the server holds fingerprints and never keys holds with nothing
to forget. **Each appliance is meant to hold its own certificates**, the operator's
ruling of 2026-11-14. **The keys and certificates live on the appliance's root disk**,
and a new image is a new enrollment, made by a new pairing, on the operator's ruling of
2026-11-15 (`weaver-web-PRD` section 10.2). No representation is elected for them here,
since where on that disk they stand is a fact of the box this repository does not
record. After the exchange every connection a connector makes is section 8's mutual TLS.

**The commands on the box**, on this document's election of 2026-11-17, are what the
appliance's setup script calls. Each runs under an account the image names, and no
account, path, mode or address of a box enters this text. **Every command writes JSON
lines on standard output**, one object per line, each with an `event` member, the last
line its outcome, and its exit status agrees with that line, the shape the register
verbs and `weaver-admin` use. Diagnostics go to standard error. A reason the console
sends is checked as printable ASCII within a bound before it is printed, and **every
fault and reason a command prints passes one printer** (`link::box_line`), which escapes
each control and non-ASCII byte, as JSON does on standard output and as `\xNN` on
standard error, so a peer's error text or a path the operator typed reaches the terminal
with no escape sequence in it. **One set of exit statuses serves every command:**

| status | name | meaning |
| --- | --- | --- |
| 0 | `done` | paired, adopted, described or accepted |
| 1 | `fault` | the command's own failure, its reason on standard error |
| 2 | `usage` | the command's own input refused before any dial: an argument, a file, a config |
| 3 | `unreachable` | no TCP connection or no TLS handshake at the address and port |
| 4 | `refused` | the console refused, with its reason |
| 5 | `expired` | the pairing alone: no code entered within the window |
| 6 | `unknown` | the connection ended after the console may have acted, and the Pair page says which |

The pairing takes three steps on the box, so that no command of this repository runs as
root on what the network sent: `request` runs as root and reads nothing, and `adopt`,
which reads the answer, runs unprivileged and never opens the key (the brief of
2026-11-27, child 6). `gate-con request` and `gate-con adopt` stand as built for the
loop's install, which enrolls gate-con, and the pairing runs neither:
1. **`admin-con request`**, as root. In: `--key-file`, the path of the connector's key
   file, which must not exist, and `--group`, the connector's group by name. Out: that
   file created new, never through a link, any access list it inherited from its
   folder's default removed and its group and mode 0640 set, each by descriptor and
   before the first key byte is written, a list still found after the removal refusing
   as the command's fault, holding the new key's PKCS #8 PEM alone, under
   section 8's trust rule; and a `request` line carrying the certificate request. A
   failure after the create removes the file. No dial.
2. **`admin-con pair`**, under an unprivileged account the image names. In: the
   console's address and port, admin-con's request, the survey's report (`--report`,
   required, sent at the stage `pairing`), a file read before any dial and refused as
   `usage` where it is not one JSON object within 64 KiB, the file the answer is written
   to,
   which must not exist, and the box's name in section 2.12's grammar. **An appliance
   always passes the box's name**, since every appliance boots with the same host name,
   and the setup script asks it of the operator. The default, the machine's own name,
   serves a host. While it waits: one `waiting` line with `code`, `fingerprint` and
   `expires_in_secs`, and no server name, which the box learns only from the answer at
   the exchange's step 4. Out, one line of these:
   - `paired` (0), with `agent`, `agent_id` and `box`, the answer written
   - `refused` (4), with `reason`: `busy`, `box_and_name_live`, `setup_closed`,
     `request_refused`, `frame_refused`, `no_report`, `report_refused`,
     `format_refused` or `code_missed`, the last when the operator's third miss on New agent closed the
     connection, so the setup script dials anew
   - `expired` (5), the window past with no code entered
   - `unreachable` (3), with the address it dialed
   - `unknown` (6), the connection ended after the answer was written and before the
     console's last word, with `admin`, the fingerprint of the answer's certificate,
     which the setup script shows beside the Pair page's (above)
3. **`admin-con adopt`**, under an unprivileged account that reads no key file. In:
   `--request`, the file holding step 1's `request` line, `--answer`, `--key-file`, the
   path the config names, which `adopt` never opens and which need not exist where it
   runs, and `--out`, the config to write, which must not exist. It checks that the
   answer's certificate for its plane carries the request's public half in its own
   public-key field, found by walking the certificate's structure and never by a search
   of its bytes, so a copy of the key in an extension is not the certificate's key, and verifies
   under the authority the answer carries, whose fingerprint is the one `pair` printed,
   and then writes `--out` new, never through a link, at 0644, holding certificates and
   paths alone: the members `register` writes and `key_file`, so the connector's unit
   reads it unchanged once installed (section 8.1). Out: `adopted` (0), or `refused` (4)
   with its reason, `key_mismatch` or `not_signed`, and nothing written; a relative
   `--key-file`, a request line that is not one, an `--out` that stands, and an answer
   carrying no certificate for the plane are `usage`, and nothing is written. **Each
   plane's answer names its own certificate alone** (the Planner's decision of
   2026-12-01 for the operator contract): a pairing's answer carries `admin` and no
   `gate`, and the loop install's carries `gate` and no `admin`, so `adopt` refuses as
   `usage` an answer that lacks its plane's certificate or names the other's. `adopt`
   reads the answer within 64 KiB, the bound of the frame that carries the gate plane's
   (below). The loop's carry, child 5, built the gate plane's half (section 7.4).

**A fixed root program of the appliance installs `adopt`'s output as the connector's
config**, root's, of the connector's group, at 0640, in the connector's part of the
agent's folder of settings, with the service's access-list entry granting read where the
layout lays one (the brief of 2026-11-27's list for the other repository). Its name, its
arguments and where each file stands are the appliance's; this repository's part is
section 8's trust rule, which refuses any other shape at the connector's start, and the
key file's path, which `request` was given and `adopt` names.

**The steps after `paired` are the appliance's setup script's**, on the operator's ruling
of 2026-11-23 that one interactive script finishes setup and ends in pairing: it runs
`adopt` and the install of its output. The report has crossed with the pairing
itself, and `setup report` (section 8.3) sends a report run again, which replaces the
row (section 6.2). Weaver Web's pages wait on none of these
steps, and the box commands keep their arguments and printed lines (the Planner's ruling
of 2026-11-24 on the plan).

The box facts admin-con's config needs are added by the image's install, as for a
registered agent, and gate-con's by the loop's install. **The pairing changes nothing in the units** (section 8.1), since
`adopt` writes the config each unit reads.

**A new image for an agent that stands replaces the row's box**, on the operator's
ruling of 2026-11-15 that a new image is a new enrollment and on this document's
election of 2026-11-17 that a row's box changes through this write alone (section 2.12).
The keys and certificates stand on the root disk and the agent's state drive, its folder
and its save points, carries over, so the new image runs `request` and `pair` as a new
box does. New agent names the agent that stands, and the Pair page asks whether to
replace its box, saying that the old box's credentials end. After the fingerprint and
the code, one audited write in section 2.13's order, its action `replace box`, does what
`rotate` does as built, with the box changed: the old box's live credentials revoked and
their connections closed, the new box's admin-con certificate signed for the same `ag-`,
its gate plane not enrolled until the loop's install, and the row's box set to the new
box's claim. The row is not retired, since a retired row
never lives again and the agent stays one agent. The old box's certificates are refused
from then on at admission, as a revoked credential is. The agent's record and its
deployment tuples stay one agent's, and the new image's version is recorded as a new
deployment tuple at Confirm (section 6.2).

**What crosses after the pairing**, on the operator's rulings of 2026-11-16 (setup
pages) and their addendum. The survey the image ships runs locally, and `admin-con setup
report` hands its report across the paired link (section 8.3). The operator's SSH public
keys cross the paired link to the box, since the operator's SSH door takes them. The console holds the keys as a
console setting, public halves and no secret, and the appliance's setup script fetches
them with `admin-con setup describe` (sections 6.2 and 8.3). **The operator lays the
disks before pairing, with the setup script's help**, on the operator's rulings of
2026-11-23 and 2026-11-24. The appliance comes with no state disk and no models disk,
"it just comes with itself" (the operator's words of 2026-11-24): the operator adds both
in the hypervisor, sized to their need, a state disk of at least 10 GiB and a models
disk at least 10 GB larger than the model, each mounted at the place the setup script
set, its default preset and another typed where the operator chooses: "The two mount
paths are hard coded nowhere. One value, set once by the script, read by everything
else." (the operator's words of 2026-11-25). The console
shows no command for it, lists and formats no disk, and tells the appliance nothing
about its disks (section 6.2). **The drive setup has no replacement case**, on the
operator's ruling of 2026-11-24: what happens to a disk that already holds data is
decided by the person at the console, and a state disk kept from another agent makes a
new agent with that agent's state disk. **The setup script as built on 2026-11-24**
lists the disks before pairing and asks for the state disk first, then the models disk.
For a disk that holds a filesystem or partitions it says what the disk holds and asks
"Type erase to erase it, keep to keep what it holds, or back to choose again:". It takes
keep only for a disk that holds ext4 or XFS, and as the state disk only where the disk
holds an agent's folder ("This disk holds no agent's folder, so it cannot be kept as the
state disk."). Before an erase it names the agent whose folder the disk holds ("This
disk holds the folder of the agent <name>." and "Erasing removes everything that agent
keeps on it."), then asks for the disk's name, and another name changes nothing ("That
is not this disk's name, so nothing was changed."). It formats an empty disk after the
same entry of its name. It refuses the state disk as the models disk, for every
appliance ("That disk is already the state disk."), and a state disk under 10 GiB. After
pairing it reads `setup describe` for the agent's name and the SSH keys, and nothing in
the drive setup reads `replacement`. It does not refuse to erase a disk whose filesystem
it cannot read, where it names no agent and the erase still takes the word erase and the
disk's name, and it does not check after pairing that a kept state disk's folder is the
paired agent's. `setup describe` answers the models drive's need, and the box pulls the
model from the console's cache over TLS when the background download finishes (section
8.3). The connectors dial the console on every boot and redial a dropped link, and load
and unload do not drop them. Every root act runs on the machine at a screen the operator
is sitting at, so admin's grant does not grow, and from pairing onward the console's
whole reach is its two connectors.

**The setup connection's two asks are this document's election of 2026-11-17** (section
8.3): `setup describe` answers the agent, whether its pairing was a replacement, its
models, the models drive's need, the SSH
public keys and, once Confirm stands, the members the agent is laid from, and `setup
report` carries the survey's report. Both are built, `link::box_commands` on the box
and the listener's setup admission over `store::setup_ask`. As built, the link carries frames
of one line bounded at 4 MiB (`link::frames::LINE_BOUND`), and no frame names a pull of
the model. Which connection carries the pull, its frame and its bounds are section 10's,
an interface the image or WeaverAgent has to meet (`weaver-web-PRD` section 8).

**A second live holder.** The operator ruled on 2026-11-14 that the console refuses a
second live holder of a certificate it issued, and the charter carries it
(`weaver-web-PRD` section 10.2). As built, a second connection on a credential that is
connected is refused rather than replacing the first, as a line of the server's log
(section 8), and it raises no alert, never having been admitted (section 2.14).

**A clone, as a note and nothing more**, on the operator's ruling of 2026-11-15. A
machine cloned after its enrollment holds the same keys, so it can take one plane while
the original holds the other, and the row then reads present (section 8). A clone of an
operator's own box is that operator's agent twice, and this document builds nothing to
tell the two apart.

**The link's one unauthenticated surface.** The ruling makes an appliance's enrollment
connection the link's one unauthenticated surface, in the operator's wording of
2026-11-15 (`weaver-web-PRD` section 10.3), and this document names it as one: the one
connection the link port admits before its party is known. **Two pages of the browser's
listener answer before a session exists**, the sign-in page and a person's enrollment
page, each to its own proof (section 2.13). The representation is this document's
election above, an exchange that presents no client certificate, told apart at the link
port by the protocol its ClientHello offers. The posture is the charter's
(`weaver-web-PRD` section 10.3).

### 8.3 What the console serves an appliance

The requirements are the charter's, `weaver-web-PRD` sections 10.4 to 10.6, on the
operator's rulings of 2026-11-14 and 2026-11-15 and the operator's rulings of 2026-11-16
(setup pages). This section says what the built code holds beside each and what is open.

**The model store.** On the operator's rulings of 2026-11-16 (setup pages) the console
pulls models from Hugging Face alone, a local source and the other sources being later,
through the operator's Hugging Face account, connected once as a console setting before
New agent with a read-only or a read-write token. A pull records the repository,
the commit, every file's SHA-256 and size, one per part for a split model, the account
that pulled and the time. Each download goes through the commit and never through a
branch name, and the console hashes each file after download and compares. The pulled
model is kept in the console's cache inside the Weaver Web install and reused from
there. On a host the console's models directory is the user's Hugging Face cache, and on
the addendum to the operator's rulings of 2026-11-16 (setup pages) the console is the
only account that talks to Hugging Face and the only writer of that directory. Agents on
that machine read the model in place, read-only, through a group, since several agents
may share one model, and never copy it. Where the console stands on another machine, the
model crosses over TLS from the console, never from Hugging Face, as on an appliance.
**The console's side is built** (section 2.15): the account, its token sealed as the
stated exception to the digest rule, the pull a pick starts in the background, its
record, the hash after download with the rename only on a match, and the cache in
Hugging Face's layout. **The appliance contacts no model source**, on the operator's
word of 2026-11-18: every model and adapter byte on it comes from Weaver Web's verified
cache over the setup connection, so it holds no source's token and dials no host but
the console it was paired to. **Weaver Web moves the model to the appliance**, on the
operator's rulings of 2026-11-18 (the model to the appliance): the console serves each
file of the picks from its cache to `admin-con setup pull` (below), which checks each
against `describe`'s SHA-256. The link carries frames of one line bounded at 4 MiB
(`link::frames::LINE_BOUND`), so a file crosses as raw bytes after one `serving` line
and never as frames. The charter gives the network outside the agent's edge to the two
connectors and to nothing else (`weaver-web-PRD` section 3.0), and admin-con is one, so
the sentence stands. Whether a pulled model is an artifact of section 2.3 is section
10's. The console never writes to Hugging Face except on an explicit push in Train, on
the same rulings.

**The setup connection**, on this document's election of 2026-11-17, is `admin-con
setup`, a one-shot mode of admin-con under its own account, reading its own config. It
dials with the admin plane's credential and a hello naming the setup purpose, and the
listener admits it under every rule of a plane connection whose credential is live
(section 8), with one difference: it serves the setup asks alone, opens no trace door,
asks no `show` and counts for nothing in presence. **One live connection per credential
holds**, so while admin-con's service holds its connection a setup ask is refused
`already_connected` (4), **with one exception, the ticketed pull** (below; the operator's
ruling of 2026-11-29): a connection presenting a live ticket of a transfer is admitted
beside the live admin connection, serves one file and counts for nothing in presence. The appliance's setup script enables the connectors' services at
the setup's end, and stops admin-con's service before a rerun and starts it after. A
loaded agent keeps running while admin-con is stopped, since admin-con is a conduit
(section 2.14). The setup an ask serves is the one the row's pairing linked (section
6.2), and an ask on a row no setup links is refused `no_setup`. **One deadline, made
when the connection is accepted, spans the register's lookup, the ask's admission and
the store's answer**, at the silence bound or 20 seconds, whichever is shorter. The box
writes its frame once its handshake completes, so the handshake and the lookup spend
its own bound, and the deadline is made no later than the frame arrives. The box gives
an ask up 30 seconds from its dial and keeps 10 of them for its dial and its read of
the answer (`SETUP_ANSWER_SECS`, `SETUP_ANSWER_MARGIN_SECS`, `ASK_SECS`). An ask not
answered by then, or whose lookup fails, is refused `store_unavailable` and lets the
credential's claim go, so the box hears the refusal within its own bound and its next
ask meets no `already_connected`.
Its lines and exit statuses are section 8.2's.
**The hello naming the setup purpose is the `setup` frame**,
the connection's first, carrying the agent's name, the plane and the ask itself. The
listener answers it with one `described`, `accepted`, `serving` or `refusal` frame and
closes, a `serving` frame followed by a file's raw bytes before the close, and a `setup`
frame after a hello is refused as malformed. **The three asks run with the admin
connector's group as their effective group**: they read admin-con's config and key
under section 8's trust rule, as admin-con does, so they run as admin-con's own account
or with that group named for the run, and run with root's group they are refused, the
refusal naming the file's group and the effective group found and adding that these
commands run with the admin connector's group (the review of child 6, 2026-11-27). It
makes three asks:
- **`admin-con setup describe`.** In: its config alone. Out: one `described` line (0)
  with these members:
  - `agent` and `agent_id`, the register row's name and identity
  - `replacement`, `true` where the setup's pairing was the replace-box write (section
    8.2) and `false` where it wrote a new row. The drive setup does not read it, since it
    has no replacement case (the operator's ruling of 2026-11-24, section 8.2)
  - `models`, absent until the models page's first pick, then one entry per role the
    setup holds, `decoder` and, where one is picked, `adapter`, each with `repository`,
    `commit`, `artifact` (the path of the choice's first part, or of the adapter's one
    file), `files` (each with `path`, `blob`, `bytes` and `sha256`) and `pull`
    (`running`, `verified` or `failed`, the console's own download)
  - `bytes`, the models drive's need: the bytes of the picks' distinct blobs, a blob two
    paths share counted once
  - `laying`, absent until Confirm, then the members the agent is laid from, read from
    the confirmed tuple (section 6.2): `tuple`, its `dt-` identity, `artifact`,
    `adapter` (`artifact`, `sha256`, `base_blake3` and `scale`) where the tuple holds
    one and absent where it holds none, `devices`, `context_capacity` and
    `turn_context`
  - `ssh_keys`, always an empty list: the appliance ships with SSH off, so no SSH
    key goes down (the Planner's brief of 2026-11-28, part 5). The member stands, each
    entry's shape a key and its fingerprint in OpenSSH's SHA256 form, so a reader
    written to it still reads the answer
- **`admin-con setup report --stage pairing`.** In: the survey's report on standard
  input, the setup script having run the survey locally. The script's first report
  crosses with the pairing (section 8.2); this command sends a report run again after
  it, which replaces the row. `--stage` takes `pairing` alone, the one stage of
  `weaver-survey/2`, and version 1's `drives` is `usage` (2) before any dial, as is the
  removed `pair --drives-report`. Out: `accepted` (0),
  or `refused` (4) with a reason such as `too_large`. A report past 64 KiB is refused
  `too_large` by admin-con before any dial, and by the listener again for a client that
  skips that check, and an input that is not one JSON object is `usage` (2). **The stage
  is the command's argument**, so the console reads nothing of the image's format: admin-con checks that
  its input is one JSON object within 64 KiB and parses nothing more, and the console
  keeps it verbatim on the setup, the latest, with the time it arrived. A
  report for a confirmed setup is refused `setup_closed`, since a confirmed setup never
  changes (section 6.2).
- **`admin-con setup pull --config <file> --into <dir>`**, on the operator's rulings of
  2026-11-18 (the model to the appliance): admin-con is the puller, under the same
  account and config as `describe` and `report`, over the setup connection as built,
  with no ALPN of its own. In: its config and `--into`, an absolute directory that
  stands and is not a link, into which the setup script passes its own models mount.
  `--into` names a place with no `..` component: one named through `..` is refused as
  usage, with that reason, before the config is read, since the place is reached by a
  walk that never follows a link and never climbs (#276's review).
  Out, through section 8.2's printer, one `file` line per path of the picks, with its
  `path`, its `size`, the bytes `sent` this run for its blob (0 for a second path of a
  blob already counted), its `sha256` and its `result`: `present`, `pulled`,
  `mismatch`, `refused`, `unreachable` or `failed`. Then one line for the whole:
  - `pulled` (0), naming the `files`, those `present` and those `pulled`, and the bytes
    `sent`, only where every file stands and matches its SHA-256
  - `refused` (4) with the console's reason: `not_verified` is the one a script waits
    on, and `cache_fault` one it stops on
  - `unreachable` (3), where the first dial reaches no console
  - `fault` (1), for a digest mismatch, a models directory short of room, a spent retry,
    or a blob standing under `--into` with other bytes
  - `usage` (2), for `--into` or the config

  A rerun is the resume. The command runs the six steps below.

**Every path `describe` answers is under the models mount, in Hugging Face's layout**
(`models--<owner>--<name>/snapshots/<commit>/<file>`, a relative link to the blob), the
layout of the console's cache (section 2.15). The mount is the box's, so no mount enters
the answer, and the setup script joins its own mount to each path and passes it to
`setup pull` as `--into`. Where `models` is absent the script says the model is picked
in Weaver Web first, and where `laying` is
absent it says the setup waits on Confirm and asks again. A laying with no `adapter` is
a base-only load, and the script's passing none of the agent-creation tool's adapter
options there is the image's, a sentence in `toddwbucy/WeaverTools#39`. A rerun asks
again. **The survey's format is the image's**,
since its survey script produces it: `weaver-survey/2`, stated in the suite repository's
`docs/profiles/weaver-survey-format.md`, read from draft pull request 57 of
`toddwbucy/WeaverTools` at `1415dea092d53f5bee2cb85bbd704fbb63e4f057`, the document's
sha256 `a4d45bd3e4c7080c00e6721fe0899ab11d0c65f09ffa9720d202c8912f3abefe`. Version 1,
merged by `toddwbucy/WeaverTools#37`, is refused by its version's name (that document's
section 7). **What follows the laying**, whether the agent starts at once, at boot or at
the console's Start, is section 10's, in a cell that cites the operator's answers of
2026-11-16 on `toddwbucy/WeaverAgent#579` and names the four passages that bear on it.

**What `pull` serves.** Only a blob that a pick of the setup the asking row's pairing
linked names, from a pull row `verified`. The box names the blob's identity, and the
console compares it with the picks' file rows and opens the cache file from the row's
repository and blob identity (`Cache::open`), so nothing from the link becomes a path,
as nothing from the link enters a privileged command (section 7.2). The file is opened
without following a link and must be a regular file whose length is the row's bytes.
The setup frame's ask is `pull` with `blob` and `offset`, and the console answers with
one `serving` line naming the blob, its bytes and the offset, then writes the file's
raw bytes from the offset to its end and closes. The connection's writer takes the
transfer only once its frames end, so no frame lands inside a file's bytes, and the box
reads them past the line and never as frames. Beside the setup ask's own refusals, a
pull is refused `not_verified` where the pick's pull is queued, running, failed or cancelled,
`not_picked` where the blob is none of the linked setup's picks', another box's setup
or a dropped pick among them, `busy` past the bound on transfers, and `cache_fault`
where the server holds no cache or the cache file fails its checks. A blob out of its
shape, 40 or 64 lower-case hexadecimal digits, and an offset past the file's bytes are
`malformed`. **One file crosses per connection**, so the credential's claim is let go
between files and a retry is a fresh dial. The pull serves an open setup and a confirmed
one alike, as `describe` does, so a box whose models directory is replaced asks again.
These are this document's election of 2026-11-18.

**A `cache_fault` tells the box neither to wait nor to retry**, since the fault is the
console's and no rerun clears it. The console logs it, naming the agent, the blob and
the cause. On an open setup the operator repairs the cache by picking the choice again
on the models page, which asks a new pull that finds each blob hashing to its SHA-256
and fetches the one that does not (section 2.15), and the box's next `setup pull` is
served once that pull is verified. A confirmed setup takes no pick (section 6.2), so its
own pages offer no repair. A pick of the same files on an open setup repairs it, since
the cache is shared by blob, and a repair of a confirmed setup's own is section 10's.

**The pull's bounds.** The setup's one deadline reaches the `serving` line, the cache
file's open included: an open held past it, as a stalled models disk holds it, is
refused `store_unavailable`, which the box retries, and the claim and the transfer's
permit go at the refusal. **An open holds a permit of its own**, one of four, until its
blocking read of the disk returns, since a timed-out open is not cancelled; an ask that
finds none free is refused `busy` at once and starts no open, so a stalled disk cannot
pile opens past the bound. **The `serving` line itself is written by that deadline**:
it rides the transfer to the connection's writer, the frame channel closed, and the
deadline is read before the line's write is polled, so a line not written by then is not
written, the connection ending without it, even where the writer first runs past it.
A line the deadline cuts partway through a write is followed by the connection's end,
so the box reads no whole line and takes it as a setback, as it takes a connection that
ended.
The silence bound governs each chunk of the bytes behind it, **its read of the cache file
and its write alike**: a read runs in a blocking thread holding one of four read permits
until it returns, and a read past the bound ends the transfer, its claim and its
transfer permit going then, while its thread keeps its read permit. **One deadline, the
silence bound from each chunk's start, covers its read permit's wait, its read, its
write and, after the last chunk, the flush** (#258's fourth review), since the box gives
a stream up after a stall of its own 60 seconds and its retry would meet the claim
still held: two bounds in a row, a read's and then a write's, would let the box hear
nothing for nearly two. One bound from the chunk's start still runs a little past the
box's own stall where the two are equal, since the box counts from the last byte it
read: its retry may then meet the claim once, `already_connected`, a setback it retries
on its backoff. A healthy transfer waits out a read that returns late within
the deadline, and one that finds every permit held by stalled reads past it ends;
stalled reads cannot pile up. **The first read's permit is
taken before the `serving` line**, so where stalled reads hold all four the ask is
refused `busy`, which the box retries, and is never sent a line it would wait a bound
behind. No deadline covers the whole file. **A credential's close is watched from the
ask's claim**: a revoke while the store's approval or the cache's open is pending answers
the ask `not_live` then, and the close is read again before the `serving` line is handed
to the connection's writer, so a credential closed by then is sent neither the line nor a
byte; a close after the hand-over ends the transfer at once, its writer aborted, so at
most the line and the chunk being written reach the box, which never sees the digest
match on a cut transfer. **A revoke, rotate or retire of the credential ends its pull
in flight**, as it closes a live connection, since a pull can run for hours: the setup
connection's claim holds the credential's fingerprint and a close signal, the listener's
close of that fingerprint signals it, and the transfer's writer is aborted and its permit
freed (the Planner's decision of 2026-11-29 on `toddwbucy/WeaverWeb#258`'s review). **The
register is the word and the notification only the prompt**: an ordinary notification
closes the credential it names and sweeps nothing, while the listener's sweep, which runs
once its revocation channel stands again after a loss, signals a setup connection whose
credential is no longer live on its row as it closes a live connection, so a revoke whose
notification was lost while the channel was down still ends the pull. **A row the sweep
cannot read is read again**, at a backoff from one second doubling to thirty, for as long
as the connection it would judge stands on the same fingerprint, and the connection is
closed only on a read that finds its credential no longer live. A read the register does
not answer within ten seconds is one it could not read. One worker reads them, from the
backoff's first step again when a sweep adds a row. A row stays waiting until it is
settled, and the worker's end, a panic included, starts another where rows still wait,
at the backoff the ended worker had reached, so a worker that ends at every pass still
backs off.
**The sweep runs on a task of its own**, after the re-subscription, so the channel's
loop never waits on it and a notification arriving during a sweep closes its credential
at once. One sweep runs at a time: a loss of the channel during a sweep makes it run
once more after, the losses coalescing; a sweep's end, a panic included, starts another
where one was asked meanwhile. **A sweep's look for an ask and its hand-over are made
under the lock every ask takes** (#258's fourth review), so an ask either leaves the
running sweep the work or starts the one task the lock then holds, and no sweep runs
without the handle the stop finds. **The listener's stop aborts its workers with its other
tasks, before the lock goes**: the sweep, the retry worker and the teardowns'
reconciliation each start under one lock and none once the stop has marked it, so none
runs or starts after the stop. A revoke that lands between the hello's lookup and the claim finds no
claim to close, and needs none: every setup ask re-reads its credential, live on its row,
in its own transaction after the claim is held (the pull's lookup, the describe and the
report alike), and is refused `not_live`. **A ticketed pull ends the same way**: it claims nothing, so the listener holds its
fingerprint and close signal apart from the setup claims, and the revoke's close and the
sweep signal it too. Past it,
each chunk of at most 256 KiB is read and written within its one deadline or the
transfer is dropped, and the file passes through that one buffer, so the console never holds a file
and reads each byte once. At most four transfers run at once across every box
(`TRANSFERS_IN_FLIGHT`). On the box, the ask's 30 seconds reach the `serving` line, and
after it a read that brings no byte within 60 seconds is a stall, as a pull's read is in
section 2.15. **The console records one log line per transfer**, naming the agent, the
blob, the offset, the bytes sent and how it ended. It keeps no store row and draws no
page, since the proof is the box's check of the digest, which the console cannot see.

**The box's six steps**, mirroring a pull's retries in section 2.15. **One run writes
into `--into` at a time**: the command takes an exclusive lock on the directory's own
descriptor before step 1, never waiting for it, and holds it to its end, so it leaves no
file behind; a second run while one holds it exits `fault` saying another pull runs,
having read and written nothing.

1. It asks `describe`. Every pick must be `verified` and every file must carry its
   SHA-256, else it prints `refused` with `not_verified`. Every path is checked as its
   repository's snapshot path at its commit, its part in the snapshot holding no `..`,
   no `.`, no empty component and no control byte, and every blob identity as 64 or 40
   lower-case hexadecimal digits, before any byte. Two paths naming one blob must name
   one size and one SHA-256, and the blob is taken once.
2. Each folder on the way to a blob is opened from the locked directory's own
   descriptor, one at a time and never through a link, before anything there is read,
   and every later act on a name in it (its metadata, an open, an unlink, a rename, a
   snapshot's link) is made relative to the folder so opened, never by its path again.
   So a partial is never read or removed outside `--into`, even where a folder is
   swapped for a link after it was opened; a folder not yet made ends the walk, and
   nothing is made until step 3. A folder made and gone again three times ends the walk
   with a fault naming it. A blob that
   stands under `--into` and hashes to `describe`'s SHA-256 is found and not fetched, and
   its snapshot links are written again. A partial is hashed again from its start.
   **Before a found blob's links are written, and before a partial resumes**, in its
   turn at step 4, it is looked at again: where it stands as the file step 2 hashed
   (its inode, size and times), it is not read again and a partial resumes from the
   offset step 2 found; where it is gone or changed it is found again, as at this step,
   so a partial gone starts at offset zero with a fresh hash, and it is fetched where
   it is not whole after the free space is checked against its bytes and every later
   blob's (#258's fourth review). No link is written to a blob removed while earlier
   files transferred, and no offset is asked that no partial holds. **A blobs folder
   gone since step 3 is made again** before its blob is fetched, the room for what
   lands in it checked first.
3. The free space under `--into` is checked against the bytes left, less what each
   partial holds, before any byte.
4. It asks one `pull` per blob it lacks, its offset the partial's length.
5. It opens `<blob>.incomplete` without following a link and without waiting, so a FIFO
   raced in at its name fails the open, and hashes it as it is written.
   A stall, a cut, or a `busy`, `store_unavailable` or `already_connected` answer is
   retried by offset after 5 seconds times the setbacks so far, and the sixth setback
   fails the command. `already_connected` is a setback here because the console holds a
   setup connection's claim until its writer ends, after the last byte, so this run's own
   describe or last file can still hold it when the next ask arrives; a run beside
   admin-con's own connection is refused at its describe, before any pull, so two admin
   sessions still never stand at once.
6. Only a SHA-256 match renames the partial to its blob. An empty blob's partial is made
   empty, since no byte crosses for it. Each snapshot's relative link is then written
   under a random name and renamed over its place. A mismatch removes the partial and
   fails, saying so, or, where the removal fails, names the partial that remains and
   why. **A mismatch keeps its precedence**: a later blob's refusal or an unreachable
   console ends the run `fault` naming the mismatch, never `refused`.

**The box never removes a file it did not write**, so a changed pick's old blobs stay
and the free-space check names the need, and a blob standing with other bytes fails the
command and is left as it is. A partial longer than its blob is the command's own and is
removed. It never follows a link at a blob's or a partial's name, never writes outside
`--into` and never runs anything privileged.

**The transfer at Confirm** (the operator's ruling of 2026-11-29: "on the ticketed side
connection, yes confirmed"; Confirm's order is section 6.2's). admin-con's service
copies the picks' files onto the models disk when Confirm asks, over the admin link it
already holds, so Weaver Web still calls no appliance, and the operator runs nothing at
the appliance's console.

- **`models_dir`**, an absolute path in admin-con's config, names the models place the
  operator chose at the appliance. The appliance's kit writes it. admin-con's config
  ignores a key it does not know, so a config naming it may meet an older admin-con. At
  each hello admin-con checks the place, so a place the kit hands over later is offered
  at the next: it stands, it is a directory, it is reached without following a link at
  any component of its path, the last one classified from that walk with or without a
  trailing slash, and admin-con's own user owns it. The transfer's lock and
  every name it writes are reached from the descriptor that walk opened. Where all hold, its hello's capabilities carry
  `transfer`. Otherwise they do not, and the hello's `no_transfer` member says why in one
  word: `not_configured` (none named, a path that is not absolute, or one with a `..`
  component, which names no place a walk that never climbs reaches), `missing`,
  `not_a_directory`, `a_link` or `not_own`. admin-con never refuses to start over the
  place, and checks it again when a transfer is asked.
- **The `transfer` frame**, the server's ask on the admin connection: the transfer's
  identity in its member `transfer`, a `ticket` and the plan, the same `described` that
  `setup describe` answers. The server sends it only where the connection's hello
  carried `transfer`, and only one per agent at a time. Its first record, the person's
  Confirm, is committed before the frame (section 2.13).
- **The ticket** is 32 random bytes, sent as 64 lower-case hexadecimal digits in the
  frame alone. The server keeps only its SHA-256, in memory, and compares a presented
  ticket by that digest; the ticket is never in the store, a log line or the audit. It is
  bound to the agent's row, the setup and that transfer, and names exactly the plan's
  blobs. It ends when the transfer ends, when the admin connection that carried it ends
  (a revocation, rotation or retirement closes that connection), or after
  `TRANSFER_BOUND` (24 hours), when a task of the listener's ends the row `ended` and
  tells the waiting Confirm. No transfer is asked of a connection whose teardown has
  begun: the teardown marks its live entry under the live map's lock before it takes
  the transfer's loss, and an ask refuses a marked entry as not connected, so no
  transfer is bound to a connection whose loss was already taken. A ticketed pull still meets the credential's check, so a
  revoked row's ticket admits nothing even before its connection's end is read.
- **The ticketed pull**: admin-con dials one connection per file with the admin plane's
  credential. Its `setup` frame's ask is `ticketed_pull`, with the `ticket`, the `blob`
  and the `offset`. The listener admits it beside the live admin connection only where
  the credential is live and the ticket is live, of that row, and names that blob.
  Otherwise it is refused: `no_ticket` for a ticket unknown, ended or another row's, and
  `not_picked` for a blob outside the ticket's plan. Admitted, it is answered exactly as
  `pull` is, a `serving` line and the raw bytes, under the same bounds and
  `TRANSFERS_IN_FLIGHT`. It never displaces the live connection, opens no door, asks no
  `show`, and counts for nothing in presence. Large files never cross as frames, so the
  trace relay and the verbs on the admin connection are never held behind them.
- **Progress**: admin-con sends `transfer_progress` at most once a second, naming each
  file's blob, its bytes and the bytes written. The listener keeps the latest in memory
  for the page, and never in the store. admin-con's ticker ends with its transfer,
  whether the transfer ends or is stopped with its connection, so no sender of the
  connection's write path outlives it and the connection's close waits on nothing.
- **The end**: admin-con sends `transfer_done` once, with the outcome, `done` or
  `failed`, a reason where it failed, and one entry per path of the plan: its path, blob,
  bytes, SHA-256 and result (`found`, `pulled` or `failed`, with its reason). The
  listener lands the transfer's row and its file rows in the store (migration `0039`),
  ends the ticket and answers the waiting Confirm. **The server never takes the box's
  word for `done`**: the listener keeps the plan it sent with the running transfer, and
  `done` lands only where every entry is `found` or `pulled` and the entries cover the
  plan exactly, each path of the plan named once with the plan's blob, size and SHA-256.
  A short list, a path outside the plan, a path named twice or a file not the plan's
  lands `failed`, naming the path.
- **The box's steps** are the six of `setup pull` below, as a library both share, into
  `models_dir`: a blob that stands and matches is `found` and moves no byte, a partial is
  resumed from its length, the free space is checked first, the bytes are hashed while
  written, and the partial is renamed only on a match. Each file is asked on a ticketed
  pull of its own. A path whose blob fails is reported `failed` with its reason and the
  rest go on, except that a ticket refused `no_ticket` or a credential `not_live`, or a
  console unreachable, ends the asking, each path left reported `failed` "not attempted".
  One transfer runs at a time: a second `transfer` frame while one runs is answered at
  once with `transfer_done` `failed`. A transfer ends with the admin connection that
  carried it, its task stopped where it stands, and an orderly stop of admin-con ends it
  the same way; either keeps its partials for the next.
- **Modes**: the transfer makes each partial 0600 while it is written and sets it 0644
  before its rename, and makes each folder 0700 and sets it 0755 once it stands, whatever
  admin-con's umask, so the agent's account reads them and reads no file half written. A file that stands and matches with another mode is set 0644 and reported
  `found`, never sent again.
- **The verified blobs are remembered** by path, size, inode, modification time and
  SHA-256, in a hidden file in the models place itself (`.weaver-verified`), so it
  travels with the disk and a later Confirm reads nothing of a blob that has not changed.
  A blob whose size, inode or modification time differs is hashed again.
- **Names outside the plan are left alone**, `lost+found` at a disk's root among them.
  The box never removes a file it did not write.

`admin-con setup pull` stays as the manual way to place the model, for a box whose
admin-con service is down or predates the transfer. Confirm writes the tuple only through
a transfer, which finds a file so placed in the models directory and moves no byte of it.

**What the appliance's side waits on.** None of it gates this repository's code. The
first appliance's pull and its load wait on three asks upstream:

- what runs the copy on an appliance, and when: ruled on 2026-11-29, Confirm runs the
  transfer above, and the setup script's pull and its pause of admin-con's link go once
  the transfer is installed on both sides, the kit writing `models_dir` and handing the
  place to admin-con's user (`toddwbucy/WeaverTools#39`)
- which account owns the models mount's tree, so that admin-con's account writes it
  during the pull and the agent's account reads it after (`toddwbucy/WeaverAgent#615`)
- whether admin's `load` and the harness's admit read an artifact named through a
  snapshot link to a blob on the same mount (`toddwbucy/WeaverAgent#616`)

**The pages read the survey's report through one reader** (`src/survey.rs`), which
takes a report only as `weaver-survey/2` and refuses the whole report for any cause of
the format's section 3, its twelve, so no member of a refused report is read and the
report stays kept verbatim. A version 1 report is refused under cause 4, its detail
naming the version read and the version taken. Six of the format's rules bear on how
the reader is built:

- **A member name given twice in one object, at any depth**, refuses the report, since
  parsers differ on which one wins. The reader sees every object's names as it reads
  them, never through a parsed value that keeps one of the two.
- **An integer is judged by its written form**: one written with a minus sign (`-0`
  included), a fraction part (`1.0` included) or an exponent, or above 2^53 - 1, is
  refused, whatever value a parser would give it.
- **Refusal 10 applies as written**: `drives` is exactly `state` then `models`, each
  `mount_point` the place the operator chose, in the one spelling of the format's
  section 1.1, the two different and neither inside the other, judged part by part, so
  `/mnt/weaverx` is not inside `/mnt/weaver`. No place is a constant of the reader: the
  code names none, and the places stand in the tests and the two fixtures alone. A
  real machine's paths, names and readings stay out of the repository.
- **An address has one spelling** (the format's section 1.1, refusal 12): the reader
  parses each plane's address and writes it again, IPv4 as four decimal numbers with no
  leading zero and IPv6 as RFC 5952 writes it, and refuses one whose bytes differ, one
  with a zone, and one of the five refused kinds (unspecified, link-local, multicast,
  the limited broadcast, IPv4 written as IPv6); a loopback address reads. A prefix
  length is 1 to 32 or 1 to 128 by the address's family. `separate` is refused where
  the two addresses are equal or either lies in the other's network, the address with
  every bit past its prefix length cleared; `shared` is checked for none of it.
- **The card addresses ascend by number** and `taken`'s seconds run to 59: the domain,
  bus, device and function are compared as numbers, so a domain of four hex digits
  comes before one of five, and a leap second, `60`, is refused under cause 8.
- **A member the reader does not know is kept and ignored, at any depth**, so an
  optional member a later survey adds within one version refuses nothing, whatever its
  value. The reader holds each number by its written form, computing a value for digits
  alone, so a number past any float's range refuses nothing. A string's lone surrogate
  escape, which RFC 8259's grammar admits, is held as U+FFFD, which no string of section
  1 admits, and two names are one name where their UTF-16 code units are. Nesting past
  127 arrays and objects is refused under cause 1, the bound `serde_json`'s parser keeps
  and RFC 8259 lets a parser set, this document's election of 2026-11-17, since section
  1's members nest three deep. A `format` naming another version is refused.

**A refusal's detail** says where the reader met the cause, for the console's log and
never a page, this document's election of 2026-11-17. A value the report chose is quoted
cut to its first 64 bytes (`QUOTE_BOUND`), at a character's boundary, each byte outside
printable ASCII and the backslash written `\xNN` as the box's printer writes a reason,
and the value's length is named where it was cut. A value reaching a log or a terminal
then moves no cursor and carries no more of the report than finds it.

**A refused report is logged once, at its arrival**, this document's election of
2026-11-17: one warning naming the setup, the stage, the cause's number and the detail.
The reader runs on the report after its write commits, so neither the reading nor the
line can change the write or its answer. A report the reader reads logs nothing, and a
page's read of the kept reports logs nothing.

**The image download.** Where images are published for the console to find, and where
their published hashes come from, are section 10's.

**The storage report.** **A load whose models mount is not a separate filesystem is
refused**, on the operator's ruling of 2026-11-15, **and so is a load whose state mount
is not one**, the state mount being required for every agent at a minimum of 10 GiB on
the operator's rulings of 2026-11-16 (setup pages), which supersede the ruling of
2026-11-15 that required it only where the declaration elects state (`weaver-web-PRD`
section 10.4). The appliance's setup script, which the operator runs by one command at the
appliance's console (section 8.2), lists the disks the operator added and keeps, erases or
formats each as the person at the console chooses, and mounts them, with no replacement
case (section 8.2). The operator lays the disks so before pairing (the operator's
rulings of 2026-11-23 and 2026-11-24). The console attaches and mounts nothing. The
directories page shows the directories as the box mounted them, from the report
(`setup report`, above), with section 6.2's judgments. A host install
points at a state directory and a models directory and attaches and formats nothing, on
the addendum to the same rulings, and the directories page's host form, marked unbuilt,
shows the directories the operator named with free space against the need. A host's
models directory defaults to that user's default Hugging Face cache, so models already
pulled there are found, and the host form shows the command granting the console's
account read-write there and a models group read. A host's load check, on the operator's
word of 2026-11-16, asks that both directories exist, the state directory be writable
with at least 10 GiB free and the models directory be readable, and asks no separate
disk. On the addendum to the operator's rulings of 2026-11-16 (setup pages) the agent is
a real account on the box, its home on the state drive. **The agent's own account takes
its name**, on the operator's word of 2026-11-16, named from `weaver-<name>`, and the
appliance's setup script lays it right after the pairing, once the name returns, with
the agent's folder of per-agent files, on the operator's words of 2026-11-25 and his
ruling of 2026-11-26; the connectors' two accounts are the image's (section 6.2). On the state drive each agent has a directory of its own under the state
mount, named for it, which holds the agent's folder and its home side by side, and a
host lays the same under its state directory. **The trace is never written to the
agent's state or anywhere the agent can reach**, on the operator's word of 2026-11-17:
it goes to Weaver Web, which stores it outside the agent's reach, so nothing on the
state drive holds it beside the agent's state or save points (section 10). Every
account's name and every path are the image's and WeaverAgent's, this section repeating
section 6.2's naming without owning it, and none enters this repository
(`weaver-web-PRD` section 10.4). The refusal is admin's, since load is admin's verb, so
the representation this document holds is admin's answer to `load`, which renders as it
came, as every refusal does (section 7.2). The report of the sizes reaches the console
through admin-con, the console's one reach into an appliance, so its carrier at the
box's seam is `weaver-admin-operator-contract`'s, and this document builds against the
contract once it is merged. The form of the report, which carrier it takes at that seam,
and where the console says that storage is not sufficient, are section 10's. So are the
sizes that count as sufficient, which no ruling assigns to a document.

**Load and unload.** **Nothing in this framework or in the image autostarts the agent**,
on the operator's ruling of 2026-11-15, and load and unload need no management of a
machine (`weaver-web-PRD` section 10.5). The representation is what is built: the
server's own asks are `show` alone (section 2.13), and `load` is asked only for a person
whose grant carries it, through the page, so nothing in this crate starts an agent at an
admission. How an appliance's connector instances come to be enabled after its
enrollment, since the image enables none (section 8.1), is section 10's. **State is
transferable, and an upgrade moves state and model**, on the same ruling. **State is in
scope on an appliance**, on the operator's rulings of 2026-11-16 (setup pages), which
supersede the ruling of 2026-11-15 that put state and save points on an appliance out of
scope. An agent may declare a store, and one that does keeps the save point the unload
writes, on the state disk, which every agent mounts, by the existing save point path.
Operator-managed save points stay out of scope. Reproducibility is claimed within one
version on one hardware set. Nothing is claimed about it across versions. How the
console shows an upgrade as a change of the deployment tuple, and what lets the operator
tell a stopped service from a machine that is down, are section 10's.

**The trace's destination.** The charter's requirement is a field of the declaration
screen, set when the agent is created, naming where the agent hands its trace: a file,
`/dev/null` or anywhere else the operator sends it, a null sink being legitimate
(`weaver-web-PRD` section 10.6, on the operator's ruling of 2026-11-15). **The field is
not built**: as built the declaration renders the trace sink as a comment filled at
Provision (section 6.1), and the field is the next act's work (section 10). Where the
destination is not a file on the agent's machine, the trace door has nothing to serve,
so Record, the live view and Train have nothing to read for that agent, and the console
says that it holds no trace for that agent. Whatever keeps the trace past its
destination is the operator's, and the console states nothing about it. A destination
that cannot be opened refuses the load, admin's standing rule, and the refusal renders
as it came (section 7.2). The field writes the grammar's `trace-sink`, a file, a pipe or
a socket (`weaver-types-Spec` section 2), validated by admin at load. As merged,
`weaver-admin-operator-contract` places the sink in the agent's territory whatever its
kind and serves only a file sink through the trace door (its sections 1 and 3), and
admin refuses a declaration whose sink's directory is not the agent's territory
(`weaver-admin-Spec` section 9). So `/dev/null` and a destination outside the territory
wait on WeaverAgent's amendment, an ask upstream (`weaver-web-PRD` section 8). As built
on this side, admin-con reads the trace only through that door (section 7.2), the
register row records the door's state (section 2.12), and the door never gates a verb.

**The console's stop and start.** On the addendum to the operator's rulings of
2026-11-16 (setup pages) the console's stop of an agent is admin's `unload`, which
writes the save point, and its start is admin's `load`, on a virtual machine and on a
host alike, in place of the shutdown command the rulings first named (`weaver-web-PRD`
section 2). Both are fixed lines of section 7.2, offered on the agent's page where the
person's grants and the connection's ceiling carry them, so nothing new is asked of
admin and its grant does not grow. Nothing the console offers powers off a machine.

**No hypervisor reach of any kind.** No code path, configuration member or dependency of
this crate reaches a hypervisor. What it knows of an appliance is what the appliance's
two connectors report.

### 8.4 The two services beside the console

**`weaver-claude` and `weaver-wire-test` run as units of their own on the console's
machine**, beside the server and never started by it, on the operator's answers of
2026-11-30. What the console asks them is section 2.16's. This section holds how they
run: their units, their egress, the environment Claude Code is given, and the runner.

**Why two units and not one.** A unit cannot take its network away from one child, and
starting a unit takes a privilege the server must not hold. So the test runner is a
second long-running unit whose namespace holds no network, and the server asks it
directly.

**Their units are templates under `install/units/`**, `weaver-claude.service.in` and
`weaver-wire-test.service.in`: every location, account, group, address and bound is a
named parameter with no default, read from the file the operator keeps outside the
repository, a list space-separated. `src/stage.rs` names each template's parameters
(`CLAUDE_PARAMETERS`, `WIRE_TEST_PARAMETERS`) and renders it (`claude_unit`,
`wire_test_unit`), refusing a template that names a parameter the list does not, as section
8.1 renders the others. **The staging tool does not yet take them**: its parameter file
has no member for the two services, so their units are rendered and placed by hand until
it does. `src/claude_units_tests.rs` reads each template for every directive below, with
the value the table names, and for the directives the other unit alone sets, so a dropped
or loosened one fails. Each unit also writes its socket's folder, since its socket is
bound there under `ProtectSystem=strict`; `weaver-wire-test`'s is not beneath `/run`,
which its unit hides.

| Directive | `weaver-claude` | `weaver-wire-test` | What it guards |
|---|---|---|---|
| `User=`, `Group=` | its own service user, no login shell | its own | Claude's code never runs as the server's user, so it never reaches the authority, the store or the Hugging Face token |
| `SupplementaryGroups=` | the drafts group | the drafts group | Claude writes the drafts folder and the runner reads it through the one group (below); the server's account is never in it |
| `DynamicUser=` | no | no | a fixed user owns the credential file and the drafts across restarts |
| `ProtectSystem=strict` | yes | yes | the filesystem is read-only to it |
| `ReadWritePaths=` | the drafts folder, its state folder and its socket's folder | its scratch folder and its socket's folder | the drafts folder is the one place Claude writes |
| `ReadOnlyPaths=` | none | the drafts folder | a test reads the draft and cannot change it |
| `ProtectHome=yes`, `TemporaryFileSystem=` over other state | yes | yes | no home, checkout or model cache is seen |
| `InaccessiblePaths=` | the server's config, authority, model cache and operations log | the same | a second wall past file modes |
| `PrivateTmp=yes` | yes | yes | no temporary folder shared with the server |
| `PrivateNetwork=yes` | no | yes | a test dials nothing |
| `TemporaryFileSystem=/run` | no | yes | the first layer of `/run` hidden: no socket the machine's services keep there is reached; the runner hides it again for each test |
| `RestrictNamespaces=user net mnt pid` | not set | yes | the runner makes the test's four namespaces (below), and no other |
| `IPAddressDeny=any` and `IPAddressAllow=` | the API's published address ranges and the resolver | none needed | Claude Code reaches the API and nothing else: no appliance, no link, no LAN |
| `RestrictAddressFamilies=` | `AF_UNIX AF_INET AF_INET6` | `AF_UNIX` | no raw or netlink socket |
| `NoNewPrivileges=yes`, an empty `CapabilityBoundingSet=`, `RestrictSUIDSGID=yes` | yes | yes | no setuid helper raises it |
| `SystemCallFilter=@system-service`, `SystemCallArchitectures=native` | yes | yes, with `@mount` added | a narrower kernel surface; the runner mounts in the test's own mount namespace |
| `ProtectKernelTunables=`, `ProtectKernelModules=`, `ProtectKernelLogs=`, `ProtectControlGroups=`, all `yes`; `ProtectProc=invisible`, `ProcSubset=pid` | yes | yes | no view of the server's process or its environment |
| `LockPersonality=yes` | yes | yes | no execution domain change |
| `MemoryDenyWriteExecute=` | no | no | Node's JIT and Python's ctypes need writable executable memory, so it stays off, and this row says why |
| `MemoryMax=`, `TasksMax=`, `CPUQuota=` | bounded | bounded tighter | a runaway session or test cannot starve the server |
| `UMask=` | `0027` | `0077` | what each writes is its own, but for what Claude Code writes in the drafts folder, which the drafts group reads |

**The drafts folder is shared through a group.** The install lays a drafts group, a
parameter of both units (`@DRAFTS_GROUP@`), with `weaver-claude`'s account and
`weaver-wire-test`'s in it and the server's account never, and lays the drafts folder
owned by root and that group at mode 2770: setgid, so every file and folder made in it
takes the group. `weaver-claude` runs at `UMask=0027`, so what Claude Code writes there is
0640 and its folders 0750: the runner's account reads a draft through the group, and no
one else reads it. The server reads a draft through `weaver-claude`'s `read` alone. The
runner's unit keeps the drafts folder read-only (`ReadOnlyPaths=`), so the group's write
bit on the folder is `weaver-claude`'s alone to use, and the runner hides the folder from
each test (below), so a test reads no draft but the copy laid in its own folder. Where the
drafts folder already holds drafts when the group is laid, the install gives each file and
folder in it the group and the group's read, and each folder the setgid bit, since a mode
and a group are given only to what is made after them.

**Egress is by address** (the operator, 2026-11-30: "the addresses first, with the proxy
possible later"). `IPAddressAllow=` takes the API's published address ranges as an
install parameter, and the runbook says where they are read. A forward proxy that admits
the API's host by name, reached through `HTTPS_PROXY`, is a later act's.

**Claude Code's environment is built from nothing.** `weaver-claude` clears the child's
environment and sets exactly: `CLAUDE_CONFIG_DIR` at its state folder, so no other
login's state is read; `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`; a fixed `PATH`,
the config's; `HOME` at its state folder; and the one credential's variable, of the kind
stored. No other credential variable stands, so the precedence among them never decides
which account pays. The child runs in a process group of its own, and **every end of a
run ends the whole group** before the next run is admitted, an exit as much as a stop or
the bound: the group is sent `SIGTERM`, and `SIGKILL` once the grace passes with any
member left, whether the child itself exited or not, so a process that ignores
`SIGTERM` or that the child left behind ends with it. **The run's command is a
constant**: `claude -p`; `--safe-mode`; `--setting-sources user`;
`--strict-mcp-config`; its built-in tools restricted to `Read`, `Edit` and `Write`
(`--tools`); writes pre-approved as `Edit(./**)` and `Write(./**)`; every MCP tool and
the writes to the four files above denied (`--disallowedTools`), and every other call
denied (`--permission-mode dontAsk`); and JSON output. Not `--bare`, which reads no
long-lived token. The message and its context go in on standard input, which is closed
after them, since one argument cannot carry a megabyte. The token's check is the same
command, safe mode and settings included, with no tool at all, so one turn is all it can
spend. The model the key's token count names is a config value, `claude-opus-5-5` by
default. **The config is refused** where it is not a regular file, is owned by anyone but
root or the service's own uid, or may be written by a group or others, since it names the
program run; its API base is an `https` origin. A temporary copy of the credential that a
cut write left is removed at the service's start and at a clear. The drafts folder is
listed, for what a run wrote, from its own descriptor with `openat` and `O_NOFOLLOW`, as
a `read` walks it.

**The runner runs a draft's test held apart, under the agent's one Python.** A draft is two
files at the drafts folder's root, named by the draft's name: `<name>.py`, the wire, and
`test_<name>.py`, its test, each read as `read` reads a file. `weaver-wire-test` copies
the two and the two fixtures into a fresh folder of its own in its scratch folder (0700,
each file written new at 0600; the folder removed at every end of the test, by a guard
where the test's future is dropped or unwinds, and any a stop left removed at the next
start, a link of that name left as it is), and runs the configured Python there as
`python -I -B` on a
fixed launcher that puts the folder first on the module path, which `-I` leaves off, and
runs the draft's test as `__main__`; nothing of the ask enters the launcher. The child's
environment is built from nothing: `HOME` at its folder and `LC_ALL=C.UTF-8`. It runs
under the wall-clock bound, the runner's child leading a process group of its own, which
every end of the test ends as a run's is ended (section 2.16). The output's last 256 KiB
are kept, read through the runtime, so a read still open 2 s past the test's end is
dropped, its end of the pipe closed, and the tail read so far answered. One test runs at
a time.

**The test is held apart.** Between its fork and its exec, the runner's child enters,
with no privilege, a user namespace of its own and in it three more: a network namespace,
whose one interface is a loopback that is down, so every dial fails; a mount namespace,
its mounts private, in which `/run` is an empty tmpfs, so no socket the machine's services
keep there, the system bus and the resolver among them, is reached, and so are the
runner's own socket's folder, which the runner writes, so a test running under its account
cannot unlink the socket and leave the server nothing to dial until the service restarts,
and the drafts folder, so a test reads no draft but its own copy; and a PID namespace.
The child then forks. The fork is the PID namespace's init: it asks to be killed when its
parent ends, and execs the Python. The child closes every descriptor, waits for the init
and ends as it ended, so the runner's wait and its signals to the group reach the test
through it. The test therefore sees no process of the runner's: its parent is outside its
namespace and the runner's pid names nothing in it, so it can neither signal nor trace
the runner. When the init ends, by its exit or because the group's end ended its parent,
the kernel ends every process of the namespace, one that left the group by `setsid`
among them, so nothing of a test outlives it and none can change a later test's files.
The runner's binary makes itself not dumpable at its start, so no process of its uid, a
test's among them, reads its memory or environment through `/proc` or traces it. The
test's uid and gid are unchanged on every file it touches. Where a namespace, a mount or
the fork fails, the test is refused `no_isolation` and not run; any other failure to
start it is `failed`.

**The unit's layers stand first.** `PrivateNetwork=yes` takes the network from the whole
service and `TemporaryFileSystem=/run` hides `/run` from it, before the runner does
either for a test; `PrivateTmp=` gives it a `/tmp` of its own, and `ProtectHome=`,
`TemporaryFileSystem=` and `InaccessiblePaths=` hide the rest. The unit allows the
runner the four namespaces and `mount` (the table's `RestrictNamespaces=` and
`SystemCallFilter=` rows), without which every test is refused `no_isolation`.

**The agent's one Python.** An agent has exactly one Python, picked from Fedora's default
repositories, with a default WeaverTools ships that the operator may change (the
operator's ruling of 2026-11-29). The runner's config names it, `python`, and the major
and minor version it must be, `python_version`. **The default is 3.15**, which the example
config below gives; which Python an agent has is the operator's open decision, made on
the Loop page. The runner refuses to start, and refuses a test (`wrong_python`), where the
Python says another major and minor version, so a result on the console stands for the
agent. It refuses a config whose socket's folder or drafts folder holds its scratch folder
or the Python, since each test sees those two folders empty, and one where any of `/run`,
the socket's folder and the drafts folder is within another, since each is mounted on in
turn and one an earlier mount hid cannot be, which would refuse every test.

```toml
# weaver-wire-test's config, an example. Every location is the install's.
socket = "<the runner's socket, absolute>"
server_uid = 0   # the server's service uid
drafts = "<the drafts folder, absolute>"
scratch = "<the runner's scratch folder, absolute>"
python = "<the agent's Python, absolute>"
python_version = "3.15"
```

**The server dials the two sockets its own config names** (section 2.16), each the
install's and absolute, with the switch that mounts the asks' path:

```toml
# The server's config, the lines for Claude Code, an example.
claude_code = true
claude_socket = "<weaver-claude's socket, absolute>"
wire_test_socket = "<the runner's socket, absolute>"
```

**The two fixtures** stand in `tests/fixtures/` and are carried in the binary, so no
install path names them: WeaverAgent's `loop-runner/weaver_board.py`, byte for byte, and
the pre-push check's stand-in for the harness's end, `fake_harness.py`, this repository's
own (the file keeps its name), a standard-library script that runs one pass of a wire
over a socket pair it makes itself, answering each ask of the closed list with a fixed
frame of the contract's form, and reaches no agent. Each is
pinned by its SHA-256 in a constant, and the runner refuses to start where either is not
its pin. A wire's test imports the wire, `fake_harness` and through it `weaver_board`.

**No test reaches a real `claude`, the API or a network.** A fake `claude`, written by
the test at its start, is the only `claude` on the child's `PATH`, and `weaver-claude`
refuses to spawn under test without it. The API's check is tested against a fake API at
a local address, through the same seam that sets the API's base.

## 9. What is enforced, and by which instrument

| claim | instrument |
|---|---|
| a position is addressed by run, turn and position | compile-pin on the key type |
| ingest is idempotent on that key | perturbation: replay one window twice |
| nothing is computed at read time except where the query is recorded | review, over the four reads the crate served, the fifth joining them with The Record and the sixth with the plan |
| a recorded query names every run it addressed | perturbation: drop one, the row refuses |
| an incomplete shard set joins to nothing | perturbation: drop one file the index names, the join returns none |
| presence never gates a load | review, over the load path: this crate's catalog is not read there |
| a registered experiment is immutable | compile-pin: no mutating path off the frozen type |
| an absent forced mark is unknown and never unforced | perturbation: default an absent mark to unforced, an unmarked run ingests as a sampled one |
| a member the record did not carry renders as absent | perturbation: render an absent member as an empty cell, a device no deposit sent is indistinguishable from one the record sent empty |
| an absent surprisal renders as absent | perturbation: zero-fill, the view is wrong |
| the position is stored at ingest | perturbation: after ingest, alter the summary's counts and reread, the stored position is unchanged |
| an uncertified diagnostic record is not drawn | perturbation: drop the outcome check, an unknown run renders |
| the served stylesheet is the design system's and every served page wears the frame | the byte-for-byte pin `the_stylesheet_is_the_design_systems` in `src/surfaces/mod.rs`, perturbation: append a rule to `bundle.css` without regenerating `instrument.css`, and the pin fails "has drifted"; and `assert_framed` (`src/surfaces/mod.rs`) in each page's test, perturbation: drop `workspace` from the base template's `main`, and 94 tests fail, every page's among them, each on the frame's assertion |
| the agent page carries the eight stages in order with Run current, offers or disables every lifecycle verb and never hides one, and says each connector's status in a word | tests in `src/reading_tests.rs`, `src/alerts_tests.rs` and `src/surfaces/reading.rs`: drop a stage from the rail's table, or swap two, and `the_agent_page_carries_the_eight_stages_with_run_current` fails on the order; change a stage's backing in `stages.md` without the table, and `the_rails_stages_are_stages_md` fails; hide the verbs not offered, and `a_verb_not_offered_is_disabled_with_why_and_never_absent` finds them absent; render a connector's hue without its word, and `the_agents_connectors_show_last_heard_and_the_cut` fails |
| every script a served page runs is a file of this binary's, none inline, and the Live trace pane reads its stream through the trace module, holding at most what the window holds | `the_live_trace_pane_reads_its_stream_through_the_module` in `src/reading_tests.rs` and `the_module_is_small_and_the_page_has_no_inline_script` in `src/passkeys_tests.rs`: drop the pane list's `data-stream`, and the list naming the agent's stream is not found; put an inline script in the agent page or the enrollment page, and the page's script check finds it. Set the module's `RING_CAP` apart from `traceview`'s, or the ring's apart from the 10,000 section 2.13 states, and the module's test finds them differ. **Measured in the browser on 2026-11-07**, headless Chromium 154, against a stand-in and not the server: a local server answering with the agent page the server rendered (dumped from that test), the repository's assets and the policy's header, and a stream in the server's format: an inline script and an inline `onerror` handler put in the Live trace pane were both refused by `script-src 'self'` and reported, neither ran, and the trace module ran beside them and rendered every event |
| no surface writes a position or a run | compile-fail: a doctest constructing a recorded-table writer from an authoring path does not compile |
| an authored edit against a stale version refuses | perturbation: drop the version check, the second edit silently wins |
| an authored row names its author or names none | perturbation: default the null to the operator, a row nobody can attribute reads as attributed and is uncorrectable |
| every authoring write passes the member, and the column has no default | perturbation: give the column a null default and drop the member from one write path, the write lands and the row is indistinguishable from one whose author nobody could name |
| a registered experiment's question is immutable with the rest of it | compile-pin: no mutating path off the frozen type reaches it |
| import computes the identity rather than accepting one | perturbation: take the operator's digest, two boxes disagree about one artifact |
| a record identity names at most one catalog row for a file or a directory artifact, a renamed split excepted per sections 2.3 and 10 | perturbation, at the schema: drop the unique index that holds for every shape but a split, a second import of the same file or directory opens a second row and a lookup answers two where it owes one |
| the bearer is stored as a digest and never in the clear | perturbation, at the schema: store the bearer and look up on it, a read of the session table is a set of live sessions |
| the sentinel joins to nothing | perturbation: register the empty string as an identity, a run whose hash failed joins to an artifact it never named |
| the record's session and digest are absent where unsent | perturbation: fill an absent digest from the landed rows, a row from a record cut short vouches for bytes nobody drained |
| the record's session and digest agree across a run | perturbation: land a run whose generations name two sessions, the row holds two truths about which record it came from |
| a chip filters only on a column section 2.7 indexes | review, over The Record's filters: a chip on an unindexed column is a sequential scan the surface offers as though it were cheap |
| the run list is paged and records nothing | perturbation: page on the ingest's clock alone, a tie larger than the page drops its remainder, and record a query row per page, section 2.6 fills with a list nobody reruns |
| the seated prefix's length is landed and never derived | perturbation: derive it here from the two counts, every row reads the first draw's position as the prefix and every whole-run arm branches one input too late |
| an authored identity says what it addresses, and a received one is left as the record spelled it | compile-pin on the key types, and perturbation at the schema: drop a kind's domain and a plan takes an arm's identity, which a sequence could not have refused at all |
| an arm registers at most once | perturbation: register a plan twice, the second pass writes a second staged experiment against one arm and the matrix reads two arms where the operator authored one |
| a batch runs what it queues in the order it was queued in | perturbation, **owed**: drain by identity or by the state's clock, arms queued in one gesture share a timestamp and the operator's order is lost. **No instrument stands**: section 2.11 has no table and no writer yet, and the act that builds queueing builds both |
| an arm frees at most one member | perturbation, at the schema: drop the partial index, one arm frees two and registers a sweep whose row carries one member and one value set |
| an entry states the value its disposition names | perturbation, at the schema: drop the check, an entry says held and carries nothing, which is the absent-not-empty failure moved from the view into the store |
| the task's verdict is landed and never scored here | perturbation: score a run in this crate, the verdict carries no scorer and the row claims a reading it did not receive |
| a connection whose credential is not live is refused before its roster is read | perturbation: accept the hello and check the register after, a revoked connector's roster lands before the refusal and a surface renders an agent nobody admitted |
| one live connection per credential | perturbation: let a second connection replace the first, a credential in two hands displaces the live connector silently and the row reads connected throughout; drop the serialization of admission and revocation, revoke while a hello is between its lookup and its installation, and the revoked credential relays until the next hello; let a stale teardown write disconnected after its replacement was admitted, and the row reads the plane missing while it relays |
| a hello's identity is its certificate's binding and never its roster | perturbation: act on the roster's name and plane, a hello on a gate credential naming another agent, or naming admin, is believed, and the seed's first-hello-wins returns through the roster |
| at most one row per box and name holds live credentials | perturbation, at the schema: drop the partial index, register one agent twice, and two rows each hold live credentials for one agent, so the server attributes one agent's observations and verbs to two rows |
| the link state is reset when the listener starts | perturbation: skip the reset, restart the server with no connector up, and a surface reads an agent present whose sockets are gone |
| the trace is replayed from the acknowledged position | perturbation, each clause against the real listener and a fake relay (`src/link/fake_relay.rs`, a Unix socket server built to the relay's wire) in `src/link/admin_con_tests.rs`: drop the replay, break the link during a run and reconnect, and the server's window has a hole with no mark; drop the digest from the position, truncate the file in place during the outage and regrow it past the offset, and the window carries the new prefix nowhere and marks nothing, where the relay refuses the position and admin-con marks it; ignore a `truncated` line, and the window carries the shrunk file as a continuation with no mark; drop the identity from the position, replace the file between runs and grow the replacement past the offset, and the window carries its prefix nowhere and marks nothing, where the next run's header names a new identity; derive the identity from process state, restart admin-con against the unchanged file, and the server receives a false discontinuity and the file again from its start; restart the server and resume from a remembered position, and the window has a hole with no mark; start the backfill anywhere but the first record boundary within `backfill_bytes` of the end, and the window carries half a record or more than the bound; record a boundary inside an unterminated record and resume from it, and the window carries half a record and a parse failure; end the replay on a step that sent nothing, and a load behind a record past the bound is taken as live and writes the row; send a record's frame unmeasured, and a 1 MiB record of NUL bytes passes the line bound; block the read on an ack, and a backfill of many small records stalls the link and readmits; exempt marks from the offset rule, and a mark past the boundary lands before `caught_up`; replay an opening from what it read where that does not hold the span from the server's position, and an outage longer than the backfill bound leaves a hole with no mark; drop the marks an opening's read met, a truncation it read through, a position the relay refused, or a file other than the one admin-con last read, and under a server holding no position the window carries the new content as continuous; mark a discontinuity again from the server's position after the opening's read marked it, and the window carries it twice; let an opening's dial outlast its bound, and a relay holding its header holds queued verbs past it; serve a person's verb queued at an opening ahead of the opening's `show`, and a verb longer than the opening's deadline closes the connection `admission_incomplete` and loses that person's answer; count the opening's `show` against the queue's bound, and asks filling the queue during an opening have it answered `busy` and the connection closed `admission_incomplete`; replay toward a boundary taken at its bound from a server position past it, and a mark past the boundary is refused as malformed and the opening never completes; take that position as caught up unverified, rewrite the file below it, and the replacement is relayed live and its old load writes the row; give the verification a bound of its own, and an opening takes two bounds while asks wait behind it; leave the verification no reserve, or retry a failed one from the same start, and against a relay slower than the bound the door never opens; charge the hello's handshake to its opening, and a server slow to answer leaves the verification nothing and closes the door just admitted; verify the hello's opening without reading the connection, and a relay slow to answer the verification holds the admission's `show` past its deadline; open the door again while an earlier opening's hold stands, and that opening's `show` clears the later hold, so an ordinary verb runs ahead of the later `show`; give the hold a clock of admin-con's, or none at all, and a server that asks the opening's `show` late finds an ordinary verb ahead of it; release the hold on the local send of the `show`'s answer rather than the server's `landed`, and a `show` answered with a state that the server never reports landed lets a queued `load` run, and against the real listener a landing that stalls lets it run before the connection closes; release it on a `landed` for any id, and another ask's landing lets the `load` run; send `landed` before the store takes the observation, and the same stalled landing lets it run; send `landed` on the best-effort path rather than delivered or the connection closed, and an admin-con whose write path is full of acks as the landing completes stays connected with the frame dropped and its hold stuck; set no hold at the hello, at the hello as at every opening, and a closed door's hello whose admission `show` faults lets a queued `load` run before the listener closes the connection; compare the header's identity only past offset zero, and a file rotated while the position stood at zero after a truncation is relayed as the same file, the rotation unmarked; take a partial header at a redial for a refused position, and the file is marked and relayed live from zero, its history landing on the row. **Re-shown against the relay client on 2026-10-05**, by the act that built it; the act that built admin-con showed each clause against the tailer it then had, and the tailer's own clauses, a skipped record's digest, the tail's search, the replaced generation, the symlinked path, a rewrite regrown between two polls, and the two guards held by review for the live switch and the open, left with the tailer. **The door's three clauses**: open the door mid-connection without a boundary, and an event from the closed interval writes the row; admit a closed door with a boundary it cannot take, and the hello never completes; take an opening while a verb is in flight, and a long load closes the connection `admission_incomplete`; carry on past a door frame the row no longer takes, its incarnation another connection's, and the retired connection's next event writes the row. **The measures' bounds**, against a fake writer that never idles: remove the boundary's bound, and admin-con behind such a writer, under a header naming no length, is never admitted; remove the drain's bound, and a verb behind it never runs. **The header's length**, against a fake relay naming it at its size read: ignore it, and admin-con behind a writer that never idles is admitted only at the boundary's bound, a record completed between the size read and the header is replayed and never writes the row, an opening whose position is at the length waits on a relay that sends nothing until its bound, and after a server restart a record past the length is replayed in the backfill; read a header naming no length as one at the dialed position, and a record read before the first heartbeat is live and writes the row; reset the door's backoff on an opening whose stream it keeps unread, and a relay that sends a header at the length and drops is redialed without pause. **The window's verdict**, against the real listener in `src/reading_tests.rs`: take the window's `replayed` from admin-con's flag rather than the replay's end, and an event sent unflagged before `caught_up` reaches the live view as live; exempt marks from the verdict, and the backfill's mark behind the boundary reaches it as live. **The residue `toddwbucy/WeaverAgent#88` narrows** is the order inside the bounds' windows that remain, the drain's and an opening's under a header naming no length or behind a relay that stalls, a transient the convergence of section 7.2 covers, with no instrument |
| an agent is present only when both planes connect from one row | perturbation: mark present on either plane alone, an agent whose admin-con is down reads present with a tuple and a load state nobody has confirmed |
| the server's authority is loaded before the listener starts and never minted at start | perturbation: mint the authority at start instead of loading it, restart the server, and every connector's hello is refused against a certificate it does not pin |
| the client credential is stored as a fingerprint and never the key | perturbation, at the schema: store the key, a read of the register is a set of credentials anyone can present |
| a connector reads its config and its key file under section 8's trust rule, each by descriptor, the key opened only once the config has passed and the certificate checked over it at every load | perturbation in `src/link/trust_tests.rs`, files in a temporary folder of the test's own uid and access lists written by `fsetxattr`: admit a group-writable key, and a key at 0660 is read; drop the file's owner check, and a config of the connector's own uid is read under root's rule, or refused for its folder, whose sentence the test does not take; drop the key's access-list check, and a key a named party reads is read; drop the config's, and a config a named entry grants write is read; drop the folder's owner clause, or its group clause, and a folder of another owner, or of a group neither the connector's nor root's, is admitted while its file passes (the folder's status varied, since a test makes no folder of another owner). A folder others may write or enter, a symlink, a FIFO and each bound are refused in the same module, and in `src/link/client_tests.rs` a config carrying its key inline, a relative `key_file`, a key that is not one block and a key the certificate is not over are each refused at start, the inline key's value never printed |
| a config never stands without its key: each plane's key is published before its config | perturbation in `src/link/tests.rs`, `a_staging_entry_swapped_before_the_publish_is_refused`: a staging entry swapped before the publish is refused for the gate key, the admin key and the admin config in turn, and after each no config stands without its key. Publish each config before its key, and the swapped gate key leaves the gate config standing alone |
| a register verb through the server is an admin's under the exclusion, a retired row is never live again, and its client configs and key files are handed over once and kept nowhere | perturbation in `src/agents_tests.rs`, against a real listener and an authority minted at test time: drop the admin's re-check from the register's transaction, revoke the grant between the surface's read and the write, and the agent is registered; drop the shared identity exclusion from it, and a revocation commits beneath a register held after its re-check; drop the take's session check, and another session of the same admin takes a config; drop the take's removal, and a config is taken twice; drop the lifetime, and a config past five minutes is taken; drop the reservation, and a registration with no room for its configs is recorded and written; count the configs held and not those reserved, and five concurrent registers against room for eight files, two registers' worth, all land, past the bound; drop a rotation's re-check of its row inside the transaction, and a row the host retired after step three is live again; drop the check of the authority on disk, and a register mints under an authority rotated since the server loaded it; drop a rotation's notification, and the old credential's live connection stays open; drop a rotation's resolution of its agent, and an admin's unknown agent leaves a begun and failed pair; log a config at its take, and a private key is in a log line; drop the retired check from the host's rotation, and a row retired through the web is made live again by the host's `rotate` of its identity; drop the re-read of a revocation's row, and a revocation the host's overtook after step three answers and is audited as landed, though it revoked nothing; drop a revocation's notification, and the revoked plane's live connection stays open; revoke each plane by its own statement, and a retirement advances its row's version twice for one authored edit; drop the shared identity exclusion from a revocation, and a grant removal commits beneath a revocation held after its re-check; drop the grants page's mark, and a grant on a retired agent reads as any other |
| an act's `ok` outcome commits with it, and a lost commit answer is classified by that record | perturbation in `src/admin_tests.rs`, `src/grants_tests.rs`, `src/agents_tests.rs`, `src/keys_tests.rs` and `src/host_tests.rs`, the commit's answer lost by a test fault after PostgreSQL applied it: write the `ok` outcome after the commit's answer instead of in the transaction, and each of the five person writes, the three grant and role writes, a revocation and a retirement, a registration and a rotation through the server, a token's redemption, a session's opening, a passkey's addition and removal (`src/keys_tests.rs`), and the host's bootstrap and token answers as failed (the web's writes with the server's failure, the host's commands with a refusal), its outcome `failed`, for an act that landed; and where a later act commits between the lost answer and the read-back, a rotation over a revocation or another admin's enable over a disable, the act is still classified as landed, which a read-back of its effect would not do; drop the read-back's wait on the act's own lock, give up on a disable's answer while its COMMIT is still completing, and the read-back finds no outcome and answers failed for an act that then lands |
| the tuple and the load state come by admin-con and never by gate-con | perturbation: let the data plane fill the tuple, the row carries a declared tuple from a party the gate's contract forbids to know it and nothing says which party wrote it; let a replayed load event write the tuple, restart the server after an unload, backfill, and the row reads loaded; ask `show` before fixing the replay boundary, unload between the two, and the row reads loaded until the next `show`. **Four clauses are admin-con's ordering**, against the real listener with a fake invoker in `src/link/admin_con_tests.rs`: let a `show` answer cross the link out of order with the file events around it, unload during the `show`, and the row reads loaded until the next `show`; place the answer in the stream at receipt and unload between the snapshot and the receipt, and the row reads loaded; skip the drain, leave an unread load event behind the tail, invoke `show` after an unload, and the row reads loaded; run two verbs at once on one connection, and an older answer lands after a newer one. **The slot's clause**, against the real listener with the service's invoker over the fake service in `src/link/service_invoker_tests.rs`, `the_slot_is_held_across_a_reconnection`: free the slot as the invocation's task begins rather than at its end, and the new connection's admission `show` runs beside a verb past its bound (measured 2026-11-27). **A turn's start and close refresh the load state**, against the real listener in `src/link/tests.rs`: drop the `turn.started` mapping, and the row never reads `active` between a turn's start and close; let a replayed `turn.started` land, and the row reads `active` from history; let a turn's event write the tuple, and the row loses the tuple it held; let a turn's event write the tuple's source, and a `show`-shaped tuple reads as an event's |
| nothing crosses the link in the clear | perturbation: offer a plaintext hello to the listener, it is refused below any roster; and review, over the listener, that no plaintext accept path exists |
| a ClientHello without the pairing protocol meets the mutual-TLS configuration as built | perturbation in `src/link/pairing_tests.rs`: a client that trusts the authority, offers no ALPN and holds no certificate is refused by the handshake with the alert `certificate_required`, and no box waits. Choose the pairing configuration for every ClientHello, and that client is answered `waiting`. Let the mutual-TLS configuration admit a client with no certificate, as every standing link test still passes, and the handshake completes with no alert |
| a pairing connection writes nothing before its code matches | perturbation in `src/link/pairing_tests.rs`, on a store of its own: a box dials, says its first frame, waits through heartbeats and meets a code not its own, and every table's rows and the operations log stay as they were. Write to the store as a pairing connection is served, and a table's rows change |
| the pairing's code crosses the link in no frame | perturbation in `src/link/pairing_tests.rs`: every line the box's half sent and heard, from its first frame through the heartbeats to `expired`, holds the code in no form. Send the code in the first frame, and the recorded stream holds it |
| the pairing's code is the first 50 bits of a 32-byte export under its label, in Crockford's base32 | perturbation in `src/link/pair_code.rs`, the one encoder both ends use: section 8.2's illustrative example, its bytes after the seventh set, gives `HWX5R 0F74A`, and the bits taken least significant first give another code. In `src/link/pairing_tests.rs`, both ends of one session of the pairing configuration derive one code, and a 16-byte export under the label gives another |
| a hello's admission is bounded from its connection's accept and leaves no live entry past its deadline | perturbation in `src/link/admission_tests.rs`, against the real listener and store with a fake connector's hello, the bound shortened to 2 s. `a_hello_whose_admission_waits_on_a_held_row_is_refused_within_the_connectors_bound`: the agent's row held by another transaction, the connection's task started 0.6 s after its accept and the hello sent 0.6 s after the handshake, the hello is refused `store_unavailable` at the bound from the accept, less than 0.5 s past it and within the connector's `HELLO_SECS`, no entry stands, and once the hold goes the row reads disconnected and the next hello is admitted. Await the admission with no bound, and no answer comes within the fake's wait. Take the deadline's instant where the connection's task starts, or where the admission begins, and the refusal comes 0.6 s or 1.2 s past the bound. `a_hello_whose_admission_commits_past_its_deadline_leaves_no_live_entry`: the admission held just before its commit to its very deadline, its entry installed, the hello is refused `store_unavailable`, the hold never let go, no entry stands, the row reads disconnected once the hold goes, and the next hello is admitted. Bound the admission with tokio's `timeout_at`, and the hold is let go at the deadline and the held commit lands, the row reading connected. Leave the installed entry in past the deadline, and it stands after the refusal. `src/link/tests.rs`, `an_admission_whose_answer_was_lost_is_reconciled`: the admission's commit answer lost, the hello is refused `store_unavailable`, no entry stands, and the row is reconciled disconnected. Close without the refusal, and the connector reads a close where it waited for a typed answer (each measured) |
| the Pair page reads an entry in Crockford's form, and a malformed entry is no miss | perturbation in `src/link/pair_code.rs` and `src/enrollment_tests.rs`: the encoder's inverse accepts `hwx5r-0f74a` and `HWX5R 0F74A` as section 8.2's example code and refuses `HWX5U0F74A` as malformed (read the entry without folding its case, and the first is refused), and on the Pair page `HWX5U0F74A` is answered as malformed, writes no record and leaves the setup's misses at nought. Count a malformed entry as a miss, and the count moves. Five codes matching no waiting box are five refusal records, none quoting the code, and close the field, so the box's own code is refused while it is closed: quote the code in the record, or leave the field open, and the test fails. Twelve wrong entries sent together count exactly five misses, the seven after the fifth comparing nothing, since one lock on the setup's row spans the field's check, the comparison and the miss: read the field without that lock, and the count runs past five. The exchange's first step refuses a field five misses closed, a second guard: drop the field from that check, and the pairing stands |
| an entry runs from the field's lock to its outcome's record in a task the request cannot cancel | perturbation in `src/enrollment_tests.rs`, `an_entry_dropped_once_its_code_matched_still_pairs_the_box`: the request is dropped while the matched entry's first record is held, and the box still hears its answer and `paired`, one row standing for the name. Run the continuation from the match in the request's own future, and the box hears its connection closed (measured) |
| a match spends its connection only once its entry holds it | perturbation in `src/link/pairing_tests.rs`, `a_probe_its_entry_gave_up_on_spends_nothing`: a comparison whose entry stopped waiting reaches the waiting connection, and the box's own code entered after takes it. Drop both the closed comparison's check and the hand-over's taking back, and the box is gone, its code matching nothing. Either alone leaves the test passing, since the other catches it (each measured) |
| a party between the box and the console meets a code that matches nothing | `src/link/pairing_tests.rs`: an in-process relay terminates the box's TLS under an authority of its own and dials the listener as a box, and the box's half (`src/link/pair_client.rs`, which `pair` runs) dials the relay. The code the box shows matches no waiting connection, the relay's own session code does, and the fingerprint the box shows is the relay's authority. Match any code, and the box's code takes the relay's connection |
| a certificate is signed only over a request whose own signature verifies, ECDSA P-256 with SHA-256 alone | perturbation in `src/link/request.rs` and `src/enrollment_tests.rs`: a request naming one key's public half and carrying another key's signature is refused, and at the exchange the box hears `request_refused` and nothing is written; a P-384 and an Ed25519 request are refused by kind, and a P-384 one at the exchange too. Take the request's key without its signature's verification, and the request is signed and the box answered. rcgen's parser verifies inside its parse, so the perturbation reads the key from the request's bytes, as a parser that skipped the check would |
| a pairing naming a live box and name is refused and retires nothing | perturbation in `src/enrollment_tests.rs`: against a live row of the claimed box and the setup's name, the box hears `box_and_name_live`, the live row keeps its live credentials and its version, and no row is added. Write the pairing's row through registration's insert, which retires the live row, and the live row is retired |
| a pairing signs one certificate, admin-con's, and leaves the gate plane not enrolled | perturbation in `src/enrollment_tests.rs`, `a_pairing_issues_one_certificate_and_leaves_the_gate_not_enrolled`: the answer carries `admin` and no `gate`, the row's gate plane reads `none` with no fingerprint and no authority, and once admin-con is admitted the row reads admin alone and never present. Write a gate fingerprint with the row, and its gate plane reads live; count a gate not enrolled as connected, and the admitted row reads present |
| a plane that is not enrolled is neither revoked nor rotated, and retiring the row leaves it not enrolled | perturbation in `src/link/verbs_audit_tests.rs`, `a_revoke_or_rotation_of_a_plane_not_enrolled_is_refused_not_enrolled`, and `src/agents_tests.rs`, `the_admins_revoke_and_rotation_of_a_gate_not_enrolled_are_refused_not_enrolled`: the host's `revoke` of the gate plane and `rotate`, and the admin's revoke of it and rotation, on a row whose gate plane is `none`, are each refused `not_enrolled` and leave the row's version; re-registering the box and name, and the admin's retire, leave the gate `none` and the admin plane revoked. Drop the state's checks, and the revocation fails at the schema (migration `0033`) rather than as `not_enrolled`, and a rotation mints a gate certificate for a plane the pairing never enrolled |
| a row whose gate plane is not enrolled reads admin alone and never present, and raises no turns banner | perturbation in `src/reading_tests.rs`, `an_agent_with_admin_con_alone_reads_admin_alone_and_never_present`: with admin-con connected the agent page reads "admin alone" with `ok` and the turn form held, with it gone "admin alone, admin-con down", never present, and no page carries "turns unavailable". Raise the banner for a gate that is not revoked, and the agent page carries it |
| a first frame that is not this console's hello is refused `frame_refused` | perturbation in `src/link/pairing_tests.rs`, `a_first_frame_naming_a_gate_request_is_refused_frame_refused`: the earlier hello, which carried a gate request, hears `refused` with `frame_refused` and the box is never listed. Close such a frame unanswered, and the box hears no reason |
| a lost word writes no row | perturbation in `src/enrollment_tests.rs`: a box that closes after the answer and before its word leaves no row and no link on the setup, the act's outcome `failed`, and the page answering the entry draws no row for the name. Write the row whether the word came or not, and a row stands for an answer no box adopted |
| on `unknown` the Pair page shows what the write made, the row's box and its live credentials' fingerprints | perturbation in `src/enrollment_tests.rs`: a `replace box` whose admin's session closes between the answer and the box's word does not commit, the box reads no last word, and the page answering the entry shows the old box and its credentials' fingerprints and not the answer's; a `replace box` that commits, its box gone before the last word, shows the new box and the new certificates' fingerprints on the Pair page; and after a lost word for `pair` the page draws no row. Draw the answer's fingerprints in the rows' place, and the page after the write that did not commit shows them, which would match the box's line whether the write committed or not |
| a row's box changes only through the replace-box write, and the row keeps the box it held | perturbation in `src/enrollment_tests.rs` and in the schema (migration `0030`): a `replace box` keeps the row's identity, sets its box and its new credentials, and keeps the old box in `agent_box`, and an update moving a row's box outside that write is refused. Write the new box without the history's row, and the schema refuses the write; drop the schema's trigger too, and the old box leaves the record |
| `setup describe` answers `replacement` true after a replace-box write alone | perturbation in `src/enrollment_tests.rs`, against the real listener with the box's own commands: `setup describe` answers `replacement` `false` after a `pair` and `true` after a `replace box`, under the replacement's credential, and the replaced box's credential is refused. Answer false after a replacement, and the test fails. `describe`'s other members, the picks, the need and the laying once Confirm stands, are shown in `src/setup_place_tests.rs`. The drive setup reads no `replacement` (the operator's ruling of 2026-11-24); its keep, erase and format are the appliance's script's and tested there (`weaver-web-PRD` section 8) |
| `setup describe` sends `ssh_keys` always empty, a key row held in the table or not | perturbation in `src/setup_place_tests.rs`, `setup_describe_answers_the_picks_their_need_and_the_laying_once_confirmed`: a key row inserted into the table the retired SSH keys page wrote is never answered; read the table's keys into the member again, and the held row is answered |
| a setup ask is refused while its credential's connection stands, and counts for nothing in presence | perturbation in `src/enrollment_tests.rs`, against the real listener with the box's own commands: two setup asks in turn are each answered and leave the row's admin plane unconnected, with no link time, not present and still labelled setup running; beside a standing admin connection, `setup describe` and `setup report` are refused `already_connected` and no report lands. Admit the ask without the live connection's check, and the ask beside it is answered; write the plane's link state at a setup ask, and the row reads the admin plane connected |
| a setup ask not answered within the silence bound or 20 seconds of its connection's accept, whichever is shorter, its lookup and admission included, is refused `store_unavailable` within the box's own bound and lets its claim go, and a lookup that fails is refused `store_unavailable` | perturbation in `src/enrollment_tests.rs`, against the real listener with the box's own commands. `a_setup_ask_the_store_holds_past_the_bound_is_refused_and_lets_its_claim_go`: a report held behind the setup's row, locked by another transaction, and a describe whose store call stalls are each refused `store_unavailable` within the box's own bound, the held report has landed nothing once the hold goes, and the next ask is answered. Await the report with no bound, and the box reads `unknown`. Await the describe with no bound, and it reads `fault`. Land the report outside its transaction before its checks, and the held report lands once the hold goes. `a_setup_ask_whose_admission_waits_is_refused_within_the_boxs_bound`: a describe whose admission waits on the agent's row, held by another transaction, is refused `store_unavailable` within a box's bound under the silence bound, and the next ask is answered. Run the admission outside the deadline, or bound the ask by the silence bound alone, and the box gives up first, reading `fault`. `a_setup_ask_whose_lookup_waits_is_refused_within_the_boxs_bound`: a describe whose lookup waits for a connection, the store's pool held past the box's bound, is refused `store_unavailable` within it, and the next ask is answered. Make the deadline after the lookup, the lookup unbounded, or run the lookup outside the deadline, and the box gives up first. `a_setup_ask_whose_lookup_and_admission_wait_is_refused_within_the_boxs_bound`: a lookup that waits 0.8 s, then an admission that waits on the agent's row, are refused at the deadline from the accept, within a box's bound of 1.4 s. Make the admission's deadline after the lookup, and the box gives up first. `a_setup_ask_whose_lookup_fails_is_refused_store_unavailable`: a lookup failed by the test's lever is refused `store_unavailable`, and the next ask is answered. End the connection with no refusal, and the box reads `fault` (each measured) |
| the setup keeps one report, verbatim, a second run's replacing the row | perturbation in `src/enrollment_tests.rs`, `the_setup_keeps_its_one_report_verbatim_a_second_run_replacing_it`: a report and a second run's leave the second alone, byte for byte; one past the bound is refused on the box and at the listener, the kept report unchanged. Insert a row per report, and the first stands beside the second |
| `admin-con setup report --stage drives` and `admin-con pair --drives-report`, version 1's two forms, each answer `usage` (2) as the arguments are read, before any config is read or any dial | perturbation in `tests/box_commands_usage.rs`, `setup_report_at_the_stage_drives_is_usage` and `pair_with_a_drives_report_is_usage`, which run the built admin-con: take `drives` as a stage again, or take `--drives-report` again, and each test fails (measured 2026-11-25) |
| a `setup` frame whose report names version 1's stage `drives` does not parse at the listener and is refused `malformed`, and the same frame naming `pairing` is answered for what it is | perturbation in `src/link/tests.rs`, `a_setup_report_naming_the_stage_drives_is_refused_malformed`: take `drives` as another name of `pairing`, and the frame is answered `no_setup` (measured 2026-11-26) |
| an adopted admin-con connects, and its row reads admin alone | end to end in `src/enrollment_tests.rs`: `admin-con request`, then `pair` against the real listener with the code its `waiting` line shows entered through the page, then `admin-con adopt`, and admin-con is admitted on the row, which reads admin alone and never present. `request` and `adopt` are shown in `src/link/key_config_tests.rs`: the key laid new in its group at 0640 and read by the key's trust rule, a path that stands or a link refused, and a group the account may not set leaving no file; in a folder whose default access list grants another uid read, the key carrying no list (perturbation: drop the removal, and the key carries the named entry); a certificate over a P-384 key carrying the requested key's bytes in an extension refused `key_mismatch` (perturbation: search the certificate's bytes for the key, and it passes the key's check); `adopt` writing the members and `key_file` new at `--out` at 0644, the key file named never opened, the config then laid at 0640 loading through its connector with its key; and a crossed key, another authority, a relative `--key-file`, a request line that is not one, an answer with no certificate for the plane and an `--out` that stands each refused, nothing written |
| the connectors' build holds no `x509-parser` | measurement in `tests/connectors_link.rs`: the package's normal graph without the default features holds no `x509-parser`, and the default graph holds it, which the `enrollment` feature brings in. Make the parser a dependency the default features do not gate, and the graph holds it |
| at the pairing the box takes the console's chain only where the server's certificate chains to the authority presented with it, and the pairing is TLS 1.3 alone | perturbation in `src/link/pairing_tests.rs`: a console that presents its certificate with another authority's completes no handshake with the box, and a client offering the pairing protocol under TLS 1.2 alone completes none with the listener. Let the box's check pass any chain, or build the pairing's configuration on the default versions, and each completes |
| a first frame without a `pairing` stage report is refused `no_report`, and one whose report is not one JSON object within 64 KiB is refused `report_refused`, each before the box is listed; a frame carrying a report at version 1's stage `drives`, alone or beside a `pairing` report, is refused `frame_refused` | perturbation in `src/link/pairing_tests.rs`, `a_first_frame_without_a_report_is_refused_no_report` and `a_report_that_is_not_one_object_within_64_kib_is_refused`: a hello with no report, one whose report is an array, one past 64 KiB and one naming `pairing` twice each hear their refusal and none is listed. Drop the checks at the first frame, and the box is listed. Read `drives` as `pairing` (a serde alias), and the two frames naming `drives` are not refused `frame_refused` (measured 2026-11-25) |
| a first frame whose report's `format` does not read as `weaver-survey/2` is refused `format_refused` before the box is listed, whatever the cause, and a report of version 2 refused by the reader for another cause waits | perturbation in `src/link/pairing_tests.rs`, `a_report_not_of_version_2_by_its_format_is_refused_format_refused`, version 1's worked example, version 3, a version with a trailing space, `format` missing, null, a number or given twice, and whitespace past one newline each refused `format_refused`, a lone surrogate refused `frame_refused`, two reports of version 2 refused by the reader for other causes waiting, and a report opening with a byte-order mark refused `report_refused` first, and in `src/survey_tests.rs`, `the_first_frame_reads_the_format_alone`, each case by its outcome: drop the format's check at the frame, and the reports of other versions wait; take a `format` given twice, or read the report with its trailing whitespace trimmed, and both tests fail (each measured 2026-11-25); let the frame's check take a byte-order mark as white space, and the marked report hears `format_refused` (measured 2026-11-26) |
| the Pair page's report draws the network as a group, each plane's address and prefix length and `separate` or `shared`, and where a drive is not mounted one sentence per case naming the report's place, none where both are mounted; the directories page names no default path | perturbation in `src/setup_panes_tests.rs`, `the_pair_page_draws_the_network_and_what_a_blank_appliance_lacks`, the laid report, the state drive alone and the models drive alone not mounted, and the image proof's shape (both not mounted, one address as both planes under `shared`): draw the state place where the models place belongs in the sentence for both, draw the data plane's address or its prefix length in the management row (one case gives the planes 26 and 22), draw no sentence, or put the default path back on the directories page, and the test fails (each measured 2026-11-26) |
| the reports land with the row in one transaction, and nothing of a report is drawn before the code matches | perturbation in `src/enrollment_tests.rs`, `the_report_lands_with_the_row_in_one_transaction`, `a_lost_word_writes_no_row` and `nothing_of_a_report_is_drawn_before_the_code_matches`: a pairing leaves the first frame's `pairing` and `drives` reports on the setup byte for byte, a lost word leaves neither row nor report, and while two boxes wait with reports neither New agent nor the Pair page draws a member of either, though each lists both appliances. Drop the reports' insert, and the setup holds none; write the reports before the row's transaction, and a lost word leaves a report; draw a waiting box's report on its row, and the Pair page carries its member |
| at most 16 boxes wait in all and 4 from one peer address, the first frame within 10 s and 288 KiB, and ten minutes from the dial the console closes the connection `expired` | perturbation in `src/link/pairing_tests.rs`, each bound alone, the time bounds shortened: the fifth box from one address and the seventeenth in all are refused `busy`, a silent box and a first line past 288 KiB are closed unanswered and give their places back, and a box past its life hears `expired`. Drop any one bound, and its box is held |
| the server never asks a verb outside the agent's ceiling | perturbation: drop the ceiling check, ask a verb admin-con's hello did not declare, and it leaves the server; and admin-con's half, drop its typed error answer, and it reaches the invoker. **One clause is owed**: check against the row's copy, narrow the ceiling by reconnecting between the check and the enqueue, and an ask outside the new ceiling leaves. The race has no deterministic staging, and the guard is held by review: the check reads the live connection's ceiling under the live map's lock that finds the connection |
| a verb its principal may not ask is refused before an ask | perturbation, in `src/verbs_tests.rs` against the real listener and a fake admin-con: drop the grant check, and an observer's `stop` leaves the server; drop the session's re-check under the hold, disable the person between the gate and the check, and the ask leaves; release the hold before the enqueue, and a revocation commits while the frame of the ask it revoked is still to be sent; reserve the slot under the hold, and a grant's removal waits on a stalled connector; run the ask in the request's own future, and a dropped request loses an authorized ask after its first, and a refusal its record; admit every ask, and a client posting past its share detaches tasks without bound; drop the per-connection cap on persons' slots, and asks parked on the server's own waits take the channel and an opening's `show` waits behind them; read the grants without the deadline, and an ask stalled on the store never answers and keeps its place; answer no grant with 403, and the page tells a stranger the agent exists. The server's `show`-only rule stands in the row of its asks, and the register verbs through the server in their own row |
| a turn its principal may not ask is refused before an ask | perturbation, in `src/verbs_tests.rs`, the verb's held ask on the gate plane: drop the grant check, and an observer places a turn; release the hold before the enqueue, and a revocation commits while the turn is still to be sent. The session's re-check, the admission, the slots and the deadline are the verb row's own instruments, the one mechanism serving both planes, and `src/verbs_tests.rs` shows the hold, the admission, the slots and the deadline on the gate plane once each |
| a role, a grant, or another person's authentication material written by a principal not permitted to write it is refused | perturbation in `src/grants_tests.rs` and `src/keys_tests.rs`: drop the write's admin check at the surface, and a person holding no admin grant has a write audited as begun rather than refused; drop the live admin grant from the transaction's re-check, revoke the grant between the surface's read and the write, and the grant lands; drop the self-grant refusal at the surface, and it is refused only after a record, and drop the store's too, and an admin grants themselves a role; the same for revoking one's own grant, and for editing a role one holds, the admin holding the observer role then adding `stop` to it; take the role's edit outside the store's check, grant the role to its editor between the surface's read and the edit, and the editor widens a role they hold; take a revocation's transaction without the exclusion, have two admins revoke each other's admin grant at once, and no admin remains; drop the last-admin count from a revocation, and the store's refusal of the last enabled admin's grant rests on the own-grant rule alone, and drop that too, and the grant is revoked; drop the version from a role's edit or a revocation, and a second edit from the same page overwrites the first; write a grant as the host principal, and the record names no admin behind it; drop a removal's ownership check, and a person holding two passkeys removes another person's; drop the parse of a submitted person, agent, grant or role name, or the vocabulary's check, and a malformed ask is recorded or is the server's failure rather than refused before any record; drop the resolution of step three (a grant's role, scope, person and agent, a revocation's grant, a role edit's role, or a person write's person), and an admin's unknown reference leaves a begun and failed pair; move it before the first gate, and a non-admin's unknown reference answers not found where a known one answers the refusal, telling them what exists; drop the page's admin check, and a person holding no admin grant reads every grant |
| the host's identity commands write their audit record before any mutation, and an outcome naming it | perturbation in `src/host_tests.rs`: drop any one command's first record (bootstrap, token, reset, grant add, grant remove, role set), and with the first record refused that command writes its rows unaudited |
| the last enabled admin's grant is never revoked, the host's removal included, and two removals cannot both pass | perturbation in `src/host_tests.rs`: drop the count of the admins that would remain, and the last admin's grant is revoked; take the identity transaction without the exclusion, hold one removal between its count and its revocation and ask the other meanwhile, and both land, leaving no admin |
| a role's verbs stay within the vocabulary, and the admin role is never written | perturbation in `src/host_tests.rs` and `src/store/identity_tests.rs`: drop the command's vocabulary check, and a verb outside it reaches the store, refused there only as a fault; drop the command's admin check, and the same; drop the store's vocabulary check, and a role carrying `fly` lands; drop the trigger fixing the admin role, and its verbs are rewritten |
| a grant names an agent exactly where its role is per agent | perturbation in `src/host_tests.rs` and `src/store/identity_tests.rs`: let a server-wide role name an agent in the command, and an admin grant on an agent is taken as server-wide; drop the store's check, and a per-agent grant naming no agent lands |
| every identity check is false, never unknown, on a missing value, and the audit's person is a person | perturbation in `src/store/identity_tests.rs`, one row per check with its guarded member missing, each rolled back: drop the guard on a token's ending, and a token ended with no reason lands; drop it on a person target's identity, and a person target naming no row lands; drop the audit's foreign key to the person, and a record naming no person lands. A role's missing verb needs no guard: `<@` is false, not unknown, on a NULL element, so the vocabulary check refuses it as it stands |
| every target the audit writes is checked by its kind | perturbation in `src/store/identity_tests.rs`, each insert rolled back: drop the passkey target's check, and a passkey target out of its `pk-` shape, or naming none, lands; drop the alert target's, and an alert target out of its `al-` shape, or naming none, lands; drop the declaration target's, and a declaration target out of its `de-` shape, or naming none, lands; drop the authority target's, and an authority target naming a row lands; drop the known kinds, and a target of a kind no check covers lands. The agent's, person's, grant's and role's checks stand in the rows of the audit's checks and the identity checks |
| every verb a person asks has its first record before its frame, and every refusal of one its record | perturbation, in `src/verbs_tests.rs`: send the frame before the record step, and it reaches admin-con though the audit holds no record of it; drop a refusal's record, and a refused verb leaves no trace. The outcome naming the first is written at the door of the server's asks' row, which a person's answer passes through alike |
| every turn a person places has its first record before its frame, naming `turn`, and its outcome only by the gate contract's evidence | perturbation, in `src/verbs_tests.rs`: write `ok` for any close, and a stopped turn reads `ok`; write `failed` for `delivery_lost`, and an unknown outcome reads `failed`; drop the door's shape check, and an answer carrying both a close and a fault is taken. The first before the frame is the record step's, shown on the verb's row and the server's asks' |
| the verb's answer page shows admin's own words, escaped and cut at the alert's bound, never parsed | perturbation, in `src/verbs_tests.rs`, `the_answer_page_shows_admins_own_words`, against the real listener and a fake admin-con: a refused `load` whose stderr carries markup and runs past 2048 bytes, a two-byte character straddling the bound, shows the words escaped, ending before that character and saying it cut, beside the refusal object, and a blank stderr is not shown; drop the stderr from the page, the cut or the escaping, and the case fails |
| an ask through htmx is answered in the pane that asked, with everything the answer page shows, from the one fragment both draw | perturbation, in `src/verbs_tests.rs` and `src/alerts_tests.rs` against the real listener and fake connectors, and `the_answer_page_carries_the_panes_fragment_whole` in `src/surfaces/reading.rs`: answer the htmx ask, turn or choice with the framed page, and `an_htmx_ask_is_answered_in_its_pane_with_all_of_admins_answer`, `a_turn_placed_through_htmx_is_answered_in_its_pane` or `a_decision_chosen_through_htmx_is_drawn_in_its_pane` finds a document in the pane; drop the exit mark, the pretty-printing, the stderr's cut or the first record from the fragment, and the first fails; leave the decision out, and `an_unload_stopped_at_its_save_point_draws_its_decision_in_the_pane` fails; draw the page's answer from markup of its own, and the page no longer carries the fragment; drop an option's htmx attributes, and the choice leaves the page (10 cases, each caught) |
| a refusal is drawn at its own status, in the pane that asked and in the pane a poll re-fetches, and no grant still answers as an unknown agent | perturbation, in `src/verbs_tests.rs`: answer an htmx refusal with its bare words, and `a_refusal_of_an_htmx_ask_is_drawn_in_its_pane_at_its_status` finds no fragment; put the agent's label in a refusal, and no grant answers otherwise than an unknown agent; answer the unconnected turn in admin-con's words, and the pane names the wrong connector; answer a poll's 404 with bare words, and `the_polls_draw_their_refusal_in_their_pane` fails; drop a status from the page's configuration, and `the_agent_page_asks_in_place` fails; in `src/alerts_tests.rs`, answer every finished decision 200, and `a_decision_refused_through_htmx_is_drawn_at_its_status` and `a_decision_refused_after_its_save_point_is_drawn_at_the_refusals_status` find the refusal inside a 200 (9 cases, each caught) |
| the console holds a person's second identical verb while the first is in flight, from its check to its answer, and nothing else | perturbation, in `src/verbs_tests.rs` against the real listener and a fake admin-con: drop the hold, and `a_second_identical_verb_is_held_while_the_first_is_in_flight` finds the second `load` at admin-con; keep the hold past the answer, and the third is held; raise an alert for it, record no refusal, or name no first, and it fails; claim the ask only at its enqueue, and `a_second_ask_is_held_from_the_firsts_check` sends two frames; hold by verb alone or by person alone, and `a_different_verb_and_another_persons_same_verb_are_not_held` holds one; keep the connection's asks beyond it, and `the_hold_ends_with_its_connection` holds the load after the reconnection; leave a claim on the connection when its ask ends before its frame, and `a_claim_ends_with_an_ask_that_ends_before_its_frame` holds the next (11 cases, each caught) |
| past the page's wait an ask through htmx says in its pane when it was taken, as what, and where its outcome goes | perturbation, in `src/verbs_tests.rs`, `past_the_bound_an_htmx_ask_says_so_in_its_pane`: drop the time, the first record, the wait, or the connection's hold from the line, of a verb or a turn, and it fails (6 cases, each caught) |
| the agent page asks in place: each form posts through htmx and without it, each verb on a queue and in a slot of its own outside `#run`, a pending verb form kept through the poll's swap, and the asking line names the wait | perturbation, in `src/verbs_tests.rs`, `the_agent_page_asks_in_place`: put a verb's slot inside `#run`, and the poll's fragment carries it; drop the poll's `abort` or its immediate settle, a verb form's own queue, disabled button, indicator, id or `hx-preserve` (a warned verb's in `transition_tests::the_run_panes_re_read_by_themselves`), or the turn form's dropped second submit or disabled button, and a pending form can be redrawn, pressed again unseen or posted plain; put the verbs back on one queue, and a verb is held behind another's request; name a wait not the bound, and the asking line misstates it; drop the stylesheet's rule, and the asking line never shows; the browser checks of 2026-11-13 and 2026-11-14 under the CSP header hold what the attributes do (16 cases, each caught) |
| the agent page states admin's `[restore]` rule with its source, read at the build's pin | `the_agent_page_states_admins_restore_rule_with_its_source` in `src/reading_tests.rs`: the page carries the rule, its refusal and its two remedies beside the verbs, naming the commit it was read at; drop the statement, and the case fails; and `the_restore_rule_was_read_at_the_builds_pin`: move `CORPUS_COMMIT` alone, and the case fails |
| a verb admin's state table refuses in the row's last reading is warned of beside its form and offered still, read at the build's pin | perturbation, in `src/transition_tests.rs`, `the_agent_page_warns_of_a_verb_the_state_table_refuses`, against the real listener and a fake admin-con: read idle, `load` is warned `AgentRunning` and `save-point` and `unload` are not; read active, `load` and `save-point` are warned; read in transition, both are warned with the lock held and free told apart, dated by the transition; read unloaded, `save-point` alone; each warning names the reading and its date and every form stays; drop the warning from the template, change a cell, or ignore a standing transition, and the case fails; `the_state_table_cells_follow_the_contract_as_read` in `src/surfaces/admin_table.rs`: every cell stands on the words of the contract's section 4.1 as held in `admin-table-5ec7ecf8.md`, and every warning is the derivation's; change a cell or a copy's word, and the case fails; and `the_state_table_was_read_at_the_builds_pin`: move `CORPUS_COMMIT` alone, and the case fails |
| a turn's text is in no audit record and no log line | perturbation, in `src/verbs_tests.rs`: put the text in the first record, and the row carries it; log it at debug in the held section, and the process's capture of every line finds it |
| every person, role or grant written has an audit record naming its principal, and its outcome is a second record naming the first | perturbation, **owed**: update the first record with the outcome instead of appending a second, and an ask whose answer is lost reads as never answered with no trace of the rewrite; write a grant with the audit write dropped, and the grant lands with no record; add a passkey with the audit write dropped, and the write lands with no record; record the material in an authentication write's record, and a read of the audit table is a set of credentials. The server's own asks and a person's verbs and turns stand in their own rows. Lands with the IAM act |
| the server's own asks are audited: every verb frame it sends has a first record committed before the frame enters the channel and an outcome naming it when the answer lands, and it asks `show` only | perturbation, in `src/link/server_asks_tests.rs` against the real listener and fake admin-cons: enqueue the frame before the record step, or where the record failed, at an admission and through `Listener::verb`, and a `show` reaches admin-con with no record; drop the record step's bound, and a store that stalls holds the ask past the silence bound; take the oldest entry of the connection's map of first records rather than the one the answer's id names, and an opening's answer lands as the admission's outcome; race an answered ask's outcome against the close signal, and a revocation landing mid-write leaves its first alone; disarm the guard between the record and the channel as soon as it is installed, and an ask cancelled while its send waits on a full channel keeps its entries and leaves its first alone; arm the guard only once the insert has answered, and a first whose answer is lost after its commit stands alone; drop the outcome lock from the `failed` write, and a first whose commit lands after its answer was lost stands alone; go back to a deny-list of the fault kinds that write no outcome, and a kind a connector invents writes `failed`; drop the door's verb check, and a `load` answer to a `show` ask writes `ok`; land a `show` answer's state whatever its exit status, and a refusal's object lands as the row's state; compute what remains of the admission's deadline before the outcome's write, and an admission whose write passes its deadline completes after it; read the deadline after the landing's poll rather than before it, as tokio's `timeout_at` does at every poll, and a `show` answered past the admission's deadline lands on the row while the connection closes `admission_incomplete` (6 of 20 runs alone, measured 2026-11-11), a landing handed a deadline already past is polled and read as done, and one still waiting when its deadline comes is polled at the timer's wake, where it could take a pool connection and send its statement (`link::listener::bounded_tests`, every run); read the clock at the first poll alone, and the timer's wake polls a waiting landing past its deadline; keep the timer and drop the clock, and a deadline at the instant the bound is asked, which the timer rounds up to its next tick, lets the landing be polled; drop the timer and keep the clock, and a landing that never answers holds the bound past its deadline; poll the landing before the close signal, and a close standing at a poll lets it be polled; classify a verb frame carrying both an outcome and a fault as admin's outcome, and the asker reads a success and the audit `ok` for a contradictory answer; drop the `show`-only refusal, and the server's `load` leaves with no refusal record |
| a store write the server bounds by a deadline is never sent once its deadline has come, so a caller that reports it as not made at its bound is telling the truth | perturbation, in `src/deadline.rs` with no database: poll the write before reading its deadline, as tokio's `timeout_at` does, and a write whose wait ends at its deadline sends at the timer's wake (`a_write_waiting_at_its_deadline_is_never_sent`); keep the timer and drop the clock, and a write handed a deadline at this very instant is polled; tokio's own order is held as a test (`tokios_timeout_sends_a_write_waiting_at_its_deadline`), so an upgrade that reorders it is seen. And at each site, in `src/link/deadline_tests.rs` against the real listener and fake admin-cons, the write held just before the statement that commits it until the very deadline its site bounds it by (`deadline::hold`, a test's lever alone): bound the site's write with tokio's `timeout_at` again, and its row lands while the caller reports it not made, every run: a person's refusal while the ask answers the bound's failure, the server's refusal of a verb but `show` while the verb answers the audit's failure, and a verb's outcome, a first record and the `failed` outcome of a first whose frame never left while each is logged as not written. And in `src/alerting_deadline_tests.rs`, against the alerts' own worker and drainer on a store of their own, the same perturbation lands an alert while the operations log's line names none, a restoration on the lost-contact alert while the worker logs it as not noted, an inbox row's commit, the row gone and its alert raised, while the drainer logs it as not applied, and a row's back-off while the drainer logs it as not backed off. And the class, in `src/timeouts_tests.rs` with no database, this document's election of 2026-11-12: every call of tokio's `timeout` or `timeout_at` in code compiled outside test is held to a list, each entry naming its function and one reason it bounds no write that could commit unreported; add such a call, or put any of the act's nine sites back in tokio's order, and the scan finds it unlisted |
| a person authenticates by passkey, or by a sign-in token where the config admits one, and by nothing else, but for the standing person a config's `no_sign_in_as` names, who is served with no sign-in (section 2.8) | perturbation, through a soft passkey in `src/sign_in_tests.rs`: let the options load every person's passkeys, the counter rule find the credential among anyone's and the opening take any person's passkey, and another person's authenticator answering this person's challenge opens this person's session, each of the three guards holding it alone; take a ceremony without removing it, and the ceremony table's own test in `src/passkeys_tests.rs` finishes one twice, a captured sign-in assertion replayed being refused besides by the counter rule; audit the failed signature, and a stream of bad assertions fills the audit; drop the opening's check of its person, disable the person between the counter rule and the opening, and a disabled person's session opens; look the passkey up by its credential ID at the finish rather than by the identity the ceremony challenged, reset the person and re-enroll the same credential between the options and the finish, and a session opens on the re-enrolled row, and a possible clone whose passkey was removed goes unaudited. No path opens a session but the finish of a verified assertion and, where the config's `sign_in` names `token`, the redemption of a live sign-in token, whose own row is the sign-in token's below, which the standing session's opening takes too, whose own row is the standing session's below |
| the server refuses to start on the listener's faults the design lists, and promises nothing beyond them | perturbation, each start refusal of `docs/project/design-2026-10-07-iam.md` section 3 that concerns the origin and the certificate, against certificates minted at test time in `src/listen_tests.rs`: the origin parsed by `url`, the WHATWG URL Standard a browser parses by, and required to equal its origin's ASCII serialization: drop the equality, and an origin with userinfo, a path or a trailing slash, a query, a fragment, a scheme or host in upper case, a default port written, a port with a leading zero, an IPv6 address not in its canonical form, a host a browser reads as an IPv4 address written otherwise than in dotted decimal, or an internationalized name not in its ASCII form starts, each a value no browser sends, so every state-changing request would fail the `Origin` comparison; compare the Unicode serialization instead, and an internationalized name starts in its Unicode form; keep the brackets of an IPv6 host in the name check, and a certificate for that address is refused; let `http` through off `localhost`, and the server listens on an origin where no ceremony can run; drop the refusal of an `https` origin with no certificate and key, and the listener serves it in the clear; drop the pair check, and a key that does not pair with its certificate starts; drop the name check, and a certificate for another host starts against the origin; drop either half of the validity check, and an expired or a not-yet-valid certificate starts; drop the warning, and one expiring within fourteen days starts silently. And the listener itself: let the binary serve plain where a certificate and key are configured, and `tests/startup.rs` (ignored, the real binary, started with a certificate minted at test time) gets no answer over TLS and a surface's answer in the clear; take each handshake on the accepting task, and a client that connects and never speaks stalls the next client's handshake in `src/listen_tests.rs`; drop the permit taken before each accept, and with the cap held by silent clients the next connection is accepted at once rather than waiting for a silent one's bound, at a small cap and bound the test sets; the same file shows a TLS client a surface's answer and a plain request none. And the listener's log, against a log captured in `src/listen_tests.rs`: log a client's certificate alert at debug, and a browser refusing the certificate leaves the operator nothing at the default level; warn of every one, and a second alert within the interval warns again; take every failed handshake for a certificate alert, and a plain client warns. With a certificate and no origin, the pair and the period are checked and the name check waits for an origin. A fault the list does not name, a certificate unfit for server authentication among them, is not this row's: the browser's refused handshake shows it |
| the server refuses to start on the relying party's faults the design lists | perturbation, each refusal its own case in `src/listen_tests.rs`: drop the refusal of an `rp_id` with no `origin`, or of an `origin` with no `rp_id`, and the server listens with passkeys no browser will use; drop the refusal of an empty `rp_id`, or of one that is an IP address, bracketed or not, and every ceremony fails with the browser's `SecurityError`; drop the refusal of an origin whose host is neither the `rp_id` nor under it, or take a bare suffix for a domain under it, and an origin of another registrable domain, or one the `rp_id` sits under, starts; drop the requirement that the `rp_id`, parsed by `url` as a browser parses a host, equal its domain's ASCII serialization, and an `rp_id` in upper case or with a Unicode label starts, the config and what the ceremonies send the browser no longer one fact. A public suffix as the `rp_id` is not this row's: the browser's failure at the first ceremony shows it |
| a person's name is unique in its canonical form at enrollment | perturbation in `src/host_tests.rs` and `src/store/identity_tests.rs`: compare names as given, and a second person bootstraps as `ADA` beside `Ada`, as full-width letters, or with an accent composed where the first decomposed it, so name-first sign-in would find two |
| a person is named by identity only in an identity's whole shape, and no name takes it | perturbation in `src/host_tests.rs`: read any `pe-` argument as an identity, and a person named `pe-alice` is not found by name; take a name of an identity's whole shape, and it lands, shadowing the person whose identity it spells |
| the host's write of a role refuses a stale version | perturbation in `src/host_tests.rs`: drop the version from the role's update, hold one write after its read while another commits, and the held write overwrites the other's verbs. A grant's removal carries its version too; the re-check of its liveness under the exclusion already refuses a grant another removal revoked, so the version adds no instrument of its own there |
| a person's name stays unique in its canonical form at rename | perturbation in `src/admin_tests.rs`: drop the check at rename, and a rename to a name another person's form already holds, in case or in width, fails at the store's key as a fault rather than refusing; drop that key too, and it lands; leave the person's own row in the check, and a person renamed to their own name in another case is refused |
| an admin's write to a person is refused without a live admin grant, re-checked in its transaction, never on their own row, never leaves no enabled admin, and a disable revokes the outstanding token | perturbation in `src/admin_tests.rs`: drop the page's admin check, and a person holding no live admin grant reads every person; drop the write's admin check at the surface, and such a person's write is audited as begun rather than refused; drop the live admin grant from the transaction's re-check, revoke the grant between the surface's read and the write, and the write lands; take the disable's transaction without the exclusion, have two admins disable each other at once, and no enabled admin remains; drop the session's standing from the re-check, and the second of those disables is refused only as the last admin; drop the count of the admins that would remain, and the last enabled admin is disabled; drop the disable's or the rename's own-row refusal, and an admin disables or renames themselves; drop the token's revocation from the disable, and a disabled person's token stays live; drop the passkey check at the admin's token, and a token is issued for a person holding a credential; drop the name's check at the admin's enroll, and a taken name fails at the store's key as a fault rather than refusing; drop the version from the rename, and a rename from a stale page lands; drop the identity shape's refusal from the rename, and a name spells an identity; drop the first record, and a write lands unaudited; drop `no-store` from the token's answer, and it may be cached; drop the parse of a submitted identity at the boundary, at any of the four writes naming a person, and a malformed one is the server's failure (500) rather than the ask's (400); drop it at a passkey's removal, and the audit's passkey target check refuses a malformed one as the server's failure (500); drop that check too, and a malformed passkey lands an audit row as the removal's target |
| an admin write runs from its first record to its outcome in a task the request cannot cancel | perturbation, one test per surface file, each of the twenty-two writes in turn: its request dropped while its first record is held (`READ_HOLD`, at `first_of`), the write lands, its first record is answered by its `ok` outcome, and the next page view reads the state it left. `src/admin_tests.rs`: the five writes to persons. `src/grants_tests.rs`: grant add, grant remove and role set. `src/agents_tests.rs`: register, rotate, revoke and retire, a register's and a rotation's two client configs held for the session that minted them. `src/hugging_face_tests.rs`: connect, check and disconnect. `src/model_pull_tests.rs`: a pull's cancel, the puller still told.  `src/setup_tests.rs`: the Pair page's write; New agent's entry in `src/enrollment_tests.rs`. `src/setup_models_tests.rs`: a pick, its pull run to verified, and the adapter's drop. `src/setup_place_tests.rs`: a placement and Confirm. Run step four in the request's own future (`admin::step_four` awaiting it in place), and the first write's outcome never comes in each of the nine tests. Leave the cancel's signal out of its task, and the next pull waits behind the cancelled one (each measured) |
| an admin write's step four is bounded from its place until its COMMIT is sent, never sends one past it, and runs to its end once it has | perturbation through the real router, session gate and store, the bound shortened. `src/deadline.rs`, `a_step_whose_commit_went_out_runs_past_its_deadline`, `a_step_short_of_its_commit_at_its_deadline_is_never_sent` and `a_mark_outside_a_bounded_step_is_no_mark`: the mark set by `store::commit` alone ends the bound. `src/admin_tests.rs`, `an_admin_write_stalled_past_its_bound_never_commits`: a rename held just before its COMMIT to its very deadline, the bound 1.5 s, is answered 503 at the bound, the hold never let go, the name stands, its first record reads with no outcome, and no connection stays lent or transaction open; a retry then lands. `an_admin_write_whose_commit_answers_past_its_bound_is_answered_as_made`, `a_token_whose_commit_answers_past_its_bound_is_shown_once` (`src/admin_tests.rs`), `a_rotation_whose_commit_answers_past_its_bound_hands_its_pair_over` (`src/agents_tests.rs`) and `a_cancel_whose_commit_answers_past_its_bound_reaches_the_puller` (`src/model_pull_tests.rs`): each held just after its COMMIT answered until past the deadline, and each answered as made, the name changed, the token shown once and live, both configs handed over and the new one admitted, the puller told and its held pull stopped. Their converses, `a_token_stalled_before_its_commit_is_not_issued`, `a_rotation_stalled_before_its_commit_is_not_made` and `a_cancel_stalled_before_its_commit_is_not_made`: held just before the COMMIT, each answered 503 "not made", the COMMIT never sent and nothing changed. `src/grants_tests.rs`, `a_dropped_grant_add_never_lands_after_its_retry_and_a_removal`: the add's request dropped while held before its first record, the bound 3 s, a retry lands and a removal follows before the deadline step four recorded, step four reports the first dropped, its hold is let go, and the removal stands, the add's one first record the retry's. Bound step four with `deadline::before`, and the four answered-past-the-bound tests fail, answered 503 "not made". Await it with no bound, and the held COMMITs go out, the stalled rename landing and the token issued, the rotation made and the pull cancelled with no 503, and the late grant is never reported dropped. Bound it with tokio's `timeout_at`, and both sets fail, the holds before the COMMIT let go at the deadline (each measured 2026-11-18) |
| a credential ID belongs to one passkey of one person | perturbation in `src/passkeys_tests.rs` and `src/keys_tests.rs`, through a soft passkey: drop the addition's check of a credential ID already held, under the identity exclusion, and a registration whose ID another person holds fails at the store's key rather than refusing, its grant spent either way; drop that key too (the passkey table's primary key on the credential ID) with the checks, and the ID lands a second passkey row, so one credential signs in as either person |
| a signature counter that did not rise refuses the sign-in, and the stored passkey is updated by a locked read, merge and write | perturbation in `src/sign_in_tests.rs`, the counter rule driven through its `Assertion` seam where a soft passkey cannot reach: drop the library's `CredentialPossibleCompromise` arm, and a clone's sign-in is refused unaudited; swallow the error where the possible clone's refusal cannot be recorded, and it answers the ordinary refusal over a record the audit lost; drop the rule's own comparison, and a counter raised between the options and the finish signs in; drop the write of the merged passkey, and the stored counter never rises; drop the row's lock, and of two concurrent assertions with one nonzero counter both succeed, and a concurrent assertion erases another's backup-eligibility upgrade; apply the refusal to a zero counter, and two zero-counter assertions are refused; drop the rule's commit, and the counter does not persist where the opening then fails |
| a signature counter that did not rise refuses the fresh assertion before adding a passkey, its update committed before the addition's | perturbation in `src/keys_tests.rs`: drop the library's `CredentialPossibleCompromise` arm at the fresh assertion, and a clone's assertion is refused unaudited; the rule's own comparison is the one sign-in's row shows, by the same function. The counter's transaction commits before the grant is minted and the grant is held in memory alone, so no addition's failure can roll it back |
| a session carries a person and the method that opened it, ends where its person does or, where a passkey opened it, its passkey does, and its cookie is neither readable by script nor carried by another site | perturbation, against sessions opened in the store in `src/surfaces/gate_tests.rs`: drop `HttpOnly`, `Secure`, `SameSite=Strict` or `Path=/`, or set the cookie under another name, and the cookie's test finds it changed; read the old `weaver_session` name too, and a claimed-name cookie names a session; drop the check of a session's close, of its person's disable, of its passkey's presence, of the absolute limit or of the idle limit, and a session so ended is served; read a session no passkey opened as one whose passkey is removed, and a session a sign-in token opened ends at its first use, and re-check a write's session by its passkey alone, and every write under such a session is refused as its authority gone (`src/sign_in_token_tests.rs`); name the passkey by its credential ID rather than its own identity, reset the person and enroll the same credential again, and the session opened before the reset is served; leave the row open where a use finds it ended, and the next read finds it open; drop the `Origin` check, admit a request with no origin configured, or take the first of two `Origin` headers, and a POST from another origin changes state; refresh the last use unconditionally, and two uses within a minute write twice and a time ahead of the clock moves back; close unconditionally where a read found a session ended, hold a use between its read and its close, refresh the session from another request meanwhile, and the refreshed session is closed on the stale read (`src/surfaces/gate_tests.rs`); drop the absolute limit's seven-day bound, and an absolute limit of the largest integer a config holds loads (`src/config.rs`), an interval the database cannot make at every use; drop the idle limit's five-minute floor, and an idle limit of 30 seconds is accepted at load (`src/config.rs`), where a session in active use would end; and a session used every 50 seconds is held open at the floor itself (`src/surfaces/gate_tests.rs`); let sign-out leave the row open, and the cookie it cleared still names a session; write the person's name as the author, or resolve every member as a claim, and an authored row stops naming its person or their current name; let a host's `--author` claim of the whole `pe-` shape through, and each register verb and identity command acts on it (`src/link/verbs_audit_tests.rs`, `src/host_tests.rs`), its claim then resolving as that person. `tests/startup.rs` (ignored, the real binary) reads The Record under a person's session, refuses `POST /sign-out` at the `Origin` check with the session's cookie and without, and refuses a `POST` to a path no route serves at the same check |
| the `Origin` check's refusal is a page under the masthead saying why, naming the address sent and the configured origin with a link to it, and an htmx request is answered the refusal alone; each carries the surfaces' script policy, and an address carrying markup is drawn escaped | perturbation in `src/surfaces/gate_tests.rs`, `the_origin_refusal_is_a_page_with_a_way_back`: answer bare text again, and the page is not framed; drop the link, and it is missing; answer an htmx request the whole page, and the fragment holds the masthead; drop the policy from the refusal, and it carries none; draw the address sent unescaped, and a crafted address's script tag stands raw in the page (each measured 2026-11-28); a refused post changes nothing, and with no origin configured the page says so and links nowhere |
| a passkey is added only after a fresh assertion, and a person's last is never removed | perturbation in `src/keys_tests.rs`: start a registration with no grant, and a session alone adds a passkey, a stolen cookie gaining access that outlasts it; drop the grant's binding to its session, and another session of the same person spends a grant it did not earn; drop the refusal of the last, and a person removes their last passkey; drop the addition's re-check of its session and of the passkey that earned its grant, hold the addition after its session read, run the host reset, and the device the reset cut off lands while the reset's token is stranded; drop the re-check of the passkey that earned the grant alone, remove that passkey while the session stands, and the addition lands on a removed passkey's grant; drop the removal's re-check of its session, and a removal asked under a session that no longer stands lands; take the removal's count outside the identity exclusion, hold one removal after its count, and two concurrent removals of the last two both land; list passkeys without the session's person, and the page shows another person's. A grant is taken once by the ceremony table, whose own test shows it |
| an enrollment token is issued only for a person holding no passkey, lives at most seven days, is kept as its digest, and is its person's one live token | perturbation in `src/host_tests.rs`: drop the passkey check, and a token is issued for a person holding a credential, which an admin could redeem over theirs; drop the command's lifetime bound, and a token past seven days is refused only by the store, as a fault; drop the store's lifetime check, and a row past seven days lands; store the token in the clear, and a read of the token table is a set of usable tokens; leave an earlier token live when issuing, and the newest is refused against the one live token per person. And in `src/config.rs`: configure a lifetime past seven days, and it is taken |
| a sign-in token is issued by the host alone and only where the config names `token`, lives at most an hour, is kept as its digest, is its person's one live token, is revoked by a disable or the host reset, and opens one session, by its person's name, naming its method and no passkey; and a person issued one takes an enrollment token from the host alone | perturbation in `src/sign_in_token_tests.rs`: drop the command's refusal where the config names no `token`, and a server configured as before issues one; mount the token's route whatever the config, and such a server serves it; drop the store's lifetime check, and a row past an hour lands; store the token in the clear, and a read of the token table is a set of usable tokens; leave an earlier token live when issuing, and the newest is refused against the one live token per person; drop the redemption's match on a token still live, and one token opens two sessions, one after the other or two at once; drop the check of the name, and a token signs in under another person's name; drop the expiry, and an expired token signs in; drop the check of its person, at the lookup and at the opening, and a disabled person's token opens a session; drop the disable's revocation, and a token issued before a disable signs in after an enable; drop the host reset's revocation, and a token printed before a reset signs in after it; drop the admin's refusal, and an admin issues an enrollment token for a person who signs in by token; drop the revocation at a sign-in token's issue, and an admin's enrollment token issued before it still starts an enrollment after; drop the session's check of its method against its passkey, and a session of a passkey's method naming no passkey lands. And in `src/config.rs`: take an empty `sign_in` or one naming a method twice, and it loads |
| where the config names `no_sign_in_as`, every browser request with no cookie is served as that one person through one standing session, opened by the sign-in token's own path; a config naming none serves no one without a session; the start refuses a person unknown or disabled; a refusal while the server runs writes no audit record; a person named by `pe-` identity is served; two first uses open one session, and a use the held session serves waits on no opening; an opening ends the person's other tokens | perturbation in `src/standing_tests.rs`: drop the standing person's turn in `gate::session`, and The Record asked with no cookie links to sign-in; drop it in `gate::session_in_background`, and a poll reads no one; build the policy without the standing person, and nothing is served; let the start's check refuse nothing, and an unknown and a disabled person pass it; let the opening's read refuse no disabled person, and twenty uses write forty audit records; match the redemption on the config's spelling, and a person named by `pe-` identity is never served; hold the opening lock across every use, and a served use waits on an opening; drop the second look under the lock, and eight first uses open eight sessions; drop the sign-in token issue's revocation of the enrollment token, and one stays live across an opening. And in `src/config.rs`: take an empty name, or a name with a `sign_in` that does not name `token`, and it loads |
| `GET /` sends a browser to sign-in without a session, and with one to the Agents list, `/agents`, admin or not; every sign-in lands there too | perturbation in `src/sign_in_token_tests.rs`, `the_root_sends_a_browser_on`: a request with no cookie and one whose cookie names no session are sent to sign-in, and a person without the admin grant and an admin each land on `/agents` from the token's sign-in and from `GET /`; in `src/sign_in_tests.rs`, `a_person_enrolled_signs_in_and_the_session_serves`, a passkey's sign-in names the same next page for each; and in `src/standing_tests.rs` the standing person, an admin, is sent to `/agents`. Send every session to `/pair`, or to The Record, and all three fail (each measured 2026-11-28) |
| an enrollment token is single-use and redeemed only within its lifetime | perturbation, against a soft passkey (`webauthn-authenticator-rs`, a dev-dependency) in `src/passkeys_tests.rs`: drop the token's expiry, its end, its person's enable or the person's holding no passkey from what makes a token redeemable, and that token starts a ceremony; drop the transaction's re-check, and a passkey appearing between the options and the finish leaves the person holding two; leave the token unended at the redemption, and it redeems again; drop the check of a credential ID already held, and the finish fails at the store rather than refusing. A redemption sets no cookie and writes no session row, which the end-to-end test asserts |
| an enrollment token is 32 bytes of the operating system's cryptographic randomness | perturbation in `src/store/identity_tests.rs`: draw bearers from a counter, and consecutive bearers share a prefix, the next guessed from the last |
| a ceremony identity is drawn as every bearer the server issues is | perturbation in `src/passkeys_tests.rs`: draw ceremony identities from a counter, and consecutive identities share a prefix, the next guessed from the last |
| the session bearer is drawn the same way | perturbation in `src/sign_in_tests.rs`: draw session bearers from a counter, and consecutive bearers share a prefix, the next guessed from the last |
| no statement this crate issues can rewrite, remove or truncate an audit record | perturbation in `src/store/audit_tests.rs`, each statement in a transaction the test rolls back: drop the row trigger, and an update rewrites a record and a delete removes one; drop the truncate trigger, and a truncate empties the audit. The triggers guard this crate's code paths, not a process dropping them with the owner's rights, which section 2.13 puts outside the threat model |
| every register verb writes its audit record before it acts, and an outcome naming it | perturbation in `src/link/verbs_audit_tests.rs`: drop any of the five verbs' first record, and with the first record refused that verb acts anyway, unaudited; write `authority init`'s first record after the act, and with it refused the authority is created without one; drop the outcome, and a verb's first record stands unanswered; let the inspection before the first record make the agent's directory, and with the first record refused a directory stands that nothing audited; discard a stale half pair during that inspection, and with the first record refused the pair is gone unaudited; name the agent a rotation was asked by instead of the row whose retained pair it publishes, and the record names a retired row. And in `src/store/audit_tests.rs`: insert into the audit from a second file, and the test reading the tree for one writer finds it; drop the index of one outcome per first record, and a first record is answered twice |
| a record's principal and its method agree | perturbation in `src/store/audit_tests.rs`: drop the check, and a host record carrying a person's method lands |
| every check of the audit is false, never unknown, on a missing value | perturbation in `src/store/audit_tests.rs`, one row per check with its guarded member missing, each in a transaction rolled back: drop the guard on the outcome, and an outcome record with no outcome lands and takes its first record's one outcome; drop it on an agent target's identity, and an agent target naming no row lands; drop it on a person's identity, and a person nobody can name lands |
| the admin role grants no action on any agent | perturbation, in `src/verbs_tests.rs`: let the server-wide admin grant carry verbs on every agent, and an admin holding no grant on an agent asks `show` of it |
| reading an agent takes a grant on it | perturbation in `src/reading_tests.rs`, against a real listener: drop the list's grant filter, and a person sees an agent they hold no grant on; drop the page's grant check, and a person holding no grant on an agent reads its row and its live window; answer the agent without a grant differently from an unknown one, and the page is an oracle for agent identities; give the admin's register view the door and the load state, and an admin with no grant reads an agent's state |
| an open live view ends within its bound of what ended its session or grant | perturbation in `src/reading_tests.rs`, the re-check's interval set short: drop the stream's re-check, and a view stays open after its grant is revoked by the host, its person disabled, or its session signed out; drop the grant from the re-check, and the revocation alone leaves it open; drop the view's watch on its viewer, and a view dropped on a quiet agent keeps its task and its subscription to the window until its session or grant ends; send plainly instead of racing each send against the re-check, fill the channel with a reader that never reads, and revoke the grant, and the view stays open past its interval; drop the body's gate, and the events queued before the cut drain to a reader resuming after it |
| a trace kind or content block this repository does not know passes through the relay, the window and the live view, and raises nothing | perturbation in `src/reading_tests.rs`, karl's admin-con run on its real config against a fake relay and the real listener, relaying a `model.unrecovered_call` record and a `message.assistant` record whose content holds an `unrecovered_call` block (`toddwbucy/WeaverAgent#136`): refuse at the listener a kind outside the ones it reads, and the window and the live view never hold the record; turn a record holding a content block of a type admin-con does not know into a mark where it parses the record, and the window and the view carry the mark in place of the record |
| the ceremonies in flight are bounded, each expiring and used once | perturbation in `src/passkeys_tests.rs`, on a paused clock: drop the cap, and a sixty-fifth ceremony starts; take a ceremony without removing it, and it finishes twice; drop the expiry, and a ceremony past five minutes is taken; keep expired ceremonies against the cap, and the table refuses while none is live |
| the WebAuthn library links into the server binary alone | measurement and perturbation in `tests/connectors_link.rs`: `ldd` on the connectors as `cargo test` builds them finds no `libcrypto`, and on the server binary finds it, which shows the reading; and the package's normal graph without the default features holds no `openssl-sys` and no `webauthn-rs`, the build CLAUDE.md gives for agent boxes. Make the library a dependency the feature does not carry, and the graph holds it |
| the admission's `show` is required only where the ceiling grants it | perturbation: ask `show` at every admission, and an agent whose ceiling grants no `show` is closed `admission_incomplete` at every reconnection and never stays admitted; skip it where it is granted, and the row reads the last process's state as current |
| the ceiling declared in the hello is exactly what the weaver-admin service's `grants` answer names, among the eight verbs (section 7.2) | perturbation in `src/link/service_invoker_tests.rs`, against the fake service, `the_grants_are_the_services_list_and_every_refusal_names_its_word`: answer `grants` with the eight verbs whatever the service names, and a verb it does not grant is declared (measured 2026-11-27) |
| admin-con opens the trace on the weaver-admin service's socket, and every refusal of the opening is a closed door, never a refusal of the position, with one entry per change of a word that says admin-con is at fault (section 7.2) | in `src/link/admin_con_tests.rs`, against the fake service spliced to the fake relay: `a_relay_that_died_closes_the_door_with_no_mark_and_no_alert` (the service's `open`, a close before the header, then `relay_unreachable`), and `a_refused_trace_opening_is_a_closed_door_with_one_entry_per_change`, and `every_word_refusing_a_trace_opening_is_a_closed_door` over the seven words a trace opening can meet, spelled as the contract's table has them; perturbation: map `relay_unreachable` to the relay's refusal, and the first test's window carries a mark of the offset's refusal (measured 2026-11-27) |
| a close before the trace's header is confirmed once, and a relay whose window passed is admitted at the same offset with no mark; under a deadline only with room, and a confirming opening with no header by the margin is a closed door with the position kept (section 7.2) | perturbation in `src/link/admin_con_tests.rs`, `a_close_before_the_header_is_opened_once_more_and_a_passed_window_admits_it`: drop the confirmation, and the close is read as the refusal, the file relayed again from its start (`[1, 2, 1, 2, 3]` for `[1, 2, 3]`; measured 2026-11-27); under a deadline, against the fake service, `a_close_under_a_deadline_is_confirmed_only_with_room`: drop the room's check, and a second opening is made with too little room and admitted; `a_confirming_opening_that_runs_out_of_time_is_a_closed_door`: read the timeout as the relay's refusal again, and a slow relay is a refusal of the position; drop the margin, and the second opening runs to the caller's own deadline (each measured 2026-11-27) |
| a verb asks the weaver-admin service on a control connection of its own, every word that can answer it placed, and after a drop its run read by the service's `run` answer (section 7.2) | tests in `src/link/service_invoker_tests.rs` against the fake service, `every_word_at_a_verb_is_placed` reading the fourteen words a verb can meet and each row of the drop table in a test of its own; perturbations: read the service's `busy` as `fault`, and `every_word_at_a_verb_is_placed` is red; read another `instance` as "did not run", and `a_restart_after_a_drop_is_unknown` answers `not_started`; set the baseline aside, reading a drop with no id held by its verb alone, and `a_drop_after_a_show_or_a_fresh_start_takes_no_earlier_end_as_its_own`, `no_socket_for_the_bound_after_a_drop_is_unknown` and `a_poll_refused_for_good_is_unknown_and_a_passing_word_waits` each answer an earlier run's outcome as the later `load`'s; send a dropped `show` to the drop table, and `a_dropped_show_is_unknown` answers `not_started`; in `a_refusal_after_started_or_by_an_unknown_word_reads_the_run`, drop the guard on the held id, and a refusal after `started` answers `busy`, and read every word but `ask_outstanding` as a refusal before the start, and a word no verb's refusal holds answers `not_started` (each measured 2026-11-27) |
| a verb the service refuses `not_granted` is audited `failed`, never run, and raises a failure rather than an unknown (sections 2.13, 2.14) | perturbation in `src/link/service_invoker_tests.rs`, against the real listener, `not_granted_is_audited_as_never_run`: leave `not_granted` out of the listener's `NEVER_RAN`, and the outcome stays unwritten (measured 2026-11-27) |
| a connector never acts on the agent: admin-con's stop invokes nothing | perturbation in `src/link/admin_con_tests.rs`: restore the orderly stop's `unload`, and a shutdown with `unload` in the ceiling invokes it. And against the fake service in `src/link/service_invoker_tests.rs`, where the grants name `unload`, the stop asks nothing, and with a run in flight it waits for the run and asks nothing after it |
| raising an alert never waits on the store or the log | perturbation in `src/alerts_tests.rs`: wait on the full queue in the raise instead of dropping, and with the worker held a refused verb's answer is held behind it and the raises time out |
| one open alert per agent, kind and subject, its count right under concurrency | perturbation in `src/alerts_tests.rs`: drop the open alert's index and the insert's conflict clause, and sixteen raisers at once leave sixteen alerts; drop the conflict clause alone, and a repeated refusal is never counted on the open alert |
| an acknowledgement names the version it read, and only a person holding `operator` on the agent acknowledges | perturbation in `src/alerts_tests.rs`: drop the version from the acknowledgement's write, and an acknowledgement naming a version a repeat has moved lands; drop the `operator` check, before the record and in the transaction, and an observer's acknowledgement lands |
| an authorization refusal raises no alert, and no alert is raised on behalf of a person holding no grant on the agent | perturbation in `src/alerts_tests.rs`: raise a `refused` alert for no grant or a grant without the verb, past the authorization's gate as well (either guard alone holds), and a refused person's ask raises one; raise a system refusal whether or not the authorization stood, and a person holding no grant whose ask stalls before the check raises a `refused` alert and an operations-log line on the agent |
| the server's own `show` in flight at a teardown raises no `unknown` | perturbation in `src/alerts_tests.rs`: keep it among the in-flight unknowns, and a cut with the server's `show` in flight raises an `unknown` beside the lost contact |
| choosing a prompt's option without a grant answers as an unknown agent | perturbation in `src/alerts_tests.rs`: resolve the alert before the grant check, and a person holding no grant tells a real prompt from an unknown one |
| a plane the server cannot reach is a banner for the agent's grant holders alone, re-read by the page | perturbation in `src/alerts_tests.rs`: drop the grant scoping of the unavailable planes, and a person holding no grant sees another agent's banners; drop the grant check from the connectors' fragment, and such a person reads its connectors and their last-heard time |
| a fragment's re-fetch leaves the session's last use as it was | perturbation in `src/alerts_tests.rs`, `a_poll_leaves_the_sessions_last_use_as_it_was`, over the banners, the connectors and Run's panes: refresh the last use at a background read, or read Run's panes through the page's session read, and a poll moves it, so an open tab holds an idle session open |
| the agent page's load state and verbs are one fragment, re-fetched every 15 s through the grant scoping | perturbation, in `src/transition_tests.rs`, `the_run_panes_re_read_by_themselves`, against the real listener and a fake admin-con: the page wraps both panes in the fragment's trigger; the fragment is the page's own panes, kept from every cache; a state written between two fetches shows at the second, its warnings with it; a person holding no grant reads 404, a malformed identity 400, an ended session 401; drop the trigger from the page, drop the grant check, or render the fragment from another view, and the case fails |
| an answer refused at the door leaves its act's outcome unknown, and raises its alert | perturbation in `src/alerts_tests.rs`: leave the refused answer's ask out of the teardown's drain, on the admin plane or on the gate plane, and a `load` answered naming another verb, or a turn answered with both a close and a fault, raises only the lost contact |
| a plane's loss is ordered before the restoration that follows it | perturbation in `src/alerts_tests.rs`, the teardown held after its row is released: raise the loss after the teardown rather than where the entry comes out, readmit in the gap, and the lost-contact alert ends unrestored while a connection stands |
| a line of the box's `admin.log` raises an alert only where it did not come through WeaverWeb | perturbation in `src/entries_tests.rs` and `src/link/admin_con_tests.rs`: drop the own check at the server, and a refusal admin-con's own invocation met raises its alert again from its line; take every line as another party's at admin-con, and an own line sent end to end through the real admin-con and the fake service raises one; judge `own` by the line's uid against admin-con's own again, in `src/link/admin_log_tests.rs`, and the service's judgment is lost (measured 2026-11-27); put the whole line back in the alert's detail, and another party's refusal shows the line's uid and command line to every grant holder |
| a connector's entry is taken once, though it is sent again, and acknowledged only once durable | perturbation in `src/entries_tests.rs`: drop the run's mark, and an entry resent on a new connection is logged twice; read on past an entry the store did not take, and the next entry moves the mark past it, so its resend is taken for a duplicate and never logged; acknowledge without writing the entry's row, and 1,000 entries acknowledged while the drainer is held are never logged; delete a row whose line failed, and that entry's line is lost; drop the inbox's backoff, and rows that keep failing hold the entry behind them forever; keep the entry as `jsonb`, or leave a NUL in an alert's text, and an entry carrying a NUL is never applied; raise a row's alert in a transaction apart from its record on the row, fail the record, and the retry raises it again; drop the claim, and two drainers on one store write rows' lines twice; leave the drainer out of its listener's tasks, and a stopped listener's drainer applies rows after its stop; end the alerts' worker before the connections at a stop, and a teardown's unknown and its line are lost; skip a blank line of `admin.log`, and it is no entry; drop the connector's resend, and a window whose acknowledgements the server dropped stalls the pump for good; restart the resend's timer at every wake, and a line every quarter of the bound postpones it for as long as the stream lasts; choose due rows by their identity alone, and an entry behind seventy slowly failing rows starves; send an oversized `admin_log` entry in the failure shape, and the door refuses it at every resend |
| admin-con reads `admin.log` through the service's `log` connection: each message its entry, every gap a discontinuity, `log_behind` reopened at once and a second with no line since on the backoff, only a connection that proved itself resetting the backoff, `log_unread` one entry per change, and a word outside a kind's shape a fixed kind (sections 2.14, 7.2) | perturbation in `src/link/admin_log_tests.rs`, against the fake service: drop the discontinuity at an opening admitted after a refusal, and the gap reads as continuous; raise the failure at every refused opening, and the retries raise one each; keep the word's memory across an admission, and the same word after it raises nothing; reset the backoff at every admission, and a service admitting and closing at once is reopened every half step; reopen at once after every `log_behind`, and the second comes with no wait; and in `src/link/admin_con_tests.rs`, against the real listener, give `service_<word>` for any word, and a word outside the shape closes the link at every reconnection (each measured 2026-11-27) |
| a connector's backlog of entries is bounded, its drops counted and reported | perturbation in `src/entries_tests.rs`: drop the bound, and a backlog past it holds every entry |
| the door checks an entry once, its source on the plane's allow-list | perturbation in `src/entries_tests.rs`: give the gate plane the admin plane's sources, and gate-con's entry claiming `admin_log` is taken and classified rather than refused as malformed |
| a load that reset the agent is a `data_lost` alert, raised once | perturbation in `src/entries_tests.rs`: drop the reset check, and the trace's `load` event carrying `reset` raises nothing |
| a `show` answering `in_transition` claims no state, and the next state ends it | perturbation in `src/transition_tests.rs`: write the load state from an `in_transition` answer, and the row reads a state admin never claimed; let a state leave the transition standing, and the page shows a transition over a newer state; let a turn's close end it, and the page reads `idle` with no transition while the unload still runs; drop the constituents from the transition, and the leftovers' pids vanish from the row and the page |
| every close of the trace door asks `show` where the ceiling grants it and admin-con's hello stated `close_show`, as the server's audited ask holding nothing, and while the door stays closed and it answers `in_transition` asks again at most three times, each 5 s after the answer before it, never stretching the silence bound; and admin-con's hold ends at the landing of any `show` it served under it | perturbation, in `src/link/run_end_tests.rs` against the real listener and admin-con, a fake relay and a fake invoker, and in `src/transition_tests.rs` against the real listener and a fake admin-con: drop the close's `show`, and a run ended with its `unload` relayed, one ended without it, and a crashed run each keep the event's state, and a relay's hiccup asks nothing at its close; ask it whatever the ceiling, and a `show` outside it is asked; drop the re-ask, bound it at one, or leave it unbounded, and `in_transition` once, twice or past the bound reads otherwise; re-ask at once, or measure its gap from the ask, and with each answer held a gap after its ask a re-ask stands closer than the gap to the answer before it; keep it past an opening, and a fourth is asked; re-ask after a state, and a fourth is asked once a state answered; ask a second `show` at an opening, and a relay's hiccup asks four; start the silence window again at a re-ask, and a silent admin-con stands a re-ask's gap past the bound; ask it whatever the hello states, and `an_admin_con_stating_no_capability_is_asked_no_show_at_a_close` finds the frame; close an older admin-con's connection at a close, and the same test finds it closed; read the capability without the ceiling, and `a_ceiling_without_show_asks_nothing_at_the_close` finds a `show` asked outside it; keep admin-con's hold for its first `show` alone, and in `a_show_met_while_an_opening_is_measured_never_holds_the_verbs` a re-ask met while an opening is measured holds the person's `load` unanswered (18 cases, each caught) |
| a state by event under a door that closed at or after it says so on the load state, the warning beside a verb and the constituents, each to the millisecond, until a `show` reads it, and says `show` is outside the live ceiling where it is, and that nothing reads it where the live admin-con states no `close_show` | perturbation, in `src/transition_tests.rs`, `a_state_by_event_under_a_closed_door_says_so` and `a_state_by_event_under_a_closed_door_without_show_says_nothing_reads_it`, against the real listener and a fake admin-con, and `src/surfaces/admin_table.rs`, `a_state_by_event_stands_under_a_door_that_closed_at_or_after_it`: drop the line from the load state, the warning or the constituents, or date it to the second, and the page says the state as if it were current; compare strictly, drop the source or drop the door's state, and a close in the state's own millisecond, a state by `show` or an open door reads otherwise; say that `show` reads it whatever the ceiling, and the page claims a read nothing makes; in `a_transition_read_after_the_close_takes_no_line_on_the_warning_or_the_constituents`, let the warning take the line under a transition, and it dates the transition by the event, or let constituents read after the close take it, and the page says nothing has read them since; in `a_state_by_event_under_a_door_an_older_admin_con_closed_says_nothing_reads_it`, drop the third wording, and the page says that `show` reads a state nothing will ask (11 cases, each caught) |
| a recovery holds exactly one of the person's places for its whole life | perturbation in `src/alerts_tests.rs`: admit again inside the sequence, and with the person's other three asks outstanding the choice's save-point is shed |
| the prompt's `unload` follows only a hash-confirmed save point | perturbation in `src/alerts_tests.rs`: ask `unload` on any `save-point` answer, and a `save_point_not_taken`, or a `save_point_taken` with no report, is followed by an unload |
| no privileged invocation exists in the repository (section 7.2) | perturbation, `tests/no_privilege.rs`: it reads every tracked file outside `docs/`, never following a symlink, comment lines aside by each file's syntax and Markdown read in its fences only, for a privilege-escalating program named as a word, a setuid family call, a child's user or group set on a command, and a setuid or setgid mode bit, with no file excepted; shown to fail when one of each family is planted, in Rust and in a README fence, and in the two files that once held admin-con's sudo invoker. Restore that invoker's file, tracked, and the test is red (measured 2026-11-27). No test reaches a privileged program: admin-con's verbs reach the fake service of `src/link/fake_service.rs`, which runs no program |
| the staged units carry section 8.1's properties, and admin-con's sets nothing the contract forbids | perturbation in `src/stage_tests.rs`, rendering with invented parameters into a temporary directory: drop `UMask`, `KillMode=mixed`, the stop timeout or `PATH` from a template, and the read of the rendered unit fails; plant one directive of each of section 8.1's five forbidden groups in admin-con's template, and the read fails; drop the renderer's refusal of a placeholder it does not fill, and its test renders such a template instead of refusing it. And the service manager's own verifier: each rendered unit, instanced, passes `systemd-analyze verify` with nothing on its error stream, since the verifier warns and still exits 0 on an unknown key or a value it cannot parse (measured 2026-11-11, systemd 262); the test prints a `skipped:` line where the verifier is absent |
| a staged connector config is its handover file, the box facts and `key_file`, beside its handover key, and loads under the connector's own loader of the config alone | perturbation in `src/stage_tests.rs`: drop a box fact from the composition, and the connector's loader refuses the staged file; drop the key's check against its config's certificate, and another credential's key stages beside it; stage an admin plane's handover file as gate-con's, or one naming another agent, and the tool refuses at the staged file's load and leaves `<out>` as it found it; drop that load, or the agent's check, or the removal after a refusal, and the case stages or leaves `<out>` behind |
| the staging tool refuses every parameter out of shape, and a refusal writes nothing | perturbation in `src/stage_tests.rs`, one case per refusal: a missing member, an unknown member, a relative path, a `..` component, a trailing separator, a character a unit would read, a relative element of admin-con's `PATH`, an account or a name out of its grammar, a name twice, an agent without `[connectors]`, a handover with no agent, an agent with no handover, a file that stages nothing, a program that is a directory or a symlink, a handover file that is missing, a symlink, a directory, open to others or not the operator's own, a location that is a program's destination or lies under one, an `<out>` that is not empty, open to others or not the operator's own; drop each check and its case stages instead, or is refused for another reason, which the case's expected reason catches; after every refusal `<out>` is absent, or as it stood, and a refusal after the writes began empties an `<out>` that stood empty. And a second run on the same `<out>`, its check passed before the first wrote, with `<out>` absent and with it standing empty: refused, the first run's files and manifest unchanged; make `files/` without exclusion, or let a run that made nothing remove `<out>`, and the test fails. And a relative `<out>` with a `.` component and repeated and trailing separators is taken against the working directory and stages, a `..` kept and refused: drop the normalization, and the case is refused for its `.` |
| an appliance image stages the connectors' half and nothing of an agent | perturbation in `src/stage_tests.rs`, `an_image_stages_the_connectors_programs_and_templates_and_nothing_of_an_agent`, the manifest compared whole with the rendered units' lines and every file written: refuse `[connectors]` with no agent as before, and the image is refused; admit a handover with no agent, or an agent with no handover, and `every_parameter_out_of_shape_is_refused_and_writes_nothing` stages the case or refuses it for another reason (3 cases, each caught) |
| the manifest names every directory and file with its owner, group, mode and sum, parents first | perturbation in `src/stage_tests.rs`, the manifest read line by line against the parameters: give a connector config another mode or owner, list a file before its directory, or leave a binary's sum out, and the read fails |
| a staged backfill is bounded as admin-con bounds it | perturbation in `src/stage_tests.rs`, `a_staged_backfill_is_bounded_as_admin_con_bounds_it`: absent, the staged admin-con config carries no member and loads with admin-con's default; zero and admin-con's bound each stage and load as given, the other agent untouched, and gate-con's config carries none; one past the bound is refused naming the agent's parameter, and no `<out>` is made; drop the bound, tighten it to refuse the bound itself, refuse zero, leave the value out of admin-con's config or put it in gate-con's, and the case fails |
| the staging tool never runs as root | perturbation in `src/stage_tests.rs`: the refusal is a function of the effective uid it is handed, and dropping it lets a uid of 0 stage |
| a declaration's document refuses every field out of shape | perturbation in `src/declarations_tests.rs`: `every_refusal_names_its_field_and_its_reason`, one case per refusal of section 6.1 judged on the document by its field and its kind (a missing required field, a requirement that names nothing, a class giving both a family and a list, a requirement naming more than one kind, a roster the framework would not load, a format other than GGUF, an adapter out of shape, a name outside its grammar, a control character, a tunable value outside its kind (a count above the largest whole number TOML holds among them), an election outside its values (a turn context neither `continuous` nor `independent`, one not text, a null one; a boolean election that is text, a number or null), a state election out of its shape (a member of it or of an entry missing or of another shape, `all_kinds` not true or false, a kind outside the twenty-five or `save_point`, a kind named twice, the refusal saying the agent would take the first entry and drop the rest, a path empty, with an empty segment or a control character, more than 32 paths or a path of 257 characters, an unknown member; 32 paths of 256 characters admitted, and a path of 256 characters of two bytes each, a path's length being counted in characters) and the default election beside the store `none`, the refusal naming admin's, a tool other than `sh`, an unknown member): drop each check and its case is admitted, or refused for another reason, which the case's kind and field catch; and `a_long_class_is_judged_in_one_pass`: a class of 20,000 distinct models is judged inside 5 s, and its first model typed again at its end is refused naming that slot; restore the scan of every earlier name, and the judgement takes minutes (101 s for 16,000 in the test build, measured 2026-11-12) |
| the document's three elections are the agent's at the build's pin, as read | perturbation in `src/declaration/elections.rs`: `the_three_elections_are_the_agents_as_read`, each member's name, its table in the file, whether a serving load requires it and what its absence means read from the passages held in `elections-5ec7ecf8.md` (`AgentConfig`'s `turn_context` and the enum `TurnContext`, `DecoderInstruction`'s `residual_readout_election` and `surprisal_election`), and the turn context's values from the enum, and the decoder's `field_election` read as an option with a default that the file names in its last block and never writes; give a member a default in the copy or take one away, rename it, or write a member at another place, and the case fails; and `the_elections_were_read_at_the_builds_pin`: move `CORPUS_COMMIT` alone, and the case fails |
| the document's state election is the agent's at the build's pin, as read, and its rows name only the kinds that cross | perturbation in `src/declaration/state_election.rs`: `the_kinds_a_row_may_name_are_the_canonical_kinds_less_save_point`, the twenty-six renames of the trace's `Kind` and the kind the tee never sends read from the passages held in `state-election-5ec7ecf8.md`, the screen's twenty-five the rest in the enum's order, each admitted in a row, and `save_point`, a misspelt kind and an empty one refused; add, drop or reorder a kind, or admit `save_point`, and the case fails; `the_state_election_is_the_agents_as_read`, `AgentConfig`'s `state_election` an option with a default, `StateElection` and `ElectedKindConfig` closed and kebab-case with no member defaulted, the default spelled every kind and no keys, each member written under its kebab-case name at its place and refused naming its path where a present table lacks it, the absence said in a comment and never written, and admin's refusal beside `none` held as the screen's; give a member a default, rename it, write it elsewhere, or admit the default beside `none`, and the case fails; and `the_state_election_was_read_at_the_builds_pin`: move `CORPUS_COMMIT` alone, and the case fails |
| an agent's state election in a document derives as the agent's own file holds it | perturbation in `src/declarations_tests.rs`, `an_agents_state_election_derives_as_its_file_holds_it`: every kind with the content of each user and each assistant message, typed as two rows beside `sqlite`, derives a `[state-election]` that parses equal to the agent's file's, and the file no longer names the table undeclared; write a member under another name, drop a row, or reorder the keys, and the case fails |
| an election beside no store is refused, and none is written | perturbation in `src/declarations_tests.rs`, `an_election_beside_no_store_is_refused_and_none_is_written`: beside `none` the form's default writes no member and the file says why; only the kinds named, or a kind's row, is refused naming the member and admin's refusal; beside `sqlite` the default is written as the agent spells it; write the default beside `none`, or drop the refusal, and the case fails |
| the document's required tunable set is the agent's at the build's pin, as read | perturbation in `src/declaration/tunable_set.rs`: `the_tunable_set_is_the_agents_as_read`, the eight names read from the passages held in `tunable-set-5ec7ecf8.md` (the six of `SAMPLING_DEFAULT_NAMES`, and the `OperatorTunable` members of `SESSION_PARAMETERS` under the names `tunable_names` gives them; the conditional field-election rule held and not required); add a name to the copy or drop one from the screen, and the case fails; and `the_tunable_set_was_read_at_the_builds_pin`: move `CORPUS_COMMIT` alone, and the case fails |
| the capability table is the vendor's page as read, and every row cites its source | perturbation in `src/declarations_tests.rs`, `the_capability_table_is_the_page_as_read_and_every_row_cites_its_source`: the table against the vendor's page as read, row for row, every capability and family citing its source, a family by statement citing a guide's passage and one by name holding the name |
| a row saved with the withdrawn placement reads without it, and a document or a form carrying it is refused naming it | perturbation in `src/declarations_tests.rs`: `a_document_or_a_form_carrying_placement_is_refused_as_an_unknown_member`, admit the member on the parse, or on the form, and a document or a post carrying it is judged a declaration; `a_saved_body_carrying_placement_reads_without_it`, read a saved body with the parse alone, and a row saved before 2026-11-14 does not read, or discard every unknown member on read, and a body carrying a member no grammar held reads |
| a declaration row's authored half never changes | perturbation in `src/declarations_tests.rs`, `a_declaration_rows_authored_half_never_changes`: an update of each authored member, a delete and a truncate are refused by the trigger, and the last `validate` reading moves; drop the trigger, and the update lands. The key is an identity column no update may set |
| the bar stands in two rows: Agents, Agent Operations and IAM on top in that order, each opening the first sub-tab the person may open, then who is signed in, the open-alert count as a status and the sign-out at the right; beneath, the sub-tabs of the page's tab in their order, the current one marked and the row named by its tab, Agents holding its one sub-tab, the Agents list, marked on every page of the tab; a person sees the sub-tabs they may open, and a page without a session Agent Operations and sign-in alone | perturbation in `src/navigation_tests.rs`, `the_top_row_holds_three_tabs_and_the_status_at_the_right` and `the_second_row_holds_the_sub_tabs_of_the_pages_tab`, on the base template: swap Agents and Agent Operations or put IAM before Agent Operations, and the admin's top row fails on its order; open IAM at Passkeys for an admin, or at Persons for a person, and that person's top row fails; set the open-alert count among the tabs, before who or between Agents and Agent Operations, and it fails on its place; drop Agent Operations from a page without a session, put sign-in before it, or name the tab The Record, and that row fails; give a page of no tab the agents' tab, and the sign-in page fails on its second row; mark Agent Operations on every page, and the second row's test fails on the tab; swap Persons and Grants, or put Passkeys before Persons, and the second row fails on its order; move Persons or Grants out of the admin's condition, and a person's row names it; leave The Record unmarked, and it fails on the current sub-tab; leave the IAM row unnamed, and it fails on the row's name; head The Record's page Record, and it fails on the name (each caught); open the admin's Agents tab at `/pair` again, and the admin's top row fails; put New agent back in the Agents row, and the second row fails on its links; mark the Agents sub-tab on the list alone, and New agent's page fails on the current sub-tab (each measured 2026-11-28) |
| the theme is chosen in the masthead and drawn by the server | perturbation in `src/navigation_tests.rs`, `the_theme_is_chosen_in_the_masthead_and_drawn_by_the_server`: drop the layer from `script_policy`, and a page with the cookie leaves with no theme; keep any value posted, and an odd one is kept; drop the drop-down from the page without a session, and the sign-in page has none; and in `src/surfaces/theme.rs`, `the_choice_is_set_on_the_root_and_the_drop_down`: select the value's option in the page's first drop-down whatever its name, or set `data-theme` for auto, and it fails; `the_choice_is_read_from_its_cookie_and_anything_else_is_auto` reads a cookie among others and every other value as auto |
| build status stands behind the masthead's switch, off by default: a page without the cookie leaves with no attribute on its root and the box unchecked, the stylesheet hiding every backing mark under such a root; `show=on` keeps the cookie and its absence clears it, any other value refused keeping nothing; a page with the cookie leaves marked shown and the box checked | perturbation in `src/setup_grammar_tests.rs`, `build_status_stands_behind_a_switch_off_by_default`: draw every page shown, or drop the stylesheet's rule, and it fails (both measured 2026-11-29); the cookie's reading and the page's marking in `surfaces::build_status`'s own tests |
| a page names its stage once: the agent page's step bar each of the eight once and no pane, the register and the hand-over one `2 Provision` above the title | perturbations in `src/reading_tests.rs`, `the_agent_page_carries_the_eight_stages_with_run_current`, and `src/agents_tests.rs`, `the_register_names_provision_once_above_its_title`: put a mark back on a pane's header, and each fails (measured 2026-11-29) |
| what a version does not offer stands in one "Not in this version" note below a setup page's panes, no pane is unbuilt; a confirmed setup's pages hold no control and no "no pick" mark, its picks, context, turn context and card drawn as records; Confirm shows one hash per part kept in Git LFS, labelled as its blob's name | perturbations in `src/setup_grammar_tests.rs`, `what_this_version_does_not_offer_is_one_note_below_the_panes`, `a_confirmed_setups_pages_are_its_record` and `confirm_shows_one_hash_per_part`: put the fit's pane back on Placement, draw Placement open whatever the state, offer the browse on a confirmed Models page, or draw the blob's row beside the hash's, and each fails (measured 2026-11-29) |
| every page declares its sub-tab, and one table names each sub-tab's tab | perturbation in `src/navigation_tests.rs`, `every_page_declares_its_tab_and_sub_tab`, over every page an admin opens and a scan of every `here` the surfaces declare: put Register back under Agents (measured 2026-11-28), Persons under Agents or The Record under Agents, or leave Passkeys of no tab, and a page fails on its tab; have the agent page declare The Record, the hand-over the Agents list or the agent's page Register, and that page fails on its tab and sub-tab; have the passkeys page name no sub-tab, and it fails on the page and the scan (8 cases, each caught); it walks New agent, the requirements page and the Pair page, each under Agents |
| the Agents list is the Agents tab's one page: for an admin every agent and every setup waiting for its appliance, by name with one plain state word, and one button, Create new agent, which opens New agent; a setup's row opens its declaration, an agent no setup names its own page under a grant and its register row without one; a load state is said only under a grant; a person who is not an admin sees the agents they hold a grant on, each opening its page, and no button; a paired agent is one row; a name retired and registered again is the live row first and the retired one marked beside its label | perturbation in `src/navigation_tests.rs`, `the_agents_list_names_each_agent_by_one_word_and_opens_its_declaration`, over seven rows registered and retired of one box and name, registered, paired, declaring, confirmed or loaded, and waiting for its appliance: say the load state without a grant, and jane reads loaded to an admin holding none; drop the button's admin condition, and the page of a person without the grant holds it; open an admin's setup row at its agent's page, and mara's row fails; leave the setups in their pairing step out, and otto is missing; list every open setup as a row of its own, and the count fails; sort the retired row before the live one, and the order fails; drop the retired row's note, and it is missing (each measured 2026-11-28) |
| a page's way forward stands where its condition holds and nowhere else | perturbation in `src/navigation_tests.rs`: let the register's form fill any name, or none, or drop the field's value, and `the_registers_form_fills_a_name_of_its_grammar_alone` fails on the prefill; invert the hand-over's read of the admin's grant, or fix it either way, drop the box sentence under a grant, or point the Grants link at the agent's page, and `the_hand_over_leads_on_to_the_agents_page_or_says_why_not` fails (11 cases, each caught); in `src/surfaces/agents.rs`, read a failed grant read as none held, and `a_grant_read_is_held_not_held_or_unread` fails; render an unread grant as none held, or drop either of its two links, and `the_hand_over_says_an_unread_grant_is_unread` fails (4 cases, each caught); in `src/setup_place_tests.rs`, `confirm_stands_only_where_every_member_is_read_and_writes_one_tuple`: draw Confirm's form with a member unread, or the confirm page's next page before Confirm, and the held page offers it, `src/setup_tests.rs`'s walk naming the second too; drop Confirm's refusal of a member unread before its first record, and the refused post records one (each measured); in `src/enrollment_tests.rs`, `a_pairing_issues_one_certificate_and_leaves_the_gate_not_enrolled`, once the box is paired the Pair page's way on is the directories page and New agent no longer lists the agent: offer no way on once paired, or list paired setups on New agent too, and it fails (each measured 2026-11-24); in `src/setup_tests.rs`, `a_declaration_opens_once_its_box_is_paired`, every declaration page of an unpaired setup leading to its Pair page and its pick, drop, placement and Confirm refused 409 with no record: serve the page, or take the placement, drop or Confirm, or the pick, or serve the header or the pull fragment, and it fails (each measured 2026-11-24) |
| the agent page leads every reader on to The Record and links no retired screen, the rail linking Provision for an admin alone and Declare for no reader | perturbation in `src/navigation_tests.rs`, `the_agent_page_leads_on_to_record_and_links_no_retired_screen`: drop the way on to The Record or its words that the record is not filtered by the agent, and it fails; draw a way back to a declaration, link the rail's Declare, link no mark for an admin, or link Provision for a person who is not one, and it fails on the rail, before or after two versions of the lineage are saved |
| the retired declaration screen and SSH keys page answer not found, and no page links them | perturbation in `src/navigation_tests.rs`, `the_retired_screens_answer_not_found`: serve `/declarations` or `/admin/ssh-key` again, and its case answers; the pages' own tests (`src/setup_tests.rs`, `src/declare_pane_tests.rs`, `src/navigation_tests.rs`) assert that no walked page links either |
| the reported members are the agent's as read: each member the Declare pane reads from `show`'s facts or a load event is a field of that shape's struct at the pin, of the type it reads, under the rename it reads, and each it takes as absent is not one | `the_reported_members_are_the_agents_as_read` and `the_reported_members_were_read_at_the_builds_pin` in `src/declaration/reported.rs`, against the dated copy `src/declaration/reported-5ec7ecf8.md`: misname `show`'s state election, read a turn context from `show` or an artifact from a load event, read the load event's election by `show`'s name, or spell either flag as the other shape does, and it fails on the reader's tables; rename `LoadFacts`'s members, name the tee otherwise, give the serving record a turn context, add an engine or a turn context the reader does not read, or make the artifact optional, and it fails on the copy; move the pin without a reread, and the second fails (13 cases, each caught) |
| each reported member reads equal, differs or not in this report, by the shape its source names, a state election by the first entry for each kind, and an absence is set beside the report as the agent reads it | `each_member_reads_equal_differs_or_not_in_this_report`, `an_absence_is_set_beside_the_report_as_the_agent_reads_it`, `a_kind_named_again_whose_first_entry_is_declared_reads_equal` and `a_kind_named_again_whose_first_entry_is_not_declared_differs` in `src/declaration/reported.rs`: read a state election's kinds in their order or a path named twice twice, compare a state election by its words, or show a difference between two elections that read alike by those words, read a null member as reported, read the tee's election in `show`'s spelling, read any engine or turn context word, or swap a difference's two sides, and the first fails; read an absent turn context as independent, an absent surprisal as true, an absent residual readout as false or an absent state election as the other default, and the second fails; keep every entry of a kind named again, and `a_kind_named_again_whose_first_entry_is_declared_reads_equal` fails; keep its last entry rather than its first, and that test and `a_kind_named_again_whose_first_entry_is_not_declared_differs` fail; drop the words that say the kind was named again, and both fail (16 cases, each caught) |
| the agent page sets what the agent reports beside the declaration saved under its name, to every grant holder, never says which version the agent was loaded from, and fails by itself where its head does not read or a read inside it fails | perturbation in `src/declare_pane_tests.rs`: change the empty state's sentence, or offer a new declaration to any reader, and `with_no_declaration_saved_the_pane_says_so` fails; give any reader a link to the retired screen, mark a reported part with no load as never reported or the reverse, read the pane for an admin alone, name the lineage's root for its head, or show the declared value as the verdict, and `a_saved_declaration_with_no_load_shows_its_parts` fails; never compare the decoder, drop the sentence that a difference may only mean an older version, plant "loaded from", or read a load event as `show`'s answer, and `a_load_the_agent_reports_is_set_beside_the_head` fails; read a tuple of no named source as `show`'s, or say it is no load, and `a_load_whose_source_the_row_does_not_name_is_set_beside_nothing` fails; show the prompt's text or its length in bytes, render its digest for a person who is not an admin, or for no one, and `the_prompt_is_shown_by_its_length_and_its_digest_to_an_admin_alone` fails; drop the name, the row's own identity or the live credential from the others' filter, show a person every row of the register, or never render the others, and `the_other_rows_of_the_name_are_listed_as_far_as_the_reader_may_see` fails; say the same declaration stands behind the other rows whatever the head, or say none is saved under the name where the head could not be read, and `the_other_rows_claim_only_what_was_read_of_the_head` fails (27 cases); panic where a head does not read, say it reads, or give any reader a link to the retired screen, and `a_head_that_does_not_read_fails_in_the_pane_alone` fails; offer a new declaration on an unread head or say none is saved, read unread others as none or never render their sentence, or show an unread author as nothing, and `a_read_that_fails_inside_the_pane_is_stated_there` fails; read a failed lookup as none saved, fault the page on it, or lead the way back to a new declaration, and `a_head_lookup_that_fails_leaves_the_agent_page_standing`; read the head by the parse alone, and `a_head_saved_with_the_withdrawn_placement_reads_in_the_pane` fails (12 cases); each caught |
| a person without an admin grant causes no request to Hugging Face | perturbation in `src/hugging_face_tests.rs` against a fake Hugging Face: check the token before the admin gate, and the fake counts a request from a person holding no admin grant |
| the Hugging Face token is held sealed and enters no page, log line, audit record or error | perturbation in `src/hugging_face_tests.rs`: store the token as given, and the row's columns carry its bytes. In `the_token_enters_no_audit_row_log_line_page_or_error`, every log line at every level captured: log the token in a connect, and the capture holds it. Echo it in a refused connect's answer, and the body holds it. Write it into the refusal's record, and the audit holds it. In `src/model_pull_tests.rs`, `a_pull_carries_its_token_into_no_log_line_page_or_error`: log the token in the puller's fetch, or write it into a failed pull's reason, and the capture holds it. Each capture is scoped through `src/test_log.rs`, which first installs the process's capture, a dispatcher interested in every callsite for the process's life, since with one scoped dispatcher alone tracing-core 0.1.36 takes a callsite's interest from the first thread that meets it (#164) |
| the account's version is never repeated across a disconnect | perturbation in `src/hugging_face_tests.rs`, `a_version_read_before_a_disconnect_is_stale_after_a_connect_again`: start every insert's version at 1, and a page read before a disconnect and a connect again writes over the new account, its connect answering 303 where the test expects 409 |
| `Authorization` goes to `huggingface.co` alone | perturbation in `src/model_pull_tests.rs` against a fake Hugging Face and a fake CDN on a second listener: send the header on every hop, and the CDN listener sees it |
| every download names the commit and never a branch | perturbation in `src/model_pull_tests.rs`: let an ask name a branch, and the store's check on the pull's commit refuses its row where the test expects the ask's refusal before any row. The fake answers a 40-hex commit alone, and every request it sees names the commit |
| no file takes its blob's name before its digest matches | perturbation in `src/model_pull_tests.rs`: rename before the compare, and a body whose digest differs stands under the blob's name |
| a repository's file names write nothing outside `model_cache` | perturbation in `src/model_pull_tests.rs`: let the path check pass a `..` component, and the ask is taken where the test expects its refusal before any row. The cache's own walk refuses a `..` directory component as a second guard (`src/hugging_face/cache.rs`) |
| a pull asked through an account never runs without its token | perturbation in `src/model_pull_tests.rs`: let a seal that does not open run the pull without a token, and the fake Hugging Face is asked for the file. Read the account once at the run's start, and a pull whose account is disconnected during a stall asks its retry, and one whose account is replaced while its first file downloads asks Hugging Face for the next file |
| the free space is checked against what the run has yet to write | perturbation in `src/model_pull_tests.rs` against a disk with room for the model and the config exactly: count every file unverified when the run began, and the config's check counts the model again and fails the pull. Count a later file whose blob stands, and a commit whose model the cache holds fails on the config. Count a blob two paths share once for each path, and `a_blob_two_paths_share_counts_once_in_the_free_space`, two paths of the same bytes on a disk with room for one copy, fails its space check |
| a server that answers a range with the whole body restarts the file | perturbation in `src/model_pull_tests.rs`: keep the progress mark where the bytes reset, and after a cut the puller panics on the first chunk of the whole body (a debug build), the pull left running |
| an admin's cancel stops the running pull and keeps its partial | perturbation in `src/model_pull_tests.rs`: drop the puller's signal, and a pull stalled past any wait holds the puller, so the next ask of the file never runs. Await the response's headers outside the cancel, and in `a_cancel_stops_a_pull_waiting_for_its_headers`, the CDN holding its answer, the next ask's pull still runs ten seconds after the cancel. Drop the cancel check at the download's start, and in `a_cancel_during_a_blobs_check_starts_no_partials_hash` a cancel at step 3 still hashes the partial. Keep one cancelled pull at a time, and in `a_later_cancel_never_undoes_an_earlier_one` a later cancel undoes an earlier one; drop the clear when nothing runs, and a cancelled pull's identity outlives the pulls. Drop the check before step 6, and in `a_cancel_during_a_complete_partials_hash_names_no_blob` a partial holding every byte takes its blob's name after the cancel; drop the check after a blob's check, and in `a_cancel_during_a_blobs_check_links_nothing` the snapshot's link is written after the cancel. Signal the puller only on a definite answer, and in `a_cancel_whose_answer_was_lost_still_reaches_the_puller` a cancel whose answer was lost leaves the read stalled. `a_cancel_takes_the_admin_writes_order` holds the parse, the gate's one record, and the unknown and ended pulls recorded nowhere |
| a pull whose ask's answer was lost still runs | perturbation in `src/model_pull_tests.rs`, `a_pull_whose_asks_answer_was_lost_still_runs`, the ask's commit slowed past the read-back's bound: let the idle puller wait for its wake alone, a wake on every answer included, and the pull that lands after the ask has returned still runs ten seconds later |
| a FIFO at a blob's name or at the seal key's is refused and never waited on | perturbation in `src/model_pull_tests.rs`, `a_fifo_at_a_blobs_name_is_refused_and_never_waited_on`, and in `src/hugging_face/seal.rs`'s tests: open the blob or the key waiting, and the puller, or the key's read, waits on the FIFO until a writer opens it |
| the Hugging Face client reads no proxy from the environment | perturbation in `tests/hugging_face_proxy.rs`, a test binary of its own: drop `.no_proxy()`, and with the proxy variables naming a port where nothing listens, a request to the fake fails to connect |
| a snapshot's link never replaces a file the repository holds | perturbation in `src/hugging_face/cache.rs`'s tests: stage the link under a fixed name beside its place, and a repository file of that name loses its link |
| every pane of every setup page and of New agent carries a backing and a status word and no stage mark, every such page names its stage once, at its rail's head or above its title, and every such page carries at its foot the previous page on the left, or Start, and the next on the right where its condition holds, and a held pane names what it waits on with no input holding a value; no page of the setup names a Pairing step, its pages stand in the order Directories, Models, Placement, Confirm, Build, and no page holds "the image's setup script", "first boot" or the held setup command's pane | test in `src/setup_tests.rs`, `every_pane_carries_its_backing_and_status_and_each_page_its_foot`, walking every page's rendered panes in each state it draws, and `src/setup_place_tests.rs` walking the placement and confirm pages in each of theirs: drop a pane's status mark from a template, or fill a held pane's input, and the walk names the pane (both measured); judge a pane's text areas together, and an empty one masks another that holds a value (measured); the walk's own perturbations run on every build in `the_walk_names_a_pane_without_a_status_or_with_a_filled_input`; New agent (held here; live in `new_agent_holds_what_an_agent_needs_the_steps_and_one_form` and `an_appliance_that_dialed_before_its_agent_was_named_is_listed_and_pairs`) and the Pair page before and after its box is paired are walked as the setup's pages are, for no stage mark and for their foot (the operator's walk notes of 2026-11-29): put a stage mark back on a pane, and the walk names it (`the_walk_names_a_pane_without_a_status_or_with_a_filled_input` holds the case); put it back on the rail's tab, drop the mark at the rail's head (measured 2026-11-29), drop a page's foot or give the directories page another previous, and `every_pane_carries_its_backing_and_status_and_each_page_its_foot` fails (measured 2026-11-29); put a Pairing step back on the setup's rail, Models before Directories, the held setup command's pane back, or the image's setup script in a pane's text, and the same test fails (each measured 2026-11-24) |
| with one download slot, a pull asked while one runs is queued and runs when the one before it ends; a queued pull is cancelled and never runs; an ask past the queue's eight is refused, writing nothing | perturbation in `src/model_pull_tests.rs`, `a_pull_asked_while_one_runs_is_queued_and_runs_next`, `a_queued_pull_is_cancelled_and_never_runs` and `an_ask_past_the_queues_bound_is_refused_writing_nothing`: refuse an ask while one runs, as before migration `0035`, and the second ask is refused; cancel only a running pull, and the queued one's cancel is refused; drop the bound, and the ask past it is queued |
| three pulls download at once at the default and a fourth waits queued; a pull the running ones' owed bytes would overrun waits for space, saying so, and runs when one ends; a found part's check runs while every download slot is taken | perturbation in `src/setup_slots_tests.rs`, `three_pulls_download_at_once_and_a_fourth_waits_queued`, and `src/model_pull_tests.rs`, `a_pull_waits_for_the_space_the_running_ones_still_owe` and `a_found_parts_check_runs_while_a_download_runs`: read the bound as one, count no running pull's owed bytes, or start no check while the slots are taken, and each fails (measured 2026-11-29) |
| a pull of a file another download still writes waits for it, even once that download's row is cancelled, and a waiting pull holds no other back; a blob standing whole is found where its part was marked to fetch; a panic in a download gives its pull back; the page says what a queued pull waits for (section 2.15) | perturbations in `src/model_pull_tests.rs`: `a_pull_of_a_file_another_still_writes_waits_and_holds_no_other_back`, a second pull of a file held at its fetch waits naming the first, and with the first's row written `cancelled` unsignalled a later pull of another file runs while the second still waits, the file asked once; count only the rows that run, and the second fetches beside the first; stop at the oldest waiting pull, and the later one never runs. `a_standing_blob_is_found_where_its_part_was_marked_to_fetch`: the blob placed whole with no kept check, the second pull records it `found` and asks nothing; hash no part marked to fetch, and it fetches from zero. In `src/setup_reads_tests.rs`, `a_blobs_check_is_kept_and_the_next_pull_reads_none_of_it`, a changed blob is hashed once and fetched again; forget the failed check, and the download stage hashes it a second time. `a_panic_in_a_download_gives_its_pull_back`: the first task panics and the pull is verified; give the hold back after the task's match alone, and it is held. In `src/setup_slots_tests.rs`, `three_pulls_download_at_once_and_a_fourth_waits_queued`, the fourth's pane says it waits for a slot, all three taken; count the downloads ahead, and it says behind three. The partial's lock on the console and the stopped puller's spawn have no test, since the wait above keeps a second writer from starting: review, over `lock_partial` and `spawn` in `src/hugging_face/pull.rs` (each measured 2026-11-29) |
| a part whose check failed is drawn as its download, never as found; a re-pick cancels the pull it replaces, queued or running, and a pull another setup names stands | perturbation in `src/setup_slots_tests.rs`, `a_part_whose_check_failed_is_drawn_as_its_download` and `a_re_pick_cancels_the_pull_it_replaces`: mark a part found wherever its blob stands at its size, or cancel nothing at a re-pick, and each fails (measured 2026-11-29) |
| a part found on this server is marked at once, provisionally, while its check runs, and never drawn as a download; a pick made while that check runs is taken and queued; Confirm says it waits while a pull is queued or runs, and names a failed check with its reason | perturbation in `src/setup_queue_tests.rs`, `a_found_model_is_marked_at_once_and_the_next_pick_is_queued_while_its_check_runs` and `a_failed_check_is_named_at_confirm`, a found blob's check held as a long one would be: refuse an ask while a pull runs, and the adapter's pick is refused; read no blob's metadata for the mark, and the found parts show a download's bar; let a running pull's model be read, and Confirm no longer names the check it waits on; read the pull's state alone, and the failed part goes unnamed |
| a refusal of a setup page's write is drawn on the page it was posted from, in its notice region, never as a bare body: the page again at the refusal's status to a plain post, the notice alone retargeted to the region to htmx, and a page of its own with the way back where the page cannot be drawn | perturbation in `src/setup_refusal_tests.rs`, one test per route (the pick refused past a full queue, the adapter's drop, the placement, Confirm, the Pair page's checkbox and code, New agent's Finalize): answer the write's own answer as it stands, and each refusal is the bare text again |
| New agent, by the start page's rule, refuses every name admin's name rule or the box's agent-creation rule refuses | perturbation in `src/setup_tests.rs`, one case per clause, each refused and opening no setup: an uppercase letter, a `-`, a `_`, a leading digit, one character, seventeen characters, each of the two names `weaver-admin-Spec` section 4 reserves whole, which the character rule admits, and `admin` and `adminx`, refused as beginning `admin`, and `stack`, the appliance's two folders, each refused with its own sentence; a name of sixteen characters opens one. `the_store_refuses_every_reserved_name_by_its_check` inserts each of the four past the page's rule: drop `admin` from `0034`'s CHECK, and its insert writes a row; drop it from the page's rule, and New agent's post takes it past the rule (both measured 2026-11-25); drop `admin%` from `0044`'s CHECK, and `adminx`'s insert writes a row; drop the beginning from the page's rule, and `admin` passes it to the next refusal, never the rule's 400 (both measured 2026-11-26). Drop a clause from the page's rule and its case meets the store's CHECK, which holds the same rule, and answers as a fault rather than a refusal; drop it from the CHECK too and its case opens a setup (each clause measured from the page, the reserved names from both). A name ending in one of section 4's reserved suffixes carries a `-`, so the character rule refuses it. Skip the rule at New agent, and an uppercase name meets only the store's CHECK, answered as a fault (measured 2026-11-24) |
| the Pair page says what to do at the appliance, lists the waiting box as it claims, shows Weaver Web's fingerprint in four rows of four groups, and warns where the console's link address is a loopback address and the checkbox says virtual machine, and where it is an unspecified address, for a host and a virtual machine alike | perturbation in `src/setup_tests.rs`, `the_loopback_warning_shows_for_a_virtual_machine_alone` and `the_unspecified_warning_shows_for_a_host_and_a_virtual_machine`, and in `src/surfaces/setup.rs`'s tests, `the_link_address_is_read_for_its_port_its_loopback_and_unspecified`: draw the loopback warning for a host too, and the host's page warns; drop the unspecified check, or drop its paragraph from the template, and `link_listen` at `0.0.0.0` with no `link_address` draws no warning; draw it for a virtual machine alone, and the host's page draws none; read `link_listen` over `link_address`, and a `link_address` the box reaches beside it warns; take IPv4's unspecified address alone, and `::` draws none (each measured); in `src/setup_tests.rs`, `the_pair_page_says_what_to_do_at_the_appliance`: drop the step giving the script Weaver Web's address and port, and it fails; in `src/enrollment_tests.rs`, `the_pair_page_shows_the_fingerprint_in_four_rows_of_four_groups`: draw the sixteen groups in one row, or name the row the console's fingerprint, and it fails; in `src/enrollment_tests.rs`, `the_pair_page_lists_the_waiting_box_as_it_claims`, no box waiting said so and a dialed box's row by its claim, peer address and wait: drop the row, and it fails; in `src/setup_tests.rs`, `a_console_serving_no_pairing_says_so_past_the_admin_gate`, the 503 naming Weaver Web: call the server the console, and it fails (each measured 2026-11-24) |
| a crafted post naming a second model, a second adapter role or the CPU is refused, saving nothing | perturbation in `src/setup_models_tests.rs`, `a_crafted_pick_is_refused_saving_nothing`, against a fake Hugging Face that counts every request, and in `src/surfaces/setup/models.rs`'s tests: take a field the pick does not take, or a field given twice, and a crafted pick is no longer refused by its shape (each measured). The same test holds a role beyond the roster and a field the pick does not take to their refusals' words, which name the roster as one decoder and at most one adapter on it and no one agent's |
| a pick asks Hugging Face only after the admin gate | perturbation in `src/setup_models_tests.rs`, `a_pick_asks_hugging_face_only_after_the_admin_gate`, against the fake: read the listing before the gate, and the fake counts a request from a person holding no admin grant (measured) |
| the GGUF reader refuses a length or a count past its buffer, a header cut short and a header past its bound, without a panic or an unbounded allocation, keeps no fact past its bounds, and refuses a named fact of the wrong kind | perturbation in `src/gguf.rs`'s tests: allocate a string's claimed length before checking it against the bytes held, and the test process aborts on an allocation of 2^63 - 1 bytes; drop an array's room check, and the hostile header's test fails; let an array of arrays nest deeper, and the nesting test fails; drop the kept string's bound or the kept list's, or keep a fact under any prefix, and `a_kept_fact_past_its_bound_is_refused` fails; drop a named fact of the wrong kind as absent, and `a_named_fact_of_the_wrong_kind_is_refused` and `src/setup_models_tests.rs`'s `a_named_fact_of_the_wrong_kind_refuses_the_pick` fail (each measured) |
| a context length above the header's maximum is refused | perturbation in `src/setup_place_tests.rs`, `a_context_length_above_the_headers_maximum_is_refused_and_one_at_it_kept`: drop the bound, and a context length past the maximum is kept (measured) |
| a context length below the box's max-tokens-per-turn is refused, and the tuple carries it | perturbation in `src/setup_place_tests.rs`, `a_context_length_below_the_boxs_max_tokens_per_turn_is_refused` and `confirm_stands_only_where_every_member_is_read_and_writes_one_tuple`: drop the floor from the save, and 4095 is kept; drop the refusal where no length fits, and a post to a decoder whose maximum is below the floor is refused for another reason; draw the field's floor as 1, and the page says so; drop the floor from the members, and the confirm page reads 2048 as a member; drop the tuple's check, and a copy of the tuple at 4095 is refused by the one-per-setup constraint instead; carry another bound, and the tuple's member is not 4096 (each measured) |
| the deployment tuple refuses any update or delete, and a setup is confirmed once | perturbation at the schema, in `src/setup_place_tests.rs`, `confirm_stands_only_where_every_member_is_read_and_writes_one_tuple`: drop the tuple's trigger, and an update of the tuple lands; drop the one tuple per setup, and a second tuple of the setup lands; drop the trigger on a confirmed setup, or on its model rows, and an update of the setup, or of its adapter's scale, lands; drop the trigger refusing the model rows' truncation, and their truncation after Confirm lands, while the same truncation before Confirm stands (each measured). A plain truncation of the setups is refused by the references to them, and a cascaded one by the tuple's guard. A second Confirm meets the confirmed setup and is refused, recording nothing |
| the turn context is required and never defaulted, and each word says what it means | perturbation in `src/setup_place_tests.rs`, `the_turn_context_is_required_and_never_defaulted`: draw continuous checked where none is kept, or keep a post without one as continuous, and the test names it (each measured); draw the words without their meanings, and the first read fails (measured 2026-11-28) |
| the declaration runs in the order of the work: Models picks the decoder and its pick lands on Adapter, which picks an adapter or none; a header offers the pick for its page's role alone; a repository's choices are listed by name, each a `<details>` whose header is read when it opens; the downloads show each file's bytes done of its size, a whole percentage and a bar, and the same in all, re-fetched every 3 s until nothing on them can move, the counts summed saturating, an identity unread 30 minutes after its download stopping the poll with the word to reload; a failed header offers to read again | perturbation in `src/setup_models_tests.rs`, `the_adapters_step_follows_the_models_and_the_downloads_show_their_progress`: land the decoder's pick on Models again, and the location fails; offer a header's pick whatever page asked, and the model's header offers it on Adapter; draw both roles on both pages, and Models holds the adapter's pane; load each header on the page's load, and the trigger fails; drop a file's row or the row in all, and each is missing; and in `src/surfaces/setup/models.rs`, `a_downloads_progress_is_bytes_a_whole_percentage_and_a_bar`: round the percentage up, or leave the bytes done uncapped at the size, and the test fails; `byte_counts_sum_saturating`: sum with `Iterator::sum`, and the test build panics; and in `src/setup_models_tests.rs`, `the_downloads_poll_stops_once_nothing_on_it_can_move`: answer 200 always, and the fragment of no pull fails; answer 286 once no pull runs whatever the identity, and the owed case fails; drop the 30 minutes' bound, and the stalled case answers 200; put `once` back on the header's trigger, and it fails; `the_header_is_read_by_range_and_one_past_the_bound_is_not_read`: leave the way to read again off a failed read, and the long header's fragment has none; offer it on every read, and the split header's has one (each measured 2026-11-28) |
| the devices are a non-empty set of the survey's cards, by ordinal | perturbation in `src/setup_place_tests.rs` with a survey supplied through the box seam, `the_devices_are_a_non_empty_set_of_the_surveys_cards_by_ordinal` and `the_devices_and_the_fit_are_held_until_the_survey_reports`: drop the empty set's refusal, or the check against the survey's ordinals, and the refused post lands; take a device before the survey reports, and the held field keeps one (each measured) |
| a report is read only as `weaver-survey/2` that passes every refusal of the format's section 3, and no member of a refused one is read; a version 1 report is refused under cause 4 by its version's name | perturbation in `src/survey_tests.rs`, one test per cause of the format's section 3, `refusal_1_bytes_that_are_not_one_json_object_in_utf_8` to `refusal_12_a_planes_address_its_prefix_or_planes`, each case asserting its cause, beside `the_worked_example_reads_whole` on the format's example carried byte for byte (`tests/fixtures/weaver-survey-2-worked-example.json`, its sha256 checked first), `the_image_proofs_shape_reads`, `each_bound_reads_at_it_and_refuses_one_past_it`, `a_string_without_a_pattern_may_be_empty_and_one_with_a_pattern_may_not` and `an_ipv6_address_reads_in_rfc_5952s_spelling_alone`. Measured 2026-11-25, each failing its test: take a leap second; compare card addresses by their bytes; skip the place's grammar; judge one place inside another by its bytes; parse an address without writing it again; drop the refused kinds; drop the `separate` check; bound an IPv4 prefix length at 128; drop the earlier version's name from the detail. Measured 2026-11-26, each failing `refusal_12_...` on the cases the fix round added (the `separate` pairs at `/24` across `.128`, at `/32`, `/127` and `/128`, and the addresses just outside each refused kind): an IPv4 mask one bit too long; an IPv6 network answering "inside" whatever its addresses; IPv6's link-local widened to `fe00::/8` or to `fe80::/9`, neither of which failed a test before. A name given twice is found by a walk that builds the path only where it finds one (`a_long_name_over_a_long_array_reads_and_the_path_is_built_once`), its time linear in the report, measured 2026-11-26 at three sizes each twice the last |
| a member the reader does not know is kept and ignored, at any depth, whatever its value | perturbation in `src/survey_tests.rs`, `a_member_the_reader_does_not_know_is_kept_and_ignored_at_any_depth`: refuse a top-level member the reader does not know, and the report carrying one at the top, in `cpu`, in a card and in a drive is refused (measured); `an_unknown_member_with_a_number_past_any_float_is_ignored`: read a number by its value, and an unknown member written `1e400` refuses the report (measured); `an_unknown_member_with_a_lone_surrogate_is_ignored_and_names_compare_by_code_units`: decode a string to UTF-8, and an unknown member holding `"\ud800"` refuses the report; compare names by their text, and two lone surrogates read as one name given twice (each measured) |
| nesting past 127 arrays and objects is refused under cause 1 | perturbation in `src/survey_tests.rs`, `nesting_is_read_to_the_parsers_own_bound_and_refused_past_it`: double the bound, and 128 levels read (measured) |
| a refusal's detail quotes a value the report chose cut to 64 bytes and escaped as the box's printer escapes | perturbation in `src/survey_tests.rs`, `a_refusals_detail_quotes_a_value_cut_to_its_bound` and `a_refusals_detail_escapes_a_control_or_non_ascii_byte`: drop the bound, and a 1000-byte `format` is quoted whole; drop the escaping, or quote the `format` or a name given twice in Rust's debug form, and ESC or a non-ASCII byte reaches the detail (each measured) |
| a member name given twice in one object, at any depth, refuses the whole report | perturbation in `src/survey_tests.rs`, `refusal_3_a_member_name_given_twice_in_one_object_at_any_depth`: drop the check, and `stage` given twice reads its first; look at the top object alone, and a name given twice in `kernel`, in `cards[1]`, in a drive and in an unknown member reads (each measured) |
| an integer is judged by its written form | perturbation in `src/survey_tests.rs`, `refusal_6_an_integer_negative_fractional_with_an_exponent_or_past_2_53_less_1`: read a whole number the parser gives as a float as an integer, and `1.0` and `1e3` read; drop the 2^53 - 1 bound, and 2^53 is refused as past the family's bound, not as an integer (each measured) |
| the cards the placement page offers and Confirm checks are the report's, as the box's members are, and none is offered where it does not read; a row kept under version 1's stage `drives` feeds no card, no member and no directory | perturbation in `src/box_report_tests.rs`, `the_cards_are_the_reports_and_a_drives_row_feeds_none` and `a_drives_row_is_named_by_its_arrival_and_read_by_nothing`, in `src/setup_panes_tests.rs`, `the_placement_page_names_a_kept_device_a_later_report_lacks`, a second run's report with one card naming the kept card it lacks beside a `drives` row of two, and in `src/setup_place_tests.rs`, `confirm_writes_its_tuple_from_the_report_and_never_a_drives_row`: read a `drives` row as the report, and each fails (measured 2026-11-25); in `src/setup_panes_tests.rs`, `the_placement_page_names_a_kept_device_a_later_report_lacks`, a save while the report does not read keeping the devices stored before it, the pane saying they stand and Confirm's devices line naming the report's state: bind the posted devices, none, or drop the pane's note, or give the old reason, and it fails (each measured 2026-11-24); end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`, the first report's one card offered, then a second run's two |
| Confirm's box members are the report's, typed as section 6.2 lists them, the survey's `image` members named the appliance's version, and Confirm holds naming why while none has arrived or it is refused | perturbation in `src/box_report_tests.rs`, `the_box_members_are_the_reports_typed_as_ruled` and `confirm_reads_the_report_and_holds_naming_why`, and in `src/setup_place_tests.rs`, `confirm_stands_only_where_every_member_is_read_and_writes_one_tuple`, the report of disks laid before pairing standing, a `drives` row read by nothing, the member "virtual machine or host" linking to the Pair page while the setup is open and not once it is confirmed: drop the link, and the confirm page fails; once confirmed, the Pair page shows the machine's kind as text and its post is refused with no record: draw the form, or take the post to the store, and it fails (each measured 2026-11-24); name the row Image version again, and the confirm page fails (measured 2026-11-24); end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`, the tuple written with the members |
| Confirm writes the tuple only once its transfer's end is landed `done`, answers at once, refuses a link down, a transfer not offered and a post while one runs with no record, and leaves a failed or stale transfer's setup open (section 6.2, steps 1 to 5) | perturbation in `src/confirm_transfer_tests.rs`, over a stand-in for the listener's transfer: `confirm_writes_the_tuple_only_once_every_file_stands_on_the_models_disk`, the transfer held, the post answers 303 to Confirm with the setup open, no tuple and no outcome, the pane drawing each file's bar and re-fetching it with no form, a second post refused with no ask and no record; released `done`, the tuple and an `ok` outcome, and the fragment's `HX-Redirect` to the build page: write the tuple without waiting for the end, check no running transfer before the post's record, or send no redirect, and it fails; `a_failed_file_writes_no_tuple_and_confirm_again_resumes`: a failed file writes no tuple, a `failed` outcome, the page naming the reason with "Confirm again" and no re-fetch, and Confirm again writes the tuple; write the tuple on any landed state, and it fails; `confirm_refuses_a_link_down_or_a_transfer_not_offered_and_writes_nothing`: refused 503 and 409 naming `admin-con setup pull`, no record, no ask, no row; drop the offer's check, and a record is written; `a_version_moved_during_the_transfer_writes_no_tuple` (each measured 2026-11-29); `a_version_moved_during_the_transfer_writes_no_tuple` and `a_transfer_outliving_its_session_lands_and_one_outliving_the_grant_does_not` also read the fragment, which names the refusal, answers 286 and links to the Confirm page, whose form stands; record no refusal on the row, and both fail; `a_stale_page_asks_no_transfer`: a post naming a version the setup no longer holds is refused 409 with no record, no ask and no row; check the version only at the tuple's write, and the transfer is asked (each measured 2026-11-30) |
| Confirm's tuple write after the transfer re-checks the poster's live admin grant and that they are enabled, not their session (section 6.2, the election of 2026-11-29) | perturbation in `src/confirm_transfer_tests.rs`, `a_transfer_outliving_its_session_lands_and_one_outliving_the_grant_does_not`: the poster's session closed while the transfer runs, its end writes the tuple; a second admin's grant withdrawn while theirs runs, its end writes none and its outcome is `failed`; check the session as before, and the first tuple is not written (measured 2026-11-29) |
| the person whose Confirm writes the tuple holds `operator` on the paired agent from that commit, audited as a grant, never twice, and a refused tuple grants nothing (section 6.2, the operator's ruling of 2026-12-02) | perturbation in `src/confirm_transfer_tests.rs`: `the_person_who_confirms_opens_the_loop_page_the_build_page_links`, over the rig's real listener with the reading surface beside the setup pages, an admin holding no grant on the agent confirms, follows the Build page's link and the loop page answers 200 naming `operator`, the grant authored by them and one `grant add` by the person whose outcome is `ok`; write no grant at Confirm, and the loop page answers 404; `a_grant_held_is_not_granted_again`: a live `operator` grant held before Confirm stays the one, with no `grant add`; drop the check for it, and the tuple is not written; `a_refused_tuple_grants_nothing`: a version moved during the transfer leaves no grant and no `grant add`; write the grant in a transaction of its own before the tuple's, and the grant stands (each measured 2026-12-02) |
| a kept device that a later report lacks is named on the placement page, status fail, and refused at Confirm, naming the ordinal | perturbation end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`: drop the check, and Confirm stands after a report carrying one card with card 1 kept (measured); on the placement page, perturbation in `src/setup_panes_tests.rs`, `the_placement_page_names_a_kept_device_a_later_report_lacks`, and end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`: drop the note, and card 1 kept and lacking goes unnamed (each measured) |
| a store that fails to answer the box's reports is a fault, never an absent report | perturbation in `src/setup_place_tests.rs`, `a_store_that_fails_to_answer_is_a_fault_never_an_absent_report`: read a store's error as no report, and the placement page draws its devices held (measured); end to end, the kept source made to read nothing, and the end-to-end test fails (measured) |
| a drive not mounted and a state drive whose filesystem is under 9 GiB hold Confirm | perturbation in `src/box_report_tests.rs`, `confirm_holds_for_a_drive_not_mounted_naming_it` and `the_state_drive_holds_confirm_under_9_gib_of_filesystem_and_not_at_it`, and end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`: drop the unmounted drive's hold, and Confirm stands with the models drive not mounted; hold at the figure, and a filesystem of exactly 9 GiB holds; move the figure a byte lower, and one a byte under it stands; judge at 10 GiB, and a 10 GiB disk's ext4 size of 10464022528 bytes holds (each measured) |
| a models directory's free space under the need is a warning, not a hold, on the directories page and the models page | perturbation in `src/setup_panes_tests.rs`, `the_directories_page_draws_the_directories_as_mounted_with_their_judgments`, and end to end in `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`: drop the warning, and a models drive with 1 byte free under the picks' need is drawn with none; hold Confirm on a models drive's free space under 1 GiB, and the end-to-end Confirm with 1 byte free holds (each measured). The same test reads a second run's report on both pages beside a `drives` row, and the models page naming a refused report, and no report where a `drives` row alone stands |
| no page judges the models disk's margin | perturbation in `src/setup_panes_tests.rs`, `the_directories_page_draws_the_directories_as_mounted_with_their_judgments`: a models directory whose filesystem is short of the 10 GB margin and holds the picks' need is judged `room` on the directories page and the models page, and neither page holds "margin", "10 GiB" or "10 GB"; judge the margin again, and the short filesystem warns (measured 2026-11-24) |
| a refused report is shown by its arrival and cause, never its verbatim text or the refusal's detail, and holds what it would feed | perturbation in `src/setup_panes_tests.rs`, `the_pairing_pages_report_is_served_waiting_refused_and_read`: draw the detail in place of the cause's words, and the page carries the refused format (measured); end to end in `src/enrollment_tests.rs`, `the_panes_are_served_in_each_status_as_the_box_reports`, a refused report drawn by its cause and holding Confirm; a refused report carries no survey (`box_report::Report::Refused`), so no page reads its cards (measured 2026-11-24) |
| each pane a report feeds carries the report's status, read, refused or waiting, and the directories page shows each directory's judgment on it, at the place the report names | perturbation in `src/setup_panes_tests.rs`, `the_pairing_pages_report_is_served_waiting_refused_and_read`, `the_directories_page_draws_the_directories_as_mounted_with_their_judgments` and `the_placement_page_names_a_kept_device_a_later_report_lacks`, and end to end in `src/enrollment_tests.rs`, `the_panes_are_served_in_each_status_as_the_box_reports` and `src/enrollment_tests.rs`, `the_reports_a_box_sends_feed_placement_and_confirm`: draw a waiting report healthy, and the Pair page's pane and the end-to-end panes fail; draw the devices refused as waiting, and the placement page fails; drop the unmounted drive's judgment, or judge the state drive under at the figure, and the directories page fails (each measured) |
| once the box is paired, the Pair page shows the report in a pane that holds no form, saying before it arrives what sends it, and names a row kept under version 1's stage `drives` by its arrival; an unpaired setup's Pair page shows none, and the directories page does not show it | perturbation in `src/setup_panes_tests.rs`, `the_pairing_pages_report_is_served_waiting_refused_and_read`, and end to end in `src/enrollment_tests.rs`, `the_panes_are_served_in_each_status_as_the_box_reports`: draw the pane whether or not the box is paired, and the unpaired setup's Pair page draws it; read no report for the Pair page, and the paired one draws none (each measured 2026-11-24); drop the `drives` row's line, and the Pair page test fails (measured 2026-11-25) |
| a new setup's checkbox starts checked, and a setup saved unchecked stays unchecked | perturbation in `src/setup_tests.rs`, `a_name_outside_the_rule_is_refused_opening_no_setup` and `the_loopback_warning_shows_for_a_virtual_machine_alone`: begin a setup with the column's default, and its checkbox starts unchecked (measured 2026-11-24) |
| New agent holds what an agent needs, the steps at the appliance and one form, with no click before them | perturbation in `src/setup_tests.rs`, `new_agent_holds_what_an_agent_needs_the_steps_and_one_form`, against the real listener: its five panes in order, the brief's sentences in order, the command from `SETUP_COMMAND`, the starting user and the first password unnamed, the name's bounds with the number from `NAME_MOST`, one form holding the comparison's box, the name, the code and Finalize the pairing, no polling and no "box" in the page's body, and no other page holding the form, read with no setup, with a setup begun the old way and unpaired, and once paired; drop the number from the name's rule, or close the form before the name's pane, and it fails (each measured 2026-11-25) |
| New agent gives Weaver Web's management address and never the data door's, and says so where one door serves both planes | perturbation in `src/setup_tests.rs`, `new_agent_gives_the_management_address_and_never_the_data_doors`, over five configs: draw `gate_address()` in step 4, and the data door's address shows; say "Both planes share one door." whatever the doors, and a data door apart is said to share (each measured 2026-11-25) |
| an appliance that dialed before its agent was named is listed on New agent and pairs, the exchange making its setup with the row | perturbation in `src/enrollment_tests.rs`, `an_appliance_that_dialed_before_its_agent_was_named_is_listed_and_pairs`: no setup stands before the post, the appliance is listed by its claim and chosen by its handle, the page never holds the code, and the post makes the setup, a virtual machine begun by the admin, linked to the row as `pair`; run the exchange as for a setup that stands (`begun_by` none), and the post makes no setup and pairs nothing (measured 2026-11-25) |
| a code that matches another waiting appliance and not the chosen one is a miss, one refusal record, and writes no setup | perturbation in `src/enrollment_tests.rs`, `a_code_of_another_waiting_appliance_is_a_miss_and_pairs_nothing`: match the code across the table (`Waiting::take`) in place of the chosen connection, and the post pairs the other appliance (measured 2026-11-25) |
| three misses close the chosen connection alone, the box told `code_missed` | perturbation in `src/enrollment_tests.rs`, `three_misses_close_the_chosen_connection_alone`: send the last try's miss as any other and keep the connection, and the box hears no refusal; count no miss on the connection, and the third still leaves a try (each measured 2026-11-25) |
| misses on one chosen connection leave another's tries whole | perturbation in `src/enrollment_tests.rs`, `misses_on_one_appliance_leave_anothers_tries_whole`: count the misses in one counter shared by every waiting connection, and the other's first miss closes it (measured 2026-11-25) |
| every compared miss New agent learns of leaves its record | perturbation in `src/enrollment_tests.rs`, `a_miss_compared_as_its_connection_ends_still_leaves_its_record`, the connection ending as it answers (`pairing::Lever::EndOnMiss`): count the miss at the entry on the table's slot, and the miss is answered as gone with no record (measured 2026-11-25) |
| a chosen appliance that does not answer is said so, and never called gone | perturbation in `src/enrollment_tests.rs`, `a_chosen_appliance_that_does_not_answer_is_said_so_and_never_called_gone`, the connection reading the probe and answering none (`pairing::Lever::Silent`): answer it as gone, and the post says "no longer waiting" while the list still shows it (measured 2026-11-25) |
| a chosen appliance whose wait ended is said so, apart from one gone, with no record | perturbation in `src/enrollment_tests.rs`, `a_chosen_appliance_whose_wait_ended_is_said_so_apart_from_one_gone`: keep no handle when a wait ends, and the ended wait is answered as gone (measured 2026-11-25) |
| a name an open setup holds is refused on New agent before any code is compared | perturbation in `src/enrollment_tests.rs`, `a_name_an_open_setup_holds_is_refused_before_any_code_is_compared`: drop the name's check before the comparison, and the code is spent on an exchange the store's insert refuses, the appliance's connection closed (measured 2026-11-25); where the setup holding the name is not paired, the refusal points to its own Pair page, listed below the form (`SetupNameHeldUnpaired`), and a paired holder's keeps the way on under Declarations: answer an unpaired holder with the paired holder's words, and the test fails (measured 2026-11-26) |
| New agent lists each open setup not paired with a link to its own Pair page | perturbation in `src/setup_tests.rs`, `new_agent_lists_each_unpaired_setup_with_a_link_to_its_pair_page`: list no setup, and the setup begun is never listed; list every open setup, paired or not, and the paired one is listed too (each measured 2026-11-26) |
| New agent's entry runs from its comparison to its outcome in a task the request cannot cancel | perturbation in `src/enrollment_tests.rs`, `new_agents_entry_dropped_once_matched_still_pairs_and_makes_its_setup`: run `continue_finalize` in the request's own future, and the dropped request takes the box's connection with it (measured 2026-11-25) |
| a malformed entry on New agent is drawn back into the page, with no record; every refusal New agent draws stands at the top of its form in a fail status, and is logged with its refusal and the admin, never the code | perturbation in `src/enrollment_tests.rs`, `a_malformed_entry_on_new_agent_is_drawn_back_into_the_form`: answer the four early refusals with bare text, and the page is gone; draw the page for whoever is not an admin, and they are answered 400 and not as New agent's page answers them (each measured 2026-11-26); draw the refusal above the panes again, or post to `/pair` with no fragment, and the first fails at the form's top; drop the log line, and none of the four and the code's miss after them is logged (each measured 2026-11-28) |
| on an unknown outcome New agent draws the register's live rows holding the name | perturbation in `src/enrollment_tests.rs`, `on_an_unknown_outcome_new_agent_draws_the_registers_rows_holding_the_name`: the pairing's COMMIT held past the read-back's bound, draw no rows on the unknown answer, and the live row holding the name and its admin fingerprint are absent; with no earlier row of the name, say the register holds no row, and the test fails (each measured 2026-11-26) |
| a value a report chose is drawn through the templates' escaping | perturbation in `src/setup_panes_tests.rs`, `a_value_a_report_chose_is_drawn_escaped`, and end to end in `src/enrollment_tests.rs`, `the_panes_are_served_in_each_status_as_the_box_reports`: draw the machine's product through askama's `safe` filter, and a script element stands on the page (each measured) |
| a refused report is logged once, at its arrival, with its detail, and its log can change neither the write nor its answer | perturbation in `src/enrollment_tests.rs`, `a_refused_reports_arrival_is_logged_once_with_its_detail_escaped`: drop the line, and none is logged; log the detail in its debug form, and the escape is doubled; log at each page's read as well, and two views add lines; refuse the write where the reader refuses, and the box's report is not accepted (each measured) |
| the base's identity is BLAKE3 over the parts in split order | perturbation in `src/hugging_face/base_identity.rs`'s tests: hash in the listing's order, or part 1 alone, and the digest differs from BLAKE3 over part 1's bytes, then part 2's (each measured) |
| the base's identity is computed at a start that finds it owed, and once the puller verifies a decoder's pull, and is "not read" until then | perturbation in `src/setup_models_tests.rs`, `the_base_identity_is_owed_until_a_start_hashes_it` and `a_verified_pull_wakes_the_hasher`, each waiting ten seconds against the hasher's idle recheck of fifteen: let the hasher wait before its first read, and a start with no word pending leaves the identity owed; drop the puller's word at a verified pull, and the running hasher misses it; show the identity read while it is owed, and the first test names it (each measured). `a_git_kept_decoder_part_is_hashed_from_its_blob`: hash the pull's rows as read, so a part kept in git is opened under its computed SHA-256, and the identity stays owed (measured) |
| a choice is offered only where every part stands, and its header's split count agrees with its names | perturbation in `src/hugging_face/choice.rs`'s tests and `src/setup_models_tests.rs`, `the_header_is_read_by_range_and_one_past_the_bound_is_not_read`: offer a choice with a part missing, or group parts by their stem alone, and the grouping's test fails; never see a split count the names contradict, and that choice offers a pick (each measured) |
| a header is read by range through the commit, bounded at 16 MiB, kept in memory, and at most four are read at once | perturbation in `src/setup_models_tests.rs`, `the_header_is_read_by_range_and_one_past_the_bound_is_not_read` and `at_most_four_header_reads_run_at_once`: read without the range, keep no answer, or let a header past the bound be read on to its end, and the first fails; allow eight reads in flight, and the second counts more than four (each measured). Dropping only the memory's check before the slot leaves the test passing, since the check after the slot keeps it. `a_404_is_never_kept_so_another_account_reads_through`: keep every answer, and one account's 404 stands for another that sees the file; keep none, and an answer of the file's own asks Hugging Face again (each measured) |
| a gated repository the account lacks offers no pick, and the page offers none without `model_cache` | perturbation in `src/setup_models_tests.rs`, `a_gated_repository_offers_no_pick_until_it_is_granted` and `without_a_cache_the_page_says_why_and_offers_no_pick`: skip the gate's check, or drop the cache's, and a pick is offered (each measured) |
| a decoder's pick of an adapter's file, or an adapter's pick of a model's, is refused | perturbation in `src/setup_models_tests.rs`, `an_adapters_pick_carries_a_finite_scale`: drop the check of the role against the header's type, and the crossed pick is not refused (measured) |
| the models directory's need, on the models page, counts a blob two paths share once | perturbation in `src/setup_models_tests.rs`, `the_models_drives_need_counts_a_shared_blob_once`: count each path's bytes, and two parts of the same bytes count twice (measured); drop the need's pane from the models page, and it fails (measured 2026-11-24) |
| an adapter's pick carries a finite scale | perturbation in `src/setup_models_tests.rs`, `an_adapters_pick_carries_a_finite_scale`, and in `src/surfaces/setup/models.rs`'s tests: take a scale that is not finite, and the form no longer refuses it (measured). The store's CHECK (migration `0026`) holds a finite scale beside the form's |
| the adapter's page has its own title, names the model picked and offers "No adapter, go on" while no adapter is picked, and the adapter's scale field carries its one line, on no decoder's header | perturbation in `src/setup_adapter_tests.rs`, `the_adapters_page_names_the_model_and_offers_no_adapter_and_the_scale_says_what_it_is`: drop the title, the model's line, the way on or the scale's line, and it fails (measured 2026-11-29) |
| an adapter this server holds is offered for its base and not for another, only while its files stand in the cache, by the base it was picked with, and its pick downloads nothing | perturbation in `src/setup_adapter_tests.rs`, `a_cached_adapter_is_offered_for_its_base_and_not_for_another`: drop the decoder's match from the read, match on the setup's current decoder (before migration `0038`), or drop the cache's check, and it fails; a decoder re-picked keeps its adapter's row, which is not offered for the new decoder (measured 2026-11-29) |
| migration `0038` runs over a store holding a confirmed setup with an adapter, leaving it no base, and backfills an open setup's adapter from its decoder (section 6.2) | perturbation in `src/migration_0038_tests.rs`, `migration_0038_runs_over_a_confirmed_setups_adapter_and_leaves_it_no_base`: a database migrated to `0037` alone holds a confirmed setup and an open one, each with a decoder and an adapter, and the rest run; backfill a confirmed setup's rows too, and 0029's trigger refuses the migration (measured 2026-11-29) |
| a blob's check is kept with its fingerprint and the next pull of an unchanged blob reads none of it, while a blob whose fingerprint moved is hashed again and a changed one is fetched again | perturbation in `src/setup_reads_tests.rs`, `a_blobs_check_is_kept_and_the_next_pull_reads_none_of_it`: drop the kept check's use in step 2, or the fingerprint's comparison, and it fails (measured 2026-11-29) |
| the members the box is laid from are the confirmed tuple's, and none stand before Confirm | perturbation in `src/setup_place_tests.rs`, `confirm_stands_only_where_every_member_is_read_and_writes_one_tuple`: read them from the open setup rather than the tuple, and they stand before Confirm (measured) |
| a setup with no adapter's pick confirms a tuple with none, its confirm page reading "none picked: the agent loads its base alone" with no scale row, and its laying carries no adapter | perturbation, end to end from the pairing through Confirm in `src/enrollment_tests.rs`, `a_setup_with_no_adapter_confirms_a_tuple_with_none` (a box enrolled against the real listener sends its reports through it, its adapter is picked and dropped, and its `setup describe` names the decoder alone), and in `src/setup_place_tests.rs`, `a_setup_with_no_adapter_confirms_a_tuple_and_a_laying_with_none` (the page before Confirm and after it, from the tuple's row, and the tuple's six adapter columns absent): read a setup with no adapter row as one with an adapter unread, and Confirm holds on "no adapter is picked" in both (measured 2026-11-18) |
| a tuple's adapter members are all present or all absent, and its base's identity is required either way | perturbation at the schema in `src/setup_place_tests.rs`, `a_tuples_adapter_members_are_whole_or_absent`: copies of a confirmed tuple under a second setup, each with one of the six adapter members absent, are each refused by the check, one with all six and the base's identity absent by the base's own constraint, and one with all six absent accepted; drop migration `0032`'s check, and a tuple holding five of the six adapter members lands (measured 2026-11-18) |
| an open setup's adapter pick can be dropped, in a task the request cannot cancel, and a confirmed setup's cannot | perturbation in `src/setup_models_tests.rs`: `an_open_setups_adapter_pick_is_dropped_and_a_confirmed_setups_is_not`, the drop's refusals (a field beside the version 400 and no record, a stale version 409 after its first record, no adapter picked 409 and no record), the drop landing (the adapter's row gone, the version moved, the pane `ok` saying the agent loads its base alone and drawing no Drop, the dropped pick's files in the cache), and a confirmed setup's drop refused 409 with no record and its adapter row standing: drop the handler's check that the setup is open, and the confirmed setup's drop writes a first record before the store refuses it as stale; `a_pick_and_a_drop_dropped_at_their_first_records_still_land`: run the drop's step four in the request's own future, and a drop whose request is dropped at the hold leaves its first record without its outcome (each measured 2026-11-18) |
| `describe`'s laying names an adapter only where the tuple holds one | perturbation through the real listener in `src/enrollment_tests.rs`: `a_setup_with_no_adapter_confirms_a_tuple_with_none`, the box reading a laying with no `adapter` member, and `the_reports_a_box_sends_feed_placement_and_confirm`, the box reading a tuple's adapter back whole (its artifact, SHA-256, base's identity and scale); and `a_setup_with_no_adapter_confirms_a_tuple_and_a_laying_with_none` in `src/setup_place_tests.rs`: answer the laying's `adapter` member always, and the laying of a tuple with no adapter carries the member, null, in both (measured 2026-11-18) |
| the console serves only a blob a pick of the linked setup names (section 8.3) | perturbation through the real listener in `src/setup_pull_tests.rs`, `the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box`: a blob no pick names, one another box's setup's pick names and one of an adapter dropped from this setup are each refused `not_picked`; drop the check against the linked setup, and the other box is served (measured 2026-11-29) |
| the console serves a blob only from a pull row `verified` (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box`: a pull of a pick whose pull no longer reads `verified` is refused `not_verified`; drop the check of the pull's state, and the blob is served (measured 2026-11-29) |
| nothing from the link becomes a path (section 8.3) | review, over `serve_pull` in `src/link/listener.rs` and `Store::servable`: the cache file is opened through `Cache::open` from the store row's repository and blob identity, and the frame's blob is checked as a blob's name, compared with the rows and joined to no path |
| a cache file failing the console's checks, a link at its name or a file short of the row's bytes, or a server holding no cache, is refused `cache_fault` with no `serving` line (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box`: a link at the blob's name, a file one byte short of the row's and a server holding no cache are each refused `cache_fault`; open the file without `O_NOFOLLOW`, and the link's target is served; drop the length check, and the short file is served (each measured 2026-11-29) |
| a pull's `serving` line comes within the setup's one deadline (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box`: a pull whose lookup is held past a deadline shortened to 300 ms is refused `store_unavailable`; push the deadline an hour out, and the box's ask meets its own bound unanswered (measured 2026-11-29) |
| a pull's cache open is bounded by the setup's one deadline, and the claim goes at the refusal (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box`: a cache open kept in its thread past a 300 ms deadline is refused `store_unavailable`, and the next ask is answered by its own refusal, not `already_connected`; drop the open's bound, and the ask waits on the kept open (measured 2026-11-29; the open kept, not slept, since 2026-11-30) |
| a revoke of a pull's credential ends the pull in flight and frees its permit (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_revoke_ends_a_transfer_in_flight_and_lets_its_permit_go`: a 32 MiB transfer the box does not read holds its permit while the credential is live, and the admin credential's revoke frees it, under a transfer bound past the test's ten-second ceiling; signal no setup connection from the listener's close, and the permit is held past the ceiling (measured 2026-11-29; the bound since 2026-11-30) |
| a revoke whose notification was lost ends a pull in flight at the listener's sweep (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_lost_revoke_ends_a_transfer_at_the_sweep`: the admin credential revoked at the store with no notification, the sweep frees its permit, under a transfer bound past the test's ceiling; sweep the live connections alone, and the permit is held past the ceiling (measured 2026-11-29; the bound since 2026-11-30) |
| a sweep that cannot read a row reads it again while the connection stands, and closes only on a read that finds the credential no longer live (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_sweep_that_cannot_read_a_row_reads_it_again`: the credential revoked at the store with no notification and the sweep's first three reads failing, its permit is freed, under a transfer bound past the test's ceiling; skip a row the sweep cannot read, and the permit is held past the ceiling (measured 2026-11-29; the bound since 2026-11-30) |
| a FIFO at a partial's name is refused without waiting; a folder made and gone again ends the walk (section 8.3) | perturbations in `src/link/dir_at_tests.rs`: `a_fifo_at_a_partials_name_is_refused_without_waiting`, the open returns an error within two seconds; open without `O_NONBLOCK`, and it waits for a reader. `a_folder_gone_again_each_time_ends_the_walk_with_a_refusal`, every folder made removed again ten times, the walk refuses naming it after three tries; try a hundred times, and the walk stands (each measured 2026-11-30) |
| a file's ask waits out the last file's claim: `already_connected` is a setback within the bound (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_files_ask_waits_out_the_last_files_claim`: the first pull's claim kept past its last byte until the next file's ask is counted refused `already_connected`, then let go, a two-part pull is `done`; retry `busy` and `store_unavailable` alone, and the second file is refused `already_connected` (measured 2026-11-29) |
| a cache open holds a permit of its own until it returns, and an ask with none free is refused `busy` (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_stalled_disk_cannot_pile_opens_past_the_bound`: four opens kept in their threads past a 300 ms deadline are refused and still hold their permits, and a fifth ask is refused `busy` with no fifth open counted; let the permit go with the refusal, and the fifth is served (measured 2026-11-29; the opens kept, not slept, since 2026-11-30) |
| the `serving` line is written by the setup's deadline or not at all (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_serving_line_is_written_by_the_setup_deadline_or_not_at_all`: the line's write kept, the ask seen reaching it, and let go 700 ms after, past the 500 ms deadline that began before it, the box hears no `serving`; bound the line by the silence bound, and the late line is served (measured 2026-11-29; the write kept since 2026-11-30) |
| a credential's close ends a pull's ask while its approval or open waits, `not_live`, and one read before the hand-over keeps a closed credential from its `serving` line (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_credentials_close_ends_a_pulls_ask_while_it_waits`: with the approval stalled, then the open kept, under a one-minute deadline past the test's ceiling, the close, sent once each is seen reached, answers each ask `not_live`; wait for either whatever the close, and the ask waits past the ceiling (measured 2026-11-29; the arrivals counted since 2026-11-30) |
| the sweep's retry worker, ended by a panic with rows waiting, starts another, and the reconnect sweep runs on a task of its own, one at a time, so a notification during it closes at once (section 8.3) | perturbations in `src/setup_pull_tests.rs`: `a_panicked_retry_worker_hands_its_rows_to_a_new_one`, the worker panicking at its first pass and no later sweep, the permit is freed, under a transfer bound past the test's ceiling; let the guard lower the flag alone, or leave it unarmed, and it is held past the ceiling (this replaces the second review's `a_retry_worker_that_panics_lets_a_later_sweep_retry`). `a_revoke_notified_during_a_reconnect_sweep_closes_at_once`, the sweep's reads kept, a revoke raised while it is seen reading frees the permit, and two more losses, each counted once the channel's loop has asked its sweep, make two passes in all, never two at once; await the sweep in the channel's loop, and the second loss is never taken (each measured 2026-11-30) |
| the `serving` line's deadline is read before its write is polled, and each cache read is bounded by the silence bound under a read permit it holds until it returns (section 8.3) | perturbations in `src/link/listener.rs`'s `transfer_tests`: `a_serving_line_past_its_deadline_is_never_written`, a sink that takes every byte at once, a past deadline writes nothing and ends `Late`, a deadline ahead writes everything; bound the line by tokio's `timeout_at`, and the late line is written. `one_deadline_covers_the_permits_wait_and_the_read`, under a two-second bound the permit let go at a floor of 1.2 s after the transfer is seen waiting and the kept read at a floor of 1.2 s after it is seen reading, the transfer ends `ReadStalled` at the one deadline (`ReadsHeld` where it ended before the read was seen, the permit's floor run past the bound); give the wait and the read a bound each, and it streams whole. `one_deadline_covers_a_chunks_read_and_its_write`, under a two-second bound the kept read let go at a floor of 1.2 s after it is seen and the box reading nothing for a floor of 1.2 s more, the transfer ends at the one deadline; give the write a bound of its own, and it streams whole (each measured 2026-11-30). `a_stalled_cache_read_ends_its_transfer_at_the_bound`, a read kept in its thread under a 200 ms bound ends the transfer with its transfer permit free and its read permit held, a second transfer ends `ReadsHeld` at its bound, a third seen waiting for the permit gets it when the read is let go and streams whole, and a three-chunk file streams whole; read without the bound, and the transfer waits on the kept read past the ceiling (each measured 2026-11-30) |
| a partial is looked at again before it resumes, and fetched from offset zero where it is gone with its folder (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_partial_gone_with_its_folder_starts_again_from_zero`: a blob present and a partial of half another in one folder, the folder removed before step 4, both fetched whole, `done`; resume without looking again, and the partial's fetch fails (measured 2026-11-30) |
| a blob found present is looked at again before its links are written, and fetched where it is gone (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_present_blob_gone_before_its_link_is_pulled_again`: the first blob removed after step 2 found it, the pull fetches it, its path reads the part's bytes, `pulled`, and with the whole blobs folder removed both are fetched, `done`; link without looking again, and the path dangles, counted `present`; look again without making the folder, and the pull ends `fault` (measured 2026-11-30) |
| the listener's stop aborts its workers before the lock goes, and none starts after it; a retry worker that ends at every pass still backs off; an ask finding every read permit held is refused `busy` before its `serving` line (section 8.3) | perturbations in `src/setup_pull_tests.rs`: `the_listeners_stop_takes_a_running_sweep_with_it`, a sweep seen reading and kept there, and a second loss counted once the channel's loop has asked it again, the stop returns within the ceiling, the sweep has ended and no pass follows; leave the sweep out of the stop, and it runs on; let a sweep start whatever the stop, and the aborted sweep's guard starts one. `a_worker_that_panics_on_every_pass_backs_off`, the worker panicking at every pass, its passes come at least 100, 200, 400 and 800 ms apart, each gap a sleep's floor; restart each worker at the first step, and they come 50 ms apart. `an_ask_is_refused_busy_while_stalled_reads_hold_every_permit`, the four read permits held, an ask is refused `busy`, and served once they go; take no permit before the line, and it is served (each measured 2026-11-30) |
| a row a sweep fails again while the retry worker reads it stays waiting, so the worker's own settled read does not remove it (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_row_failed_again_while_the_worker_reads_it_is_kept`: the worker's read answering `live` and kept (a hold no sweep read takes, so its arrival is the worker's), the credential revoked and a second sweep failing the row, and only then the read let go, the permit is freed, under a transfer bound past the test's ceiling; let the sweep leave a waiting row as it is, and the worker removes it while the permit is held past the ceiling (measured 2026-11-30) |
| a revoke of a ticketed pull's credential ends the pull in flight and frees its permit (section 8.3) | perturbation in `src/transfer_link_tests.rs`, `a_revoke_ends_a_ticketed_pull_in_flight`: a 32 MiB part's ticketed pull served to a box that reads nothing holds its permit while the credential is live, and the admin credential's revoke frees it within a second; register no ticketed pull for the close, and the permit is held past that second (measured 2026-11-29) |
| a revoke whose notification was lost ends a ticketed pull in flight at the listener's sweep (section 8.3) | perturbation in `src/transfer_link_tests.rs`, `a_lost_revoke_ends_a_ticketed_pull_at_the_sweep`: the admin credential revoked at the store with no notification, the ticketed pull streams on until the sweep, which frees its permit within a second; sweep no ticketed pull, and the permit is held (measured 2026-11-29) |
| a write stalled past the silence bound drops the transfer and lets its slot go (section 8.3) | **owed**: a reader that stops reading sees the connection dropped within the silence bound, and its slot is let go; write with no bound, and the stalled transfer holds its slot |
| at most four transfers run at once (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `at_most_four_transfers_run_at_once`: with three of the transfers' permits held, as three transfers in flight hold them, a pull is served, with four held it is refused `busy`, and once they are let go it is served; allow eight, and the pull beside four held is served (measured 2026-11-29). One box holds one setup connection at a time, so the bound binds across boxes |
| a transfer ends with its connection: at the listener's halt it ends at once, and a connection task aborted takes its writer with it, so no transfer streams on with its permit past the credential's claim (section 8.3) | perturbations in `src/setup_pull_tests.rs`, with a box holding a 32 MiB transfer open and reading nothing: `a_halt_ends_a_transfer_in_flight_and_lets_its_permit_go`, under a transfer bound past the test's ten-second ceiling, the orderly stop returns within the ceiling with the permit free; wait for the writer whatever the halt, and the stop waits past the ceiling; `an_aborted_connection_takes_its_transfer_with_it`, every connection task aborted with no halt frees the permit; let the writer's handle go without aborting it, and the permit is held past the ceiling (each measured 2026-11-29; the bound since 2026-11-30) |
| a pull beside a live admin connection of the same credential is refused `already_connected` (section 8.3) | perturbation in `src/enrollment_tests.rs`, `a_setup_ask_beside_a_standing_connection_is_refused_and_counts_for_nothing`: a pull beside the standing admin connection is refused `already_connected`, as `describe` and `report` are; drop the live connection from the setup's admission, and the pull is answered (measured 2026-11-29) |
| a file crosses as raw bytes after one `serving` line, from the offset asked, with no frame inside them, and the box never reads them as frames (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `the_console_serves_a_verified_picks_blob_from_the_offset_asked`: a pull from byte five reads the cache file's bytes from it to its end, a transfer cut after seven bytes ends there, and a part whose bytes are frame lines, refusals among them, reads back whole as bytes; seek to the start whatever the offset, and the bytes differ (measured 2026-11-29) |
| the box resumes from its partial's length, the partial hashed again, after a cut within a run and after an earlier run (section 8.3) | perturbations through the real listener in `src/setup_pull_tests.rs`, `a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed`: a transfer the console cuts after seven bytes is retried from them, each byte counted once, and a partial an earlier run left sends only its rest; retry a cut from zero, and the bytes count twice; take a partial for nothing, and it sends its whole (each measured 2026-11-29) |
| the box renames only on a SHA-256 match, and a mismatch removes the partial and exits `fault` (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed`: a byte flipped in the console's cache file reads `mismatch`, leaves no blob and no partial, and exits `fault`; rename on the length alone, and the command exits 0 with the flipped blob standing (measured 2026-11-29) |
| a blob standing with its digest is found and not fetched (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_pull_fills_the_directory_with_no_adapter_and_with_one`: once an adapter is picked, a run reads the decoder's parts `present` with nothing sent and the console serves the adapter's file alone, and a run with every file standing serves none; take a standing blob for missing, and the console serves the decoder's parts again (measured 2026-11-29) |
| the box refuses before any byte where the free space is short, or where a path is out of its snapshot or a blob out of its shape (section 8.3) | perturbations in `src/setup_pull_tests.rs`, `a_pull_short_of_room_writes_nothing`: a need past the free space exits `fault` naming both, with no `file` line, no file written and no file asked; drop the space check, and the command goes on to ask the console for the file; and in `src/link/setup_pull.rs`, `a_path_out_of_its_snapshot_or_a_blob_out_of_its_shape_is_refused_at_the_plan`: a path with `..`, `.`, an empty component or a control byte, another commit's or repository's, and a blob out of its shape are each refused at the plan; drop the check of a path's part in its snapshot, and the `..` path is planned (each measured 2026-11-29) |
| one `setup pull` writes into `--into` at a time; a linked folder on the way to a blob is refused before any partial is read or removed; an empty verified file is placed, its folder made though no byte is left to write; a mismatch keeps its precedence over a later refusal, and a partial that cannot be removed is named (section 8.3) | perturbations in `src/setup_pull_tests.rs`: `a_second_pull_into_the_place_is_refused_while_one_runs`, the place locked, a pull exits `fault` saying another runs, nothing written and no setup ask, its describe included, reaching the console (counted at the listener), and once the lock goes it is `done`; take no lock, and it runs. `a_linked_folder_on_the_way_to_a_blob_is_refused_before_any_partial_is_touched`: the repository's folder a link outside `--into` holding an oversized partial, the pull exits `fault` and the partial stands whole; let the walk from the locked directory follow a link, and it is removed. `a_folder_swapped_after_the_walk_is_never_followed`: the repository's folder swapped for such a link after step 2 opened its blobs folder, the pull exits `fault` and the partial outside stands whole; open the blobs folder by its path again for the read, or let the walk follow a link, and it is removed or cut. `an_empty_verified_file_is_placed`: an empty part is `done`, a link to an empty blob; make no partial for it, and the rename fails the pull. `an_empty_blob_alone_has_its_folder_made`: both parts empty, so one empty blob and no byte left, the pull is `done`; make the folders only where bytes are left, and it exits `fault`. `a_mismatch_keeps_its_precedence_over_a_later_refusal`: the first blob flipped and the second short at the console, the run exits `fault` naming both; return the refusal whatever came before, and it exits `refused`. `a_partial_that_cannot_be_removed_is_named`: whole-length partials of wrong bytes and every partial's unlink under the place made to fail at the call, whatever the test process's privileges, the run names the partial that remains, and it stands; drop the removal's error, and the reason says it is removed (each measured 2026-11-29) |
| the box never replaces what stands at a snapshot's place unless it is a link: a file there is a fault naming it, before any byte and again at the link, and is left (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_file_at_a_snapshots_place_is_left_and_refused`: a regular file at the decoder's first part's place exits `fault` naming it, with no `file` line and no file asked, and stands with its bytes; a link leading nowhere at the same place is replaced and the part reads through it; take any place as free, and the link is renamed over the file and the command exits 0 (measured 2026-11-29) |
| a partial that grew past its blob between its length's check and its hash is never resumed (section 8.3) | perturbation in `src/link/setup_pull.rs`, `a_partial_that_grew_past_its_blob_is_refused`: hashed bytes past the blob's are a fault naming the partial, and the blob's bytes or fewer are resumed from; take the bytes read whatever they are, and the grown partial is resumed (measured 2026-11-29); the room's sum never subtracts past zero. The growth itself is not raced |
| a pick not verified ends `setup pull` `refused` `not_verified` before any byte (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `a_pull_of_a_pick_not_verified_is_refused_before_any_byte`: the command writes no `file` line and nothing under `--into`, and asks for no file; pass over the pick's state in the plan, and the command asks the console for the first file and writes its `file` line (measured 2026-11-29) |
| `setup pull --into` names a place with no `..` component, refused as usage with its own reason before the config is read (section 8.3) | perturbation in `src/setup_pull_tests.rs`, `an_into_through_a_parent_is_usage`: a place through `..` that resolves to a directory that stands exits `usage` naming the reason, no `file` line, nothing written under it; drop the refusal before the run, and the place is refused later as a `fault` (measured 2026-12-01) |
| `setup pull` writes one `file` line per path and one line for the whole, and exits 0 only where every file stands and matches (section 8.3) | tests in `src/setup_pull_tests.rs`, `a_pull_fills_the_directory_with_no_adapter_and_with_one` and `a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed`: each run's lines name every path with its size, bytes sent, SHA-256 and result, then the whole's with its counts, exit 0 where every file stands and `fault` on a mismatch |
| the appliance dials no host but the console its config names, for every byte of a model (section 8.3) | review, over `src/link/setup_pull.rs`: every dial is the setup link's, `box_commands::setup_link` over admin-con's config, to its `server`, and the command reads no token and names no other host |
| a part of any size streams whole through the console and the box, with no adapter and with one, and neither holds a file in memory (section 8.3) | test in `src/setup_pull_tests.rs`, `a_large_part_streams_whole_with_no_adapter_and_with_one`: a 64 MiB part, written and hashed a MiB at a time, is laid whole under its SHA-256 with the other part, and once an adapter is picked the next run pulls its file alone; review, over `write_transfer` in `src/link/listener.rs` and `fetch` in `src/link/setup_pull.rs`: each passes the file through one buffer of 256 KiB, written out before the next read; measured 2026-11-29, a 4 GiB part laid at a peak resident set of 56.5 and 56.6 MiB in two runs, the console, the box and the test in one process. The built binary is not run against the in-process listener, since a connector's config and key must be root's and a test makes none; the usage test in `tests/box_commands_usage.rs` runs it on the command's form |
| a part of any size crosses in Confirm's transfer through the real listener and the real admin-con, laid whole under its SHA-256 and read through its snapshot link, and neither side holds it in memory (section 8.3) | test in `src/transfer_box_tests.rs`, `a_large_part_transfers_whole_and_its_throughput_and_peak_are_measured`: the decoder's first part replaced by 64 MiB of pseudo-random bytes (`WWT_TRANSFER_MIB` MiB in a measurement run, run alone), asked as Confirm asks it at the default pace, ends `done` with every path `pulled`, the placed blob hashing to its name in every run; in a measurement run the process's peak resident set, reset before the transfer, grows under 256 MiB; perturbation: one read buffer the size of the part, and a 1024 MiB part grows the peak 1024.5 MiB and fails; measured 2026-11-30, 1024 MiB in 4.152 s (246.6 MiB/s, the peak grown 1.1 MiB) and 4096 MiB in 13.562 s (302.0 MiB/s, the peak grown 0.9 MiB), over loopback TLS with the console and the box in one process, not an appliance's |
| a ticketed pull is admitted beside the live admin connection only with a live ticket of that row naming a blob of its transfer's plan, and answered as `pull` is; a plain pull beside the live connection is still refused (section 8.3) | perturbations through the real listener with a fake admin-con in `src/transfer_link_tests.rs`: `a_ticket_admits_a_pull_beside_the_live_link_and_nothing_else_does`, a transfer's frame carries a ticket of 64 hexadecimal digits, the ticket admits a pick's blob served whole while the admin connection stays live, heard and offered, a plain pull is refused `already_connected`, a stranger's ticket `no_ticket`, a blob outside the plan and a pick the ticket's plan leaves out `not_picked`, and the ticket admits nothing once the transfer's end lands; compare no ticket's digest, and the stranger's ticket is served; skip the plan's check, and the pick left out is served. `another_rows_ticket_is_refused`: a second agent's ticket on the first's credential is refused `no_ticket`; look the ticket up in every agent's transfer, and it is served (each measured 2026-11-29) |
| a transfer is asked only of a live admin connection whose hello offered it, one per agent, and ends with that connection or its bound, the row ended and the waiter told (section 8.3) | perturbations in `src/transfer_link_tests.rs`, `a_transfer_is_asked_only_where_offered_and_ends_with_its_link`: no connection is refused not connected, a hello without `transfer` refused with its `no_transfer` word and a word of no kind kept as none, a second ask while one runs refused running, progress naming another transfer dropped and its own held, and the connection's drop ends the row `ended` with the waiter hearing the link ended and the ticket admitting nothing; past a shortened bound the same; take every admin hello as offering, and the hello without it is asked; end the transfer on the gate plane's teardown alone, and the waiter hears nothing; wait a thousand bounds, and the bound's end never comes (each measured 2026-11-29); `no_transfer_is_asked_of_a_connection_whose_teardown_began`: the teardown held past its transfer's loss with the live entry still offering, an ask is refused not connected; mark no entry torn, and the ask is taken and its waiter hears nothing; `a_transfers_ticker_ends_with_it`: admin-con's slot mid-transfer, its read held at the listener, ended as a lost link ends it, and no sender of the write path is left within five seconds; spawn the ticker unguarded, and its sender outlives the transfer (each measured 2026-11-30) |
| admin-con's end is landed before Confirm hears it, `done` only where every path is `found` or `pulled`, a report the store refuses lands `failed` with no file rows, and the listener's start ends every running transfer (sections 8.3, 6.2) | perturbations in `src/transfer_link_tests.rs`, `a_transfers_end_is_landed_first_and_done_only_where_every_path_is_right`, and `store::transfer::tests::done_lands_only_where_every_path_is_on_the_disk`: an end saying done over a failed path lands `failed` with every file row and the waiter hears `failed`, a path of no shape lands `failed` saying the report could not be recorded, one transfer runs per setup at the store, and the start's end leaves none running; tell the waiter before landing, and the row still runs when it hears; land the box's word as given, and done over a failed path lands done; end nothing at the start, and the transfer runs on (each measured 2026-11-29); `done` covers the plan the listener kept exactly: in the same test a `done` leaving the plan's first path out lands `failed` naming it, and in `store::transfer::tests::done_covers_the_plan_exactly` a short list, a path outside the plan, a path named twice and a changed blob, size or SHA-256 each land `failed` naming the path; take the box's word for `done` over the plan, and both fail (measured 2026-11-30) |
| the transfer lays the plan's files into `models_dir` on `setup pull`'s steps over ticketed pulls: folders 0755 and blobs 0644 whatever the umask, names outside the plan left alone, a found blob moving no byte, a cut resumed, and a wrong byte never placed (section 8.3) | perturbations in `src/transfer_box_tests.rs`, admin-con run in-process on an enrolled box's config against the real listener, `models_dir` a temporary directory: `the_transfer_fills_the_models_place_with_no_adapter_and_with_one`, the decoder's two parts pulled and read through their snapshot paths, the folders 0755 and the blobs 0644, `lost+found` and a stray file left, then with an adapter picked its file alone pulled and the decoder found, then nothing moved; set no mode on the partial, and the blobs stand 0600; set none on a folder made, and it stands 0700; skip the found blob's check, and the second transfer pulls the decoder again; ask each file as a plain pull, and the console refuses it beside the live link. `a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed`: a cut file is asked again and the transfer is `done`; a byte flipped at the console fails the path saying its bytes do not hash, with no blob and no partial left; rename on the length alone, and the flipped blob stands. `a_transfer_beside_a_pull_into_its_place_is_refused`: with `models_dir` locked as a running `setup pull` holds it, the transfer ends `failed` saying another pull runs, nothing asked, and once the lock goes it is `done`; take no lock, and it runs. `a_linked_folder_in_the_place_fails_its_paths_before_any_partial_is_touched`: the repository's folder a link outside `models_dir` holding an oversized partial, each decoder path fails naming the folder and the partial stands whole; drop the folder check, and it is removed (each measured 2026-11-29) |
| a verified blob is remembered in `.weaver-verified` and found again without reading it, a blob whose modification time moved is hashed again, and a found blob of another mode is set 0644 (section 8.3) | perturbations in `src/transfer_box_tests.rs`, `a_remembered_blob_is_found_unread_and_a_wrong_mode_is_set`: after a transfer the first part is set 0000 and the second's modification time moved, and the next transfer finds both, sets the first 0644 and moves no byte; read the memory as empty, and the unreadable part fails; set no mode on a found blob, and it stays 0000. `link::verified::tests::a_blob_is_known_only_as_it_stood`: the memory is written 0644 and read back, another SHA-256 or a moved modification time is not known, and a memory of no shape reads as empty (each measured 2026-11-29) |
| admin-con offers the transfer only where `models_dir` stands as its own directory, and names why where it does not (section 8.3) | perturbation in `src/transfer_box_tests.rs`, `admin_con_offers_the_transfer_only_where_its_place_stands`: none named and a path not absolute read `not_configured`, a missing place `missing`, a file `not_a_directory`, a link `a_link` with or without a trailing slash, a missing place with one `missing`, a path through `..` `not_configured`, and admin-con run with no `models_dir` has the listener hold `not_configured`; offer the missing place, and it is offered; read the last component's status by its whole path, which follows a link that a slash ends, and the slashed link is offered (measured 2026-12-01). `not_own` needs a second user, which a test running as one cannot make: review, over `offer` in `src/link/transfer_box.rs` (measured 2026-11-29) |
| `models_dir` is reached without following a link at any component of its path, and the transfer's lock and every name it writes are reached from that walk's descriptor (section 8.3) | perturbations in `src/transfer_box_tests.rs`, `admin_con_offers_the_transfer_only_where_its_place_stands`: a place reached through a linked parent reads `a_link` and is not locked, the same place named directly offered and locked; check the last component alone, and the place through the link is offered; open the lock's place by its path, and it is locked through the link (each measured 2026-11-30) |
| a folder the transfer makes stands 0755 and a partial it resumes 0600, whatever the umask (section 8.3) | perturbations in `src/link/dir_at_tests.rs`: `a_shared_folder_stands_0755_under_a_umask_taking_the_owners_read`, the walk run in a child of the test binary under umask 0477; reopen the made folder `O_RDONLY` to set its mode, and the child's walk is refused; `a_private_partial_resumed_is_made_0600_before_a_byte_is_appended`: set no mode on a resumed private partial, and it stays 0644 (each measured 2026-11-30) |
| no write of an aborted transfer lands after the place is free, and what stands is hashed off the runtime (section 8.3) | perturbations in `src/transfer_box_tests.rs`: `an_aborted_transfers_write_holds_the_place_until_it_lands`, each partial write slowed to 6 s and admin-con stopped with the first in flight, the place locked until it lands; write with no clone of the place's lock, and the place is free while the write is in flight; `what_stands_is_looked_at_off_the_runtime`, step 2 and step 4 each slowed 1.5 s on their thread, the test's one-thread runtime never stalled 0.75 s; run either on the runtime, and it stalls 1.5 s (each measured 2026-11-30) |
| admin-con's progress reaches the server after a full write path, holds only the plan's blobs, and never another transfer's (section 8.3) | perturbations: in `src/link/transfer_box.rs`, `a_snapshot_the_full_path_refused_is_sent_at_a_later_tick`: mark nothing changed again on a full path, and the later tick sends nothing; in `src/transfer_link_tests.rs`, `a_transfer_is_asked_only_where_offered_and_ends_with_its_link`: keep progress whatever transfer it names, and the listener writes no line dropping it; keep every blob a frame names, and a stranger's name is held (each measured 2026-11-30) |
| a transfer's end the store refuses is written again until it lands, and every read Confirm makes comes before the row is begun (sections 6.2, 8.3) | perturbations: in `src/transfer_link_tests.rs`, `a_transfer_is_asked_only_where_offered_and_ends_with_its_link`, the link's end refused twice, the row still ends `ended`; in `src/confirm_transfer_tests.rs`, `a_transfer_begun_and_not_asked_is_ended_though_the_store_refuses_its_end`, the link gone at the ask and the end refused twice, the row ends and Confirm again writes the tuple; write a refused end once, and both rows stay `running` (each measured 2026-11-30) |
| the verified-blob memory's staging write fails at a FIFO without waiting (section 8.3) | perturbation in `src/link/verified.rs`, `a_fifo_at_the_staged_name_fails_the_write_without_waiting`: open the staged memory without `O_NONBLOCK`, and the write waits past two seconds (measured 2026-11-30) |
| Confirm's pane names each bar by its file, an ended transfer's fragment links to the Confirm form, and a transfer not offered names the way on, never a copy by hand as an alternative (section 6.2) | perturbations in `src/confirm_transfer_tests.rs`: `confirm_writes_the_tuple_only_once_every_file_stands_on_the_models_disk`, draw a bar with no name, and its name is not its row's; `a_failed_file_writes_no_tuple_and_confirm_again_resumes`, draw no link in the ended fragment, and it leaves no way to the form; `confirm_refuses_a_link_down_or_a_transfer_not_offered_and_writes_nothing`, offer the copy by hand as an alternative, and it fails (each measured 2026-11-30) |
| each door refuses the other plane's credential `wrong_door` before the first frame, and admits its own (section 8) | perturbation in `src/link/tests.rs`, `each_door_refuses_the_other_planes_certificate`: drop the door check, and a gate credential at the management door is not refused (measured 2026-11-25) |
| one door for both planes admits both and says so on the register page and the agent page (section 8) | perturbation in `src/link/tests.rs`, `a_shared_door_admits_both_planes_and_says_so`: let the shared door admit the admin plane alone, and the gate's admission fails; in `src/agents_tests.rs`, `the_register_page_and_the_agent_page_say_how_many_doors`: drop the line from the register page, and it fails (each measured 2026-11-25) |
| the data door never serves the pairing protocol (section 8) | perturbation in `src/link/pairing_tests.rs`, `the_data_door_never_serves_the_pairing_protocol`: serve the pairing at every door, and a box dialing the data door waits there (measured 2026-11-25) |
| a connector dials from its `local_address` where one is named (section 8) | perturbation in `src/link/client_tests.rs`, `a_connector_dials_from_its_local_address`: drop the bind, and the server sees the connection from `127.0.0.1` (measured 2026-11-25) |
| `gate_listen` and `gate_address` parse, default absent, and `gate_address` without `gate_listen` is refused at load; gate-con's config carries the data door's address (section 8) | `src/config.rs`'s tests, `the_data_door_is_optional_and_its_address_needs_it`; perturbation in `src/agents_tests.rs`, `the_register_page_and_the_agent_page_say_how_many_doors`: write the management door's address into gate-con's config, and the two-door case fails (measured 2026-11-25) |
| every line on the weaver-admin service's socket is read within its bound and never past it: the opening's answer at 4096 bytes within 11 seconds, a control line at 256 KiB, a log line at 64 KiB, and the connector's own lines at 4096 bytes before a byte is sent (section 7.2) | tests in `src/link/admin_service_tests.rs` against the fake service of `src/link/fake_service.rs`, among them every opening word at each purpose it answers; perturbation, `an_answer_past_its_bound_is_malformed`: read the opening's answer at `usize::MAX` in place of `OPENING_BOUND`, and the client answers `Open` on a padded answer past 4096 bytes (measured 2026-11-27) |
| admin-con holds its connection with no box fact: the door closed for the reason that no agent is laid, an empty ceiling with nothing asked of the service, and no entry raised (section 7.2) | perturbation in `src/link/admin_con_tests.rs`, against the real listener on a row whose gate is not enrolled, run as the binary runs it, `admin_con_with_no_box_fact_is_admitted_with_the_door_closed_and_no_alert`: choose the service's invoker with no agent laid, and its unanswered grants raise an alert (measured 2026-11-27) |
| admin-con's one box fact, `admin_socket`, chooses the invoker, a retired member is refused naming it, and the door with no agent laid is closed for that reason (section 7.2) | perturbation in `src/link/admin_con_tests.rs`, `one_box_fact_chooses_the_invoker_and_retired_members_are_refused`: drop the empty path's branch in `dial_relay`, and the door answers the relay's dial error (measured 2026-11-25); drop the refusal of a retired member, `weaver_admin`, `trace_socket` or `admin_log`, and the old config loads with the member ignored (measured 2026-11-27) |
| an admission on a plane a pairing set to not enrolled is refused `not_live`, never as a store failure (section 8) | perturbation in `src/link/tests.rs`, `an_admission_on_a_plane_set_to_none_is_refused_not_live`: read the fingerprint as a string, and the admission fails decoding (measured 2026-11-25) |
| a mistyped `local_address` is refused naming the member and never its value (section 8) | perturbation in `src/link/admin_con_tests.rs`, `a_mistyped_local_address_is_refused_naming_the_member`: drop the member from admin-con's list, and the refusal names none; drop the check by name in `client::parse_config`, and the refusal names the file's first member, since serde's flatten drops the member's place (each measured 2026-11-25) |
| the credential's value is in no answer or log line of `weaver-claude`, and in no file but its credential file | perturbation in `src/claude_tests.rs`: `the_credential_is_one_its_files_own_and_its_value_in_no_answer` sets a key and replaces it with a token, and no answer carries either value; the file is 0600 and holds the token alone; four malformed `credential_set` lines are each refused `malformed` with no value in the refusal, the stored token standing; a file others may read answers `unreadable` and a send is refused; let a malformed ask's refusal quote its line, and the value is answered; drop the file's mode check, and the readable file is used. `the_credentials_value_is_in_no_log_line` captures every line logged over a set, a check, a status, a malformed set and a run, through `test_log::scoped`, and finds neither value. `the_childs_environment_holds_one_credential_and_nothing_inherited` reads the one file the value reaches besides the credential's, the child's environment (each measured 2026-11-30) |
| `weaver-claude` admits a connection only from the uid its config names | perturbation in `src/claude_tests.rs`, `a_peer_of_another_uid_is_refused`: a config naming another uid than the test's, a `send` and a `credential_status` are each answered `not_admitted` and the program never runs; drop the uid check, and the send is answered (measured 2026-11-30) |
| an ask's line is whole only at its newline: one cut before it is refused `malformed` and never done | perturbation in `src/claude_tests.rs`, `an_ask_cut_before_its_newline_is_malformed_and_never_done`: a whole `send` whose writer shuts its half before the newline is answered `malformed` and the program never runs; drop the newline's check in `service::read_ask`, and the send is answered with a run (measured 2026-12-01) |
| Claude Code's environment holds exactly one credential variable and nothing inherited | perturbation in `src/claude_tests.rs`: `the_childs_environment_holds_one_credential_and_nothing_inherited`, a stand-in `claude` writing its environment, finds exactly `PATH` (the configured folder alone), `HOME`, `CLAUDE_CONFIG_DIR`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` and `ANTHROPIC_API_KEY`, the shell's own names set aside; a token set in the key's place gives `CLAUDE_CODE_OAUTH_TOKEN` and no key; start the child without clearing its environment, and the test's own variables reach it. `a_spawn_under_test_needs_the_stand_in_alone`: under test the program spawns only from a folder carrying the stand-in's mark and only with that folder as its whole `PATH`; drop the check, and a `PATH` with another folder in it runs the program. `a_second_send_is_busy_and_a_stop_ends_the_whole_group` and `a_run_past_its_bound_is_cut`: a stop and the bound each end the child's whole process group; signal the child alone, and its own child outlives it (each measured 2026-11-30) |
| a draft's path that leaves the drafts folder, passes a link or names a file that is not regular is refused | perturbation in `src/claude_tests.rs`, `a_drafts_path_outside_through_a_link_or_not_regular_is_refused`: a file in a folder is read; `../x`, an absolute path, `sub/../a.txt`, `./a.txt` and the empty path are `outside`, a link at the end and a linked folder on the way are `a_link`, a FIFO and a folder `not_regular`, a missing name `not_found` and a file past the bound `too_large`; admit a parent component, and `../x` reads the file beside the drafts folder (measured 2026-11-30) |
| Claude Code reads nothing of its working folder as settings, MCP servers or memory, and so runs no command a run wrote | perturbation in `src/claude_tests.rs`: `a_run_is_sent_and_answers_what_it_wrote` and `a_tokens_check_spends_one_turn` read the arguments the stand-in was given, `--safe-mode`, `--setting-sources user` and `--strict-mcp-config` on both, no `--bare` and no `--max-turns`, writes allowed as `Edit(./**)` and `Write(./**)` and denied to `.claude/`, `.mcp.json`, `CLAUDE.md` and `CLAUDE.local.md`; drop `--safe-mode` from the run, and the test fails. `a_send_is_refused_while_settings_are_planted`: each of the four planted at the drafts folder's root, `.claude/settings.json` with a hook and a link at `.claude` among them, refuses a `send` `planted` and the program never runs; drop the check, and the stand-in runs beside the hook (each measured 2026-11-30) |
| every end of a run ends its whole process group before the next run is admitted, a process ignoring `SIGTERM` included | perturbation in `src/claude_tests.rs`: `a_process_ignoring_sigterm_ends_with_a_stop`, a grandchild that ignores `SIGTERM` under a leader that dies of it; send `SIGKILL` only where the leader outlives the grace, and the grandchild outlives the stop. `a_run_that_exits_leaves_nothing_of_its_group`, a run that exits 0 leaving such a process behind; end the group only on a stop or a cut, and the process outlives the run (each measured 2026-11-30) |
| the config and the credential's file are read only where root or the service's own uid owns them, the API's base is `https`, and no temporary copy of the credential outlives a start or a clear | perturbation in `src/claude_tests.rs`: `the_config_is_refused_unless_its_own_shape`, a config of neither owner refused through the owner's seam; drop the check, and it loads. `a_credential_file_of_another_owner_is_unreadable`; drop the check, and the foreign file is read. `the_api_base_is_https_but_for_loopback_under_test`; take `http` to any host, and `http://api.example/` is taken. `a_cut_writes_copy_is_swept_at_start_and_at_clear`; skip the sweep at start, and the planted copy stands (each measured 2026-11-30) |
| what a run wrote is listed from the drafts folder's own descriptor, never through a link | perturbation in `src/claude_tests.rs`, `what_a_run_wrote_is_listed_without_following_a_link`: a file written through a link to a folder outside is not listed, one in a real subfolder is, with its digest; follow links in the walk's status and open, and the outside file is listed (measured 2026-11-30). No test races the walk; the descriptor is the claim's mechanism |
| a wire's test is held apart (no network, no socket under `/run`, no sight of the runner, nothing outliving it) and runs under the Python the config names | perturbation in `src/wire_test_tests.rs`: `a_draft_that_dials_out_reaches_nothing`, a draft dialing a listener the test holds on loopback, fails its dial; drop the network namespace, and the dial reaches the listener. `a_socket_outside_the_tests_folder_is_not_reached`: `/run` is empty to the test and a socket the test holds in a hidden folder is not reached; drop the mounts, and both are seen. `a_test_cannot_remove_the_services_socket`: the runner's socket's folder is empty to the test, its unlink fails, the socket stands and the next test completes; leave the socket's folder off the hidden list, and the draft removes the socket (measured 2026-12-01). `a_test_reads_no_draft_but_its_own_copy`: the drafts folder is empty to the test and another draft there is not read; leave the drafts folder off the hidden list, and it is read (measured 2026-12-01). `the_runners_config_is_absolute`: a socket's folder or a drafts folder holding the scratch folder or the Python is refused, and so is one of `/run`, the socket's folder and the drafts folder within another; drop the first check, and a socket beside the scratch folder is taken, and drop the second, and a drafts folder within the socket's is taken (each measured 2026-12-01). `a_test_cannot_signal_the_runner`: a `SIGSTOP` to the runner's pid and to the test's parent reaches neither; drop the PID namespace, and both are stopped. `nothing_of_a_test_outlives_it`: a process that left the group by `setsid` ends with the test; drop the PID namespace, and it outlives the test. `a_draft_that_loops_is_cut_and_its_group_ended`: a test past its bound is cut and a forked process ignoring `SIGTERM` ends with it; end the leader alone and drop the PID namespace, and it outlives the cut. `a_test_dropped_mid_run_leaves_no_folder_and_nothing_running`: make the folder's drop do nothing, and its folder stays. `a_test_that_cannot_be_held_apart_is_refused_no_isolation` and `a_spawn_error_not_the_isolations_is_refused_failed`: answer every spawn error one way, and one of the two fails. `a_wrong_python_is_refused`: a start on another version is refused, and a Python changed since the start refuses a test `wrong_python`; drop the check at a test, and the changed Python runs it. `a_draft_that_passes_runs_with_the_fixtures_beside_it` finds the environment exactly `HOME` and `LC_ALL`, `-I` in force and the test its namespace's init; start the child without clearing its environment, and the test's own variables reach it. In `tests/wire_test_start.rs`, `the_runner_is_not_dumpable`: the real binary's environment is not readable through `/proc` by a process of its uid; drop the call, and it is (each measured 2026-11-30) |
| the board fixture is WeaverAgent's byte for byte | perturbation in `src/wire_test_tests.rs`, `the_fixtures_are_their_pins`: the board's pin is the brief's figure, measured on WeaverAgent's `main` on 2026-11-30, and each fixture's file in `tests/fixtures/` is the bytes the binary carries and matches its pin; change one byte of either file, and its pin fails (measured 2026-11-30). The runner refuses to start where either is not its pin. The Planner measures the board's figure again against WeaverAgent's tree at each push word |
| with `claude_code` off, every page of section 2.16 answers 404 and no socket is opened | perturbation in `src/claude_code_tests.rs`, `with_the_switch_off_every_path_answers_404_and_no_socket_is_opened`: a config naming both sockets with the switch off mounts nothing, an admin's `send` and `test` and a `GET` each answer 404, neither fake service is dialed and nothing is recorded; the same config with the switch on answers the `send`; read the switch as on, and the 404s fail. `the_switch_is_off_by_default_and_on_names_both_sockets`: a switch on without either socket, or with one relative, is refused at load (each measured 2026-11-30) |
| every ask to either service is audited, `send` with its message bounded, and no record carries the credential's value | perturbations in `src/claude_code_tests.rs`: `each_ask_is_one_first_record_and_its_outcome`, a `send`, a status and a `test` each one first record and its `ok` outcome, the run kept naming its ask, the `test` reaching the tester alone, a refused `stop` `failed`, an unreachable socket `failed`, an ask sent and answered with no readable line left with no outcome, and three bodies not of the vocabulary refused with no record; write no outcome at a refusal, write `failed` at an unknown outcome, keep no run, or ask the test of `weaver-claude`, and it fails. `a_run_acknowledged_and_unrecorded_is_never_failed`: a `send` answered with a run already kept is answered 500 naming the run, its first record standing with no outcome; write `failed` for an answered ask whose record fails, as for an ask not sent, and it fails. `a_run_not_of_its_shape_is_an_unknown_outcome`: a `send` answered with a run not of its shape is answered 502 saying it is unknown, with no outcome; write `failed` for it, and it fails (each measured 2026-12-01). `an_ask_without_the_admin_grant_is_refused_with_one_record`: three asks from a person without the grant, each one refusal record and no socket dialed. `a_grant_gone_after_the_gate_is_refused_and_dials_nothing`: the grant removed while the ask is held after the gate, the ask refused in its transaction with its first record's `failed` outcome, no row and no dial; drop the re-check, and the ask is sent. `a_message_is_recorded_whole_and_one_past_its_bound_is_refused`: a 64 KiB message is its row's whole, one byte more is 413 with no record; drop the bound, or cut the message in the row, and it fails. `no_record_carries_the_credentials_value`: a `credential_set` reaches the service with its value, and no row of `audit`, `claude_ask` or `claude_run` holds it, the row its size; record the value, and it fails. `the_client_reads_an_answer_at_the_testers_bound` and `an_answer_past_the_line_bound_is_refused_and_no_listener_is_unreachable`: a `tested` answer whose kept output is every byte escaped to six is read whole, and a line past 4 MiB is refused, never cut; read the line unbounded, and the second fails; a line bound under `ANSWER_BOUND` does not compile, by a constant assertion in `src/claude/client.rs` (each measured 2026-11-30) |
| the two pages of section 2.16 stand for an admin where the switch is on, the bar naming them, and their load asks nothing | perturbations in `src/claude_code_tests.rs`, `the_pages_stand_for_an_admin_where_the_switch_is_on_and_ask_nothing_at_load`: off, both pages answer 404; on, a person without the admin grant is refused 403, an admin reads both with the bar naming Claude Code, every pane's form posts its ask, the credential's status is the page's own post at load, and neither fake service is dialed nor anything recorded; serve a person without the grant, ask the status at the page's load, or name the pages nowhere in the bar, and it fails (each measured 2026-11-30) |
| each ask posted from a page is drawn in the pane that asked, a failure naming its status at 200, and a bare post drawn as the answer's page | perturbations in `src/claude_code_tests.rs`: `the_panels_flow_runs_end_to_end_against_the_fake_services`, send with its context one path a line, the run and its files with a test offered for the draft alone, a file as text escaped, a test's output tail, the missing report, each one first record and its `ok` outcome, and a bare post drawn as a page; offer a test for every `.py`, or draw a bare post as a fragment, and it fails. `a_refusal_is_drawn_in_the_pane_that_asked`: a message past its bound drawn in the pane naming 413, the bare post's 413 its words, the service's refusal drawn with its word, a post not of its form refused 400 with nothing sent; draw the failure at its own status, and it fails (each measured 2026-11-30) |
| a token's check is "Check by one turn", saying it spends one turn of the subscription, a key's says "accepted" and not "works", and the value enters no page | perturbation in `src/claude_code_tests.rs`, `the_credential_page_offers_a_tokens_check_by_one_turn_and_never_shows_the_value`: a token eleven months old drawn with its warning and "Check by one turn"; a key set and drawn with "Check" and the "accepted, not works" note; the value in the fake's line alone, in no answer, row or audit record; label the token's button "Check", and it fails (measured 2026-11-30) |
| each of Claude Code's two units carries every directive of section 8.4 with the value it names, and the other unit's alone not at all | perturbation in `src/claude_units_tests.rs`: `weaver_claudes_unit_carries_every_directive_spec_8_4_names` and `weaver_wire_tests_unit_carries_every_directive_spec_8_4_names` read each template; drop `PrivateNetwork=yes` from the wire test's unit, loosen its `RestrictAddressFamilies` to the claude unit's, give the claude unit `PrivateNetwork=yes`, or turn `MemoryDenyWriteExecute` on, and it fails; put the claude unit back at `UMask=0077`, or drop `SupplementaryGroups=` from the wire test's unit, and it fails (measured 2026-12-01). `each_unit_renders_from_its_parameters_and_refuses_one_unfilled`: every parameter filled leaves none, and one left out is refused naming it (each measured 2026-11-30) |
| each unit template carries every directive section 8.4 requires | owed to child 5 |

| admin-con opens the service at version 3 and falls back to the highest version below it that the service names, declaring the twelve lines' ceiling at version 3, the ten at version 2 and the eight at version 1 (section 7.4) | perturbations in `src/link/service_invoker_tests.rs`: `a_version_3_service_is_opened_at_3_and_grants_the_twelve_lines`: let `admin_service::lines` stop at the ten, and the two lines of the enrollment are left out; `a_version_2_service_is_opened_at_2_and_grants_the_ten_lines`: let `admin_service::lines` name the eight at every version, and the two lines of the loop are left out; fall back to version 1 whatever the refusal names, and the service is opened at 1; `a_version_1_service_is_served_at_version_1`: take the `version_unknown` refusal as it stands, and the grants fail; keep opening below 3 past a restart, and the restarted service stays at 1 (each measured 2026-12-01) |
| a loop's bytes reach the service as the console saved them and come back as laid, each digest checked at each end, and no wire file's text enters a record or a log line (section 7.4) | admin-con's half, perturbations in `src/link/service_invoker_tests.rs`: `a_loop_goes_in_as_sent_and_reads_back_as_laid`, no log line carrying the text: write the install's line without its bytes, and the service refuses it `ask_malformed`; `the_digest_is_checked_before_a_byte_is_written`: drop the check, and the service receives the bytes; `a_header_that_disagrees_with_its_bytes_is_a_fault`: drop the read's digest check, the check for bytes past the count, or the header's judge, and that row's bytes go on; `busy_and_not_granted_are_carried`: read the read's refusals before its start as `unknown`, and its `not_granted` row is red; `a_dropped_install_reads_its_run_and_a_dropped_read_is_unknown`: answer a dropped install as a read is, and it is `unknown` (each measured 2026-12-01); the server's half, perturbations in `src/link/loop_asks_tests.rs`: `an_install_reaches_admin_con_as_saved_and_its_record_names_digest_and_size_alone`: write no install record beside the first, and the record is missing; `an_answer_that_disagrees_with_what_was_sent_is_refused_at_the_door`: take an install's answer without checking that it names the digest and size sent, or drop the read's digest check at the door, and that row is answered; `a_read_answers_what_is_laid_or_the_refusal_audited_as_show_is`: audit a read's refusal as what it found, and it is recorded `ok`; `no_frame_or_install_logged_by_debug_carries_the_wire_text`: derive `Debug` on `WireBytes`, and a frame's `Debug` carries the base64; and in `src/link/admin_con_tests.rs`, `admin_con_answers_a_loop_frame_it_may_not_run_without_running_it`: drop admin-con's digest check at the frame, and the install is answered `outside_ceiling` rather than as malformed (each measured 2026-12-01) |
| `install_loop` and `read_loop` are asked only where the ceiling and the person's grant carry them, only of a connector stating `loop`, and never by the page's plain verb forms (sections 7.4 and 8) | perturbations in `src/link/loop_asks_tests.rs`, `a_loop_ask_is_sent_only_where_the_ceiling_the_capability_and_the_grant_carry_it`: drop the `loop` capability's check, let an install's grant be `read-loop`'s, or leave a loop's line out of the ceiling's check, and that connection or person is sent the install; in `src/link/admin_con_tests.rs`, `a_loop_goes_in_and_reads_back_through_admin_con`: state no `loop` in admin-con's hello, and the install is refused outside the ceiling; `a_version_1_service_states_no_loop_and_is_asked_none`: let the service invoker speak the loop at every version, and the listener reads the connection as taking loops; in `src/verbs_tests.rs`, `the_plain_forms_never_offer_or_take_the_loops_lines`: let the page's lifecycle verbs take the loop's lines, and the page offers them and a post naming one is taken (each measured 2026-12-01) |
| migration `0041` gives the seeded `observer` `read-loop` and the seeded `operator` both loop lines, each version moving with its verbs, and leaves a role an admin wrote as it stands (section 2.13) | perturbations in `src/store/identity_tests.rs`, `the_seeded_roles_gain_the_loops_lines_and_an_edited_one_is_left`: drop the observer's statement, and a fresh observer carries `show` alone; drop the operator's set comparison, and an operator an admin narrowed is widened (each measured 2026-12-01) |
| the console installs a saved version alone, read back shows what is laid against the saved and the ran digests, and every refusal is shown in its words (sections 6.3, 7.4) | perturbations in `src/loop_install_tests.rs`, each measured 2026-12-01: `each_pane_says_the_first_reason_it_is_not_offered`, the ceiling read before the capability, and a connection that stated no `loop` reads the ceiling's reason; `the_loop_page_offers_install_and_read_back_or_says_why_not`, Install drawn offered whatever its reason, and the observer's page carries it enabled; `an_install_lays_the_saved_version_named_and_draws_admins_answer`, the head installed whatever the form names, and the frame carries the second version's digest; `an_install_names_a_saved_version_of_the_agents_alone`, the version resolved without its agent, and another agent's is framed, and migration `0045`'s trigger dropped, and the store's row naming no saved version lands; `read_back_sets_what_is_laid_beside_the_saved_head_and_what_ran`, the head marked against itself, and a head that differs reads "the same as laid". In `src/surfaces/loop_install.rs`: the form's identity unchecked, and `the_install_form_names_one_saved_version_once` fails; a refusal said by its kind alone, and `a_refusal_is_said_in_its_own_words` fails; an unconfirmed install mapped as a refusal, and `an_install_lays_the_saved_version_named_and_draws_admins_answer` answers 500; `fault` left out of the unconfirmed kinds, and the same test reads an install that ran as not installed; a refused read's laid state drawn as none, and `read_back_sets_what_is_laid_beside_the_saved_head_and_what_ran` reads no loop laid; a stop at the enrollment's write said as one before it, and `gate_cons_words_promise_only_what_is_known` fails (each measured 2026-12-01) |
| gate-con is enrolled once, after an agent's first `LoopInstalled` and only where its gate reads `none`, and the server keeps its fingerprint alone (sections 7.4 and 8.2) | perturbations in `src/link/gate_enrollment_tests.rs`, `the_enrollment_follows_loop_installed_and_signs_before_the_certificate_leaves`: ask the enrollment after any install, and the refused install is followed by a request; carry the admin plane's certificate in the answer, and the answer is found carrying it; enroll a gate reading `live` as one reading `none`, and the later install asks again; `the_gate_moves_from_none_to_live_once_by_a_person_who_may_install`: drop the write's re-read of the gate, and the second write fails as a moved row; drop the grant's check, and the observer's write moves the gate; in `src/link/admin_con_tests.rs`, against the real listener, admin-con and the fake service running this repository's `request` and `adopt`, `gate_con_is_enrolled_at_the_loops_install_through_admin_con`: state no `gate` in admin-con's hello, and the install enrolls nothing; `a_version_2_service_states_no_gate_and_an_install_enrolls_nothing`: let the service invoker speak the enrollment at version 2, and the listener reads the connection as taking it (each measured 2026-12-01); `the_enrollment_asks_nothing_where_the_ceiling_lacks_either_line`: drop the check of both lines in the ceiling, and a ceiling lacking `gate-adopt` is sent the request (measured 2026-12-01); `the_gate_moves_from_none_to_live_once_by_a_person_who_may_install`: drop the write's check of the admin credential, and a write over a credential since replaced moves the gate (measured 2026-12-01); `a_request_answered_over_a_replaced_admin_credential_writes_nothing`: compare the row's admin fingerprint read before the request instead of the answering connection's, and a request answered over the replaced box's connection moves the gate (measured 2026-12-01) |
| `gate_request` and `gate_adopt` are the installing person's asks, carried by `install-loop`, asked only of a connector stating `gate` whose ceiling carries the line, and their answers checked at the door (sections 7.4 and 8) | perturbations in `src/link/gate_enrollment_tests.rs`, `the_enrollment_asks_are_carried_by_install_loop_and_sent_only_where_gate_is_stated`: let an enrollment's line need itself as its grant, and the operator's ask is refused; drop the `gate` capability's check, and the connection that did not state it is sent the ask; `an_enrollment_answer_not_of_its_shape_is_refused_at_the_door`: take a `gate_request` naming no request, or a `gate_adopted` naming another agent, and it is answered; in `src/link/service_invoker_tests.rs`, `an_adopts_bytes_are_checked_before_a_byte_is_sent`: drop the digest's check, and the bytes reach the service (each measured 2026-12-01) |
| each plane's answer names its own certificate alone, and `adopt` refuses one naming the other's (section 8.2) | perturbation in `src/link/key_config_tests.rs`, `adopt_refuses_an_answer_or_a_path_not_its_own_and_writes_nothing`: drop the check of the other plane's certificate, and the answer naming both is adopted (measured 2026-12-01) |
| gate-con's service starts when the loop's install lays its config and is skipped, never failed, before it, and its two units read the config at one path, the agent's own gate part (sections 7.4 and 8.1) | perturbations in `src/stage_tests.rs`, `gate_cons_path_unit_starts_its_service_when_its_config_appears`: point the path unit's `PathExists=`, the service's `ConditionPathExists=` or its `--config` at another file, and the three differ; drop `ConditionPathExists=`, and it is not found; `the_manifest_names_every_directory_and_file_parents_first`: stage gate-con's files beneath the config root again, and the agent's gate part holds none; `the_units_pass_the_service_managers_verifier` verifies the path unit (each measured 2026-12-01) |
| a draft saved as a loop is judged as a save, its digest the console's own, its record naming the ask that read it, and no draft read for a person without `operator` on the agent and the admin grant (section 7.4) | perturbations in `src/loop_draft_tests.rs`, each measured 2026-12-01: `a_draft_is_judged_as_a_save`, the bytes read saved lossily and unjudged, and the refusals save; `a_draft_is_saved_as_the_next_version_its_record_naming_the_read`, the save's record written with a form save's action, and it names no ask; `a_draft_is_read_for_an_operator_holding_admin_alone`, the `operator` check dropped, and the admin holding `observer` has the draft read; `the_draft_pane_is_drawn_where_the_switch_is_on`, the button drawn offered whatever its reason, or the admin reason dropped, and the operator without admin is offered it. In `src/surfaces/loop_draft.rs`: a form's name taken twice, and `the_draft_form_names_one_draft_and_the_version_read` fails |
| a loop's text enters no audit record: the save's records hold its digest and byte count (section 6.3) | perturbation in `src/store/loop_text_tests.rs`: write the text into the action, and the audit read finds it |
| a wire file is refused one byte past 262,144 counted after CRLF is stored as LF, empty, holding a NUL or a carriage return left after the fold, or not UTF-8, a `%` not followed by two hex digits is not the form, the fixture saved through the form keeps its digest, and the route's bound admits the largest file in its longest form (section 6.3) | perturbation in `src/loop_tests.rs`, `a_wire_file_is_refused_past_its_bound_empty_with_a_nul_or_not_utf8`: move the parse's bound one byte, and 262,145 bytes pass the parse and meet migration `0042`'s check, a 500 in place of the sentence; decode the form lossily, and a byte sequence that is not UTF-8 saves with U+FFFD; drop the hex check, and `%+5` decodes; drop the carriage return's refusal, and a lone one saves; set the route's bound under 1,572,879 bytes, and `the_largest_file_crosses_the_requests_bound` is refused 413 |
| a loop's save against a stale version refuses, the version 2,147,483,647 among them (section 6.3) | perturbation in `src/store/loop_text_tests.rs`: drop the head check, and a save naming a version past the head lands, leaving a gap; a save naming the version the next save replaced meets the unique version and is stale either way; `a_save_at_the_top_version_is_stale` in `src/loop_tests.rs`: compute the next version in the statement, and the save answers 500 |
| only a person holding `operator` on the agent saves its loop, and no grant answers as an unknown agent (section 6.3) | perturbation in `src/loop_tests.rs`, `only_an_operator_holder_saves_a_loop`: drop the page's `operator` check, and the observer's save reaches the store, whose re-check refuses it with a first record and a failed outcome in place of the one refusal record; the store's re-check is `a_save_after_the_grant_ends_lands_nothing` in `src/store/loop_text_tests.rs` |
| a loop's save runs from its first record in a task the request cannot cut, bounded until its COMMIT is sent (sections 2.13, 6.3) | perturbation in `src/loop_tests.rs`, `a_save_stalled_past_its_bound_is_never_made`: run the save in the request's own future, and the held commit is not bounded (measured 2026-12-01) |
| admin-con waits for each line of a read's answer within its bound, and a read left there is `unknown` (section 7.4) | perturbation in `src/link/service_invoker_tests.rs`, `a_read_the_service_stops_answering_is_unknown_at_its_bound`: read the line unbounded, and the read is not answered in time (measured 2026-12-01) |
| a loop's version is never changed or removed (section 6.3) | perturbation in `src/store/loop_text_tests.rs`: drop migration `0042`'s trigger, and an update of a version's text lands |
| an object's texts enter no audit record: the save's records hold its name, its hash and its byte counts, and no record holds its Python, its test or a leg's keeps entry (section 6.3) | perturbation in `src/store/loop_object_tests.rs`, `an_objects_text_enters_no_audit_record`: write the Python into the action, and the audit read finds it (measured 2026-12-03) |
| an object's save against a stale version of that object refuses (section 6.3) | perturbation in `src/store/loop_object_tests.rs`, `an_object_save_against_a_stale_head_refuses`: drop the head check from the insert, and a save naming a version past the head lands (measured 2026-12-03) |
| an object's version is never changed or removed (section 6.3) | perturbation in `src/store/loop_object_tests.rs`, `an_object_version_is_never_changed_or_removed`: drop migration `0046`'s row trigger, and an update of a version's test lands (measured 2026-12-03) |
| an object's hash covers its card, its Python and its test, and the schema holds every digest to its text (section 6.3) | perturbations in `src/store/loop_object.rs`, `the_objects_hash_covers_every_part`: leave the card's digest out of the hash, and a change to a leg's keeps entry alone no longer changes it; and in `src/store/loop_object_tests.rs`, `an_object_version_is_never_changed_or_removed`: loosen migration `0046`'s `loop_object_hash_is_its_parts`, and a row naming a hash not its parts' lands (each measured 2026-12-03) |
| a draft pair is saved as an object only where the asks its Python makes are the asks its legs name, only where neither file holds a carriage return, and, where a run is named, only where that run wrote the exact pair (section 6.3) | perturbations in `src/loop_object_surface_tests.rs`, `a_pair_whose_asks_are_not_its_legs_saves_nothing`: skip the scan, and a Python asking `fullness` beside a card naming only the turn saves; take the run's prompt without checking the files it wrote, and a run that wrote other bytes saves; fold a draft's CRLF as a wire file's save does, and the CRLF Python saves. `a_draft_pair_is_saved_as_an_object_naming_its_runs_prompt`: read no run where one is named, and the version names no prompt. `an_object_save_or_test_without_operator_asks_nothing`: drop the `operator` check, and an observer's save is not refused. `the_object_pane_and_its_paths_stand_only_where_the_switch_is_on`: draw the pane outside the switch's condition, and the page with the switch off draws it. In `src/store/loop_object.rs`, `the_python_and_its_legs_are_read_against_each_other`: drop the check of a leg's ask the Python never makes, and that card passes; take the dot only right after `board`, and a call with a space before the dot goes unseen; take a `board.ask` literal without checking what follows it, and a conditional first argument passes (each measured 2026-12-03) |
| an object's name is never one the assembled file or its runner already holds (section 6.3) | perturbation in `src/store/loop_object.rs`, `an_objects_name_is_checked`: drop the reserved names, and an object named `board` or `json` passes (measured 2026-12-03) |
| an object's tests are said with each test's Python and time, the last test said as the pass only where it passed (section 6.3) | perturbation in `src/loop_object_surface_tests.rs`, `an_objects_tests_are_said_with_each_ones_python`: take the last test as the pass where the two share their time, and a failure in the pass's millisecond is said as a pass (measured 2026-12-03) |
| an object's pass is recorded only against its own files, and a pass is exit 0 (section 6.3) | perturbations in `src/store/loop_object_tests.rs`, `a_test_is_recorded_only_against_its_versions_files`: drop migration `0047`'s insert trigger, and a row naming a test digest not the version's lands; and in `src/loop_object_surface_tests.rs`, `an_objects_pass_is_recorded_only_against_its_own_files`: record the runner's answer without comparing its digests to the version's, and the test of other bytes reaches the insert, answered 500 by the trigger and not 409 (each measured 2026-12-03) |
| the same objects in the same order assemble the same bytes, the file naming each object version's hash, and an assembled file runs as a wire file that stops calling objects once the pass has ended (section 6.3) | perturbations in `src/store/loop_assembly.rs`, `the_same_objects_in_the_same_order_give_the_same_bytes`: leave the object versions' hashes out of the docstring, and two lists differing only in a keeps entry give the same bytes; `what_the_file_needs_of_each_object_is_checked`: skip the top-level check, and an object holding a constant at its top level assembles; and in `src/wire_test_tests.rs`, `an_assembled_file_runs_as_a_wire_file`, three objects assembled and run by the runner against the pre-push check's stand-in: write `on_turn` without its `board.ended` check, and the object after the turn asks and raises (each measured 2026-12-03) |
| a board ends in exactly one object reaching turn on today's seam, in one function (section 6.3) | perturbation in `src/store/loop_assembly.rs`, `a_board_ends_in_exactly_one_object_reaching_turn`: let `end_rule` take any count above zero, and two objects reaching turn assemble (measured 2026-12-03) |
| an assembled version's record names its file's sha256 and every object version in order, each with a passed test against its own files, landing with the version or not at all (section 6.3) | `src/store/loop_assembly_tests.rs`, `an_assembled_file_is_saved_with_its_record`: the head holds the file, the record's digest is the head's and its objects the list given. Perturbation in `an_object_never_passed_is_not_assembled`: drop the passed test's join from migration `0048`'s trigger, and the file of an object never passed saves (measured 2026-12-03) |
| a loop is assembled on the page from the heads named, in their order, each with a passed test, by a person holding `operator`, and the page names the object versions that made the saved head and the loop that ran (section 6.3) | perturbations in `src/loop_assemble_tests.rs`, `an_operator_assembles_the_heads_named_and_the_page_names_them`: assemble the heads in name order, and the head is not the file of the order given; say nothing of the loop that ran's assembly, and the page names the objects once. `a_head_with_no_pass_is_not_assembled`: drop the route's check of each head's pass, and the save reaches `0048`'s trigger, answered 500, not 422. `assembling_without_operator_is_refused_with_one_record`: drop the route's `operator` check, and the observer is refused only inside the save's transaction, with no refusal record (each measured 2026-12-03) |
| Claude Code's strip stands on the Loop page only where the switch is on, its forms posting to the panel's own routes for a person holding the admin grant and its reason for any other, a page's load asking nothing (sections 2.16 and 6.3) | perturbation in `src/loop_strip_tests.rs`, `the_strip_stands_for_an_admin_where_the_switch_is_on`: draw the strip's forms whatever the admin grant, and a grant holder without it is offered them; `a_send_from_the_strip_is_the_panels_send`: the strip's send reaches the service as `send` with its message, one first record and its outcome (measured 2026-12-03) |
| the first draft is today's compiled loop as wires, byte for byte (section 6.3) | the pin `the_first_draft_is_todays_loop_as_wires` in `src/loop_tests.rs`, the fixture's sha256 checked first, perturbation: one byte of the fixture changed |
| the loop page says a saved loop is not on the appliance, beside the stored digest (section 6.3) | perturbation in `src/loop_tests.rs`: drop the sentence, and the page's test fails |
| which loop ran is the `composer` wherever the tuple is written with a load, a live load event's or a `show` answer's `load`, never a replayed or older event's, and a `show` at rest leaves it, and its date is a live load event's always and a `show`'s only where it changes the member (sections 2.12, 6.3) | perturbation in `src/link/tests.rs`, `which_loop_ran_is_the_composer_where_the_tuple_is_written`, against the real listener and a fake admin-con at the frame level: write the member from a replayed event, and a backfill moves it; write it with no `file` check, and a `composer` holding `file` and no digest reads as compiled; write it on a cleared tuple, and a `show` at rest clears it; `the_loop_that_rans_date_moves_with_a_load_event_or_a_change`: drop the change condition, and a `show` naming the same loop moves the date |
| a reload asks `load` only after `unload` exits 0 (section 6.3) | perturbation in `src/loop_tests.rs`, `a_reload_asks_load_only_after_unload_exits_0`, against the real listener and a fake admin-con at the frame level: ask `load` after any answer, and an `unload` refused is followed by a `load` frame; say a step's refusal by its kind alone, and the refused `load` names no member (measured 2026-12-01) |
| only a person holding `operator` on the agent reloads, whatever verbs another role carries, each refusal one record before any frame (section 6.3) | perturbation in `src/loop_tests.rs`, `only_an_operator_holder_reloads`: drop the handler's `operator` check, and the observer's reload sends an `unload` frame |
| a reload left half done draws the unload that ran at the refusal's status and raises one alert, the door's or its own (sections 2.14, 6.3) | perturbations in `src/loop_tests.rs`: `a_refused_load_draws_the_unload_that_ran`, answer a 500 with nothing drawn, and the page is the plain fault; raise the reload's alert whether or not the door raised one, and a second alert stands; `a_reload_left_half_done_raises_an_alert`, raise nothing from the reload, and no alert stands |

**A watch that cannot fail is not a test.** For each perturbation above, the
act that lands it states what removal makes it fail and confirms it does.

**A row marked owed has no instrument and is not counted as enforced.**
Two stand so marked as of 2026-10-16, and one more as of 2026-11-29, the stalled
write of a pull's transfer, which the act moving the model onto the appliance's models
disk leaves owed. The pull request of the
in-transition
`show` of 2026-10-16 stood up an `in_transition` claiming no state and ended
by the next state, each clause shown to fail with its guard removed. Act 12's pull request of the
connectors' entries of 2026-10-15 stood up an alert only for a box line that
did not come through WeaverWeb, an entry taken once, the backlog's bound,
the door's per-plane sources and `data_lost` for a reset load, each shown to
fail with its guard removed. Act 12's pull request of alerts
and the operator's decisions of 2026-10-14 stood up alerts raised without
waiting, one open alert per agent, kind and subject, the acknowledgement at
its version and by `operator` alone, no alert for an authorization refusal
or on behalf of a person holding no grant, none for the server's own `show`
in flight at a teardown, the unreachable plane's banner for grant holders
alone, a fragment's re-fetch that is not the person's use, a recovery
holding one place for its whole life, an answer refused at the door raising
its act's unknown, a loss ordered before its restoration,
a prompt's choice answered as unknown without a grant, the prompt's
`unload` only on a hash-confirmed save point, and a connector that never
acts on the agent, each shown to fail with its guard removed, retiring the
orderly stop's retry until rest with the stop's `unload`. Act 11's pull request of a
person's turns of 2026-10-14 stood up the principal check for turns (the
verb's held ask on the gate plane), the audit of a person's turns (the
first naming `turn`, the outcome by the gate contract's evidence alone)
and a turn's text in no record or log line, each shown to fail with its
guard removed, narrowing the audit record row to the identity writes, and
closed act 11's PR 6. Act 11's pull request of a
person's verbs of 2026-10-13 stood up the principal check for verbs (the
grant, the session and the ceiling under the hold from the check to the
enqueue, the slot reserved before it, the ask run where a dropped request
cannot cut it, no grant answered as an unknown agent), the audit of a
person's verbs (the first before the frame, each refusal's record) and
the admin role's lack of agent actions, each shown to fail with its guard
removed, narrowing the principal check row and the audit record row to a
person's turns, owed to the pull request of turns. Act 11's pull request of the
server's own asks of 2026-10-13 stood up their audit (each verb frame the
server sends recorded before it enters the channel, its outcome naming
its own first) and the server's `show`-only rule, each shown to fail with
its guard removed, narrowing the audit record row and the principal check
row to a person's asks, owed to the pull request of a person's verbs. Act 11's pull request of reading
an agent of 2026-10-12 stood up read access (the list, the page and the
live view by grant, an agent without one answered as an unknown one) and
the live view's bound (its fifteen-second re-check of the session and the
grant), each shown to fail with its guard removed. Act 11's pull request of registering
agents through the web of 2026-10-09 stood up a register verb through the
server as an admin's under the exclusion and the hand-over of its client
configs, once and kept nowhere, each shown to fail with its guard removed,
and narrowed the principal check's register clause to `revoke`'s, which the
pull request of revoking and retiring agents through the web of 2026-10-09
then stood up in the same row (the row re-read in the transaction, the
connection closed in the act, the shared hold, and the mark on a grant
whose agent is retired). The
batch's order is owed because
section 2.11 describes its table and no migration builds it. One row of
the role shape ruled on 2026-10-02 stays owed to the IAM act, narrowed to
the identity writes: the audit record. Act 11's pull request of
an admin's writes to roles and grants of 2026-10-09 stood up the writer's
check for roles, grants and another person's authentication material (the
admin grant at each write and re-checked in its transaction, the
self-change rules before any record and under the exclusion, the last
admin, the versions, and a passkey's removal by its owner alone), each
shown to fail with its guard removed. Act 11's pull
request of an admin's writes to persons of 2026-10-09 stood up the unique
name at rename and an admin's writes to persons (the admin grant at the
page and re-checked in each write's transaction, the own row, the last
admin under the exclusion, and the disable's revocation of the token)
and the audit's check of every target by its kind,
narrowing the writer's check to roles, grants and another person's
authentication material, each shown to fail with its guard removed; the
token clauses that row also carried stand in the enrollment token's rows.
Act 11's passkeys pull
request of 2026-10-09 stood up the credential ID's uniqueness, the signature
counter at the fresh assertion before adding a passkey, and the fresh
assertion's grant with the last passkey's keeping, each shown to fail with
its guard removed. Act 11's sign-in pull request of
2026-10-09 stood up passkey-only sign-in, the signature counter at sign-in
(narrowing that row to the fresh assertion's, owed to the pull request that
adds passkeys), and the session bearer's randomness, each shown to fail with
its guard removed. Act 11's enrollment pull request of 2026-10-08 stood up the enrollment
token's redemption, the ceremony table's cap, expiry and single use, the
ceremony identity's randomness (narrowing the bearer row to the session
bearer, owed to sign-in), and the WebAuthn library's place in the server
binary alone, each shown to fail with its guard removed and the last
measured with `ldd`. Act 11's session pull request of 2026-10-08 retired the row that a session
carries a claimed name, and stood up the relying party's start refusals and
the session as a person's (its cookie, its ends at every use, its last-used
refresh, the `Origin` check, sign-out and the author member), each shown to
fail with its guard removed. Act 11's TLS pull request of 2026-10-08 stood up
the listener's start refusals, those of the origin and the certificate, and the
listener that serves TLS alone, each shown to fail with its guard removed, and
narrowed the start-refusal row to the relying party's two.
Act 11's persons pull request of 2026-10-07 stood
up the host's identity commands' records, the last admin and the exclusion, the
roles' vocabulary and the fixed admin role, a grant's agent, the identity checks
and the audit's person, and the issuing halves of three owed rows, which it
narrowed to what remains owed: a name's uniqueness at rename, a token's
redemption, and the session bearer's and the ceremony identity's draw. Act 11's audit pull request of 2026-10-07 stood
up the append-only audit, the register verbs' records and the agreement of
principal and method, each shown to fail with its guard removed. The
act that built the relay client on 2026-10-05 re-showed the replay row
against the relay, its three clauses for the door's opening among them,
and the bounds under its measures, each shown to fail with its guard
removed, and names inside the row the residue `toddwbucy/WeaverAgent#88`
narrows, with no instrument. The act that built the sudo invoker on 2026-10-05 stood up the two rows of the
management plane ruled on 2026-10-03, the ceiling as the sudo rules grant
it and no privileged invocation outside that invoker, which replaced the
row that held no privileged invocation anywhere, and the tuple row's
clause of the slot held across connections, each shown to fail with its
guard removed. The act
that built admin-con stood up the trace file's replay from the acknowledged
position, the ceiling on both halves, the conditional admission `show`, the
four clauses of the tuple row that are admin-con's ordering, and the absence
of a privileged invocation then, each shown to fail with its guard removed; one
clause of the ceiling row, a race with no deterministic staging, is marked
owed inside the row, and two guards of the replay row are held by review for
the same reason. The alignment act of 2026-10-03 added four clauses to the
tuple row, a turn's start and close on the load state, and a fourth, the
tuple's own source, each shown to fail with its guard removed. The other ten rows of the link landed with the act
that built the listener and the register, each shown to fail with its guard
removed. The marking is the point: a row
reading like the enforced ones beside it would tell a reader the claim is held,
which is the same failure as a watch that passes either way and is why this
table says which it is.

**One row left this table on 2026-09-08 rather than becoming an assertion.**
It read that an undeclared boundary refuses the load, with a perturbation at
the admit path. **This crate does not hold that admit path.** The claim is
`weaver-admin`'s, whose Spec refuses a declaration whose reachable organ
carries no boundary and whose section 4.3 argues it, open at issue #438.
Section 2.3 of this document already says the shape: a load is refused on
the box it runs on under that box's own rules, and this crate honors the
gate rather than re-deciding it. **An enforcement section that lists a
property its crate does not enforce puts one claim under two owners**, which
is the duplication G5 exists to refuse, so the row goes rather than becoming
a `web-` assertion beside `weaver-admin`'s.

## 10. Open elections

- **A fine-grained token's scopes, opened 2026-11-16** (section 2.15). The console reads
  a token's role from `whoami-v2` and shows a fine-grained token as such, without
  reading which repositories its scopes reach. Open: whether the console reads the
  scopes and says which a pull would need. Settled by the models page's act or by a
  refusal met in use.
- **Removing a pulled model, opened 2026-11-16** (section 2.15). The rulings keep a
  pulled model in the cache and reuse it, and name no removal. Open: whether and how an
  admin removes one, and what a removal does to an agent that reads the model in place.
  Settled by the operator.
- **The store engine and its migrations.** Postgres is the charter's
  election, and the schema's expression is this document's and lands with
  the first code act.
- **The field election's depth**, which is the charter's open cell and not
  this crate's to set.
- **Whether surprisal and entropy draw as one timeline or two.**
- **Whether the preset ladder is a picker or a wizard.**
- **Who reports an artifact's presence on a box**, which the charter's
  section 9 holds open. Section 2.3 stores the entry with its reporter and
  its date whichever answer lands, and no read of it gates anything, so
  this document is not blocked on the choice.
- **Which identity the catalog and the record share, closed 2026-09-06.**
  Two rules stand at two grains and the row carries both: section 2.3 keys
  on the per-file map the lens refuses on and carries the record's weights
  hash beside it, computed at import by the rule `weaver-spu-Spec` section 3
  now states, and the run row fills its member from the summary the analysis
  seam carries as of the same date. Neither rule was dropped, because the
  lens's refusal rests on one and every record on the other, and the
  derivation between them runs one way. Per issue #465.
- **The split GGUF's names, which the record's identity does not cover.**
  `weaver-spu-Spec` section 3's hash of a split covers the shards' bytes in
  split order and not their names, so two split sets of identical bytes
  under different stems are one record identity and two rows of section
  2.3, and the lookup reports both rather than picking. Two answers stand:
  the SPU's split manifest carries the names, which changes the identity
  every later admit of a split records and is that Spec's to rule, or this
  catalog keys a GGUF by the record's identity alone, a GGUF's shard names
  being the operator's and not the artifact's where a safetensors index is
  the artifact's own. A split BF16 of a thirty-five billion parameter model
  stands staged on bulk-store since 2026-07-29 and in no record yet, so the
  first import of it is where the ambiguity lands, and the ruling is owed
  before that import rather than after.
- **What an author names, closed 2026-10-07 by act 11's design** and built
  on 2026-10-08: section 3.2's member holds the session's person's identity
  and not their name, a person being
  renamable and an author not moving with them, and the surfaces render the
  current name; a row written before the act keeps the claimed name it
  carries, which reads as a claim because it resolves to no person. Per
  `docs/project/design-2026-10-07-iam.md` section 6.
- **The licence boundary**, carried forward 2026-09-06 from the Spec this
  one replaced, where it stood at that document's section 15 and where the
  rewrite dropped it. This crate carries `Apache-2.0` with its own `LICENSE`
  file and the workspace carries `UNLICENSED`. **The suite's licence
  boundary is an open operator question, so neither inheritance nor silence
  settles it**, and both facts stand. It is restored rather than answered,
  the edition act of this date having found `Cargo.toml` still pointing at
  the section it used to live in.
- **The signature's representation**, opened 2026-09-08 with the signature
  itself at section 2.2. The shingle's unit and width, whether the shingles
  run over the whole emission or over the body after the model's reasoning
  block, and what similarity is taken over two of them. **This one is
  load-bearing for the schema rather than for a reading**: the signature is
  derived at ingest, so a later answer re-derives every stored row, and it is
  the one open cell here whose cost grows with the store. The choice is not
  academic. The exemplar essays of 2026-09-08 carry a reasoning block holding
  a fifth of their assertions, and the 0.5B validation pair carries none at
  all, so a signature over the whole emission and one over the body answer
  differently about the same two runs.
- **Whether `device` resolves the card from the architecture**, opened
  2026-09-08 by the same act. Section 2.2 holds `device` as one member, and
  the ablation of that date separates the two: two A6000s produce
  byte-identical essays under one seed, and an A6000 against an Ada shares
  three headings of eight. **A sweep over a member the schema cannot resolve
  reports a divergence it cannot attribute**, so section 5.4's reading is
  only as fine as this answer. Whether the member splits or carries an
  architecture beside the card is the ruling.
- **Whether this crate scores a correctness verdict, closed 2026-09-09.** It does not,
  and it holds one: per issue #523's ruling the task scores its own run and the verdict
  rides a trace event the task authors at close, so section 2.2 carries the member and
  section 3.1 lands it, this crate computing nothing. The reproduction verdict was never
  this question and is not a score: it is the projected comparison of two rows, which
  section 2.6 now holds as a recorded query. **A scorer that is not the task's is named
  on its own verdict and never in the run's tuple**, so a second scorer adds a reading
  rather than changing what the run was.
- **The word "cell", closed 2026-09-09.** It carried three senses rather than the two
  the charter's section 9 named, and the count settled it on the operator's ruling of
  that date. A **cell** is a named open question, which is what this section's own
  heading calls its items and what a hundred and fifty uses across thirty documents,
  counting whole-word cell and cells over the markdown of `docs` and `process` outside
  the frozen archive and outside the four files this act sweeps mean. A matrix
  coordinate is an **entry**. A declaration plus a task plus a run is a **trial**, which
  the charter's section 3.3 now says. Four sites moved in this document, the reference
  trials of sections 2.3 and 8 and section 8's trial record, and the one document
  outside this crate that moved is `docs/technical/weaver-agent/reproducibility.md`,
  whose six uses are the matrix coordinate. The matrix-coordinate sense also stands in
  code and in deposits, the driver `confirm_cells.py` by name and a `cells` key the
  configs and every deposit written against them carry. **Those are weighed and
  left**: a filename and a stored key are not prose, and
  renaming them would strand the deposits that already spell it.
- **The fork's cut inside a turn.** The restoring load's lineage names the
  turn the holdings stop at and nothing finer, and the charter's section 3.5
  fork needs a position within one and a token forced there. It is owed at
  a contract when the fork is built, per issue #524 and the ruling of
  2026-09-09 that a branch occurs at load time, and nothing here is blocked
  on it: section 5.4's arm branches at a turn boundary the mechanism
  carries, and section 5 says which feature each row member serves.
- **The identity prefix's length, closed 2026-09-09 by the third act of that
  date.** Section 5 has a whole-run arm's branch position be the resident
  length of the parent's identity prefix, and nothing that crossed
  `weaver-analysis-web-contract` carried it: the summary held the closing
  count and the output count, from which section 3.1 derives the first
  draw's position and no earlier one. The SPU records the figure at open,
  per its section 4.2, and no event carries it, so the emitter derives it
  from the run's first generation and the contract's section 2.2 now
  carries it once per run, section 2.2 above holding it on the row. Per
  issue #527, found by the review of PR #526.
- **How people authenticate to this server, closed 2026-10-07** by the
  operator: by passkey (WebAuthn), and by nothing else, no password, no
  second factor and no external identity provider. Section 2.13 states the
  rules and `docs/project/design-2026-10-07-iam.md` the mechanism, the
  library and the threat model. **Relaxed for the pre-release stage on 2026-11-10** by
  the operator: a sign-in token the host issues is a second method where the
  server's config admits it, the passkey staying the default; section 2.13's
  item on the sign-in token states the ruling in his words, its reasons and
  what release decides.
- **The role vocabulary, closed 2026-10-07** by the operator: per agent,
  `observer` (seeded with `show`) and `operator` (seeded with `show`,
  `validate`, `load`, `unload`, `stop` and `turn`, and with `save-point`,
  `restore` and `force-unload` since 2026-10-08, section 2.13, and at the operator
  contract's version 2 `read-loop` for `observer` and `install-loop` for `operator`,
  section 7.4), authored rows whose verbs
  the server-wide admin writes; server-wide, `admin`, which governs the
  connections, the persons and the grants, and the per-agent roles' verbs,
  and grants no action on any agent by itself. The converser this document
  had proposed is not among them. **One reading is the operator's to
  confirm**: one role of each kind per agent, held by any number of people,
  per section 2.13. Whether a grant here and the service's grant on the box share one
  vocabulary was part of this election, and the answer is that they need
  not: the box's grant carries no `turn`, the gate's own admission governing
  the data plane, and a role here names `turn` as an action this crate's
  gate checks.
- **What section 7 is called, now that one of its three is not a seam**,
  opened 2026-09-16 by the act that deleted this crate's seam record to
  `weaver-admin`. The heading reads "The seams", and 7.2's admin verbs are
  reached through admin-con, which asks the weaver-admin service on the
  agent's box to run fixed command lines, and never as a process the server runs, under a contract
  that binds this crate to nothing. Renaming the heading, moving 7.2 out from
  under it, and widening the word are three answers and this document
  elects none of them. Nothing in the section's content is wrong and no
  read is blocked on the choice, so it is named here rather than settled.
  **The act that deleted 7.1's seam record the same day left this count
  where it stood.** A world-facing boundary is a seam that carries no seam
  edge, per `weaver-gate-world-contract` section 0 and `weaver-admin-PRD`
  section 6, so the gate reach is still one of the two the heading names
  correctly and only its record went. **The act that moved 7.3's record to
  the emitter's charter leaves it the same way**, a reach the initiating side
  declares being no less a seam for being declared elsewhere, and what it
  does change is that this crate's charter now records none of the three.
- **The install's locations and its applier, opened 2026-11-11** by the act
  of that date (section 8.1). Two questions are the operator's, each
  changing a hard boundary he wrote: whether this repository's own
  locations (the binaries, the units, its config root, the operations log)
  may be written as overridable defaults, the box facts that are
  WeaverAgent's staying out either way; and whether a script the operator
  runs as root to apply the staged directory, which the product never runs
  and nothing from the network reaches, stands outside the
  one-privileged-invocation rule. The act is built to lose nothing either
  way: a default fills a parameter that already exists, and an applier
  applies the manifest the tool already writes.
- **The connectors' restart policy, opened 2026-11-11.** Section 8.1 writes
  `Restart=on-failure` for each unit as a new behaviour for the operator's
  ruling. The interaction he rules on is admin-con's: at admin-con's fault,
  a `load`'s admin runs on in the agent's scope, any other verb's admin
  sits in admin-con's unit and ends with it as the service manager ends
  what the unit holds (the moment measured nowhere yet), and the restarted
  admin-con knows of neither, admin's own locks refusing a second verb
  while one runs. What a restarted admin-con owes a verb that was in flight
  is the open question.
- **Squashing the migrations, held 2026-11-11.** Epic #18's install item
  carried it under the operator's ruling of 2026-10-08 that no deployment
  held data before it. A deployment now holds data, and a squash makes the
  server refuse a store that applied the migrations one by one, since every
  applied migration is checksummed, so it waits on the operator's ruling.
- **The declaration's lineage, opened 2026-11-11** (sections 2.4 and 6.1).
  This document's election, following the operator's ruling 9 of that date:
  every save appends an immutable row whose parent is the row it was opened
  from, the lineage kept linear by the handler and the schema admitting a
  second child for the ablation's arms. Whether a saved declaration may
  instead be edited in place is the operator's ruling.
- **Who may declare, opened 2026-11-11** (section 6.1). This document's
  election is the server-wide admin grant, since no agent row exists before
  register for a per-agent role to attach to. A role of its own for
  declaring would be an act in section 2.13's role shape; the choice is the
  operator's.
- **The gate's field, opened 2026-11-11** (section 6.1). The screen
  declares the gate's tool election alone, its admission being its
  gate-con's, filled at Provision. The operator's words for the first step
  were "which gate", and he has spoken of an agent with several callers
  through one gate, so the field may grow.
- **A card's identity, opened 2026-11-11** (section 6.1). A specific card is
  held as the text the operator typed, and nothing the console reads
  reports a card, so what checks the identifier against the card it names
  is open. A class's family is the capability table's word, so a report
  that names a card's family otherwise would need the table to map it.
- **A host's reserved card, opened 2026-11-11** (section 6.1). The operator's
  clarification is that a host may reserve a card for itself, which then satisfies no
  requirement and belongs to no class. It is kept, by the operator's choice of
  2026-11-14, for the single-host install of the Spark class of machine. Where the
  reservation is declared and how start reads it are open, and the declaration screen
  declares nothing of it. The Spark-class machine is later, on the operator's ruling of
  2026-11-15, so this cell waits on it.
- **The session parameters' starting values, opened 2026-11-12** (section
  6.1). This document's election: the maximum tokens per turn and the context
  capacity start empty in a new declaration's form, and the operator enters
  each. The SPU's own comment on the context capacity, at WeaverAgent
  `5ec7ecf8`, reads "The declaration now governs, sized by the operator
  against the KV cache's device footprint, 32768 being the ruled starting
  point on this deployment." The screen does not adopt that value, since
  the capacity's fit is judged at admit against devices the screen does
  not know. Whether either parameter shows a starting value is the
  operator's ruling. The seed starts empty too, and a screen that offered
  to draw one would be a question for the operator, not built.
- **A statement sent before its deadline and answered after it, opened
  2026-11-11.** The admission's landing is one statement, and section 7.2
  polls no landing once its deadline has come, so none waiting on the pool
  then sends its statement. One sent just before the deadline and answered
  just after it still commits while the connection closes
  `admission_incomplete`, so the row carries a `show` whose admission the
  server refused until the reconnection's `show` lands over it. The window
  is that statement's flight, from going out to its answer. Measured
  2026-11-11 from the call to the answer, an idle pool's hand-over
  included, so an upper bound on the flight: a median of 0.95 ms and a
  longest of 5.2 ms over 6000 landings. Closing it means the store refusing
  a landing past the deadline on the store's own clock, which changes what
  the store promises, so it waits on the operator's ruling. The same window
  stands, unclosed, at every write section 7.2 bounds by a deadline since
  2026-11-12, section 2.13's first records, outcomes and refusals and section
  2.14's raises, restorations, claims and back-offs, each one statement's
  flight, and the ruling that closes it here closes it there. Section 2.13's
  step four takes the window's other side: once its COMMIT is sent it reads
  its deadline no more and waits for the answer, so it never answers a write
  that landed as not made, and a COMMIT never answered, on a connection that
  never fails, holds its request.
- **The one-time secret's length, lifetime and holding, closed 2026-11-17 by section
  8.2**, opened 2026-11-15 (section 8.2). Both ends derive it from the pairing
  connection's TLS exporter: fifty bits, shown as ten characters of Crockford's base32
  in two groups of five, single-use, living with its connection's ten minutes and never
  held by the console. Three misses on the chosen connection close it on New agent, and
  five misses on a setup begun the old way close its code field for ten minutes.
- **The link port's default, opened 2026-11-15** (section 8.2). As built, `link_listen`
  defaults to `127.0.0.1:8081`, a loopback address that no appliance on another machine
  can dial, so an operator who enrolls appliances sets it, and the address a connector
  dials is `link_address`, else `link_listen`. The operator suggested a default in the
  range 6000 to 7000, which the operator can change. Settled by the operator's ruling of
  the number. The data door (section 8), optional and with no default in the code,
  takes port 8082 by convention, on the Planner's word of 2026-11-25, and moves with this
  election's number.
- **The certificate the shown fingerprint names, closed 2026-11-17 by section 8.2**,
  opened 2026-11-15 (section 8.2). The authority's, presented in the pairing
  configuration's chain, read from the handshake by the box and pinned at `adopt`. The
  operator's comparison of the two fingerprints is a step the Pair page never skips.
- **How the link port tells an enrollment from a plane connection, closed 2026-11-17 by
  section 8.2**, opened 2026-11-15 (section 8.2). By ALPN, before the handshake: a
  ClientHello offering `weaver-pair/1` meets the pairing configuration, which asks no
  client certificate, and every other meets the mutual-TLS configuration as built.
  Section 8 says so.
- **What the exchange answers, closed 2026-11-17 by section 8.2**, opened 2026-11-15
  (section 8.2). The agent's name, the row's identity, the box, `server_name`, the
  authority's certificate and admin-con's certificate, since the pairing enrolls
  admin-con alone (2026-11-25). The operator enters the address and the port at the box,
  and the image's install adds the box facts.
- **The public half's form, closed 2026-11-17 by section 8.2**, opened 2026-11-15
  (section 8.2). A certificate request, PKCS #10 in PEM, whose own signature proves that
  the box holds the key, ECDSA P-256 with SHA-256 alone.
- **The pending enrollment, closed 2026-11-17 by section 8.2**, opened 2026-11-15
  (section 8.2). The setup row of section 6.2 in its pairing step, an admin's, with the
  waiting box held in the server's memory alone until a code matches. Entering a code is
  an admin write in section 2.13's order, and the pending enrollment ends with its
  exchange.
- **The connectors' pairing and their accounts, closed on this repository's side
  2026-11-17 by section 8.2**, opened 2026-11-15 (sections 8.1 and 8.2). Each
  connector's `request` runs as root and reads nothing the network sent, `adopt` and
  `pair` run under unprivileged accounts, and a fixed root program of the appliance
  installs `adopt`'s output (the brief of 2026-11-27, child 6), so no command of this
  repository runs as root on what the network sent and no privileged invocation stands
  in it (section 7.2). The accounts' names and the services' enabling
  are the image's, with WeaverAgent's documents naming the accounts, an ask upstream
  (`weaver-web-PRD` section 8).
- **The exchange's audit principal and the row's author, closed 2026-11-17 by section
  8.2**, opened 2026-11-15 (section 8.2). The admin who entered the code, by session,
  the action `pair` and the target the agent row, and the row's author that admin's
  `pe-` identity.
- **Rotation of an enrolled appliance, opened 2026-11-15** (section 8.2). As built,
  rotation mints a pair on the server and writes two configs, which an enrolled
  appliance's keys cannot take, and the reconnect policy's guidance on `not_live` names
  a registration or a rotation. Open: whether rotation is section 8.2's replace-box
  write run on the same box or a path of its own, and what an enrolled appliance's
  connectors tell the operator on `not_live`. Settled by the act of an enrolled box's
  rotation, with the operator.
- **Rotation of the authority with enrolled appliances, opened 2026-11-15** (section
  8.2). Section 8 makes it a re-registration of every agent. For an enrolled appliance,
  whose certificates nothing but an enrollment issues, that is a new pairing on every
  machine. Open: whether an act gives it another path. Settled by the act of the
  authority's rotation with enrolled boxes, with the operator.
- **An enrollment over a live row, closed 2026-11-17 by section 8.2**, opened 2026-11-15
  (section 8.2). Refused `box_and_name_live`, with the register's retire offered, by a
  register write of the exchange's own, so registration's re-registration stays
  registration's alone. A new image for an agent that stands takes the replace-box
  write, which keeps the row's identity and its box history (section 2.12).
- **Registration beside the pairing for a host, opened 2026-11-15** (section 8.2) as
  whether a single-host install may enroll. The operator's rulings of 2026-11-16 (setup
  pages) put a host in the setup flow beside a virtual machine, and their addendum has
  the pairing, the connectors', serve a host too, a host's own setup script being later,
  which supersedes the rulings of 2026-11-14 that kept the single-host install for the
  Spark class alone. Open: whether registration and its handover (section 8.1) stay
  beside the pairing for a host. Settled by the operator, then by the act that writes
  the ruling.
- **Access tokens at rest, closed 2026-11-16 by section 2.15**, opened 2026-11-15
  (section 8.3). The Hugging Face token is sealed, the stated exception to the digest
  rule, and enters no page, log line, audit record or error.
- **Whether a pulled model is an artifact of section 2.3, opened 2026-11-15** (section
  8.3) as a pulled model's record. Section 2.15 holds the record's shape, the hash after
  download and the rename only on a match, on the operator's rulings of 2026-11-16
  (setup pages). Open: whether a pulled model is an artifact of section 2.3, which the
  charter's section 9 holds as whether a fetch is an import. Settled by the operator.
- **The model store's transfer, closed 2026-11-18 by section 8.3**, opened 2026-11-15
  (section 8.3): which component in the appliance takes the model from the console's
  cache, over which connection and frame, and how an interrupted transfer continues. On
  the operator's rulings of 2026-11-18 (the model to the appliance) admin-con takes it,
  as `admin-con setup pull`, over the setup connection as built, one file per
  connection, resumed by offset. On the operator's ruling of 2026-11-29 Confirm runs it
  as the transfer, admin-con's service writing the files over ticketed side
  connections, and `setup pull` stays as the manual way to place the model ahead of a
  transfer, which finds what it placed. The charter's
  sentence giving the network outside the agent's edge to the two connectors stands.
- **A confirmed setup's cache repair, opened 2026-11-18** (section 8.3). A pull of a
  blob whose cache file fails the console's checks is refused `cache_fault`. A confirmed
  setup takes no pick, so its own pages offer no repair, and only a pick of the same
  files on an open setup repairs the cache. Open: a pull again of a confirmed setup's
  files, from its pages or from the Hugging Face page. Settled by the operator.
- **The console as the model store, opened 2026-11-15** (section 8.3): the model count
  or fleet size at which its cache stops being tolerable. No measurement exists, because
  the fleet is one. Settled by a measurement on a fleet larger than one.
- **The storage report, opened 2026-11-15** (section 8.3): the form of the size report,
  which carrier it takes at the box's seam, and where the console says that storage is
  not sufficient. The refusal of a required mount that is not a separate filesystem, on
  the operator's ruling of 2026-11-15, is admin's, since load is admin's verb, and
  renders as it came. The carrier at the box's seam is
  `weaver-admin-operator-contract`'s, an ask upstream (`weaver-web-PRD` section 8).
  Settled by that contract's amendment in `toddwbucy/WeaverAgent`, and then by this
  document. The sizes that count as sufficient are assigned to no document by any
  ruling, and the operator assigns them.
- **Where images are published, opened 2026-11-15** (section 8.3), for the console to
  find, with their published hashes. Later, and named as later. Settled by the
  operator's ruling of the place, which the act that builds the image download needs.
- **An upgrade on the console's pages, opened 2026-11-15** (section 8.3). On the
  operator's ruling of 2026-11-15, state is transferable, an upgrade moves state and
  model to a new harness version, reproducibility is claimed within one version on one
  hardware set and not across versions, and an upgrade that brings a new image is a new
  enrollment. An upgrade of an appliance is a change of the deployment tuple and is
  recorded as one (`weaver-web-PRD` section 10.5), and the run card records the tuple as
  shipped. The record of an upgrade is WeaverAgent's, an ask upstream, held. Open: how
  the console shows it. Settled by the act that reads WeaverAgent's member once it is
  written. State and save points on an appliance were later, on the operator's ruling of
  2026-11-15. The operator's rulings of 2026-11-16 (setup pages) supersede it: state is
  in scope on an appliance, and an agent that declares a store keeps the save point the
  unload writes, on the state disk, which every agent mounts. Whether the record of an
  upgrade is taken up with it is not ruled.
- **A stopped service against a machine that is down, opened 2026-11-15** (section 8.3).
  Open: what the appliance exposes so that the operator can tell the two apart, an ask
  upstream (`weaver-web-PRD` section 8), and how the console shows it. Settled when the
  first stop is run from the console.
- **The trace's destination field, opened 2026-11-15** (sections 6.1, 7.2 and 8.3), the
  next act's work. On the operator's ruling of 2026-11-15 the destination is a field of
  the declaration screen, set when the agent is created: a file, `/dev/null` or anywhere
  else the operator sends it (`weaver-web-PRD` section 10.6). As built on 2026-11-15 the
  declaration renders the trace sink as a comment filled at Provision
  (`src/declaration/render.rs`). Open: the field's form, which record keeps it, and how
  the agent's pages, the live view and the alerts of section 2.14 say that the console
  holds no trace where the destination is not a file on the agent's machine. Settled by
  the next act, which builds the field. The field writes the grammar's `trace-sink`
  (`weaver-types-Spec` section 2). `/dev/null` and a destination outside the agent's
  territory wait on WeaverAgent's amendment, since as merged admin refuses a sink whose
  directory is not the agent's territory (`weaver-admin-Spec` section 9), an ask
  upstream (`weaver-web-PRD` section 8).
- **The trace's destination against the file-sink ruling, closed 2026-11-15** by the
  operator: a file is one destination an operator may choose and `/dev/null` is another,
  and what stands behind the destination is the operator's. Sections 6.1 and 7.2 say so,
  each citing the ruling.
- **The run card, opened 2026-11-15** (`weaver-web-PRD` sections 10.3, 10.5 and 10.6).
  The term is the operator's, for a JSON file, defined in the operator's run card paper
  (v1.4), which is in no repository as of 2026-11-15. The operator's rulings of
  2026-11-15 name it as the record of the ports a declaration opens, of the tuple as
  shipped, and of the trace's destination. As built on 2026-11-15, the console holds
  four things about a run. The first is the run's row of section 2.2, landed by ingest,
  with the conditions its record names. The second is the register row of section 2.12,
  with the declared tuple as the agent's side last reported it, the load state, the
  source of each, the ceiling, the run's constituents as the last `show` named them, the
  trace door's state, and a transition standing beside the last state. The third is the
  versioned declarations of sections 2.4 and 6.1, and the fourth is the audit's record
  of each verb and its outcome (section 2.13). The nearest standing use of "card" is the
  charter's section 3.0, where an agent is binaries by hash plus wires by hash and "the
  setup pages and the board are a rendering of that card". Which of them, if any,
  carries the run card is not elected here. Closes when the operator's definition is
  placed in a repository.
- **The setup pages, opened 2026-11-16** (section 6.1). The operator's rulings of
  2026-11-16 (setup pages) and their addendum rule the start page, the setup pages in
  their order and the build page, the operator's rulings of 2026-11-23 move the pairing
  to a page of its own and start the declaration at directories, his ruling of
  2026-11-25 makes that page New agent, the first page of stage 1, and section 6.2
  builds them to the confirm page, the
  placement page taking the turn context and the box's max-tokens-per-turn bounding the
  context length. Open, since no ruling places them: the page that holds the system
  prompt, the trace's destination (a field of the declaration page on the ruling of
  2026-11-15), the two decoder elections, the store and the state election, and the
  gate's tool. Also open: whether the class form of a GPU requirement stands beside the
  placement page's placement on a device. Settled by the operator, then by the act that
  builds each page.
- **What crosses the link for the setup, opened 2026-11-16** (section 8.2), narrowed
  2026-11-17 by sections 8.2 and 8.3 and 2026-11-18 by section 8.3. The code crosses in
  no frame, the pairing's first frame and its answer are section 8.2's, the survey's
  report, the SSH public keys and the model's size cross as the setup connection's
  `describe` and `report`, and the picks' files cross as its `pull`, with its frame and
  bounds (section 8.3). Open: the appliance's and WeaverAgent's side of the pull, the
  three asks section 8.3 names (`toddwbucy/WeaverTools#39`, `toddwbucy/WeaverAgent#615`
  and `toddwbucy/WeaverAgent#616`). Settled by those asks.
- **Where the console holds the operator's SSH public key, closed 2026-11-16 by section
  6.2**, opened the same day (section 8.2): a console setting, one or more keys, an
  admin's write, which the setup script fetches after pairing with `admin-con setup
  describe` (section 8.3).
- **The state drive's size, closed 2026-11-17 by section 6.2**, opened 2026-11-16
  (section 8.3). The operator's rulings of 2026-11-16 (setup pages) state every size in
  the flow in one unit, GiB, require the state mount at a minimum of 10 GiB, and have
  the appliance's setup script warn "about 10 GiB recommended" where no drive is
  attached. A state drive whose filesystem is under 9 GiB holds Confirm, on the
  operator's rulings of 2026-11-17 (the survey's reading), and the figure is the
  operator's ruling of the same day (the state drive's figure), since a filesystem
  reports less than its disk.
- **Abandoning an open setup, opened 2026-11-16** (section 6.2). One open setup holds
  a name, and no route drops one, so a setup begun by mistake holds its name until it is
  confirmed. Open: whether an admin abandons an open setup, and what an abandoned one
  keeps. Settled by the operator.
- **The room plan's answer, opened 2026-11-16** (section 6.2). The placement page draws
  the fit as planned, from the box's room plan, which runs on the box without a load and
  crosses over TLS as the survey's report does. Open: the room plan's terms (the weights
  per device in shard order, the KV term, the headroom) and its frame, an ask on
  WeaverAgent (`weaver-web-PRD` section 8). Settled by WeaverAgent's answer, then by the
  act that lights the placement page.
- **The box's members of the tuple, closed 2026-11-17 by sections 6.2 and 8.3**,
  opened 2026-11-16 (section 6.2). The report's form is `weaver-survey/2` since
  2026-11-25 (section 8.3), and the members are typed as section 6.2's table lists them,
  from the report, on the operator's rulings of 2026-11-17 (the survey's reading).
- **Two sources for a model, opened 2026-11-16** (sections 2.4, 6.1 and 6.2). The
  declaration screen's artifact text and GPU requirement stand beside the setup's
  repository, commit, digests and placement, and no load reads either as built.
  Open: which wins when Provision renders a loadable declaration. Settled by the
  operator.
- **How the agent's name reaches the box, closed 2026-11-17 by section 8.2**, opened
  2026-11-16 (section 6.2). At the pairing: the exchange's answer carries it, and `pair`
  prints it in its `paired` line.
- **An adapter's declared base identity, opened 2026-11-16** (section 6.2). The base's
  identity the console computes pins a box's files to the console's pull and does not
  show that the adapter was converted against that base. An adapter's repository that
  declared the identity it was converted against could be compared with it at the pick,
  and no repository met so far declares one. Open: whether and where an
  adapter declares it. Settled by the operator.
- **The laying's three members, closed 2026-11-17 by `toddwbucy/WeaverAgent#582`**,
  opened 2026-11-16 (section 6.2). The box's agent-creation tool at WeaverAgent's
  `6b91747e` took the artifact, the adapter's four members and the store, the four all
  or none at `be56d8c2`, none being a base-only load, wrote the devices and the context
  length fixed and wrote no turn context. At `e6c1097e`, the merge of
  `toddwbucy/WeaverAgent#582`, it takes the devices, the context capacity and the turn
  context too, closing `toddwbucy/WeaverAgent#580`. The appliance's laying of the agent
  after Confirm is the cell on what follows the laying.
- **The trace kept outside the agent's reach, opened 2026-11-17 and closed the same day
  by the operator** (sections 6.1 and 8.3). The operator's words of 2026-11-17 that
  opened it: "remember that the trace doesnt get written to state or anywhere the agent
  has access to it. the trace goes to weaverweb and it stores it outside of the agent's
  reach". Their words of the same day that close it: "weaverweb always gets the trace
  for now, it should store it locally somewhere at the operators descression or be sent
  to dev/null. eventually this is what weaveranalysis will use for the bulk of its
  work." The trace field's act rewrites the passages they bear on to them:
  `weaver-web-PRD` sections 3.0 and 10.6 and its cell of 2026-11-15 in section 9 on the
  trace's destination against the record, section 6.1's destination field, section 8.3's
  paragraph on the trace's destination, and the cell on the trace's destination field
  above.
- **What follows the laying, opened 2026-11-17** (section 8.3): whether the agent starts
  at once, at boot or at the console's Start. The operator's answers of 2026-11-16 on
  `toddwbucy/WeaverAgent#579` bear on it. Four passages state the console's Start and
  Stop and that nothing autostarts the agent, and they stand unchanged: `weaver-web-PRD`
  section 2 on the console's stop, `weaver-web-PRD` section 10.5, and section 8.3's
  paragraphs on load and unload and on the console's stop and start. Settled by
  WeaverAgent's act on the operator contract, then by this repository's act on
  admin-con's verb map.
- **admin-con's unit now that it runs nothing, opened 2026-11-27** (section 8.1): whether
  admin-con's unit keeps the path parameter and keeps setting none of the
  no-new-privileges directives, the capability and system call filters, the private
  views and the limits, each of which was left so while admin-con invoked sudo. The
  unit is unchanged since the weaver-admin service replaced the invoker
  (`act/the-connectors-side-of-the-socket`). Whether admin-con's context must still
  leave admin and the agent what they need is set by `weaver-admin-operator-contract`
  section 2, which is WeaverAgent's and may change with the service in the invoker's
  place, so this waits on that section first. Hardening the unit is security posture,
  which the hard boundaries keep out of this repository either way.
- **Laying, testing and removing a loop on the appliance, opened 2026-11-26** (section
  6.3). The agent's side plans three fixed lines for one agent, which it names: one
  lays a loop from the wire file's bytes on its standard input and answers the digest
  it laid, the standing loop as it was on a refusal; one checks the standing loop is
  functional, the operator's test; one removes it, after which, with no loop laid, a
  serving load is refused `ConfigInvalid` naming `loop` (section 7.4). This repository asks that each answer one JSON object, in `weaver-admin`'s shape, and
  that a refusal name a word from a closed list with the line the grammar names. **The
  file reaching a line with root's authority on its standard input**, from this
  server's page with nobody at the appliance's screen, is ruled, the one exception to
  his rulings of 2026-10-03 and 2026-11-16, on the operator's ruling of 2026-11-26:
  "Yes. Ruled again when sign-in returns. Each install puts the digest of gatecon's
  destinations file in the trace." Two riders stay open: it is ruled again when sign-in
  returns; and each install writes the digest of gatecon's destinations file to the
  trace, which is the agent's side's line's work, this server showing the digest once
  the trace carries it. gate-con's enrollment at the loop's install (section 8.2) stands
  with them. **Laying and reading back are settled** by the operator contract's version
  2, `install-loop` and `read-loop` (WeaverAgent `c247b5bc`), and this repository's loop
  carry (section 7.4). Open: the test line and the removal line, and the two riders.
  Settled by WeaverAgent's act on its contract, then an act here.
- **A trace's copy for Weaver Analysis, opened 2026-11-26.** On the operator's words of
  2026-11-26: "Weaver Analysis never opens that file. It works on its own copy, received
  through Weaver Web. What it produces is a new trace that carries the original's
  provenance ID." This server is the one that hands the copy. Open: all of it. Settled
  by an act of its own, not yet planned.
- **A break's reason, opened 2026-11-26** (section 6.3). A loop that breaks ends the
  agent's service. The agent's side plans the runner's last line as one JSON object,
  kept in the worker's log, which is not `admin.log` and no feed of this repository
  reads. Open: where a feed of Weaver Web's reads it. Settled by WeaverAgent's act.
- **Evaluate, opened 2026-11-26** (section 6.3): the evaluation of the agent's
  behaviour in context, on the operator's words of 2026-11-25, following January by
  one to two weeks. Settled by the operator.
