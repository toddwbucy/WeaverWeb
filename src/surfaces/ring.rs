//! conforms: web-the-ring-draws-the-twelve-steps-around-the-database
//! conforms: web-a-step-opens-its-tables-and-a-table-lights-its-steps
//! conforms: web-a-table-the-agent-does-not-define-is-drawn-empty-and-said
//!
//! **The ring** (Spec 6.3, act 2b; the operator's design of 2026-12-15):
//! the agent page's loop, `GET /agents/{agent}/loop`, drawn by the server as
//! SVG, the twelve steps of the fixed loop in their order around the agent's
//! database, and the tables column at its right. Nothing on the ring moves.
//!
//! **The selection is the page's query**, so a selection is a link and the
//! page reads with no script: `step` names a step, whose tables open in the
//! column and are lit inside the database; `table` names a table, whose
//! steps are lit on the ring; `links=all` draws every link between a step
//! and a table. A name that is no step's or table's selects nothing, and the
//! column shows the whole database. A step named wins over a table named.
//! A member named twice is read at its first, an invalid first value
//! included: `step=nope&step=check` selects nothing.
//!
//! **The tables the agent does not define** (Spec 6.3: WeaverAgent defines
//! the behaviour tables, the vocabulary, risky words, the tools table and
//! the settings, and none is defined yet; the results history, the
//! round-trip samples and the trace tables are not read either) are drawn
//! named and empty, and the column says the agent defines no such table yet.
//! The prompts read the system prompt now, from the agent's database, and the
//! three model passes read the model and its contexts from the confirmed
//! setup, as the deployment record holds them.
//!
//! **The board stays reachable until act 7** (the brief of 2026-12-15): at
//! `?board=open`, and wherever the query carries one of the board's own
//! members (`object`, `part`, `wire`, `strip`), so a link to the board from
//! before 2b still opens it.

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::store::Store;
use crate::surfaces::reading::{PlaneView, Seams, fault, not_found, readable};
use crate::surfaces::setup::{RailStep, agent_rail};

/// The query member that opens the board on the agent page.
pub const BOARD_OPEN: &str = "board=open";

/// The board's own query members, each of which opens the board.
const BOARD_MEMBERS: [&str; 4] = ["object=", "part=", "wire=", "strip="];

/// **The board's address** on the agent page.
pub fn board_href(agent: &str) -> String {
    format!("/agents/{agent}/loop?{BOARD_OPEN}")
}

/// **Whether the query opens the board**: `board=open`, or a member of the
/// board's own (Spec 6.3, act 2b).
pub fn board_open(query: Option<&str>) -> bool {
    query.is_some_and(|q| {
        q.split('&')
            .any(|m| m == BOARD_OPEN || BOARD_MEMBERS.iter().any(|b| m.starts_with(b)))
    })
}

/// What the column says of a table the agent does not define.
pub const NOT_DEFINED: &str = "The agent defines no such table yet.";

/// What the tile says of a table the agent does not define.
pub const NOT_DEFINED_TILE: &str = "not defined";

/// What the column says of the prompts, which read the system prompt now.
pub const PROMPTS_SAID: &str =
    "The system prompt is the one prompt the agent reads now. It is in the agent's database.";

/// What the column says of a table that covers no step.
pub const COVERS_NONE: &str = "Covers no step of the loop.";

// What the model's panel says where the deployment record is empty, as the
// board says it: for a person holding no admin grant, or no tuple confirmed.
use crate::surfaces::loop_grid::{RECORD_NONE, RECORD_NOT_ADMIN};

/// **A step of the fixed loop**, where the design draws it.
pub struct Step {
    pub id: &'static str,
    /// The name, a line at a time.
    pub lines: &'static [&'static str],
    /// The line under the name.
    pub sub: &'static str,
    /// The kind of part it is, for its stroke.
    pub kind: &'static str,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub about: &'static str,
    /// The tables it reads.
    pub reads: &'static [&'static str],
    /// The model's context it runs in, where it is a model pass.
    pub model: Option<&'static str>,
    /// What the column says of a step with no table and no model.
    pub note: Option<&'static str>,
}

impl Step {
    /// The step's name on one line.
    pub fn title(&self) -> String {
        self.lines.join(" ")
    }
}

