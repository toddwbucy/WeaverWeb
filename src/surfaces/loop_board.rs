//! conforms: web-the-board-draws-the-heads-assembly-in-calling-order
//! conforms: web-an-untested-object-is-drawn-untested
//! conforms: web-a-text-head-draws-the-frame-and-its-line
//!
//! **The board, laid out by the server** (Spec 6.3, act J2): the loop as
//! a frame, the gate a staged part across its left edge, the decoder and
//! state inside, the trace along its foot, the harness's own work as thin
//! lines, and the objects of the assembly that made the saved head, one row
//! each in calling order, then the drawn cards that have no code yet (act
//! J3, child 1), one row each by name, dashed. The layout is fixed and
//! computed here from the objects alone, so the same objects give the same drawing; stored
//! positions are act J3's. Nothing here is markup: the board is numbers and
//! words, which the page's template draws in the Board's vocabulary
//! (`docs/design/system/components/Board`) and escapes as it draws them.

use crate::store::loop_object::Symbol;

/// One object's row: the space for its line, its words above and under it.
pub const ROW: i32 = 88;
/// The gate's width: a staged part across the frame's left edge.
const GATE_W: i32 = 120;
/// The decoder's least width, and its most: between them it widens to
/// hold the name under it whole (the Planner's render of 2026-12-03, where
/// a model's file name ran past both edges of the box).
const PART_W: i32 = 160;
const PART_MOST: i32 = 400;
/// What a part's box keeps beside its name on each side: the side bar's
/// 10 and a margin inside it.
const PART_INSET: i32 = 16;
/// What a name cut to its box ends with.
const CUT: &str = "...";
/// The narrowest line between the gate and the decoder, so a board's line
/// of words fits where it has no object.
const LINE_LEAST: i32 = 400;
/// The widest an end's words widen the line.
const LINE_MOST: i32 = 1200;
/// Each leg's least length either side of the symbol.
const LEG: i32 = 80;
/// The width one character of the `id` type takes, near enough to lay out
/// by: 11.7px of a monospace face.
const CHAR_W: f64 = 7.1;
/// The frame's top, and the top of the first row's band.
const FRAME_TOP: i32 = 24;
const ROWS_TOP: i32 = 72;

/// **What made the saved head**, which says what the board draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// An assembly made it: its objects are drawn.
    Assembled,
    /// It was saved as text: the frame, the staged parts and one line.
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
}

/// **A drawn card as the board takes it**: its `dr-` identity, its name,
/// its symbol and its ends, with no Python, test or hash yet.
#[derive(Debug, Clone)]
pub struct Sketched<'a> {
    pub sketch_id: &'a str,
    pub name: &'a str,
    pub symbol: Symbol,
    pub from: &'a str,
    pub to: &'a str,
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

/// **A staged part**: a box with a bar inside each side, its name and a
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
    pub body: String,
    pub rim: String,
    pub cx: i32,
    pub label_y: i32,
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
    pub ends_y: i32,
    pub hash: String,
    pub hash_y: i32,
    pub untested: bool,
    pub untested_y: i32,
    /// **A drawn card with no code yet**: its symbol and legs dashed, and
    /// [`NO_CODE_YET`] in its hash's place.
    pub sketch: bool,
}

/// **The board laid out**: the drawing's size, the frame, the parts, the
/// harness's lines, the trace, and the objects or the line in their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub width: i32,
    pub height: i32,
    pub frame: Rect,
    pub frame_label_x: i32,
    pub frame_label_y: i32,
    pub gate: Part,
    pub decoder: Part,
    pub state: Cylinder,
    pub prompt: Line,
    pub teed: Line,
    pub trace: Line,
    pub objects: Vec<Drawn>,
    pub words: Vec<Words>,
}

