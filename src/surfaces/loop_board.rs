//! conforms: web-a-proposal-is-claude-codes-until-a-person-accepts-it
//! conforms: web-the-board-draws-the-heads-assembly-in-calling-order
//! conforms: web-a-step-stands-on-its-name-and-symbol-alone
//! conforms: web-the-board-stands-for-the-harness
//! conforms: web-the-fixed-pieces-are-drawn-from-the-declaration
//! conforms: web-the-spus-ports-are-drawn-as-the-contracts-allow
//! conforms: web-an-untested-object-is-drawn-untested
//! conforms: web-a-text-head-draws-its-line
//! conforms: web-a-placed-rows-words-and-the-free-rows-stand-clear
//! conforms: web-the-boards-words-meet-nothing-it-draws
//! conforms: web-the-boards-words-stand-clear-of-a-standing-step
//! conforms: web-a-saved-wire-is-drawn-and-a-removed-one-is-not
//! conforms: web-every-wire-has-a-number-never-reused
//! conforms: web-code-no-step-drew-stands-in-the-lane
//! conforms: web-a-decision-with-two-ways-out-says-it-is-a-chain
//! conforms: web-an-empty-board-says-how-to-build-the-first-loop
//! conforms: web-a-fixture-is-moved-as-a-step-is
//! conforms: web-the-loop-has-room-right-of-the-gate
//!
//! **The board, laid out by the server** (Spec 6.3, act J2; the board as
//! the harness, the operator's walk 3 of 2026-12-08): **the board itself
//! stands for the harness**, so no band, frame or box draws the harness or
//! the loop. The fixed pieces are the gate on the left and, right of the
//! loop's room, the SPU with its ports, the tee and state, each read from
//! the agent's declaration and joined by no line nobody drew: a solid port
//! for each declared decoder, the one a wire may end on, and a dashed port,
//! "not callable yet", for each declared adapter and for STE100, as
//! WeaverAgent's contracts allow; state always drawn and always offering
//! its ends, since WeaverAgent retired the store engine `none` on the
//! operator's ruling of 2026-12-02. Then the objects of the assembly that made
//! the saved head, one row each in calling order, then the drawn cards
//! that have no code yet (act J3, child 1), one row each by name, dashed;
//! each step in its state against the code, in words, and code no step
//! drew in the lane at the board's edge (the board as the business
//! process, child 5). The layout is fixed and computed here from the
//! objects alone, so the same objects give the same drawing; stored
//! positions are act J3's. **A fixed piece's stored place** (child 8 of
//! the board as the business process) moves it, its centre at the place,
//! its ports with the SPU: a piece's place is layout alone and changes
//! nothing the agent runs. Nothing here is markup: the board is numbers
//! and words, which the page's template draws in the Board's vocabulary
//! (`docs/design/system/components/Board`) and escapes as it draws them.

use crate::store::loop_diagram::{TURN_ENDS, TURN_IN};
use crate::store::loop_object::Symbol;

/// One object's row: the space for its line, its words above and under it.
pub const ROW: i32 = 88;
/// The gate's width: a fixed piece at the loop's left.
const GATE_W: i32 = 120;
/// What stands between the tee and state, right of it.
const TEE_GAP: i32 = 56;
/// The SPU's least width: it holds a dashed port's words whole.
const SPU_LEAST: i32 = 300;
/// The SPU's head, its name and the model's under it, over its ports.
const SPU_HEAD: i32 = 48;
/// A port's height, and the step from one to the next.
const PORT_H: i32 = 26;
/// **A port's round connector's radius** (the operator's walk of
/// 2026-12-08): drawn on the SPU's edge, as the tee's and state's ports are.
pub const KNOB_R: i32 = 7;
const PORT_STEP: i32 = 34;
/// **What a dashed port says** (the Planner's review of 2026-12-08): the
/// board says no more of the SPU than WeaverAgent's contracts allow.
pub const NOT_CALLABLE_YET: &str = "not callable yet";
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
/// **The loop's least room right of the gate** (Spec 6.3, the board as
/// the harness): by default placement the SPU, the tee and state stand at
/// least this far from the gate's right side, the room the loop's frame
/// gave before (child 8 of #370, the drop finding of 2026-12-08: a step
/// dropped at x 437 then stood against the band), so a step dropped in the
/// middle stands clear of every piece. 800 is the room of six steps of the
/// least width side by side with their words.
pub const LINE_LEAST: i32 = 800;
/// The widest an end's words widen the line.
const LINE_MOST: i32 = 1200;
/// Each leg's least length either side of the symbol.
const LEG: i32 = 80;
/// The width one character of the `id` type takes, near enough to lay out
/// by: 14px of Atkinson Hyperlegible Mono, the unified design's floor, whose
/// advance the design measures as 80 characters in 860px at 17px (0.632em).
const CHAR_W: f64 = 8.86;
/// The room's top, and the top of the first row's band.
const ROOM_TOP: i32 = 24;
const ROWS_TOP: i32 = 72;
/// How far under the board's foot the board's first line of words stands.
const WORDS_UNDER: i32 = 30;
/// **The tee's box** (child 8), left of state, its one wire to state the
/// operator's to draw.
const TEE_W: i32 = 48;
const TEE_H: i32 = 28;
/// **What made the saved head**, which says what the board draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// An assembly made it: its objects are drawn.
    Assembled,
    /// It was saved as text: the fixed pieces and one line.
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

/// **State**, a cylinder: its body and its rim as paths. It is always
/// drawn and always offers its ends: WeaverAgent retired the store engine
/// `none` on the operator's ruling of 2026-12-02, so every agent has a
/// state member (CodeRabbit on #384).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cylinder {
    /// Its box, rim to rim, whose centre a stored place names.
    pub at: Rect,
    pub body: String,
    pub rim: String,
    pub cx: i32,
    pub label_y: i32,
}

/// **The tee** (child 8 of the board as the business process; the board as
/// the harness): the harness's split of the trace toward state, a fixed
/// piece with no port for steps, its one wire to state the operator's to
/// draw (child 3), never drawn by the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tee {
    pub at: Rect,
    pub label_y: i32,
}

/// **One of the SPU's ports** (Spec 6.3, the board as the harness): its
/// `part` word (`decoder`, `adapter` or `ste100`), its box, its words cut
/// to the box with the whole in `whole`, and whether it is dashed, "not
/// callable yet", taking no wire and no end. A port moves with the SPU.
/// **Its connector is round, on the SPU's edge** (the operator's walk of
/// 2026-12-08): `knob`, the circle's box at the left side at the row's
/// height, where a call's wire and a card's `decoder` leg end; the row
/// inside holds its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub part: &'static str,
    pub at: Rect,
    pub knob: Rect,
    pub words: String,
    pub whole: Option<String>,
    pub words_x: i32,
    pub words_y: i32,
    pub dashed: bool,
}

/// **The SPU**: its box, its name and the model's under it, and its ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spu {
    pub at: Rect,
    pub cx: i32,
    pub label_y: i32,
    pub sub_y: i32,
    pub sub: String,
    /// The whole model's name, where `sub` is cut to the box.
    pub whole: Option<String>,
    pub ports: Vec<Port>,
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
    /// **Whether its card's legs are drawn**: only where the board bears
    /// both its ends (the gate's facing side, the decoder's port, state,
    /// or another row), the lines the operator typed on the card. An end
    /// naming the harness, or anything else the board does not draw, draws
    /// no leg, its ends said in words (the board as the harness).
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
    /// Whether its symbol is a decision, which a chain note may stand on.
    pub decision: bool,
    /// **Whether a standing step bears its name** (CodeRabbit on #384): a
    /// drawn card's always, a saved object's unless no step drew it or its
    /// step was removed. Only a standing step is an end the editor lights,
    /// takes and offers a port on; code no step drew stays drawn, and no
    /// wire reaches it.
    pub stands: bool,
}

impl Drawn {
    /// **The boxes it takes**: its symbol and every line of its words as
    /// drawn, what a wire's words and the board's words keep clear of.
    fn boxes(&self, hw: i32) -> Vec<Rect> {
        let mut out = vec![
            Rect {
                x: self.cx - hw,
                y: self.cy - 14,
                w: 2 * hw,
                h: 28,
            },
            words_box(self.cx, self.name_y, &self.name, "middle"),
            words_box(self.ends_x, self.ends_y, &self.ends, "middle"),
            words_box(self.hash_x, self.hash_y, &self.hash, "middle"),
        ];
        if self.untested {
            out.push(words_box(
                self.untested_x,
                self.untested_y,
                UNTESTED_SAID,
                "middle",
            ));
        }
        if !self.sketch {
            out.push(words_box(self.state_x, self.state_y, self.state, "middle"));
        }
        out
    }
}

/// **The lane at the board's edge** where code no step drew stands, its
/// box and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub at: Rect,
    pub label_x: i32,
    pub label_y: i32,
}

/// **The board laid out**: the drawing's size, the loop's room, the fixed
/// pieces (the gate, the SPU and its ports, the tee, state), and the
/// objects or the line in their place. No band, frame or box draws the
/// harness or the loop: the board itself stands for the harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// **The drawing's origin**, 0 or less: a row placed near the top or
    /// the left edge reaches past it, its symbol and words held whole (the
    /// review of 2026-12-04). The view box runs from it to the size below.
    pub min_x: i32,
    pub min_y: i32,
    pub width: i32,
    pub height: i32,
    /// **The loop's room**, never drawn: from the gate's right side to the
    /// pieces right of it, from the room's top to the board's foot, where
    /// the rows and the board's words stand.
    pub room: Rect,
    pub gate: Part,
    pub spu: Spu,
    pub tee: Tee,
    pub state: Cylinder,
    /// **What the tee keeps**, in words: the agent's state election as
    /// declared, or the ruled default; said by the tee's wire to state,
    /// which only an operator draws (child 3).
    pub tee_keeps: String,
    /// **The board's foot**: where its words stand under, past state.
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
    /// **Every fixed piece's box** (CodeRabbit on #393): the gate, the SPU,
    /// each of its ports (the adapter's among them) and each port's round
    /// connector, the tee, state rim to rim, and the lane of code no step
    /// drew with its label.
    fn fixed_boxes(&self) -> Vec<Rect> {
        let mut out = vec![
            self.gate.at.clone(),
            self.spu.at.clone(),
            self.tee.at.clone(),
            self.state.at.clone(),
            state_rims(self.state.cx, self.state.at.y),
        ];
        for p in &self.spu.ports {
            out.push(p.at.clone());
            out.push(p.knob.clone());
        }
        if let Some(lane) = &self.lane {
            out.push(lane.at.clone());
            out.push(words_box(
                lane.label_x,
                lane.label_y,
                CODE_NO_STEP_DREW,
                "middle",
            ));
        }
        out
    }

    /// **Every box the board draws but its own words**: the fixed pieces,
    /// each row's symbol and words, the chain notes, each wire's number,
    /// label and what the tee keeps, and Claude Code's standing proposal,
    /// its label, each proposed step's symbol and name and each proposed
    /// wire's label (CodeRabbit on #393).
    fn drawn_boxes(&self) -> Vec<Rect> {
        let mut out = self.fixed_boxes();
        for o in &self.objects {
            out.extend(o.boxes(self.half_w));
        }
        for w in &self.notes {
            out.push(words_box(w.x, w.y, w.text, "middle"));
        }
        for w in &self.wires {
            out.extend(w.boxes());
        }
        if let Some(p) = &self.proposal {
            out.push(words_box(p.label_x, p.label_y, &p.label, "start"));
            for s in &p.steps {
                out.push(Rect {
                    x: s.cx - self.half_w,
                    y: s.cy - 14,
                    w: 2 * self.half_w,
                    h: 28,
                });
                out.push(words_box(s.cx, s.name_y, &s.name, "middle"));
            }
            for w in &p.wires {
                out.extend(w.boxes());
            }
        }
        out
    }

    /// **Every box the board draws**: [`Board::drawn_boxes`] and the
    /// board's own words; what words said after them keep clear of.
    fn taken(&self) -> Vec<Rect> {
        let mut out = self.drawn_boxes();
        for w in &self.words {
            out.push(words_box(w.x, w.y, w.text, "middle"));
        }
        out
    }

    /// **A fixed piece's centre as drawn**, by its word (child 8), what its
    /// stored place names; none for a word no fixed piece bears.
    pub fn fixture_centre(&self, word: &str) -> Option<(i32, i32)> {
        let at = match word {
            "gate" => &self.gate.at,
            "spu" => &self.spu.at,
            "tee" => &self.tee.at,
            "state" => &self.state.at,
            _ => return None,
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
    use crate::store::loop_diagram::end_said;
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
                board.room.x + 40 + hw + (unplaced % 4) * (2 * hw + 64),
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
    let fixed = fixed_ends(board);
    // **A proposed step's own name first** (CodeRabbit on #384, round 4):
    // a proposal kept before the fixed pieces' words were refused may hold a
    // step named `state` or `tee`, and its wires name that step, by the rule
    // it was kept under, never the fixed piece.
    let centre = |end: &str| -> Option<(i32, i32)> {
        if end == TURN_IN || end == TURN_ENDS {
            return Some((gate_x, gate_y));
        }
        if let Some(p) = steps.iter().find(|p| p.name == end) {
            return Some((p.cx, p.cy));
        }
        if let Some(r) = fixed.of(end) {
            return Some((r.mid_x(), r.mid_y()));
        }
        board
            .objects
            .iter()
            .find(|o| o.name == end)
            .map(|o| (o.cx, o.cy))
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
            number: None,
            number_x: a.0,
            number_y: a.1,
            label_x: (a.0 + b.0) / 2,
            label_y: (a.1 + b.1) / 2 - 6,
            label,
            keeps: String::new(),
            keeps_x: 0,
            keeps_y: 0,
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
    let left = at.iter().map(|p| p.0).min().unwrap_or(board.room.x) - hw - 16;
    let right = at.iter().map(|p| p.0).max().unwrap_or(board.room.x) + hw + 16;
    let top = at.iter().map(|p| p.1).min().unwrap_or(board.room.y) - 40;
    let bottom = at.iter().map(|p| p.1).max().unwrap_or(board.room.y) + 28;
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
    settle_words(board);
}

/// **A wire as the board takes it**: its number, its two ends (turn in,
/// turn ends, the decoder's port, the tee, state or a step's name), and a
/// way out's label or none.
#[derive(Debug, Clone)]
pub struct WireEnds<'a> {
    pub number: i32,
    pub from: &'a str,
    pub to: &'a str,
    pub label: Option<&'a str>,
    /// Its selection's address, a plain link (child 6), else none.
    pub href: Option<String>,
    /// Whether it is the wire selected.
    pub selected: bool,
}

/// **A wire drawn**: its line from end to end with an arrow at its to end,
/// its words in its link's label, its number at its start with its way
/// out's label beside it (a proposal's wire, which has no number yet, its
/// label at its middle), and the tee's wire's words, what it keeps, at its
/// middle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireDrawn {
    pub d: String,
    pub aria: String,
    /// Its number, none for a proposal's wire.
    pub number: Option<i32>,
    pub number_x: i32,
    pub number_y: i32,
    pub label: String,
    pub label_x: i32,
    pub label_y: i32,
    /// **What the tee keeps**, on the tee's wire to state alone.
    pub keeps: String,
    pub keeps_x: i32,
    pub keeps_y: i32,
    /// Its selection's address, where the board links it (child 6).
    pub href: Option<String>,
    pub selected: bool,
}

