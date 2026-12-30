//! conforms: web-the-note-names-the-objects-and-the-steps-without-code
//! conforms: web-the-note-says-what-a-step-can-call-and-whether-the-agent-has-run
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **This agent's facts, as each turn carries them to Claude Code** (Spec
//! 2.16; the Planner's note of 2026-12-05 on the operator's ruling that Claude Code
//! be told what the application is, what the agent is and where it fits).
//! The app prompt (`src/claude/app-prompt.md`, given on the run's command
//! line) says what never changes; this note says what this agent is today, from
//! the store alone: its name, its confirmed deployment record (decoder,
//! adapter, context length), what it last reported loaded and its load
//! state, its state declaration, its saved loop and what it was assembled
//! from, its system prompt saved in Weaver Web by version and digest (the
//! operator's word of 2026-12-08), what a step can call of the SPU, whether
//! the agent has run and, where it has, the order to name what a change
//! touches before Assemble, its objects with their legs, the asks they name
//! with the contracts behind each, and their tests, its steps with no code
//! yet from an earlier drawing, with their legs, asks and, where a card
//! leaves its ends to its wires, the ends those wires give it, and the
//! agent's prepared state (Spec 6.4, Prepare state child 4): each live entry
//! by its key, identity, shape, head version and file under `state/`, the
//! changes held for the person, and what became of Claude Code's last state
//! file. No page draws a step (the operator's word of 2026-12-30), so the note
//! names no wire, place or proposal. It rides as one named text
//! after the person's own context, within the run's context bound, and
//! never enters the command line.
//!
//! **The order of cutting** (the Planner's brief of 2026-12-07): the note is
//! written in a fixed order and cut from its tail, so when room runs short
//! the selection's line goes first, then the steps with no code from the last
//! by name, then the objects from the last by name, then whether the agent
//! has run and what a step can call, then the system prompt's line and the
//! loop, the prepared state, the state declaration, the record and the
//! agent's name last of all. The prepared state is written whole, at most 32
//! entries of one line each, their held changes and one sentence of at most
//! 4,096 bytes, so a cut that reaches it has already taken everything after
//! it. No object or step past the bound is written. The objects come before
//! the steps since an object is what a loop is assembled from and runs, and
//! a step with no code is only its card.

use std::fmt::Write as _;

use crate::claude::asks::Context;
use crate::store::AgentId;
use crate::store::Store;
use crate::store::claude_conversation::TurnPage;
use crate::store::loop_diagram::{Wire, WireKind, kind_of};
use crate::store::loop_object::{Card, check_step_name};
use crate::surfaces::reading::when;

/// **A step's ends in words**: "from to to" where it writes both,
/// else the words for an end its wires rule.
pub(crate) fn step_ends_said(from: &str, to: &str) -> String {
    match (from.is_empty(), to.is_empty()) {
        (false, false) => format!("{from} to {to}"),
        (true, true) => ENDS_BY_WIRES.to_owned(),
        (true, false) => format!("to {to}, its start by its wires"),
        (false, true) => format!("from {from}, its end by its wires"),
    }
}

/// **The words for a step whose card writes no ends**: its wires rule its
/// connections (the Planner's headless drive of 2026-12-08).
pub const ENDS_BY_WIRES: &str = "ends by its wires";

/// **The system prompt saved in Weaver Web, in the note** (Spec 2.16,
/// 6.3): the latest saved version by its number and SHA-256, or the
/// shipped default where none is saved. Never the text.
pub fn system_prompt_said(latest: Option<(i64, &str)>) -> String {
    match latest {
        Some((version, sha256)) => {
            format!("System prompt: version {version} saved in Weaver Web, sha256 {sha256}.")
        }
        None => SYSTEM_PROMPT_DEFAULT.to_owned(),
    }
}

/// The note's line where no system prompt is saved.
pub const SYSTEM_PROMPT_DEFAULT: &str =
    "System prompt: the shipped default, not saved in Weaver Web yet.";

/// **The prepared state's lead in the note** (Spec 6.4).
pub const PREPARED_SAID: &str = "Its prepared state, the values Weaver Web keeps for it to seed: each live entry below is one file under state/ in this folder, named by its identity, a line of JSON of its entry, key, sentence, shape, head version (0 for none) and head value (null for none), laid read-only before this turn. To change values, write proposed-state.json: a JSON list of at most 32 items, each exactly {\"entry\": its identity, \"read\": the head version you read, \"value\": the value}, no entry twice. A value made over the head standing lands as the next version; one made over another head is held for the person, who confirms or discards it. You never seed.";

