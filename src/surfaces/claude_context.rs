//! conforms: web-the-note-carries-the-wires-and-the-work-list
//! conforms: web-the-note-carries-the-wires-numbers-and-ports
//! conforms: web-a-cards-asks-and-its-wires-agree
//! conforms: web-a-selected-fixtures-contract-reaches-claude-code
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
//! operator's word of 2026-12-08), the drawing's wires, each by its number with its kind and ends
//! and the order to name it in the code (the board as the harness, child
//! 6), the SPU's ports solid and dashed with why, whether the agent has run
//! and, where it has, the order to name what a drawn change touches before
//! Assemble, and its work list (each step's state against its code, the
//! steps still to code first, each difference between a card's asks and
//! its wires named; the board as the business process, child 7), its objects with their legs, the asks they name with
//! the contracts behind each, and their tests, its drawn cards with their
//! legs and asks (the board's cards with no code yet) and, where a card
//! leaves its ends to its wires, the ends its wires give it, where each
//! object and drawn card stands on the Loop page's board, and what is
//! selected: an object, a drawn card, or a piece of the platform with its
//! contracts (Todd's walk of main, 2026-12-08), and the agent's prepared
//! state (Spec 6.4, Prepare state child 4): each live entry by its key,
//! identity, shape, head version and file under `state/`, the changes held
//! for the person, and what became of Claude Code's last state file. It rides as one named text
//! after the person's own context, within the run's context bound, and
//! never enters the command line.
//!
//! **The order of cutting** (the Planner's brief of 2026-12-07): the note is
//! written in a fixed order and cut from its tail, so when room runs short
//! the selection's line goes first, then the drawn cards from the last by
//! name, then the objects from the last by name, then the work list, the
//! line on Claude Code's own latest proposal (refused with why, or standing;
//! the operator's walk of 2026-12-10, item 8) and the wires, then the
//! system prompt's line and the loop, the prepared state, the state
//! declaration, the record and the agent's name last of all. The prepared
//! state is written whole, at most 32 entries of one line each, their held
//! changes and one sentence of at most 4,096 bytes, so a cut that reaches
//! it has already taken everything after it. An item's
//! place rides on the item's own lines and goes with it. No object or drawn
//! card past the bound is written. The objects come before the drawn cards
//! since an object is what a loop is assembled from and runs, and a drawn
//! card is only its card; the selection's line goes first since the
//! selected item's card already rides first in the run's context as a text
//! of its own.

use std::fmt::Write as _;

use crate::claude::asks::Context;
use crate::store::AgentId;
use crate::store::Store;
use crate::store::claude_conversation::TurnPage;
use crate::store::loop_diagram::{Wire, WireKind, asks_against_wires, end_said, kind_of};
use crate::store::loop_object::Card;
use crate::surfaces::reading::when;

/// **Each state in its own words**: a drawn step against its code (Spec
/// 6.3, drawing against code).
pub const DRAWN_NO_CODE: &str = "drawn, no code yet";
/// **A drawn card with no ask drawn yet** (the Planner's headless drive of
/// 2026-12-08): the first state, said with what the step still lacks.
pub const DRAWN_NO_ASKS: &str = "drawn, no asks or code yet";
pub const DRAWN_AND_CODED: &str = "drawn and coded";
pub const CODE_SAYS_OTHERWISE: &str = "coded, but the code says otherwise";
pub const CODE_NO_STEP_DREW: &str = "code no step drew";

/// **A drawn card's ends in words**: "from to to" where it writes both,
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
pub const NO_LOOP: &str = "No loop is saved: this agent's first loop is still to be built, from the steps drawn on the board.";

/// **What the board's places mean**, said once before the items where the
/// board holds any object or drawn card: the units, the origin and which
/// way each coordinate grows (`src/surfaces/loop_board.rs` draws the board
/// with the gate's left edge at 0 and the frame's top near it), and that a
/// place is the centre of the item's symbol (migration `0050`).
pub const PLACES_SAID: &str = "Places on the Loop page's board are in the board's own drawing units: x counts rightward from the board's left edge, where the gate stands, and y counts downward from its top; each runs from 0 to 8000. A place is the centre of the item's symbol, where a person moved it. An item no person has placed stands where the board lays it out: the assembly's objects in calling order, then the other objects by name, then the drawn cards by name, one row each, top to bottom.";

/// What an item no person has placed says of its place.
pub const NOT_PLACED: &str =
    "  On the board: not placed by a person, so it stands where the board lays it out.";

