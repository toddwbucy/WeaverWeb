//! conforms: web-a-proposal-is-claude-codes-until-a-person-accepts-it
//! conforms: web-the-board-draws-the-heads-assembly-in-calling-order
//! conforms: web-a-step-stands-on-its-name-and-symbol-alone
//! conforms: web-the-platform-is-drawn-as-weaveragent-builds-it
//! conforms: web-an-untested-object-is-drawn-untested
//! conforms: web-a-text-head-draws-the-frame-and-its-line
//! conforms: web-a-placed-rows-words-and-the-free-rows-stand-clear
//! conforms: web-the-boards-words-meet-nothing-it-draws
//! conforms: web-a-saved-wire-is-drawn-and-a-removed-one-is-not
//! conforms: web-code-no-step-drew-stands-in-the-lane
//! conforms: web-a-decision-with-two-ways-out-says-it-is-a-chain
//! conforms: web-an-empty-frame-says-how-to-build-the-first-loop
//! conforms: web-a-fixture-is-moved-as-a-step-is
//! conforms: web-the-tee-stands-between-the-harness-and-state
//! conforms: web-the-loop-frame-gives-room-for-drops
//!
//! **The board, laid out by the server** (Spec 6.3, act J2; walk 2 of the
//! look, 2026-12-07, the platform drawn as WeaverAgent builds it): the
//! loop as a frame, the gate across its left edge, the harness a band
//! across its right edge with the gate's seam above, and beyond the
//! harness the SPU with its four connectors (residency, the decoder,
//! classify, and STE100 dashed and unjoined, since nothing launches it)
//! and the state member under it, each joined to the harness alone, the
//! tee standing on state's seam between them (child 8 of the board as the
//! agent's business process: the tee replaces the trace's line, faithful
//! to WeaverAgent's main at 28631568, and every event goes on the trace,
//! which the harness's card says); and the objects of the assembly that made the
//! saved head, one row each in calling order, then the drawn cards that
//! have no code yet (act J3, child 1), one row each by name, dashed; each
//! step in its state against the code, in words, and code no step drew in
//! the lane at the board's edge (the board as the business process, child
//! 5). The layout is fixed and
//! computed here from the objects alone, so the same objects give the same drawing; stored
//! positions are act J3's. **A fixture's stored place** (child 8) moves it,
//! its centre at the place, and every line to it follows: a fixture's
//! place is layout alone and changes nothing the agent runs. Nothing here is markup: the board is numbers and
//! words, which the page's template draws in the Board's vocabulary
//! (`docs/design/system/components/Board`) and escapes as it draws them.

use crate::store::loop_object::Symbol;

/// One object's row: the space for its line, its words above and under it.
pub const ROW: i32 = 88;
/// The gate's width: a fixture across the frame's left edge.
const GATE_W: i32 = 120;
/// The harness's band: across the frame's right edge, as tall as the rows
/// and the state member beside them.
const HARNESS_W: i32 = 36;
/// What stands between the harness and the organs beyond it.
const ORGAN_GAP: i32 = 64;
/// The SPU's least width: it holds STE100's words whole.
const SPU_LEAST: i32 = 300;
/// The SPU's head, its name and the model's under it, over its connectors.
const SPU_HEAD: i32 = 48;
/// A connector's height, and the step from one to the next.
const CONNECTOR_H: i32 = 26;
const CONNECTOR_STEP: i32 = 34;
/// The SPU's height: its head and four connectors.
const SPU_H: i32 = SPU_HEAD + 4 * CONNECTOR_STEP + 8;
/// How high the gate's seam to the harness runs, over the rows.
const SEAM_Y: i32 = FRAME_TOP + 36;
/// **The SPU's connectors**, in its order: each one's `part` word and its
/// words. STE100 is drawn dashed, with no line, since nothing launches it.
pub const CONNECTORS: [(&str, &str); 4] = [
    ("residency", "residency"),
    ("decoder", "decoder"),
    ("classify", "classify: the harness's own"),
    ("ste100", "STE100: built, not launched"),
];
/// The words on the gate's seam to the harness.
pub const GATE_SEAM_SAID: &str = "the turn in and the reply out";
/// The model's line's least width, and its most: between them the SPU
/// widens to hold the model's name under it whole (the Planner's render of 2026-12-03, where
/// a model's file name ran past both edges of the box). The most holds 52
/// characters of the `id` type, as 400 held 51 before the unified design's
/// 14px floor widened each character.
const PART_W: i32 = 160;
const PART_MOST: i32 = 500;
/// What a part's box keeps beside its name on each side: the side bar's
/// 10 and a margin inside it.
const PART_INSET: i32 = 16;
/// What a name cut to its box ends with.
const CUT: &str = "...";
/// **The narrowest line between the gate and the harness**, so the frame,
/// which ends at the harness, holds a board's line of words where it has
/// no object, and **gives a drop room** (the Planner's headless drive of
/// 2026-12-08: a step dropped at x 437 of the 560 then standing stood
/// against the harness, its words under the harness's label). At 800 the
/// frame's room between the gate and the harness is 800 units, the room
/// of six steps of the least width side by side with their words.
pub const LINE_LEAST: i32 = 800;
/// The widest an end's words widen the line.
const LINE_MOST: i32 = 1200;
/// Each leg's least length either side of the symbol.
const LEG: i32 = 80;
/// The width one character of the `id` type takes, near enough to lay out
/// by: 14px of Atkinson Hyperlegible Mono, the unified design's floor, whose
/// advance the design measures as 80 characters in 860px at 17px (0.632em).
const CHAR_W: f64 = 8.86;
/// The frame's top, and the top of the first row's band.
const FRAME_TOP: i32 = 24;
const ROWS_TOP: i32 = 72;
/// How far under the board's foot the board's first line of words stands.
const WORDS_UNDER: i32 = 30;
/// **The tee's box** (child 8), on state's seam between the harness and
/// the state member.
const TEE_W: i32 = 48;
const TEE_H: i32 = 28;
/// The most characters of what the tee keeps its line says, the whole in
/// its `title` past them.
const KEEPS_MOST: usize = 56;

/// **What made the saved head**, which says what the board draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// An assembly made it: its objects are drawn.
    Assembled,
    /// It was saved as text: the frame, the platform parts and one line.
    Text,
    /// No loop is saved for the agent.
    Unsaved,
}

/// **An object as the board takes it**: an object version of the head's
/// assembly, or the head of an object the assembly does not name (act J3,
/// child 3), with whether a test passed against its own files.
#[derive(Debug, Clone)]
pub struct Placed<'a> {
    pub object_id: &'a str,
    pub name: &'a str,
    pub symbol: Symbol,
    pub from: &'a str,
    pub to: &'a str,
    pub sha256: &'a str,
    pub passed: bool,
    /// **Whether its card writes state** (child 8): a `write` ask on a leg,
    /// or an end of `state` or `tee`; its line is drawn to the tee.
    pub writes: bool,
    /// Whether the head's assembly names it: numbered in calling order
    /// where it does, else drawn after the assembly's objects, unnumbered.
    pub assembled: bool,
    /// **The object against its drawing** (the board as the business
    /// process, child 5): a step drew it and the code agrees, a step drew
    /// it and the code says otherwise, or no step drew it.
    pub against: Against,
}

/// **An object against the drawing** (Spec 6.3, drawing against code):
/// the three states of a step with code; a drawn card with no code is the
/// fourth, [`DRAWN_NO_CODE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    /// A standing step bears its name and the code asks what it draws.
    Coded,
    /// A standing step bears its name and the code says otherwise, each
    /// difference named in Details.
    Otherwise,
    /// No standing step bears its name: drawn in the lane at the board's
    /// edge with a hold mark, never removed.
    NoStep,
}

/// **Each state in its own words**, beside its mark on the board.
pub const DRAWN_NO_CODE: &str = "drawn, no code yet";
/// **A drawn card with no ask drawn yet** (the Planner's headless drive of
/// 2026-12-08): the first state, said with what the step still lacks.
pub const DRAWN_NO_ASKS: &str = "drawn, no asks or code yet";
pub const DRAWN_AND_CODED: &str = "drawn and coded";
pub const CODE_SAYS_OTHERWISE: &str = "coded, but the code says otherwise";
pub const CODE_NO_STEP_DREW: &str = "code no step drew";

/// **What Details says of code no step drew**: the object was saved
/// before code needed a drawn step, or its step was removed, and it stands
/// as saved, never removed by the board.
pub const NO_STEP_SAID: &str = "No standing step bears this name: the object was saved before code needed a drawn step, or its step was removed. It stands as saved: in the loop's row where the assembly names it, else in the lane at the board's edge.";

/// **A state's words and whether it carries the hold mark.**
pub fn against_said(against: Option<Against>) -> (&'static str, bool) {
    match against {
        None => (DRAWN_NO_CODE, false),
        Some(Against::Coded) => (DRAWN_AND_CODED, false),
        Some(Against::Otherwise) => (CODE_SAYS_OTHERWISE, true),
        Some(Against::NoStep) => (CODE_NO_STEP_DREW, true),
    }
}

/// **The chain note** on a decision drawn with two ways out: the loop is
/// assembled as a chain in the board's order, so the branch is the step's
/// own code (the Planner's answer 3 of 2026-12-08).
pub const CHAIN_NOTE: &str = "assembled as a chain: this branch is inside the step's own code";

/// **A drawn card as the board takes it**: its `dr-` identity, its name,
/// its symbol and its ends, with no Python, test or hash yet.
#[derive(Debug, Clone)]
pub struct Sketched<'a> {
    pub sketch_id: &'a str,
    pub name: &'a str,
    pub symbol: Symbol,
    pub from: &'a str,
    pub to: &'a str,
    /// **Whether its card draws no ask yet**: a step placed and wired
    /// before its asks (the Planner's headless drive of 2026-12-08), its
    /// state then [`DRAWN_NO_ASKS`].
    pub no_asks: bool,
    /// **Whether its card writes state** (child 8), as [`Placed::writes`].
    pub writes: bool,
}

/// **Whether a card writes state** (child 8): a leg asks `write`, or an
/// end is `state` or `tee`. Such a step's line is drawn to the tee, never
/// straight to state, since nothing enters state except off the tee
/// (weaver-harness-loop-contract section 2.2).
pub fn writes_state<'a>(asks: impl IntoIterator<Item = &'a str>, from: &str, to: &str) -> bool {
    asks.into_iter().any(|a| a == "write")
        || [from, to].iter().any(|e| matches!(*e, "state" | "tee"))
}

/// **An object the head's assembly does not name** (act J3, child 3), said
/// in its link's label: saved, so drawn and selectable, and assembled only
/// by Assemble.
pub const NOT_ASSEMBLED: &str = "not assembled";

/// What the board says under a drawn card in place of its hash.
pub const NO_CODE_YET: &str = "no code yet";

/// **A symbol in words**, as the board and the panels say it.
pub fn symbol_said(symbol: Symbol) -> &'static str {
    match symbol {
        Symbol::Process => "process",
        Symbol::Decision => "decision",
        Symbol::InOut => "in or out",
    }
}

/// A rectangle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// Its centre across.
    pub fn mid_x(&self) -> i32 {
        self.x + self.w / 2
    }
    /// Its centre down.
    pub fn mid_y(&self) -> i32 {
        self.y + self.h / 2
    }
}

/// **A platform part**: a box with a bar inside each side, its name and a
/// line under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub at: Rect,
    pub bar_left: i32,
    pub bar_right: i32,
    pub cx: i32,
    pub label_y: i32,
    pub sub_y: i32,
    pub name: &'static str,
    pub sub: String,
    /// The whole line under the name, where `sub` is cut to the box, drawn
    /// as the line's `title`, else none.
    pub whole: Option<String>,
}

/// **State**, a cylinder: its body and its rim as paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cylinder {
    /// Its box, rim to rim, whose centre a stored place names.
    pub at: Rect,
    pub body: String,
    pub rim: String,
    pub cx: i32,
    pub label_y: i32,
}

/// **The tee** (child 8 of the board as the agent's business process):
/// the harness's split of the trace toward the state member, a fixture on
/// state's seam between the harness and the member; its seam from the
/// harness, its line on to the member, and that line's words, what it
/// keeps (the agent's state election, or the ruled default where none is
/// declared), cut to [`KEEPS_MOST`] characters with the whole in `whole`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tee {
    pub at: Rect,
    pub label_y: i32,
    pub seam: String,
    pub line: String,
    pub keeps: String,
    pub whole: Option<String>,
    pub keeps_x: i32,
    pub keeps_y: i32,
}

/// **The harness**, a band: its box, its centre and its name's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
    pub at: Rect,
    pub cx: i32,
    pub label_y: i32,
}

/// **One of the SPU's connectors**: its `part` word, its box, its words
/// and their place, its line from the harness where one is drawn, and
/// whether it is dormant (dashed, with no line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connector {
    pub part: &'static str,
    pub at: Rect,
    pub words: &'static str,
    pub words_x: i32,
    pub words_y: i32,
    pub line: Option<String>,
    pub dormant: bool,
}

/// **The SPU**: its box, its name and the model's under it, and its four
/// connectors facing the harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spu {
    pub at: Rect,
    pub cx: i32,
    pub label_y: i32,
    pub sub_y: i32,
    pub sub: String,
    /// The whole model's name, where `sub` is cut to the box.
    pub whole: Option<String>,
    pub connectors: Vec<Connector>,
}

/// **A line with its words**: the trace, or one of the harness's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub d: String,
    pub words: &'static str,
    pub x: i32,
    pub y: i32,
    pub anchor: &'static str,
}

/// A line of the board's words where it draws no object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub x: i32,
    pub y: i32,
    pub text: &'static str,
}

/// **An object drawn**: one line from end to end with its symbol on it,
/// a link that selects it, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub href: String,
    /// `object`, with `untested` and `selected` where they hold.
    pub class: String,
    pub aria: String,
    pub hit: String,
    /// **Whether its line is drawn between the gate and the decoder**: only
    /// where its ends are those two, one each way. An object whose end
    /// names another part, the state among them, is drawn as its symbol and
    /// its ends said in words, with no line, since the board places no part
    /// but the gate and the decoder on its rows yet and draws no connection
    /// the card does not declare (the review of 2026-12-03).
    pub spans: bool,
    pub leg_in: String,
    pub leg_out: String,
    /// The arrow's marker: `arrow`, or `arrow-selected`.
    pub marker: &'static str,
    pub points: String,
    pub cx: i32,
    /// The symbol's centre's height: with `cx`, the place a move starts
    /// from.
    pub cy: i32,
    pub name: String,
    pub name_y: i32,
    pub ends: String,
    /// **Each line of words' place**: under or above the symbol, at its
    /// centre, or moved aside where a placed row's words would meet a
    /// part's box or a part's words (the Planner's browser check of
    /// 2026-12-04).
    pub ends_x: i32,
    pub ends_y: i32,
    pub hash: String,
    pub hash_x: i32,
    pub hash_y: i32,
    pub untested: bool,
    pub untested_x: i32,
    pub untested_y: i32,
    /// **A drawn card with no code yet**: its symbol and legs dashed, and
    /// [`DRAWN_NO_CODE`], its state, in its hash's place.
    pub sketch: bool,
    /// **Its state against the drawing**, in words, and their place.
    pub state: &'static str,
    pub state_x: i32,
    pub state_y: i32,
    /// **The hold mark**, a dot before the state's words, where the code
    /// says otherwise or no step drew it.
    pub hold: bool,
    pub hold_cx: i32,
    /// **Its line to the tee**, where its card writes state and no leg of
    /// it already ends there (child 8).
    pub to_tee: Option<String>,
    /// **Its line to the tee where its legs are not drawn** (CodeRabbit on
    /// #370): a writing step whose leg ended at the tee keeps this line
    /// when its wires replace its legs, so it never loses its tee.
    pub tee_kept: Option<String>,
    /// Whether its symbol is a decision, which a chain note may stand on.
    pub decision: bool,
}