/// The note's line where no entry is declared.
pub const NO_PREPARED: &str = "Its prepared state: no entry is declared yet, so state/ holds no file and proposed-state.json lands nothing; a person declares entries on the Prepare page.";

/// The note's name, as the run's standard input heads it.
pub const AGENT_TEXT: &str = "this agent, as Weaver Web knows it";

/// **The note's bound**, in bytes: past it the note is cut, saying so, so
/// an agent with many objects never crowds the person's own context out.
pub const AGENT_BOUND: usize = 32 << 10;

/// What the note says where no deployment record is confirmed.
pub const NO_RECORD: &str = "No deployment record is confirmed for this agent yet, so its decoder, adapter and context length are not known here.";

/// What the note says where no loop is saved.
pub const NO_LOOP: &str = "No loop is saved for this agent.";

/// **What heads the steps with no code**: an object can be saved under each
/// name the list holds (Spec 6.3, code needs a drawn step).
pub fn steps_said(n: usize) -> String {
    format!(
        "Its steps with no code yet ({n}), from an earlier drawing: an object can be saved under each of these names."
    )
}

/// What the note says where no step stands without code.
pub const NO_STEPS: &str = "It has no step without code.";

/// **What heads what a step can call of the SPU** (Spec 6.3's table).
pub const CALLS_SAID: &str =
    "What a step can call of the SPU, as WeaverAgent's contracts allow it:";

/// **Why an adapter is not callable yet** (the loop contract's "A
/// step's adapter").
pub const ADAPTER_NOT_YET: &str = "a decode naming an adapter is refused until WeaverAgent lands per-decode adapter selection, so a decode runs under the load's adapter, or the base where none is declared (weaver-harness-loop-contract section 2.2)";

/// **Why STE100 is not callable yet**.
pub const STE100_NOT_YET: &str = "its caller is the compiled loop WeaverAgent has retired, and no ask of the loop contract reaches it (weaver-harness-spu-ste100-contract section 0)";

/// **Where the agent has run** (the Planner's answer of 2026-12-08): the
/// register's row has seen it loaded, so a change reaches a running agent's
/// loop at its next reload.
pub const HAS_RUN: &str = "This agent has run: the register has seen it loaded. Before Assemble, name what a change touches: the objects, and what the agent keeps in state.";

/// Where the register has never seen the agent loaded.
pub const NOT_RUN: &str = "This agent has not run yet: the register has never seen it loaded.";

/// **What a step's card leaving its ends to its wires says**, before the
/// ends its wires give it.
pub const ENDS_BY_WIRES_SAID: &str =
    "  Its card leaves its ends to its wires; an object's card for it writes";

/// **Where a turn was asked from**, as the note says it: the page, and on
/// the Prepare state page the key of the entry selected there.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
    pub page: TurnPage,
    pub entry: Option<&'a str>,
}

/// **The least room the note is carried in**: where the person's own
/// context leaves less, the note is left out, and the send goes as the
/// person wrote it.
pub const AGENT_FLOOR: usize = 256;