/// **What heads the drawing's wires** (Spec 2.16; the board as the
/// harness, child 6): each wire by its number, what each kind of wire is,
/// the gate's two ends, and the order to name a wire by its number in the
/// code where it makes the call.
pub const WIRES_SAID: &str = "Its wires on the board, each by its number, which never changes and is never reused, with its kind, its two ends and a way out's label where a decision has one. A flow runs from turn in or a step to a step or turn ends: turn in and turn ends are the gate's two ends of a pass, where it starts and where its reply goes, and an object's card writes them turn-in and turn-ends, as its wires do; an older card writes gate for either, which the board still reads, but write the two ends. A call runs from a step to the SPU's decoder port: it is the decode ask. A write runs from a step to state: it is the write ask, and its value crosses the tee whole. A read runs from state to a step: it is the read or recall ask. The tee's one wire runs to state and says what the tee keeps.";

/// **What heads a step's differences between its asks and its wires**
/// (Spec 6.3, a card's asks and its wires agree).
pub const WIRES_DIFFER: &str = "Its asks and its wires differ:";

/// **The order to name each wire in the code** where it makes the call.
pub const WIRE_COMMENT: &str = "In the code, name each wire by its number in a comment where the step makes its call, write, read or way out, as `# wire 3`.";

/// **What heads the SPU's ports** (Spec 6.3's table, the board as the
/// harness): the decoder's solid, the dashed ones and why each is not
/// callable yet, and what has no port.
pub const PORTS_SAID: &str = "The SPU's ports on the board, as WeaverAgent's contracts allow them:";

/// **Why an adapter's port is not callable yet** (the loop contract's "A
/// step's adapter").
pub const ADAPTER_NOT_YET: &str = "a decode naming an adapter is refused until WeaverAgent lands per-decode adapter selection, so a decode runs under the load's adapter, or the base where none is declared (weaver-harness-loop-contract section 2.2)";

/// **Why STE100's port is not callable yet**.
pub const STE100_NOT_YET: &str = "its caller is the compiled loop WeaverAgent has retired, and no ask of the loop contract reaches it (weaver-harness-spu-ste100-contract section 0)";

/// **Where the agent has run** (the Planner's answer of 2026-12-08): the
/// register's row has seen it loaded, so a drawn change reaches a running
/// agent's loop at its next reload.
pub const HAS_RUN: &str = "This agent has run: the register has seen it loaded. Before Assemble, name what a drawn change touches: the steps, the wires by number, and what the agent keeps in state.";

/// Where the register has never seen the agent loaded.
pub const NOT_RUN: &str = "This agent has not run yet: the register has never seen it loaded.";

/// What the note says where the drawing holds no wire.
pub const NO_WIRES: &str = "Its wires on the board: none yet.";

/// **What heads the work list**: each step's state against its code, the
/// steps still to code first, as the board shows the four states.
pub const WORK_SAID: &str = "The work list, each step's state against its code as the board shows it, the steps still to code first. Write one Python pair for each step drawn with no code yet, named for it, and nothing for a name no step bears:";

/// What the work list says where the drawing holds no step.
pub const NO_WORK: &str = "The work list: no step is drawn yet, so there is nothing to code; draw the steps first, or propose a diagram.";

/// **What a drawn card leaving its ends to its wires says**, before the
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