/// **The twelve steps, in their order** (Spec 6.3).
pub const STEPS: [Step; 12] = [
    Step {
        id: "person",
        lines: &["Person"],
        sub: "plain English",
        kind: "person",
        x: 10,
        y: 30,
        w: 100,
        h: 560,
        about: "You, in plain English. A turn goes round the loop and its answer comes back to you.",
        reads: &[],
        model: None,
        note: Some(
            "The person's turn is placed through the gate in the agent's chat, the far column.",
        ),
    },
    Step {
        id: "gatein",
        lines: &["Gate in"],
        sub: "gate",
        kind: "gate",
        x: 136,
        y: 30,
        w: 150,
        h: 92,
        about: "Plain English comes in. The raw text is kept on the trace, marked as the world's. The risky words are read on it here.",
        reads: &["risky"],
        model: None,
        note: None,
    },
    Step {
        id: "en2ste",
        lines: &["English", "to STE"],
        sub: "STE adapter",
        kind: "adapter",
        x: 306,
        y: 30,
        w: 150,
        h: 92,
        about: "The STE adapter puts the English into STE, in the adapter's own context.",
        reads: &[],
        model: Some("the adapter's context"),
        note: None,
    },
    Step {
        id: "classin",
        lines: &["Classify", "the STE"],
        sub: "lookup",
        kind: "harness",
        x: 476,
        y: 30,
        w: 150,
        h: 92,
        about: "A lookup, no model: find the verb, find the noun, match a row of the gate-input behaviour table.",
        reads: &["gatein", "vocab", "risky"],
        model: None,
        note: None,
    },
    Step {
        id: "state",
        lines: &["State calls"],
        sub: "state",
        kind: "state",
        x: 646,
        y: 30,
        w: 150,
        h: 92,
        about: "Writes to state and searches it. A match in the state-output behaviour table can make one more call, within the hop budget.",
        reads: &["stateout", "settings", "results"],
        model: None,
        note: None,
    },
    Step {
        id: "prompt",
        lines: &["Build", "the prompt"],
        sub: "re-rank",
        kind: "harness",
        x: 816,
        y: 30,
        w: 150,
        h: 92,
        about: "Re-ranks what state returned and builds the prompt from the prompts.",
        reads: &["prompts", "settings"],
        model: None,
        note: None,
    },
    Step {
        id: "model",
        lines: &["Model"],
        sub: "in STE",
        kind: "model",
        x: 992,
        y: 30,
        w: 100,
        h: 560,
        about: "The model works entirely in STE, in the plain context (adapter scale 0).",
        reads: &[],
        model: Some("the plain context"),
        note: None,
    },
    Step {
        id: "classout",
        lines: &["Classify", "the output"],
        sub: "lookup",
        kind: "harness",
        x: 816,
        y: 498,
        w: 150,
        h: 92,
        about: "A lookup on what the model said, against the model-output behaviour table.",
        reads: &["modelout", "vocab"],
        model: None,
        note: None,
    },
    Step {
        id: "superv",
        lines: &["Supervisory"],
        sub: "once a turn",
        kind: "harness",
        x: 646,
        y: 498,
        w: 150,
        h: 92,
        about: "Once a turn, after the model and before the gate. Each row joins conditions from two or three behaviour tables, then acts.",
        reads: &["superv"],
        model: None,
        note: None,
    },
    Step {
        id: "ste2en",
        lines: &["STE to", "English"],
        sub: "STE adapter",
        kind: "adapter",
        x: 476,
        y: 498,
        w: 150,
        h: 92,
        about: "The STE adapter puts the answer back into plain English.",
        reads: &[],
        model: Some("the adapter's context"),
        note: None,
    },
    Step {
        id: "check",
        lines: &["Check"],
        sub: "compare",
        kind: "harness",
        x: 306,
        y: 498,
        w: 150,
        h: 92,
        about: "Puts the outgoing English back into STE and compares it with the STE the supervisory table checked. A mismatch holds the answer and goes on the trace.",
        reads: &[],
        model: None,
        note: Some("This step has no table. It always runs."),
    },
    Step {
        id: "gateout",
        lines: &["Gate out"],
        sub: "gate",
        kind: "gate",
        x: 136,
        y: 498,
        w: 150,
        h: 92,
        about: "Releases the answer to the person, after the check.",
        reads: &[],
        model: None,
        note: Some("This step has no table."),
    },
];

/// **What a table holds today.**
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The agent defines no such table yet: drawn named and empty.
    NotDefined,
    /// The system prompt, read now from the agent's database.
    SystemPrompt,
}

/// **A table of the agent's database**, where the design draws it.
pub struct Table {
    pub id: &'static str,
    /// The name on its tile.
    pub short: &'static str,
    /// The name in the column.
    pub full: &'static str,
    /// The tile's class: a behaviour table, the tools or read only.
    pub class: &'static str,
    pub x: i32,
    pub y: i32,
    pub about: &'static str,
    /// The steps it covers where the steps' reads do not say them.
    pub covers: Option<&'static [&'static str]>,
    pub held: Held,
}