/// **The note for the agent `id`** within `room`: the
/// bytes the run's context bound leaves beside the person's own context,
/// as the send's bound counts them (`claude_code::carried`). None where the room is under
/// [`AGENT_FLOOR`] beside the note's name. `asked` names the page the
/// turn was asked from, and on the Prepare state page the entry selected
/// there, whose line stands in the other page's selection line.
pub async fn agent_context(
    store: &Store,
    id: &AgentId,
    asked: Asked<'_>,
    room: usize,
) -> anyhow::Result<Option<Context>> {
    let bound = room.saturating_sub(AGENT_TEXT.len()).min(AGENT_BOUND);
    if bound < AGENT_FLOOR {
        return Ok(None);
    }
    let Some(row) = store.agent(id).await? else {
        anyhow::bail!("the agent a turn names is not in the register");
    };
    let mut text = String::new();
    // **The page the turn was asked from opens the note** (Spec 2.16; the
    // Prepare console, 2026-12-11), with the Prepare state page's
    // selection, its entry, so the tail's cut reaches them last
    // (CodeRabbit on #431). The other page's selection line stays at the
    // tail, cut first.
    let _ = writeln!(text, "Asked from: {}.", asked.page.said());
    if asked.page == TurnPage::Prepare {
        match asked.entry {
            Some(key) => {
                let _ = writeln!(
                    text,
                    "Selected on the Prepare state page: the entry {}, among the prepared state below.",
                    serde_json::Value::String(key.to_owned())
                );
            }
            None => text.push_str("Selected on the Prepare state page: nothing.\n"),
        }
    }
    let _ = writeln!(text, "Agent: {} ({}).", row.name, id.as_str());
    match row.load_state.as_deref() {
        Some("unloaded") => text.push_str("Load state: unloaded, in maintenance.\n"),
        Some(state) => {
            let _ = writeln!(text, "Load state: {state}.");
        }
        None => text.push_str("Load state: not read yet.\n"),
    }
    text.push('\n');
    let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
        Some(setup) => store.deployment_tuple(&setup.setup_id).await?,
        None => None,
    };
    match confirmed {
        Some(c) => {
            let t = &c.tuple;
            let model = |m: &crate::store::tuple::Model| {
                format!(
                    "{} at {}, {}",
                    m.repository,
                    m.commit.get(..12).unwrap_or(&m.commit),
                    m.choice
                )
            };
            let _ = writeln!(text, "Decoder: {}.", model(&t.decoder));
            match &t.adapter {
                Some(a) => {
                    let _ = writeln!(text, "Adapter: {}, scale {}.", model(&a.model), a.scale);
                }
                None => text.push_str("Adapter: none; the decoder runs its base alone.\n"),
            }
            let _ = writeln!(text, "Context length: {} tokens.", t.context_length);
            let _ = writeln!(text, "Turn context: {}.", t.turn_context);
        }
        None => {
            text.push_str(NO_RECORD);
            text.push('\n');
        }
    }
    match &row.tuple {
        Some(tuple) => {
            let _ = writeln!(text, "What it last reported loaded: {tuple}.");
        }
        None => text.push_str("What it last reported loaded: nothing reported yet.\n"),
    }
    text.push('\n');
    let named = store.declaration_named(&row.name).await?;
    match &named {
        Some(saved) => {
            let _ = writeln!(
                text,
                "State: a state declaration is saved under the agent's name ({}).",
                saved.de
            );
        }
        None => text.push_str("State: no state declaration is saved under the agent's name.\n"),
    }
    let declared = named
        .as_ref()
        .and_then(|saved| crate::declaration::Document::read_saved(&saved.body).ok());
    text.push('\n');
    // **The prepared state** (Spec 6.4), whole and early, so the tail's
    // cut takes it only after everything below.
    text.push_str(&prepared_said(store, id).await?);
    text.push('\n');
    match store.loop_head(id).await? {
        Some(head) => {
            let _ = write!(
                text,
                "Its loop: version {} saved, sha256 {}",
                head.version,
                head.sha256.get(..12).unwrap_or(&head.sha256)
            );
            match store.assembled_from(id, &head.sha256).await? {
                Some(objects) => {
                    let names: Vec<String> = objects
                        .iter()
                        .map(|(_, name, version)| format!("{name} version {version}"))
                        .collect();
                    let _ = writeln!(
                        text,
                        ", assembled from {} in calling order.",
                        names.join(", ")
                    );
                }
                None => text.push_str(", written as text, not assembled.\n"),
            }
        }
        None => {
            text.push_str(NO_LOOP);
            text.push('\n');
        }
    }
    // **The system prompt saved in Weaver Web** (the operator's word of
    // 2026-12-08), named by its version and digest, never its text.
    text.push_str(&system_prompt_said(
        store
            .system_prompt_latest(id)
            .await?
            .as_ref()
            .map(|s| (s.version, s.sha256.as_str())),
    ));
    text.push('\n');
    text.push('\n');
    // **What a step can call of the SPU** (Spec 6.3's table), from the
    // declaration saved under the agent's name.
    text.push_str(&calls_said(declared.as_ref()));
    text.push('\n');
    // **Where the agent has run**: the register's row has seen it loaded,
    // a load's loop or a tuple written by a load.
    let (_, loop_ran_at) = store.loop_ran(id).await?;
    text.push_str(if has_run(loop_ran_at.is_some(), row.tuple.is_some()) {
        HAS_RUN
    } else {
        NOT_RUN
    });
    text.push_str("\n\n");
    // **The steps with no code first, then the objects** (CodeRabbit on
    // #369): the read of the steps leaves out every name an object version
    // bears, so a step whose object was saved is said once, as the object.
    // Read in this order, a step that becomes an object between the two
    // reads stands in both lists and never in neither, and `said_once` keeps
    // it as the object alone.
    let steps = store.sketch_heads(id).await?;
    let heads = store.object_head_codes(id).await?;
    // **The wires the drafts' save reads** (CodeRabbit on #384, round 4):
    // those standing whose ends stand, for the ends a step's wires give it.
    let wired = store.wires_whose_ends_stand(id).await?;
    let objects: Vec<&str> = heads.iter().map(|h| h.name.as_str()).collect();
    let steps = said_once(steps, |k| k.name.as_str(), &objects);
    // **A step a save would refuse is not offered for one** (a name kept
    // from before the rule): it is left out of the list and said with the
    // save's own sentence.
    let mut refused = Vec::new();
    let steps: Vec<_> = steps
        .into_iter()
        .filter(|k| match check_step_name(&k.name) {
            Ok(()) => true,
            Err(e) => {
                refused.push(e.0);
                false
            }
        })
        .collect();
    if heads.is_empty() {
        text.push_str("Its objects: none yet.\n");
    } else {
        let _ = writeln!(
            text,
            "Its objects ({}), each at its newest version:",
            heads.len()
        );
        for h in &heads {
            // **The note stops at its bound**: no object past it is read.
            if text.len() > bound {
                break;
            }
            let (last, passed) = store.object_tested(&h.object_id).await?;
            let _ = writeln!(
                text,
                "- {} version {}, {}, from {} to {}. Legs (when | verb | noun | ask | keeps):",
                h.name,
                h.version,
                h.card.symbol.word(),
                h.card.from,
                h.card.to
            );
            for l in &h.card.legs {
                let _ = writeln!(
                    text,
                    "    {} | {} | {} | {} | {}",
                    l.when, l.verb, l.noun, l.ask, l.keeps
                );
            }
            text.push_str(&asks_said(&h.card));
            let _ = writeln!(
                text,
                "  Test: {}",
                tested_said(last.as_ref(), passed.as_ref())
            );
        }
    }
    text.push('\n');
    if steps.is_empty() {
        text.push_str(NO_STEPS);
        text.push('\n');
    } else {
        let _ = writeln!(text, "{}", steps_said(steps.len()));
        for k in &steps {
            // **The note stops at its bound**: no step past it is written.
            if text.len() > bound {
                break;
            }
            let _ = writeln!(
                text,
                "- {} version {}, {}, {}, no code yet. Legs (when | verb | noun | ask | keeps):",
                k.name,
                k.version,
                k.card.symbol.word(),
                if k.card.from.is_empty() || k.card.to.is_empty() {
                    step_ends_said(&k.card.from, &k.card.to)
                } else {
                    format!("from {} to {}", k.card.from, k.card.to)
                },
            );
            for l in &k.card.legs {
                let _ = writeln!(
                    text,
                    "    {} | {} | {} | {} | {}",
                    l.when, l.verb, l.noun, l.ask, l.keeps
                );
            }
            if k.card.legs.is_empty() {
                text.push_str("    none yet\n");
            }
            text.push_str(&asks_said(&k.card));
            if k.card.from.is_empty() || k.card.to.is_empty() {
                text.push_str(&ends_by_wires(&k.name, &k.card, &wired));
            }
        }
    }
    for why in &refused {
        if text.len() > bound {
            break;
        }
        let _ = writeln!(text, "{why}");
    }
    text.push('\n');
    if asked.page == TurnPage::Prepare {
        return Ok(Some(Context::Text {
            name: AGENT_TEXT.to_owned(),
            text: bounded(text, bound),
        }));
    }
    // No page selects anything for a send from the Claude Code page.
    text.push_str("Selected: nothing.\n");
    Ok(Some(Context::Text {
        name: AGENT_TEXT.to_owned(),
        text: bounded(text, bound),
    }))
}

