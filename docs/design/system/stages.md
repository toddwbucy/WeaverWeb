# The eight stages, pane by pane

Each row is one pane the grammar expects, with its stage mark, its backing today and where its facts come from. A pane with `unbuilt` backing is a drawing; a pane with `partly` names what is missing in its footer.

On the declaration's pages every pane also carries its status, healthy states included, on the
operator's rulings of 2026-11-16 (setup pages). Since the operator's design of 2026-11-29, a page
shows its stage mark once, at the rail's head or above its title, and the backing column below shows
on a page only where the masthead's "Show build status" switch is on.

## 1 Declare, partly

Declare is the Workbench's steps from Pair to Build, with the Adapter page and a setup's Pair page
beside them, on the operator's rulings of 2026-11-16 (setup pages) and their addendum, of 2026-11-23
and of 2026-12-31, when the older way to build an agent left the site (Spec 6.2 and 6.6). Each part
is live or held. The agent is named where its box is paired, on the Pair step, the first of this
stage. The declaration starts at the model, and runs Model, Adapter, Place and Build. The
declaration screen of the rulings of 2026-11-11, in the second table, retired on 2026-11-28; the
rows it saved stay.

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Hugging Face account | the operator's account, connected once as a console setting before the start page, with a read-only or a read-write token, held sealed; the console never writes except on an explicit push in Train | the console's store (Spec 2.15) | built |
| Model and Adapter | on the Model step, the decoders this server holds or a Hugging Face repository and a pick from its files, a split model one choice with all its parts, the precision read from the file, a gated model the account lacks shown with the link to accept it and a button to check again; on the Adapter page, at most one adapter or none, the pulls' progress and record, the base's identity, and the models directory's need judged against the models directory the box reports, a warning only, the margin judged nowhere | Hugging Face through the console, the pull record (Spec 2.15) and the box's latest report | built |
| Beyond the first agent | what the first agent does not need (extra models, adapter roles beyond the one decoder adapter, a classifier-only agent, placement on the CPU) drawn and marked unbuilt, never live | nothing | unbuilt |
| Place | the cards the box reports, the context length from the box's max-tokens-per-turn to the model's maximum read from the file's header, and the turn context; a kept card a later report lacks named; held until the room plan: the fit, called planned, from the room plan without a load, since only a load measures | the form, the header and the box's survey report; then the room plan | partly |
| Build | four parts, one press: the model ready on this server, copied to the appliance with the tuple written, the agent made, and the model's check; Confirm stands only once every member is read; the tuple's members stay in the database and no screen draws them | the steps before it and the box's report | built |
| Agent | the rail's last step: the agent's data cycle where the person may open it, else the Workbench | the register row and the person's grants | built |

The first page of stage 1 is where the agent is named and its box paired, the Workbench's Pair step
since 2026-12-31 (the operator's ruling of 2026-11-25: "New agent is the first page of stage 1"; and
of 2026-11-23: "Pairing is its own page", and "the agent is named at pairing"). On an appliance the
box's side is the appliance's setup script, which this server never runs (the operator's rulings of
2026-11-16, setup pages, and their addendum, of 2026-11-23, `weaver-web-PRD` section 10, and of
2026-11-25): the operator runs it by one command at the appliance's console, since the brief of
2026-11-28, with no auto-run at the first login; it walks the operator through finishing setup, the disks and the cards included, and it
ends in pairing. The pairing belongs with the connectors and serves a host too, and laying the disks
is the operator's, with the script. A host install points at a state directory and a models
directory and attaches and formats nothing. One agent per virtual machine is the recommendation. Its
pages stand below.

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Pair step | the steps at the appliance with this server's management address and port and a warning where no appliance can reach it; the appliances waiting, each by the name typed in its setup script; the fingerprint and its tick; the agent's name, its rule in one line, the one place an agent is named; the code. A miss makes no setup. Setups not yet built or not paired are listed beside it | this server's config, the waiting connections and the form | built |
| Pair page | once paired, the box's survey report at the pairing stage, read only, or the cause it was refused, the directories as mounted with their judgments, and the way on to the Workbench; for a setup begun by a name alone before 2026-11-25 and not yet paired, its pairing as built | the register and the box over its enrollment connection | built |

The declaration screen of the rulings of 2026-11-11, as built:

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Agent | the name, which names the lineage and never changes within it | the saved declaration | built |
| SPU box | one per box: its models, each with its function from the roster the framework charters (decoder, exactly one; classifier, optional), artifact, format (GGUF offered, the rest named as later) and a decoder's adapter; the box's GPU requirement, a card, a class (a family or a list of models) or a pair, which start satisfies or refuses, never substituting | the saved declaration; the compute-capability table for the warning | built |
| Sampler | the eight tunable values a serving load requires, each required: the six sampler defaults every generation carries and the session's two parameters; what else is fixed at load read-only once an agent reports it, and until then what that waits on | the saved declaration | partly: nothing else fixed at load is shown, since no agent reports it yet |
| Store and gate | the store (`none` or `sqlite`) and the gate's tool election | the saved declaration | built |
| Prompt | the system prompt, its own field, written into declared state by the declaration act | the saved declaration | built |
| agent.toml | the file the declaration becomes, derived at the pinned corpus commit and never edited; what the screen does not declare as comments naming what fills it, what the grammar has no place for as a trailing block | derived from the saved declaration | built |
| Version | the row's version, last save and author, and whether it is its lineage's head | the store (Spec 2.4) | built |
| Refusals and warning | what the form refuses on its own (a missing required field, a requirement that names nothing, a field out of its shape), each naming the field; the warning where a class spans more than one compute capability; per field, what it waits on | the form | built |
| Declaration, on the agent page, only where one is saved under its name | the declaration saved under the agent's name, the head of that lineage: its version, last save and author; its parts, each the agent reports set beside the agent's report (equal, differs, or not in this report) and each it never reports marked so; the prompt by its length, its digest to an admin alone; the other live register rows of the name | the saved declaration; the register row's tuple and its source | partly: which saved version the agent's file was derived from is not known until Provision writes the file and records its digest |