impl WireDrawn {
    /// **The boxes its words take**: its number, its label and what the
    /// tee keeps, as drawn.
    fn boxes(&self) -> Vec<Rect> {
        let number = self.number.map(|n| n.to_string()).unwrap_or_default();
        [
            (self.number_x, self.number_y, number.as_str()),
            (self.label_x, self.label_y, self.label.as_str()),
            (self.keeps_x, self.keeps_y, self.keeps.as_str()),
        ]
        .into_iter()
        .filter(|(_, _, text)| !text.is_empty())
        .map(|(x, y, text)| words_box(x, y, text, "middle"))
        .collect()
    }
}

/// What a step's ends say once its wires rule it: its card's ends are no
/// longer drawn.
pub const WIRED_SAID: &str = "its wires drawn";

/// **The fixed pieces a wire may end on**, as drawn: the decoder's port
/// (the first solid one), the tee and state.
struct FixedEnds {
    decoder: Option<Rect>,
    tee: Rect,
    state: Rect,
}

impl FixedEnds {
    /// The box an end names, none for a step's name or the gate's ends.
    fn of(&self, end: &str) -> Option<Rect> {
        use crate::store::loop_diagram::{DECODER, STATE, TEE};
        match end {
            DECODER => self.decoder.clone(),
            TEE => Some(self.tee.clone()),
            STATE => Some(self.state.clone()),
            _ => None,
        }
    }
}

fn fixed_ends(board: &Board) -> FixedEnds {
    FixedEnds {
        decoder: board
            .spu
            .ports
            .iter()
            .find(|p| p.part == "decoder" && !p.dashed)
            .map(|p| p.knob.clone()),
        tee: board.tee.at.clone(),
        state: board.state.at.clone(),
    }
}

/// **A box's side facing a point**: its left or right side at the point's
/// height held inside it, or its top or bottom where the point stands
/// above or under it.
fn facing(r: &Rect, toward: (i32, i32)) -> (i32, i32) {
    let inside_y = |y: i32| y.clamp(r.y + 4, (r.y + r.h - 4).max(r.y + 4));
    if toward.0 < r.x {
        (r.x, inside_y(toward.1))
    } else if toward.0 > r.x + r.w {
        (r.x + r.w, inside_y(toward.1))
    } else if toward.1 < r.y {
        (toward.0.clamp(r.x, r.x + r.w), r.y)
    } else {
        (toward.0.clamp(r.x, r.x + r.w), r.y + r.h)
    }
}

/// **How far along a wire its number stands** from its start.
const NUMBER_ALONG: f64 = 18.0;
/// **A wire's words' line**: how far a number and its label move down where
/// they would meet another wire's, and how near two lines may stand.
const WIRE_WORDS_LINE: i32 = 16;