/// **The agent's prepared state in the note** (Spec 6.4): each live entry,
/// in the order first declared, by its key (quoted as JSON, so one line),
/// identity, shape, head version and file; each change held for the person
/// on a live entry; and what became of Claude Code's last state file,
/// said with no live entry left too (CodeRabbit on #416), so a file refused
/// or naming no entry is never silent. No value enters it: the values are
/// in the files.
pub async fn prepared_said(store: &Store, id: &AgentId) -> anyhow::Result<String> {
    let entries = store.state_entries(id).await?;
    if entries.is_empty() {
        let mut text = format!("{NO_PREPARED}\n");
        if let Some(said) = store.state_proposal_said(id).await? {
            let _ = writeln!(text, "{}", super::prepare::claude_said_of(&said).1);
        }
        return Ok(text);
    }
    let quoted = |key: &str| serde_json::Value::String(key.to_owned()).to_string();
    let mut text = String::new();
    let _ = writeln!(text, "{PREPARED_SAID}");
    for e in &entries {
        let head = match store.state_draft_head(&e.entry_id).await? {
            Some(head) => format!("version {}", head.version),
            None => "no value saved".to_owned(),
        };
        let _ = writeln!(
            text,
            "- {} ({}): {}, {head}, state/{}.json.",
            quoted(&e.key),
            e.entry_id,
            e.shape.word(),
            e.entry_id
        );
    }
    let version = |n: i64| match n {
        0 => "no value".to_owned(),
        n => format!("version {n}"),
    };
    for h in store.state_held_open(id).await? {
        let Some(e) = entries.iter().find(|e| e.entry_id == h.entry_id) else {
            continue;
        };
        let _ = writeln!(
            text,
            "Held for the person: your change to {} from turn {}, made over {} while {} stood; it lands only by the person's Confirm.",
            quoted(&e.key),
            h.turn_sequence,
            version(h.base),
            version(h.head_then)
        );
    }
    if let Some(said) = store.state_proposal_said(id).await? {
        let _ = writeln!(text, "{}", super::prepare::claude_said_of(&said).1);
    }
    Ok(text)
}

