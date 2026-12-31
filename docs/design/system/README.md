Weaver-Web is the front end for an agent's whole lifecycle: declare it, provision it, run it, watch it, preserve it, diagnose it, train it, retire it. One agent at a time, done to a finished standard, from pieces that do not assume one agent. This book is the one visual language and the one layout grammar every later surface uses: agents, state, analysis, chat, hardware.

## The first principle: the unit is the agent

Teach the difference, never hide it. A local developer arrives from LM Studio, Ollama and vLLM, where you pick a model, load it, get an endpoint and chat. Here an agent is a set of processes under a kernel-enforced user identity. It is declared, provisioned and loaded, and its trace is the artifact. The model is one field inside the declaration.

- Name the agent first, everywhere: the masthead's switcher, a page's `title`, a pane's header. The model appears as a field inside the decoder, in `id`, and never as the thing being managed.
- Say what kind of thing a word is: a verb is a verb (`load`, `unload`, `stop`), a state is a state (`unloaded`, `in transition`), a plane is a plane (gate, admin), a connector is a connector (gate-con, admin-con). Set each in `id`.
- There is no endpoint. The gate and admin are Unix sockets on the agent's edge, off the network. The network belongs to the two connectors outside the edge and to nothing else. Declare's board will draw this when it is designed; every other surface keeps the words.

## Standing positions, kept on every surface

- Weaver-Web is a consumer outside the agent's boundary. The server never reaches the agent; the connectors do. A pane that shows the agent names the plane and the connector it heard through, in its source line (`label`, `dim`): "as admin answered `show` at 14:02:11", "through admin-con, last heard 3 s ago".
- The browser is a display engine. It holds no key and no protocol state. Nothing is computed in the page that the server did not send; a re-fetch is a fetch, every 15 s, and says so in the pane's footer.
- Answers render as they came. A verb's answer is admin's JSON object verbatim, in `pre.raw`. A state word is the agent's word. A refusal's kind is its kind. Nothing is interpreted into a friendlier shape; a friendlier shape may stand beside it, never instead of it.
- A gap in a record surfaces as a mark, never smoothed. A discontinuity in a trace is a hatched row with its reason (`.stream li.mark`); an absent member is an `absent` pill; a replayed event says `replayed`: the window carries the listener's verdict on every event, replayed or live against the opening's boundary, and the agent page's Live trace pane renders it as a `dim` row with `replayed` in `hold`.
- A missing contract is an ask upward, never a workaround. What a version does not offer stands in one quiet "Not in this version" note below a page's panes (`.not-in-version`), naming the contract or the act it waits on, never as a pane in the working flow (the operator's design of 2026-11-29). A pane's backing badge stays in the page and shows only where the masthead's "Show build status" switch is on; off is the default.
- A page names its stage once: at the head of its rail, or above its title on a page with no rail. No pane header and no tab carries a stage mark.

## Color

The colors are the unified design's of 2026-12-04, which Weaver Web shares with the suite's other screens: Floorplan's dark and light, by Todd's ruling that "the Slate scheme goes, Floorplan's is much better". The six themes of 2026-11-06 are gone. Dark is the default; a browser preferring light gets Light; the masthead's menu names Auto, Dark and Light, and a stored choice of an older theme reads as the theme of its kind. `tokens.json` holds the values; `tokens.css` carries them, held to `tokens.json` value for value by a test.

Weaver Web's role names stay, each an alias of a unified token, so a rule names a role and the value comes from one place:

| Role | Unified token | What it paints |
| --- | --- | --- |
| `bg` | `bg` | the page, and the board's canvas with its dot grid (`grid`, 24px pitch) |
| `panel` | `surface` | every pane |
| `inset` | `raise` | a pane's header, a table head, a field, a soft button |
| `line`, `line-soft` | `hair-2`, `hair` | borders and dividers, the ink at low alpha, never a fixed tint |
| `fg`, `dim`, `faint` | `text`, `text-2`, `text-3` | text, secondary text, a note |
| `accent`, `accent-soft` | `ring`, `focus` | the focus ring and the selection outline; a selected row or chip |
| `ok`, `hold`, `fail` | `ok`, `sev-medium`, `sev-high` | status, each beside its word |
| (none) | `blocked` | a blocker, beside the word "Blocked" |