/// **The lane at the board's edge** where code no step drew stands, its
/// box and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub at: Rect,
    pub label_x: i32,
    pub label_y: i32,
}

/// **The board laid out**: the drawing's size, the frame, the platform
/// (the gate, the harness, the SPU and its connectors, the tee, state),
/// the harness's lines, and the objects or the line in their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// **The drawing's origin**, 0 or less: a row placed near the top or
    /// the left edge reaches past it, its symbol and words held whole (the
    /// review of 2026-12-04). The view box runs from it to the size below.
    pub min_x: i32,
    pub min_y: i32,
    pub width: i32,
    pub height: i32,
    pub frame: Rect,
    pub frame_label_x: i32,
    pub frame_label_y: i32,
    pub gate: Part,
    pub harness: Band,
    pub spu: Spu,
    /// The gate's seam to the harness.
    pub gate_seam: Line,
    /// **The seam from the harness to the tee**, which state's seam runs
    /// through.
    pub state_seam: String,
    pub tee: Tee,
    pub state: Cylinder,
    pub prompt: Line,
    /// **The board's foot**: where its words stand under, past the state
    /// member and the harness's name.
    pub foot: i32,
    pub objects: Vec<Drawn>,
    pub words: Vec<Words>,
    /// **The symbols' half width**, the same for every row, where a wire
    /// meets a symbol's side and a step's port stands.
    pub half_w: i32,
    /// **The wires drawn** ([`draw_wires`]), none until they are.
    pub wires: Vec<WireDrawn>,
    /// **The lane** of code no step drew, where any is unplaced.
    pub lane: Option<Lane>,
    /// **The chain notes**, one on each decision drawn with two ways out
    /// ([`draw_wires`]).
    pub notes: Vec<Words>,
    /// **Claude Code's standing proposal** ([`draw_proposal`]), none until
    /// it is drawn.
    pub proposal: Option<ProposalLayer>,
}

impl Board {
    /// **A fixture's centre as drawn**, by its word (child 8), what its
    /// stored place names; none for a word no fixture bears.
    pub fn fixture_centre(&self, word: &str) -> Option<(i32, i32)> {
        let at = match word {
            "gate" => &self.gate.at,
            "harness" => &self.harness.at,
            "spu" => &self.spu.at,
            "tee" => &self.tee.at,
            "state" => &self.state.at,
            _ => &self.spu.connectors.iter().find(|c| c.part == word)?.at,
        };
        Some((at.mid_x(), at.mid_y()))
    }
}

/// **Claude Code's proposal, drawn as its own layer** (child 7): a hatched
/// field behind the steps it proposes, its label naming it Claude Code's
/// and the turn it came from, each step a hatched symbol and each wire a
/// dashed line. Nothing in it is the drawing: it is never a link, never a
/// port, and never a row of `objects`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalLayer {
    pub field: Rect,
    /// "proposed by Claude Code, turn N".
    pub label: String,
    pub label_x: i32,
    pub label_y: i32,
    pub steps: Vec<ProposedDrawn>,
    pub wires: Vec<WireDrawn>,
}

/// **A step of the proposal, drawn**: its symbol, its name and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedDrawn {
    pub name: String,
    pub points: String,
    pub cx: i32,
    pub cy: i32,
    pub name_y: i32,
    pub aria: String,
}

/// **The label of a proposal's layer**: whose it is, and its turn.
pub fn proposed_by(turn: i32) -> String {
    format!("proposed by Claude Code, turn {turn}")
}

/// **A symbol's outline** at its centre, its half width `hw`.
pub fn symbol_points(symbol: Symbol, mid: i32, y: i32, hw: i32) -> String {
    match symbol {
        Symbol::Process => format!(
            "{},{} {},{} {},{} {},{}",
            mid - hw,
            y - 12,
            mid + hw,
            y - 12,
            mid + hw,
            y + 12,
            mid - hw,
            y + 12
        ),
        Symbol::Decision => format!(
            "{mid},{} {},{y} {mid},{} {},{y}",
            y - 14,
            mid + hw,
            y + 14,
            mid - hw
        ),
        Symbol::InOut => format!(
            "{},{} {},{} {},{} {},{}",
            mid - hw + 8,
            y - 12,
            mid + hw,
            y - 12,
            mid + hw - 8,
            y + 12,
            mid - hw,
            y + 12
        ),
    }
}

/// **The proposal drawn over the board** (child 7): each step not yet
/// accepted and no row of the board's, at its proposed place or, where it
/// gives none, in a row under the board; each wire not yet accepted whose
/// ends the board or the layer draws. The board grows to hold the layer.
pub fn draw_proposal(board: &mut Board, standing: &crate::store::loop_proposal::Standing) {
    use crate::store::loop_diagram::{TURN_ENDS, TURN_IN, end_said};
    let hw = board.half_w;
    let mut steps: Vec<ProposedDrawn> = Vec::new();
    let mut unplaced = 0i32;
    let under = board.height + 48;
    for s in &standing.proposed.steps {
        if standing.accepted_steps.contains(&s.name)
            || board.objects.iter().any(|o| o.name == s.name)
        {
            continue;
        }
        let (cx, cy) = s.place().unwrap_or_else(|| {
            let at = (
                board.frame.x + 40 + hw + (unplaced % 4) * (2 * hw + 64),
                under + (unplaced / 4) * ROW,
            );
            unplaced += 1;
            at
        });
        steps.push(ProposedDrawn {
            name: s.name.clone(),
            points: symbol_points(s.symbol(), cx, cy, hw),
            cx,
            cy,
            name_y: cy + 4,
            aria: format!(
                "the step {}, a {}, proposed by Claude Code and not yet accepted",
                s.name,
                symbol_said(s.symbol())
            ),
        });
    }
    let gate_x = board.gate.at.x + board.gate.at.w;
    let gate_y = board.gate.at.y + board.gate.at.h / 2;
    let centre = |end: &str| -> Option<(i32, i32)> {
        if end == TURN_IN || end == TURN_ENDS {
            return Some((gate_x, gate_y));
        }
        steps
            .iter()
            .find(|p| p.name == end)
            .map(|p| (p.cx, p.cy))
            .or_else(|| {
                board
                    .objects
                    .iter()
                    .find(|o| o.name == end)
                    .map(|o| (o.cx, o.cy))
            })
    };
    let mut wires = Vec::new();
    for (i, w) in standing.proposed.wires.iter().enumerate() {
        if standing.accepted_wires.contains(&(i + 1)) {
            continue;
        }
        let (Some(a), Some(b)) = (centre(&w.from), centre(&w.to)) else {
            continue;
        };
        let label = w.label.clone().unwrap_or_default();
        wires.push(WireDrawn {
            d: format!("M{} {} L{} {}", a.0, a.1, b.0, b.1),
            aria: format!(
                "wire {} proposed by Claude Code, from {} to {}",
                i + 1,
                end_said(&w.from),
                end_said(&w.to)
            ),
            label_x: (a.0 + b.0) / 2,
            label_y: (a.1 + b.1) / 2 - 6,
            label,
            href: None,
            selected: false,
        });
    }
    if steps.is_empty() && wires.is_empty() {
        return;
    }
    // **The field** behind the proposed steps, or behind the board's own
    // steps a proposed wire alone joins.
    let at: Vec<(i32, i32)> = if steps.is_empty() {
        board.objects.iter().map(|o| (o.cx, o.cy)).collect()
    } else {
        steps.iter().map(|p| (p.cx, p.cy)).collect()
    };
    let left = at.iter().map(|p| p.0).min().unwrap_or(board.frame.x) - hw - 16;
    let right = at.iter().map(|p| p.0).max().unwrap_or(board.frame.x) + hw + 16;
    let top = at.iter().map(|p| p.1).min().unwrap_or(board.frame.y) - 40;
    let bottom = at.iter().map(|p| p.1).max().unwrap_or(board.frame.y) + 28;
    board.min_x = board.min_x.min(left);
    board.min_y = board.min_y.min(top);
    board.width = board.width.max(right + 16);
    board.height = board.height.max(bottom + 16);
    board.proposal = Some(ProposalLayer {
        field: Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        },
        label: proposed_by(standing.turn),
        label_x: left + 8,
        label_y: top + 16,
        steps,
        wires,
    });
}

/// **A wire as the board takes it**: its two ends, turn in, turn ends or a
/// step's name, and a way out's label or none.
#[derive(Debug, Clone)]
pub struct WireEnds<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub label: Option<&'a str>,
    /// Its selection's address, a plain link (child 6), else none.
    pub href: Option<String>,
    /// Whether it is the wire selected.
    pub selected: bool,
}

/// **A wire drawn**: its line from end to end with an arrow at its to end,
/// its words in its link's label, and its way out's label at its middle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireDrawn {
    pub d: String,
    pub aria: String,
    pub label: String,
    pub label_x: i32,
    pub label_y: i32,
    /// Its selection's address, where the board links it (child 6).
    pub href: Option<String>,
    pub selected: bool,
}

/// What a step's ends say once its wires rule it: its card's ends are no
/// longer drawn.
pub const WIRED_SAID: &str = "its wires drawn";

/// **The saved wires drawn on the board** (Spec 6.3, the board as the
/// agent's business process, child 4). Each wire is a line from its from
/// end to its to end, an arrow at the to end: a step's end is the side of
/// its symbol facing the other end; turn in, where a pass starts, and turn
/// ends, where its reply leaves, are the gate's side facing the loop, turn
/// in a little above the other end's height and turn ends a little under,
/// so a step wired both ways shows two lines. A wire whose end no row of
/// the board bears is not drawn. **Once a wire is saved for a step the
/// wires rule it**: its card's own lines are no longer drawn and its ends'
/// words say so; where any wire is drawn, a step with no wire keeps its
/// card's ends, said in its label to be the card's.
pub fn draw_wires(board: &mut Board, wires: &[WireEnds<'_>]) {
    use crate::store::loop_diagram::{TURN_ENDS, TURN_IN};
    let hw = board.half_w;
    let gate_x = board.gate.at.x + board.gate.at.w;
    let (gate_top, gate_bottom) = (board.gate.at.y + 10, board.gate.at.y + board.gate.at.h - 10);
    let centre = |name: &str| -> Option<(i32, i32)> {
        board
            .objects
            .iter()
            .find(|o| o.name == name)
            .map(|o| (o.cx, o.cy))
    };
    let edge = |at: (i32, i32), toward: (i32, i32)| -> (i32, i32) {
        let (x, y) = at;
        if (toward.0 - x).abs() <= hw {
            if toward.1 < y {
                (x, y - 12)
            } else {
                (x, y + 12)
            }
        } else if toward.0 < x {
            (x - hw, y)
        } else {
            (x + hw, y)
        }
    };
    let mut drawn = Vec::new();
    let mut wired: Vec<&str> = Vec::new();
    for w in wires {
        let step = |end: &str| (end != TURN_IN && end != TURN_ENDS).then(|| centre(end));
        let (from_at, to_at) = match (step(w.from), step(w.to)) {
            (Some(None), _) | (_, Some(None)) => continue,
            (None, None) => continue,
            (Some(Some(a)), Some(Some(b))) => (edge(a, b), edge(b, a)),
            (None, Some(Some(b))) => {
                let y = (b.1 - 6).clamp(gate_top, gate_bottom);
                ((gate_x, y), edge(b, (gate_x, y)))
            }
            (Some(Some(a)), None) => {
                let y = (a.1 + 6).clamp(gate_top, gate_bottom);
                (edge(a, (gate_x, y)), (gate_x, y))
            }
        };
        for end in [w.from, w.to] {
            if end != TURN_IN && end != TURN_ENDS && !wired.contains(&end) {
                wired.push(end);
            }
        }
        let label = w.label.unwrap_or("").to_owned();
        drawn.push(WireDrawn {
            d: format!("M{} {} L{} {}", from_at.0, from_at.1, to_at.0, to_at.1),
            aria: format!(
                "a wire from {} to {}{}",
                crate::store::loop_diagram::end_said(w.from),
                crate::store::loop_diagram::end_said(w.to),
                if label.is_empty() {
                    String::new()
                } else {
                    format!(", its way out {label}")
                }
            ),
            label_x: (from_at.0 + to_at.0) / 2,
            label_y: (from_at.1 + to_at.1) / 2 - 6,
            label,
            href: w.href.clone(),
            selected: w.selected,
        });
    }
    // **Said only where a wire is drawn**: a board with none draws every
    // step by its card, as before the wires, and says nothing more.
    for o in board.objects.iter_mut().filter(|_| !drawn.is_empty()) {
        if wired.contains(&o.name.as_str()) {
            o.spans = false;
            o.leg_in.clear();
            o.leg_out.clear();
            // **Its tee stays** where its legs carried it: one line to the
            // tee, never two and never none.
            if o.to_tee.is_none() {
                o.to_tee = o.tee_kept.clone();
            }
            o.ends = WIRED_SAID.to_owned();
            o.aria.push_str(", its wires drawn");
        } else {
            o.aria.push_str(", its card's ends drawn");
        }
    }
    // **Each label held whole**, its left edge as its right (CodeRabbit on
    // #370), as the chain notes are.
    for w in &drawn {
        board.width = board.width.max(w.label_x + width_of(&w.label) / 2 + 24);
        if !w.label.is_empty() {
            board.min_x = board.min_x.min(w.label_x - width_of(&w.label) / 2 - 24);
        }
    }
    // **A decision drawn with two ways out says it is a chain**: the
    // assembler calls each step in the board's order, so the branch is
    // inside the step's own code.
    let notes: Vec<Words> = board
        .objects
        .iter()
        .filter(|o| o.decision && wires.iter().filter(|w| w.from == o.name).count() >= 2)
        .map(|o| Words {
            x: o.cx,
            y: o.cy - 36,
            text: CHAIN_NOTE,
        })
        .collect();
    for n in &notes {
        board.width = board.width.max(n.x + width_of(n.text) / 2 + 24);
        board.min_x = board.min_x.min(n.x - width_of(n.text) / 2 - 24);
    }
    board.notes = notes;
    board.wires = drawn;
}

/// **What the frame says where Weaver Web has laid no loop** (the Planner's
/// note of 2026-12-08): an agent laid before Weaver Web held no default
/// may still carry one on the appliance, so the board never says the agent
/// runs nothing; it says what Weaver Web knows.
pub const NOT_INSTALLED: &str = "No loop installed from Weaver Web";

/// **The line said where no install record of Weaver Web's stands**, under
/// the board's other words inside the frame, which grows to hold it.
pub fn say_not_installed(board: &mut Board) {
    let y = board
        .words
        .last()
        .map_or(board.foot + WORDS_UNDER, |w| w.y + 18);
    board.words.push(Words {
        x: board.frame.x + board.frame.w / 2,
        y,
        text: NOT_INSTALLED,
    });
    let bottom = y + 20;
    board.frame.h = board.frame.h.max(bottom - board.frame.y);
    board.height = board.height.max(bottom + 24);
}

/// What the board says where the head was saved as text.
pub const SAVED_AS_TEXT: [&str; 2] = [
    "The loop was saved as text.",
    "Its objects appear once it is assembled.",
];
/// **What the empty frame says where no loop is saved** (the operator's
/// ruling of 2026-12-08): Weaver Web holds no default loop, so the frame
/// is the place the first one is built.
pub const NONE_SAVED: [&str; 1] =
    ["No loop yet: drag a step from Pieces to build this agent's first loop."];

/// The width `text` takes in the `id` type, rounded up.
fn width_of(text: &str) -> i32 {
    (text.chars().count() as f64 * CHAR_W).ceil() as i32
}

/// **The decoder's width for the line under its name, and the line as it
/// is drawn**: wide enough to hold the line whole between the side bars,
/// from [`PART_W`] to [`PART_MOST`]; a line past the most is cut to the box
/// with [`CUT`], and its whole is returned for the line's `title`.
fn fitted(sub: &str) -> (i32, String, Option<String>) {
    let w = width_of(sub) + 2 * PART_INSET;
    if w <= PART_MOST {
        return (w.max(PART_W), sub.to_owned(), None);
    }
    let room = ((PART_MOST - 2 * PART_INSET) as f64 / CHAR_W).floor() as usize;
    let kept: String = sub.chars().take(room - CUT.len()).collect();
    (PART_MOST, format!("{kept}{CUT}"), Some(sub.to_owned()))
}

/// What a row says under its hash where no test passed against its files.
pub const UNTESTED_SAID: &str = "test not passed";

/// What a placed row's words keep from a part's box beside them.
const GAP: i32 = 6;

/// The most rows a free row passes over to stand clear of a placed card
/// and its lines; past them it takes its own row as before.
const SKIP_MOST: usize = 4;

/// The box a line of words in the `id` type takes, its baseline at `y`
/// and its anchor at `x`.
fn words_box(x: i32, y: i32, text: &str, anchor: &str) -> Rect {
    let w = width_of(text);
    let left = match anchor {
        "end" => x - w,
        "middle" => x - w / 2,
        _ => x,
    };
    Rect {
        x: left,
        y: y - 10,
        w,
        h: 14,
    }
}

/// Whether two boxes share any area.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Whether the straight line from `a` to `b` passes through the box
/// (Liang and Barsky's clip).
fn crosses(a: (i32, i32), b: (i32, i32), r: &Rect) -> bool {
    let (x, y) = (f64::from(a.0), f64::from(a.1));
    let (dx, dy) = (f64::from(b.0 - a.0), f64::from(b.1 - a.1));
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, x - f64::from(r.x)),
        (dx, f64::from(r.x + r.w) - x),
        (-dy, y - f64::from(r.y)),
        (dy, f64::from(r.y + r.h) - y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return false;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return false;
            }
            t1 = t1.min(t);
        }
    }
    true
}