/// **Whether the agent has run**: the register's row has seen it loaded,
/// by the loop a load named (migration `0043`, both members none where no
/// load event landed) or a tuple a load wrote and no unload cleared.
pub fn has_run(load_landed: bool, tuple_reported: bool) -> bool {
    load_landed || tuple_reported
}

/// **What a step can call of the SPU, in words** (Spec 6.3's table): each
/// declared decoder, which the decode ask calls, its adapter named; each
/// declared adapter and STE100, not callable yet, each with why; a declared
/// classifier and residency, which no ask names. With no declaration read,
/// the decoder and STE100.
pub fn calls_said(declared: Option<&crate::declaration::Document>) -> String {
    use crate::declaration::Function;
    use crate::surfaces::loop_parts::{CLASSIFIER_SCORING, RESIDENCY_AT_LOAD};
    let mut text = format!("{CALLS_SAID}\n");
    let models: Vec<&crate::declaration::Model> = declared
        .map(|d| d.boxes.iter().flat_map(|b| b.models.iter()).collect())
        .unwrap_or_default();
    let decoders: Vec<_> = models
        .iter()
        .filter(|m| m.function == Function::Decoder)
        .collect();
    if declared.is_none() {
        text.push_str("- the decoder: the decode ask calls it. No declaration is read under the agent's name, so it is the decoder the record names.\n");
    }
    for m in &decoders {
        let _ = writeln!(
            text,
            "- the decoder {}: the decode ask calls it{}.",
            m.artifact,
            match &m.adapter {
                Some(a) => format!(", under its adapter {}", a.artifact),
                None => String::new(),
            }
        );
    }
    for m in &models {
        if let Some(a) = &m.adapter {
            let _ = writeln!(
                text,
                "- the adapter {}, not callable yet: {ADAPTER_NOT_YET}.",
                a.artifact
            );
        }
    }
    let _ = writeln!(text, "- STE100, not callable yet: {STE100_NOT_YET}.");
    for m in models.iter().filter(|m| m.function == Function::Classifier) {
        let _ = writeln!(
            text,
            "- the classifier {}, no ask reaches it: {CLASSIFIER_SCORING}.",
            m.artifact
        );
    }
    let _ = writeln!(text, "- residency, no ask reaches it: {RESIDENCY_AT_LOAD}.");
    text
}

/// **The asks a card names, each once in leg order, with where each
/// lands**: what answers it and the contracts behind it, or its flag where the loop contract's
/// closed list holds it not.
pub fn asks_said(card: &Card) -> String {
    let mut asks: Vec<&str> = Vec::new();
    for l in &card.legs {
        if !asks.contains(&l.ask.as_str()) {
            asks.push(&l.ask);
        }
    }
    if asks.is_empty() {
        return "  Asks: none yet.\n".to_owned();
    }
    let mut text = String::from("  Asks and their contracts:\n");
    for ask in asks {
        match super::step_contracts::landing(ask) {
            Some(l) => {
                let _ = writeln!(
                    text,
                    "    {ask}: answered by {}, under {}",
                    l.answered_by,
                    l.contracts.join(" and ")
                );
            }
            None => {
                let flag = super::step_contracts::ask_line(ask)
                    .flag
                    .unwrap_or_default();
                let _ = writeln!(text, "    {ask}: {flag}");
            }
        }
    }
    text
}