There is no brand hue. The solid action color is the ink itself: a primary button is `on` with `on-text`, `on-hover` under the pointer. Hue carries meaning only. `ok`, `hold` and `fail` belong to status and each always stands beside its word: `connected` in `ok`, `in transition` in `hold`, `revoked` in `fail`. `blocked` is for a blocker and never a failure or a health result: a step waiting on another, as a setup page's pane that waits on a pick, is `Blocked`, not `hold` and not `fail`. A status word is drawn in its word role (`ok-word`, `hold-word`, `fail-word`): the status color in dark, its text color (`ok-text`, `warn-text`, `err-text`) in light, where the status colors sit under 4.5:1 on `surface`. Green and red are never the only difference between two things. On the Loop board hue also carries a part's kind (`n-`) and a line's kind (`k-`), the Floorplan design's colours, strokes only and never text, each beside its word: the gate `n-route`, the SPU and its connectors `n-service` (STE100's, built and not launched, dashed in `dim`), state `n-data`, an object `n-script`; an object's call `k-rpc`, and a write's line to the tee in it dotted, the prompt at load `k-data`, legended in the Pieces box; the harness is a band on `inset`, and the tee, its split of the trace toward state, a small box on `inset` too (child 8 of the board as the agent's business process: no line of the trace is drawn), each seam to it a plain `fg` line, since the harness is the hub and has no kind. A selected part or line is drawn in `ring` over its kind, 3px wide, with a halo and its label bold. A thing in flight (a turn running, Claude Code replying, an install, a download, an ask being placed) is its `hold` mark with a `hold` border and a dot that breathes, still under reduced motion; no new hue. `text-3` holds 5.2:1 in dark and may carry text; a test computes every text and status word at 4.5:1 or above in both themes from `tokens.json`.

## Type

Two families, served from the binary and never fetched from the web: `sans` is Atkinson Hyperlegible Next for everything, `mono` is Atkinson Hyperlegible Mono for every identifier, both variable files at weights 200 to 800 under the SIL Open Font License (`assets/fonts/`, at `/assets/fonts/`). The type is large and legible: nothing is set under 14px.

- `title` (30px, 600): a page's one title. `pane-title` (19px, 600): a pane's title.
- `body` (17px): the page default. `prose` and `lede` (18px): running text and the line under a title, in `dim`.
- `nav` and `control` (16px): navigation, buttons and fields.
- `cell` (15px): table cells and stream rows; `label` (15px, 500): a table head or a field's label.
- `caption` (14px): a pane's source line and footer.
- `id` (15px mono): everything that came from the agent or the store, agent ids, run ids, verbs, state words, fingerprints, paths, raw values; `path` (14px mono) for a path under a name; `pill` (14px mono) for the text in a mark; `terminal` (17px mono) for the Claude column; `stage-numeral` (14px mono, 600) in a round box.

Give text room rather than shrinking it: let a pane grow, shorten the copy, or truncate with an ellipsis. A column of running text stays under about 760px (`text-w`); the width a wide screen gives goes to columns, never to longer lines. Emphasis is weight and luminance: 600 for a title, 500 for a label, `dim` to recede. No italics, no all-caps, no letter spacing.

## Spacing, radius, size

Everything sits on the 4px scale. A pane header pads `space-2` `space-4` and stands at least 52px; a pane body pads `space-4`; panes are `space-4` apart; the workspace pads `space-6` at the sides and `space-12` at the bottom. A control is `control-h` (36px) tall, a pill (`radius-pill`); a field takes `r-ctl` (12px, also named `radius-sm`); a pane and a card take `r-card` (20px, also named `radius-md`), and a floating panel `r-panel` (24px), tokens.json's radius (the look of 2026-12-07); a mark is `mark-h` (28px) and a pill. Panes cast no shadow.

## The pane grammar

Every surface is composed from panes in a grid, never from detached windows. A pane is `.pane`: a header on `inset`, a body, an optional footer.