/// **The note for the agent `id`**, `selected` the name of the object or
/// drawn card the person's selection names, if any, within `room`: the
/// bytes the run's context bound leaves beside the person's own context,
/// as the send's bound counts them (`claude_code::carried`). None where the room is under
/// [`AGENT_FLOOR`] beside the note's name. `asked` names the page the
/// turn was asked from, and on the Prepare state page the entry selected
/// there, whose line stands in the Loop page's selection's place.
pub async fn agent_context(
    store: &Store,
    id: &AgentId,
    selected: Option<&str>,
    part: Option<&str>,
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
    // (CodeRabbit on #431). The Loop page's selection stays at the tail,
    // cut first, since its card rides first in the context.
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
    // **The drawing's wires and its work list** (child 7): the wires
    // standing, in the order they were drawn, each by its number (the
    // board as the harness, child 6), and each step's state against its
    // code, as the board reads them.
    let wires = store.wires(id).await?;
    if wires.is_empty() {
        text.push_str(NO_WIRES);
        text.push('\n');
    } else {
        text.push_str(WIRES_SAID);
        text.push('\n');
        for w in &wires {
            if text.len() > bound {
                break;
            }
            let _ = writeln!(text, "{}", wire_said(w));
        }
        text.push_str(WIRE_COMMENT);
        text.push('\n');
    }
    // **Claude Code's own latest proposal** (the operator's walk of
    // 2026-12-10, item 8): a refused one with why, so the next turn knows
    // none of it was drawn; else a standing one, with what was left out.
    text.push_str(
        &proposal_said(
            store.latest_proposal_refused(id).await?.as_ref(),
            store.standing_proposal(id).await?.as_ref(),
        )
        .unwrap_or_default(),
    );
    text.push('\n');
    // **The SPU's ports** (Spec 6.3's table), from the declaration saved
    // under the agent's name, as the board draws them.
    text.push_str(&ports_said(declared.as_ref()));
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
    // **One snapshot of the objects** (CodeRabbit on #370): the work list
    // and the objects below are built from the same read, taken after the
    // drawn cards' (the order `said_once` needs), and with no test bodies.
    let steps = store.drawn_steps(id).await?;
    let sketches = store.sketch_heads(id).await?;
    let heads = store.object_head_codes(id).await?;
    // **The wires the drafts' save reads** (CodeRabbit on #384, round 4):
    // those standing whose ends stand, for the ends a drawn card's wires
    // give it.
    let wired = store.wires_whose_ends_stand(id).await?;
    let work = work_list(&steps, &heads, &wires);
    if work.is_empty() {
        text.push_str(NO_WORK);
        text.push('\n');
    } else {
        text.push_str(WORK_SAID);
        text.push('\n');
        for line in &work {
            if text.len() > bound {
                break;
            }
            let _ = writeln!(text, "{line}");
        }
    }
    text.push('\n');
    // **The drawn cards at their heads, then the objects** (CodeRabbit on
    // #369): the board's read of the drawn cards leaves out every name an
    // object version bears, so a drawn card whose object was saved is said
    // once, as the object. Read in this order, a card that becomes an object
    // between the two reads stands in both lists and never in neither, and
    // `said_once` keeps it as the object alone.
    let objects: Vec<&str> = heads.iter().map(|h| h.name.as_str()).collect();
    let sketches = said_once(sketches, |k| k.name.as_str(), &objects);
    // **Each name's latest place**, by the board's own read.
    let places = store.places(id).await?;
    let place_of = |name: &str| {
        places
            .iter()
            .find(|p| p.name == name)
            .map(|p| format!("  On the board: placed at x {}, y {}.", p.x, p.y))
            .unwrap_or_else(|| NOT_PLACED.to_owned())
    };
    if !heads.is_empty() || !sketches.is_empty() {
        text.push_str(PLACES_SAID);
        text.push_str("\n\n");
    }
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
            text.push_str(&place_of(&h.name));
            text.push('\n');
        }
    }
    text.push('\n');
    if sketches.is_empty() {
        text.push_str("Its drawn cards: none.\n");
    } else {
        let _ = writeln!(
            text,
            "Its drawn cards ({}), each at its newest version: cards drawn on the board with no code yet, no Python and no test, until an object of the name is saved.",
            sketches.len()
        );
        for k in &sketches {
            // **The note stops at its bound**: no drawn card past it is
            // written.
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
                text.push_str("    none drawn yet\n");
            }
            text.push_str(&asks_said(&k.card));
            if k.card.from.is_empty() || k.card.to.is_empty() {
                text.push_str(&ends_by_wires(&k.name, &k.card, &wired));
            }
            text.push_str(&place_of(&k.name));
            text.push('\n');
        }
    }
    text.push('\n');
    if asked.page == TurnPage::Prepare {
        return Ok(Some(Context::Text {
            name: AGENT_TEXT.to_owned(),
            text: bounded(text, bound),
        }));
    }
    match (selected, part) {
        (None, Some(part)) => text.push_str(&part_said(part)),
        (Some(name), _) if sketches.iter().any(|k| k.name == name) => {
            let _ = writeln!(
                text,
                "Selected on the Loop page: the drawn card {name}, which has no code yet, whose card is in the context above."
            );
        }
        (Some(object), _) => {
            let _ = writeln!(
                text,
                "Selected on the Loop page: the object {object}, whose card is in the context above."
            );
        }
        (None, None) => text.push_str("Selected on the Loop page: nothing.\n"),
    }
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

