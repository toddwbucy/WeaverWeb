//! conforms: web-the-loop-tab-opens-the-agents-loop-page-in-its-grid
//! conforms: web-a-drawn-card-changes-on-its-contract-card
//! conforms: web-the-loop-page-writes-the-loop-by-assemble-alone
//! conforms: web-an-object-is-selected-by-its-query-member
//! conforms: web-build-holds-the-loops-three-verbs-in-order
//! conforms: web-a-side-column-folds-to-its-rail-and-resizes-by-its-gap
//! conforms: web-each-step-shows-its-state-against-code-in-words
//! conforms: web-code-no-step-drew-stands-in-the-lane
//! conforms: web-an-empty-board-says-how-to-build-the-first-loop
//! conforms: web-one-contract-card-holds-a-pieces-facts
//! conforms: web-a-fixed-piece-carries-no-move-form
//! conforms: web-the-harness-card-stands-with-nothing-selected
//! conforms: web-a-steps-turn-stands-on-its-contract-card
//!
//! **The Loop page in its grid** (Spec 6.3, act J2; the design system's
//! `LoopPage` and `Board`): `GET /agents/{agent}/loop`, for every person
//! holding a grant on the agent, read as every reading page is
//! (`reading::readable`: the identity parsed first, no grant answered
//! exactly as an unknown agent). Reads are not audited.
//!
//! - **The head**: the agent's name, the maintenance mark from the register
//!   row's load state, the tuple's chips, and Run end to end drawn disabled
//!   with its reason.
//! - **The left column** (the unified design's LoopWide, 2026-12-04): the
//!   pieces; Build, the loop's three verbs in their order, Assemble for a
//!   person holding `operator` in the board's order, Apply (today's Install
//!   of the saved head, `loop_install`) and Reload (today's reload route),
//!   each offered or disabled with its reason as on today's panes; the
//!   system prompt's box and the save points (`surfaces::prompt_box`),
//!   loaded through htmx from their own address; and the
//!   deployment record as Confirm locked it, for a person holding the admin
//!   grant, as the setup pages are.
//! - **The board**, laid out by `surfaces::loop_board` and drawn by the
//!   server as SVG: the objects of the assembly that made the saved head,
//!   in calling order, then each saved object it does not name (act J3,
//!   child 3), each a link that selects it.
//!   **Drawing against code** (the board as the business process, child
//!   5): each step in one of four states, its words beside its mark: drawn,
//!   no code yet; drawn and coded; coded, but the code says otherwise, each
//!   difference named in Contract; and code no step drew, in the lane at the
//!   board's edge with a hold mark, never removed.
//! - **Contract** (Todd's walk of 2026-12-07, named Contract since the
//!   operator's walk 3 of 2026-12-08): with nothing selected the
//!   harness's card and the objects list under it, and otherwise, under a link back to the list, the card of
//!   the object the query member `object` names, where it is one of the board's, or of
//!   the platform part the member `part` names, one Contract card holding
//!   its contracts and then its facts beside where each is read from
//!   (`surfaces::loop_parts`), and no move form; with no loop saved, the frame
//!   is empty and says how to build the first loop, and that no loop was
//!   installed from Weaver Web where no install record stands. A
//!   drawn card (act J3, child 1), a card declared before any Python, is a
//!   row of the board and of the table, dashed and marked no code yet; its
//!   panel shows its card and, for a person holding `operator`, the form
//!   that saves its next version. With nothing selected, the panel offers
//!   that person the form that draws a new one. Each form posts to
//!   `loop_sketch::SKETCHES_PATH`. Where the switch is on, for a person
//!   holding `operator` and the admin grant, a selected item's panel saves
//!   Claude Code's drafts as it with its card, and an object's runs its
//!   latest version's Test (act J3, child 3).
//! - **A step's turn** on its Contract card (act J5; the operator's walk 3
//!   of 2026-12-08, where the One turn box under the board left): the
//!   selected item's legs between the turn's opening and close.
//! - **The Claude column** (act J4; LoopWide), at full height on a wide
//!   screen and the bottom strip on a narrower one: two tabs, Claude Code
//!   and Talk to the agent, each a link carrying the query member `strip`,
//!   so a tab is chosen with no script. Claude Code's tab says its rule
//!   under its title and carries the selection as a chip whose removal is
//!   a plain link; Talk to the agent's is marked apart, the gate's symbol
//!   and "through the gate" on its tab and a band saying it edits nothing. Claude Code's tab, where the switch is on and
//!   for a person holding the admin grant, holds the composer and the two
//!   rows its answers land in, each form posting to Claude Code's own
//!   routes (`claude_code_pages`) through the one ask core, the composer
//!   tied to the selected object's card (act J3, child 3); for anyone
//!   else it says why it holds no form. Talk to the agent's tab (act J4,
//!   child 2) is the test prompt through the gate: where the person's
//!   grants carry `turn` and gate-con is connected, the turn's composer,
//!   posting to the reading surface's own turn route, its answer drawn in
//!   the tab's row; else why not.
//!
//! **Assemble alone writes the loop here**: the page's other forms are
//! Apply, which lays the saved head on the appliance, Reload, the strip's
//! asks, a turn, the name box, the plain form that places a step, a drawn
//! card's next version, and an object's Test and the drafts'
//! save, none of which writes the loop; no form posts the loop's text.
//! Today's panes, where the wire file and Read back stand, are one plain
//! link away at `loop_page::PANES_PATH`.

use super::claude_conversation::{ConversationView, Entry};
use askama::Template;
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Response};

use crate::store::Store;
use crate::store::loop_diagram::{STATE, TEE, end_said};
use crate::store::loop_object::{ASKS, Card, LoopObject};
use crate::store::loop_sketch::Sketch;
use crate::store::tuple::Confirmed;
use crate::surfaces::loop_board::{
    Against, Board, DRAWN_NO_CODE, Made, NO_CODE_YET, NONE_SAVED, Placed, Platform, SAVED_AS_TEXT,
    Sketched, WireEnds, against_said, draw_wires, lay_out_with, say_not_installed, select_href,
    symbol_said, wire_href,
};
use crate::surfaces::loop_details;
use crate::surfaces::loop_diagram::FROM_TURN_IN;
use crate::surfaces::loop_page::{ReloadView, reload_view, tested_said};
use crate::surfaces::loop_parts::{self, PartLinks, PartPanel, part_of};
use crate::surfaces::loop_template;
use crate::surfaces::reading::{Seams, fault, live_ceiling, not_found, readable, when};
use crate::surfaces::setup::{RailStep, loop_rail};
use crate::surfaces::step_contracts::{self, CodeAgainst, Laid, StepCard, WireCard};

/// Why Run end to end is drawn disabled.
pub const RUN_NOT_YET: &str = "Run end to end comes to this page in a later act.";
/// **The system prompt box's line** (Spec 6.3, 6.4, 7.5): the box and the
/// save points stand on the Prepare state page, which the line links.
/// loaded the box in its place.
pub const PROMPT_LINK: &str = "The system prompt and the save points are on the Prepare state page";
/// **The system prompt as State's panel says it**: read in the box.
pub const PROMPT_IN_THE_BOX: &str =
    "read in the Prepare state page's System prompt box, from the agent";
/// What Claude Code's tab says where the switch is off.
pub const STRIP_OFF: &str = "Claude Code is off on this server: its config sets claude_code off. The config is the switch, read at the server's start; no page changes it.";
/// Why Talk to the agent's tab holds no composer: the agent's gate-con is
/// not made yet, in the agent page's words.
pub const TALK_NO_GATE: &str = "No turn: gate-con is created at the loop's install.";
/// Why: the person's grants on the agent carry no `turn`.
pub const TALK_NOT_CARRIED: &str =
    "Talk to the agent is for a person whose roles carry turn on this agent.";
/// Why: gate-con is not connected.
pub const TALK_NOT_CONNECTED: &str =
    "No turn: gate-con is not connected, so the agent takes no turn now.";
/// **The shared-conversation note** (Spec 2.13), where more than one
/// enabled person holds `turn` on the agent, in the agent page's words.
pub const TALK_SHARED: &str = "More than one person holds turn on this agent: your turns interleave with theirs in the agent's one conversation, and each of you reads the other's.";

/// **Why Talk to the agent's tab holds no composer**, or `None` where it
/// holds one, in the agent page's order (Spec 2.13): an agent whose
/// gate-con is not made yet, then grants carrying no `turn`, then gate-con
/// not connected. Presentation alone: the turn's route checks everything
/// again.
pub(crate) fn talk_said(admin_alone: bool, carried: bool, connected: bool) -> Option<&'static str> {
    if admin_alone {
        Some(TALK_NO_GATE)
    } else if !carried {
        Some(TALK_NOT_CARRIED)
    } else if !connected {
        Some(TALK_NOT_CONNECTED)
    } else {
        None
    }
}