- The header carries, left to right: the stage mark (`.stage`: numeral and stage name), the title (`pane-title`), the backing badge (`.backing`: `built`, `partly` or `unbuilt`), on the setup pages the pane's status (`.status`), and at the right the source line (`.source`): which plane, which connector, which verb, when. There the status is shown when things are good as when something broke, healthy states included, on the operator's rulings of 2026-11-16 (setup pages).
- The body is a table, a form, a stream, a diagram or prose. A table or stream body is `.flush`.
- The footer says how the body stays current ("re-fetched every 15 s") or what the pane waits on ("waits on `weaver-analysis-web-contract`").
- A decision pane (`.pane.decision`) is a pane whose border is `hold`. It is pinned at the top of the main column and offers each option as its own form; it never acknowledges the alert it answers. Today it is a `<dialog open>`; the grammar keeps it in the flow.

Compose with `.grid.two` (a main column and a side stack) for a stage's working view, `.grid.three` for a row of equal panes, and `.stack` inside a column. Nothing floats, nothing overlaps, and the pane that owns a fact is the one whose header names its source.

The Loop page is the one surface with a grid of its own (`components/LoopPage`, act J1, 2026-12-02). It has five regions:

- a head;
- a left column of boxes;
- the board, the only region that pans and zooms (`components/Board`);
- a bottom strip;
- Details, one side column on the right for the objects and the selection: the objects list with nothing selected, the selected thing's card under "All objects" otherwise.

A panel is a whole column and a card a box inside one. Each side column is one pane, its title and its Fold in its header, its boxes nested cards `space-3` apart in a body that scrolls on its own, each card at its full height and never squeezed to the body's; a box's header is the pane's header, and it folds to that header. The panes float 16px from each other and from the window's edge, with no rule between columns (the look of 2026-12-07). Each side column, the left column and Details, folds whole to a 44px rail, and each column resizes by the 16px gap beside it. Where the page is narrower than its wide grid, each side column is its rail and opens as a drawer over the board's edge, the one place a region overlaps another, and the Claude column is the bottom strip. At 760px the page is one column, as every page is.

## Navigation across the eight stages

