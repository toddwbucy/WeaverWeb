//! conforms: web-the-note-carries-the-wires-and-the-work-list
//! conforms: web-a-selected-fixtures-contract-reaches-claude-code
//!
//! **This agent's facts, as each turn carries them to Claude Code** (Spec
//! 2.16; the Planner's note of 2026-12-05 on the operator's ruling that Claude Code
//! be told what the application is, what the agent is and where it fits).
//! The app prompt (`src/claude/app-prompt.md`, given on the run's command
//! line) says what never changes; this note says what this agent is today, from
//! the store alone: its name, its confirmed deployment record (decoder,
//! adapter, context length), what it last reported loaded and its load
//! state, its state declaration, its saved loop and what it was assembled
//! from, the drawing's wires and its work list (each step's state against
//! its code, the steps still to code first; the board as the business
//! process, child 7), its objects with their legs, the asks they name with
//! the contracts behind each, and their tests, its drawn cards with their
//! legs and asks (the board's cards with no code yet) and, where a card
//! leaves its ends to its wires, the ends its wires give it, where each
//! object and drawn card stands on the Loop page's board, and what is
//! selected: an object, a drawn card, or a piece of the platform with its
//! contracts (Todd's walk of main, 2026-12-08). It rides as one named text
//! after the person's own context, within the run's context bound, and
//! never enters the command line.
//!
//! **The order of cutting** (the Planner's brief of 2026-12-07): the note is
//! written in a fixed order and cut from its tail, so when room runs short
//! the selection's line goes first, then the drawn cards from the last by
//! name, then the objects from the last by name, then the work list and the
//! wires, then the loop, the state declaration, the record and the agent's
//! name last of all. An item's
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
use crate::store::loop_diagram::{TURN_ENDS, TURN_IN, Wire, end_said};
use crate::store::loop_object::Card;
use crate::surfaces::loop_board::{
    CODE_NO_STEP_DREW, CODE_SAYS_OTHERWISE, DRAWN_AND_CODED, DRAWN_NO_ASKS, DRAWN_NO_CODE,
};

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

/// **What heads the drawing's wires**: what a wire is and its two pass ends.
pub const WIRES_SAID: &str = "Its wires on the board, each from turn in or a step to a step or turn ends, a way out's label where a decision has one. Turn in and turn ends are the gate's two ends of a pass: an object's card writes either as gate.";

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

/// **The least room the note is carried in**: where the person's own
/// context leaves less, the note is left out, and the send goes as the
/// person wrote it.
pub const AGENT_FLOOR: usize = 256;

/// **The note for the agent `id`**, `selected` the name of the object or
/// drawn card the person's selection names, if any, within `room`: the
/// bytes the run's context bound leaves beside the person's own context,
/// as the send's bound counts them (`claude_code::carried`). None where the room is under
/// [`AGENT_FLOOR`] beside the note's name.
pub async fn agent_context(
    store: &Store,
    id: &AgentId,
    selected: Option<&str>,
    part: Option<&str>,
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
    match store.declaration_named(&row.name).await? {
        Some(saved) => {
            let _ = writeln!(
                text,
                "State: a state declaration is saved under the agent's name ({}).",
                saved.de
            );
        }
        None => text.push_str("State: no state declaration is saved under the agent's name.\n"),
    }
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
    text.push('\n');
    // **The drawing's wires and its work list** (child 7): the wires
    // standing, in the order they were drawn, and each step's state
    // against its code, as the board reads them.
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
    }
    text.push('\n');
    // **One snapshot of the objects** (CodeRabbit on #370): the work list
    // and the objects below are built from the same read, taken after the
    // drawn cards' (the order `said_once` needs), and with no test bodies.
    let steps = store.drawn_steps(id).await?;
    let sketches = store.sketch_heads(id).await?;
    let heads = store.object_head_codes(id).await?;
    let work = work_list(&steps, &heads);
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
                super::loop_page::tested_said(last.as_ref(), passed.as_ref())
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
                    crate::surfaces::loop_board::step_ends_said(&k.card.from, &k.card.to)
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
                text.push_str(&ends_by_wires(&k.name, &k.card, &wires));
            }
            text.push_str(&place_of(&k.name));
            text.push('\n');
        }
    }
    text.push('\n');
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

/// **A wire in words**: its ends as the page says them, and its label.
fn wire_said(w: &Wire) -> String {
    match &w.label {
        Some(label) => format!(
            "- from {} to {}, labelled {label}",
            end_said(&w.from),
            end_said(&w.to)
        ),
        None => format!("- from {} to {}", end_said(&w.from), end_said(&w.to)),
    }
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

/// **A wire end as an object's card writes it**: a pass's end as gate, a
/// step by its name.
fn card_end(end: &str) -> &str {
    if end == TURN_IN || end == TURN_ENDS {
        "gate"
    } else {
        end
    }
}

/// **The ends a step's wires give it** (the Planner's note of 2026-12-08:
/// "the derived ends from wires go to child 7"): the from-end of the first
/// wire into it and the to-end of the first wire out of it, in the order
/// they were drawn, for the end its card leaves empty; every other wire is
/// named, since an object's card holds one end each way.
pub fn ends_by_wires(name: &str, card: &Card, wires: &[Wire]) -> String {
    let into: Vec<&str> = wires
        .iter()
        .filter(|w| w.to == name)
        .map(|w| card_end(&w.from))
        .collect();
    let out: Vec<&str> = wires
        .iter()
        .filter(|w| w.from == name)
        .map(|w| card_end(&w.to))
        .collect();
    let from = if card.from.is_empty() {
        into.first().copied()
    } else {
        Some(card.from.as_str())
    };
    let to = if card.to.is_empty() {
        out.first().copied()
    } else {
        Some(card.to.as_str())
    };
    let said = |end: Option<&str>, way: &str| match end {
        Some(end) => end.to_owned(),
        None => format!("(no wire {way} it yet)"),
    };
    let mut text = format!(
        "{ENDS_BY_WIRES_SAID} from {} to {}.",
        said(from, "into"),
        said(to, "out of")
    );
    if into.len() > 1 || out.len() > 1 {
        let _ = write!(
            text,
            " Its wires in: {}; out: {}.",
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
/// drew, then the steps drawn and coded, each group by name.
pub fn work_list(
    steps: &[crate::store::loop_sketch::Sketch],
    objects: &[crate::store::loop_object::ObjectCode],
) -> Vec<String> {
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
        lines.push((0, format!("- {}: {state}; write its Python pair.", k.name)));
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
                if differences.is_empty() {
                    (3, format!("- {}: {DRAWN_AND_CODED}.", o.name))
                } else {
                    (
                        1,
                        format!(
                            "- {}: {CODE_SAYS_OTHERWISE}: {}",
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