/// What the page knows of the agent's turns, for Talk to the agent's tab.
struct Turns {
    admin_alone: bool,
    carried: bool,
    connected: bool,
    shared: bool,
    /// The page's wait for an answer, the silence bound, in seconds.
    wait: u64,
}
/// The deployment record for a person without the admin grant.
pub const RECORD_NOT_ADMIN: &str = "The deployment record is for a person holding the admin grant.";
/// The deployment record where no tuple is confirmed.
pub const RECORD_NONE: &str = "No deployment tuple is confirmed for this agent.";
/// The panel where no object is selected.
pub const PANEL_NONE: &str =
    "Select an object on the board or in the table to see its legs, hash, test and Python.";
/// The panel where the query names no object of the board.
pub const PANEL_NOT_ON_BOARD: &str = "No object on this board has that identity.";
/// **What a drawn card's next version says** on its Contract card, for a
/// person holding `operator` (#384, round 2): its symbol and its legs change,
/// and its name never does.
pub const NEXT_VERSION_SAID: &str = "Its symbol and its legs, each save its next version. Its name stays: a wrong name is a removal and a new step, which Undo brings back. Its ends are its wires.";
/// **What the plain form that places a step says** (#384, round 2), shown
/// only where no script runs.
pub const PLACE_SAID: &str = "With no script, a step is placed by its name and its symbol: it takes its row on the board, dashed, with no code yet, and its ends are its wires.";
/// What a drawn card's panel says of its code.
/// **Why a drawn card's panel offers no drafts' save** where its card is
/// not yet an object's (CodeRabbit on #370): its ends or legs are not drawn.
pub const SAVE_DRAFT_CARD_INCOMPLETE: &str = "Its card is not complete as an object's, so no draft is saved as its object yet. Its ends are its flow wires', the wire into it and the wire out of it. It lacks:";
/// **Why a panel offers no drafts' save** where its card, its ends taken
/// from its wires, is complete and still fails a rule (CodeRabbit on #384,
/// round 4): a step named for a fixed piece, or a card too long once its
/// wires fill it; the rule's sentence follows.
pub const SAVE_DRAFT_REFUSED: &str =
    "No draft is saved as this object while its card stands as it does:";

/// **What a step's panel says where its card draws no ask yet** (the
/// Planner's headless drive of 2026-12-08): placed and wired first, its
/// asks drawn in its next version.
pub const NO_ASKS_SAID: &str =
    "No asks drawn yet: add its legs in its next version, before Claude Code writes its Python.";
pub const SKETCH_NO_CODE: &str = "No code yet: this card was drawn before any Python. Its object is saved from Claude Code's drafts under its name.";
/// **Why a panel holds no draft's save** where the switch is on (act J3,
/// child 3): the save reads Claude Code's drafts, an ask of the admin's,
/// and writes the object, a save of the operator's.
pub const SAVE_DRAFT_NEEDS: &str = "Saving Claude Code's drafts as this object is for a person holding operator on the agent and the admin grant.";
/// What a draft's save says, above its one field.
pub const SAVE_DRAFT_SAID: &str = "Saves the drafts folder's pair, name.py and test_name.py, as this object's next version with the card shown here. Naming the run that wrote them records the prompt it ran under.";
/// **Build's reasons** (Todd's walk of 2026-12-04): a disabled verb keeps
/// its reason in one short line, and what the verb does is the operator's
/// documentation, `README.md`. Assemble not offered: no `operator`.
pub const ASSEMBLE_NOT_OPERATOR: &str = "Needs operator on this agent.";
/// Assemble not offered: no object stands on the board.
pub const ASSEMBLE_NO_OBJECT: &str = "No object is saved yet.";
/// Assemble not offered: no object's latest version has passed its test
/// with a card Assemble takes.
pub const ASSEMBLE_NONE_PASSED: &str = "No object has passed its test.";
/// The longest a reason in Build may be, so it holds one line in the left
/// column at its floor.
pub const WHY_MOST: usize = 36;