The masthead (`.masthead`) is the server's bar, in two rows (the operator's words of 2026-11-13). The top row: brand, the agent switcher (`.agent-switch`, the current agent's name in `id`), then four tabs, Agents, Analysis, Agent Operations and IAM, each opening the first of its sub-tabs the person may open; at the right, who is signed in, the open-alert count (a status, not a tab) and sign out. The second row (`.masthead.tabs`, named by its tab) holds the sub-tabs of the page's tab: under Agents, the work in the order a person does it, each carrying the stage marks it serves (New agent and Declarations, 1 Declare, New agent first as the first page of stage 1, the operator's ruling of 2026-11-25; Register, 2 Provision; Your agents, 3 Run and 4 Observe); under Analysis, Conversations and Benchmarks; under Agent Operations, The Record, the record of the whole lifecycle and no stage's own; under IAM, Persons, Grants and Hugging Face for an admin, then Passkeys. A person sees what they may open. Under it the stage rail (`.rail`) is the agent's: the eight stages in order, each a stage mark, the current one underlined in `accent`, and at the right what is left ("4 of 8, Preserve next"). The rail is the path: it always shows where you are and what remains, so a person never has to know the stages to find the next one.

The stages, in order, with what backs each today:

| stage | the pane kinds | backing today |
| --- | --- | --- |
| 1 Declare | New agent, the stage's first page (the operator's ruling of 2026-11-25: "A. Eight stages stay. New agent is the first page of stage 1."), a page of its own (the operator's rulings of 2026-11-23: "Pairing is its own page", and "the agent is named at pairing"), holding what an agent needs, the steps at the appliance and the one form where the agent is named, with no click before them (the operator's rulings of 2026-11-25), and on an appliance the box's side of the setup: the operator adds the disks, connects over SSH and runs the appliance's setup script by one command, which walks the operator through finishing setup, the disks and the cards included, and ends in pairing; the script asks this server's management address, which the page shows, and the appliance dials, is listed as awaiting final initialization, and shows a short one-time code and this server's fingerprint, in four rows of four groups (the operator's ruling of 2026-11-24), which the operator compares row by row before choosing the appliance, naming the agent and entering the code; the agent's Pair page then shows the box's report at the pairing stage, read only; the connectors' keys are signed. Then a start page, the setup pages and the build page (the operator's rulings of 2026-11-16, setup pages, and their addendum, and of 2026-11-23): the start page, Declarations, lists the paired agents whose declaration is open, the agent being named where its box is paired, under New agent; the declaration starts at directories ("The declaration starts at directories, not drives"), and the setup pages run, in order, the directories, the models from Hugging Face, the placement and the deployment tuple, which Confirm closes; the build page holds the board, which wires what was declared, and the prompt tuple panel. As built, the declaration screen of the rulings of 2026-11-11: its panes for the agent, each SPU box with its models and GPU requirement, the tunable values a serving load requires, the store and gate, the prompt, the derived `agent.toml`, the version and the form's own refusals and warning | partly: New agent is built; Declarations and the setup pages are built to the confirm page, each part live or held (Spec 6.2); the declaration screen is built (Spec 6.1) and stays beside them, reached from the build page's stub; the build page is held, the board waiting on WeaverAgent's contracts |
| 2 Provision | After pairing, the model is pulled from this server's cache over TLS. One agent per virtual machine is the recommendation. As built, the operator's work on the box, which this server never reaches (staging the binaries, the kernel account, installing the file derived from the declaration Declare saved), then the register row and the one-time config handover. Then `validate`, which reads the installed declaration, closes the stage and gates Run | partly: the register page and the handover are built; the box steps and the validate step are not |
| 3 Run | the verb forms, the turn form, the load state | built; `load` is offered as every verb is, where the person's grants and the connection's ceiling carry it |
| 4 Observe | availability, the two connectors, alerts, the live trace | built |
| 5 Preserve | `save-point`, `restore`, the decision on a missed save point | partly: both verbs are offered on the agent page where the role carries them and the ceiling grants them; no list of save points is served, and `restore` names none, carrying no argument (the invoker's fixed line `sudo -n <weaver_admin> <verb> <agent>`, Spec 7.2) |
| 6 Diagnose | the diagnostic binding, a reload with no gate (WeaverAgent's `diagnostic-replay-loop` section 1: under a diagnostic binding there is no gate; `weaver-diagnostic-PRD` section 3), the analysis feed, stepped replay, counterfactual branches | unbuilt; waits on weaver-analysis |
| 7 Train | the selection from the trace, the dataset, the training run, the adapter handed back to Declare | unbuilt; training runs in WeaverTrain, reached through a contract that does not exist yet |
| 8 Retire | revoke a plane, retire the row, archive | partly: revoke and retire are built; archive is not |

Every pane is marked with its stage and its backing, in its header, so a person reading an unbuilt pane knows it is a drawing. On the setup pages every pane also carries its status, so a person reading a built one knows how it stands, and a sign that things are good is as wanted as a sign that something broke, on the operator's rulings of 2026-11-16 (setup pages), which supersede marking a setup page's pane only where something differs.

The trace is the record of the whole lifecycle and no stage's own (ruling of 2026-11-07): Observe reads it live, Diagnose and Train read it landed. Train selects from it, builds a dataset from the selection, trains an adapter and hands it back to Declare; gathering is part of Train; no frontier-model or reviewer text enters a dataset; the adapter enters through Declare and Provision at the load boundary.

`validate` closes Provision and gates Run (ruling of 2026-11-06). It asks admin, through admin-con, whether every element the installed declaration names that admin holds custody of is on the box, so it has nothing to ask before the agent is provisioned. Declare keeps only what its form can refuse on its own: a missing required field, a requirement that names nothing and a field out of its shape (Spec 6.1). A clean `validate` is acceptance for filing: nothing admin holds custody of stands in the way of a load, and what only the organ can judge is answered at admission. It is not a promise the load succeeds.

## Marks

A mark is a word in a pill, never a bare color and never a blank: `pill` type (14px mono), 28px tall.

- Absence (`.absent`, dashed, no fill): `absent` (the record did not carry the member), `not served` (a seam with no party yet), `no state` (no `show` has answered), `none` (admin named none).
- Status (`.status`), a dot and its word on the status tint: `connected`, `live`, `ready`, `loaded`, `answered`, `read` (a box's report the reader read) in `ok`; `not connected` (nobody can tell a machine that is off from one that cannot be reached or whose connectors stopped), `admin-con down`, `gate-con down`, `in transition`, `waiting`, `replayed`, `decision standing`, `in flight` (an ask past the page's wait), `not asked` (an ask the console refused or held) in `hold`; `revoked`, `retired`, `failed`, `lost contact`, `refused` and `misfiled` (a box's report the reader refused, or kept under the other stage) in `fail`; `Blocked` (`.status.blocked`), a step that waits on another, in `blocked` with a 1px `blocked` edge. A directory's judgments on the directories and models pages are marks too: `mounted`, `at least 9 GiB` and `room` in `ok`, `warning` in `hold`, `not mounted` and `under 9 GiB` in `fail`, and a kept card a later report lacks is `lacking` in `fail`. The class `warn`, which the code names for a state in progress (a run, a download, an aging credential), is drawn as `hold`.
- Backing (`.backing`): `built` (solid, filled), `partly` (half filled), `unbuilt` (dashed). These say whether a pane's backing exists today and nothing about the agent.
- Query (`.pill.query`): a chip on The Record is a query clause; clearing it widens the list in place.
- A discontinuity in a stream is a hatched row (`.stream li.mark`) carrying the mark's reason as admin-con or the server wrote it, a sentence naming what was not relayed and why: a record past the relay's bound, a backfill begun inside the file, a file truncated, rewritten or replaced, admin-con reconnected, the link to admin-con lost (`src/link/admin_con.rs`, `src/link/listener.rs`).

A zero, a blank cell and an empty string are values. None of them stands in for an absence.

## Controls

Every control is a real button, link, input, label or form. A verb is a form with one button in `.verb` (`control-h-verb`, `id`); the button's text is the verb's word. A verb that does not apply is disabled, not hidden, with a note saying why, one of three: "not in your roles", "admin-con not connected", "above the ceiling". A turn is a `textarea` in `mono` and a `.verb` button reading "Place the turn". An ask's answer is drawn in place, below the pane that asked, with an asking line standing in its place while the ask is in flight; the form still posts without a script, its answer then a page of its own. Controls are pills, 36px tall: a soft button on `inset` with a `line` border, a primary button solid `on` with `on-text`. **The primary button marks the way on** (the operator's answer of 2026-12-10, after a walk that found the pairing and setup pages flat): each step's confirming button (Finalize the pairing, Pair, Pick this adapter, Save the placement, Check the model, Confirm) and the pager's Next link, a link drawn as `.btn.primary`, with no new hue; a setting's Save, a removal, a listing, an alternative and the pager's Previous stay soft, and the current step keeps its `accent` underline. Hover is an ink tint and a step up in text color, never a hue change; a press scales the button to 0.97. A control that does not apply is drawn at 40% opacity with its reason beside it, never hidden. The focus ring is `ring`, 2px, offset 2px, on every control. Targets are 32px or taller, 36px where the action changes the agent. Switching theme is instant, never animated.

A field on the declaration screen carries, beside its label, when a mistake there is caught: `.when.now` ("caught now", admin holds custody or can ask) or `.when.load` ("caught at load", only the organ can answer). The artifact is the clearest field of the second kind. Under the label, in `dim`, the field says what it waits on before it takes effect (Spec 6.1). Every field is edited in place on the screen; there is no pop-up.

## Iconography

None: words, not icons. No icon font, no emoji, no glyphs. The non-text marks are the stage numeral, the status dot, the hatch, and on the board the flow vocabulary, each shape with its word beside it: the staged part, state, the three flow symbols and the folded library box (`components/Board`). That is the whole set.

## Voice

Plain sentences, absolute dates, ASCII. Say what was measured and who said it. A page's lede says what the page is in one sentence. A refusal names the field. A note says why a control is disabled rather than hiding it.