/// **Claude Code's own latest proposal, in the note** (Spec 2.16; the
/// operator's walk of 2026-12-10, item 8): where the latest proposal file
/// was refused, its turn and why, and that none of it is drawn; else, where
/// one stands, its turn, that it is not yet the drawing and what was left
/// out of it; else nothing.
pub fn proposal_said(
    refused: Option<&crate::store::loop_proposal::RefusedProposal>,
    standing: Option<&crate::store::loop_proposal::Standing>,
) -> Option<String> {
    if let Some(r) = refused
        && crate::store::loop_proposal::not_read_back(&r.said)
    {
        return Some(format!(
            "Your latest proposed-diagram.json, at turn {}, was not read back, so none of it is on the board: {} To propose it, write the file again.\n",
            r.turn, r.said
        ));
    }
    if let Some(r) = refused {
        return Some(format!(
            "Your latest proposed-diagram.json, at turn {}, was refused, so none of it is on the board: {} To propose it, write the file again with that fixed.\n",
            r.turn, r.said
        ));
    }
    let s = standing?;
    let mut said = format!(
        "Your proposal of turn {} stands over the board, not yet the drawing; the operator accepts it or discards it.",
        s.turn
    );
    if let Some(left) = &s.said {
        let _ = write!(said, " Left out when it was kept: {left}");
    }
    said.push('\n');
    Some(said)
}

/// **A wire in words**: its number, its kind, its ends as the page says
/// them, and its label; a call, write or read with the ask it is.
fn wire_said(w: &Wire) -> String {
    let kind = match kind_of(&w.from, &w.to) {
        Ok(WireKind::Call) => "a call, the decode ask",
        Ok(WireKind::Write) => "a write, the write ask",
        Ok(WireKind::Read) => "a read, the read or recall ask",
        Ok(kind) => kind.word(),
        Err(_) => "a wire",
    };
    let mut said = format!(
        "- wire {}, {kind}: from {} to {}",
        w.number,
        end_said(&w.from),
        end_said(&w.to)
    );
    if let Some(label) = &w.label {
        let _ = write!(said, ", labelled {label}");
    }
    said
}

/// **Whether the agent has run**: the register's row has seen it loaded,
/// by the loop a load named (migration `0043`, both members none where no
/// load event landed) or a tuple a load wrote and no unload cleared.
pub fn has_run(load_landed: bool, tuple_reported: bool) -> bool {
    load_landed || tuple_reported
}

/// **The SPU's ports in words** (Spec 6.3's table): each declared decoder's
/// port solid, the one a call ends on, its adapter named; each declared
/// adapter's port and STE100's dashed, each with why it is not callable
/// yet; a declared classifier and residency with no port. With no
/// declaration read, the decoder's port and STE100's, as the board draws
/// them from the record.
pub fn ports_said(declared: Option<&crate::declaration::Document>) -> String {
    use crate::declaration::Function;
    use crate::surfaces::loop_parts::{CLASSIFIER_SCORING, RESIDENCY_AT_LOAD};
    let mut text = format!("{PORTS_SAID}\n");
    let models: Vec<&crate::declaration::Model> = declared
        .map(|d| d.boxes.iter().flat_map(|b| b.models.iter()).collect())
        .unwrap_or_default();
    let decoders: Vec<_> = models
        .iter()
        .filter(|m| m.function == Function::Decoder)
        .collect();
    if declared.is_none() {
        text.push_str("- the decoder's port, solid: the one port a call ends on, the decode ask. No declaration is read under the agent's name, so the board draws the decoder the record names.\n");
    }
    for m in &decoders {
        let _ = writeln!(
            text,
            "- the decoder's port, {}, solid: the one port a call ends on, the decode ask{}.",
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
                "- the adapter {}'s port, dashed, not callable yet: {ADAPTER_NOT_YET}.",
                a.artifact
            );
        }
    }
    let _ = writeln!(
        text,
        "- STE100's port, dashed, not callable yet: {STE100_NOT_YET}."
    );
    for m in models.iter().filter(|m| m.function == Function::Classifier) {
        let _ = writeln!(
            text,
            "- the classifier {}, no port: {CLASSIFIER_SCORING}.",
            m.artifact
        );
    }
    let _ = writeln!(text, "- residency, no port: {RESIDENCY_AT_LOAD}.");
    text
}