/// **The saved wires drawn on the board** (Spec 6.3, the board as the
/// agent's business process, child 4; the board as the harness, child 3).
/// Each wire is a line from its from end to its to end, an arrow at the to
/// end: a step's end is the side of its symbol facing the other end; turn
/// in, where a pass starts, and turn ends, where its reply leaves, are the
/// gate's side facing the loop, turn in a little above the other end's
/// height and turn ends a little under, so a step wired both ways shows two
/// lines; a call meets the decoder's port on its side facing the step; a
/// write meets state's side facing the step and a read leaves it; the tee's
/// wire runs from the tee's side facing state to state's facing the tee,
/// saying what the tee keeps. **Each wire's number stands at its start**,
/// its way out's label beside it. A wire whose end no row of the board
/// bears, or the decoder's port where none is drawn solid, is not drawn.
/// **Once a wire is saved for a step the wires rule it**: its card's own
/// lines are no longer drawn and its ends' words say so; where any wire is
/// drawn, a step with no wire keeps its card's ends, said in its label to
/// be the card's.
pub fn draw_wires(board: &mut Board, wires: &[WireEnds<'_>]) {
    use crate::store::loop_diagram::{TEE, end_said, is_fixed};
    let hw = board.half_w;
    let gate_x = board.gate.at.x + board.gate.at.w;
    let gate_mid = board.gate.at.mid_y();
    let (gate_top, gate_bottom) = (board.gate.at.y + 10, board.gate.at.y + board.gate.at.h - 10);
    let fixed = fixed_ends(board);
    let centre = |end: &str| -> Option<(i32, i32)> {
        match end {
            TURN_IN | TURN_ENDS => Some((gate_x, gate_mid)),
            _ => match fixed.of(end) {
                Some(r) => Some((r.mid_x(), r.mid_y())),
                None if is_fixed(end) => None,
                None => board
                    .objects
                    .iter()
                    .find(|o| o.name == end)
                    .map(|o| (o.cx, o.cy)),
            },
        }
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
    // **Where an end meets its piece**, facing the other end's centre.
    let meet = |end: &str, at: (i32, i32), toward: (i32, i32)| -> (i32, i32) {
        match end {
            TURN_IN => (gate_x, (toward.1 - 6).clamp(gate_top, gate_bottom)),
            TURN_ENDS => (gate_x, (toward.1 + 6).clamp(gate_top, gate_bottom)),
            _ => match fixed.of(end) {
                Some(r) => facing(&r, toward),
                None => edge(at, toward),
            },
        }
    };
    let mut drawn = Vec::new();
    let mut wired: Vec<&str> = Vec::new();
    // **Each wire's number and label take a place of their own**
    // (CodeRabbit on #384): the spans already taken, left, right and
    // height, so two wires leaving one start the same way never share one.
    let mut taken: Vec<(i32, i32, i32)> = Vec::new();
    // **What a wire's words keep clear of besides** (the Planner's headless
    // drive of 2026-12-08): each step's symbol and words as they will be
    // drawn, its ends said by its wires where one is drawn to it, and the
    // board's own words. A wire's number and label keep clear of the steps
    // it does not join, since they stand by its own start; what the tee
    // keeps keeps clear of every step.
    let to_be_wired = |name: &str| {
        wires.iter().any(|w| {
            (w.from == name || w.to == name) && centre(w.from).is_some() && centre(w.to).is_some()
        })
    };
    let steps: Vec<(String, Vec<Rect>)> = board
        .objects
        .iter()
        .map(|o| {
            let mut as_drawn = o.clone();
            if to_be_wired(&o.name) {
                as_drawn.ends = WIRED_SAID.to_owned();
            }
            (o.name.clone(), as_drawn.boxes(hw))
        })
        .collect();
    // **A decision drawn with two ways out says it is a chain**: the
    // assembler calls each step in the board's order, so the branch is
    // inside the step's own code. Its place is fixed, so the wires' words
    // keep clear of it (CodeRabbit on #393).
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
    let said: Vec<Rect> = board
        .words
        .iter()
        .chain(&notes)
        .map(|w| words_box(w.x, w.y, w.text, "middle"))
        .collect();
    // **And clear of the fixed pieces** (CodeRabbit on #393): a wire's
    // number, label and what the tee keeps, of every piece but those its own
    // ends meet, since they stand by its start or between its ends.
    let pieces = board.fixed_boxes();
    let spu_boxes: Vec<Rect> = std::iter::once(board.spu.at.clone())
        .chain(
            board
                .spu
                .ports
                .iter()
                .flat_map(|p| [p.at.clone(), p.knob.clone()]),
        )
        .collect();
    let state_boxes = [
        board.state.at.clone(),
        state_rims(board.state.cx, board.state.at.y),
    ];
    let own_pieces = |end: &str| -> Vec<Rect> {
        use crate::store::loop_diagram::{DECODER, STATE};
        match end {
            TURN_IN | TURN_ENDS => vec![board.gate.at.clone()],
            DECODER => spu_boxes.clone(),
            TEE => vec![board.tee.at.clone()],
            STATE => state_boxes.to_vec(),
            _ => Vec::new(),
        }
    };
    for w in wires {
        let (Some(a), Some(b)) = (centre(w.from), centre(w.to)) else {
            continue;
        };
        let from_at = meet(w.from, a, b);
        let to_at = meet(w.to, b, a);
        for end in [w.from, w.to] {
            if !is_fixed(end) && !wired.contains(&end) {
                wired.push(end);
            }
        }
        let label = w.label.unwrap_or("").to_owned();
        let (dx, dy) = (
            f64::from(to_at.0 - from_at.0),
            f64::from(to_at.1 - from_at.1),
        );
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        let along = NUMBER_ALONG.min(length / 2.0);
        let number_x = from_at.0 + (dx / length * along).round() as i32;
        let mut number_y = from_at.1 + (dy / length * along).round() as i32 - 8;
        let number = w.number.to_string();
        let label_x = number_x + width_of(&number) / 2 + 6 + width_of(&label) / 2;
        let left = number_x - width_of(&number) / 2;
        let right = if label.is_empty() {
            number_x + width_of(&number) / 2
        } else {
            label_x + width_of(&label) / 2
        };
        // A span meeting one taken moves down a line until it meets none,
        // however many wires share its start (CodeRabbit on #384), a wire
        // with no overlap keeping its place. The taken spans are finite and
        // each line moves past one, so the search ends.
        let own: Vec<Rect> = own_pieces(w.from)
            .into_iter()
            .chain(own_pieces(w.to))
            .collect();
        let others: Vec<&Rect> = pieces.iter().filter(|r| !own.contains(r)).collect();
        // **Once moved, its own ends count too** (CodeRabbit on #393, round
        // 2): a number stands by its start, on its own step's words or piece
        // where its first place falls; moved off that place by an earlier
        // wire's words or a piece, it moves on past its own steps' symbols
        // and words and the pieces its ends meet, and never onto them.
        let first_y = number_y;
        let own_boxes: Vec<&Rect> = steps
            .iter()
            .filter(|(name, _)| name == w.from || name == w.to)
            .flat_map(|(_, boxes)| boxes)
            .chain(&own)
            .collect();
        let meets_a_step = |y: i32| {
            let span = Rect {
                x: left,
                y: y - 10,
                w: right - left,
                h: 14,
            };
            steps
                .iter()
                .filter(|(name, _)| name != w.from && name != w.to)
                .flat_map(|(_, boxes)| boxes)
                .chain(&said)
                .chain(others.iter().copied())
                .any(|r| overlaps(r, &span))
                || (y != first_y && own_boxes.iter().any(|r| overlaps(r, &span)))
        };
        while taken.iter().any(|&(l, r, y)| {
            left < r + 4 && l < right + 4 && (number_y - y).abs() < WIRE_WORDS_LINE
        }) || meets_a_step(number_y)
        {
            number_y += WIRE_WORDS_LINE;
        }
        taken.push((left, right, number_y));
        let keeps = if w.from == TEE {
            board.tee_keeps.clone()
        } else {
            String::new()
        };
        // **What the tee keeps** stands under the wire's middle, moved down a
        // line past any step or board's words it would meet (the Planner's
        // headless drive of 2026-12-08), and past the wires' words taken.
        let keeps_x = (from_at.0 + to_at.0) / 2;
        let mut keeps_y = (from_at.1 + to_at.1) / 2 + 18;
        if !keeps.is_empty() {
            // Moved off its first place, it moves past the tee and state, its
            // own ends, too (CodeRabbit on #393, round 2).
            let first_y = keeps_y;
            let meets = |y: i32| {
                let b = words_box(keeps_x, y, &keeps, "middle");
                steps
                    .iter()
                    .flat_map(|(_, boxes)| boxes)
                    .chain(&said)
                    .chain(others.iter().copied())
                    .any(|r| overlaps(r, &b))
                    || taken.iter().any(|&(l, r, ty)| {
                        b.x < r + 4 && l < b.x + b.w + 4 && (y - ty).abs() < WIRE_WORDS_LINE
                    })
                    || (y != first_y && own.iter().any(|r| overlaps(r, &b)))
            };
            while meets(keeps_y) {
                keeps_y += WIRE_WORDS_LINE;
            }
            // **Its span taken too** (CodeRabbit on #393, round 2): a later
            // wire's number, moved down past a piece, reads the spans taken,
            // so what the tee keeps is one of them and the number moves past
            // it as past another wire's words.
            let b = words_box(keeps_x, keeps_y, &keeps, "middle");
            taken.push((b.x, b.x + b.w, keeps_y));
        }
        drawn.push(WireDrawn {
            d: format!("M{} {} L{} {}", from_at.0, from_at.1, to_at.0, to_at.1),
            aria: format!(
                "wire {} from {} to {}{}{}",
                w.number,
                end_said(w.from),
                end_said(w.to),
                if label.is_empty() {
                    String::new()
                } else {
                    format!(", its way out {label}")
                },
                if keeps.is_empty() {
                    String::new()
                } else {
                    format!(", what the tee {keeps}")
                }
            ),
            number: Some(w.number),
            number_x,
            number_y,
            label_x,
            label_y: number_y,
            label,
            keeps_x,
            keeps_y,
            keeps,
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
            o.ends = WIRED_SAID.to_owned();
            o.aria.push_str(", its wires drawn");
        } else {
            o.aria.push_str(", its card's ends drawn");
        }
    }
    // **Each number, label and what the tee keeps held whole** (CodeRabbit
    // on #370), its left edge as its right, as the chain notes are.
    for w in &drawn {
        let number = w.number.map(|n| n.to_string()).unwrap_or_default();
        for (x, text) in [
            (w.number_x, number.as_str()),
            (w.label_x, w.label.as_str()),
            (w.keeps_x, w.keeps.as_str()),
        ] {
            if text.is_empty() {
                continue;
            }
            board.width = board.width.max(x + width_of(text) / 2 + 24);
            board.min_x = board.min_x.min(x - width_of(text) / 2 - 24);
        }
        // **Its words' height held too** (CodeRabbit on #384): a number
        // moved down a line past the board's foot stays on the board.
        board.height = board.height.max(w.number_y + 24).max(w.keeps_y + 24);
    }
    for n in &notes {
        board.width = board.width.max(n.x + width_of(n.text) / 2 + 24);
        board.min_x = board.min_x.min(n.x - width_of(n.text) / 2 - 24);
    }
    board.notes = notes;
    board.wires = drawn;
    settle_words(board);
}

/// **The board's words settled clear of what was drawn after them**
/// (CodeRabbit on #393): they stand before the wires, the chain notes and
/// Claude Code's proposal, and a step's ends said by its wires may be
/// longer than its card's; where any line now meets something the board
/// draws, the board's words move down a line together until none does,
/// their place kept where nothing meets them. The boxes are finite and
/// each line moves down, so the search ends.
fn settle_words(board: &mut Board) {
    if board.words.is_empty() {
        return;
    }
    let drawn = board.drawn_boxes();
    let meets = |dy: i32| {
        board.words.iter().any(|w| {
            let b = words_box(w.x, w.y + dy, w.text, "middle");
            drawn.iter().any(|r| overlaps(r, &b))
        })
    };
    let mut dy = 0;
    while meets(dy) {
        dy += 18;
    }
    if dy == 0 {
        return;
    }
    for w in &mut board.words {
        w.y += dy;
        board.height = board.height.max(w.y + 24);
    }
}

/// **What the board says where Weaver Web has laid no loop** (the
/// Planner's note of 2026-12-08): an agent laid before Weaver Web held no
/// default may still carry one on the appliance, so the board never says
/// the agent runs nothing; it says what Weaver Web knows.
pub const NOT_INSTALLED: &str = "No loop installed from Weaver Web";

/// **The line said where no install record of Weaver Web's stands**, under
/// the board's other words in the loop's room; the drawing grows to hold
/// it.
pub fn say_not_installed(board: &mut Board) {
    let x = board.room.x + board.room.w / 2;
    let mut y = board
        .words
        .last()
        .map_or(board.foot + WORDS_UNDER, |w| w.y + 18);
    // **Clear of everything drawn** (the Planner's headless drive of
    // 2026-12-08): the line is said after the rows and the wires stand, so
    // it moves down a line past a step, its words or a wire's words it
    // would meet. The boxes are finite and each line moves down, so the
    // search ends.
    let taken = board.taken();
    while taken
        .iter()
        .any(|r| overlaps(r, &words_box(x, y, NOT_INSTALLED, "middle")))
    {
        y += 18;
    }
    board.words.push(Words {
        x,
        y,
        text: NOT_INSTALLED,
    });
    board.height = board.height.max(y + 20 + 24);
    board.width = board.width.max(x + width_of(NOT_INSTALLED) / 2 + 24);
    board.min_x = board.min_x.min(x - width_of(NOT_INSTALLED) / 2 - 24);
}

/// What the board says where the head was saved as text.
pub const SAVED_AS_TEXT: [&str; 2] = [
    "The loop was saved as text.",
    "Its objects appear once it is assembled.",
];
/// **What the empty board says where no loop is saved** (the operator's
/// ruling of 2026-12-08): Weaver Web holds no default loop, so the loop's
/// room right of the gate is the place the first one is built.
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

/// **State's box rim to rim**: its cylinder's top rim rises above its
/// box's top and its foot's rim falls below its body.
fn state_rims(cx: i32, top: i32) -> Rect {
    Rect {
        x: cx - 50,
        y: top - 12,
        w: 100,
        h: 56 + 24,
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

/// **Where the fixed pieces stand for a count of rows**, each at its
/// fixed place: the gate's top and height, beside the rows, state's top
/// and the board's foot. The SPU stands right of the loop's room from the
/// rows' top, so state stands under whichever is lower.
struct Stations {
    parts_y: i32,
    parts_h: i32,
    state_top: i32,
    foot: i32,
}

fn stations(rows: i32, spu_h: i32) -> Stations {
    let parts_y = ROWS_TOP + 8;
    let parts_h = rows * ROW - 16;
    let state_top = (ROWS_TOP + rows * ROW + 40).max(parts_y + spu_h + 40);
    Stations {
        parts_y,
        parts_h,
        state_top,
        foot: state_top + 100,
    }
}

/// **What the agent's declaration says of the fixed pieces** (Spec 6.3,
/// the board as the harness), read from the declaration saved under its
/// name: each declared decoder by its artifact, with its adapter's where
/// one is declared; and each declared adapter by its artifact. A declared
/// classifier draws no port: the harness
/// opens it, never a loop.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    pub decoders: Vec<(String, Option<String>)>,
    pub adapters: Vec<String>,
}

impl Declared {
    /// **The declaration's pieces**, from the document saved under the
    /// agent's name; none where no declaration is saved or it cannot be
    /// read, and the board then draws the decoder the record names.
    pub fn of(
        named: &anyhow::Result<Option<crate::store::declarations::Saved>>,
    ) -> Option<Declared> {
        use crate::declaration::{Document, Function};
        let Ok(Some(saved)) = named else {
            return None;
        };
        let document = Document::read_saved(&saved.body).ok()?;
        let models = document.boxes.iter().flat_map(|b| b.models.iter());
        Some(Declared {
            decoders: models
                .clone()
                .filter(|m| m.function == Function::Decoder)
                .map(|m| {
                    (
                        m.artifact.clone(),
                        m.adapter.as_ref().map(|a| a.artifact.clone()),
                    )
                })
                .collect(),
            adapters: models
                .filter_map(|m| m.adapter.as_ref().map(|a| a.artifact.clone()))
                .collect(),
        })
    }
}

/// **The fixed pieces' own inputs to the layout** (child 8 of the board as
/// the agent's business process; the board as the harness): each piece's
/// stored place by its word, the centre of its box in the board's units,
/// what the tee keeps, in words, and what the declaration says of the
/// pieces, none where no declaration is read.
#[derive(Debug, Clone, Copy, Default)]
pub struct Platform<'a> {
    pub fixtures: &'a [(&'a str, i32, i32)],
    pub keeps: &'a str,
    pub declared: Option<&'a Declared>,
}

/// **Each fixed piece's box** (child 8): its fixed place for the rows,
/// else its stored place's centre. Moving one moves it alone, its ports
/// with the SPU; nothing else follows another piece, since no line joins
/// two of them. A stored place for a word this board does not draw
/// (`harness`, `residency`, `decoder`, `classify`, `ste100`, before the
/// board as the harness) is not read.
struct Fixtures {
    gate: Rect,
    spu: Rect,
    ports: Vec<Rect>,
    /// The decoder's port, the first solid one, where a card's `decoder`
    /// end meets the SPU.
    decoder: Option<Rect>,
    tee: Rect,
    state: Rect,
    /// **Each port's round connector** (CodeRabbit on #384), centred on the
    /// SPU's left side, which reaches past it and is held in the bounds.
    knobs: Vec<Rect>,
}

/// **A port's round connector's box**: centred on the SPU's left side at
/// the port's row's height.
fn knob_of(spu: &Rect, row: &Rect) -> Rect {
    Rect {
        x: spu.x - KNOB_R,
        y: row.mid_y() - KNOB_R,
        w: 2 * KNOB_R,
        h: 2 * KNOB_R,
    }
}

/// **The SPU's height** for a count of ports: its head and each port.
fn spu_h(ports: usize) -> i32 {
    SPU_HEAD + ports as i32 * PORT_STEP + 8
}

fn fixtures_at(
    at: &Stations,
    x1: i32,
    spu_w: i32,
    ports: &[bool],
    moved: &[(&str, i32, i32)],
) -> Fixtures {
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
    let gate = place(
        "gate",
        Rect {
            x: 0,
            y: at.parts_y,
            w: GATE_W,
            h: at.parts_h,
        },
    );
    // **Right of the loop's room**: the SPU above, the tee and state under
    // it, each at least the room's width from the gate's right side.
    let spu = place(
        "spu",
        Rect {
            x: x1,
            y: at.parts_y,
            w: spu_w,
            h: spu_h(ports.len()),
        },
    );
    let tee = place(
        "tee",
        Rect {
            x: x1,
            y: at.state_top + 28 - TEE_H / 2,
            w: TEE_W,
            h: TEE_H,
        },
    );
    let state = place(
        "state",
        Rect {
            x: x1 + TEE_W + TEE_GAP,
            y: at.state_top,
            w: 100,
            h: 56,
        },
    );
    let port_boxes: Vec<Rect> = (0..ports.len())
        .map(|i| Rect {
            x: spu.x + 12,
            y: spu.y + SPU_HEAD + i as i32 * PORT_STEP,
            w: spu_w - 24,
            h: PORT_H,
        })
        .collect();
    let decoder = ports
        .iter()
        .position(|solid| *solid)
        .map(|i| knob_of(&spu, &port_boxes[i]));
    let knobs = port_boxes.iter().map(|r| knob_of(&spu, r)).collect();
    Fixtures {
        gate,
        spu,
        ports: port_boxes,
        decoder,
        tee,
        state,
        knobs,
    }
}

impl Fixtures {
    /// **Where a card's end meets a fixed piece** (the board as the
    /// harness): the side facing `toward` of the gate, at its middle; of
    /// the decoder's port for `decoder`; of state for
    /// `state`, `tee` or `trace`; none for an end
    /// no piece bears, `harness` among them, since the board itself is the
    /// harness.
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
            // **The gate by either word** (CodeRabbit on #384, round 4): an
            // object saved from its wires writes `turn-in` and `turn-ends`
            // where an older card wrote `gate`.
            "gate" | TURN_IN | TURN_ENDS => Some(face(&self.gate, self.gate.mid_y())),
            "decoder" => self.decoder.as_ref().map(|r| face(r, r.mid_y())),
            "state" | "tee" | "trace" => Some(face(&self.state, self.state.mid_y())),
            _ => None,
        }
    }

    /// Every fixed piece's box, state's rim to rim, each port's and each
    /// port's round connector's.
    fn boxes(&self) -> Vec<&Rect> {
        let mut all = vec![&self.gate, &self.spu, &self.tee, &self.state];
        all.extend(self.ports.iter());
        all.extend(self.knobs.iter());
        all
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
    platform: &dyn Fn(i32) -> Fixtures,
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
        let fx = platform(count);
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
        declared: None,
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
    // loop's room, clear of every piece (the Planner's browser check of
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
    // every other row keeps the board's order.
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
    // **The SPU's ports** (Spec 6.3, the board as the harness), as the
    // declaration names them and WeaverAgent's contracts allow: a solid
    // port for each declared decoder, the load's adapter named on it; a
    // dashed one, "not callable yet", for each declared adapter and for
    // STE100. With no declaration read, the decoder the record names.
    let reported = Declared {
        decoders: vec![(decoder.to_owned(), None)],
        adapters: Vec::new(),
    };
    let declared = platform.declared.unwrap_or(&reported);
    let mut port_said: Vec<(&'static str, String, bool)> = declared
        .decoders
        .iter()
        .map(|(artifact, adapter)| {
            let words = match adapter {
                Some(a) => format!("decoder: {artifact}, with {a}"),
                None => format!("decoder: {artifact}"),
            };
            ("decoder", words, false)
        })
        .collect();
    port_said.extend(
        declared
            .adapters
            .iter()
            .map(|a| ("adapter", format!("adapter {a}: {NOT_CALLABLE_YET}"), true)),
    );
    port_said.push(("ste100", format!("STE100: {NOT_CALLABLE_YET}"), true));
    let solid: Vec<bool> = port_said.iter().map(|(_, _, dashed)| !dashed).collect();
    let (model_w, model_sub, model_whole) = fitted(decoder);
    // **The SPU widens to hold each port's words**, up to a part's most,
    // past which a port's words are cut with the whole in its title.
    let ports_w = port_said
        .iter()
        .map(|(_, said, _)| width_of(said) + 48)
        .max()
        .unwrap_or(0)
        .min(PART_MOST);
    let spu_w = model_w.max(ports_w).max(SPU_LEAST);
    let spu_height = spu_h(port_said.len());
    let fixtures_for = |rows: i32| {
        fixtures_at(
            &stations(rows, spu_height),
            x1,
            spu_w,
            &solid,
            platform.fixtures,
        )
    };
    free_rows(
        &mut rows_of,
        places,
        &fixtures_for,
        (x0 + line_w / 2, symbol_w / 2),
    );
    let rows = rows_of.last().map(|r| r.at + 1).unwrap_or(0).max(1) as i32;
    let lane_n = lane_of.len() as i32;
    rows_of.extend(lane_of);
    let at = stations(rows, spu_height);
    let parts_h = at.parts_h;
    let fx = fixtures_for(rows);
    let gate = Part {
        at: fx.gate.clone(),
        bar_left: fx.gate.x + 10,
        bar_right: fx.gate.x + fx.gate.w - 10,
        cx: fx.gate.mid_x(),
        label_y: fx.gate.y + parts_h / 2 - 4,
        sub_y: fx.gate.y + parts_h / 2 + 14,
        name: "gate",
        sub: "the door".to_owned(),
        whole: None,
    };
    let inner = spu_w - 24 - 2 * 12;
    let ports = port_said
        .into_iter()
        .zip(fx.ports.iter())
        .map(|((part, said, dashed), r)| {
            let most = (inner as f64 / CHAR_W).floor() as usize;
            let (words, whole) = if said.chars().count() > most {
                let cut: String = said.chars().take(most.saturating_sub(CUT.len())).collect();
                (format!("{cut}{CUT}"), Some(said))
            } else {
                (said, None)
            };
            Port {
                part,
                at: r.clone(),
                knob: knob_of(&fx.spu, r),
                words,
                whole,
                words_x: r.x + 12,
                words_y: r.y + 18,
                dashed,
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
        ports,
    };
    // **The loop's room**, never drawn: right of the gate to the pieces
    // right of it, wherever an operator moved either.
    let room_x = fx.gate.x + fx.gate.w;
    let room_right = fx.spu.x.min(fx.tee.x).min(fx.state.x).max(room_x + 1);
    let tee = Tee {
        at: fx.tee.clone(),
        label_y: fx.tee.mid_y() + 5,
    };
    let (sx, state_top) = (fx.state.x, fx.state.y);
    let state = Cylinder {
        at: fx.state.clone(),
        body: format!("M{sx} {state_top} v44 a50 12 0 0 0 100 0 v-44 a50 12 0 0 0 -100 0 z"),
        rim: format!("M{sx} {state_top} a50 12 0 0 0 100 0"),
        cx: fx.state.mid_x(),
        label_y: state_top + 30,
    };
    let foot = at.foot;
    let right_edge = fx.boxes().iter().map(|r| r.x + r.w).max().unwrap_or(0) + 24;
    let hw = symbol_w / 2;
    let mid = x0 + line_w / 2;
    // **The lane** stands past every piece on the right.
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
    // **Once a step stands, the empty board's words go** (the Planner's
    // headless drive of 2026-12-08): a drawn card, or code a standing step
    // bears, is the loop begun, and the words telling how to begin it would
    // run through it. Code no step drew begins nothing.
    let a_step_stands = rows_of.iter().any(|r| r.against != Some(Against::NoStep));
    let said = match made {
        Made::Assembled => None,
        Made::Text => Some(&SAVED_AS_TEXT[..]),
        Made::Unsaved if a_step_stands => None,
        Made::Unsaved => Some(&NONE_SAVED[..]),
    };
    // **The board's words**: under the board's foot, centred in the loop's
    // room right of the gate; where a moved piece leaves the room too narrow
    // for them (CodeRabbit on #384), they start at the gate's side instead,
    // so they stand whole right of the gate.
    let words_x = |lines: &[&str]| {
        let widest = lines.iter().map(|t| width_of(t)).max().unwrap_or(0);
        if room_right - room_x >= widest + 48 {
            (room_x + room_right) / 2
        } else {
            room_x + 24 + widest / 2
        }
    };
    // **Clear of a placed row's symbol and name** (the Planner's headless
    // drive of 2026-12-08): a step dropped under the board's foot stands
    // where its words would; they move down a line until none meets it. A
    // row's symbol and name stand at its centre whatever is said, so the
    // words take their place first, and the row's other lines then keep
    // clear of them. The rows are finite and each line moves down, so the
    // search ends.
    let placed_rows: Vec<Rect> = rows_of
        .iter()
        .filter_map(|r| {
            let (x, y, placed) = centre(r);
            placed.then(|| {
                [
                    Rect {
                        x: x - hw,
                        y: y - 14,
                        w: 2 * hw,
                        h: 28,
                    },
                    words_box(x, y + 4, r.name, "middle"),
                ]
            })
        })
        .flatten()
        .collect();
    // **And clear of the fixed pieces** (CodeRabbit on #393): a moved tee or
    // state may stand under the foot, and a line moved past a step must not
    // land on it; the first place stands wherever it meets neither.
    let mut pieces: Vec<Rect> = fx.boxes().into_iter().cloned().collect();
    pieces.push(state_rims(state.cx, state_top));
    if let Some(l) = &lane {
        pieces.push(l.at.clone());
        pieces.push(words_box(l.label_x, l.label_y, CODE_NO_STEP_DREW, "middle"));
    }
    let words: Vec<Words> = said
        .map(|lines| {
            let x = words_x(lines);
            let mut top = foot + WORDS_UNDER;
            while lines.iter().enumerate().any(|(i, text)| {
                let b = words_box(x, top + i as i32 * 18, text, "middle");
                placed_rows.iter().chain(&pieces).any(|r| overlaps(r, &b))
            }) {
                top += 18;
            }
            lines
                .iter()
                .enumerate()
                .map(|(i, text)| Words {
                    x,
                    y: top + i as i32 * 18,
                    text,
                })
                .collect()
        })
        .unwrap_or_default();
    // **What a placed row's words keep clear of**: the fixed pieces' boxes,
    // state's, and the words the board draws of its own.
    let mut obstacles: Vec<Rect> = fx.boxes().into_iter().cloned().collect();
    obstacles.push(state_rims(state.cx, state_top));
    for w in &words {
        obstacles.push(words_box(w.x, w.y, w.text, "middle"));
    }
    let objects = rows_of
        .iter()
        .map(|o| {
            let sketch = o.sha256.is_none();
            let (mid, y, placed) = centre(o);
            let is_selected = selected == Some(o.id);
            // **Its legs** (the board as the harness): a line from each end
            // its card declares that the board bears, the gate's facing side,
            // the decoder's port, state or another row, to its symbol and
            // on; an end naming the harness, or anything the board does not
            // draw, draws no leg, its ends said in words. **In the lane**,
            // and **with an end left empty** (the Planner's headless drive of
            // 2026-12-08), no card's line is drawn: its wires draw its
            // connections.
            // **Its link's area**: the symbol's width, or, on its own row,
            // the line from one end to the other. **On its own row** a leg
            // meets the gate at the row's height, held inside it, as before.
            let mut hit = format!("M{} {y} H{}", mid - hw, mid + hw);
            let at = |end: &str| {
                anchor(end, o.name, (mid, y)).map(|(x, at_y)| {
                    if !placed && matches!(end, "gate" | TURN_IN | TURN_ENDS) {
                        (x, y.clamp(fx.gate.y, fx.gate.y + fx.gate.h))
                    } else {
                        (x, at_y)
                    }
                })
            };
            let ends = (o.lane.is_none() && !o.from.is_empty() && !o.to.is_empty())
                .then(|| (at(o.from), at(o.to)));
            let (spans, leg_in, leg_out) = match ends {
                Some((Some(a), Some(b))) => {
                    let (p, q) = (edge((mid, y), a), edge((mid, y), b));
                    if !placed {
                        hit = format!("M{} {y} H{}", a.0, b.0);
                    }
                    (
                        true,
                        format!("M{} {} L{} {}", a.0, a.1, p.0, p.1),
                        format!("M{} {} L{} {}", q.0, q.1, b.0, b.1),
                    )
                }
                _ => (false, String::new(), String::new()),
            };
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
                decision: o.symbol == Symbol::Decision,
                stands: o.against != Some(Against::NoStep),
            }
        })
        .collect::<Vec<Drawn>>();
    // **The loop's room**, its top over every row placed in it and its
    // foot under them, as the frame's was.
    let inside: Vec<&Drawn> = rows_of
        .iter()
        .zip(&objects)
        .filter(|(r, o)| centre(r).2 && o.cx >= room_x && o.cx <= room_right)
        .map(|(_, o)| o)
        .collect();
    let room_bottom = words.last().map_or(foot + 24, |w| w.y + 20).max(
        inside
            .iter()
            .map(|o| (o.cy + 14).max(o.hash_y).max(o.untested_y).max(o.state_y) + 16)
            .max()
            .unwrap_or(0),
    );
    let room_top = inside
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
        .fold(ROOM_TOP, i32::min);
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
        .max(lane.as_ref().map_or(0, |l| l.at.x + l.at.w + 24))
        .max(
            words
                .iter()
                .map(|w| w.x + width_of(w.text) / 2 + 24)
                .max()
                .unwrap_or(0),
        );
    let height = objects
        .iter()
        .map(|o| (o.cy + 42).max(o.hash_y).max(o.untested_y).max(o.state_y) + 24)
        .fold(room_bottom + 24, i32::max)
        .max(lane.as_ref().map_or(0, |l| l.at.y + l.at.h + 24))
        .max(fx.boxes().iter().map(|r| r.y + r.h + 40).max().unwrap_or(0));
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
        // **The board's words**, their start as their end.
        .min(
            words
                .iter()
                .map(|w| w.x - width_of(w.text) / 2 - 24)
                .min()
                .unwrap_or(0),
        )
        // **A piece moved past the left edge** is held whole with the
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
        .min(room_top - 24);
    Board {
        min_x,
        min_y,
        width,
        height,
        room: Rect {
            x: room_x,
            y: room_top,
            w: room_right - room_x,
            h: room_bottom - room_top,
        },
        gate,
        spu,
        tee,
        state,
        tee_keeps: format!("keeps: {}", platform.keeps),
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
        assert!(agreed.cx < board.room.x + board.room.w, "on the line");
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
        assert!(o.cx < board.room.x + board.room.w, "on the line");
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
            sketch_id: "dr-1",
            name: "check_room",
            symbol: Symbol::Decision,
            from: "",
            to: "",
            no_asks: true,
        };
        let full = Sketched {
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
            number: 1,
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
    /// inside the gate's box and ran into the decoder's; the board as the
    /// harness): where no assembly made the head, each line of the board's
    /// words stands in the loop's room right of the gate, under the rows and
    /// state, and its box meets neither the gate's box, the SPU's, a port's,
    /// the tee's, state's, nor a drawn card's symbol or words, by the
    /// layout's own coordinates.
    ///
    /// Perturbation: centre the words on the whole board, the SPU's
    /// included, rather than the loop's room, and the lines stand right of
    /// the room, under the SPU.
    #[test]
    fn the_boards_words_meet_nothing_it_draws() {
        let sketches = [Sketched {
            sketch_id: "dr-1",
            name: "keep_note",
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
                Made::Unsaved if !cards.is_empty() => 0,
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
                ("the SPU", board.spu.at.clone()),
                ("the state", state),
                ("the tee", board.tee.at.clone()),
            ];
            for c in &board.spu.ports {
                drawn.push(("a port", c.at.clone()));
            }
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
            let room = &board.room;
            let rows_under = board
                .objects
                .iter()
                .map(|o| o.hash_y.max(o.state_y))
                .max()
                .unwrap_or(0);
            for w in &board.words {
                let at = words_box(w.x, w.y, w.text, "middle");
                for (what, r) in &drawn {
                    assert!(!overlaps(&at, r), "{made:?}: {:?} meets {what}", w.text);
                }
                assert!(
                    at.y > foot && at.y > rows_under,
                    "{made:?}: {:?} under the rows and state",
                    w.text
                );
                assert!(
                    at.x >= board.gate.at.x + board.gate.at.w
                        && at.x + at.w <= board.spu.at.x
                        && at.x >= room.x
                        && at.x + at.w <= room.x + room.w
                        && at.y + at.h <= room.y + room.h,
                    "{made:?}: {:?} in the loop's room right of the gate, {at:?} in {room:?}",
                    w.text
                );
            }
        }
    }

    /// **The driven case** (the Planner's headless drive of 2026-12-08): an
    /// agent with nothing saved, one step dropped right of the gate in the
    /// loop's room with no ends and no asks, its name `draft_reply`, the
    /// ruled default kept by the tee; `wire` draws the tee's wire to state.
    fn driven(at: (i32, i32), made: Made, wire: bool) -> Board {
        let card = Sketched {
            sketch_id: "dr-1",
            name: "draft_reply",
            symbol: Symbol::Process,
            from: "",
            to: "",
            no_asks: true,
        };
        let places = [("draft_reply", at.0, at.1)];
        let declared = declared(&[("m.gguf", None)]);
        let platform = Platform {
            fixtures: &[],
            keeps: crate::surfaces::loop_parts::TEE_RULED_DEFAULT,
            declared: Some(&declared),
        };
        let mut board = lay_out_with(
            &[],
            &[card],
            &places,
            &platform,
            made,
            "a model",
            None,
            "/p",
        );
        if wire {
            draw_wires(&mut board, &[tee_wire()]);
        }
        board
    }

    fn tee_wire() -> WireEnds<'static> {
        WireEnds {
            number: 1,
            from: "tee",
            to: "state",
            label: None,
            href: None,
            selected: false,
        }
    }

    /// **The driven drops**: under the board's foot, where the board's
    /// words stand, and beside the tee, where what it keeps is said.
    const UNDER_THE_FOOT: (i32, i32) = (520, 380);
    const BESIDE_THE_TEE: (i32, i32) = (800, 300);

    /// The boxes of the driven step: its symbol and each line of its words.
    fn step_boxes(board: &Board) -> Vec<Rect> {
        let o = board
            .objects
            .iter()
            .find(|o| o.name == "draft_reply")
            .unwrap();
        o.boxes(board.half_w)
    }

    /// **Once a step stands, the empty board's words go** (the Planner's
    /// headless drive of 2026-12-08, where "No loop yet: drag a step from
    /// Pieces..." ran through the step just dropped): the driven agent's
    /// board says them before the drop and not after it; a saved object a
    /// standing step bears takes them away too, and code no step drew does
    /// not.
    ///
    /// Perturbation: say the empty board's words whatever stands, and the
    /// driven board says them through its step.
    #[test]
    fn the_empty_boards_words_go_once_a_step_stands() {
        let said = |b: &Board| b.words.iter().map(|w| w.text).collect::<Vec<_>>();
        let empty = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        assert_eq!(said(&empty), NONE_SAVED.to_vec());
        for at in [UNDER_THE_FOOT, BESIDE_THE_TEE] {
            let board = driven(at, Made::Unsaved, true);
            assert!(board.words.is_empty(), "{at:?}: {:?}", said(&board));
        }
        let object = |against| Placed {
            object_id: "ob-1",
            name: "keep_note",
            symbol: Symbol::Process,
            from: "gate",
            to: "state",
            sha256: "ab",
            passed: true,
            assembled: false,
            against,
        };
        for (against, words) in [
            (Against::Coded, Vec::new()),
            (Against::Otherwise, Vec::new()),
            (Against::NoStep, NONE_SAVED.to_vec()),
        ] {
            let board = lay_out(
                &[object(against)],
                &[],
                &[],
                Made::Unsaved,
                "a model",
                None,
                "/p",
            );
            assert_eq!(said(&board), words, "{against:?}");
        }
    }

    /// **"No loop installed from Weaver Web" stands clear of a dropped
    /// step** (the Planner's headless drive of 2026-12-08): on the driven
    /// board with the step dropped under the board's foot and the tee's
    /// wire drawn, the line, said last, meets neither the step's symbol nor
    /// any line of its words, nor any wire's words, though at its first
    /// place it met the step; the board holds it.
    ///
    /// Perturbation: say the line at its first place, and it runs through
    /// the step.
    #[test]
    fn not_installed_stands_clear_of_a_dropped_step() {
        let mut board = driven(UNDER_THE_FOOT, Made::Unsaved, true);
        let first = words_box(
            board.room.x + board.room.w / 2,
            board.foot + WORDS_UNDER,
            NOT_INSTALLED,
            "middle",
        );
        let step = step_boxes(&board);
        assert!(
            step.iter().any(|r| overlaps(r, &first)),
            "{first:?} {step:?}"
        );
        say_not_installed(&mut board);
        let w = board.words.last().unwrap();
        assert_eq!(w.text, NOT_INSTALLED);
        let line = words_box(w.x, w.y, w.text, "middle");
        for r in step.iter().chain(
            board
                .wires
                .iter()
                .flat_map(|w| w.boxes())
                .collect::<Vec<_>>()
                .iter(),
        ) {
            assert!(!overlaps(r, &line), "{line:?} meets {r:?}");
        }
        assert!(board.height >= line.y + line.h, "{} {line:?}", board.height);
    }

    /// **What the tee keeps stands clear of a dropped step** (the Planner's
    /// headless drive of 2026-12-08, where "keeps: the ruled default..."
    /// ran through the step): on the driven board with the step dropped
    /// beside the tee, the tee's wire's words meet neither the step's
    /// symbol nor any line of its words, though under the wire's middle
    /// they met it; the board holds them.
    ///
    /// Perturbation: say what the tee keeps under the wire's middle
    /// whatever stands there, and it runs through the step.
    #[test]
    fn what_the_tee_keeps_stands_clear_of_a_dropped_step() {
        let board = driven(BESIDE_THE_TEE, Made::Unsaved, true);
        let w = &board.wires[0];
        assert!(
            w.keeps.starts_with("keeps: the ruled default"),
            "{}",
            w.keeps
        );
        let (tee, state) = (&board.tee.at, &board.state.at);
        let first = words_box(
            (tee.x + tee.w + state.x) / 2,
            tee.mid_y() + 18,
            &w.keeps,
            "middle",
        );
        let step = step_boxes(&board);
        assert!(
            step.iter().any(|r| overlaps(r, &first)),
            "{first:?} {step:?}"
        );
        let keeps = words_box(w.keeps_x, w.keeps_y, &w.keeps, "middle");
        for r in &step {
            assert!(!overlaps(r, &keeps), "{keeps:?} meets {r:?}");
        }
        assert!(board.height >= keeps.y + keeps.h + 24);
    }

    /// **The board's words stand clear of a placed step's symbol and name**
    /// (the Planner's headless drive of 2026-12-08): on the driven board
    /// with a head saved as text, whose words stay with a step standing,
    /// and the step dropped under the board's foot, no line of the words
    /// meets the step's symbol or any line of its words, though at their
    /// first place they met its symbol.
    ///
    /// Perturbation: keep the words at their first place under the foot,
    /// and they run through the step.
    #[test]
    fn the_boards_words_stand_clear_of_a_dropped_step() {
        let board = driven(UNDER_THE_FOOT, Made::Text, true);
        assert_eq!(board.words.len(), SAVED_AS_TEXT.len());
        let step = step_boxes(&board);
        let x = board.words[0].x;
        let first = words_box(x, board.foot + WORDS_UNDER, SAVED_AS_TEXT[0], "middle");
        assert!(
            step.iter().any(|r| overlaps(r, &first)),
            "{first:?} {step:?}"
        );
        for w in &board.words {
            let line = words_box(w.x, w.y, w.text, "middle");
            for r in &step {
                assert!(!overlaps(r, &line), "{:?}: {line:?} meets {r:?}", w.text);
            }
        }
    }

    /// **A card on a board laid out with its pieces' stored places**, a
    /// head made as `made`, the declaration the driven board's (two ports).
    fn laid(
        cards: &[Sketched<'_>],
        places: &[(&str, i32, i32)],
        fixtures: &[(&str, i32, i32)],
        made: Made,
    ) -> Board {
        let declared = declared(&[("m.gguf", None)]);
        let platform = Platform {
            fixtures,
            keeps: crate::surfaces::loop_parts::TEE_RULED_DEFAULT,
            declared: Some(&declared),
        };
        lay_out_with(&[], cards, places, &platform, made, "a model", None, "/p")
    }

    fn card<'a>(name: &'a str, symbol: Symbol) -> Sketched<'a> {
        Sketched {
            sketch_id: "dr-1",
            name,
            symbol,
            from: "",
            to: "",
            no_asks: true,
        }
    }

    /// **Every fixed piece's box as the tests count them**: the gate, the
    /// SPU, each port and its connector, the tee and state rim to rim.
    fn pieces(board: &Board) -> Vec<(&'static str, Rect)> {
        let mut out = vec![
            ("gate", board.gate.at.clone()),
            ("spu", board.spu.at.clone()),
            ("tee", board.tee.at.clone()),
            ("state", board.state.at.clone()),
            (
                "state",
                Rect {
                    x: board.state.cx - 50,
                    y: board.state.at.y - 12,
                    w: 100,
                    h: 80,
                },
            ),
        ];
        for p in &board.spu.ports {
            out.push(("spu", p.at.clone()));
            out.push(("spu", p.knob.clone()));
        }
        out
    }

    fn proposal(steps: &[(&str, i32, i32)]) -> crate::store::loop_proposal::Standing {
        use crate::store::loop_proposal::{Proposed, ProposedStep, Standing};
        Standing {
            proposal_id: format!("pd-{}", "0".repeat(16)),
            turn: 1,
            proposed: Proposed {
                steps: steps
                    .iter()
                    .map(|&(name, x, y)| ProposedStep {
                        name: name.to_owned(),
                        symbol: "process".to_owned(),
                        x: Some(x),
                        y: Some(y),
                    })
                    .collect(),
                wires: Vec::new(),
            },
            accepted_steps: Vec::new(),
            accepted_wires: Vec::new(),
            said: None,
        }
    }

    fn proposed_boxes(board: &Board) -> Vec<Rect> {
        let layer = board.proposal.as_ref().expect("the proposal is drawn");
        let mut out = vec![words_box(
            layer.label_x,
            layer.label_y,
            &layer.label,
            "start",
        )];
        for s in &layer.steps {
            out.push(Rect {
                x: s.cx - board.half_w,
                y: s.cy - 14,
                w: 2 * board.half_w,
                h: 28,
            });
            out.push(words_box(s.cx, s.name_y, &s.name, "middle"));
        }
        out
    }

    /// **"No loop installed from Weaver Web" stands clear of a proposed
    /// step** (CodeRabbit on #393): on a board with no loop saved, one drawn
    /// step standing, so the empty board says nothing, and Claude Code's
    /// proposed step at (520, 374), where the line would first stand, the
    /// line meets neither the proposed step's symbol, its name nor the
    /// proposal's label.
    ///
    /// Perturbation: leave the proposal out of what the board draws, and
    /// the line stands on the proposed step.
    #[test]
    fn not_installed_stands_clear_of_a_proposed_step() {
        let mut board = driven(BESIDE_THE_TEE, Made::Unsaved, false);
        draw_wires(&mut board, &[]);
        assert!(board.words.is_empty(), "{:?}", board.words);
        draw_proposal(&mut board, &proposal(&[("welcome", 520, 374)]));
        let proposed = proposed_boxes(&board);
        let x = board.room.x + board.room.w / 2;
        let first = words_box(x, board.foot + WORDS_UNDER, NOT_INSTALLED, "middle");
        assert!(
            proposed.iter().any(|r| overlaps(r, &first)),
            "{first:?} {proposed:?}"
        );
        say_not_installed(&mut board);
        let w = board.words.last().unwrap();
        assert_eq!(w.text, NOT_INSTALLED);
        let line = words_box(w.x, w.y, w.text, "middle");
        for r in &proposed {
            assert!(!overlaps(r, &line), "{line:?} meets {r:?}");
        }
    }

    /// **The board's words stand clear of a moved tee** (CodeRabbit on
    /// #393): a head saved as text, two SPU ports, the tee moved to
    /// (350, 416). With no step under the foot the words keep their first
    /// place, which clears the tee; with `draft_reply` dropped at
    /// (321, 380) they move past the step, and where clearing the step
    /// alone would set them on the tee, they move past it too.
    ///
    /// Perturbation: let the words move past the steps alone, and they
    /// stand on the tee.
    #[test]
    fn the_boards_words_stand_clear_of_a_moved_tee() {
        let tee = [("tee", 350, 416)];
        let cards = [card("draft_reply", Symbol::Process)];
        let alone = laid(&cards, &[], &tee, Made::Text);
        assert_eq!(alone.spu.ports.len(), 2);
        assert_eq!(alone.words[0].y, alone.foot + WORDS_UNDER);
        let board = laid(&cards, &[("draft_reply", 321, 380)], &tee, Made::Text);
        let step = step_boxes(&board);
        let x = board.words[0].x;
        let lines = |top: i32| -> Vec<Rect> {
            SAVED_AS_TEXT
                .iter()
                .enumerate()
                .map(|(i, t)| words_box(x, top + i as i32 * 18, t, "middle"))
                .collect()
        };
        let mut past_the_step = board.foot + WORDS_UNDER;
        while lines(past_the_step)
            .iter()
            .any(|b| step.iter().any(|r| overlaps(r, b)))
        {
            past_the_step += 18;
        }
        assert!(
            lines(past_the_step)
                .iter()
                .any(|b| overlaps(&board.tee.at, b)),
            "the case: past the step alone, the words meet the tee"
        );
        for w in &board.words {
            let line = words_box(w.x, w.y, w.text, "middle");
            for r in &step {
                assert!(!overlaps(r, &line), "{:?}: {line:?} meets {r:?}", w.text);
            }
            for (name, r) in pieces(&board) {
                assert!(
                    !overlaps(&r, &line),
                    "{:?}: {line:?} meets the {name} {r:?}",
                    w.text
                );
            }
        }
    }

    /// **The board's words stand clear of a proposed step** (CodeRabbit on
    /// #393): Claude Code's proposal is drawn after the board's words, and
    /// a proposed step stood where they first stand moves them down past
    /// it, its symbol, its name and the proposal's label.
    ///
    /// Perturbation: settle nothing after the proposal, and the words stand
    /// on the proposed step.
    #[test]
    fn the_boards_words_stand_clear_of_a_proposed_step() {
        let mut board = lay_out(&[], &[], &[], Made::Text, "a model", None, "/p");
        draw_wires(&mut board, &[]);
        let (x, y) = (board.words[0].x, board.words[0].y);
        draw_proposal(&mut board, &proposal(&[("welcome", x, y)]));
        let proposed = proposed_boxes(&board);
        assert!(board.words.len() == SAVED_AS_TEXT.len());
        for w in &board.words {
            let line = words_box(w.x, w.y, w.text, "middle");
            for r in &proposed {
                assert!(!overlaps(r, &line), "{:?}: {line:?} meets {r:?}", w.text);
            }
        }
        assert!(board.words[0].y > y);
        let last = board.words.last().unwrap();
        assert!(board.height >= last.y + 24);
    }

    /// **The board's words stand clear of a chain note** (CodeRabbit on
    /// #393): a decision placed under the words, its symbol and name clear
    /// of them, says it is a chain once two wires leave it, 36 units above
    /// its centre, on the words' last line; the words move down past it.
    ///
    /// Perturbation: settle nothing after the wires, and the note stands on
    /// the words.
    #[test]
    fn the_boards_words_stand_clear_of_a_chain_note() {
        let cards = [card("branch", Symbol::Decision)];
        let bare = laid(&cards, &[], &[], Made::Text);
        let (x, last) = (bare.words[0].x, bare.words.last().unwrap().y);
        let mut board = laid(&cards, &[("branch", x, last + 36)], &[], Made::Text);
        assert_eq!(
            board.words.last().unwrap().y,
            last,
            "the symbol clears them"
        );
        let out = |number| WireEnds {
            number,
            from: "branch",
            to: TURN_ENDS,
            label: None,
            href: None,
            selected: false,
        };
        draw_wires(&mut board, &[out(1), out(2)]);
        assert_eq!(board.notes.len(), 1);
        let n = &board.notes[0];
        let note = words_box(n.x, n.y, n.text, "middle");
        for w in &board.words {
            let line = words_box(w.x, w.y, w.text, "middle");
            assert!(
                !overlaps(&note, &line),
                "{:?}: {line:?} meets {note:?}",
                w.text
            );
        }
    }

    /// **A wire's number stands clear of a piece its wire does not join**
    /// (CodeRabbit on #393): the tee moved onto the first line of the
    /// number of a wire from a step to the turn's end; the number moves
    /// down past it, and the gate, its own end, stays beside it.
    ///
    /// Perturbation: let a number pass over the fixed pieces, and it stands
    /// on the tee.
    #[test]
    fn a_wires_number_stands_clear_of_a_piece_it_does_not_join() {
        let cards = [card("draft_reply", Symbol::Process)];
        let at = [("draft_reply", 640, 300)];
        let wire = [WireEnds {
            number: 1,
            from: "draft_reply",
            to: TURN_ENDS,
            label: None,
            href: None,
            selected: false,
        }];
        let mut first = laid(&cards, &at, &[], Made::Unsaved);
        draw_wires(&mut first, &wire);
        let w = &first.wires[0];
        let number = words_box(w.number_x, w.number_y, "1", "middle");
        let mut board = laid(
            &cards,
            &at,
            &[("tee", number.mid_x(), number.mid_y())],
            Made::Unsaved,
        );
        draw_wires(&mut board, &wire);
        assert!(overlaps(&board.tee.at, &number), "the case: {number:?}");
        let w = &board.wires[0];
        let placed = words_box(w.number_x, w.number_y, "1", "middle");
        for (name, r) in pieces(&board) {
            if name != "gate" {
                assert!(!overlaps(&r, &placed), "{placed:?} meets the {name} {r:?}");
            }
        }
    }

    /// **What the tee keeps stands clear of a piece its wire does not
    /// join** (CodeRabbit on #393): the tee moved above the SPU and state
    /// under it, so the wire's middle falls on the SPU; what the tee keeps
    /// moves down past the SPU and its ports, and stands between its own
    /// ends as before.
    ///
    /// Perturbation: let what the tee keeps pass over the fixed pieces, and
    /// it stands on the SPU.
    #[test]
    fn what_the_tee_keeps_stands_clear_of_a_piece_it_does_not_join() {
        let bare = laid(&[], &[], &[], Made::Unsaved);
        let spu = bare.spu.at.clone();
        let fixtures = [
            ("tee", spu.mid_x(), spu.y - 40),
            ("state", spu.mid_x(), spu.y + spu.h + 80),
        ];
        let mut board = laid(&[], &[], &fixtures, Made::Unsaved);
        draw_wires(&mut board, &[tee_wire()]);
        let w = &board.wires[0];
        let (tee, state) = (&board.tee.at, &board.state.at);
        let first = words_box(
            w.keeps_x,
            (tee.y + tee.h + state.y) / 2 + 18,
            &w.keeps,
            "middle",
        );
        assert!(overlaps(&board.spu.at, &first), "the case: {first:?}");
        let keeps = words_box(w.keeps_x, w.keeps_y, &w.keeps, "middle");
        for (name, r) in pieces(&board) {
            if name != "tee" && name != "state" {
                assert!(!overlaps(&r, &keeps), "{keeps:?} meets the {name} {r:?}");
            }
        }
    }

    /// **A wire's number stands clear of what the tee keeps** (CodeRabbit
    /// on #393, round 2), its case as given: a bare step `s` at (1000, 200),
    /// two SPU ports, the tee's centre at (1000, 100), state's at
    /// (1000, 500) and the SPU's at (1070, 233); the tee's wire drawn
    /// first, then `s` to the turn's end, with no labels. What the tee keeps
    /// stays at (1000, 311); the second number, moved down past the SPU,
    /// moves past what the tee keeps too.
    ///
    /// Perturbation: take no span for what the tee keeps, and the number
    /// stands on it at (946, 319).
    #[test]
    fn a_wires_number_stands_clear_of_what_the_tee_keeps() {
        let cards = [card("s", Symbol::Process)];
        let fixtures = [("tee", 1000, 100), ("state", 1000, 500), ("spu", 1070, 233)];
        let mut board = laid(&cards, &[("s", 1000, 200)], &fixtures, Made::Unsaved);
        assert_eq!(board.spu.ports.len(), 2);
        let out = WireEnds {
            number: 2,
            from: "s",
            to: TURN_ENDS,
            label: None,
            href: None,
            selected: false,
        };
        draw_wires(&mut board, &[tee_wire(), out]);
        let tee = &board.wires[0];
        assert_eq!((tee.keeps_x, tee.keeps_y), (1000, 311));
        let keeps = words_box(tee.keeps_x, tee.keeps_y, &tee.keeps, "middle");
        let second = &board.wires[1];
        assert_eq!(second.number_x, 946);
        let first = words_box(946, 191, "2", "middle");
        assert!(overlaps(&board.spu.at, &first), "the case: {first:?}");
        let number = words_box(second.number_x, second.number_y, "2", "middle");
        assert!(!overlaps(&keeps, &number), "{number:?} meets {keeps:?}");
        for (name, r) in pieces(&board) {
            if name != "gate" {
                assert!(!overlaps(&r, &number), "{number:?} meets the {name} {r:?}");
            }
        }
    }

    /// **A moved number never stands on its own step's words** (CodeRabbit
    /// on #393, round 2): three wires leave `s` downward, the second and the
    /// third to one step; the first number stands at its place by the start,
    /// on `s`'s words below its symbol, and each later one, moved down past
    /// the numbers taken, moves on past `s`'s words too.
    ///
    /// Perturbation: let a moved number pass over its own ends, and the
    /// second stands on `s`'s words.
    #[test]
    fn a_moved_number_never_stands_on_its_own_steps_words() {
        let cards = [
            card("s", Symbol::Process),
            Sketched {
                sketch_id: "dr-2",
                ..card("t1", Symbol::Process)
            },
            Sketched {
                sketch_id: "dr-3",
                ..card("t2", Symbol::Process)
            },
        ];
        let mut board = laid(
            &cards,
            &[("s", 640, 200), ("t1", 640, 420), ("t2", 660, 440)],
            &[],
            Made::Unsaved,
        );
        let wire = |number, to| WireEnds {
            number,
            from: "s",
            to,
            label: None,
            href: None,
            selected: false,
        };
        draw_wires(&mut board, &[wire(1, "t1"), wire(2, "t2"), wire(3, "t2")]);
        let s = board.objects.iter().find(|o| o.name == "s").unwrap();
        let own = s.boxes(board.half_w);
        let number = |w: &WireDrawn| {
            words_box(
                w.number_x,
                w.number_y,
                &w.number.unwrap().to_string(),
                "middle",
            )
        };
        let first = number(&board.wires[0]);
        assert!(
            own.iter().any(|r| overlaps(r, &first)),
            "the case: {first:?}"
        );
        let next = words_box(board.wires[1].number_x, first.y + 10 + 16, "2", "middle");
        assert!(own.iter().any(|r| overlaps(r, &next)), "the case: {next:?}");
        for w in &board.wires[1..] {
            let n = number(w);
            for r in &own {
                assert!(!overlaps(r, &n), "{n:?} meets {r:?}");
            }
        }
    }

    /// **What the tee keeps, moved, never stands on state** (CodeRabbit on
    /// #393, round 2): the tee above state, a step dropped under the wire's
    /// middle; what the tee keeps moves down past the step, and on past
    /// state, its own end, rather than onto it.
    ///
    /// Perturbation: let what the tee keeps, moved, pass over its own ends,
    /// and it stands on state.
    #[test]
    fn what_the_tee_keeps_moved_never_stands_on_state() {
        let cards = [card("s", Symbol::Process)];
        let mut board = laid(
            &cards,
            &[("s", 800, 200)],
            &[("tee", 800, 100), ("state", 800, 280)],
            Made::Unsaved,
        );
        draw_wires(&mut board, &[tee_wire()]);
        let w = &board.wires[0];
        let keeps = words_box(w.keeps_x, w.keeps_y, &w.keeps, "middle");
        let (tee, state) = (&board.tee.at, &board.state.at);
        let first = (tee.y + tee.h + state.y) / 2 + 18;
        assert!(w.keeps_y > first, "the case: it moved");
        for (name, r) in pieces(&board) {
            assert!(!overlaps(&r, &keeps), "{keeps:?} meets the {name} {r:?}");
        }
        let s = board.objects.iter().find(|o| o.name == "s").unwrap();
        for r in s.boxes(board.half_w) {
            assert!(!overlaps(&r, &keeps), "{keeps:?} meets {r:?}");
        }
    }

    /// **A wire's number stands clear of a chain note** (CodeRabbit on
    /// #393): a decision with two ways out, one straight up to a step above
    /// it, whose number would stand on the decision's chain note; it moves
    /// down past the note.
    ///
    /// Perturbation: leave the chain notes out of what the wires' words
    /// keep clear of, and the number stands on the note.
    #[test]
    fn a_wires_number_stands_clear_of_a_chain_note() {
        let cards = [
            card("branch", Symbol::Decision),
            Sketched {
                sketch_id: "dr-2",
                ..card("above", Symbol::Process)
            },
        ];
        let mut board = laid(
            &cards,
            &[("branch", 640, 420), ("above", 640, 220)],
            &[],
            Made::Unsaved,
        );
        let wire = |number, to| WireEnds {
            number,
            from: "branch",
            to,
            label: None,
            href: None,
            selected: false,
        };
        draw_wires(&mut board, &[wire(1, "above"), wire(2, TURN_ENDS)]);
        let n = &board.notes[0];
        let note = words_box(n.x, n.y, n.text, "middle");
        let up = &board.wires[0];
        let first = words_box(up.number_x, 420 - 12 - 18 - 8, "1", "middle");
        assert!(overlaps(&note, &first), "the case: {first:?} {note:?}");
        let placed = words_box(up.number_x, up.number_y, "1", "middle");
        assert!(!overlaps(&note, &placed), "{placed:?} meets {note:?}");
    }

    /// **A wire's number stands clear of a step it does not join** (the
    /// Planner's headless drive of 2026-12-08): on the driven board with
    /// the step dropped by the gate and a second step wired from the turn
    /// in, that wire's number meets neither the dropped step's symbol nor
    /// any line of its words, though on its first line it met them.
    ///
    /// Perturbation: let a wire's number keep its first line whatever step
    /// stands there, and it meets the dropped step.
    #[test]
    fn a_wires_number_stands_clear_of_a_step_it_does_not_join() {
        let cards = [
            Sketched {
                sketch_id: "dr-1",
                name: "draft_reply",
                symbol: Symbol::Process,
                from: "",
                to: "",
                no_asks: true,
            },
            Sketched {
                sketch_id: "dr-2",
                name: "check_room",
                symbol: Symbol::Process,
                from: "",
                to: "",
                no_asks: true,
            },
        ];
        let places = [("draft_reply", 190, 190)];
        let board = under(&cards, &places, &[], &declared(&[("m.gguf", None)]));
        let wire = WireEnds {
            number: 1,
            from: "turn-in",
            to: "check_room",
            label: None,
            href: None,
            selected: false,
        };
        let mut alone = board.clone();
        alone.objects.retain(|o| o.name != "draft_reply");
        draw_wires(&mut alone, std::slice::from_ref(&wire));
        let mut both = board;
        draw_wires(&mut both, std::slice::from_ref(&wire));
        let step = step_boxes(&both);
        let first = alone.wires[0].boxes();
        assert!(
            step.iter().any(|r| first.iter().any(|b| overlaps(r, b))),
            "{first:?} {step:?}"
        );
        for b in both.wires[0].boxes() {
            for r in &step {
                assert!(!overlaps(r, &b), "{b:?} meets {r:?}");
            }
        }
    }

    /// **A placed row's words stand clear of the fixed pieces** (the
    /// Planner's browser check of 2026-12-04; the board as the harness): a
    /// card placed beside the SPU has its ends' words moved off the SPU's
    /// box, and one placed over the board's own words has its hash moved
    /// off them, where under its symbol they would have met.
    ///
    /// Perturbation: draw a placed row's words at its centre as before,
    /// and its ends cross the SPU's box.
    #[test]
    fn a_placed_rows_words_stand_clear_of_the_parts() {
        let cards = [Sketched {
            sketch_id: "dr-1",
            name: "keep_note",
            symbol: Symbol::Decision,
            from: "gate",
            to: "decoder",
            no_asks: false,
        }];
        // A head saved as text keeps its words with a card standing; the
        // empty board's words go once one does.
        let bare = lay_out(&[], &cards, &[], Made::Text, "a model", None, "/p");
        let spu = bare.spu.at.clone();
        let said = &bare.words[0];
        let own = words_box(said.x, said.y, said.text, "middle");
        let beside = (spu.x - 30, spu.y + 40);
        let over = (said.x, said.y - 20);
        assert!(overlaps(
            &words_box(beside.0, beside.1 - 20, "gate to decoder", "middle"),
            &spu
        ));
        assert!(overlaps(
            &words_box(over.0, over.1 + 28, DRAWN_NO_CODE, "middle"),
            &own
        ));
        for (x, y) in [beside, over] {
            let places = [("keep_note", x, y)];
            let board = lay_out(&[], &cards, &places, Made::Text, "a model", None, "/p");
            let o = &board.objects[0];
            assert_eq!((o.cx, o.cy), (x, y));
            let ends = words_box(o.ends_x, o.ends_y, &o.ends, "middle");
            let hash = words_box(o.hash_x, o.hash_y, &o.hash, "middle");
            let said = &board.words[0];
            let own = words_box(said.x, said.y, said.text, "middle");
            for words in [&ends, &hash] {
                for part in [
                    &board.spu.at,
                    &board.gate.at,
                    &board.state.at,
                    &board.tee.at,
                    &own,
                ] {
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
                sketch_id: "dr-1",
                name: "check_room",
                symbol: Symbol::Decision,
                from: "gate",
                to: "decoder",
                no_asks: false,
            },
            Sketched {
                sketch_id: "dr-2",
                name: "put_turn",
                symbol: Symbol::Process,
                from: "gate",
                to: "decoder",
                no_asks: false,
            },
            Sketched {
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
                    number: 1,
                    from: "turn-in",
                    to: "check_room",
                    label: None,
                    href: None,
                    selected: false,
                },
                WireEnds {
                    number: 2,
                    from: "check_room",
                    to: "put_turn",
                    label: Some("yes"),
                    href: None,
                    selected: false,
                },
                WireEnds {
                    number: 3,
                    from: "put_turn",
                    to: "turn-ends",
                    label: None,
                    href: None,
                    selected: false,
                },
                WireEnds {
                    number: 4,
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
        assert_eq!(turn_in.aria, "wire 1 from turn in to check_room");
        let between = &board.wires[1];
        assert_eq!(between.d, "M300 132 L300 288");
        // **Its number at its start, its label beside it** (the board as the
        // harness, child 3).
        assert_eq!(
            (between.number, between.number_x, between.number_y),
            (Some(2), 300, 132 + 18 - 8)
        );
        assert_eq!(between.label, "yes");
        assert_eq!(between.label_y, between.number_y);
        assert!(between.label_x > between.number_x, "{between:?}");
        assert_eq!(
            between.aria,
            "wire 2 from check_room to put_turn, its way out yes"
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

    /// A declaration's pieces for the board's tests: `decoders` with their
    /// adapters.
    fn declared(decoders: &[(&str, Option<&str>)]) -> Declared {
        Declared {
            decoders: decoders
                .iter()
                .map(|(d, a)| ((*d).to_owned(), a.map(str::to_owned)))
                .collect(),
            adapters: decoders
                .iter()
                .filter_map(|(_, a)| a.map(str::to_owned))
                .collect(),
        }
    }

    /// The board for `cards` under a declaration's pieces.
    fn under<'a>(
        cards: &[Sketched<'a>],
        places: &[(&str, i32, i32)],
        moved: &[(&str, i32, i32)],
        declared: &Declared,
    ) -> Board {
        let platform = Platform {
            fixtures: moved,
            keeps: "every kind",
            declared: Some(declared),
        };
        lay_out_with(
            &[],
            cards,
            places,
            &platform,
            Made::Unsaved,
            "a model",
            None,
            "/p",
        )
    }

    /// **The board stands for the harness** (the operator's walk 3 of
    /// 2026-12-08; Spec 6.3): the fixed pieces are the gate, the SPU, the
    /// tee and state, and nothing else; a card's end draws a leg where the
    /// board bears it, the gate's facing side, the decoder's port or state
    /// (for `state`, `tee` or `trace`), and an end naming the harness, or a
    /// dashed port, draws no leg and is said in words. State always offers
    /// its end (CodeRabbit on #384).
    ///
    /// Perturbations: anchor `state` nowhere, and the card ending at state
    /// draws no legs; anchor `harness` at the SPU's side, and the card naming the harness
    /// draws its legs.
    #[test]
    fn the_board_stands_for_the_harness() {
        let cards = [
            drawn("call_model", "gate", "decoder"),
            drawn("keep_note", "gate", "state"),
            drawn("old_card", "gate", "trace"),
            drawn("ask_harness", "gate", "harness"),
            drawn("check_style", "gate", "ste100"),
        ];
        let words = ["gate", "spu", "tee", "state"];
        let board = under(&cards, &[], &[], &declared(&[("m.gguf", None)]));
        for w in words {
            assert!(board.fixture_centre(w).is_some(), "{w} is a fixed piece");
        }
        for w in [
            "harness",
            "residency",
            "decoder",
            "classify",
            "ste100",
            "adapter",
        ] {
            assert_eq!(board.fixture_centre(w), None, "{w} is no fixed piece");
        }
        let by = |b: &Board, name: &str| b.objects.iter().find(|o| o.name == name).unwrap().clone();
        let decoder = &board.spu.ports[0].knob;
        let call = by(&board, "call_model");
        assert!(call.spans);
        assert_eq!(
            first_point(&call.leg_in).0,
            board.gate.at.x + board.gate.at.w
        );
        assert!(
            on_edge(last_point(&call.leg_out), decoder),
            "{}",
            call.leg_out
        );
        for name in ["keep_note", "old_card"] {
            let o = by(&board, name);
            assert!(o.spans, "{name}");
            assert!(
                on_edge(last_point(&o.leg_out), &board.state.at),
                "{name}: {}",
                o.leg_out
            );
        }
        for name in ["ask_harness", "check_style"] {
            let o = by(&board, name);
            assert!(
                !o.spans && o.leg_in.is_empty() && o.leg_out.is_empty(),
                "{name}"
            );
            assert!(
                o.ends.contains("gate to"),
                "{name}: said in words: {}",
                o.ends
            );
        }
    }

    /// **The fixed pieces are drawn from the declaration** (Spec 6.3): its
    /// decoders and their adapters read from the document saved under the
    /// agent's name, a declared classifier drawing no port, and the store
    /// changing nothing the board draws (WeaverAgent retired the engine
    /// `none` on the operator's ruling of 2026-12-02; CodeRabbit on #384);
    /// with no declaration read, the decoder the record names.
    ///
    /// Perturbation: read every model as a decoder, and the classifier
    /// takes a decoder's port.
    #[test]
    fn the_fixed_pieces_are_drawn_from_the_declaration() {
        let body = |store: &str| {
            serde_json::json!({
                "name": "sample",
                "boxes": [{
                    "models": [
                        {"function": "decoder", "artifact": "dec.gguf", "format": "gguf",
                         "adapter": {
                            "artifact": "style.gguf",
                            "sha256": "0123456789abcdef".repeat(4),
                            "base_blake3": "f".repeat(64),
                            "scale": 0.5,
                         }},
                        {"function": "classifier", "artifact": "cls.gguf", "format": "gguf"},
                    ],
                    "gpu": {"card": "card-0"},
                }],
                "sampler": {
                    "temperature": 0.7,
                    "top_k": 40,
                    "top_p": 0.95,
                    "seed": 1,
                    "repetition_penalty": 1.1,
                    "repetition_window": 64,
                    "max_tokens_per_turn": 512,
                    "context_capacity": 4096,
                },
                "store": store,
                "gate": {"tools": []},
                "prompt": null,
                "turn_context": "continuous",
                "residual_readout_election": false,
                "surprisal_election": false,
            })
        };
        let read = |store: &str| -> Option<Declared> {
            let saved = crate::store::declarations::Saved {
                declaration_id: 1,
                de: "de-0000000000000001".to_owned(),
                name: "sample".to_owned(),
                body: body(store),
                corpus_commit: String::new(),
                parent: None,
                root: "de-0000000000000001".to_owned(),
                root_id: 1,
                version: 1,
                saved_at: chrono::Utc::now(),
                what_moved: Vec::new(),
                the_one_thing: None,
                author: None,
                head: true,
            };
            Declared::of(&Ok(Some(saved)))
        };
        let Some(d) = read("sqlite") else {
            panic!("the sample declaration reads");
        };
        assert_eq!(
            d.decoders,
            vec![("dec.gguf".to_owned(), Some("style.gguf".to_owned()))]
        );
        assert_eq!(d.adapters, vec!["style.gguf".to_owned()]);
        assert_eq!(
            read("none").expect("reads"),
            d,
            "the store draws nothing apart"
        );
        assert_eq!(Declared::of(&Ok(None)), None);
        let reported = lay_out(&[], &[], &[], Made::Unsaved, "rec.gguf", None, "/p");
        assert_eq!(reported.spu.ports[0].words, "decoder: rec.gguf");
    }

    /// **The SPU's ports are drawn as WeaverAgent's contracts allow** (Spec
    /// 6.3's table): a solid port for each declared decoder, named by its
    /// artifact with the load's adapter named on it, the one a `decoder`
    /// end meets; a dashed port, "not callable yet", for each declared
    /// adapter and for STE100, each taking no end; the ports in that order
    /// inside the SPU's box, the box growing with them, each port's words
    /// held inside it, cut with the whole in its title; **each port's
    /// connector round on the SPU's left side** at its row's height (the
    /// operator's walk of 2026-12-08), where the call's leg ends.
    ///
    /// Perturbations: draw STE100's port solid, and it fails; give each
    /// adapter a solid port, and it fails; stand the connector on the row
    /// inside the SPU, and the call ends off the SPU's edge.
    #[test]
    fn the_spus_ports_are_drawn_as_the_contracts_allow() {
        let long = format!("{}.gguf", "l".repeat(80));
        let d = declared(&[("dec.gguf", Some("style.gguf")), (&long, None)]);
        let board = under(&[drawn("call_model", "gate", "decoder")], &[], &[], &d);
        let ports = &board.spu.ports;
        let said: Vec<(&str, bool)> = ports.iter().map(|p| (p.part, p.dashed)).collect();
        assert_eq!(
            said,
            [
                ("decoder", false),
                ("decoder", false),
                ("adapter", true),
                ("ste100", true)
            ]
        );
        assert_eq!(ports[0].words, "decoder: dec.gguf, with style.gguf");
        assert_eq!(
            ports[2].words,
            format!("adapter style.gguf: {NOT_CALLABLE_YET}")
        );
        assert_eq!(ports[3].words, format!("STE100: {NOT_CALLABLE_YET}"));
        assert!(ports[1].words.ends_with(CUT), "{}", ports[1].words);
        assert_eq!(
            ports[1].whole.as_deref(),
            Some(&format!("decoder: {long}")[..])
        );
        let spu = &board.spu.at;
        assert_eq!(spu.h, spu_h(4));
        for p in ports {
            assert!(
                p.at.x >= spu.x
                    && p.at.x + p.at.w <= spu.x + spu.w
                    && p.at.y >= spu.y
                    && p.at.y + p.at.h <= spu.y + spu.h,
                "{} inside the SPU",
                p.part
            );
            let words = words_box(p.words_x, p.words_y, &p.words, "start");
            assert!(
                words.x + words.w <= p.at.x + p.at.w,
                "{}: {words:?}",
                p.words
            );
            assert_eq!(
                (p.knob.mid_x(), p.knob.mid_y(), p.knob.w),
                (spu.x, p.at.mid_y(), 2 * KNOB_R),
                "{}'s connector on the SPU's edge",
                p.part
            );
            assert!(
                words.x > p.knob.x + p.knob.w,
                "{} words clear of it",
                p.part
            );
        }
        assert!(
            last_point(&board.objects[0].leg_out).0 <= spu.x,
            "the call ends at the SPU's edge"
        );
        let call = &board.objects[0];
        assert!(
            on_edge(last_point(&call.leg_out), &ports[0].knob),
            "{}",
            call.leg_out
        );
        let bare = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let said: Vec<(&str, bool)> = bare.spu.ports.iter().map(|p| (p.part, p.dashed)).collect();
        assert_eq!(said, [("decoder", false), ("ste100", true)]);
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

    /// **A head saved as text draws the fixed pieces and its line**, and
    /// no object, whatever objects the agent has; **an empty board draws
    /// the fixed pieces and nothing else** (the operator's ruling of
    /// 2026-12-08), saying how to build the first loop in the loop's room.
    ///
    /// Perturbation: draw a text head's objects, and it fails.
    #[test]
    fn a_text_head_draws_its_line() {
        let objects = [placed("ob-0000000000000001", "seat", "decoder", true)];
        let board = lay_out(&objects, &[], &[], Made::Text, "a model", None, "/p");
        assert!(board.objects.is_empty());
        assert_eq!(
            board.words.iter().map(|w| w.text).collect::<Vec<_>>(),
            SAVED_AS_TEXT
        );
        assert!(!board.spu.ports.is_empty());
        let none = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        assert_eq!(
            none.words.iter().map(|w| w.text).collect::<Vec<_>>(),
            NONE_SAVED
        );
        assert!(none.objects.is_empty() && none.wires.is_empty() && none.lane.is_none());
    }

    /// **The first loop's words stand whole after a piece is moved**
    /// (CodeRabbit on #384): with the tee moved to x 100, the loop's room
    /// is too narrow for them, so they start at the gate's side, and the
    /// board's least x holds their start, as their end is held by its
    /// width.
    ///
    /// Perturbation: centre them in the room whatever its width, and they
    /// reach left of the gate. (Their start standing right of the gate, the
    /// gate's box already holds it; leaving their start out of the least x
    /// was measured on 2026-12-08 to fail nothing, and the term is kept so
    /// the words never rest on the gate for their bound.)
    #[test]
    fn the_first_loops_words_stand_whole_after_a_move() {
        let moved = [("tee", 100, 600)];
        let board = under(&[], &[], &moved, &declared(&[("m.gguf", None)]));
        let w = &board.words[0];
        assert_eq!(w.text, NONE_SAVED[0]);
        let start = w.x - width_of(w.text) / 2;
        let gate_side = board.gate.at.x + board.gate.at.w;
        assert!(
            start >= gate_side,
            "{start} against the gate's side {gate_side}"
        );
        assert!(board.min_x <= start, "{} against {start}", board.min_x);
        assert!(board.width >= w.x + width_of(w.text) / 2);
        let unmoved = under(&[], &[], &[], &declared(&[("m.gguf", None)]));
        assert_eq!(
            unmoved.words[0].x,
            unmoved.room.x + unmoved.room.w / 2,
            "a room that holds them centres them"
        );
    }

    /// A drawn card of the child 8 tests: from `from` to `to`.
    fn drawn<'a>(name: &'a str, from: &'a str, to: &'a str) -> Sketched<'a> {
        Sketched {
            sketch_id: name,
            name,
            symbol: Symbol::Process,
            from,
            to,
            no_asks: false,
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

    /// **A fixed piece's stored place moves it, and the lines to it
    /// follow** (child 8 of the board as the agent's business process; the
    /// board as the harness): the SPU, the tee and state each stand centred
    /// at a stored place, the SPU's ports with it; a placed step's leg to
    /// the decoder meets the moved port and its leg to state the moved
    /// state; a piece with no stored place stays at its fixed place; and a
    /// place stored before this act for `harness` or `classify` is not
    /// read.
    ///
    /// Perturbation: ignore a fixed piece's stored place, and the SPU
    /// stands at its fixed place.
    #[test]
    fn a_fixtures_stored_place_moves_it_and_its_lines_follow() {
        let fixed = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let cards = [
            drawn("put_turn", "gate", "decoder"),
            drawn("keep_note", "gate", "state"),
        ];
        let places = [("put_turn", 300, 600), ("keep_note", 300, 760)];
        let moved = [
            ("harness", 1400, 300),
            ("spu", 2000, 200),
            ("tee", 1700, 700),
            ("state", 1900, 900),
            ("classify", 2600, 140),
        ];
        let board = under(&cards, &places, &moved, &declared(&[("m.gguf", None)]));
        let spu = &board.spu.at;
        assert_eq!((spu.mid_x(), spu.mid_y()), (2000, 200));
        assert_eq!((board.tee.at.mid_x(), board.tee.at.mid_y()), (1700, 700));
        assert_eq!(
            (board.state.at.mid_x(), board.state.at.mid_y()),
            (1900, 900)
        );
        assert_eq!(
            (board.gate.at.x, board.gate.at.y, board.gate.at.w),
            (fixed.gate.at.x, fixed.gate.at.y, fixed.gate.at.w),
            "the gate was not moved"
        );
        for p in &board.spu.ports {
            assert_eq!(p.at.x, spu.x + 12, "{} moves with the SPU", p.part);
            assert!(p.at.y >= spu.y && p.at.y + p.at.h <= spu.y + spu.h);
        }
        let by = |name: &str| board.objects.iter().find(|o| o.name == name).unwrap();
        let call = by("put_turn");
        assert!(
            on_edge(last_point(&call.leg_out), &board.spu.ports[0].knob),
            "{}",
            call.leg_out
        );
        let keep = by("keep_note");
        assert!(
            on_edge(last_point(&keep.leg_out), &board.state.at),
            "{}",
            keep.leg_out
        );
        for r in [spu, &board.tee.at, &board.state.at] {
            assert!(
                r.x + r.w <= board.width && r.y + r.h <= board.height,
                "{r:?}"
            );
        }
        // **Harness and classify places are not read**: the board draws
        // nothing at them, and the drawing is the one their absence gives.
        let without = under(
            &cards,
            &places,
            &moved[1..4],
            &declared(&[("m.gguf", None)]),
        );
        assert_eq!(board, without);
    }

    /// **The tee is a fixed piece with no port for steps** (the operator's
    /// walk 3 of 2026-12-08, "the tee is just another component EXCEPT it
    /// only connects to State"): it stands left of state and joins it by
    /// no line the board draws; a card's `tee` end is drawn to state, the
    /// tee taking no step's end; what it keeps is carried in words for the
    /// tee's one wire to state, which only an operator draws.
    ///
    /// Perturbation: anchor a `tee` end at the tee's box, and the card's
    /// leg ends there.
    #[test]
    fn the_tee_is_a_fixed_piece_with_no_port_for_steps() {
        let cards = [drawn("keep_note", "gate", "tee")];
        let board = lay_out(&[], &cards, &[], Made::Unsaved, "a model", None, "/p");
        let (t, st) = (&board.tee.at, &board.state.at);
        assert!(t.x + t.w < st.x, "{t:?} left of {st:?}");
        let o = &board.objects[0];
        assert!(o.spans);
        assert!(on_edge(last_point(&o.leg_out), st), "{}", o.leg_out);
        assert!(!on_edge(last_point(&o.leg_out), t), "{}", o.leg_out);
        assert_eq!(
            board.tee_keeps,
            format!("keeps: {}", crate::surfaces::loop_parts::TEE_RULED_DEFAULT)
        );
    }

    /// **The loop has room right of the gate** (the Planner's headless
    /// drive of 2026-12-08: a step dropped at x 437 stood against the
    /// harness; Spec 6.3): by default placement the SPU, the tee and state
    /// stand at least [`LINE_LEAST`], 800 units, right of the gate's right
    /// side; a step dropped where the Planner dropped, at 437,280 and
    /// 437,495, stands clear of every piece and its words by a step's half
    /// width, and inside the loop's room.
    ///
    /// Perturbation: shrink the least line back to 560, and the room is
    /// short.
    #[test]
    fn the_loop_has_room_right_of_the_gate() {
        let board = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let gate_right = board.gate.at.x + board.gate.at.w;
        for (what, r) in [
            ("the SPU", &board.spu.at),
            ("the tee", &board.tee.at),
            ("state", &board.state.at),
        ] {
            assert!(r.x - gate_right >= 800, "{what} at {}", r.x - gate_right);
        }
        assert_eq!(board.spu.at.x - gate_right, LINE_LEAST);
        for y in [280, 495] {
            let cards = [drawn("check_room", "", "")];
            let places = [("check_room", 437, y)];
            let board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
            let o = &board.objects[0];
            let mut own = vec![Rect {
                x: o.cx - board.half_w,
                y: o.cy - 14,
                w: 2 * board.half_w,
                h: 28,
            }];
            own.push(words_box(o.ends_x, o.ends_y, &o.ends, "middle"));
            own.push(words_box(o.hash_x, o.hash_y, &o.hash, "middle"));
            let pieces = [&board.spu.at, &board.tee.at, &board.state.at];
            for r in &own {
                for p in pieces {
                    assert!(
                        r.x + r.w + board.half_w <= p.x,
                        "at 437,{y}: {r:?} against {p:?}"
                    );
                }
                assert!(r.x >= gate_right, "at 437,{y}: {r:?} past the gate");
                let room = &board.room;
                assert!(
                    r.x >= room.x
                        && r.x + r.w <= room.x + room.w
                        && r.y >= room.y
                        && r.y + r.h <= room.y + room.h,
                    "at 437,{y}: {r:?} outside the room {room:?}"
                );
            }
        }
    }

    /// **The loop's room holds a placed object's words above it**
    /// (CodeRabbit's second pass on #370): a coded object placed high, at
    /// y 70 just left of the SPU, has its hash and state set above its
    /// symbol, the SPU standing under it, and the room and the drawing
    /// reach over both.
    ///
    /// Perturbation: leave the words above out of the room's top, and the
    /// state's words stand above the room.
    #[test]
    fn the_room_holds_a_placed_objects_words_above_it() {
        let objects = [step("put_turn", Symbol::Process, Against::Coded)];
        let bare = lay_out(&objects, &[], &[], Made::Unsaved, "a model", None, "/p");
        let places = [("put_turn", bare.spu.at.x - 20, 70)];
        let board = lay_out(&objects, &[], &places, Made::Unsaved, "a model", None, "/p");
        let o = &board.objects[0];
        let f = &board.room;
        assert!(o.cx < f.x + f.w, "placed in the room");
        for (x, y, words) in [
            (o.hash_x, o.hash_y, o.hash.as_str()),
            (o.state_x, o.state_y, o.state),
        ] {
            let r = words_box(x, y, words, "middle");
            assert!(r.y + r.h < o.cy - 14, "{words:?} above, the SPU under it");
            assert!(r.y >= f.y, "{words:?} at {r:?} above the room {f:?}");
            assert!(r.y >= board.min_y, "{words:?} inside the drawing");
        }
    }

    /// **An unplaced row's legs meet the sides facing it** (CodeRabbit on
    /// #370; the board as the harness): by default the gate's right and the
    /// decoder's port's left; with the SPU moved to x 300, left of the row,
    /// its leg meets the port's right side and never crosses it.
    ///
    /// Perturbation: take the port's left side always, and the moved leg
    /// ends there.
    #[test]
    fn a_rows_legs_meet_the_facing_sides() {
        let cards = [drawn("put_turn", "gate", "decoder")];
        let fixed = lay_out(&[], &cards, &[], Made::Unsaved, "a model", None, "/p");
        let o = &fixed.objects[0];
        assert_eq!(first_point(&o.leg_in).0, fixed.gate.at.x + fixed.gate.at.w);
        assert_eq!(last_point(&o.leg_out).0, fixed.spu.ports[0].knob.x);
        let moved = [("spu", 300, 300)];
        let board = under(&cards, &[], &moved, &declared(&[("m.gguf", None)]));
        let o = &board.objects[0];
        let port = &board.spu.ports[0].knob;
        assert!(o.cx > port.mid_x(), "the row stands right of the moved SPU");
        assert_eq!(last_point(&o.leg_out).0, port.x + port.w, "{}", o.leg_out);
    }

    /// **A wire meets the fixed piece its end names, on the side facing
    /// the other end** (Spec 6.3, the board as the harness, child 3): a
    /// call ends on the decoder's port, a write on state, a read leaves
    /// state, the tee's wire runs from the tee to state saying what it
    /// keeps, turn in leaves the gate; a wire whose end no row bears is not
    /// drawn; each wire's number stands at its start, named in its words.
    ///
    /// Perturbation: anchor the decoder's end on the SPU's box, and the
    /// call ends off the port.
    #[test]
    fn a_wire_meets_the_fixed_piece_its_end_names() {
        let cards = [drawn("check_room", "", "")];
        let places = [("check_room", 600, 300)];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let wire = |number, from, to| WireEnds {
            number,
            from,
            to,
            label: None,
            href: None,
            selected: false,
        };
        draw_wires(
            &mut board,
            &[
                wire(1, "turn-in", "check_room"),
                wire(2, "check_room", "spu.decoder"),
                wire(3, "check_room", "state"),
                wire(4, "state", "check_room"),
                wire(5, "tee", "state"),
                wire(6, "check_room", "gone_step"),
            ],
        );
        assert_eq!(board.wires.len(), 5, "the wire to no row is not drawn");
        let port = board
            .spu
            .ports
            .iter()
            .find(|p| p.part == "decoder" && !p.dashed)
            .unwrap()
            .knob
            .clone();
        let call = &board.wires[1];
        assert!(
            on_edge(last_point(&call.d), &port),
            "{} on {port:?}",
            call.d
        );
        assert!(!on_edge(last_point(&call.d), &board.spu.at), "{}", call.d);
        let st = board.state.at.clone();
        assert!(
            on_edge(last_point(&board.wires[2].d), &st),
            "{}",
            board.wires[2].d
        );
        assert!(
            on_edge(first_point(&board.wires[3].d), &st),
            "{}",
            board.wires[3].d
        );
        let tee = &board.wires[4];
        assert!(on_edge(first_point(&tee.d), &board.tee.at), "{}", tee.d);
        assert!(on_edge(last_point(&tee.d), &st), "{}", tee.d);
        assert_eq!(tee.keeps, board.tee_keeps);
        assert!(board.wires[2].keeps.is_empty());
        assert_eq!(
            first_point(&board.wires[0].d).0,
            board.gate.at.x + board.gate.at.w
        );
        assert_eq!(call.number, Some(2));
        assert_eq!(call.aria, "wire 2 from check_room to the decoder");
        assert!(
            tee.aria
                .starts_with("wire 5 from the tee to state, what the tee keeps: ")
        );
    }

    /// **Two wires leaving one start the same way say their numbers and
    /// labels apart** (CodeRabbit on #384): a decision and two steps under
    /// it on one line, its two ways out `yes` and `off`, draw the second
    /// wire's number and label a line under the first's, while a wire
    /// whose words meet no other's keeps its place at its start.
    ///
    /// Perturbation: take no span as taken, and both numbers stand at one
    /// place.
    #[test]
    fn wires_sharing_a_start_say_their_words_apart() {
        let cards = [
            drawn("choose", "", ""),
            drawn("first_way", "", ""),
            drawn("second_way", "", ""),
        ];
        let places = [
            ("choose", 400, 200),
            ("first_way", 400, 500),
            ("second_way", 400, 800),
        ];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let ends = |number, to, label| WireEnds {
            number,
            from: "choose",
            to,
            label: Some(label),
            href: None,
            selected: false,
        };
        draw_wires(
            &mut board,
            &[ends(1, "first_way", "yes"), ends(2, "second_way", "off")],
        );
        let (one, two) = (&board.wires[0], &board.wires[1]);
        assert_eq!(first_point(&one.d), first_point(&two.d), "one start");
        assert_eq!(one.number_x, two.number_x, "one way");
        assert!(
            (one.number_y - two.number_y).abs() >= WIRE_WORDS_LINE,
            "{} against {}",
            one.number_y,
            two.number_y
        );
        assert_eq!(one.label_y, one.number_y);
        assert_eq!(two.label_y, two.number_y);
        let start = first_point(&one.d);
        assert_eq!(
            one.number_y,
            start.1 + NUMBER_ALONG as i32 - 8,
            "the first keeps its place"
        );
    }

    /// **Every wire's words find a free line, however many share a start**
    /// (CodeRabbit on #384): twenty wires from one decision to one step
    /// each stand their number a line apart from every other's, and the
    /// board's foot holds the lowest.
    ///
    /// Perturbations: stop the search after eight lines, and the tenth
    /// stands on the ninth's; hold the words' width alone, and the lowest
    /// number is under the foot.
    #[test]
    fn every_wires_words_find_a_free_line() {
        let cards = [drawn("choose", "", ""), drawn("other_way", "", "")];
        let places = [("choose", 400, 900), ("other_way", 400, 1000)];
        let mut board = lay_out(&[], &cards, &places, Made::Unsaved, "a model", None, "/p");
        let ends: Vec<WireEnds<'_>> = (1..=20)
            .map(|number| WireEnds {
                number,
                from: "choose",
                to: "other_way",
                label: Some("yes"),
                href: None,
                selected: false,
            })
            .collect();
        draw_wires(&mut board, &ends);
        let mut ys: Vec<i32> = board.wires.iter().map(|w| w.number_y).collect();
        ys.sort_unstable();
        assert_eq!(ys.len(), 20);
        for pair in ys.windows(2) {
            assert!(pair[1] - pair[0] >= WIRE_WORDS_LINE, "{ys:?}");
        }
        let lowest = *ys.last().unwrap();
        assert!(
            board.height >= lowest + 24,
            "{} against {lowest}",
            board.height
        );
    }

    /// **The SPU's connectors count in the board's bounds** (CodeRabbit on
    /// #384): the SPU moved to the board's left edge leaves each port's
    /// round connector centred on its left side, reaching past it, and the
    /// board's least x holds each connector whole with the margin.
    ///
    /// Perturbation: leave the connectors out of the fixed pieces' boxes,
    /// and the least x stops at the SPU's side, cutting them.
    #[test]
    fn the_spus_connectors_count_in_the_bounds() {
        let decl = declared(&[("m.gguf", None)]);
        let w = under(&[], &[], &[], &decl).spu.at.w;
        let moved = [("spu", w / 2, 300)];
        let board = under(&[], &[], &moved, &decl);
        assert!(board.spu.at.x <= 0, "{:?}", board.spu.at);
        assert!(!board.spu.ports.is_empty());
        for port in &board.spu.ports {
            assert_eq!(port.knob.x + KNOB_R, board.spu.at.x, "centred on the side");
            assert!(
                board.min_x <= port.knob.x - 24,
                "{} against {:?}",
                board.min_x,
                port.knob
            );
        }
    }

    /// **A wire's words are held whole on the left as on the right**
    /// (CodeRabbit on #370 and #384): with the tee and state moved to the
    /// board's left edge, the tee's wire's words, centred between them,
    /// reach left of every piece the board drew before its wires, and the
    /// board's least x widens past their start.
    ///
    /// Perturbation: widen the right edge alone, and the words' start is
    /// cut.
    #[test]
    fn a_wires_words_are_held_on_the_left() {
        let moved = [("tee", 0, 400), ("state", 0, 700)];
        let mut board = under(&[], &[], &moved, &declared(&[("m.gguf", None)]));
        board.tee_keeps = format!("keeps: {}", "every kind and every key of each".repeat(2));
        let before = board.min_x;
        draw_wires(
            &mut board,
            &[WireEnds {
                number: 5,
                from: "tee",
                to: "state",
                label: None,
                href: None,
                selected: false,
            }],
        );
        let w = &board.wires[0];
        let start = w.keeps_x - width_of(&w.keeps) / 2;
        assert!(
            start < before,
            "the words reach past the bounds drawn before the wires: {start} against {before}"
        );
        assert!(board.min_x <= start, "{} against {start}", board.min_x);
    }

    /// **A kept proposal's wire from its step `state` is drawn from that
    /// step** (CodeRabbit on #384, round 4): a proposal kept before the
    /// fixed pieces' words were refused names its own step `state`, and its
    /// wire from it starts at that step's centre, never at fixed state.
    ///
    /// Perturbation: look a proposed wire's end up among the fixed pieces
    /// first, as before, and the wire starts at state's box.
    #[test]
    fn a_kept_proposals_wire_from_its_step_state_is_drawn_from_the_step() {
        use crate::store::loop_proposal::{Proposed, ProposedStep, ProposedWire, Standing};
        let mut board = lay_out(&[], &[], &[], Made::Unsaved, "a model", None, "/p");
        let step = |name: &str, y: i32| ProposedStep {
            name: name.to_owned(),
            symbol: "process".to_owned(),
            x: Some(300),
            y: Some(y),
        };
        let standing = Standing {
            proposal_id: format!("pd-{}", "0".repeat(16)),
            turn: 1,
            proposed: Proposed {
                steps: vec![step("state", 120), step("welcome", 300)],
                wires: vec![ProposedWire {
                    from: "state".to_owned(),
                    to: "welcome".to_owned(),
                    label: None,
                }],
            },
            accepted_steps: Vec::new(),
            accepted_wires: Vec::new(),
            said: None,
        };
        draw_proposal(&mut board, &standing);
        let layer = board.proposal.as_ref().expect("the proposal is drawn");
        assert_eq!(layer.wires.len(), 1);
        assert_eq!(layer.wires[0].d, "M300 120 L300 300");
    }

    /// **A card's end at the gate by either word** (CodeRabbit on #384,
    /// round 4): an object saved from its wires writes `turn-in` and
    /// `turn-ends`, and where no wire names its step, its card's lines are
    /// drawn from and to the gate as an older card's `gate` is.
    ///
    /// Perturbation: take `gate` alone at the gate, as before, and the card
    /// from `turn-in` to `turn-ends` draws no line.
    #[test]
    fn a_cards_end_at_the_gate_is_drawn_by_either_word() {
        let wired = Sketched {
            sketch_id: "dr-1",
            name: "put_turn",
            symbol: Symbol::Process,
            from: "turn-in",
            to: "turn-ends",
            no_asks: false,
        };
        let older = Sketched {
            sketch_id: "dr-2",
            name: "keep_note",
            from: "gate",
            to: "gate",
            ..wired
        };
        let board = lay_out(
            &[],
            &[wired, older],
            &[],
            Made::Unsaved,
            "a model",
            None,
            "/p",
        );
        for name in ["put_turn", "keep_note"] {
            let o = board.objects.iter().find(|o| o.name == name).unwrap();
            assert!(
                !o.leg_in.is_empty() && !o.leg_out.is_empty(),
                "{name}: {} {}",
                o.leg_in,
                o.leg_out
            );
        }
    }
}