/// **A verb's reason as Build says it**: the short line for each reason
/// today's panes give in full, which the page's Apply and Reload share.
pub fn short_why(reason: &'static str) -> &'static str {
    use super::loop_install as install;
    use super::loop_page as page;
    match reason {
        r if r == install::INSTALL_NOT_GRANTED => "Your grants lack install-loop.",
        r if r == install::NOTHING_SAVED => "No version is saved yet.",
        r if r == install::NOT_CONNECTED || r == page::RELOAD_NOT_CONNECTED => {
            "admin-con is not connected."
        }
        r if r == install::NOT_HERE_YET => "Not here yet on this agent.",
        r if r == install::INSTALL_NOT_CEILING => "The ceiling lacks install-loop.",
        r if r == page::RELOAD_NOT_OPERATOR => ASSEMBLE_NOT_OPERATOR,
        r if r == page::RELOAD_NOT_GRANTED => "Your grants lack unload and load.",
        r if r == page::RELOAD_NOT_CEILING => "The ceiling lacks unload and load.",
        r => r,
    }
}
/// **The Claude Code tab's rule** (the unified design's LoopWide).
pub const CLAUDE_RULES: &str =
    "Edits this loop's files. Changes reach the agent only through Assemble, Apply and Reload.";
/// **The flow symbols the form offers**: each card word and its words.
const SYMBOLS: [(&str, &str); 3] = [
    ("process", "process"),
    ("decision", "decision, a branch inside its Python"),
    ("in_out", "in or out"),
];
/// **The form that saves a drawn card's next version** on its Contract
/// card (#384, round 2): its symbol and its legs, its name fixed, its
/// written ends carried as they stand, since its ends are its wires and no
/// field writes them.
struct DrawForm {
    name: String,
    symbol: &'static str,
    from: String,
    to: String,
    legs: String,
    version: i32,
}

impl DrawForm {
    fn of(sketch: &Sketch) -> DrawForm {
        DrawForm {
            name: sketch.name.clone(),
            symbol: sketch.card.symbol.word(),
            from: sketch.card.from.clone(),
            to: sketch.card.to.clone(),
            legs: legs_said(&sketch.card).join("\n"),
            version: sketch.version,
        }
    }
}

/// A card's legs as the form writes them, one a line.
fn legs_said(card: &Card) -> Vec<String> {
    card.legs
        .iter()
        .map(|l| {
            format!(
                "{} | {} | {} | {} | {}",
                l.when, l.verb, l.noun, l.ask, l.keeps
            )
        })
        .collect()
}

/// **A drawn card's panel**: its card, and the form for its next version
/// where the person holds `operator`.
struct SketchPanel {
    name: String,
    symbol: &'static str,
    sketch_id: String,
    version: i32,
    /// Its ends in words, an end left to its wires said so.
    ends: String,
    legs: Vec<String>,
    /// Its state against the drawing: no code yet, or no asks nor code.
    state: &'static str,
    saved: String,
    /// The draft's save as its first object, version 0, as a panel's
    /// stands.
    save: Option<SaveDraft>,
    save_said: Option<&'static str>,
    /// **What its card lacks to take a draft**, its empty ends taken from
    /// its wires (CodeRabbit on #384, round 3), or the rule it fails
    /// (round 4), each said under the line.
    lacks: Vec<String>,
}

/// One row of the objects table.
struct ObjectRow {
    name: String,
    href: String,
    symbol: &'static str,
    asks: String,
    test: &'static str,
    test_class: &'static str,
    /// A saved object the head's assembly does not name.
    loose: bool,
    /// **Its state against the drawing** in words (child 5).
    state: &'static str,
}

/// **The selected object's panel**: its legs, its hash, its test and its
/// Python, and the version 1 mark where its card is written for version 1
/// of the loop contract, as the objects pane marks it.
struct Panel {
    name: String,
    symbol: &'static str,
    object_id: String,
    version: i32,
    from: String,
    to: String,
    legs: Vec<String>,
    sha256: String,
    tested: String,
    python: String,
    /// Version 1's or version 3's mark (`loop_page::version_mark`).
    version_mark: Option<&'static str>,
    /// Whether the head's assembly names it (act J3, child 3).
    assembled: bool,
    /// **Its state against the drawing** in words, with each way the code
    /// says otherwise than the drawn step (child 5).
    state: &'static str,
    differences: Vec<String>,
    /// Whether no step drew it, which says how to draw one.
    no_step: bool,
    /// Its latest version and that version's test, where a later version
    /// than the one drawn was saved since the assembly.
    newer: Option<String>,
    /// Where its latest version's test is run, where the switch is on for
    /// a person holding operator and the admin grant.
    test_href: Option<String>,
    /// The draft's save, as [`test_href`](Panel::test_href) stands.
    save: Option<SaveDraft>,
    /// Why no save stands, where the switch is on.
    save_said: Option<&'static str>,
    /// The rule its latest card fails, where it fails one (CodeRabbit on
    /// #384, round 4), said under the line.
    lacks: Vec<String>,
}

/// **A drafts' save offered, or why not** (CodeRabbit on #384, round 4):
/// the one reader of a card at the offer, as the save reads it
/// ([`crate::store::loop_object::draft_held`]), its ends already taken
/// from its wires where it leaves them empty. `None` where the switch or
/// the grants hold no save.
fn offered(
    drafts: bool,
    name: &str,
    card: &Card,
    filled: &Card,
    version: i32,
    save_said: Option<&'static str>,
) -> (Option<SaveDraft>, Option<&'static str>, Vec<String>) {
    use crate::store::loop_object::{DraftHeld, draft_held};
    if !drafts {
        return (None, save_said, Vec::new());
    }
    match draft_held(name, card, filled) {
        DraftHeld::Takes => (Some(SaveDraft::of(name, card, version)), None, Vec::new()),
        DraftHeld::Lacks(lacks) => (
            None,
            Some(SAVE_DRAFT_CARD_INCOMPLETE),
            lacks.into_iter().map(str::to_owned).collect(),
        ),
        DraftHeld::Refused(said) => (None, Some(SAVE_DRAFT_REFUSED), vec![said]),
    }
}

/// **The save of Claude Code's drafts as the selected object** (act J3,
/// child 3): the card it saves with, the selected object's latest or the
/// drawn card's, and the version read, its head's or 0 for a name no
/// object bears. A plain form to `POST /agents/{agent}/loop/objects`.
struct SaveDraft {
    name: String,
    symbol: &'static str,
    from: String,
    to: String,
    legs: String,
    version: i32,
}

impl SaveDraft {
    fn of(name: &str, card: &Card, version: i32) -> SaveDraft {
        SaveDraft {
            name: name.to_owned(),
            symbol: card.symbol.word(),
            from: card.from.clone(),
            to: card.to.clone(),
            legs: legs_said(card).join("\n"),
            version,
        }
    }
}

/// **Build's Assemble** (act J3, child 3; Todd's walk of 2026-12-04): the
/// loop's head version read and the names in the board's order whose
/// latest version passed, space-separated, both hidden: the button alone.
struct AssembleView {
    version: i32,
    order: String,
}

/// **The strip's tie to the selection** (act J3, child 3): the selected
/// object's or drawn card's name and its card's text, carried by the
/// composer and sent with the message.
struct Tie {
    name: String,
    card: String,
    /// **A piece of the platform** (Todd's walk of main, 2026-12-08, item
    /// 4): the send names it alone, and the server carries its contract
    /// card.
    part: bool,
    /// The chip's word: an object, or a drawn card.
    kind: &'static str,
    /// The chip's removal: the page's address with no selection, so it
    /// needs no script.
    clear: String,
}

#[derive(Template)]
#[template(path = "agent_board.html")]
struct GridPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    label: String,
    roles: String,
    steps: Vec<RailStep>,
    mark: String,
    mark_class: &'static str,
    /// **The two connectors as status marks in the head** (the look of
    /// 2026-12-07): each its name and its word, in the agent page's hues,
    /// read once with the page as the gate's panel reads them.
    planes: Vec<crate::surfaces::reading::PlaneView>,
    chips: Vec<String>,
    reload: ReloadView,
    run_why: &'static str,
    record: Vec<(&'static str, String)>,
    record_said: &'static str,
    prompt_said: &'static str,
    board: Board,
    board_aria: String,
    strip: Strip,
    rows: Vec<ObjectRow>,
    objects_said: String,
    panel: Option<Panel>,
    panel_said: &'static str,
    sketch_panel: Option<SketchPanel>,
    /// **The selected drawn card's next version**, on its Contract card,
    /// where the person holds `operator`.
    draw: Option<DrawForm>,
    next_version_said: &'static str,
    place_said: &'static str,
    sketch_no_code: &'static str,
    /// What a step's panel says with no asks drawn, and what Contract says
    /// of code no step drew.
    no_asks_said: &'static str,
    no_step_said: &'static str,
    /// **A step's turn** (act J5, on the step's Contract card since the
    /// operator's walk 3 of 2026-12-08), and its rows' words; none with
    /// nothing selected.
    template: Option<loop_template::Template>,
    template_opens: &'static str,
    template_closes: &'static str,
    template_said: &'static str,
    save_draft_said: &'static str,
    assemble: Option<AssembleView>,
    /// Why each of Build's verbs is not offered, in one short line.
    assemble_why: &'static str,
    install_why: &'static str,
    reload_why: &'static str,
    /// **Apply** (the unified design's Build pane): today's Install, the
    /// saved head laid on the appliance, offered or disabled with its
    /// reason as today's Install pane is.
    install: super::loop_install::AskView,
    install_loop: String,
    /// The Claude Code tab's rule, under its title.
    claude_rules: &'static str,
    /// **The columns as this browser keeps them** (child 3): the folds'
    /// classes on the grid, the page a fold or open form goes back to, and
    /// each rail's count, Build's verbs offered and the board's objects.
    columns_class: String,
    back: String,
    left_count: usize,
    objects_count: usize,
    /// **Something is selected**, found or not: Contract shows its card, or
    /// the note that the board holds no such thing, under the way back to
    /// the objects list, and not the list.
    picked_any: bool,
    /// The way back to the objects list: the page with no selection, the
    /// strip's tab kept.
    all_href: String,
    /// **The script's hooks on the board**, a person holding `operator`'s
    /// alone: where a move is sent, and the page's own address, from which
    /// the script re-reads the board after a move. Presentation alone: the
    /// move checks the grant again.
    place_href: Option<String>,
    /// **The drawing's three writes**, for the script's editor (child 4):
    /// where a wire is added, a step or a wire removed, and the person's
    /// last act undone; each a plain form in Contract too.
    wires_href: String,
    remove_href: String,
    undo_href: String,
    page_href: String,
    /// **Claude Code's standing proposal** (child 7), its acts an
    /// operator's alone.
    proposal: Option<ProposalView>,
    /// **Claude Code's latest proposal refused**, in words (the operator's
    /// walk of 2026-12-10, item 8), none where a later one was kept.
    proposal_refused: Option<RefusedBar>,
    symbols: &'static [(&'static str, &'static str)],
    asks: String,
    /// **The platform parts' links on the board** (Todd's walk of
    /// 2026-12-04): each a plain link carrying the query member `part`.
    parts: PartLinks,
    /// The selected part's panel, where the query names one.
    part_panel: Option<PartPanel>,
    /// **The harness's card with nothing selected** (the operator's walk 3
    /// of 2026-12-08): the board stands for the harness, so its card is
    /// Contract's first, the objects list under it.
    harness_card: Option<PartPanel>,
    /// **Details** (the operator's walk 3 of 2026-12-08): a saved object's
    /// script, or the tee's and state's election as declared, read only;
    /// neither where the selection has nothing to set, and the column then
    /// stands folded to its rail, saying so.
    details_script: Option<loop_details::Script>,
    details_election: Option<loop_details::Election>,
    details_empty: bool,
    nothing_to_set: &'static str,
    under_decision: &'static str,
    decision_whose: &'static str,
    /// **The selected step's wires and its removal** (child 3).
    wiring: Option<Wiring>,
    /// **The selected step's Contract card** (child 6): its name and each
    /// ask with the contract behind it, what Weaver Web checked and what
    /// it cannot know; above the step's own card.
    step_card: Option<(String, StepCard)>,
    /// **The selected wire's Contract card** (child 6).
    wire_panel: Option<WireCard>,
    /// **The selected wire's ends changed** (child 3), an operator's form.
    wire_change: Option<WireChange>,
    /// **The tee's wire to state drawn** from its card (child 3), where
    /// none stands, for an operator.
    tee_wire: bool,
    /// Whether the tee's one wire stands, marked on its port.
    tee_wired: bool,
    /// **The drawing's latest acts**, what, by whom and when, newest first.
    history: Vec<(String, String, String)>,
    /// Whether the person may undo: a person holding `operator`.
    undo: bool,
}

/// **The drawing's records as the page reads them** (child 3).
struct Drawing {
    wires: Vec<crate::store::loop_diagram::Wire>,
    /// Each wire removed, its number and its ends (child 3).
    removed_wires: Vec<(i32, String, String)>,
    removed: Vec<String>,
    history: Vec<crate::store::loop_diagram::Act>,
    /// **Claude Code's standing proposal** (child 7), drawn as its own
    /// layer and never as the drawing.
    proposal: Option<crate::store::loop_proposal::Standing>,
    /// **Claude Code's latest proposal refused** (migration `0067`).
    refused: Option<crate::store::loop_proposal::RefusedProposal>,
}

/// **Claude Code's refused proposal, said beside the board** (Spec 6.3;
/// the operator's walk of 2026-12-10, item 8): whose, its turn, that none
/// of it is drawn, and why.
pub fn refused_said(refused: &crate::store::loop_proposal::RefusedProposal) -> String {
    let what = if crate::store::loop_proposal::not_read_back(&refused.said) {
        "was not read back"
    } else {
        "was refused"
    };
    format!(
        "Claude Code's proposal of turn {} {what}, so none of it is drawn: {}",
        refused.turn, refused.said
    )
}

/// **Claude Code's refused proposal as the board draws it**: the badge's
/// word and hue and the sentence. A file that was not read back is marked
/// "not read" in the hold hue, since nothing of it was judged; a file read
/// and refused is marked "refused" in the fail hue (CodeRabbit on #411,
/// round 2).
struct RefusedBar {
    badge: &'static str,
    hue: &'static str,
    said: String,
}

impl RefusedBar {
    fn of(refused: &crate::store::loop_proposal::RefusedProposal) -> Self {
        let (badge, hue) = if crate::store::loop_proposal::not_read_back(&refused.said) {
            ("not read", "hold")
        } else {
            ("refused", "fail")
        };
        RefusedBar {
            badge,
            hue,
            said: refused_said(refused),
        }
    }
}

/// **Claude Code's proposal in words, beside the board** (child 7): whose
/// it is and its turn, each piece not yet accepted, and the three acts, as
/// plain forms for a person holding `operator` alone.
struct ProposalView {
    proposal_id: String,
    label: String,
    action: String,
    operator: bool,
    pieces: Vec<(String, String)>,
    /// What was left out of it when it was kept (migration `0067`).
    said: Option<String>,
}

impl ProposalView {
    fn of(
        standing: &crate::store::loop_proposal::Standing,
        page_href: &str,
        operator: bool,
    ) -> ProposalView {
        use crate::store::loop_proposal::Piece;
        let mut pieces = Vec::new();
        for s in &standing.proposed.steps {
            if !standing.accepted_steps.contains(&s.name) {
                pieces.push((
                    Piece::Step(s.name.clone()).word(),
                    format!("the step {}, a {}", s.name, symbol_said(s.symbol())),
                ));
            }
        }
        for (i, w) in standing.proposed.wires.iter().enumerate() {
            if !standing.accepted_wires.contains(&(i + 1)) {
                pieces.push((
                    Piece::Wire(i + 1).word(),
                    format!(
                        "wire {}, from {} to {}{}",
                        i + 1,
                        end_said(&w.from),
                        end_said(&w.to),
                        w.label
                            .as_deref()
                            .map(|l| format!(", labelled {l}"))
                            .unwrap_or_default()
                    ),
                ));
            }
        }
        ProposalView {
            proposal_id: standing.proposal_id.clone(),
            label: crate::surfaces::loop_board::proposed_by(standing.turn),
            action: format!("{page_href}/proposal"),
            operator,
            pieces,
            said: standing.said.clone(),
        }
    }
}

/// The most acts of the drawing's history Contract lists.
const HISTORY_MOST: i64 = 10;

/// **A selected step's wiring**: its name, whether it was removed, its
/// wires, the ends a wire from it may go to, and whether the person may
/// write.
struct Wiring {
    name: String,
    removed: bool,
    wires: Vec<WireRow>,
    /// **Its wires removed**, each by its number, kept and undrawn (the
    /// board as the harness, child 3).
    removed_wires: Vec<String>,
    to: Vec<(String, String)>,
    /// The ends a wire to it may come from: turn in, state, a step.
    from: Vec<(String, String)>,
    operator: bool,
}

/// **A changed end's form** (child 3): the wire it replaces, the ends it
/// may take, its ends and label as they stand.
struct WireChange {
    wire_id: String,
    number: i32,
    from: Vec<(String, String)>,
    to: Vec<(String, String)>,
    at_from: String,
    at_to: String,
    label: String,
}

/// One wire at a selected step, as Contract lists it.
struct WireRow {
    /// Its selection, a plain link (child 6).
    href: String,
    wire_id: String,
    /// "wire 3, from check_room to the decoder" (child 3).
    said: String,
    label: String,
    by: String,
}

/// **The maintenance mark**, from the register row's load state: an agent
/// unloaded is in maintenance, where a loop may change; a loaded one is
/// live; and a state never read is said so.
pub fn mark_said(load_state: Option<&str>) -> (&'static str, String) {
    match load_state {
        Some("unloaded") => (" hold", "in maintenance: unloaded".to_owned()),
        Some(state) => (" ok", format!("live: {state}")),
        None => ("", "load state not read".to_owned()),
    }
}

/// The first twelve of a digest, as a chip says it.
fn short(sha256: &str) -> &str {
    sha256.get(..12).unwrap_or(sha256)
}

/// **The deployment record's rows**, as Confirm locked the tuple.
fn record_rows(confirmed: &Confirmed) -> Vec<(&'static str, String)> {
    let t = &confirmed.tuple;
    let model = |m: &crate::store::tuple::Model| {
        format!("{} at {}, {}", m.repository, short(&m.commit), m.choice)
    };
    vec![
        ("tuple", confirmed.tuple_id.clone()),
        ("decoder", model(&t.decoder)),
        (
            "adapter",
            t.adapter
                .as_ref()
                .map(|a| format!("{}, scale {}", model(&a.model), a.scale))
                .unwrap_or_else(|| "none".to_owned()),
        ),
        ("context length", format!("{} tokens", t.context_length)),
        ("turn context", t.turn_context.clone()),
        (
            "devices",
            if t.devices.is_empty() {
                "none".to_owned()
            } else {
                t.devices
                    .iter()
                    .map(|d| format!("card {d}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ),
        (
            "confirmed",
            format!(
                "{} by {}",
                when(confirmed.confirmed_at),
                confirmed.confirmed_by
            ),
        ),
    ]
}

/// **The tuple's chips**: the deployment tuple's members where the record
/// is shown, then the loop file's digest.
fn chips(confirmed: Option<&Confirmed>, head: Option<&str>) -> Vec<String> {
    let mut chips = Vec::new();
    if let Some(c) = confirmed {
        chips.push(c.tuple.decoder.choice.clone());
        chips.push(match &c.tuple.adapter {
            Some(a) => format!("adapter {}", a.model.choice),
            None => "adapter none".to_owned(),
        });
        chips.push(format!("context {}", c.tuple.context_length));
    }
    chips.push(match head {
        Some(sha256) => format!("loop file sha256 {}", short(sha256)),
        None => "no loop saved".to_owned(),
    });
    chips
}

/// **The bottom strip** (Spec 6.3, act J4): its two tabs, each a link to
/// this page with the query member `strip`, the selected object kept, and
/// what Claude Code's tab holds.
struct Strip {
    /// Talk to the agent's tab is the one shown, else Claude Code's.
    talk: bool,
    claude_href: String,
    talk_href: String,
    /// Why Claude Code's tab holds no form, where it holds none.
    said: Option<&'static str>,
    /// Why Talk to the agent's tab holds no composer, where it holds none.
    talk_said: Option<&'static str>,
    /// The shared-conversation note, beside the composer where it stands.
    shared: Option<&'static str>,
    wait: u64,
    /// The composer's tie to the selection, where the composer stands.
    tie: Option<Tie>,
    /// **The agent's conversation with Claude Code** (child 5c), drawn
    /// from the store where the switch is on.
    conversation: ConversationView,
    /// Whether the person writes to it: the admin grant.
    writes: bool,
    /// The line a reader without the admin grant reads under the log.
    read_only: &'static str,
    no_turn: &'static str,
    earlier_said: &'static str,
    /// The composer's message field, rendered.
    composer: String,
    /// The development line's post, made by the column's load.
    mode: &'static str,
}

impl Strip {
    /// The strip for this page: `on` the switch, `admin` whether the person
    /// holds the admin grant, `turns` what the page knows of the agent's
    /// turns, `query` the page's own.
    fn of(
        page: &str,
        query: Option<&str>,
        on: bool,
        admin: bool,
        turns: &Turns,
        tie: Option<Tie>,
        conversation: ConversationView,
    ) -> Strip {
        let talk_said = talk_said(turns.admin_alone, turns.carried, turns.connected);
        // The selection kept: a part where the query names one, else an
        // object.
        let kept = match part_of(query) {
            Some(part) => Some(format!("part={part}")),
            None => match wire_of(query) {
                Some(id) => Some(format!("wire={id}")),
                None => selected_of(query).map(|id| format!("object={id}")),
            },
        };
        let claude_href = match &kept {
            Some(member) => format!("{page}?{member}#strip"),
            None => format!("{page}#strip"),
        };
        let talk_href = match &kept {
            Some(member) => format!("{page}?strip=talk&{member}#strip"),
            None => format!("{page}?strip=talk#strip"),
        };
        Strip {
            talk: tab_of(query) == Some("talk"),
            claude_href,
            talk_href,
            said: (!on).then_some(STRIP_OFF),
            shared: (talk_said.is_none() && turns.shared).then_some(TALK_SHARED),
            talk_said,
            wait: turns.wait,
            tie: if on && admin { tie } else { None },
            conversation,
            writes: on && admin,
            read_only: super::claude_conversation::READ_ONLY,
            no_turn: super::claude_conversation::NO_TURN_YET,
            earlier_said: super::claude_conversation::EARLIER,
            composer: super::claude_conversation::Composer::field(false),
            mode: super::claude_conversation::MODE,
        }
    }
}

/// The tab the query's `strip` member names, if any.
fn tab_of(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|member| member.strip_prefix("strip="))
}

/// The `ob-` identity the query's `object` member names, if any.
fn selected_of(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|member| member.strip_prefix("object="))
        .filter(|id| !id.is_empty())
}

/// The `bw-` identity the query's `wire` member names, if any (child 6).
fn wire_of(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|member| member.strip_prefix("wire="))
        .filter(|id| !id.is_empty())
}

/// **The Loop page in its grid** for one agent.
pub(crate) async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<String>,
) -> Response {
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let (admin, chrome, granted) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, &agent).await,
        store.verbs_on(&session.person_id, &id).await,
    ) {
        (Ok(admin), Ok(chrome), Ok(granted)) => (admin, chrome, granted),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return fault(e),
    };
    // **The head and the assembly that made it**: its objects in calling
    // order, each with whether a test passed against its own files.
    let read = async {
        let head = store.loop_head(&id).await?;
        let made = match &head {
            Some(h) => store.assembled_from(&id, &h.sha256).await?,
            None => None,
        };
        let mut objects: Vec<(LoopObject, bool, String)> = Vec::new();
        for (object_id, _, _) in made.iter().flatten() {
            let Some(object) = store.object_version(&id, object_id).await? else {
                anyhow::bail!("an assembly names an object version the agent does not have");
            };
            let (last, passed) = store.object_tested(object_id).await?;
            let tested = tested_said(last.as_ref(), passed.as_ref());
            objects.push((object, passed.is_some(), tested));
        }
        let (setup, confirmed) = if admin {
            // The rail shows the setup as it stands now; the record is the
            // confirmed setup's, which an open `replace box` setup begun
            // since does not hide.
            let setup = store.setup_of_agent(id.as_str()).await?;
            let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
                Some(s) => store.deployment_tuple(&s.setup_id).await?,
                None => None,
            };
            (setup, confirmed)
        } else {
            (None, None)
        };
        let made = match (&head, &made) {
            (_, Some(_)) => Made::Assembled,
            (Some(_), None) => Made::Text,
            (None, None) => Made::Unsaved,
        };
        let sketches = store.sketch_heads(&id).await?;
        // **The steps drawn and standing**, an object of the name saved or
        // not (child 5): what each object's code is held against.
        let steps = store.drawn_steps(&id).await?;
        // **Whether Weaver Web installed any loop** on this agent, which
        // says what the empty frame may claim.
        // The latest install's digest, which the step's Contract card holds
        // the head against (child 6).
        let laid = store
            .loop_installs(&id)
            .await?
            .last()
            .map(|r| r.sha256.clone());
        // **The steps' places and the fixtures'** (child 8), read apart.
        let places = (store.places(&id).await?, store.fixture_places(&id).await?);
        // **The drawing's records** (the board as the business process,
        // child 3): the wires standing, the steps removed and the latest
        // acts.
        let drawing = Drawing {
            wires: store.wires(&id).await?,
            removed_wires: store.removed_wires(&id).await?,
            removed: store.removed_steps(&id).await?,
            history: store.history(&id, HISTORY_MOST).await?,
            proposal: store.standing_proposal(&id).await?,
            refused: store.latest_proposal_refused(&id).await?,
        };
        // **Every object at its head** with its test (act J3, child 3):
        // the version a save reads and Assemble takes.
        let mut heads: Vec<(LoopObject, bool, String)> = Vec::new();
        for object in store.object_heads(&id).await? {
            let (last, passed) = store.object_tested(&object.object_id).await?;
            let tested = tested_said(last.as_ref(), passed.as_ref());
            heads.push((object, passed.is_some(), tested));
        }
        Ok::<_, anyhow::Error>((
            head, made, objects, setup, confirmed, sketches, places, heads, drawing, steps, laid,
        ))
    };
    let (head, made, objects, setup, confirmed, sketches, places, heads, drawing, steps, laid) =
        match read.await {
            Ok(read) => read,
            Err(e) => return fault(e),
        };
    let installed = laid.is_some();
    // **A drawn card whose name an object head bears is left out** of what
    // the page renders (CodeRabbit on #370), as `sketch_heads` leaves it
    // out when its own query sees the object: an object saved between the
    // two reads never stands twice in one response.
    let sketches: Vec<_> = sketches
        .into_iter()
        .filter(|k| !heads.iter().any(|(h, _, _)| h.name == k.name))
        .collect();
    // **Each object against its drawn step** (Spec 6.3, drawing against
    // code): no standing step of its name, the step removed among them, is
    // code no step drew; else the differences of its code from the step.
    let against_of = |o: &LoopObject| -> (Against, Vec<String>) {
        match steps.iter().find(|k| k.name == o.name) {
            None => (Against::NoStep, Vec::new()),
            Some(k) => {
                let differences =
                    crate::store::loop_object::differences(&o.name, &o.python, &o.card, &k.card);
                if differences.is_empty() {
                    (Against::Coded, differences)
                } else {
                    (Against::Otherwise, differences)
                }
            }
        }
    };
    let operator = roles.iter().any(|r| r == "operator");
    // **The agent's conversation with Claude Code** (child 5c), from the
    // store alone: a page's load asks weaver-claude nothing, and a page
    // showing Talk reads none of it.
    let conversation = if seams.cfg.claude_code && tab_of(query.as_deref()) != Some("talk") {
        match store.claude_transcript(&session.person_id, &id).await {
            Ok(Some(transcript)) => match ConversationView::of(&agent, transcript, admin) {
                Ok(view) => view,
                Err(e) => return fault(e),
            },
            Ok(None) => return not_found(),
            Err(e) => return fault(e),
        }
    } else {
        ConversationView::default()
    };
    let reload = reload_view(operator, &granted, &row);
    // **Apply**, today's Install by the same conditions, of the saved head.
    let (install, _) = super::loop_install::views(
        &granted,
        head.is_some(),
        seams.asker.takes_loops(&id),
        &live_ceiling(&row),
    );
    let install_loop = head.as_ref().map(|h| h.loop_id.clone()).unwrap_or_default();
    let page_href = format!("/agents/{agent}/loop");
    // **A platform part selected** (Todd's walk of 2026-12-04) stands in place
    // of any object: the query names one or the other, and a part wins.
    let part = part_of(query.as_deref());
    // **A wire selected** (child 6) stands in place of any object, a part
    // winning over it.
    let wire_sel = if part.is_some() {
        None
    } else {
        wire_of(query.as_deref())
    };
    let selected = if part.is_some() || wire_sel.is_some() {
        None
    } else {
        selected_of(query.as_deref())
    };
    // **A selection keeps the strip's tab** (the review of 2026-12-04): a
    // link selecting an item, on the board and in the table, carries
    // `strip=talk` where Talk to the agent's tab is the one shown, so the
    // page it names shows the same tab.
    let pick_href = if tab_of(query.as_deref()) == Some("talk") {
        format!("{page_href}?strip=talk")
    } else {
        page_href.clone()
    };
    // **The board's objects** (act J3, child 3): the assembly's in calling
    // order, then each object it does not name at its head, by name, so a
    // drawn card's object stands on the board once saved.
    let shown: Vec<(&LoopObject, bool, &str, bool)> = objects
        .iter()
        .map(|(o, passed, tested)| (o, *passed, tested.as_str(), true))
        .chain(
            heads
                .iter()
                .filter(|(h, _, _)| !objects.iter().any(|(o, _, _)| o.name == h.name))
                .map(|(o, passed, tested)| (o, *passed, tested.as_str(), false)),
        )
        .collect();
    let head_of = |name: &str| heads.iter().find(|(h, _, _)| h.name == name);
    // **The selected object** (the review of 2026-12-04): one the board
    // draws, or the head of a name the assembly names at an older version,
    // which a save or a passed test selects. That one reads as itself, its
    // own panel, tie and template, and the board marks its name's row,
    // which stays the assembly's version in calling order.
    let picked: Option<(&LoopObject, bool, &str, bool)> = selected.and_then(|sel| {
        shown
            .iter()
            .find(|(o, _, _, _)| o.object_id == sel)
            .copied()
            .or_else(|| {
                heads
                    .iter()
                    .find(|(h, _, _)| h.object_id == sel)
                    .map(|(h, passed, tested)| (h, *passed, tested.as_str(), false))
            })
    });
    let marked = match picked {
        Some((o, _, _, _)) => shown
            .iter()
            .find(|(s, _, _, _)| s.name == o.name)
            .map(|(s, _, _, _)| s.object_id.as_str()),
        None => selected,
    };
    let on = seams.cfg.claude_code;
    let drafts = on && admin && operator;
    let save_said = (on && !drafts).then_some(SAVE_DRAFT_NEEDS);
    let placed: Vec<Placed<'_>> = shown
        .iter()
        .map(|(o, passed, _, assembled)| Placed {
            object_id: &o.object_id,
            name: &o.name,
            symbol: o.card.symbol,
            from: &o.card.from,
            to: &o.card.to,
            sha256: &o.sha256,
            passed: *passed,
            assembled: *assembled,
            against: against_of(o).0,
        })
        .collect();
    let decoder = confirmed
        .as_ref()
        .map(|c| c.tuple.decoder.choice.clone())
        .unwrap_or_else(|| "no model reported".to_owned());
    let sketched: Vec<Sketched<'_>> = sketches
        .iter()
        .map(|k| Sketched {
            sketch_id: &k.sketch_id,
            name: &k.name,
            symbol: k.card.symbol,
            from: &k.card.from,
            to: &k.card.to,
            no_asks: k.card.legs.is_empty(),
        })
        .collect();
    let spots: Vec<(&str, i32, i32)> = places
        .0
        .iter()
        .map(|p| (p.name.as_str(), p.x, p.y))
        .collect();
    let fixtures: Vec<(&str, i32, i32)> = places
        .1
        .iter()
        .map(|p| (p.name.as_str(), p.x, p.y))
        .collect();
    // **The declaration saved under the agent's name**, read once: what the
    // tee keeps on the board (child 8), and the tee's and state's panels.
    let named = store.declaration_named(&row.name).await;
    if let Err(e) = &named {
        tracing::error!(agent = %id.as_str(), "the board could not read the declaration saved under the name: {e:#}");
    }
    let keeps = loop_parts::tee_keeps(&named);
    // **What the declaration says of the fixed pieces** (the board as the
    // harness): its decoders and its adapters.
    let declared = crate::surfaces::loop_board::Declared::of(&named);
    let platform = Platform {
        fixtures: &fixtures,
        keeps: &keeps,
        declared: declared.as_ref(),
    };
    let mut board = lay_out_with(
        &placed, &sketched, &spots, &platform, made, &decoder, marked, &pick_href,
    );
    // **The saved wires drawn** (the board as the business process, child
    // 4): each wire standing whose ends are no removed step, the board
    // leaving out an end no row of it bears.
    let removed = |end: &str| drawing.removed.iter().any(|r| r == end);
    let wire_ends: Vec<WireEnds<'_>> = drawing
        .wires
        .iter()
        .filter(|w| !removed(&w.from) && !removed(&w.to))
        .map(|w| WireEnds {
            number: w.number,
            from: &w.from,
            to: &w.to,
            label: w.label.as_deref(),
            href: Some(wire_href(&pick_href, &w.wire_id)),
            selected: wire_sel == Some(w.wire_id.as_str()),
        })
        .collect();
    draw_wires(&mut board, &wire_ends);
    // **Claude Code's proposal over the drawing** (child 7), hatched and
    // labelled as its own.
    if let Some(standing) = &drawing.proposal {
        crate::surfaces::loop_board::draw_proposal(&mut board, standing);
    }
    let proposal = drawing
        .proposal
        .as_ref()
        .map(|s| ProposalView::of(s, &page_href, operator));
    let proposal_refused = drawing.refused.as_ref().map(RefusedBar::of);
    // **What Weaver Web knows of what is laid** (the Planner's note of
    // 2026-12-08): with no install record of its own, a loop saved here
    // or none, the frame says so, and never that the agent runs nothing.
    if !installed {
        say_not_installed(&mut board);
    }
    let rows: Vec<ObjectRow> = shown
        .iter()
        .map(|(o, passed, _, assembled)| {
            let mut asks: Vec<&str> = Vec::new();
            for leg in &o.card.legs {
                if !asks.contains(&leg.ask.as_str()) {
                    asks.push(&leg.ask);
                }
            }
            ObjectRow {
                name: o.name.clone(),
                href: select_href(&pick_href, &o.object_id),
                symbol: symbol_said(o.card.symbol),
                asks: asks.join(", "),
                test: if *passed { "passed" } else { "not passed" },
                test_class: if *passed { "ok" } else { "hold" },
                loose: !*assembled,
                state: against_said(Some(against_of(o).0)).0,
            }
        })
        .chain(sketches.iter().map(|k| {
            let mut asks: Vec<&str> = Vec::new();
            for leg in &k.card.legs {
                if !asks.contains(&leg.ask.as_str()) {
                    asks.push(&leg.ask);
                }
            }
            ObjectRow {
                name: k.name.clone(),
                href: select_href(&pick_href, &k.sketch_id),
                symbol: symbol_said(k.card.symbol),
                asks: asks.join(", "),
                test: NO_CODE_YET,
                test_class: "hold",
                loose: false,
                state: if k.card.legs.is_empty() {
                    crate::surfaces::loop_board::DRAWN_NO_ASKS
                } else {
                    DRAWN_NO_CODE
                },
            }
        }))
        .collect();
    let panel = picked
        .map(|(o, _, tested, assembled)| {
            // The latest version, which a save reads and a test runs.
            let (latest, _, latest_tested) = head_of(&o.name)
                .map(|(h, p, t)| (h, *p, t.as_str()))
                .unwrap_or((o, false, tested));
            (o, tested, assembled, latest, latest_tested)
        })
        .map(|(o, tested, assembled, latest, latest_tested)| {
            let (against, differences) = against_of(o);
            (
                o,
                tested,
                assembled,
                latest,
                latest_tested,
                against,
                differences,
            )
        })
        .map(
            |(o, tested, assembled, latest, latest_tested, against, differences)| {
                // **The latest card offered as the save reads it** (CodeRabbit
                // on #384, round 4): a name a step may no longer take, or a
                // card that fails a rule, offers no save and says why.
                let (save, save_said, lacks) = offered(
                    drafts,
                    &o.name,
                    &latest.card,
                    &latest.card,
                    latest.version,
                    save_said,
                );
                Panel {
                    state: against_said(Some(against)).0,
                    differences,
                    no_step: against == Against::NoStep,
                    name: o.name.clone(),
                    symbol: symbol_said(o.card.symbol),
                    object_id: o.object_id.clone(),
                    version: o.version,
                    from: o.card.from.clone(),
                    to: o.card.to.clone(),
                    legs: o
                        .card
                        .legs
                        .iter()
                        .map(|l| {
                            format!(
                                "{} | {} | {} | {} | {}",
                                l.when, l.verb, l.noun, l.ask, l.keeps
                            )
                        })
                        .collect(),
                    sha256: o.sha256.clone(),
                    tested: tested.to_string(),
                    python: o.python.clone(),
                    version_mark: super::loop_page::version_mark(&o.card),
                    assembled,
                    newer: (latest.version != o.version).then(|| {
                        format!(
                            "Version {}, saved since the loop was assembled, is its latest: {}",
                            latest.version, latest_tested
                        )
                    }),
                    test_href: drafts
                        .then(|| format!("/agents/{agent}/loop/objects/{}/test", latest.object_id)),
                    save,
                    save_said,
                    lacks,
                }
            },
        );
    let sketch = selected.and_then(|sel| sketches.iter().find(|k| k.sketch_id == sel));
    let standing_wires: Vec<crate::store::loop_diagram::Wire> = drawing
        .wires
        .iter()
        .filter(|w| !drawing.removed.iter().any(|r| *r == w.from || *r == w.to))
        .cloned()
        .collect();
    let wired_card = |k: &crate::store::loop_sketch::Sketch| {
        crate::store::loop_diagram::with_wired_ends(&k.card, &k.name, &standing_wires)
    };
    let sketch_panel = sketch.map(|k| {
        (
            k,
            offered(drafts, &k.name, &k.card, &wired_card(k), 0, save_said),
        )
    });
    let sketch_panel = sketch_panel.map(|(k, offered)| SketchPanel {
        name: k.name.clone(),
        symbol: symbol_said(k.card.symbol),
        sketch_id: k.sketch_id.clone(),
        version: k.version,
        ends: crate::surfaces::loop_board::step_ends_said(&k.card.from, &k.card.to),
        legs: legs_said(&k.card),
        state: if k.card.legs.is_empty() {
            crate::surfaces::loop_board::DRAWN_NO_ASKS
        } else {
            DRAWN_NO_CODE
        },
        saved: format!("by {}, {}", k.saved_by, when(k.saved_at)),
        // **A card that is not yet an object's** (CodeRabbit on #370): a
        // step saved on its name and symbol alone cannot take a draft as its
        // object, so the save stands only once its ends and legs are drawn,
        // and the panel says what it lacks. **An end it leaves empty is its
        // wires'** (CodeRabbit on #384, round 3): read from the wires
        // standing, never stored on the card, and read again at the save,
        // by the save's own reader (round 4).
        save: offered.0,
        save_said: offered.1,
        lacks: offered.2,
    });
    // **The selected step's Contract card** (child 6): each ask on its
    // legs with the contract behind it, what Weaver Web checks of it with
    // the result held, and what it cannot know. A drawn card has no code
    // yet; an object's code is held against its drawn step, its test said
    // as its panel says it, and the loop last asked to install against the
    // saved head.
    let laid_of = |assembled: bool| Laid {
        installed: laid.as_deref(),
        head: head.as_ref().map(|h| h.sha256.as_str()),
        assembled,
    };
    let asks_of =
        |card: &Card| -> Vec<String> { card.legs.iter().map(|l| l.ask.clone()).collect() };
    let step_card = match (picked, sketch) {
        (Some((o, passed, tested, assembled)), _) => {
            let (against, differences) = against_of(o);
            let code = match against {
                Against::Coded => CodeAgainst::Coded,
                Against::Otherwise => CodeAgainst::Otherwise(differences.len()),
                Against::NoStep => CodeAgainst::NoStep,
            };
            let asks = asks_of(&o.card);
            let asks: Vec<&str> = asks.iter().map(String::as_str).collect();
            let mut card =
                step_contracts::step_card(&asks, code, Some((tested, passed)), laid_of(assembled));
            // **Its asks against its wires** (the board as the harness,
            // child 6), where a step of its name stands to hold them to.
            if against != Against::NoStep {
                card.checked.push(step_contracts::wires_checked(
                    &crate::store::loop_diagram::asks_against_wires(&o.name, &asks, &drawing.wires),
                ));
            }
            Some((o.name.clone(), card))
        }
        (None, Some(k)) => {
            let asks = asks_of(&k.card);
            let asks: Vec<&str> = asks.iter().map(String::as_str).collect();
            let mut card =
                step_contracts::step_card(&asks, CodeAgainst::NoCode, None, laid_of(false));
            card.checked.push(step_contracts::wires_checked(
                &crate::store::loop_diagram::asks_against_wires(&k.name, &asks, &drawing.wires),
            ));
            Some((k.name.clone(), card))
        }
        (None, None) => None,
    };
    // **The selected step's wires and its removal** (child 3): the wires
    // standing at either end of it, each removable, and a wire to add from
    // it or from turn in to it, for a person holding `operator` alone.
    // Presentation alone: each write checks the grant again.
    let standing: Vec<&str> = shown
        .iter()
        .map(|(o, _, _, _)| o.name.as_str())
        .filter(|n| !drawing.removed.iter().any(|r| r == n))
        .chain(sketches.iter().map(|k| k.name.as_str()))
        .collect();
    let step_name = picked
        .map(|(o, _, _, _)| o.name.as_str())
        .or(sketch.map(|k| k.name.as_str()));
    let wiring = step_name.map(|name| Wiring {
        name: name.to_owned(),
        removed: drawing.removed.iter().any(|r| r == name),
        // **A wire with an end on a removed step** leaves Contract as it
        // leaves the board (CodeRabbit on #370); its record stands, so an
        // undo of the removal brings it back.
        wires: drawing
            .wires
            .iter()
            .filter(|w| w.from == name || w.to == name)
            .filter(|w| !removed(&w.from) && !removed(&w.to))
            .map(|w| WireRow {
                href: wire_href(&pick_href, &w.wire_id),
                wire_id: w.wire_id.clone(),
                said: w.said(),
                label: w.label.clone().unwrap_or_default(),
                by: w.saved_by.clone(),
            })
            .collect(),
        removed_wires: drawing
            .removed_wires
            .iter()
            .filter(|(_, from, to)| from == name || to == name)
            .map(|(n, from, to)| crate::store::loop_diagram::wire_said(*n, from, to))
            .collect(),
        to: super::loop_diagram::to_ends(standing.iter().copied().filter(|n| *n != name)),
        from: super::loop_diagram::from_ends(standing.iter().copied().filter(|n| *n != name)),
        operator,
    });
    let history: Vec<(String, String, String)> = drawing
        .history
        .iter()
        .map(|a| (a.what.clone(), a.by.clone(), when(a.at)))
        .collect();
    // **The strip's tie**: the selected object's latest card, or the drawn
    // card's.
    let tie = selected.and_then(|_| {
        let (name, card) = match picked {
            Some((o, _, _, _)) => {
                let latest = head_of(&o.name).map(|(h, _, _)| h).unwrap_or(o);
                (&o.name, &latest.card)
            }
            None => {
                let k = sketch?;
                (&k.name, &k.card)
            }
        };
        // A drawn card's card is a step's, its ends and legs left for
        // later where it says so (child 5).
        let card = if picked.is_some() {
            card.text().ok()?
        } else {
            card.step_text().ok()?
        };
        Some(Tie {
            name: name.clone(),
            card,
            part: false,
            kind: if picked.is_some() {
                "Object"
            } else {
                "Drawn card"
            },
            clear: format!("{page_href}#strip"),
        })
    });
    // **A piece of the platform selected ties too** (Todd's walk of main,
    // 2026-12-08, item 4): the send names the piece, and its contract card
    // goes with the message from the server's own copies.
    let tie = tie.or_else(|| {
        let part = part?;
        Some(Tie {
            name: part.to_owned(),
            card: String::new(),
            part: true,
            kind: "Platform",
            clear: format!("{page_href}#strip"),
        })
    });
    // **Assemble**, a person holding `operator`'s alone: the board's order,
    // each name whose latest version passed and whose card is not version
    // 1's, which Assemble refuses passed or not (the review of 2026-12-04).
    // The objects table and each panel say which are left out and why.
    // **A removed step is never offered** (CodeRabbit on #370): its saved
    // object stands and its history with it, but the next loop does not
    // call it; the assemble route refuses it too.
    let order: Vec<&str> = shown
        .iter()
        .filter(|(o, _, _, _)| !drawing.removed.contains(&o.name))
        .filter(|(o, _, _, _)| {
            matches!(head_of(&o.name), Some((h, true, _)) if h.card.contract_version() != 1)
        })
        .map(|(o, _, _, _)| o.name.as_str())
        .collect();
    let assemble_why = if !operator {
        ASSEMBLE_NOT_OPERATOR
    } else if shown.is_empty() {
        ASSEMBLE_NO_OBJECT
    } else {
        ASSEMBLE_NONE_PASSED
    };
    let assemble = (operator && !order.is_empty()).then(|| AssembleView {
        version: head.as_ref().map_or(0, |h| h.version),
        order: order.join(" "),
    });
    // **A step's turn** (act J5, on its Contract card since the
    // operator's walk 3 of 2026-12-08): the selected object's or drawn
    // card's legs; with nothing selected no turn is drawn.
    let template = match (picked, sketch) {
        (Some((o, _, _, _)), _) => Some(loop_template::of_item(&o.name, &o.card)),
        (None, Some(k)) => Some(loop_template::of_item(&k.name, &k.card)),
        (None, None) => None,
    };
    // **The selected wire's Contract card** (child 6): where it crosses
    // and the contracts behind that; a `bw-` identity no standing wire of
    // the agent bears selects nothing.
    let wire_picked = wire_sel.and_then(|sel| {
        drawing
            .wires
            .iter()
            .filter(|w| !removed(&w.from) && !removed(&w.to))
            .find(|w| w.wire_id == sel)
    });
    let wire_panel = wire_picked.map(|w| step_contracts::wire_card(w, &board.tee_keeps));
    // **A changed end** (the board as the harness, child 3): the selected
    // wire's removal and a new wire with a new number, which names the one
    // it replaced; a plain form for a person holding `operator` alone.
    let wire_change = wire_picked.filter(|_| operator).map(|w| {
        let others = || standing.iter().copied();
        let mut from = vec![
            (FROM_TURN_IN.to_owned(), end_said(FROM_TURN_IN).to_owned()),
            (TEE.to_owned(), end_said(TEE).to_owned()),
            (STATE.to_owned(), end_said(STATE).to_owned()),
        ];
        from.extend(others().map(|n| (n.to_owned(), n.to_owned())));
        WireChange {
            wire_id: w.wire_id.clone(),
            number: w.number,
            from,
            to: super::loop_diagram::to_ends(others()),
            at_from: w.from.clone(),
            at_to: w.to.clone(),
            label: w.label.clone().unwrap_or_default(),
        }
    });
    // **The tee's wire to state** (child 3), drawn from the tee's card
    // where none stands, for a person holding `operator` alone.
    // **Whether the tee's one wire stands** (CodeRabbit on #384), marked on
    // its port so the board's script offers no second one.
    let tee_wired = drawing.wires.iter().any(|w| w.from == TEE && w.to == STATE);
    let tee_wire = operator && part == Some("tee") && !tee_wired;
    let panel_said = match (selected, &panel, &sketch_panel, wire_sel, &wire_panel) {
        (Some(_), None, None, _, _) | (_, _, _, Some(_), None) => PANEL_NOT_ON_BOARD,
        _ => PANEL_NONE,
    };
    let record = confirmed.as_ref().map(record_rows).unwrap_or_default();
    let record_said = if admin { RECORD_NONE } else { RECORD_NOT_ADMIN };
    // **The selected part's panel**, from the page's own reads; state's
    // reads the declaration saved under the agent's name, as the agent
    // page's Declare pane does, its failure said in the panel alone.
    // **The two connectors, read once** (CodeRabbit on #368): the head's
    // marks and the gate's panel draw the same reading, so they never
    // disagree within one page.
    let planes = crate::surfaces::reading::planes_of(&seams.asker, &row);
    let part_panel = match part {
        Some("gate") => {
            let gate = planes.iter().find(|p| p.connector == "gate-con");
            Some(loop_parts::gate_panel(match gate {
                Some(p) => (p.word, p.detail.as_str()),
                None => ("not read", "the register row names no gate plane"),
            }))
        }
        Some("spu") => Some(loop_parts::spu_panel(&record, record_said)),
        Some("decoder") => Some(loop_parts::decoder_panel(&record, record_said, &row)),
        Some("ste100") => Some(loop_parts::ste100_panel()),
        Some("adapter") => Some(loop_parts::adapter_panel()),
        Some("state") => Some(loop_parts::state_panel(&named, PROMPT_IN_THE_BOX)),
        Some("tee") => Some(loop_parts::tee_panel(&named)),
        Some(_) => None,
        None => None,
    };
    // **The selected drawn card's next version** (#384, round 2), a person
    // holding `operator`'s alone, on its Contract card: its symbol and its
    // legs. No form draws a new card in Contract: a step is placed on the
    // board and named there, or by the plain form in Pieces with no script.
    // `draw=new` is no query member any more and selects nothing, as any
    // unknown member. Presentation alone: the save checks the grant again.
    let draw = match (operator, sketch) {
        (true, Some(k)) => Some(DrawForm::of(k)),
        _ => None,
    };
    let objects_said = match made {
        Made::Assembled => String::new(),
        Made::Text => SAVED_AS_TEXT.join(" "),
        Made::Unsaved => NONE_SAVED.join(" "),
    };
    let board_aria = match made {
        Made::Assembled => format!(
            "The loop of {}: the platform, the gate, the harness, the SPU, state and the trace, and {} object{} in calling order",
            row.name,
            objects.len(),
            if objects.len() == 1 { "" } else { "s" }
        ),
        Made::Text => format!(
            "The loop of {}: the platform, the gate, the harness, the SPU, state and the trace; the loop was saved as text",
            row.name
        ),
        Made::Unsaved => format!(
            "The loop of {}: the platform, the gate, the harness, the SPU, state and the trace; no loop is saved",
            row.name
        ),
    };
    let (mark_class, mark) = mark_said(row.load_state.as_deref());
    // **The turn's composer** where the person's grants carry `turn` and
    // gate-con is connected, and the shared-conversation note by the
    // grants page's own query, as the agent page reads them (Spec 2.13).
    let shared = match store.shared_turn().await {
        Ok(shared) => shared.iter().any(|a| a == id.as_str()),
        Err(e) => return fault(e),
    };
    let turns = Turns {
        admin_alone: row.admin_alone(),
        carried: granted.contains("turn"),
        connected: row.gate.connected,
        shared,
        wait: seams.asker.silence().as_secs(),
    };
    let (install_why, reload_why) = (short_why(install.reason), short_why(reload.reason));
    let left_count = usize::from(assemble.is_some())
        + usize::from(install.offered)
        + usize::from(reload.offered);
    let objects_count = rows.len();
    let picked_any = part_panel.is_some()
        || wire_panel.is_some()
        || panel.is_some()
        || sketch_panel.is_some()
        || panel_said == PANEL_NOT_ON_BOARD;
    let harness_card = (!picked_any).then(|| loop_parts::harness_panel(&row));
    // **What Details shows** (Spec 6.3; the operator's walk 3 of
    // 2026-12-08), in Contract's order of the selection: a fixed piece
    // first, then a saved object. The tee and state show the election as
    // declared; a saved object its head's script and the version whose
    // test last passed where that is another; anything else nothing.
    let details_election = match (part, &part_panel) {
        (Some(piece @ ("tee" | "state")), Some(_)) => Some(loop_details::election(
            if piece == "tee" { "tee" } else { "state" },
            &named,
        )),
        _ => None,
    };
    let details_script = match (&part_panel, picked) {
        (None, Some((o, _, _, _))) => {
            let head = head_of(&o.name).map(|(h, _, _)| h).unwrap_or(o);
            let last_passed = match store.object_last_passed(&id, &o.name).await {
                Ok(p) => p,
                Err(e) => return fault(e),
            };
            Some(loop_details::script(head, last_passed.as_ref()))
        }
        _ => None,
    };
    let details_empty = details_election.is_none() && details_script.is_none();
    let page = GridPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        name: row.name.clone(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        steps: setup.as_ref().map(loop_rail).unwrap_or_default(),
        mark,
        mark_class,
        planes,
        chips: chips(confirmed.as_ref(), head.as_ref().map(|h| h.sha256.as_str())),
        reload,
        run_why: RUN_NOT_YET,
        record,
        record_said,
        prompt_said: PROMPT_LINK,
        board,
        board_aria,
        strip: Strip::of(
            &page_href,
            query.as_deref(),
            seams.cfg.claude_code,
            admin,
            &turns,
            tie,
            conversation,
        ),
        rows,
        objects_said,
        panel,
        panel_said,
        sketch_panel,
        template,
        template_opens: loop_template::OPENS,
        template_closes: loop_template::CLOSES,
        template_said: loop_template::A_TEMPLATE,
        save_draft_said: SAVE_DRAFT_SAID,
        assemble_why,
        install_why,
        reload_why,
        assemble,
        left_count,
        objects_count,
        picked_any,
        all_href: pick_href.clone(),
        install,
        install_loop,
        claude_rules: CLAUDE_RULES,
        columns_class: super::columns::kept(&headers).drawn(details_empty),
        back: match query.as_deref() {
            Some(q) => super::columns::back_to(Some(&format!("{page_href}?{q}"))),
            None => page_href.clone(),
        },
        draw,
        next_version_said: NEXT_VERSION_SAID,
        place_said: PLACE_SAID,
        sketch_no_code: SKETCH_NO_CODE,
        no_asks_said: NO_ASKS_SAID,
        no_step_said: crate::surfaces::loop_board::NO_STEP_SAID,
        place_href: operator.then(|| format!("{page_href}/place")),
        wires_href: format!("{page_href}/wires"),
        remove_href: format!("{page_href}/remove"),
        undo_href: format!("{page_href}/undo"),
        page_href: page_href.clone(),
        proposal,
        proposal_refused,
        symbols: &SYMBOLS,
        asks: ASKS.join(", "),
        parts: PartLinks::of(&pick_href, part),
        part_panel,
        harness_card,
        details_script,
        details_election,
        details_empty,
        nothing_to_set: loop_details::NOTHING_TO_SET,
        under_decision: loop_details::UNDER_DECISION,
        decision_whose: loop_details::DECISION_WHOSE,
        wiring,
        step_card,
        wire_panel,
        wire_change,
        tee_wire,
        tee_wired,
        history,
        undo: operator,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_names_its_object() {
        assert_eq!(selected_of(None), None);
        assert_eq!(selected_of(Some("")), None);
        assert_eq!(selected_of(Some("object=")), None);
        assert_eq!(
            selected_of(Some("x=1&object=ob-0000000000000001")),
            Some("ob-0000000000000001")
        );
    }

    #[test]
    fn the_maintenance_mark_follows_the_load_state() {
        assert_eq!(mark_said(Some("unloaded")).0, " hold");
        assert_eq!(mark_said(Some("loaded")).1, "live: loaded");
        assert_eq!(mark_said(None).1, "load state not read");
    }
}