/// **The asks a card names, each once in leg order, with where each
/// lands**: what answers it and the contracts behind it, as the step's
/// Contract card says it (child 6), or its flag where the loop contract's
/// closed list holds it not.
pub fn asks_said(card: &Card) -> String {
    let mut asks: Vec<&str> = Vec::new();
    for l in &card.legs {
        if !asks.contains(&l.ask.as_str()) {
            asks.push(&l.ask);
        }
    }
    if asks.is_empty() {
        return "  Asks: none drawn yet.\n".to_owned();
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

/// **The work list**: each standing step and each object in its state
/// against its code, as the board reads it (child 5): the steps drawn and
/// not coded first, then the code that says otherwise, then code no step
/// drew, then the steps drawn and coded, each group by name. A step whose
/// card's asks and its wires disagree (Spec 6.3, the board as the harness)
/// says each difference after its state, a drawn card's as an object's.
pub fn work_list(
    steps: &[crate::store::loop_sketch::Sketch],
    objects: &[crate::store::loop_object::ObjectCode],
    wires: &[Wire],
) -> Vec<String> {
    let against = |name: &str, card: &Card| -> String {
        let asks: Vec<&str> = card.legs.iter().map(|l| l.ask.as_str()).collect();
        let differences = asks_against_wires(name, &asks, wires);
        if differences.is_empty() {
            String::new()
        } else {
            format!(" {WIRES_DIFFER} {}", differences.join(" "))
        }
    };
    let mut lines: Vec<(u8, String)> = Vec::new();
    for k in steps {
        if objects.iter().any(|o| o.name == k.name) {
            continue;
        }
        let state = if k.card.legs.is_empty() {
            DRAWN_NO_ASKS
        } else {
            DRAWN_NO_CODE
        };
        lines.push((
            0,
            format!(
                "- {}: {state}; write its Python pair.{}",
                k.name,
                against(&k.name, &k.card)
            ),
        ));
    }
    for o in objects {
        let line = match steps.iter().find(|k| k.name == o.name) {
            None => (
                2,
                format!(
                    "- {}: {CODE_NO_STEP_DREW}; it stands as saved, and its next version may be saved under its own name.",
                    o.name
                ),
            ),
            Some(k) => {
                let differences =
                    crate::store::loop_object::differences(&o.name, &o.python, &o.card, &k.card);
                let wired = against(&o.name, &o.card);
                if differences.is_empty() {
                    (3, format!("- {}: {DRAWN_AND_CODED}.{wired}", o.name))
                } else {
                    (
                        1,
                        format!(
                            "- {}: {CODE_SAYS_OTHERWISE}: {}{wired}",
                            o.name,
                            differences.join(" ")
                        ),
                    )
                }
            }
        };
        lines.push(line);
    }
    lines.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    lines.into_iter().map(|(_, line)| line).collect()
}

/// **A piece of the platform selected, in words**, with the contracts
/// behind it (Todd's walk of main, 2026-12-08, item 4), whose card rides
/// first in the run's context as a text of its own.
pub fn part_said(part: &str) -> String {
    let mut text = format!(
        "Selected on the Loop page: {}, a {} of the platform, whose contract card is in the context above. Its contracts:\n",
        super::loop_parts::part_said(part),
        super::loop_parts::part_kind(part)
    );
    for c in super::contracts::of_part(part) {
        let _ = writeln!(text, "- {}: {}", c.id, c.crosses);
    }
    text
}

/// **A piece of the platform's contract card, as a send carries it**: its
/// name and kind, then each contract behind it in the card's lines, from
/// the copies Weaver Web carries (`surfaces::contracts`).
pub fn part_card(part: &str) -> String {
    let mut text = format!(
        "{}, a {} of the platform.\n",
        super::loop_parts::part_said(part),
        super::loop_parts::part_kind(part)
    );
    for c in super::contracts::of_part(part) {
        text.push('\n');
        for (what, value) in super::contracts::card_lines(c) {
            let _ = writeln!(text, "{what}: {value}");
        }
    }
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

/// **Each name said once**: the drawn cards whose name no object bears, in
/// their order. A drawn card read before its object was saved, and the
/// object read after, is said as the object.
fn said_once<S>(sketches: Vec<S>, name: impl Fn(&S) -> &str, objects: &[&str]) -> Vec<S> {
    sketches
        .into_iter()
        .filter(|k| !objects.contains(&name(k)))
        .collect()
}

#[cfg(test)]
mod said_once_tests {
    /// **A card that became an object between the two reads is said once,
    /// as the object**, and every other drawn card stays, in its order.
    ///
    /// Perturbation: hand the drawn cards back unfiltered, and
    /// `check_room` is said twice.
    #[test]
    fn a_card_that_became_an_object_between_the_reads_is_said_once() {
        let sketches = vec!["check_room", "greet", "route"];
        let kept = super::said_once(sketches, |k| k, &["check_room", "put_turn"]);
        assert_eq!(kept, ["greet", "route"]);
        let none: Vec<&str> = super::said_once(vec![], |k: &&str| k, &["x"]);
        assert!(none.is_empty());
    }
}