/// **An object's tests, said**: its last pass, and its last test where
/// that is not a pass, each with its Python and its time (Spec 6.3). The
/// last test is the pass where it passed, whatever its time, since two
/// tests can share a millisecond.
pub(crate) fn tested_said(
    last: Option<&crate::store::loop_object::Tested>,
    passed: Option<&crate::store::loop_object::Tested>,
) -> String {
    match (last, passed) {
        (None, _) => "Never tested.".to_owned(),
        (Some(last), Some(pass)) if last.state == "passed" => {
            format!("Passed under Python {}, {}.", pass.python, when(pass.at))
        }
        (Some(last), Some(pass)) => format!(
            "Last test {} under Python {}, {}; last passed under Python {}, {}.",
            last.state,
            last.python,
            when(last.at),
            pass.python,
            when(pass.at)
        ),
        (Some(last), None) => format!(
            "Last test {} under Python {}, {}; never passed.",
            last.state,
            last.python,
            when(last.at)
        ),
    }
}

/// **The ends a step's wires give it** (the Planner's note of 2026-12-08:
/// "the derived ends from wires go to child 7"; CodeRabbit on #384, round
/// 4): the ends the drafts' save takes, by its one rule
/// (`loop_diagram::wired_ends`, Spec 6.3), the from end of the
/// lowest-numbered flow wire into it and the to end of the lowest-numbered
/// flow wire out of it, each written as the wire and the saved card write
/// it, over the wires standing whose ends stand, for the end its card
/// leaves empty; every other flow wire in and out is named, since an
/// object's card holds one end each way. A call, a write or a read is one
/// of its asks, never its line.
pub fn ends_by_wires(name: &str, card: &Card, wires: &[Wire]) -> String {
    let mut flows: Vec<&Wire> = wires
        .iter()
        .filter(|w| kind_of(&w.from, &w.to) == Ok(WireKind::Flow))
        .collect();
    flows.sort_by_key(|w| w.number);
    let into: Vec<&str> = flows
        .iter()
        .filter(|w| w.to == name)
        .map(|w| w.from.as_str())
        .collect();
    let out: Vec<&str> = flows
        .iter()
        .filter(|w| w.from == name)
        .map(|w| w.to.as_str())
        .collect();
    let filled = crate::store::loop_diagram::with_wired_ends(card, name, wires);
    let said = |end: &str, way: &str| {
        if end.is_empty() {
            format!("(no flow wire {way} it yet)")
        } else {
            end.to_owned()
        }
    };
    let mut text = format!(
        "{ENDS_BY_WIRES_SAID} from {} to {}.",
        said(&filled.from, "into"),
        said(&filled.to, "out of")
    );
    if into.len() > 1 || out.len() > 1 {
        let _ = write!(
            text,
            " Its flow wires in: {}; out: {}.",
            into.join(", "),
            out.join(", ")
        );
    }
    text.push('\n');
    text
}

/// **The note within `bound`** bytes, cut at a character's boundary with a
/// line saying so.
pub fn bounded(mut text: String, bound: usize) -> String {
    const CUT: &str = "\n(The note is cut here, for room.)\n";
    if text.len() <= bound {
        return text;
    }
    let mut at = bound.saturating_sub(CUT.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text.truncate(at);
    text.push_str(CUT);
    text
}

/// **Each name said once**: the steps whose name no object bears, in their
/// order. A step read before its object was saved, and the object read
/// after, is said as the object.
fn said_once<S>(steps: Vec<S>, name: impl Fn(&S) -> &str, objects: &[&str]) -> Vec<S> {
    steps
        .into_iter()
        .filter(|k| !objects.contains(&name(k)))
        .collect()
}

#[cfg(test)]
mod said_once_tests {
    /// **A step that became an object between the two reads is said once,
    /// as the object**, and every other step stays, in its order.
    ///
    /// Perturbation: hand the steps back unfiltered, and `check_room` is
    /// said twice.
    #[test]
    fn a_card_that_became_an_object_between_the_reads_is_said_once() {
        let steps = vec!["check_room", "greet", "route"];
        let kept = super::said_once(steps, |k| k, &["check_room", "put_turn"]);
        assert_eq!(kept, ["greet", "route"]);
        let none: Vec<&str> = super::said_once(vec![], |k: &&str| k, &["x"]);
        assert!(none.is_empty());
    }
}