/// **The tables of the agent's database**, in the design's order.
pub const TABLES: [Table; 12] = [
    Table {
        id: "gatein",
        short: "Gate-input",
        full: "Gate-input behaviour table",
        class: " beh",
        x: 174,
        y: 214,
        about: "What comes in at the gate, once it is in STE: an STE verb and a noun, then an action.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "stateout",
        short: "State-output",
        full: "State-output behaviour table",
        class: " beh",
        x: 366,
        y: 214,
        about: "What a state call returns. A match can make one more state call, within the hop budget.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "modelout",
        short: "Model-output",
        full: "Model-output behaviour table",
        class: " beh",
        x: 558,
        y: 214,
        about: "What the model says, in STE: an STE verb and a noun, then an action.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "superv",
        short: "Supervisory",
        full: "Supervisory table",
        class: " beh",
        x: 750,
        y: 214,
        about: "Runs once a turn, after the model and before the gate. Each row joins two or three conditions from the other behaviour tables.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "vocab",
        short: "Vocabulary",
        full: "Vocabulary",
        class: "",
        x: 174,
        y: 300,
        about: "The verbs and nouns a behaviour table may use: STE's approved verbs and the agent's own domain words.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "risky",
        short: "Risky words",
        full: "Risky words",
        class: "",
        x: 366,
        y: 300,
        about: "Plain English words read on the raw input, each mapped to a risky STE verb. A tripwire, not a guard.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "tools",
        short: "Tools",
        full: "Tools",
        class: " tool",
        x: 558,
        y: 300,
        about: "The scripts a behaviour table's action runs. A tool runs where an action can fire.",
        covers: Some(&["classin", "state", "classout"]),
        held: Held::NotDefined,
    },
    Table {
        id: "prompts",
        short: "Prompts",
        full: "Prompts",
        class: "",
        x: 750,
        y: 300,
        about: "Named context for a kind of task. The system prompt is one of them.",
        covers: None,
        held: Held::SystemPrompt,
    },
    Table {
        id: "settings",
        short: "Settings",
        full: "Settings",
        class: "",
        x: 174,
        y: 386,
        about: "Values the steps read: the hop budget and the re-ranker among them.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "results",
        short: "Results history",
        full: "Results history",
        class: "",
        x: 366,
        y: 386,
        about: "Every run's outputs and verdicts, read by recall.",
        covers: None,
        held: Held::NotDefined,
    },
    Table {
        id: "samples",
        short: "Round-trip samples",
        full: "Round-trip samples",
        class: "",
        x: 558,
        y: 386,
        about: "One row per grader sample. Read by the grader, not by a step of the loop.",
        covers: Some(&[]),
        held: Held::NotDefined,
    },
    Table {
        id: "trace",
        short: "Trace tables",
        full: "Trace tables",
        class: " ro",
        x: 750,
        y: 386,
        about: "Every distilled trace value, written by every step. Read only here.",
        covers: Some(&[]),
        held: Held::NotDefined,
    },
];

/// A tile's width and height inside the database.
const TILE: (i32, i32) = (182, 66);

/// **The steps a table covers**, in the loop's order: its own list where it
/// has one, else every step that reads it.
pub fn covers(table: &Table) -> Vec<&'static Step> {
    match table.covers {
        Some(ids) => STEPS.iter().filter(|s| ids.contains(&s.id)).collect(),
        None => STEPS
            .iter()
            .filter(|s| s.reads.contains(&table.id))
            .collect(),
    }
}

/// **The tables a step lights**: those that cover it, in the database's
/// order (the tools light the three steps where an action can fire).
pub fn tables_of(step: &Step) -> Vec<&'static Table> {
    TABLES
        .iter()
        .filter(|t| covers(t).iter().any(|s| s.id == step.id))
        .collect()
}