/// **Where a block of words stands clear** of the parts' boxes and words:
/// the first of `tries` (one place per line of `texts`) whose every box
/// meets none and stays on the board; else the first moved sideways just
/// past an obstacle it meets, the nearest such move that is clear; else
/// the first as it is.
fn clear_of(obstacles: &[Rect], texts: &[&str], tries: &[Vec<(i32, i32)>]) -> Vec<(i32, i32)> {
    let boxes = |at: &[(i32, i32)]| -> Vec<Rect> {
        texts
            .iter()
            .zip(at)
            .map(|(text, &(x, y))| words_box(x, y, text, "middle"))
            .collect()
    };
    let clear = |at: &[(i32, i32)]| {
        boxes(at)
            .iter()
            .all(|b| b.x >= 0 && b.y >= 0 && !obstacles.iter().any(|o| overlaps(o, b)))
    };
    if let Some(at) = tries.iter().find(|at| clear(at)) {
        return at.clone();
    }
    let first = &tries[0];
    let mine = boxes(first);
    let left = mine.iter().map(|b| b.x).min().unwrap_or(0);
    let right = mine.iter().map(|b| b.x + b.w).max().unwrap_or(0);
    let mut moves: Vec<i32> = obstacles
        .iter()
        .filter(|o| mine.iter().any(|b| overlaps(o, b)))
        .flat_map(|o| [o.x - GAP - right, o.x + o.w + GAP - left])
        .collect();
    moves.sort_by_key(|d| (d.abs(), *d));
    moves
        .into_iter()
        .map(|d| first.iter().map(|&(x, y)| (x + d, y)).collect::<Vec<_>>())
        .find(|at| clear(at))
        .unwrap_or_else(|| first.clone())
}

/// A placed card's line: the point it starts at, the card's centre, and
/// the end it names.
type Wire<'a> = ((i32, i32), (i32, i32), &'a str);

/// **Where the platform stands for a count of rows**, each fixture at its
/// fixed place: the parts' top and height, state's port on the harness,
/// the state's top and the board's foot. The SPU stands beside the rows
/// from their top, so the state member stands under whichever is lower.
struct Stations {
    parts_y: i32,
    parts_h: i32,
    state_top: i32,
    state_port: i32,
    foot: i32,
}

fn stations(rows: i32) -> Stations {
    let parts_y = ROWS_TOP + 8;
    let parts_h = rows * ROW - 16;
    let state_top = (ROWS_TOP + rows * ROW + 40).max(parts_y + SPU_H + 40);
    Stations {
        parts_y,
        parts_h,
        state_top,
        state_port: state_top + 28,
        foot: state_top + 100,
    }
}

/// **The platform's own inputs to the layout** (child 8 of the board as
/// the agent's business process): each fixture's stored place by its
/// word, the centre of its box in the board's units, and what the tee
/// keeps, in words.
#[derive(Debug, Clone, Copy, Default)]
pub struct Platform<'a> {
    pub fixtures: &'a [(&'a str, i32, i32)],
    pub keeps: &'a str,
}

/// **Each fixture's box** (child 8): its fixed place for the rows, else
/// its stored place's centre. Moving one moves it alone: a connector
/// follows the SPU unless it was moved itself, and nothing else follows
/// another fixture, since each meets the harness by its own seam.
struct Fixtures {
    gate: Rect,
    harness: Rect,
    spu: Rect,
    connectors: [Rect; 4],
    tee: Rect,
    state: Rect,
}

fn fixtures_at(at: &Stations, x1: i32, spu_w: i32, moved: &[(&str, i32, i32)]) -> Fixtures {
    let place = |word: &str, r: Rect| -> Rect {
        match moved.iter().find(|(n, _, _)| *n == word) {
            Some(&(_, x, y)) => Rect {
                x: x - r.w / 2,
                y: y - r.h / 2,
                ..r
            },
            None => r,
        }
    };
    let state_bottom = at.state_top + 56;
    let gate = place(
        "gate",
        Rect {
            x: 0,
            y: at.parts_y,
            w: GATE_W,
            h: at.parts_h,
        },
    );
    let harness = place(
        "harness",
        Rect {
            x: x1,
            y: at.parts_y,
            w: HARNESS_W,
            h: state_bottom - at.parts_y,
        },
    );
    let band_right = x1 + HARNESS_W;
    let spu_fixed = Rect {
        x: band_right + ORGAN_GAP,
        y: at.parts_y,
        w: spu_w,
        h: SPU_H,
    };
    let state_x = spu_fixed.mid_x() - 50;
    let state = place(
        "state",
        Rect {
            x: state_x,
            y: at.state_top,
            w: 100,
            h: 56,
        },
    );
    let tee_cx = (band_right + state_x) / 2;
    let tee = place(
        "tee",
        Rect {
            x: tee_cx - TEE_W / 2,
            y: at.state_port - TEE_H / 2,
            w: TEE_W,
            h: TEE_H,
        },
    );
    let spu = place("spu", spu_fixed);
    let connectors = std::array::from_fn(|i| {
        place(
            CONNECTORS[i].0,
            Rect {
                x: spu.x + 12,
                y: spu.y + SPU_HEAD + i as i32 * CONNECTOR_STEP,
                w: spu_w - 24,
                h: CONNECTOR_H,
            },
        )
    });
    Fixtures {
        gate,
        harness,
        spu,
        connectors,
        tee,
        state,
    }
}

impl Fixtures {
    /// **Where a step's end meets the platform**: the side facing `toward`
    /// of the gate, of the harness (the decoder's end at the decoder
    /// connector's height, since the loop meets the harness alone), or of
    /// the tee for `state` and `tee` (child 8: nothing enters state except
    /// off the tee) and for `trace`, the end a card stored before child 8
    /// may name, the trace's line no longer drawn; none for an end the
    /// platform does not bear.
    fn anchor(&self, end: &str, toward: (i32, i32)) -> Option<(i32, i32)> {
        let face = |r: &Rect, y: i32| {
            let x = if toward.0 <= r.mid_x() {
                r.x
            } else {
                r.x + r.w
            };
            (x, y.clamp(r.y, r.y + r.h))
        };
        match end {
            "gate" => Some(face(&self.gate, self.gate.mid_y())),
            "harness" => Some(face(&self.harness, self.harness.y + self.gate.h / 2)),
            "decoder" => Some(face(&self.harness, self.connectors[1].mid_y())),
            "state" | "tee" | "trace" => Some(face(&self.tee, self.tee.mid_y())),
            _ => None,
        }
    }

    /// Every fixture's box, the state's rim to rim.
    fn boxes(&self) -> Vec<&Rect> {
        let mut all = vec![&self.gate, &self.harness, &self.spu, &self.tee, &self.state];
        all.extend(self.connectors.iter());
        all
    }
}

/// **A seam from one fixture to another** (child 8): from the side of
/// `from` facing `to`, at `y` held inside both, across to `to`'s facing
/// side, bending once halfway where the two heights differ; where the two
/// boxes overlap across, up or down between their facing edges.
fn seam(from: &Rect, to: &Rect, y: i32) -> String {
    let ey = y.clamp(to.y, to.y + to.h);
    let sy = ey.clamp(from.y, from.y + from.h);
    let across = |sx: i32, ex: i32| {
        if sy == ey {
            format!("M{sx} {sy} H{ex}")
        } else {
            let mx = (sx + ex) / 2;
            format!("M{sx} {sy} H{mx} V{ey} H{ex}")
        }
    };
    if to.x >= from.x + from.w {
        across(from.x + from.w, to.x)
    } else if to.x + to.w <= from.x {
        across(from.x, to.x + to.w)
    } else {
        let x = (from.x.max(to.x) + (from.x + from.w).min(to.x + to.w)) / 2;
        if to.y >= from.y + from.h {
            format!("M{x} {} V{}", from.y + from.h, to.y)
        } else {
            format!("M{x} {} V{}", from.y, to.y + to.h)
        }
    }
}

/// **The free rows** (the Planner's browser check of 2026-12-04): each row
/// with no stored place takes the first row from its own on that neither a
/// placed card nor a placed card's line crosses, its symbol and its words
/// counted, passing over at most [`SKIP_MOST`]; a placed row keeps its
/// index, as before. The parts' height follows the rows, and a placed
/// card's line may end at a free row, so the rows are taken again until
/// they hold, at most eight times.
fn free_rows(
    rows: &mut [Row<'_>],
    places: &[(&str, i32, i32)],
    platform: &dyn Fn(&Stations) -> Fixtures,
    (mid, hw): (i32, i32),
) {
    let Some(first) = rows.first().map(|r| r.at) else {
        return;
    };
    let placed_at = |name: &str| {
        places
            .iter()
            .find(|(n, _, _)| *n == name)
            .map(|&(_, x, y)| (x, y))
    };
    for _ in 0..8 {
        let count = rows.last().map(|r| r.at + 1).unwrap_or(0).max(1) as i32;
        let fx = platform(&stations(count));
        let centre = |r: &Row<'_>| {
            placed_at(r.name).unwrap_or((mid, ROWS_TOP + r.at as i32 * ROW + ROW / 2))
        };
        let mut lines: Vec<Wire<'_>> = Vec::new();
        let mut cards: Vec<Rect> = Vec::new();
        for r in rows.iter() {
            let Some(c) = placed_at(r.name) else {
                continue;
            };
            cards.push(Rect {
                x: c.0 - hw,
                y: c.1 - 30,
                w: 2 * hw,
                h: 76,
            });
            for end in [r.from, r.to] {
                let a = fx.anchor(end, c).or_else(|| {
                    (end != r.name)
                        .then(|| rows.iter().find(|o| o.name == end).map(centre))
                        .flatten()
                });
                if let Some(a) = a {
                    lines.push((a, c, end));
                }
            }
        }
        let mut next = first;
        let mut ats = Vec::with_capacity(rows.len());
        for r in rows.iter() {
            let mut at = next;
            if placed_at(r.name).is_none() {
                let w = (2 * hw).max(width_of(&r.ends));
                let h = if r.sha256.is_some() && !r.passed {
                    76
                } else {
                    62
                };
                let blocked = |at: usize| {
                    let yc = ROWS_TOP + at as i32 * ROW + ROW / 2;
                    let own = Rect {
                        x: mid - w / 2,
                        y: yc - 30,
                        w,
                        h,
                    };
                    lines
                        .iter()
                        .any(|&(a, b, end)| end != r.name && crosses(a, b, &own))
                        || cards.iter().any(|c| overlaps(c, &own))
                };
                at = (next..=next + SKIP_MOST)
                    .find(|&at| !blocked(at))
                    .unwrap_or(next);
            }
            ats.push(at);
            next = at + 1;
        }
        let held = rows.iter().zip(&ats).all(|(r, at)| r.at == *at);
        for (r, at) in rows.iter_mut().zip(ats) {
            r.at = at;
        }
        if held {
            return;
        }
    }
}

/// The words above an object's line: its place in the calling order and
/// its ends.
fn ends_said(n: usize, from: &str, to: &str) -> String {
    format!("{n}. {from} to {to}")
}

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

/// One row of the board: an object, numbered in calling order and with
/// its hash, or a drawn card, with neither.
struct Row<'a> {
    id: &'a str,
    name: &'a str,
    symbol: Symbol,
    from: &'a str,
    to: &'a str,
    ends: String,
    number: Option<usize>,
    sha256: Option<&'a str>,
    passed: bool,
    /// The row's place on the board, from 0.
    at: usize,
    /// An object's state against the drawing; none for a drawn card.
    against: Option<Against>,
    /// **Its place in the lane**, from 0, where no step drew it and no
    /// person has moved it.
    lane: Option<usize>,
    /// A drawn card drawing no ask yet.
    no_asks: bool,
    /// Its card writes state: its line goes to the tee (child 8).
    writes: bool,
}