## 2 Provision, partly

Provision holds registration and the steps on the box. The pairing, where the agent is named, is the
Workbench's Pair step, the first of stage 1 (section 1).

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Staging | staging the binaries is the operator's work on the box, which this server never reaches, and the pane shows what is done and what remains | nothing yet | unbuilt |
| Kernel account | the agent's user and the connectors' service users; creating them is the operator's work on the box, and the pane shows what is done and what remains | nothing yet | unbuilt |
| Register | box and name, the row minted with two credentials | `POST /admin/agents/register` | built |
| Handover | the two client configs, offered once, five minutes, this session only | `agents::Handover` | built |
| Declaration | the operator installs the file derived from the declaration Declare saved, since no console verb installs one yet; validate reads the installed declaration, never a draft (Spec 7.2, WeaverAgent #59) | nothing yet | unbuilt |
| Validate | closes Provision and gates Run: asks admin whether every element the installed declaration names that admin holds custody of is on the box; a refusal names the field; a clean answer is acceptance for filing: nothing admin holds custody of stands in the way of a load, and what only the organ can judge is answered at admission; it is not a promise the load succeeds | admin through admin-con | unbuilt as a step; the verb itself is built on the agent page |

## 3 Run, built

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Load state | the agent's last word on its state, with its source (`show` or `event`) and date, and a transition standing beside it | the register row | built |
| Verbs | one form per verb the person's roles carry and the ceiling grants; the rest disabled with why | `POST /agents/{ag}/verb` | built |
| Turn, on Talk and the data cycle | the turn form; a note when more than one person holds `turn` | `POST /agents/{ag}/turn` through gate-con | built |
| Answer | admin's JSON verbatim with its exit status, or the typed reason it was not run | the verb's outcome | built |

## 4 Observe, built

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Availability | a plane the server cannot reach, as a banner on every signed-in page | `Store::unavailable_for`, every 15 s | built |
| Connectors | gate-con and admin-con, each with its status and last heard | the listener's memory, every 15 s | built |
| Alerts | every alert on the agent: kind, subject, from, why, when, occurrences; acknowledge by an `operator` holder | `store::alerts` | built |
| Live trace | the listener's window as an SSE stream: trace events and marks, each carrying `replayed`, the listener's verdict against the opening's boundary | `GET /agents/{ag}/trace` | built |
| Decision | a `<dialog open>` where `unload` refused `save_point_not_taken` with the run at rest | the alert's prompt | built |

## 5 Preserve, partly

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Save points | `save-point` as a verb; the manifest line read back | admin through admin-con; offered where the role carries it and the ceiling grants it | partly: the verb is offered, no list of save points is served |
| Restore | `restore` as a verb | admin through admin-con; offered where the role carries it and the ceiling grants it | partly: the verb is offered; it carries no argument (the invoker's fixed line `sudo -n <weaver_admin> <verb> <agent>`, Spec 7.2), so the page cannot name a save point |

## 6 Diagnose, unbuilt

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Diagnostic binding | reload under a diagnostic binding with the gate shut (WeaverAgent's `diagnostic-replay-loop` section 1: under a diagnostic binding there is no gate; `weaver-diagnostic-PRD` section 3) | admin | unbuilt |
| Analysis | the per-position series and the per-generation summary fed into the trace | weaver-analysis into the store, `weaver-analysis-web-contract` | unbuilt |
| Stepped replay | the trace replayed one position at a time under the diagnostic binding, the gate shut (as above), each step's series beside it | the landed record and the diagnostic binding | unbuilt |
| Branches | counterfactual branches of a position, side by side | the store's reads | unbuilt |

## 7 Train, unbuilt

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Select | the turns and positions selected from the trace, the record of the whole lifecycle and no stage's own; gathering is part of this stage | the landed record | unbuilt |
| Dataset | the dataset built from the selection; no frontier-model or reviewer text enters it | the selection | unbuilt |
| Train | the adapter's training run and its result | WeaverTrain (`toddwbucy/WeaverTrain`), through a contract that does not exist yet | unbuilt |
| Hand back | the trained adapter offered to Declare; it enters through Declare and Provision at the load boundary | nothing yet | unbuilt |

## 8 Retire, partly

| pane | shows | source | backing |
| --- | --- | --- | --- |
| Planes | revoke gate or admin; the live connection closes in the act | `POST /admin/agents/revoke` | built |
| Retire | retire the row; never live again; its grants stand until revoked | `POST /admin/agents/retire` | built |
| Archive | the trace and the state store preserved as a replay | nothing yet | unbuilt |