/// What the board says where the head was saved as text.
pub const SAVED_AS_TEXT: [&str; 2] = [
    "The loop was saved as text.",
    "Its objects appear once it is assembled.",
];
/// What it says where no loop is saved.
pub const NONE_SAVED: [&str; 2] = [
    "No loop is saved for this agent.",
    "Its objects appear once a loop is assembled.",
];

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

/// The words above an object's line: its place in the calling order and
/// its ends.
fn ends_said(n: usize, from: &str, to: &str) -> String {
    format!("{n}. {from} to {to}")
}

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
}

/// **The board for these objects**, in calling order, then these drawn
/// cards. `decoder` is the line under the decoder's name; `selected` the
/// `ob-` or `dr-` identity of the selected object or card, if any; `page`
/// the page's own address, each one's link that address with it named. The
/// drawn cards take the rows after the objects, or after the board's words
/// where no assembly made the head. `places` are the stored places, each a
/// name and its symbol's centre (act J3, child 2): a placed row is drawn
/// there, with a line from each end it declares that the board draws, a
/// staged part, the trace or another row, to its symbol and on.
pub fn lay_out(
    objects: &[Placed<'_>],
    sketches: &[Sketched<'_>],
    places: &[(&str, i32, i32)],
    made: Made,
    decoder: &str,
    selected: Option<&str>,
    page: &str,
) -> Board {
    // **Every row, in its order**: the assembly's objects in calling order,
    // numbered; then the objects it does not name, unnumbered (act J3,
    // child 3); then the drawn cards; the first row after the words' row
    // where no assembly made the head, which draws no assembled object.
    let drawn: Vec<&Placed<'_>> = objects
        .iter()
        .filter(|o| !o.assembled || made == Made::Assembled)
        .collect();
    let first = usize::from(made != Made::Assembled);
    let first_sketch = first + drawn.len();
    let mut rows_of: Vec<Row<'_>> = drawn
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let number = o.assembled.then_some(i + 1);
            Row {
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
                at: first + i,
            }
        })
        .collect();
    rows_of.extend(sketches.iter().enumerate().map(|(j, k)| Row {
        id: k.sketch_id,
        name: k.name,
        symbol: k.symbol,
        from: k.from,
        to: k.to,
        ends: format!("{} to {}", k.from, k.to),
        number: None,
        sha256: None,
        passed: false,
        at: first_sketch + j,
    }));
    let symbol_w = rows_of
        .iter()
        .map(|o| width_of(o.name) + 24)
        .max()
        .unwrap_or(0)
        .max(72);
    let ends_w = rows_of
        .iter()
        .map(|o| width_of(&o.ends) + 16)
        .max()
        .unwrap_or(0)
        .min(LINE_MOST);
    let line_w = (symbol_w + 2 * LEG).max(ends_w).max(LINE_LEAST);
    let x0 = GATE_W;
    let x1 = x0 + line_w;
    let rows = rows_of.last().map(|r| r.at + 1).unwrap_or(0).max(1) as i32;
    let rows_h = rows * ROW;
    let parts_y = ROWS_TOP + 8;
    let parts_h = rows_h - 16;
    let frame_x = GATE_W / 2;
    let (decoder_w, decoder_sub, decoder_whole) = fitted(decoder);
    let frame_right = x1 + decoder_w + 40;
    let part = |x: i32, w: i32, name: &'static str, sub: String, whole: Option<String>| Part {
        at: Rect {
            x,
            y: parts_y,
            w,
            h: parts_h,
        },
        bar_left: x + 10,
        bar_right: x + w - 10,
        cx: x + w / 2,
        label_y: parts_y + parts_h / 2 - 4,
        sub_y: parts_y + parts_h / 2 + 14,
        name,
        sub,
        whole,
    };
    let gate = part(0, GATE_W, "gate", "the door".to_owned(), None);
    let decoder = part(x1, decoder_w, "decoder", decoder_sub, decoder_whole);
    let cx = decoder.cx;
    let parts_bottom = parts_y + parts_h;
    let state_top = ROWS_TOP + rows_h + 40;
    let state_bottom = state_top + 56;
    let state = Cylinder {
        body: format!(
            "M{} {state_top} v44 a50 12 0 0 0 100 0 v-44 a50 12 0 0 0 -100 0 z",
            cx - 50
        ),
        rim: format!("M{} {state_top} a50 12 0 0 0 100 0", cx - 50),
        cx,
        label_y: state_top + 30,
    };
    let trace_y = state_bottom + 44;
    let prompt = Line {
        d: format!("M{cx} {} V{parts_bottom}", state_top - 12),
        words: "at load: the stored prompt to the front",
        x: cx - 8,
        y: (state_top - 12 + parts_bottom) / 2 + 4,
        anchor: "end",
    };
    let teed = Line {
        d: format!("M{cx} {trace_y} V{state_bottom}"),
        words: "teed in",
        x: cx + 8,
        y: (trace_y + state_bottom) / 2 + 4,
        anchor: "start",
    };
    let trace = Line {
        d: format!("M{} {trace_y} H{}", frame_x + 16, frame_right - 16),
        words: "trace: every event, in order",
        x: frame_x + 16,
        y: trace_y - 8,
        anchor: "start",
    };
    let hw = symbol_w / 2;
    let mid = x0 + line_w / 2;
    // **Each row's centre**: its stored place where it has one (act J3,
    // child 2), else its fixed row's on the line between the parts.
    let centre = |o: &Row<'_>| -> (i32, i32, bool) {
        match places.iter().find(|(name, _, _)| *name == o.name) {
            Some((_, x, y)) => (*x, *y, true),
            None => (mid, ROWS_TOP + o.at as i32 * ROW + ROW / 2, false),
        }
    };
    let parts_mid = parts_y + parts_h / 2;
    // **Where an end meets the board**: a staged part's facing side, the
    // state's rim, the trace under the symbol, or another row's centre; an
    // end the board does not draw has none.
    let anchor = |end: &str, own: &str, at: (i32, i32)| -> Option<(i32, i32)> {
        match end {
            "gate" => Some((x0, parts_mid)),
            "decoder" => Some((x1, parts_mid)),
            "state" => Some((cx, state_top)),
            "trace" => Some((at.0, trace_y)),
            name if name != own => rows_of.iter().find(|r| r.name == name).map(|r| {
                let (x, y, _) = centre(r);
                (x, y)
            }),
            _ => None,
        }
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
            } else {
                let leftward = o.to == "gate";
                let spans = matches!((o.from, o.to), ("gate", "decoder") | ("decoder", "gate"));
                let (start, end) = if leftward { (x1, x0) } else { (x0, x1) };
                let (near, far) = if leftward {
                    (mid + hw, mid - hw)
                } else {
                    (mid - hw, mid + hw)
                };
                (
                    spans,
                    format!("M{start} {y} H{near}"),
                    format!("M{far} {y} H{end}"),
                    if spans {
                        format!("M{start} {y} H{end}")
                    } else {
                        format!("M{} {y} H{}", mid - hw, mid + hw)
                    },
                )
            };
            let points = match o.symbol {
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
            };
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
                    "drawn card {}, {}, from {} to {}, {NO_CODE_YET}",
                    o.name,
                    symbol_said(o.symbol),
                    o.from,
                    o.to
                ),
            };
            if !sketch && !o.passed {
                aria.push_str(", its test not passed");
            }
            if is_selected {
                aria.push_str(", selected");
            }
            Drawn {
                href: format!("{page}?object={}#board", o.id),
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
                ends_y: y - 20,
                hash: match o.sha256 {
                    Some(sha256) => format!("sha256 {}", sha256.get(..12).unwrap_or(sha256)),
                    None => NO_CODE_YET.to_owned(),
                },
                hash_y: y + 28,
                untested: !sketch && !o.passed,
                untested_y: y + 42,
                sketch,
            }
        })
        .collect::<Vec<Drawn>>();
    let said = match made {
        Made::Assembled => None,
        Made::Text => Some(SAVED_AS_TEXT),
        Made::Unsaved => Some(NONE_SAVED),
    };
    let words = said
        .map(|lines| {
            lines
                .iter()
                .enumerate()
                .map(|(i, text)| Words {
                    x: mid,
                    y: ROWS_TOP + ROW / 2 - 6 + i as i32 * 18,
                    text,
                })
                .collect()
        })
        .unwrap_or_default();
    let frame_bottom = trace_y + 24;
    // **The drawing holds every placed row**, its words above and under it.
    let width = objects
        .iter()
        .map(|o| o.cx + hw + 24)
        .fold(frame_right + 24, i32::max);
    let height = objects
        .iter()
        .map(|o| o.untested_y + 24)
        .fold(frame_bottom + 24, i32::max);
    Board {
        width,
        height,
        frame: Rect {
            x: frame_x,
            y: FRAME_TOP,
            w: frame_right - frame_x,
            h: frame_bottom - FRAME_TOP,
        },
        frame_label_x: frame_x + 16,
        frame_label_y: FRAME_TOP + 22,
        gate,
        decoder,
        state,
        prompt,
        teed,
        trace,
        objects,
        words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// **A drawn card takes the row after the objects**, or the row below
    /// the board's words where no assembly made the head, never over them:
    /// dashed, with no code yet in its hash's place, no number, its ends in
    /// words, and its link selecting it by its `dr-` identity.
    ///
    /// Perturbation: start the drawn cards at the first row where nothing
    /// is assembled, and the card is drawn over the board's words.
    #[test]
    fn a_drawn_card_takes_its_row_after_the_objects() {
        let objects = vec![placed("ob-1", "put_turn", "decoder", true)];
        let sketches = vec![Sketched {
            sketch_id: "dr-1",
            name: "check_room",
            symbol: Symbol::Decision,
            from: "gate",
            to: "state",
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
        assert_eq!(drawn.hash, NO_CODE_YET);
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
            let last_words = board.words.last().expect("the board's words").y;
            assert!(
                board.objects[0].ends_y > last_words + 8,
                "{made:?}: the card's words at {} over the board's at {last_words}",
                board.objects[0].ends_y
            );
        }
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
        }
    }

    /// **The decoder's box holds the name under it** (the Planner's render
    /// of 2026-12-03, at 1920 wide: `m-00001-of-00002.gguf` ran past both
    /// edges of the box). The rig's model file, the longest the suite's
    /// fixtures carry and a long shard's name are each drawn whole between
    /// the side bars, the box widening to them and the frame with it; a
    /// name past the box's most is cut to it and drawn whole in its
    /// `title`.
    ///
    /// Perturbation: keep the box at its least width, and the rig's model
    /// file runs past the bars.
    #[test]
    fn the_decoders_box_holds_the_name_under_it() {
        let holds = |board: &Board| {
            let d = &board.decoder;
            let room = d.bar_right - d.bar_left - 2 * (PART_INSET - 10);
            assert!(
                width_of(&d.sub) <= room,
                "{} takes {} of {room}",
                d.sub,
                width_of(&d.sub)
            );
            assert!(
                d.at.x + d.at.w <= board.frame.x + board.frame.w,
                "inside the frame"
            );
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
            assert_eq!(board.decoder.sub, name);
            assert_eq!(board.decoder.whole, None);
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
        assert_eq!(board.decoder.at.w, PART_MOST);
        assert!(board.decoder.sub.ends_with(CUT), "{}", board.decoder.sub);
        assert_eq!(board.decoder.whole.as_deref(), Some(long.as_str()));
        let short = lay_out(
            &[],
            &[],
            &[],
            Made::Unsaved,
            "staged part",
            None,
            "/agents/ag-1/loop",
        );
        assert_eq!(
            short.decoder.at.w, PART_W,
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
}