/// **A selection's link**: `page`, the page's own address with any query
/// member a selection keeps (the strip's tab), with the `object` member
/// naming `id` and the board's anchor.
pub fn select_href(page: &str, id: &str) -> String {
    let join = if page.contains('?') { '&' } else { '?' };
    format!("{page}{join}object={id}#board")
}

/// **A wire's link on the board and in Details** (child 6): the page's
/// address with the query member `wire` naming its `bw-` identity, so
/// Details holds its Contract card.
pub fn wire_href(page: &str, id: &str) -> String {
    let join = if page.contains('?') { '&' } else { '?' };
    format!("{page}{join}wire={id}#board")
}

/// **The board for these objects**, in calling order, then these drawn
/// cards. `decoder` is the line under the decoder's name; `selected` the
/// `ob-` or `dr-` identity of the selected object or card, if any; `page`
/// the page's own address with any member a selection keeps, each one's
/// link that address with it named ([`select_href`]). The
/// drawn cards take the rows after the objects, or after the board's words
/// where no assembly made the head. `places` are the stored places, each a
/// name and its symbol's centre (act J3, child 2): a placed row is drawn
/// there, with a line from each end it declares that the board draws, a
/// platform part or another row, to its symbol and on. Each fixture stands
/// at its fixed place and the tee keeps the ruled default; see
/// [`lay_out_with`].
pub fn lay_out(
    objects: &[Placed<'_>],
    sketches: &[Sketched<'_>],
    places: &[(&str, i32, i32)],
    made: Made,
    decoder: &str,
    selected: Option<&str>,
    page: &str,
) -> Board {
    let platform = Platform {
        fixtures: &[],
        keeps: crate::surfaces::loop_parts::TEE_RULED_DEFAULT,
    };
    lay_out_with(
        objects, sketches, places, &platform, made, decoder, selected, page,
    )
}

/// **The board, each fixture at its stored place where it has one** (child
/// 8 of the board as the agent's business process), and the tee's line
/// saying what it keeps, as [`lay_out`] otherwise.
#[allow(clippy::too_many_arguments)]
pub fn lay_out_with(
    objects: &[Placed<'_>],
    sketches: &[Sketched<'_>],
    places: &[(&str, i32, i32)],
    platform: &Platform<'_>,
    made: Made,
    decoder: &str,
    selected: Option<&str>,
    page: &str,
) -> Board {
    // **Every row, in its order**: the assembly's objects in calling order,
    // numbered; then the objects it does not name, unnumbered (act J3,
    // child 3); then the drawn cards. Where no assembly made the head, no
    // assembled object is drawn, and the board's words stand under the
    // trace line, clear of every part (the Planner's browser check of
    // 2026-12-04).
    let drawn: Vec<&Placed<'_>> = objects
        .iter()
        .filter(|o| !o.assembled || made == Made::Assembled)
        .collect();
    // **Code no step drew stands in the lane** at the board's edge (the
    // board as the business process, child 5), unless a person moved it or
    // the assembly that made the head names it: an assembled object keeps
    // its numbered row with the hold mark, so a loop saved before drawn
    // cards still reads as a loop (the Planner's answer of 2026-12-08);
    // every other row keeps the frame's order.
    let mut rows_of: Vec<Row<'_>> = Vec::new();
    let mut lane_of: Vec<Row<'_>> = Vec::new();
    for (i, o) in drawn.iter().enumerate() {
        let number = o.assembled.then_some(i + 1);
        let row = Row {
            id: o.object_id,
            name: o.name,
            symbol: o.symbol,
            from: o.from,
            to: o.to,
            ends: match number {
                Some(n) => ends_said(n, o.from, o.to),
                None => format!("{} to {}", o.from, o.to),
            },
            number,
            sha256: Some(o.sha256),
            passed: o.passed,
            at: 0,
            against: Some(o.against),
            lane: None,
            no_asks: false,
            writes: o.writes,
        };
        let moved = places.iter().any(|(name, _, _)| *name == o.name);
        if o.against == Against::NoStep && !moved && number.is_none() {
            lane_of.push(row);
        } else {
            rows_of.push(row);
        }
    }
    for (k, r) in rows_of.iter_mut().enumerate() {
        r.at = k;
    }
    for (k, r) in lane_of.iter_mut().enumerate() {
        r.lane = Some(k);
    }
    let first_sketch = rows_of.len();
    rows_of.extend(sketches.iter().enumerate().map(|(j, k)| Row {
        id: k.sketch_id,
        name: k.name,
        symbol: k.symbol,
        from: k.from,
        to: k.to,
        ends: step_ends_said(k.from, k.to),
        number: None,
        sha256: None,
        passed: false,
        at: first_sketch + j,
        against: None,
        lane: None,
        no_asks: k.no_asks,
        writes: k.writes,
    }));
    let symbol_w = rows_of
        .iter()
        .chain(lane_of.iter())
        .map(|o| width_of(o.name) + 24)
        .max()
        .unwrap_or(0)
        .max(72);
    let ends_w = rows_of
        .iter()
        .chain(lane_of.iter())
        .map(|o| width_of(&o.ends) + 16)
        .max()
        .unwrap_or(0)
        .min(LINE_MOST);
    let line_w = (symbol_w + 2 * LEG).max(ends_w).max(LINE_LEAST);
    let x0 = GATE_W;
    let x1 = x0 + line_w;
    let (model_w, model_sub, model_whole) = fitted(decoder);
    let spu_w = model_w.max(SPU_LEAST);
    let fixtures_for = |at: &Stations| fixtures_at(at, x1, spu_w, platform.fixtures);
    free_rows(
        &mut rows_of,
        places,
        &fixtures_for,
        (x0 + line_w / 2, symbol_w / 2),
    );
    let rows = rows_of.last().map(|r| r.at + 1).unwrap_or(0).max(1) as i32;
    let lane_n = lane_of.len() as i32;
    rows_of.extend(lane_of);
    let at = stations(rows);
    let parts_y = at.parts_y;
    let parts_h = at.parts_h;
    let fx = fixtures_for(&at);
    let part = |r: &Rect, name: &'static str, sub: String, whole: Option<String>| Part {
        at: r.clone(),
        bar_left: r.x + 10,
        bar_right: r.x + r.w - 10,
        cx: r.mid_x(),
        label_y: r.y + parts_h / 2 - 4,
        sub_y: r.y + parts_h / 2 + 14,
        name,
        sub,
        whole,
    };
    let gate = part(&fx.gate, "gate", "the door".to_owned(), None);
    let harness = Band {
        at: fx.harness.clone(),
        cx: fx.harness.mid_x(),
        label_y: fx.harness.y + fx.harness.h + 16,
    };
    let connectors = CONNECTORS
        .iter()
        .zip(fx.connectors.iter())
        .map(|(&(part, words), r)| {
            let dormant = part == "ste100";
            Connector {
                part,
                at: r.clone(),
                words,
                words_x: r.x + 12,
                words_y: r.y + 18,
                line: (!dormant).then(|| seam(&fx.harness, r, r.mid_y())),
                dormant,
            }
        })
        .collect();
    let spu = Spu {
        at: fx.spu.clone(),
        cx: fx.spu.mid_x(),
        label_y: fx.spu.y + 20,
        sub_y: fx.spu.y + 38,
        sub: model_sub,
        whole: model_whole,
        connectors,
    };
    // **The loop's frame ends at the harness**: the band stands across its
    // right edge, as the gate stands across its left, so the loop meets
    // the platform at those two alone, wherever an operator moved either
    // (child 8).
    // **Its edges are the two fixtures' centres** (CodeRabbit on #370),
    // whichever stands left, so a moved harness stays on an edge.
    let frame_x = gate.cx.min(harness.cx);
    let frame_right = gate.cx.max(harness.cx);
    // **The gate's seam** runs over both to the harness, above whichever
    // stands higher.
    let seam_y = fx.gate.y.min(fx.harness.y) - (parts_y - SEAM_Y);
    let frame_top = FRAME_TOP.min(seam_y - (SEAM_Y - FRAME_TOP));
    let gate_seam = Line {
        d: format!(
            "M{} {} V{seam_y} H{} V{}",
            gate.cx, fx.gate.y, harness.cx, fx.harness.y
        ),
        words: GATE_SEAM_SAID,
        x: (gate.cx + harness.cx) / 2,
        y: seam_y - 6,
        anchor: "middle",
    };
    // **The tee on state's seam** (child 8): the harness's seam to it, and
    // its one line on to the state member, saying what it keeps.
    let state_seam = seam(&fx.harness, &fx.tee, fx.tee.mid_y());
    let tee_line = seam(&fx.tee, &fx.state, fx.tee.mid_y());
    let keeps_said = format!("keeps: {}", platform.keeps);
    let (keeps, whole) = if keeps_said.chars().count() > KEEPS_MOST {
        let cut: String = keeps_said.chars().take(KEEPS_MOST - CUT.len()).collect();
        (format!("{cut}{CUT}"), Some(keeps_said))
    } else {
        (keeps_said, None)
    };
    let tee = Tee {
        at: fx.tee.clone(),
        label_y: fx.tee.mid_y() + 5,
        seam: state_seam.clone(),
        line: tee_line.clone(),
        keeps,
        whole,
        keeps_x: fx.tee.x,
        keeps_y: fx.tee.y + fx.tee.h + 48,
    };
    let (sx, state_top) = (fx.state.x, fx.state.y);
    let cx = fx.state.mid_x();
    let state_bottom = state_top + 56;
    let state = Cylinder {
        at: fx.state.clone(),
        body: format!("M{sx} {state_top} v44 a50 12 0 0 0 100 0 v-44 a50 12 0 0 0 -100 0 z"),
        rim: format!("M{sx} {state_top} a50 12 0 0 0 100 0"),
        cx,
        label_y: state_top + 30,
    };
    let foot = at.foot;
    // **The stored prompt at load** goes from the state member to the
    // front through the tee and the harness, on state's seam, its words
    // beside the member.
    let prompt = Line {
        d: format!("{state_seam} {tee_line}"),
        words: "at load: the stored prompt to the front",
        x: sx + 108,
        y: fx.state.y + 32,
        anchor: "start",
    };
    let right_edge = fx
        .boxes()
        .iter()
        .map(|r| r.x + r.w)
        .chain([
            prompt.x + width_of(prompt.words),
            tee.keeps_x + width_of(&tee.keeps),
        ])
        .max()
        .unwrap_or(0)
        + 24;
    let hw = symbol_w / 2;
    let mid = x0 + line_w / 2;
    // **The lane** stands past everything the platform draws on the right.
    let lane_x = right_edge + 32 + hw;
    let lane = (lane_n > 0).then(|| Lane {
        at: Rect {
            x: lane_x - hw - 16,
            y: ROWS_TOP - 4,
            w: 2 * hw + 32,
            h: lane_n * ROW + 8,
        },
        label_x: lane_x,
        label_y: ROWS_TOP - 12,
    });
    // **Each row's centre**: its stored place where it has one (act J3,
    // child 2), else its place in the lane, else its fixed row's on the
    // line between the parts.
    let centre = |o: &Row<'_>| -> (i32, i32, bool) {
        match (places.iter().find(|(name, _, _)| *name == o.name), o.lane) {
            (Some((_, x, y)), _) => (*x, *y, true),
            (None, Some(k)) => (lane_x, ROWS_TOP + k as i32 * ROW + ROW / 2, false),
            (None, None) => (mid, ROWS_TOP + o.at as i32 * ROW + ROW / 2, false),
        }
    };
    // **Where an end meets the board**: a fixture's facing side (the tee's
    // for state, child 8), or another row's centre; an end the board does
    // not draw has none.
    let anchor = |end: &str, own: &str, at: (i32, i32)| -> Option<(i32, i32)> {
        fx.anchor(end, at).or_else(|| {
            (end != own)
                .then(|| {
                    rows_of.iter().find(|r| r.name == end).map(|r| {
                        let (x, y, _) = centre(r);
                        (x, y)
                    })
                })
                .flatten()
        })
    };
    // **The point of a symbol's edge facing `toward`**: its side, or its top
    // or foot where the point stands within its width.
    let edge = |at: (i32, i32), toward: (i32, i32)| -> (i32, i32) {
        let (x, y) = at;
        if (toward.0 - x).abs() <= hw {
            if toward.1 < y {
                (x, y - 12)
            } else {
                (x, y + 12)
            }
        } else if toward.0 < x {
            (x - hw, y)
        } else {
            (x + hw, y)
        }
    };
    let said = match made {
        Made::Assembled => None,
        Made::Text => Some(&SAVED_AS_TEXT[..]),
        Made::Unsaved => Some(&NONE_SAVED[..]),
    };
    // **The board's words**: under the board's foot, centred in the frame,
    // whose width holds them where the line between the parts does not.
    let words: Vec<Words> = said
        .map(|lines| {
            lines
                .iter()
                .enumerate()
                .map(|(i, text)| Words {
                    x: (frame_x + frame_right) / 2,
                    y: foot + WORDS_UNDER + i as i32 * 18,
                    text,
                })
                .collect()
        })
        .unwrap_or_default();
    // **What a placed row's words keep clear of**: the platform's boxes,
    // the state's, and the words the board draws of its own.
    let mut obstacles = vec![
        gate.at.clone(),
        harness.at.clone(),
        spu.at.clone(),
        tee.at.clone(),
        Rect {
            x: cx - 50,
            y: state_top - 12,
            w: 100,
            h: state_bottom - state_top + 24,
        },
    ];
    for l in [&prompt, &gate_seam] {
        obstacles.push(words_box(l.x, l.y, l.words, l.anchor));
    }
    obstacles.push(words_box(tee.keeps_x, tee.keeps_y, &tee.keeps, "start"));
    // **Where an unplaced row's legs meet the gate and the harness**: their
    // facing sides at the row's height, held inside each (child 8, so a
    // moved fixture keeps its lines).
    // **The side facing the row** (CodeRabbit on #370): the gate's right
    // and the harness's left where the row stands between them, as by
    // default, and the other side where an operator moved one past it.
    let gate_side = |mid: i32| {
        if mid >= fx.gate.mid_x() {
            fx.gate.x + fx.gate.w
        } else {
            fx.gate.x
        }
    };
    let harness_side = |mid: i32| {
        if mid <= fx.harness.mid_x() {
            fx.harness.x
        } else {
            fx.harness.x + fx.harness.w
        }
    };
    let held = |r: &Rect, y: i32| y.clamp(r.y, r.y + r.h);
    for w in &words {
        obstacles.push(words_box(w.x, w.y, w.text, "middle"));
    }
    let objects = rows_of
        .iter()
        .map(|o| {
            let sketch = o.sha256.is_none();
            let (mid, y, placed) = centre(o);
            let is_selected = selected == Some(o.id);
            // **Its legs**: placed, a line from each end it declares that the
            // board draws, to its symbol and on; unplaced, the line between
            // the gate and the decoder alone, toward its `to`, as before.
            let (spans, leg_in, leg_out, hit) = if placed {
                let from = anchor(o.from, o.name, (mid, y));
                let to = anchor(o.to, o.name, (mid, y));
                match (from, to) {
                    (Some(a), Some(b)) => {
                        let (p, q) = (edge((mid, y), a), edge((mid, y), b));
                        (
                            true,
                            format!("M{} {} L{} {}", a.0, a.1, p.0, p.1),
                            format!("M{} {} L{} {}", q.0, q.1, b.0, b.1),
                            format!("M{} {y} H{}", mid - hw, mid + hw),
                        )
                    }
                    _ => (
                        false,
                        String::new(),
                        String::new(),
                        format!("M{} {y} H{}", mid - hw, mid + hw),
                    ),
                }
            } else if o.lane.is_some() || o.from.is_empty() || o.to.is_empty() {
                // **In the lane** no step's line is drawn: its ends are said
                // in words alone. **A step with an end left empty** (the
                // Planner's headless drive of 2026-12-08) draws no card's
                // line either: its wires draw its connections.
                (
                    false,
                    String::new(),
                    String::new(),
                    format!("M{} {y} H{}", mid - hw, mid + hw),
                )
            } else {
                let leftward = o.to == "gate";
                let spans = matches!((o.from, o.to), ("gate", "decoder") | ("decoder", "gate"));
                let at_gate = (gate_side(mid), held(&fx.gate, y));
                let at_harness = (harness_side(mid), held(&fx.harness, y));
                let (start, end) = if leftward {
                    (at_harness, at_gate)
                } else {
                    (at_gate, at_harness)
                };
                let (near, far) = if leftward {
                    (mid + hw, mid - hw)
                } else {
                    (mid - hw, mid + hw)
                };
                let leg_in = if start.1 == y {
                    format!("M{} {y} H{near}", start.0)
                } else {
                    format!("M{} {} L{near} {y}", start.0, start.1)
                };
                let leg_out = if end.1 == y {
                    format!("M{far} {y} H{}", end.0)
                } else {
                    format!("M{far} {y} L{} {}", end.0, end.1)
                };
                (
                    spans,
                    leg_in,
                    leg_out,
                    if spans {
                        format!("M{} {y} H{}", start.0, end.0)
                    } else {
                        format!("M{} {y} H{}", mid - hw, mid + hw)
                    },
                )
            };
            // **A step that writes state draws its line to the tee**, never
            // straight to state (child 8): a placed step's leg to `state`
            // already ends there; every other one writing state, out of the
            // lane, takes a line of its own from its symbol's edge.
            let leg_at_tee = placed
                && spans
                && [o.from, o.to]
                    .iter()
                    .any(|e| matches!(*e, "state" | "tee" | "trace"));
            let tee_kept = (o.writes && o.lane.is_none()).then(|| {
                let t = fx.anchor("tee", (mid, y)).unwrap_or((mid, y));
                let p = edge((mid, y), t);
                format!("M{} {} L{} {}", p.0, p.1, t.0, t.1)
            });
            let to_tee = tee_kept.clone().filter(|_| !leg_at_tee);
            let points = symbol_points(o.symbol, mid, y, hw);
            let mut class = "object".to_owned();
            if sketch {
                class.push_str(" sketch");
            } else if !o.passed {
                class.push_str(" untested");
            }
            if is_selected {
                class.push_str(" selected");
            }
            let mut aria = match o.number {
                Some(n) => format!(
                    "object {n}, {}, {}, from {} to {}",
                    o.name,
                    symbol_said(o.symbol),
                    o.from,
                    o.to
                ),
                None if !sketch => format!(
                    "saved object {}, {}, from {} to {}, {NOT_ASSEMBLED}",
                    o.name,
                    symbol_said(o.symbol),
                    o.from,
                    o.to
                ),
                None => format!(
                    "drawn card {}, {}, {}, {}",
                    o.name,
                    symbol_said(o.symbol),
                    if o.from.is_empty() || o.to.is_empty() {
                        o.ends.clone()
                    } else {
                        format!("from {} to {}", o.from, o.to)
                    },
                    if o.no_asks {
                        DRAWN_NO_ASKS
                    } else {
                        NO_CODE_YET
                    }
                ),
            };
            if !sketch && !o.passed {
                aria.push_str(", its test not passed");
            }
            // **A state that holds the eye is said in the label too**; a
            // drawn card says no code yet, and drawn and coded is the rest.
            let (state, hold) = against_said(o.against);
            if hold {
                aria.push_str(", ");
                aria.push_str(state);
            }
            if is_selected {
                aria.push_str(", selected");
            }
            let hash = match o.sha256 {
                Some(sha256) => format!("sha256 {}", sha256.get(..12).unwrap_or(sha256)),
                // A drawn card's state stands in its hash's place.
                None if o.no_asks => DRAWN_NO_ASKS.to_owned(),
                None => DRAWN_NO_CODE.to_owned(),
            };
            let untested = !sketch && !o.passed;
            // **A placed row's words stand clear** of the parts: its ends
            // above, moved aside where they meet one; its hash and the
            // untested line under it, else above its ends, else aside.
            let (ends_at, under) = if placed {
                let ends_at = clear_of(&obstacles, &[&o.ends], &[vec![(mid, y - 20)]])[0];
                let mut texts = vec![hash.as_str()];
                if untested {
                    texts.push(UNTESTED_SAID);
                }
                if !sketch {
                    texts.push(state);
                }
                let n = texts.len();
                let low = vec![(mid, y + 28), (mid, y + 42), (mid, y + 56)][..n].to_vec();
                let high = vec![(mid, y - 34), (mid, y - 48), (mid, y - 62)][..n].to_vec();
                (ends_at, clear_of(&obstacles, &texts, &[low, high]))
            } else if untested {
                (
                    (mid, y - 20),
                    vec![(mid, y + 28), (mid, y + 42), (mid, y + 56)],
                )
            } else {
                ((mid, y - 20), vec![(mid, y + 28), (mid, y + 42)])
            };
            let untested_at = if untested {
                under.get(1).copied().unwrap_or((mid, y + 42))
            } else {
                (mid, y + 42)
            };
            let state_at = if sketch {
                under[0]
            } else {
                under.last().copied().unwrap_or((mid, y + 42))
            };
            Drawn {
                href: select_href(page, o.id),
                class,
                aria,
                hit,
                spans,
                leg_in,
                leg_out,
                marker: if is_selected {
                    "arrow-selected"
                } else {
                    "arrow"
                },
                points,
                cx: mid,
                cy: y,
                name: o.name.to_owned(),
                name_y: y + 4,
                ends: o.ends.clone(),
                ends_x: ends_at.0,
                ends_y: ends_at.1,
                hash,
                hash_x: under[0].0,
                hash_y: under[0].1,
                untested,
                untested_x: untested_at.0,
                untested_y: untested_at.1,
                sketch,
                state,
                state_x: state_at.0,
                state_y: state_at.1,
                hold,
                hold_cx: state_at.0 - width_of(state) / 2 - 10,
                to_tee,
                tee_kept,
                decision: o.symbol == Symbol::Decision,
            }
        })
        .collect::<Vec<Drawn>>();
    // **The frame holds its words, and the gate and the harness** wherever
    // an operator moved them (child 8).
    // **And every row placed within its width** (CodeRabbit on #370): its
    // symbol and the words above and under it, with a margin, so a drop
    // inside the frame stands inside it.
    let inside: Vec<&Drawn> = rows_of
        .iter()
        .zip(&objects)
        .filter(|(r, o)| centre(r).2 && o.cx >= frame_x && o.cx <= frame_right)
        .map(|(_, o)| o)
        .collect();
    let frame_bottom = words
        .last()
        .map_or(foot + 24, |w| w.y + 20)
        .max(harness.label_y + 16)
        .max(fx.gate.y + fx.gate.h + 16)
        .max(
            inside
                .iter()
                .map(|o| (o.cy + 14).max(o.hash_y).max(o.untested_y).max(o.state_y) + 16)
                .max()
                .unwrap_or(0),
        );
    // **Its words above it too** (CodeRabbit's second pass on #370): where
    // `clear_of` set its hash, its state or its untested mark above the
    // symbol, each as drawn, a word standing 10 above its baseline.
    let frame_top = inside
        .iter()
        .map(|o| {
            let mut top = (o.cy - 14).min(o.ends_y - 10).min(o.hash_y - 10);
            if !o.sketch {
                top = top.min(o.state_y - 10);
            }
            if o.untested {
                top = top.min(o.untested_y - 10);
            }
            top - 16
        })
        .fold(frame_top, i32::min);
    // **The drawing holds every placed row**, its words above and under it.
    let width = objects
        .iter()
        .map(|o| {
            (o.cx + hw)
                .max(o.ends_x + width_of(&o.ends) / 2)
                .max(o.hash_x + width_of(&o.hash) / 2)
                .max(o.state_x + width_of(o.state) / 2)
                + 24
        })
        .fold(right_edge, i32::max)
        .max(lane.as_ref().map_or(0, |l| l.at.x + l.at.w + 24));
    let height = objects
        .iter()
        .map(|o| (o.cy + 42).max(o.hash_y).max(o.untested_y).max(o.state_y) + 24)
        .fold(frame_bottom + 24, i32::max)
        .max(lane.as_ref().map_or(0, |l| l.at.y + l.at.h + 24))
        .max(fx.boxes().iter().map(|r| r.y + r.h + 40).max().unwrap_or(0))
        .max(tee.keeps_y + 24);
    // **And its least extents**, past the origin where a row is placed near
    // the top or the left edge: its symbol's half width and height, and its
    // words, each with the margin the far edges take.
    let min_x = objects
        .iter()
        .map(|o| {
            (o.cx - hw)
                .min(o.ends_x - width_of(&o.ends) / 2)
                .min(o.hash_x - width_of(&o.hash) / 2)
                .min(o.hold_cx - 6)
                - 24
        })
        .fold(0, i32::min)
        // **A fixture moved past the left edge** is held whole with the
        // margin; the gate at its fixed place stands on the edge as before.
        .min(
            fx.boxes()
                .iter()
                .map(|r| if r.x < 0 { r.x - 24 } else { 0 })
                .min()
                .unwrap_or(0),
        );
    let min_y = objects
        .iter()
        .map(|o| {
            (o.cy - 14)
                .min(o.ends_y - 10)
                .min(o.hash_y - 10)
                .min(o.untested_y - 10)
                .min(o.state_y - 10)
                - 24
        })
        .fold(0, i32::min)
        .min(fx.boxes().iter().map(|r| r.y - 24).min().unwrap_or(0))
        .min(gate_seam.y - 40);
    Board {
        min_x,
        min_y,
        width,
        height,
        frame: Rect {
            x: frame_x,
            y: frame_top,
            w: frame_right - frame_x,
            h: frame_bottom - frame_top,
        },
        frame_label_x: frame_x + 16,
        frame_label_y: frame_top + 22,
        gate,
        harness,
        spu,
        gate_seam,
        state_seam,
        tee,
        state,
        prompt,
        foot,
        objects,
        words,
        half_w: hw,
        wires: Vec::new(),
        lane,
        notes: Vec::new(),
        proposal: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A placed object of the tests: gate to decoder, passed, unassembled.
    fn step<'a>(name: &'a str, symbol: Symbol, against: Against) -> Placed<'a> {
        Placed {
            writes: false,
            object_id: name,
            name,
            symbol,
            from: "gate",
            to: "decoder",
            sha256: "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899",
            passed: true,
            assembled: false,
            against,
        }
    }

    /// **Code no step drew stands in the lane** at the board's edge (Spec
    /// 6.3, drawing against code): right of everything the platform draws,
    /// one column, under the lane's box, with the hold mark and its words;
    /// a step drawn and coded stays on the line with its own words and no
    /// hold mark. A code-only object a person has moved stands where they
    /// put it, still marked.
    ///
    /// Perturbation: drop the lane, and the code-only object stands on the
    /// line between the parts.
    #[test]
    fn code_no_step_drew_stands_in_the_lane() {
        let objects = [
            step("agreed", Symbol::Process, Against::Coded),
            step("lone", Symbol::Process, Against::NoStep),
            step("other", Symbol::Process, Against::Otherwise),
        ];
        let board = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
        let lane = board.lane.as_ref().expect("the lane");
        let named = |name: &str| board.objects.iter().find(|o| o.name == name).unwrap();
        let (agreed, lone, other) = (named("agreed"), named("lone"), named("other"));
        let platform_right = board.spu.at.x + board.spu.at.w;
        assert!(
            lone.cx > platform_right,
            "{} beside {platform_right}",
            lone.cx
        );
        assert!(
            lane.at.x < lone.cx - board.half_w && lone.cx + board.half_w < lane.at.x + lane.at.w
        );
        assert!(agreed.cx < board.harness.at.x, "on the line");
        assert_eq!(agreed.cx, other.cx, "both on the line");
        assert!(board.width >= lane.at.x + lane.at.w);
        assert_eq!(
            [
                (agreed.state, agreed.hold),
                (lone.state, lone.hold),
                (other.state, other.hold)
            ],
            [
                (DRAWN_AND_CODED, false),
                (CODE_NO_STEP_DREW, true),
                (CODE_SAYS_OTHERWISE, true),
            ]
        );
        assert!(lone.aria.ends_with(CODE_NO_STEP_DREW), "{}", lone.aria);
        let moved = lay_out(
            &objects,
            &[],
            &[("lone", 300, 120)],
            Made::Assembled,
            "a model",
            None,
            "/p",
        );
        assert!(moved.lane.is_none(), "no code-only object left unplaced");
        let lone = moved.objects.iter().find(|o| o.name == "lone").unwrap();
        assert_eq!((lone.cx, lone.cy), (300, 120));
        assert!(lone.hold);
        // **An assembled object keeps its row** (the Planner's answer of
        // 2026-12-08): a loop saved before drawn cards still reads as a
        // loop, each object numbered on the line with the hold mark, and no
        // lane is drawn for it. Perturbation: send every code-only object to
        // the lane, and the assembled one leaves the line.
        let mut old = step("put_turn", Symbol::Process, Against::NoStep);
        old.assembled = true;
        let board = lay_out(&[old], &[], &[], Made::Assembled, "a model", None, "/p");
        assert!(board.lane.is_none(), "an assembled object is no lane's");
        let o = &board.objects[0];
        assert!(o.cx < board.harness.at.x, "on the line");
        assert!(o.hold && o.state == CODE_NO_STEP_DREW);
        assert!(o.ends.starts_with("1."), "numbered: {}", o.ends);
    }

    /// **A step with no ends and no asks draws no card's line** (the
    /// Planner's headless drive of 2026-12-08): unplaced or placed, its
    /// ends are said as its wires' and its state as no asks or code yet,
    /// where a step with both ends keeps its card's lines.
    ///
    /// Perturbation: draw the card's lines whatever its ends, and the bare
    /// step's run from the gate across the board.
    #[test]
    fn a_step_with_no_ends_draws_no_cards_line() {
        let bare = Sketched {
            writes: false,
            sketch_id: "dr-1",
            name: "check_room",
            symbol: Symbol::Decision,
            from: "",
            to: "",
            no_asks: true,
        };
        let full = Sketched {
            writes: false,
            sketch_id: "dr-2",
            name: "keep_note",
            from: "gate",
            to: "decoder",
            no_asks: false,
            ..bare
        };
        let board = lay_out(
            &[],
            &[bare, full],
            &[],
            Made::Unsaved,
            "a model",
            None,
            "/p",
        );
        let named = |name: &str| board.objects.iter().find(|o| o.name == name).unwrap();
        let (b, f) = (named("check_room"), named("keep_note"));
        assert!(
            b.leg_in.is_empty() && b.leg_out.is_empty(),
            "{} {}",
            b.leg_in,
            b.leg_out
        );
        assert!(!f.leg_in.is_empty() && !f.leg_out.is_empty());
        assert_eq!(
            (b.ends.as_str(), b.hash.as_str()),
            (ENDS_BY_WIRES, DRAWN_NO_ASKS)
        );
        assert_eq!(f.hash, DRAWN_NO_CODE);
        assert!(
            b.aria
                .ends_with(&format!("{ENDS_BY_WIRES}, {DRAWN_NO_ASKS}")),
            "{}",
            b.aria
        );
    }

    /// **A decision drawn with two ways out says it is a chain** (the
    /// Planner's answer 3 of 2026-12-08): the note stands over the decision
    /// alone, not over a decision with one way out or a process with two.
    ///
    /// Perturbation: drop the chain note, and the board holds none.
    #[test]
    fn a_decision_with_two_ways_out_says_it_is_a_chain() {
        let objects = [
            step("check_room", Symbol::Decision, Against::Coded),
            step("put_turn", Symbol::Process, Against::Coded),
            step("reply", Symbol::Process, Against::Coded),
            step("ask_more", Symbol::Decision, Against::Coded),
        ];
        let mut board = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
        let wire = |from, to, label| WireEnds {
            from,
            to,
            label,
            href: None,
            selected: false,
        };
        draw_wires(
            &mut board,
            &[
                wire("check_room", "put_turn", Some("room")),
                wire("check_room", "reply", Some("full")),
                wire("put_turn", "reply", None),
                wire("put_turn", "ask_more", None),
                wire("ask_more", "reply", Some("done")),
            ],
        );
        let decision = &board.objects[0];
        assert_eq!(
            board.notes,
            vec![Words {
                x: decision.cx,
                y: decision.cy - 36,
                text: CHAIN_NOTE,
            }]
        );
        assert_eq!(
            CHAIN_NOTE,
            "assembled as a chain: this branch is inside the step's own code"
        );
    }

    /// **A row placed at the board's edge is held whole in the drawing**
    /// (the review of 2026-12-04): a row moved to the top or the left edge
    /// reaches past the origin, and the drawing's origin moves past it, its
    /// symbol and words with their margin; a board with no row placed keeps
    /// its origin at 0.
    ///
    /// Perturbation: keep the origin at 0, and the row's top and its words
    /// stand outside the view box.
    #[test]
    fn a_row_placed_at_the_edge_is_held_whole_in_the_drawing() {
        let objects = vec![Placed {
            writes: false,
            object_id: "ob-1",
            name: "put_turn",
            symbol: Symbol::Process,
            from: "gate",
            to: "decoder",
            sha256: "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899",
            passed: false,
            assembled: true,
            against: Against::Coded,
        }];
        let unplaced = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
        assert_eq!(
            (unplaced.min_x, unplaced.min_y),
            (0, 0),
            "no row past the origin"
        );
        let board = lay_out(
            &objects,
            &[],
            &[("put_turn", 0, 0)],
            Made::Assembled,
            "a model",
            None,
            "/p",
        );
        let put = &board.objects[0];
        let hw = (width_of("put_turn") + 24) / 2;
        assert!(
            board.min_x <= put.cx - hw - 24,
            "{} {}",
            board.min_x,
            put.cx
        );
        assert!(board.min_x <= put.ends_x - width_of(&put.ends) / 2);
        assert!(
            board.min_y <= put.cy - 14 - 24,
            "its symbol's top: {}",
            board.min_y
        );
        assert!(
            board.min_y <= put.ends_y - 10,
            "its ends' words: {}",
            board.min_y
        );
        assert!(board.width > 0 && board.height > 0);
    }

    /// **A selection's link keeps the members it is given**: the page's own
    /// address gains `object`, and one carrying the strip's tab keeps it.
    #[test]
    fn a_selections_link_keeps_the_strips_tab() {
        assert_eq!(select_href("/p", "ob-1"), "/p?object=ob-1#board");
        assert_eq!(
            select_href("/p?strip=talk", "dr-1"),
            "/p?strip=talk&object=dr-1#board"
        );
    }

    /// **A placed row is drawn at its place, with a line from each end the
    /// board draws** (act J3, child 2): its symbol centred on the stored
    /// point; from the gate's side to its symbol's facing side and on to
    /// another row's centre where its `to` names that row; with no line
    /// where an end names nothing the board draws; and the drawing grows to
    /// hold a place past the frame.
    ///
    /// Perturbations: keep a placed row on its fixed row, and its centre is
    /// not its place; anchor a row's end at the row itself, and the line does
    /// not reach the row it names.
    #[test]
    fn a_placed_row_is_drawn_at_its_place_with_its_lines() {
        let objects = vec![
            Placed {
                writes: false,
                object_id: "ob-1",
                name: "put_turn",
                symbol: Symbol::Process,
                from: "gate",
                to: "check_room",
                sha256: "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899",
                passed: true,
                assembled: true,
                against: Against::Coded,
            },
            Placed {
                writes: false,
                object_id: "ob-2",
                name: "check_room",
                symbol: Symbol::Decision,
                from: "put_turn",
                to: "elsewhere",
                sha256: "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899",
                passed: true,
                assembled: true,
                against: Against::Coded,
            },
        ];
        let places = [("put_turn", 300, 120), ("check_room", 2600, 900)];
        let board = lay_out(
            &objects,
            &[],
            &places,
            Made::Assembled,
            "a model",
            None,
            "/p",
        );
        let (put, room) = (&board.objects[0], &board.objects[1]);
        assert_eq!((put.cx, put.cy), (300, 120));
        assert_eq!((room.cx, room.cy), (2600, 900));
        assert!(put.spans, "both its ends are drawn");
        assert!(
            put.leg_in.starts_with(&format!("M{GATE_W} ")),
            "from the gate's side: {}",
            put.leg_in
        );
        assert!(
            put.leg_out.ends_with(" L2600 900"),
            "to the other row's centre: {}",
            put.leg_out
        );
        assert!(!room.spans, "an end the board does not draw: no line");
        assert!(board.width >= 2600 + 24 && board.height >= 900 + 24);
        assert!(
            put.points.contains(",108"),
            "its symbol about its centre: {}",
            put.points
        );
    }

    /// **A drawn card takes the row after the objects**, or the first row
    /// where no assembly made the head, above the board's words:
    /// dashed, with no code yet in its hash's place, no number, its ends in
    /// words, and its link selecting it by its `dr-` identity.
    ///
    /// Perturbation: draw the board's words in the first row between the
    /// parts, as before, and the card meets them.
    #[test]
    fn a_drawn_card_takes_its_row_after_the_objects() {
        let objects = vec![placed("ob-1", "put_turn", "decoder", true)];
        let sketches = vec![Sketched {
            writes: false,
            sketch_id: "dr-1",
            name: "check_room",
            symbol: Symbol::Decision,
            from: "gate",
            to: "state",
            no_asks: false,
        }];
        let board = lay_out(
            &objects,
            &sketches,
            &[],
            Made::Assembled,
            "a model",
            Some("dr-1"),
            "/p",
        );
        assert_eq!(board.objects.len(), 2);
        let (object, drawn) = (&board.objects[0], &board.objects[1]);
        assert!(!object.sketch && drawn.sketch && !drawn.untested);
        assert_eq!(drawn.class, "object sketch selected");
        assert_eq!(drawn.hash, DRAWN_NO_CODE);
        assert_eq!(drawn.ends, "gate to state");
        assert_eq!(drawn.href, "/p?object=dr-1#board");
        assert_eq!(drawn.name_y - object.name_y, ROW);
        assert!(
            drawn.aria.starts_with("drawn card check_room, decision"),
            "{}",
            drawn.aria
        );

        for made in [Made::Unsaved, Made::Text] {
            let board = lay_out(&[], &sketches, &[], made, "a model", None, "/p");
            assert_eq!(board.objects.len(), 1);
            let card = &board.objects[0];
            let boxes = [
                Rect {
                    x: card.cx - 60,
                    y: card.cy - 14,
                    w: 120,
                    h: 28,
                },
                words_box(card.ends_x, card.ends_y, &card.ends, "middle"),
                words_box(card.hash_x, card.hash_y, &card.hash, "middle"),
            ];
            for w in &board.words {
                let at = words_box(w.x, w.y, w.text, "middle");
                assert!(
                    boxes.iter().all(|b| !overlaps(&at, b)),
                    "{made:?}: the card meets {:?}",
                    w.text
                );
            }
        }
    }

    /// **The board's words meet nothing it draws** (the Planner's browser
    /// check of 2026-12-04, where "No loop is saved for this agent" started
    /// inside the gate's box and ran into the decoder's): where no assembly
    /// made the head, each line of the board's words stands under the
    /// board's foot (the state member and the harness's name; the trace's
    /// line before child 8) and inside the frame, and its box meets neither
    /// the gate's box, the harness's, the SPU's, the tee's, the state's, a
    /// line's words, what the tee keeps, nor a drawn card's symbol or words,
    /// by the layout's own coordinates.
    ///
    /// Perturbation: draw the words in the first row between the parts, as
    /// before, and the first line's box meets the harness's.
    #[test]
    fn the_boards_words_meet_nothing_it_draws() {
        let sketches = [Sketched {
            writes: false,
            sketch_id: "dr-1",
            name: "check_room",
            symbol: Symbol::Decision,
            from: "gate",
            to: "state",
            no_asks: false,
        }];
        for (made, cards) in [
            (Made::Unsaved, &[][..]),
            (Made::Text, &[][..]),
            (Made::Unsaved, &sketches[..]),
            (Made::Text, &sketches[..]),
        ] {
            let board = lay_out(&[], cards, &[], made, "a model", None, "/p");
            let lines = match made {
                Made::Unsaved => NONE_SAVED.len(),
                _ => SAVED_AS_TEXT.len(),
            };
            assert_eq!(board.words.len(), lines, "{made:?}");
            let state = Rect {
                x: board.state.cx - 50,
                y: board.state.label_y - 42,
                w: 100,
                h: 80,
            };
            let mut drawn = vec![
                ("the gate", board.gate.at.clone()),
                ("the harness", board.harness.at.clone()),
                ("the SPU", board.spu.at.clone()),
                ("the state", state),
            ];
            drawn.push(("the tee", board.tee.at.clone()));
            for l in [&board.prompt, &board.gate_seam] {
                drawn.push((l.words, words_box(l.x, l.y, l.words, l.anchor)));
            }
            drawn.push((
                "what the tee keeps",
                words_box(
                    board.tee.keeps_x,
                    board.tee.keeps_y,
                    &board.tee.keeps,
                    "start",
                ),
            ));
            for o in &board.objects {
                drawn.push((
                    "a card's symbol",
                    Rect {
                        x: o.cx - 60,
                        y: o.cy - 14,
                        w: 120,
                        h: 28,
                    },
                ));
                drawn.push((
                    "a card's ends",
                    words_box(o.ends_x, o.ends_y, &o.ends, "middle"),
                ));
                drawn.push((
                    "a card's hash",
                    words_box(o.hash_x, o.hash_y, &o.hash, "middle"),
                ));
            }
            let foot = board.state.at.y + board.state.at.h + 12;
            let frame = &board.frame;
            for w in &board.words {
                let at = words_box(w.x, w.y, w.text, "middle");
                for (what, r) in &drawn {
                    assert!(!overlaps(&at, r), "{made:?}: {:?} meets {what}", w.text);
                }
                assert!(
                    at.y > foot && at.y > board.harness.label_y,
                    "{made:?}: {:?} under the board's foot",
                    w.text
                );
                assert!(
                    at.x >= frame.x
                        && at.x + at.w <= frame.x + frame.w
                        && at.y + at.h <= frame.y + frame.h,
                    "{made:?}: {:?} inside the frame",
                    w.text
                );
            }
        }
    }

    /// **A placed row's words stand clear of the parts** (the Planner's
    /// browser check of 2026-12-04): a card placed beside the harness has
    /// its ends' words moved off the harness's band, and one placed over
    /// the prompt's words has its hash moved off them, where under its
    /// symbol they would have met.
    ///
    /// Perturbation: draw a placed row's words at its centre as before,
    /// and its ends cross the harness's band.
    #[test]
    fn a_placed_rows_words_stand_clear_of_the_parts() {
        let cards = [Sketched {
            writes: false,
            sketch_id: "dr-1",
            name: "keep_note",
            symbol: Symbol::Decision,
            from: "gate",
            to: "decoder",
            no_asks: false,
        }];
        let bare = lay_out(&[], &cards, &[], Made::Unsaved, "a model", None, "/p");
        let decoder = bare.harness.at.clone();
        let p = &bare.prompt;
        let prompt = words_box(p.x, p.y, p.words, p.anchor);
        let beside = (decoder.x - 30, decoder.y + 40);
        let over = (prompt.x + prompt.w / 2, prompt.y - 20);
        assert!(overlaps(
            &words_box(beside.0, beside.1 - 20, "gate to decoder", "middle"),
            &decoder
        ));
        assert!(overlaps(
            &words_box(over.0, over.1 + 28, DRAWN_NO_CODE, "middle"),
            &prompt
        ));
        for (x, y) in [beside, over] {
            let places = [("keep_note", x, y)];
            let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
            let o = &board.objects[0];
            assert_eq!((o.cx, o.cy), (x, y));
            let ends = words_box(o.ends_x, o.ends_y, &o.ends, "middle");
            let hash = words_box(o.hash_x, o.hash_y, &o.hash, "middle");
            for words in [&ends, &hash] {
                for part in [&board.harness.at, &board.spu.at, &board.gate.at, &prompt] {
                    assert!(
                        !overlaps(words, part),
                        "{words:?} meets {part:?}, the card at {x},{y}"
                    );
                }
            }
            assert!(board.width >= ends.x + ends.w && board.width >= hash.x + hash.w);
        }
    }

    /// **A free row stands clear of a placed card and its lines** (the
    /// Planner's browser check of 2026-12-04): a drawn card with no place
    /// passes over the row a placed card's line crosses, and the row a
    /// placed card stands on; where every row it may take is crossed, it
    /// keeps its own.
    ///
    /// Perturbations: give each free row its index as before, and the
    /// card's name lies on the placed card's line; where no row is clear,
    /// take the last one passed over, and the last case runs the card down
    /// the board.
    #[test]
    fn a_free_row_stands_clear_of_a_placed_cards_line() {
        let card = |name| Sketched {
            writes: false,
            sketch_id: "dr-1",
            name,
            symbol: Symbol::Decision,
            from: "gate",
            to: "elsewhere",
            no_asks: false,
        };
        let cards = [card("check_room"), card("keep_note")];
        let bare = lay_out(&[], &cards, &[], Made::Unsaved, "a model", None, "/p");
        let free = &bare.objects[1];
        let (mid, own) = (free.cx, free.cy);
        let parts_mid = bare.gate.label_y + 4;
        let hw = (width_of("check_room") + 24) / 2;
        let box_at = |y: i32| Rect {
            x: mid - hw,
            y: y - 30,
            w: 2 * hw,
            h: 62,
        };

        // A line from the gate through the free row's centre.
        let far = (2 * mid - GATE_W, 2 * own - parts_mid);
        assert!(crosses((GATE_W, parts_mid), far, &box_at(own)));
        let places = [("check_room", far.0, far.1)];
        let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let moved = &board.objects[1];
        assert!(moved.cy > own, "{} not past {own}", moved.cy);
        let gate_mid = board.gate.label_y + 4;
        assert!(!crosses((GATE_W, gate_mid), far, &box_at(moved.cy)));

        // A placed card on the free row's own row.
        let places = [("check_room", mid, own)];
        let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        assert_eq!(board.objects[1].cy, own + ROW);

        // A line down the whole board, to a card placed far under it (the
        // trace's line, which such a line once ran to, is gone since child
        // 8): no row is clear.
        let c = Sketched {
            writes: false,
            to: "far_down",
            ..card("check_room")
        };
        let cards = [c, card("keep_note"), card("far_down")];
        let places = [("check_room", mid, 30), ("far_down", mid, 2000)];
        let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        assert_eq!(board.objects[1].cy, own);
    }

    fn placed<'a>(id: &'a str, name: &'a str, to: &'a str, passed: bool) -> Placed<'a> {
        Placed {
            writes: false,
            object_id: id,
            name,
            symbol: Symbol::Process,
            // From the decoder where it goes to the gate, else from the gate.
            from: if to == "gate" { "decoder" } else { "gate" },
            to,
            sha256: "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899",
            passed,
            assembled: true,
            against: Against::Coded,
        }
    }

    /// **A wire runs from end to end, and the wires rule a step they name**
    /// (Spec 6.3, the board as the business process, child 4): turn in
    /// starts at the gate's side facing the loop and ends at the side of its
    /// step's symbol facing it; a wire between two steps runs from the side
    /// of one facing the other to the side of the other; a way out's label
    /// stands at its middle; turn ends meets the gate's side a little under
    /// where turn in leaves it; a wire naming a step no row bears is not
    /// drawn; and a step a wire names drops its card's lines and says its
    /// wires are drawn, while a step none names keeps its card's.
    ///
    /// Perturbation: keep a wired step's card's lines, and its legs are
    /// still drawn.
    #[test]
    fn a_wire_runs_from_end_to_end_and_rules_its_steps() {
        let cards = [
            Sketched {
                writes: false,
                sketch_id: "dr-1",
                name: "check_room",
                symbol: Symbol::Decision,
                from: "gate",
                to: "decoder",
                no_asks: false,
            },
            Sketched {
                writes: false,
                sketch_id: "dr-2",
                name: "put_turn",
                symbol: Symbol::Process,
                from: "gate",
                to: "decoder",
                no_asks: false,
            },
            Sketched {
                writes: false,
                sketch_id: "dr-3",
                name: "keep_note",
                symbol: Symbol::Process,
                from: "gate",
                to: "decoder",
                no_asks: false,
            },
        ];
        let places = [
            ("check_room", 300, 120),
            ("put_turn", 300, 300),
            ("keep_note", 300, 420),
        ];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        assert!(
            board.objects.iter().all(|o| o.spans),
            "placed cards draw their card's lines"
        );
        let hw = board.half_w;
        let gate_x = board.gate.at.x + board.gate.at.w;
        draw_wires(
            &mut board,
            &[
                WireEnds {
                    from: "turn-in",
                    to: "check_room",
                    label: None,
                    href: None,
                    selected: false,
                },
                WireEnds {
                    from: "check_room",
                    to: "put_turn",
                    label: Some("yes"),
                    href: None,
                    selected: false,
                },
                WireEnds {
                    from: "put_turn",
                    to: "turn-ends",
                    label: None,
                    href: None,
                    selected: false,
                },
                WireEnds {
                    from: "check_room",
                    to: "gone_step",
                    label: None,
                    href: None,
                    selected: false,
                },
            ],
        );
        assert_eq!(board.wires.len(), 3, "the wire to no row is not drawn");
        let turn_in = &board.wires[0];
        assert!(
            turn_in.d.starts_with(&format!("M{gate_x} ")),
            "{}",
            turn_in.d
        );
        assert!(
            turn_in.d.ends_with(&format!("L{} 120", 300 - hw)),
            "{}",
            turn_in.d
        );
        assert_eq!(turn_in.aria, "a wire from turn in to check_room");
        let between = &board.wires[1];
        assert_eq!(between.d, "M300 132 L300 288");
        assert_eq!(
            (between.label.as_str(), between.label_x, between.label_y),
            ("yes", 300, 204)
        );
        assert_eq!(
            between.aria,
            "a wire from check_room to put_turn, its way out yes"
        );
        let out = &board.wires[2];
        assert!(
            out.d.contains(&format!(" L{gate_x} ")),
            "turn ends meets the gate's side: {}",
            out.d
        );
        for o in &board.objects {
            if o.name == "keep_note" {
                assert!(o.spans && o.ends != WIRED_SAID, "{o:?}");
                assert!(o.aria.ends_with(", its card's ends drawn"), "{}", o.aria);
            } else {
                assert!(
                    !o.spans && o.leg_in.is_empty() && o.leg_out.is_empty(),
                    "{o:?}"
                );
                assert_eq!(o.ends, WIRED_SAID);
                assert!(o.aria.ends_with(", its wires drawn"), "{}", o.aria);
            }
        }
    }

    /// **The platform is drawn as WeaverAgent builds it** (walk 2 of the
    /// look, 2026-12-07; Spec 6.3): the gate's seam runs to the harness and
    /// stops there; each connector's line and the state member's run from
    /// the harness's band, so every organ and member meets the harness
    /// alone and no line joins the gate and the SPU; the SPU shows its four
    /// connectors in WeaverAgent's order, STE100 dashed with no line, since
    /// nothing launches it; and the loop's frame ends at the harness.
    ///
    /// Perturbations: run the gate's seam on to the SPU, and it fails; give
    /// STE100 a line, and it fails.
    #[test]
    fn the_platform_is_drawn_as_weaveragent_builds_it() {
        let board = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let band = &board.harness.at;
        let band_right = band.x + band.w;
        let ends = |d: &str| -> i32 {
            d.rsplit(['H', 'V', 'L'])
                .next()
                .and_then(|t| t.split_whitespace().next())
                .and_then(|t| t.parse().ok())
                .unwrap_or(i32::MIN)
        };
        assert!(
            board
                .gate_seam
                .d
                .contains(&format!("H{}", board.harness.cx)),
            "{}: the gate's seam reaches the harness",
            board.gate_seam.d
        );
        assert!(
            !board.gate_seam.d.contains(&format!("H{}", board.spu.at.x))
                && !board.gate_seam.d.contains(&format!("H{}", board.spu.cx)),
            "{}: and never the SPU",
            board.gate_seam.d
        );
        let words: Vec<&str> = board.spu.connectors.iter().map(|c| c.part).collect();
        assert_eq!(words, ["residency", "decoder", "classify", "ste100"]);
        for c in &board.spu.connectors {
            if c.part == "ste100" {
                assert!(
                    c.dormant && c.line.is_none(),
                    "STE100 is built, not launched"
                );
                assert!(c.words.contains("not launched"));
                continue;
            }
            let d = c
                .line
                .as_deref()
                .expect("a launched connector meets the harness");
            assert!(d.starts_with(&format!("M{band_right} ")), "{d}");
            assert_eq!(ends(d), c.at.x, "{d}");
        }
        assert!(
            board.state_seam.starts_with(&format!("M{band_right} ")),
            "{}",
            board.state_seam
        );
        assert_eq!(board.frame.x + board.frame.w, board.harness.cx);
        assert!(board.spu.at.x > band_right && board.width >= board.spu.at.x + board.spu.at.w);
    }

    /// **The SPU's box holds the model's name under it** (the Planner's
    /// render of 2026-12-03, at 1920 wide: `m-00001-of-00002.gguf` ran past
    /// both edges of the decoder's box, which the SPU now holds). The rig's
    /// model file, the longest the suite's fixtures carry and a long
    /// shard's name are each drawn whole inside the box, the box widening
    /// to them and the drawing with it; a name past the box's most is cut
    /// to it and drawn whole in its `title`.
    ///
    /// Perturbation: keep the box at its least width, and the long shard's
    /// name runs past its edges.
    #[test]
    fn the_spus_box_holds_the_models_name_under_it() {
        let holds = |board: &Board| {
            let d = &board.spu;
            let room = d.at.w - 2 * PART_INSET;
            assert!(
                width_of(&d.sub) <= room,
                "{} takes {} of {room}",
                d.sub,
                width_of(&d.sub)
            );
            assert!(d.at.x + d.at.w <= board.width, "inside the drawing");
        };
        for name in [
            "m-00001-of-00002.gguf",
            "cut-00003-of-00003.gguf",
            "granite-3.3-8b-instruct-Q4_K_M-00001-of-00002.gguf",
        ] {
            let board = lay_out(
                &[],
                &[],
                &[],
                Made::Unsaved,
                name,
                None,
                "/agents/ag-1/loop",
            );
            holds(&board);
            assert_eq!(board.spu.sub, name);
            assert_eq!(board.spu.whole, None);
        }
        let long = format!("{}.gguf", "a".repeat(120));
        let board = lay_out(
            &[],
            &[],
            &[],
            Made::Unsaved,
            &long,
            None,
            "/agents/ag-1/loop",
        );
        holds(&board);
        assert_eq!(board.spu.at.w, PART_MOST);
        assert!(board.spu.sub.ends_with(CUT), "{}", board.spu.sub);
        assert_eq!(board.spu.whole.as_deref(), Some(long.as_str()));
        let short = lay_out(
            &[],
            &[],
            &[],
            Made::Unsaved,
            "no model reported",
            None,
            "/agents/ag-1/loop",
        );
        assert_eq!(
            short.spu.at.w, SPU_LEAST,
            "a short name keeps the least width"
        );
    }

    /// **The same objects give the same drawing**, each object a row in
    /// calling order, and an object toward the gate drawn toward it.
    #[test]
    fn the_same_objects_give_the_same_drawing() {
        let objects = [
            placed("ob-0000000000000001", "seat", "decoder", true),
            placed("ob-0000000000000002", "reply", "gate", true),
        ];
        let page = "/agents/ag-0000000000000001/loop";
        let one = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, page);
        let two = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, page);
        assert_eq!(one, two);
        assert_eq!(
            one.objects
                .iter()
                .map(|o| o.name.as_str())
                .collect::<Vec<_>>(),
            ["seat", "reply"]
        );
        assert!(one.objects[0].ends_y < one.objects[1].ends_y);
        assert!(one.objects[0].hit.starts_with("M120 "));
        assert!(one.objects[1].hit.ends_with(" H120"));
        assert_eq!(
            one.objects[0].href,
            "/agents/ag-0000000000000001/loop?object=ob-0000000000000001#board"
        );
        assert!(one.words.is_empty());
    }

    /// **An object with no passed test is drawn untested**: its class
    /// dashes its legs and its words say so.
    #[test]
    fn an_object_with_no_passed_test_is_drawn_untested() {
        let objects = [
            placed("ob-0000000000000001", "seat", "decoder", true),
            placed("ob-0000000000000002", "reply", "gate", false),
        ];
        let board = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
        assert_eq!(board.objects[0].class, "object");
        assert!(!board.objects[0].untested);
        assert_eq!(board.objects[1].class, "object untested");
        assert!(board.objects[1].untested);
        assert!(board.objects[1].aria.ends_with("its test not passed"));
    }

    /// **A head saved as text draws the frame, the parts and its line**,
    /// and no object, whatever objects the agent has.
    #[test]
    fn a_text_head_draws_no_object_and_its_line() {
        let objects = [placed("ob-0000000000000001", "seat", "decoder", true)];
        let board = lay_out(&objects, &[], &[], Made::Text, "a model", None, "/p");
        assert!(board.objects.is_empty());
        assert_eq!(
            board.words.iter().map(|w| w.text).collect::<Vec<_>>(),
            SAVED_AS_TEXT
        );
        let none = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        assert_eq!(
            none.words.iter().map(|w| w.text).collect::<Vec<_>>(),
            NONE_SAVED
        );
    }

    /// A drawn card of the child 8 tests: from `from` to `to`, writing
    /// state where `writes`.
    fn drawn<'a>(name: &'a str, from: &'a str, to: &'a str, writes: bool) -> Sketched<'a> {
        Sketched {
            sketch_id: name,
            name,
            symbol: Symbol::Process,
            from,
            to,
            no_asks: false,
            writes,
        }
    }

    /// The last point a path names: its last `x y` pair, or its last `H`
    /// or `V` with the other coordinate carried.
    fn last_point(d: &str) -> (i32, i32) {
        let (mut x, mut y) = (0, 0);
        let mut it = d.split_whitespace().peekable();
        while let Some(t) = it.next() {
            let (head, rest) = t.split_at(1);
            match head {
                "M" | "L" => {
                    x = rest.parse().unwrap();
                    y = it.next().unwrap().parse().unwrap();
                }
                "H" => x = rest.parse().unwrap(),
                "V" => y = rest.parse().unwrap(),
                _ => panic!("{d}"),
            }
        }
        (x, y)
    }

    /// The first point a path names.
    fn first_point(d: &str) -> (i32, i32) {
        let mut it = d.split_whitespace();
        let x = it.next().unwrap()[1..].parse().unwrap();
        let y = it.next().unwrap().parse().unwrap();
        (x, y)
    }

    fn on_edge(p: (i32, i32), r: &Rect) -> bool {
        (p.0 == r.x || p.0 == r.x + r.w || p.1 == r.y || p.1 == r.y + r.h)
            && (r.x..=r.x + r.w).contains(&p.0)
            && (r.y..=r.y + r.h).contains(&p.1)
    }

    /// **A fixture's stored place moves it, and its lines follow** (child 8
    /// of the board as the agent's business process): the harness, the
    /// SPU, the tee and the state member each stand centred at a stored
    /// place; the gate's seam runs over to the harness's centre, each
    /// launched connector's seam from the harness's side facing it to the
    /// connector's side, the tee's seam from the harness to the tee and its
    /// line on to the state member, a placed step's leg to the harness at
    /// the harness's side, and the frame ends at the harness. A fixture
    /// with no stored place stays at its fixed place, and a moved connector
    /// stands alone while the others keep to the SPU.
    ///
    /// Perturbation: ignore a fixture's stored place, and the harness
    /// stands at its fixed place.
    #[test]
    fn a_fixtures_stored_place_moves_it_and_its_lines_follow() {
        let fixed = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let cards = [drawn("put_turn", "gate", "harness", false)];
        let places = [("put_turn", 300, 600)];
        let moved = [
            ("harness", 1400, 300),
            ("spu", 2000, 200),
            ("tee", 1700, 700),
            ("state", 1900, 900),
            ("classify", 2600, 140),
        ];
        let platform = Platform {
            fixtures: &moved,
            keeps: "every kind",
        };
        let board = lay_out_with(
            &[],
            &cards,
            &places,
            &platform,
            Made::Unsaved,
            "a model",
            None,
            "/p",
        );
        let h = &board.harness.at;
        assert_eq!((h.mid_x(), h.mid_y()), (1400, 300));
        assert_eq!((h.x, h.w), (1382, HARNESS_W));
        assert_eq!((board.spu.at.mid_x(), board.spu.at.mid_y()), (2000, 200));
        assert_eq!((board.tee.at.mid_x(), board.tee.at.mid_y()), (1700, 700));
        assert_eq!(
            (board.state.at.mid_x(), board.state.at.mid_y()),
            (1900, 900)
        );
        assert_eq!(board.gate.at, fixed.gate.at, "the gate was not moved");
        // The gate's seam over to the harness.
        assert!(
            board
                .gate_seam
                .d
                .ends_with(&format!("H{} V{}", h.mid_x(), h.y)),
            "{}",
            board.gate_seam.d
        );
        // Each launched connector's seam, from the harness to it; classify
        // moved alone, the others kept to the SPU.
        for c in &board.spu.connectors {
            if c.part == "classify" {
                assert_eq!((c.at.mid_x(), c.at.mid_y()), (2600, 140));
            } else {
                assert_eq!(c.at.x, board.spu.at.x + 12, "{} keeps to the SPU", c.part);
            }
            let Some(d) = &c.line else {
                continue;
            };
            assert_eq!(first_point(d).0, h.x + h.w, "{d}");
            assert!(on_edge(last_point(d), &c.at), "{d}");
        }
        // The tee's seam from the harness, and its line on to state.
        assert!(
            on_edge(first_point(&board.tee.seam), h),
            "{}",
            board.tee.seam
        );
        assert!(on_edge(last_point(&board.tee.seam), &board.tee.at));
        assert!(on_edge(first_point(&board.tee.line), &board.tee.at));
        assert!(on_edge(last_point(&board.tee.line), &board.state.at));
        // The placed step's leg to the harness meets the harness's side.
        let step = &board.objects[0];
        assert!(on_edge(last_point(&step.leg_out), h), "{}", step.leg_out);
        assert_eq!(board.frame.x + board.frame.w, h.mid_x());
        // The drawing holds every moved fixture.
        for r in [h, &board.spu.at, &board.tee.at, &board.state.at] {
            assert!(
                r.x + r.w <= board.width && r.y + r.h <= board.height,
                "{r:?}"
            );
        }
    }

    /// **The tee stands between the harness and state** (child 8, faithful
    /// to WeaverAgent's main at 28631568): on the fixed board the tee's box
    /// stands right of the harness's band and left of the state member, the
    /// harness's seam ends at it and its one line runs on to the member,
    /// that line's words saying what it keeps; no part of the board is the
    /// trace's, and a long election is cut with the whole in its title.
    ///
    /// Perturbation: run state's seam from the harness straight to the
    /// member, and it fails.
    #[test]
    fn the_tee_stands_between_the_harness_and_state() {
        let board = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let (h, t, st) = (&board.harness.at, &board.tee.at, &board.state.at);
        assert!(h.x + h.w < t.x && t.x + t.w < st.x, "{h:?} {t:?} {st:?}");
        assert_eq!(board.state_seam, board.tee.seam);
        assert_eq!(first_point(&board.tee.seam).0, h.x + h.w);
        assert_eq!(last_point(&board.tee.seam).0, t.x, "{}", board.tee.seam);
        assert_eq!(first_point(&board.tee.line).0, t.x + t.w);
        assert_eq!(last_point(&board.tee.line).0, st.x, "{}", board.tee.line);
        assert_eq!(
            board.tee.keeps,
            format!("keeps: {}", crate::surfaces::loop_parts::TEE_RULED_DEFAULT)
        );
        assert_eq!(board.tee.whole, None);
        let long = "only these kinds: message.user; message.assistant; tool.call (paths a, b)";
        let platform = Platform {
            fixtures: &[],
            keeps: long,
        };
        let board = lay_out_with(&[], &[], &[], &platform, Made::Unsaved, "m", None, "/p");
        assert_eq!(board.tee.keeps.chars().count(), KEEPS_MOST);
        assert!(board.tee.keeps.ends_with(CUT));
        assert_eq!(
            board.tee.whole.as_deref(),
            Some(&format!("keeps: {long}")[..])
        );
    }

    /// **A step that writes state draws its line to the tee** (child 8),
    /// never straight to state: an unplaced step asking `write` takes a
    /// line from its symbol to the tee's side; a placed step whose card
    /// ends at `state` draws its leg to the tee's side and no second line;
    /// a card stored before child 8 naming `trace` is drawn to the tee too;
    /// a step writing nothing has no line to the tee; no step's line ends at
    /// the state member.
    ///
    /// Perturbation: draw the state end to the state member, and it fails.
    #[test]
    fn a_step_writing_state_draws_its_line_to_the_tee() {
        let cards = [
            drawn("put_turn", "gate", "decoder", true),
            drawn("keep_note", "gate", "state", true),
            drawn("old_card", "gate", "trace", false),
            drawn("reply", "decoder", "gate", false),
        ];
        let places = [("keep_note", 400, 500), ("old_card", 400, 640)];
        let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let tee = &board.tee.at;
        let st = &board.state.at;
        let by = |name: &str| board.objects.iter().find(|o| o.name == name).unwrap();
        let line = by("put_turn")
            .to_tee
            .as_deref()
            .expect("a write's line to the tee");
        assert!(on_edge(last_point(line), tee), "{line}");
        let keep = by("keep_note");
        assert!(keep.spans, "its legs drawn");
        assert!(on_edge(last_point(&keep.leg_out), tee), "{}", keep.leg_out);
        assert_eq!(keep.to_tee, None, "its leg already ends at the tee");
        assert!(on_edge(last_point(&by("old_card").leg_out), tee));
        assert_eq!(by("reply").to_tee, None);
        for o in &board.objects {
            for d in [&o.leg_in, &o.leg_out]
                .into_iter()
                .chain(o.to_tee.as_ref())
                .filter(|d| !d.is_empty())
            {
                let p = last_point(d);
                assert!(
                    !(st.x..=st.x + st.w).contains(&p.0) || !(st.y..=st.y + st.h).contains(&p.1),
                    "{}: {d} ends at the state member",
                    o.name
                );
            }
        }
        assert!(writes_state(["decode", "write"], "gate", "decoder"));
        assert!(writes_state([], "gate", "state"));
        assert!(writes_state([], "tee", "gate"));
        assert!(!writes_state(["decode", "end"], "gate", "decoder"));
    }

    /// **The loop's frame gives a drop room** (the Planner's headless drive
    /// of 2026-12-08: a step dropped at x 437 stood against the harness,
    /// its words under the harness's label): the empty board's room between
    /// the gate's side and the harness's band is at least [`LINE_LEAST`],
    /// 800 units; and a step dropped where the Planner dropped, at 437,280
    /// and 437,495, stands inside the frame with its symbol and words
    /// clear of the harness's band and its label by a step's half width.
    ///
    /// Perturbation: shrink the least line back to 560, and the room is
    /// short.
    #[test]
    fn the_loop_frame_gives_room_for_drops() {
        let board = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let room = board.harness.at.x - (board.gate.at.x + board.gate.at.w);
        assert!(room >= 800, "the frame's room is {room}");
        assert_eq!(room, LINE_LEAST);
        for y in [280, 495] {
            let cards = [drawn("check_room", "", "", false)];
            let places = [("check_room", 437, y)];
            let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
            let o = &board.objects[0];
            let band = &board.harness.at;
            let label = words_box(board.harness.cx, board.harness.label_y, "harness", "middle");
            let mut own = vec![Rect {
                x: o.cx - board.half_w,
                y: o.cy - 14,
                w: 2 * board.half_w,
                h: 28,
            }];
            own.push(words_box(o.ends_x, o.ends_y, &o.ends, "middle"));
            own.push(words_box(o.hash_x, o.hash_y, &o.hash, "middle"));
            for r in &own {
                assert!(
                    r.x + r.w + board.half_w <= band.x,
                    "at 437,{y}: {r:?} against the band {band:?}"
                );
                assert!(!overlaps(r, &label), "at 437,{y}: {r:?} under the label");
                assert!(r.x >= board.frame.x && r.x + r.w <= board.frame.x + board.frame.w);
                // **And within its height** (CodeRabbit on #370).
                let f = &board.frame;
                assert!(
                    r.y >= f.y && r.y + r.h <= f.y + f.h,
                    "at 437,{y}: {r:?} outside the frame {f:?}"
                );
            }
        }
    }

    /// **The frame holds a placed object's words above it** (CodeRabbit's
    /// second pass on #370): a coded object placed high, at 100,70, has its
    /// hash and state set above its symbol, and the frame reaches over both.
    ///
    /// Perturbation: leave the words above out of the frame's top, and the
    /// state's words stand above the frame.
    #[test]
    fn the_frame_holds_a_placed_objects_words_above_it() {
        let objects = [step("put_turn", Symbol::Process, Against::Coded)];
        let places = [("put_turn", 100, 70)];
        let board = lay_out(&objects, &[], &places, Made::Unsaved, "a model", None, "/p");
        let o = &board.objects[0];
        let f = &board.frame;
        for (x, y, words) in [
            (o.hash_x, o.hash_y, o.hash.as_str()),
            (o.state_x, o.state_y, o.state),
        ] {
            let r = words_box(x, y, words, "middle");
            assert!(r.y >= f.y, "{words:?} at {r:?} above the frame {f:?}");
        }
    }

    /// **The frame's edges are the two fixtures' centres** (CodeRabbit on
    /// #370): by default the gate's on the left and the harness's on the
    /// right, as before; with the harness moved to x 100, near the gate,
    /// the frame still ends at the harness's centre.
    ///
    /// Perturbation: floor the frame's right edge at the gate's centre plus
    /// its width, and the moved frame ends past the harness.
    #[test]
    fn the_frame_ends_at_the_harness_wherever_it_stands() {
        let fixed = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        assert_eq!(fixed.frame.x, fixed.gate.cx);
        assert_eq!(fixed.frame.x + fixed.frame.w, fixed.harness.cx);
        let moved = [("harness", 100, 300)];
        let platform = Platform {
            fixtures: &moved,
            keeps: "every kind",
        };
        let board = lay_out_with(
            &[],
            &[],
            &[],
            &platform,
            Made::Unsaved,
            "a model",
            None,
            "/p",
        );
        assert_eq!(board.harness.cx, 100);
        assert_eq!(board.frame.x, board.gate.cx.min(100));
        assert_eq!(board.frame.x + board.frame.w, board.gate.cx.max(100));
    }

    /// **An unplaced row's legs meet the sides facing it** (CodeRabbit on
    /// #370): by default the gate's right and the harness's left; with the
    /// harness moved to x 300, left of the row, its leg meets the harness's
    /// right side and never crosses the band.
    ///
    /// Perturbation: take the harness's left side always, and the moved
    /// leg ends there.
    #[test]
    fn a_rows_legs_meet_the_facing_sides() {
        let cards = [drawn("put_turn", "gate", "decoder", false)];
        let fixed = lay_out(&[], &cards, &[], Made::Unsaved, "a model", None, "/p");
        let o = &fixed.objects[0];
        assert_eq!(first_point(&o.leg_in).0, fixed.gate.at.x + fixed.gate.at.w);
        assert_eq!(last_point(&o.leg_out).0, fixed.harness.at.x);
        let moved = [("harness", 300, 300)];
        let platform = Platform {
            fixtures: &moved,
            keeps: "every kind",
        };
        let board = lay_out_with(
            &[],
            &cards,
            &[],
            &platform,
            Made::Unsaved,
            "a model",
            None,
            "/p",
        );
        let o = &board.objects[0];
        let h = &board.harness.at;
        assert!(
            o.cx > h.mid_x(),
            "the row stands right of the moved harness"
        );
        assert_eq!(last_point(&o.leg_out).0, h.x + h.w, "{}", o.leg_out);
    }

    /// **A wire's label is held whole on the left as on the right**
    /// (CodeRabbit on #370): two steps placed at x 0 joined by a wire with
    /// a 32-character label, centred at x 0, widen the board's least x past
    /// the label's start.
    ///
    /// Perturbation: widen the right edge alone, and the label's start is
    /// cut.
    #[test]
    fn a_wires_label_is_held_on_the_left() {
        let cards = [
            drawn("first_step", "", "", false),
            drawn("second_step", "", "", false),
        ];
        let places = [("first_step", 0, 400), ("second_step", 0, 700)];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let label = "a way out of thirty two letters!";
        draw_wires(
            &mut board,
            &[WireEnds {
                from: "first_step",
                to: "second_step",
                label: Some(&label[..31]),
                href: None,
                selected: false,
            }],
        );
        let w = &board.wires[0];
        assert!(
            board.min_x <= w.label_x - width_of(&w.label) / 2,
            "{} against {}",
            board.min_x,
            w.label_x - width_of(&w.label) / 2
        );
    }

    /// **A writing step keeps its tee when its wires replace its legs**
    /// (CodeRabbit on #370): a placed step from the gate to state draws its
    /// leg to the tee and no second line; once a wire from turn in reaches
    /// it, its legs are not drawn and its one line to the tee is.
    ///
    /// Perturbation: keep no tee line when the legs are cleared, and the
    /// wired step has none.
    #[test]
    fn a_wired_step_keeps_its_tee() {
        let cards = [drawn("keep_note", "gate", "state", true)];
        let places = [("keep_note", 400, 500)];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        assert_eq!(board.objects[0].to_tee, None, "its leg ends at the tee");
        draw_wires(
            &mut board,
            &[WireEnds {
                from: "turn-in",
                to: "keep_note",
                label: None,
                href: None,
                selected: false,
            }],
        );
        let o = &board.objects[0];
        assert!(
            o.leg_in.is_empty() && o.leg_out.is_empty(),
            "its legs are not drawn"
        );
        let line = o.to_tee.as_deref().expect("its one line to the tee");
        assert!(on_edge(last_point(line), &board.tee.at), "{line}");
    }
}