/// **What is selected**, read from the query.
#[derive(Clone, Copy)]
pub enum Selected {
    Nothing,
    Step(&'static Step),
    Table(&'static Table),
}

/// **The agent's chat**, the far column (Spec 6.3, act 2c): the Person
/// step's link reads it.
pub const CHAT_HREF: &str = "#chat";
/// What the chat says of itself: what it holds and where a turn goes.
pub const CHAT_SAID: &str = "Each turn goes through the gate and lands on the trace. This chat holds only the turns this page placed: a turn's text is never recorded, so a reload starts the chat empty.";

/// **What the chat knows of the agent's turns** (Spec 6.3, act 2c), read
/// as the board's Talk to the agent tab reads them: why no composer
/// stands, or the shared-conversation note and the page's wait.
/// Presentation alone: the turn's route checks everything again.
pub(crate) struct Chat {
    pub(crate) said: Option<&'static str>,
    pub(crate) shared: Option<&'static str>,
    /// The page's wait for an answer, the silence bound, in seconds.
    pub(crate) wait: u64,
}

/// The value of the query's member `name`, if any: its first, whatever it
/// holds, so a member named twice is read at its first (an invalid first
/// selects nothing).
pub(crate) fn member<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?
        .split('&')
        .find_map(|m| m.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
}

/// **The selection the query names**: a step wins over a table, and a name
/// that is neither selects nothing.
pub fn selected_of(query: Option<&str>) -> Selected {
    if let Some(step) = member(query, "step").and_then(|id| STEPS.iter().find(|s| s.id == id)) {
        return Selected::Step(step);
    }
    match member(query, "table").and_then(|id| TABLES.iter().find(|t| t.id == id)) {
        Some(table) => Selected::Table(table),
        None => Selected::Nothing,
    }
}

/// Whether the query asks for every link drawn.
pub fn all_links(query: Option<&str>) -> bool {
    member(query, "links") == Some("all")
}

/// **The address of a selection**, every link kept where it is drawn.
fn href(agent: &str, selection: Option<String>, all: bool) -> String {
    let mut members: Vec<String> = selection.into_iter().collect();
    if all {
        members.push("links=all".to_owned());
    }
    if members.is_empty() {
        format!("/agents/{agent}/loop")
    } else {
        format!("/agents/{agent}/loop?{}", members.join("&"))
    }
}

/// **The link between a step and a table**, as the design draws it: from
/// the step's edge facing the database to the tile's nearer edge.
fn link_path(step: &Step, table: &Table) -> String {
    let tx = table.x + TILE.0 / 2;
    let (sx, sy) = match step.id {
        "person" => (step.x + step.w, 310),
        "model" => (step.x, 310),
        _ => {
            let x = tx.clamp(step.x + 20, step.x + step.w - 20);
            if step.y < 200 {
                (x, step.y + step.h)
            } else {
                (x, step.y)
            }
        }
    };
    let ty = if sy < 300 { table.y } else { table.y + TILE.1 };
    let my = (sy + ty) / 2;
    format!("M{sx},{sy} C{sx},{my} {tx},{my} {tx},{ty}")
}

/// A step as the ring draws it.
pub struct StepView {
    pub href: String,
    pub class: String,
    pub current: bool,
    pub aria: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub cx: i32,
    /// Each line of the name with its baseline.
    pub lines: Vec<(i32, &'static str)>,
    pub sub: &'static str,
    pub sub_y: i32,
    /// Its name on one line, for the steps' list a phone draws (act 3c).
    pub title: String,
    /// Its tables, each a link selecting it, under it in the steps' list
    /// where it is the step selected; where a table is selected, that
    /// table under each step it lights, marked.
    pub tables: Vec<(String, &'static str, bool)>,
    /// A table selected lights it.
    pub lit: bool,
}

/// A table's tile inside the database.
pub struct TileView {
    pub href: String,
    pub class: String,
    pub current: bool,
    pub aria: String,
    pub x: i32,
    pub y: i32,
    pub short: &'static str,
    pub held: &'static str,
}

/// A link drawn between a step and a table.
pub struct LinkView {
    pub d: String,
    pub faint: bool,
}

/// A table's body in the column.
pub struct TableBody {
    pub href: String,
    pub full: &'static str,
    /// The table is drawn empty and the column says why.
    pub not_defined: bool,
    pub said: &'static str,
    pub link: Option<(String, &'static str)>,
}

/// A row of the whole database, with nothing selected.
pub struct DbRow {
    pub href: String,
    pub full: &'static str,
    pub held: &'static str,
    pub steps: String,
}

/// **The tables column**, for the selection.
pub struct Column {
    pub crumb: &'static str,
    pub title: String,
    pub kind: String,
    pub about: Option<&'static str>,
    /// A table's steps, each a link to it; `Some` of none is said.
    pub covers: Option<Vec<(String, String)>>,
    pub tables: Vec<TableBody>,
    /// The model and its contexts, for a model pass.
    pub model: Option<ModelView>,
    pub note: Option<&'static str>,
    pub note_link: Option<(String, &'static str)>,
    /// Every table, with nothing selected.
    pub database: Option<Vec<DbRow>>,
}

/// **The model and its contexts** (Spec 6.3), from the confirmed setup as
/// the deployment record holds it, read only until act 5c.
pub struct ModelView {
    pub context: &'static str,
    pub record: Vec<(&'static str, String)>,
    pub said: &'static str,
}

/// What a tile says of what its table holds.
fn held_tile(table: &Table) -> &'static str {
    match table.held {
        Held::NotDefined => NOT_DEFINED_TILE,
        Held::SystemPrompt => "system prompt",
    }
}

/// A table's body in the column.
fn body_of(agent: &str, table: &Table, all: bool) -> TableBody {
    TableBody {
        href: href(agent, Some(format!("table={}", table.id)), all),
        full: table.full,
        not_defined: table.held == Held::NotDefined,
        said: match table.held {
            Held::NotDefined => NOT_DEFINED,
            Held::SystemPrompt => PROMPTS_SAID,
        },
        link: (table.held == Held::SystemPrompt).then(|| {
            (
                format!(
                    "{}#system-prompt",
                    crate::surfaces::prepare::database_href(agent)
                ),
                "Read the system prompt",
            )
        }),
    }
}

/// **The drawing**: the steps, the tiles and the links, for the selection.
pub struct Drawing {
    pub steps: Vec<StepView>,
    pub tiles: Vec<TileView>,
    pub links: Vec<LinkView>,
}

/// **The ring drawn for a selection** (Spec 6.3): a selected step marked
/// and its tables lit; a selected table marked and its steps lit; each with
/// its links, and every link faint beneath where `all`.
pub fn drawing(agent: &str, selected: Selected, all: bool) -> Drawing {
    let lit_steps: Vec<&str> = match selected {
        Selected::Table(t) => covers(t).iter().map(|s| s.id).collect(),
        _ => Vec::new(),
    };
    let lit_tables: Vec<&str> = match selected {
        Selected::Step(s) => tables_of(s).iter().map(|t| t.id).collect(),
        _ => Vec::new(),
    };
    let steps = STEPS
        .iter()
        .map(|s| {
            let current = matches!(selected, Selected::Step(c) if c.id == s.id);
            let tall = s.h > 200;
            let y0 = if tall {
                s.y + s.h / 2 - 10
            } else {
                s.y + if s.lines.len() > 1 { 30 } else { 40 }
            };
            let mut class = format!("step k-{}", s.kind);
            if current {
                class.push_str(" selected");
            } else if lit_steps.contains(&s.id) {
                class.push_str(" cover");
            }
            StepView {
                href: href(agent, Some(format!("step={}", s.id)), all),
                class,
                current,
                aria: format!("{}, {}", s.title(), s.sub),
                x: s.x,
                y: s.y,
                w: s.w,
                h: s.h,
                cx: s.x + s.w / 2,
                lines: s
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(i, l)| (y0 + 22 * i as i32, *l))
                    .collect(),
                sub: s.sub,
                sub_y: if tall { y0 + 26 } else { s.y + 78 },
                title: s.title(),
                tables: match selected {
                    _ if current => tables_of(s)
                        .iter()
                        .map(|t| {
                            (
                                href(agent, Some(format!("table={}", t.id)), all),
                                t.full,
                                false,
                            )
                        })
                        .collect(),
                    Selected::Table(t) if lit_steps.contains(&s.id) => vec![(
                        href(agent, Some(format!("table={}", t.id)), all),
                        t.full,
                        true,
                    )],
                    _ => Vec::new(),
                },
                lit: lit_steps.contains(&s.id),
            }
        })
        .collect();
    let tiles = TABLES
        .iter()
        .map(|t| {
            let current = matches!(selected, Selected::Table(c) if c.id == t.id);
            let mut class = format!("tile{}", t.class);
            if current {
                class.push_str(" selected");
            } else if lit_tables.contains(&t.id) {
                class.push_str(" cover");
            }
            if t.held == Held::NotDefined {
                class.push_str(" empty");
            }
            TileView {
                href: href(agent, Some(format!("table={}", t.id)), all),
                class,
                current,
                aria: format!("{}, {}", t.full, held_tile(t)),
                x: t.x,
                y: t.y,
                short: t.short,
                held: held_tile(t),
            }
        })
        .collect();
    let mut links = Vec::new();
    if all {
        for t in &TABLES {
            for s in covers(t) {
                links.push(LinkView {
                    d: link_path(s, t),
                    faint: true,
                });
            }
        }
    }
    match selected {
        Selected::Step(s) => {
            for t in tables_of(s) {
                links.push(LinkView {
                    d: link_path(s, t),
                    faint: false,
                });
            }
        }
        Selected::Table(t) => {
            for s in covers(t) {
                links.push(LinkView {
                    d: link_path(s, t),
                    faint: false,
                });
            }
        }
        Selected::Nothing => {}
    }
    Drawing {
        steps,
        tiles,
        links,
    }
}

/// **The tables column for a selection** (Spec 6.3): a step's tables, a
/// model pass's model and contexts or a step's note; a table and the steps
/// it covers; with nothing selected, the whole database. `record` is the
/// deployment record where the person may read it, and `said` what stands
/// in its place where it is empty.
pub fn column(
    agent: &str,
    selected: Selected,
    all: bool,
    record: &[(&'static str, String)],
    said: &'static str,
) -> Column {
    match selected {
        Selected::Nothing => Column {
            crumb: "Nothing selected",
            title: "The agent's database".to_owned(),
            kind: "every table".to_owned(),
            about: None,
            covers: None,
            tables: Vec::new(),
            model: None,
            note: None,
            note_link: None,
            database: Some(
                TABLES
                    .iter()
                    .map(|t| DbRow {
                        href: href(agent, Some(format!("table={}", t.id)), all),
                        full: t.full,
                        held: held_tile(t),
                        steps: match covers(t).len() {
                            0 => "none".to_owned(),
                            n => n.to_string(),
                        },
                    })
                    .collect(),
            ),
        },
        Selected::Step(s) => Column {
            crumb: "Selected step",
            title: s.title(),
            kind: s.sub.to_owned(),
            about: Some(s.about),
            covers: None,
            tables: tables_of(s)
                .iter()
                .map(|t| body_of(agent, t, all))
                .collect(),
            model: s.model.map(|context| ModelView {
                context,
                record: record.to_vec(),
                said,
            }),
            note: s.note,
            note_link: (s.id == "person").then(|| (CHAT_HREF.to_owned(), "The agent's chat")),
            database: None,
        },
        Selected::Table(t) => Column {
            crumb: "Selected table",
            title: t.full.to_owned(),
            kind: if t.class == " beh" {
                "behaviour table".to_owned()
            } else {
                "table".to_owned()
            },
            about: Some(t.about),
            covers: Some(
                covers(t)
                    .iter()
                    .map(|s| (href(agent, Some(format!("step={}", s.id)), all), s.title()))
                    .collect(),
            ),
            tables: vec![body_of(agent, t, all)],
            model: None,
            note: None,
            note_link: None,
            database: None,
        },
    }
}

/// What the selection fills the columns with, read.
type Filled = (
    Vec<super::ring_fill::KeptLine>,
    Option<super::ring_fill::EntriesList>,
    Option<super::ring_fill::RowsList>,
    Option<Details>,
);

/// **The columns filled for the selection** (act 3b); none where it names
/// an entry, a table or a row the agent does not hold, which the page
/// answers as not found.
#[allow(clippy::too_many_arguments)]
async fn fill_columns(
    store: &Store,
    seams: &Seams,
    agent: &str,
    person: &str,
    id: &crate::store::key::AgentId,
    may_write: bool,
    fill: &super::ring_fill::Fill,
    redraw: Option<&RowRedraw>,
) -> anyhow::Result<Option<Filled>> {
    use super::ring_fill::{Fill, Pick};
    Ok(Some(match fill {
        Fill::None | Fill::Prompt => {
            let kept_lines = if *fill == Fill::None {
                super::ring_fill::kept_lines(store, agent, id).await?
            } else {
                Vec::new()
            };
            (kept_lines, None, None, None)
        }
        Fill::Entries(pick) => {
            let here = match pick {
                Some(Pick::One(e)) => Some(e.as_str()),
                Some(Pick::New) => Some(""),
                None => None,
            };
            let list = super::ring_fill::entries_list(store, agent, id, may_write, here).await?;
            let details = match pick {
                None => None,
                Some(Pick::New) if !may_write => return Ok(None),
                Some(p) => {
                    let one = match p {
                        Pick::One(e) => Some(e.as_str()),
                        Pick::New => None,
                    };
                    match super::prepare::entry_details(
                        store, seams, agent, person, id, may_write, one,
                    )
                    .await?
                    {
                        Some(e) => Some(Details::Entry(Box::new(e))),
                        None => return Ok(None),
                    }
                }
            };
            (Vec::new(), Some(list), None, details)
        }
        Fill::Rows { table, row } => {
            let Some(list) = super::ring_fill::rows_list(
                store,
                agent,
                id,
                table,
                may_write,
                row.as_ref(),
                redraw.is_some(),
            )
            .await?
            else {
                return Ok(None);
            };
            let details = match row {
                None => None,
                Some(pick) => {
                    let now = super::ring_fill::staged_table(store, id, table).await?;
                    // A refused write's redraw draws the version it
                    // posted; the page draws the version staged now.
                    let (staged, place, declared, on_staged) = match redraw {
                        Some(r) => {
                            let Some(declared) =
                                super::ring_fill::posted_table(store, &r.staged, r.place, table)
                                    .await?
                            else {
                                return Ok(None);
                            };
                            let on_staged = now.as_ref().is_some_and(|(v, _, _)| *v == r.staged);
                            (r.staged.clone(), r.place, declared, on_staged)
                        }
                        None => {
                            let Some((staged, place, declared)) = now else {
                                return Ok(None);
                            };
                            (staged, place, declared, true)
                        }
                    };
                    if *pick == Pick::New && !may_write {
                        return Ok(None);
                    }
                    let selected = match pick {
                        Pick::One(r) => Some(r.as_str()),
                        Pick::New => None,
                    };
                    let (live, _) = store
                        .state_rows_first(id, table, super::ring_fill::ROWS_LISTED)
                        .await?;
                    let view = super::prepare_rows::RowsView::read(
                        store,
                        agent,
                        id,
                        person,
                        &staged,
                        place,
                        &declared,
                        &live,
                        selected,
                        may_write,
                        on_staged,
                        redraw.map(|r| &r.kept),
                    )
                    .await?;
                    match view {
                        Some(mut view) => {
                            view.in_details(agent);
                            Some(Details::Row(Box::new(view)))
                        }
                        None => return Ok(None),
                    }
                }
            };
            (Vec::new(), None, Some(list), details)
        }
    }))
}

#[derive(Template)]
#[template(path = "ring_page.html")]
struct RingPage {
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
    planes: Vec<PlaneView>,
    chips: Vec<String>,
    drawing: Drawing,
    column: Column,
    database_href: String,
    links_href: String,
    links_said: &'static str,
    all: bool,
    covers_none: &'static str,
    chat: Chat,
    chat_said: &'static str,
    /// **The agent's held turn's panel** (Spec 6.3, s107c), above the
    /// composer, where a hold stands in the server's view.
    held: Option<super::held::HeldPanel>,
    cols: super::agent_columns::ColumnsView,
    /// **What opens wide** (act 3a): the entries where any is declared and
    /// each table holding live rows, for the column's database.
    wide_links: Vec<(String, String)>,
    /// **What the selection fills the columns with** (act 3b): what Weaver
    /// Web keeps, with nothing selected; the system prompt's box; the
    /// entries' list; a staged table's rows; and the Details column.
    kept: Vec<super::ring_fill::KeptLine>,
    prompt_box: bool,
    entries: Option<super::ring_fill::EntriesList>,
    rows: Option<super::ring_fill::RowsList>,
    details: Option<Details>,
    details_none: &'static str,
}

/// **The Details column's content** (act 3b): the selected entry's box or
/// the declare form, or the selected row's form and versions or a new row's
/// form.
pub(crate) enum Details {
    Entry(Box<super::prepare::EntriesView>),
    Row(Box<super::prepare_rows::RowsView>),
}

impl Details {
    fn title(&self) -> String {
        match self {
            Details::Entry(e) => e.title(),
            Details::Row(r) => match &r.form {
                Some(f) if !f.is_new => format!("A row of {}", r.table),
                Some(_) => format!("A new row of {}", r.table),
                None => format!("A row of {}", r.table),
            },
        }
    }
}

/// **A refused row write drawn again on this page** (act 3b): the page at
/// the row's table with the row selected, at `status`, the fields as typed
/// and the version read kept in the Details column's form.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn row_answered(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    table: &str,
    staged: &str,
    place: usize,
    kept: super::prepare_rows::RowKept,
) -> Response {
    let query = match &kept.row {
        Some(row) => format!("rows={table}&row={row}"),
        None => format!("rows={table}&row=new"),
    };
    drawn(
        store.clone(),
        seams,
        headers.clone(),
        agent.to_owned(),
        Some(query),
        Some(RowRedraw {
            status,
            kept,
            staged: staged.to_owned(),
            place,
        }),
    )
    .await
}

/// **A refused row write's redraw** (act 3b): its status, what was typed,
/// and the version it posted with the table's place in it. The form is
/// drawn under the version posted, as the Schema tab draws it, never under
/// the one staged now: a staging that moved is read again, never written
/// under unread (the Planner's review of #455).
pub(crate) struct RowRedraw {
    status: StatusCode,
    kept: super::prepare_rows::RowKept,
    staged: String,
    place: usize,
}

/// **The agent page with its loop drawn as the ring** (Spec 6.3, act 2b),
/// for every grant holder, as every reading page is.
pub(crate) async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<String>,
) -> Response {
    drawn(store, seams, headers, agent, query, None).await
}

/// **The page drawn**, at `status` with a refused row write's `kept` where
/// it answers one (act 3b).
async fn drawn(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<String>,
    kept_row: Option<RowRedraw>,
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
    let read = async {
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent)
            .await?
            .with_hold(&store, &seams.asker, &session.person_id)
            .await?;
        // **The setup and the deployment record are an admin's**, as the
        // board reads them: the rail's steps and the model's panel.
        let (setup, confirmed) = if admin {
            let setup = store.setup_of_agent(id.as_str()).await?;
            let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
                Some(s) => store.deployment_tuple(&s.setup_id).await?,
                None => None,
            };
            (setup, confirmed)
        } else {
            (None, None)
        };
        // **The chat's facts** (act 2c): the person's verbs on the agent
        // and whether more than one person holds `turn` on it.
        let granted = store.verbs_on(&session.person_id, &id).await?;
        let shared = store.shared_turn().await?.iter().any(|a| a == id.as_str());
        // **The person's columns** (act 3a): their latest row, else the
        // browser's copy, else the default.
        let layout = super::agent_columns::drawn(&store, &session.person_id, &headers).await?;
        let mut wide_links = Vec::new();
        if store.state_entries_exist(&id).await? {
            wide_links.push((
                super::wide::entries_href(&agent),
                "The state entries".to_owned(),
            ));
        }
        for table in store.state_tables_with_rows(&id).await? {
            wide_links.push((
                super::wide::rows_href(&agent, &table),
                format!("The rows of {table}"),
            ));
        }
        Ok::<_, anyhow::Error>((
            admin, chrome, setup, confirmed, granted, shared, layout, wide_links,
        ))
    };
    let (admin, chrome, setup, confirmed, granted, shared, layout, wide_links) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let selected = selected_of(query.as_deref());
    // **What the selection fills the columns with** (act 3b).
    let fill = super::ring_fill::fill_of(query.as_deref(), selected);
    let may_write = granted.contains(crate::store::state::WRITE_LINE);
    let filled = fill_columns(
        &store,
        seams,
        &agent,
        &session.person_id,
        &id,
        may_write,
        &fill,
        kept_row.as_ref(),
    )
    .await;
    let (kept, entries, rows, details) = match filled {
        Ok(Some(filled)) => filled,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let status = kept_row.as_ref().map_or(StatusCode::OK, |r| r.status);
    let all = all_links(query.as_deref());
    let record = confirmed
        .as_ref()
        .map(super::loop_grid::record_rows)
        .unwrap_or_default();
    let said = if admin { RECORD_NONE } else { RECORD_NOT_ADMIN };
    let keep = match selected {
        Selected::Step(s) => Some(format!("step={}", s.id)),
        Selected::Table(t) => Some(format!("table={}", t.id)),
        Selected::Nothing => None,
    };
    let (mark_class, mark) = super::loop_grid::mark_said(row.load_state.as_deref());
    let chat_why = super::loop_grid::talk_said(
        row.admin_alone(),
        granted.contains("turn"),
        row.gate.connected,
    );
    let held = super::held::panel_of(&seams.asker, &row, &granted, chrono::Utc::now());
    let mut cols =
        super::agent_columns::ColumnsView::of(&layout, &agent, query.as_deref(), details.is_some());
    if held.is_some() {
        cols.chat.note = Some("turn held");
    }
    let chat = Chat {
        said: chat_why,
        shared: (chat_why.is_none() && shared).then_some(super::loop_grid::TALK_SHARED),
        wait: seams.asker.silence().as_secs(),
    };
    let page = RingPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        name: row.name.clone(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        steps: setup.as_ref().map(agent_rail).unwrap_or_default(),
        mark,
        mark_class,
        planes: crate::surfaces::reading::planes_of(&seams.asker, &row),
        chips: super::loop_grid::tuple_chips(confirmed.as_ref()),
        drawing: drawing(&agent, selected, all),
        column: column(&agent, selected, all, &record, said),
        database_href: crate::surfaces::prepare::database_href(&agent),
        links_href: href(&agent, keep, !all),
        links_said: if all {
            "Draw only the selection's links"
        } else {
            "Draw every link between steps and tables"
        },
        all,
        covers_none: COVERS_NONE,
        chat,
        chat_said: CHAT_SAID,
        held,
        cols,
        wide_links,
        prompt_box: fill == super::ring_fill::Fill::Prompt,
        kept,
        entries,
        rows,
        details,
        details_none: super::ring_fill::DETAILS_NONE,
        agent_id: agent,
    };
    let mut page = page;
    if let Some((title, kind, about)) = match &page.entries {
        Some(_) => Some((
            "The state entries".to_owned(),
            "kept in Weaver Web",
            super::ring_fill::ENTRIES_SAID,
        )),
        None => page.rows.as_ref().map(|r| {
            (
                format!("Rows of {}", r.table),
                "a table of the staged schema",
                super::ring_fill::ROWS_SAID,
            )
        }),
    } {
        page.column = Column {
            crumb: "Selected table",
            title,
            kind: kind.to_owned(),
            about: Some(about),
            covers: None,
            tables: Vec::new(),
            model: None,
            note: None,
            note_link: None,
            database: None,
        };
    }
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Every table a step reads is one of the database's**, every table
    /// covers the steps the Spec's table names, and the tools light the
    /// three steps where an action can fire.
    #[test]
    fn the_map_holds_the_specs_table() {
        for s in &STEPS {
            for t in s.reads {
                assert!(TABLES.iter().any(|x| x.id == *t), "{} reads {t}", s.id);
            }
        }
        let tools = TABLES.iter().find(|t| t.id == "tools").unwrap();
        let lit: Vec<_> = covers(tools).iter().map(|s| s.id).collect();
        assert_eq!(lit, ["classin", "state", "classout"]);
        let classin = STEPS.iter().find(|s| s.id == "classin").unwrap();
        let read: Vec<_> = tables_of(classin).iter().map(|t| t.id).collect();
        assert_eq!(read, ["gatein", "vocab", "risky", "tools"]);
        for none in ["samples", "trace"] {
            let t = TABLES.iter().find(|t| t.id == none).unwrap();
            assert!(covers(t).is_empty(), "{none}");
        }
    }

    /// **The query names the selection**: a step wins, a name of no step
    /// or table selects nothing, a member named twice is read at its first,
    /// and the board's members open the board.
    ///
    /// Perturbation (measured 2026-12-15): read a member at its last, and
    /// `step=check&step=model` selects Model.
    #[test]
    fn the_query_names_the_selection() {
        assert!(matches!(selected_of(Some("step=check")), Selected::Step(s) if s.id == "check"));
        assert!(
            matches!(selected_of(Some("table=vocab&step=model")), Selected::Step(s) if s.id == "model")
        );
        assert!(matches!(selected_of(Some("table=tools")), Selected::Table(t) if t.id == "tools"));
        for nothing in [
            None,
            Some(""),
            Some("step=nope"),
            Some("table=<b>"),
            Some("steps=check"),
        ] {
            assert!(
                matches!(selected_of(nothing), Selected::Nothing),
                "{nothing:?}"
            );
        }
        // **A member named twice is read at its first**, an invalid first
        // value included.
        assert!(
            matches!(selected_of(Some("step=check&step=model")), Selected::Step(s) if s.id == "check")
        );
        assert!(matches!(
            selected_of(Some("step=nope&step=check")),
            Selected::Nothing
        ));
        assert!(matches!(
            selected_of(Some("table=nope&table=tools")),
            Selected::Nothing
        ));
        assert!(!all_links(Some("links=some&links=all")));
        assert!(all_links(Some("step=check&links=all")));
        assert!(!all_links(Some("links=some")));
        for board in [
            "board=open",
            "object=ob-1",
            "part=gate",
            "wire=bw-1",
            "strip=talk",
            "step=a&strip=talk",
        ] {
            assert!(board_open(Some(board)), "{board}");
        }
        for ring in [
            "",
            "step=check",
            "table=tools&links=all",
            "database=open",
            "boards=open",
        ] {
            assert!(!board_open(Some(ring)), "{ring}");
        }
        assert!(!board_open(None));
    }
}
