//! conforms: web-an-objects-text-enters-no-audit-record
//! conforms: web-a-step-stands-on-its-name-and-symbol-alone
//! conforms: web-an-object-save-against-a-stale-version-refuses
//! conforms: web-an-object-version-is-never-changed-or-removed
//! conforms: web-an-objects-hash-covers-its-card-python-and-test
//!
//! **An agent's loop objects, versioned** (Spec 6.3, migration `0046`;
//! the checkpoint's act C1). An object is a line with its flow symbol, one
//! piece of Python with one test and one hash; the assembler puts objects
//! in order into the one loop file the appliance runs. One row per version
//! of an object, never changed or removed.
//!
//! **The card** is the object's declaration as one canonical text: its
//! symbol, its two ends, and its legs, each leg one ask and one return
//! with its condition, verb, mechanical noun, ask and keeps entry
//! ([`Card`]). [`Card::text`] writes it from its parts and [`Card::parse`]
//! reads it back, refusing any text [`Card::text`] would not write, so a
//! card has one spelling and its digest names it.
//!
//! **The object's hash** ([`object_sha256`]) is the digest of the card's,
//! the Python's and the test's digests, so a change to any part changes it,
//! a leg's keeps entry among them. The schema checks every digest.
//!
//! **A save** takes the loop save's order and grant (Spec 6.3, 2.13): it
//! re-checks the person's session and their `operator` grant inside its
//! transaction, under the identity exclusion held shared, and lands only
//! where the version the person read of that object is still its head, its
//! `ok` outcome committed with it. **No text enters an audit record**: the
//! record names the version's `ob-` identity, and its action the object's
//! name, its hash and the two texts' byte counts ([`action`]).

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::loop_text::{Saved, WIRE_FILE_MOST, digest};
use crate::store::{AgentId, Store};

/// **The most bytes an object's test holds**, a draft file's 1 MiB (Spec
/// 2.16). Its Python holds at most [`WIRE_FILE_MOST`], since it goes into
/// one wire file.
pub const TEST_MOST: usize = 1 << 20;

/// The most bytes a card holds.
pub const CARD_MOST: usize = 16 << 10;

/// The most legs an object has.
pub const LEGS_MOST: usize = 64;

/// The most bytes one field of a card holds: a leg's member or an end.
pub const FIELD_MOST: usize = 256;

/// **The loop contract's closed list of asks** on today's seam,
/// `weaver-loop/3` (`weaver-harness-loop-contract` section 2.2, at
/// WeaverAgent `cffb87ef`): a leg names one of these, or the object is not
/// saved (Spec 6.3). `end` ends the pass; the frame `refuse`, which ends it
/// too, is no ask, so no leg names it. `write` and `read`, rows 8 and 9,
/// are version 3's ([`ASKS_VERSION_3`]).
pub const ASKS: &[&str] = &[
    "seated",
    "first_turn",
    "fullness",
    "flush",
    "recall",
    "shape",
    "decode",
    "write",
    "read",
    "end",
];

/// **The asks version 3 of the loop contract added** (`weaver-loop/3`, at
/// WeaverAgent `cffb87ef`): a card naming one is written for version 3,
/// and needs an agent whose loop runner is at that version (the Planner's
/// answer of 2026-12-04).
pub const ASKS_VERSION_3: &[&str] = &["write", "read"];

/// **The asks version 1 of the loop contract had and version 2 does not**
/// (`weaver-loop/1`, at WeaverAgent `e06f1f09`): a card stored before
/// version 2 may name them, and reads back, but is never assembled (the
/// Planner's answer of 2026-12-03: refused naming the version, marked on
/// the objects pane, nothing migrated).
pub const ASKS_VERSION_1: &[&str] = &["turn_context", "turn"];

/// Python's keywords, soft ones included: no object's function bears one.
const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
    "import", "in", "is", "lambda", "match", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "type", "while", "with", "yield", "_",
];

/// **An object's flow symbol**: what is done and to what (Spec 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    /// A process, drawn as a box.
    Process,
    /// A decision, drawn as a diamond: an object whose Python branches.
    Decision,
    /// An in or out, a turn arriving or a reply leaving, drawn as a
    /// parallelogram.
    InOut,
}

impl Symbol {
    /// The symbol's word on the card.
    pub fn word(self) -> &'static str {
        match self {
            Symbol::Process => "process",
            Symbol::Decision => "decision",
            Symbol::InOut => "in_out",
        }
    }

    /// The symbol a card's word names.
    pub fn of(word: &str) -> Option<Symbol> {
        match word {
            "process" => Some(Symbol::Process),
            "decision" => Some(Symbol::Decision),
            "in_out" => Some(Symbol::InOut),
            _ => None,
        }
    }
}

/// **One leg**: one ask and one return, Spec 6.1's wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    /// When the leg is taken, in the operator's words: `always`, or the
    /// condition the object's Python tests.
    pub when: String,
    pub verb: String,
    /// The mechanical noun.
    pub noun: String,
    /// An ask of [`ASKS`].
    pub ask: String,
    /// **What of the event the ask writes to the trace stays in state**, in
    /// the operator's words, `none` for nothing (Spec 6.3). Stored and
    /// hashed now; read once the loop's file carries the merged table.
    pub keeps: String,
}

/// **An object's declaration**: its symbol, its ends and its legs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub symbol: Symbol,
    /// Where the object's line comes from: a platform part or an object.
    pub from: String,
    /// Where it goes.
    pub to: String,
    pub legs: Vec<Leg>,
}

/// Why a card, a name or a part of either is refused, in one sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refused<T>(said: impl Into<String>) -> Result<T, Refused> {
    Err(Refused(said.into()))
}

/// **A field of a card**: not empty, at most [`FIELD_MOST`] bytes, no
/// control character (a tab and a line feed are the card's own marks), and
/// no space at either end, so it reads back as written.
fn field(what: &str, value: &str) -> Result<(), Refused> {
    if value.is_empty() {
        return refused(format!("The {what} is empty."));
    }
    if value.len() > FIELD_MOST {
        return refused(format!("The {what} is longer than {FIELD_MOST} bytes."));
    }
    if value.chars().any(char::is_control) {
        return refused(format!("The {what} holds a control character."));
    }
    if value.trim() != value {
        return refused(format!("The {what} begins or ends with a space."));
    }
    Ok(())
}

impl Card {
    /// **Every part checked**: the ends and each leg's members as fields,
    /// one leg at least and at most [`LEGS_MOST`], each leg's ask one of
    /// [`ASKS`], and the whole within [`CARD_MOST`].
    pub fn check(&self) -> Result<(), Refused> {
        self.check_shape(false, false)
    }

    /// **A step's card checked** (the Planner's headless drive of
    /// 2026-12-08: "make a step valid with a name and a symbol alone"): as
    /// [`Card::check`], but either end may be empty, since the wires rule a
    /// step's connections, and it may hold no leg, a step whose asks are
    /// not drawn yet. An end that is written is still a field.
    pub fn check_step(&self) -> Result<(), Refused> {
        self.check_shape(false, true)
    }

    /// **What a draft's card lacks to be an object's**, once its empty ends
    /// are taken from its wires: its start, its end, a leg, each said; none
    /// where it lacks nothing.
    pub fn draft_lacks(&self) -> Vec<&'static str> {
        let mut lacks = Vec::new();
        if self.from.is_empty() {
            lacks.push(LACKS_START);
        }
        if self.to.is_empty() {
            lacks.push(LACKS_END);
        }
        if self.legs.is_empty() {
            lacks.push(LACKS_LEG);
        }
        lacks
    }

    /// **Whether the step draws no ends of its own**: both empty.
    pub fn no_ends(&self) -> bool {
        self.from.is_empty() && self.to.is_empty()
    }

    /// The checks of [`Card::check`], a leg's ask of [`ASKS_VERSION_1`]
    /// taken too where `stored` says the card was stored before version 2,
    /// and an empty end or no leg taken where `step` says it is a step's.
    fn check_shape(&self, stored: bool, step: bool) -> Result<(), Refused> {
        if !(step && self.from.is_empty()) {
            field("line's start", &self.from)?;
        }
        if !(step && self.to.is_empty()) {
            field("line's end", &self.to)?;
        }
        if self.legs.is_empty() && !step {
            return refused("The object has no leg.");
        }
        if self.legs.len() > LEGS_MOST {
            return refused(format!("The object has more than {LEGS_MOST} legs."));
        }
        for (n, leg) in self.legs.iter().enumerate() {
            let n = n + 1;
            field(&format!("leg {n}'s condition"), &leg.when)?;
            field(&format!("leg {n}'s verb"), &leg.verb)?;
            field(&format!("leg {n}'s noun"), &leg.noun)?;
            field(&format!("leg {n}'s keeps entry"), &leg.keeps)?;
            // **A leg's member holds no `|`** where the card is written:
            // the forms that show a card's legs, one a line, split them on
            // it, so a card holding one could not be saved again as it
            // stands (the review of 2026-12-04). A stored card reads back
            // whatever it holds.
            if !stored
                && [&leg.when, &leg.verb, &leg.noun, &leg.keeps]
                    .iter()
                    .any(|m| m.contains('|'))
            {
                return refused(format!(
                    "Leg {n} holds a |, which splits a leg's members in its form."
                ));
            }
            let ask = leg.ask.as_str();
            if !(ASKS.contains(&ask) || stored && ASKS_VERSION_1.contains(&ask)) {
                return refused(format!(
                    "Leg {n}'s ask is not in the loop contract's list: {}.",
                    ASKS.join(", ")
                ));
            }
        }
        if self.write().len() > CARD_MOST {
            return refused(format!("The card is longer than {CARD_MOST} bytes."));
        }
        Ok(())
    }

    fn write(&self) -> String {
        let mut text = format!(
            "symbol {}\nfrom {}\nto {}\n",
            self.symbol.word(),
            self.from,
            self.to
        );
        for leg in &self.legs {
            text.push_str(&format!(
                "leg {}\t{}\t{}\t{}\t{}\n",
                leg.when, leg.verb, leg.noun, leg.ask, leg.keeps
            ));
        }
        text
    }

    /// **The card's one spelling**, checked: `symbol`, `from` and `to`
    /// lines, then a `leg` line per leg, its five members in order split by
    /// tabs, each line ended by a line feed.
    pub fn text(&self) -> Result<String, Refused> {
        self.check()?;
        Ok(self.write())
    }

    /// **A step's card in its one spelling**, checked as a step's
    /// ([`Card::check_step`]): an empty end is written as an empty value.
    pub fn step_text(&self) -> Result<String, Refused> {
        self.check_step()?;
        Ok(self.write())
    }

    /// **The card a text spells**, refusing any text [`Card::text`] would
    /// not write, but for a leg's ask of [`ASKS_VERSION_1`], which a card
    /// stored before version 2 holds and reads back with
    /// ([`Card::contract_version`]).
    pub fn parse(text: &str) -> Result<Card, Refused> {
        let Some(body) = text.strip_suffix('\n') else {
            return refused("The card does not end with a line feed.");
        };
        let mut lines = body.split('\n');
        let mut line = |key: &str| -> Result<String, Refused> {
            match lines.next().and_then(|l| l.strip_prefix(key)) {
                Some(rest) => Ok(rest.to_owned()),
                None => refused(format!("The card has no {} line in its place.", key.trim())),
            }
        };
        let symbol = line("symbol ")?;
        let Some(symbol) = Symbol::of(&symbol) else {
            return refused("The card's symbol is not process, decision or in_out.");
        };
        let from = line("from ")?;
        let to = line("to ")?;
        let mut legs = Vec::new();
        for l in lines {
            let Some(rest) = l.strip_prefix("leg ") else {
                return refused("The card has a line that is not a leg after its ends.");
            };
            let members: Vec<&str> = rest.split('\t').collect();
            let [when, verb, noun, ask, keeps] = members.as_slice() else {
                return refused("A leg of the card does not hold its five members.");
            };
            legs.push(Leg {
                when: (*when).to_owned(),
                verb: (*verb).to_owned(),
                noun: (*noun).to_owned(),
                ask: (*ask).to_owned(),
                keeps: (*keeps).to_owned(),
            });
        }
        let card = Card {
            symbol,
            from,
            to,
            legs,
        };
        // **A stored card reads back as a step's** may: an object's card is
        // checked whole before it is stored, so only a drawn card holds an
        // empty end or no leg.
        card.check_shape(true, true)?;
        if card.write() != text {
            return refused("The card is not in its one spelling.");
        }
        Ok(card)
    }

    /// **Whether the object reaches `end`**: one of its legs names that
    /// ask. The assembler's end rule reads it (Spec 6.3).
    pub fn reaches_end(&self) -> bool {
        self.legs.iter().any(|leg| leg.ask == "end")
    }

    /// **The loop contract's version the card was written for**: 1 where a
    /// leg names an ask of [`ASKS_VERSION_1`], 3 where one names an ask of
    /// [`ASKS_VERSION_3`], else 2. The assembler takes versions 2 and 3, and
    /// the objects pane and the board's panel mark a version 1 or 3 card.
    pub fn contract_version(&self) -> u8 {
        let names = |asks: &[&str]| self.legs.iter().any(|leg| asks.contains(&leg.ask.as_str()));
        if names(ASKS_VERSION_1) {
            1
        } else if names(ASKS_VERSION_3) {
            3
        } else {
            2
        }
    }
}

/// **The names the assembled file or its runner already hold** (Spec
/// 6.3): the loop's entry `on_turn`, the dispatcher's two parameters, the
/// file's three imports and the test runner's two fixture modules. An
/// object of one of these names would rebind it in the one module, so
/// another object or the dispatcher would call the function in its place,
/// or its test could never run, since the runner refuses a fixture's name.
pub const RESERVED: [&str; 7] = [
    "on_turn",
    "board",
    "text",
    "json",
    "re",
    "weaver_board",
    "fake_harness",
];

/// **Python's builtins whose names an object could take**, the lower-case
/// ones, as the runner's Python 3.15 names them (`dir(builtins)`, section
/// 2.16). The loop contract's grammar forbids a few of them inside a
/// function and allows the rest, so any object may call them; an object
/// named after one would rebind it for every object in the one file, and
/// another object's call of the builtin would call the object instead.
/// `every_builtin_of_the_runners_python_is_reserved` holds this list to
/// the runner's own Python.
pub const BUILTINS: [&str; 77] = [
    "abs",
    "aiter",
    "all",
    "anext",
    "any",
    "ascii",
    "bin",
    "bool",
    "breakpoint",
    "bytearray",
    "bytes",
    "callable",
    "chr",
    "classmethod",
    "compile",
    "complex",
    "copyright",
    "credits",
    "delattr",
    "dict",
    "dir",
    "divmod",
    "enumerate",
    "eval",
    "exec",
    "exit",
    "filter",
    "float",
    "format",
    "frozendict",
    "frozenset",
    "getattr",
    "globals",
    "hasattr",
    "hash",
    "help",
    "hex",
    "id",
    "input",
    "int",
    "isinstance",
    "issubclass",
    "iter",
    "len",
    "license",
    "list",
    "locals",
    "map",
    "max",
    "memoryview",
    "min",
    "next",
    "object",
    "oct",
    "open",
    "ord",
    "pow",
    "print",
    "property",
    "quit",
    "range",
    "repr",
    "reversed",
    "round",
    "sentinel",
    "set",
    "setattr",
    "slice",
    "sorted",
    "staticmethod",
    "str",
    "sum",
    "super",
    "tuple",
    "type",
    "vars",
    "zip",
];

/// **An object's name**: its Python function's name and its draft's name,
/// a lower-case letter then lower-case letters, digits and `_`, at most
/// 64, never `test_` first, never one of [`RESERVED`] or [`BUILTINS`],
/// never a Python keyword. The schema checks the shape, `test_` and `on_turn`; this
/// checks the rest.
pub fn check_name(name: &str) -> Result<(), Refused> {
    let mut chars = name.chars();
    let shaped = name.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !shaped {
        return refused(
            "The name is not a lower-case letter then lower-case letters, digits and _, at most 64.",
        );
    }
    if name.starts_with("test_") {
        return refused("The name begins with test_, which names a test.");
    }
    if RESERVED.contains(&name) {
        return refused(format!(
            "The name {name} is the assembled file's or its test runner's own."
        ));
    }
    if BUILTINS.contains(&name) {
        return refused(format!(
            "The name {name} is a Python builtin, which the assembled file would hide from every object."
        ));
    }
    if KEYWORDS.contains(&name) {
        return refused("The name is a Python keyword.");
    }
    Ok(())
}

/// **The fixed pieces' words** (CodeRabbit on #384, rounds 1 and 5), each
/// a word the board or a wire reads as a fixed piece, so a step of one of
/// these names would mean two things: a wire's end naming `state` or `tee`
/// is that fixed piece, and one naming `spu` or `harness` is refused; an
/// object's card end naming `gate`, `decoder` or `trace`, the card's older
/// words, is drawn to the gate, the decoder's port and state, so a card
/// whose end its wires take from a step of one of those names would meet
/// the fixed piece and not the step. The gate's two ends as a wire writes
/// them, `turn-in` and `turn-ends`, and the SPU's ports, `spu.decoder` and
/// its siblings, fit no step's name by [`check_name`], so need no word
/// here.
pub const FIXED_PIECE_WORDS: [&str; 7] =
    ["state", "tee", "spu", "harness", "gate", "decoder", "trace"];

/// **A step's name as a save writes it**, a drawn card's, an object's or a
/// proposal's step: an object's name by [`check_name`], and never one of
/// [`FIXED_PIECE_WORDS`]. A step saved under one before this rule stays
/// in the record: it may still be moved, removed and assembled, which
/// check its name by [`check_name`] alone, and its Contract card and
/// Claude Code's work list name it as a difference
/// (`loop_diagram::asks_against_wires`).
pub fn check_step_name(name: &str) -> Result<(), Refused> {
    check_name(name)?;
    if FIXED_PIECE_WORDS.contains(&name) {
        return refused(fixed_piece_name(name));
    }
    Ok(())
}

/// **What a draft's card lacks**, each said (CodeRabbit on #384, round 3).
pub const LACKS_START: &str =
    "Its start: From is empty and no flow wire of the drawing runs into it; write it in From.";
pub const LACKS_END: &str =
    "Its end: To is empty and no flow wire of the drawing runs out of it; write it in To.";
pub const LACKS_LEG: &str = "A leg: write at least one in Its legs.";

/// **Whether a draft's card takes the drafts' save** (CodeRabbit on
/// #384, rounds 3 and 4; Spec 6.3), its empty ends already taken from its
/// wires: the name by a step's rule first, then every part it lacks said
/// together, then the whole card checked as an object's, [`CARD_MOST`]
/// among it, so a card its wires make too long is refused as the person's
/// input and never reaches the save's hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftHeld {
    Takes,
    /// Its start, its end or a leg, each said.
    Lacks(Vec<&'static str>),
    /// The first rule it fails, said.
    Refused(String),
}

/// The draft's card read by [`DraftHeld`]'s order: `card` as the form or
/// the step's card writes it, `filled` with each end it leaves empty taken
/// from its wires. **An end taken from a step named for a fixed piece**
/// (CodeRabbit on #384, round 5), a step kept from before the rule that
/// refuses the name, is refused: the card would meet the fixed piece and
/// not the step. An end the card writes itself is its own, read as before.
pub fn draft_held(name: &str, card: &Card, filled: &Card) -> DraftHeld {
    if let Err(Refused(said)) = check_step_name(name) {
        return DraftHeld::Refused(said);
    }
    for (own, end, side) in [
        (&card.from, &filled.from, "start"),
        (&card.to, &filled.to, "end"),
    ] {
        if own.is_empty() && FIXED_PIECE_WORDS.contains(&end.as_str()) {
            return DraftHeld::Refused(wired_end_fixed(side, end));
        }
    }
    let card = filled;
    let lacks = card.draft_lacks();
    if !lacks.is_empty() {
        return DraftHeld::Lacks(lacks);
    }
    match card.check() {
        Ok(()) => DraftHeld::Takes,
        Err(Refused(said)) => DraftHeld::Refused(said),
    }
}

/// **What a draft is told where its wires would take an end from a step
/// named for a fixed piece** (CodeRabbit on #384, round 5).
pub fn wired_end_fixed(side: &str, step: &str) -> String {
    let field = if side == "start" { "From" } else { "To" };
    format!(
        "Its {side} would be the step {step}, whose name is a fixed piece's word, so the card would meet that piece and not the step; write its {side} in {field}, naming another step."
    )
}

/// **What a step named for a fixed piece is told**, at a save and as a
/// difference.
pub fn fixed_piece_name(name: &str) -> String {
    format!(
        "The name {name} is a fixed piece's word, so no step is named so; name the step otherwise."
    )
}

/// **The object's hash**: the SHA-256, lowercase hex, of the card's, the
/// Python's and the test's digests, each followed by a line feed, in that
/// order. The schema checks it.
pub fn object_sha256(card_sha256: &str, python_sha256: &str, test_sha256: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("{card_sha256}\n{python_sha256}\n{test_sha256}\n").as_bytes())
    )
}

/// **A save's audit action**: the object's name, its hash and the two
/// texts' byte counts, and never a text (Spec 2.13).
pub fn action(name: &str, sha256: &str, python: usize, test: usize) -> String {
    format!("object save {name} sha256 {sha256} python {python} bytes test {test} bytes")
}

/// **An object to save**, its texts already judged as a wire file's are
/// (Spec 6.3): stored with LF, UTF-8, no NUL and no lone carriage return.
#[derive(Debug, Clone)]
pub struct NewObject<'a> {
    pub name: &'a str,
    pub card: &'a Card,
    pub python: &'a str,
    pub test: &'a str,
    /// The digest of the fixed prompt the coding model ran under, where it
    /// is known.
    pub prompt_sha256: Option<&'a str>,
}

impl NewObject<'_> {
    /// **Every part checked**, and the card's text: the name, the card,
    /// the Python within [`WIRE_FILE_MOST`] and the test within
    /// [`TEST_MOST`], neither empty, and a prompt digest, where given,
    /// 64 lowercase hex.
    pub fn check(&self) -> Result<String, Refused> {
        check_step_name(self.name)?;
        let card = self.card.text()?;
        if self.python.is_empty() {
            return refused("The object's Python is empty.");
        }
        if self.python.len() > WIRE_FILE_MOST {
            return refused(format!(
                "The object's Python is longer than {WIRE_FILE_MOST} bytes, a wire file's bound."
            ));
        }
        if self.test.is_empty() {
            return refused("The object's test is empty.");
        }
        if self.test.len() > TEST_MOST {
            return refused(format!(
                "The object's test is longer than {TEST_MOST} bytes."
            ));
        }
        if let Some(p) = self.prompt_sha256
            && !(p.len() == 64
                && p.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        {
            return refused("The prompt's digest is not 64 lower-case hex digits.");
        }
        Ok(card)
    }

    /// The hash the saved row will hold.
    pub fn sha256(&self) -> Result<String, Refused> {
        let card = self.check()?;
        Ok(object_sha256(
            &digest(&card),
            &digest(self.python),
            &digest(self.test),
        ))
    }
}

/// **The Python and its legs read against each other**, by a static scan
/// (Spec 6.3; the Planner's rider of 2026-12-03): the Python defines the
/// object's function, `def <name>(board, text):` at a line's start, and
/// the asks it makes are the asks its legs name, no more and no fewer. An
/// ask is a call of the board's method of that name, `board.<ask>(`, or of
/// `board.ask("<ask>")` whose first argument is that one string literal
/// alone, whitespace allowed between the tokens as Python allows it, but
/// never `end`, which the board's `ask` refuses (the pass ends through
/// `board.end(`), and `board.turn(` makes two, `decode` and `end`, as
/// the board of versions 2 and 3 does;
/// a `board.ask(` whose first argument is anything else is refused, since
/// the scan cannot read it. The scan reads the text as written, comments and
/// strings included, so it is a check of the checkpoint's and not a parse:
/// a call written in a comment counts as made.
pub fn scan(name: &str, python: &str, card: &Card) -> Result<(), Refused> {
    let def = format!("def {name}(board, text):");
    if !python.lines().any(|line| line == def) {
        return refused(format!(
            "The Python does not define the object's function as {def} at a line's start."
        ));
    }
    let made = asks_of(python)?;
    let named: std::collections::BTreeSet<String> =
        card.legs.iter().map(|leg| leg.ask.clone()).collect();
    if let Some(ask) = made.difference(&named).next() {
        return refused(format!("The Python asks {ask}, which no leg names."));
    }
    if let Some(ask) = named.difference(&made).next() {
        return refused(format!(
            "A leg names the ask {ask}, which the Python never makes."
        ));
    }
    Ok(())
}

/// **Every way an object's code says otherwise than its drawn step**
/// (Spec 6.3, drawing against code): the symbol and each end the two cards
/// draw differently, then the scan's own findings of the object's Python
/// against the step's card, each one named, where [`scan`] stops at the
/// first. None where the code agrees with the drawing.
pub fn differences(name: &str, python: &str, coded: &Card, drawn: &Card) -> Vec<String> {
    let mut said = Vec::new();
    if coded.symbol != drawn.symbol {
        said.push(format!(
            "The step is drawn as a {} and coded as a {}.",
            drawn.symbol.word(),
            coded.symbol.word()
        ));
    }
    // **An end the step leaves empty is not compared**: the wires rule it.
    if !drawn.from.is_empty() && coded.from != drawn.from {
        said.push(format!(
            "The step is drawn from {} and coded from {}.",
            drawn.from, coded.from
        ));
    }
    if !drawn.to.is_empty() && coded.to != drawn.to {
        said.push(format!(
            "The step is drawn to {} and coded to {}.",
            drawn.to, coded.to
        ));
    }
    let def = format!("def {name}(board, text):");
    if !python.lines().any(|line| line == def) {
        said.push(format!(
            "The Python does not define the object's function as {def} at a line's start."
        ));
    }
    match asks_of(python) {
        Err(why) => said.push(why.0),
        // **A step with no leg drawn has no asks to hold its code to**: its
        // asks are not drawn yet, and Details says so.
        Ok(_) if drawn.legs.is_empty() => {}
        Ok(made) => {
            let named: std::collections::BTreeSet<String> =
                drawn.legs.iter().map(|leg| leg.ask.clone()).collect();
            for ask in made.difference(&named) {
                said.push(format!("The Python asks {ask}, which no drawn leg names."));
            }
            for ask in named.difference(&made) {
                said.push(format!(
                    "A drawn leg names the ask {ask}, which the Python never makes."
                ));
            }
        }
    }
    said
}

/// **The asks a Python file makes**, read as [`scan`] reads them: each
/// `board.ask("...")` of the contract's list, each ask called as the
/// board's own method, and `board.turn` as `decode` and `end`. Refused as
/// `scan` refuses: `end` asked through `board.ask`, an ask off the list, or
/// a first argument that is not one string literal alone.
pub fn asks_of(python: &str) -> Result<std::collections::BTreeSet<String>, Refused> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // Whitespace between tokens, a backslash's line continuation among it.
    let gap = |s: &str| -> usize {
        let mut i = 0;
        loop {
            let rest = &s[i..];
            let trimmed = rest.trim_start();
            i += rest.len() - trimmed.len();
            match trimmed.strip_prefix("\\\n") {
                Some(_) => i += 2,
                None => return i,
            }
        }
    };
    let mut made = std::collections::BTreeSet::new();
    let mut rest = python;
    while let Some(at) = rest.find("board") {
        let after = &rest[at + "board".len()..];
        // `board` inside another name, as `myboard` or `board_x`, is not
        // the board.
        let inside = rest[..at].chars().next_back().is_some_and(ident)
            || after.chars().next().is_some_and(ident);
        rest = after;
        if inside {
            continue;
        }
        let Some(dotted) = after[gap(after)..].strip_prefix('.') else {
            continue;
        };
        let named = &dotted[gap(dotted)..];
        let method: String = named.chars().take_while(|c| ident(*c)).collect();
        let tail = &named[method.len()..];
        let Some(args) = tail[gap(tail)..].strip_prefix('(') else {
            continue;
        };
        if method == "ask" {
            let args = &args[gap(args)..];
            let quoted = ['"', '\''].into_iter().find_map(|q| {
                let inner = args.strip_prefix(q)?;
                let end = inner.find(q)?;
                let next = &inner[end + 1..];
                // The literal alone: a call's close or its next argument
                // follows, never an operator or another string.
                next[gap(next)..]
                    .starts_with([')', ','])
                    .then(|| inner[..end].to_owned())
            });
            match quoted {
                // **`end` is no `board.ask`**: the board refuses it there,
                // since the pass ends through `board.end(reply)`, so an
                // object asking it so would refuse every pass.
                Some(ask) if ask == "end" => {
                    return refused(
                        "The Python calls board.ask with end, which the board refuses: a pass ends through board.end(reply) or board.turn.",
                    );
                }
                Some(ask) if ASKS.contains(&ask.as_str()) => {
                    made.insert(ask);
                }
                Some(ask) => {
                    return refused(format!(
                        "The Python asks {ask}, which is not in the loop contract's list."
                    ));
                }
                None => {
                    return refused(
                        "The Python calls board.ask with a first argument that is not one string literal alone, which the check cannot read.",
                    );
                }
            }
        } else if method == "turn" {
            // **The board's `turn` is a decode then an end** (versions 2 and
            // 3's `weaver_board.Board.turn`), so it makes both asks.
            made.insert("decode".to_owned());
            made.insert("end".to_owned());
        } else if ASKS.contains(&method.as_str()) {
            made.insert(method);
        }
    }
    Ok(made)
}

/// **A test as the runner answered it**, to record against a version.
#[derive(Debug, Clone)]
pub struct TestRun<'a> {
    /// `passed`, `failed` or `cut`.
    pub state: &'a str,
    pub exit: Option<i32>,
    pub millis: u64,
    pub python: &'a str,
    pub python_sha256: &'a str,
    pub test_sha256: &'a str,
}

/// **An object version's last test and its last pass**, as a page shows
/// them: each the end, the Python and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tested {
    pub state: String,
    pub python: String,
    pub at: DateTime<Utc>,
}

/// A stored version of an object, as a page reads it.
#[derive(Debug, Clone)]
pub struct LoopObject {
    pub object_id: String,
    pub name: String,
    pub version: i32,
    pub card: Card,
    pub card_sha256: String,
    pub python: String,
    pub python_sha256: String,
    pub test: String,
    pub test_sha256: String,
    pub prompt_sha256: Option<String>,
    pub sha256: String,
    /// The name of the person who saved it.
    pub saved_by: String,
    pub saved_at: DateTime<Utc>,
}

/// **An object's head without its texts**: what the Objects pane shows.
#[derive(Debug, Clone)]
pub struct ObjectCard {
    pub object_id: String,
    pub name: String,
    pub version: i32,
    pub card: Card,
    pub sha256: String,
}

/// **An object's head with its code and no test** (CodeRabbit on #370):
/// what Claude Code's note holds a step against, read without the test
/// bodies it never says.
#[derive(Clone, Debug)]
pub struct ObjectCode {
    pub object_id: String,
    pub name: String,
    pub version: i32,
    pub card: Card,
    pub sha256: String,
    pub python: String,
}

fn object_of(r: &sqlx::postgres::PgRow) -> anyhow::Result<LoopObject> {
    let card: String = r.get("card");
    Ok(LoopObject {
        object_id: r.get("object_id"),
        name: r.get("name"),
        version: r.get("version"),
        card: Card::parse(&card).map_err(|e| anyhow::anyhow!("a stored card: {e}"))?,
        card_sha256: r.get("card_sha256"),
        python: r.get("python"),
        python_sha256: r.get("python_sha256"),
        test: r.get("test"),
        test_sha256: r.get("test_sha256"),
        prompt_sha256: r.get("prompt_sha256"),
        sha256: r.get("sha256"),
        saved_by: r.get("saved_by"),
        saved_at: r.get("saved_at"),
    })
}

impl Store {
    /// **A save's first record**, written before the save (Spec 2.13): the
    /// person by their session, the target the version's `ob-` identity
    /// minted for it, the action [`action`]'s, so the record holds the
    /// object's name, its hash and its texts' byte counts and never a text.
    /// The object is checked first; a refusal is an error, since the
    /// surface checks before it writes.
    pub async fn object_save_first(
        &self,
        person: &str,
        object_id: &str,
        object: &NewObject<'_>,
    ) -> anyhow::Result<String> {
        let sha256 = object.sha256().map_err(|e| anyhow::anyhow!("{e}"))?;
        let said = action(object.name, &sha256, object.python.len(), object.test.len());
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, Target::Object(object_id), &said)
            .await
    }

    /// **The agent's objects at their heads**, each object's latest
    /// version, by name.
    pub async fn object_heads(&self, agent: &AgentId) -> anyhow::Result<Vec<LoopObject>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (o.name) o.object_id, o.name, o.version, o.card, o.card_sha256, o.python, \
             o.python_sha256, o.test, o.test_sha256, o.prompt_sha256, o.sha256, \
             p.name AS saved_by, o.saved_at \
             FROM loop_object o JOIN person p ON p.person_id = o.saved_by \
             WHERE o.agent_id = $1 ORDER BY o.name, o.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(object_of).collect()
    }

    /// **The agent's objects at their heads, their cards alone**: each
    /// object's latest version by name, as [`Store::object_heads`] reads
    /// them, without its Python or test, for the Objects pane, which shows
    /// neither.
    pub async fn object_head_cards(&self, agent: &AgentId) -> anyhow::Result<Vec<ObjectCard>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (o.name) o.object_id, o.name, o.version, o.card, o.sha256 \
             FROM loop_object o WHERE o.agent_id = $1 ORDER BY o.name, o.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let card: String = r.get("card");
                Ok(ObjectCard {
                    object_id: r.get("object_id"),
                    name: r.get("name"),
                    version: r.get("version"),
                    card: Card::parse(&card).map_err(|e| anyhow::anyhow!("a stored card: {e}"))?,
                    sha256: r.get("sha256"),
                })
            })
            .collect()
    }

    /// **Every object at its head with its code**, by name, in one read
    /// and without its test: Claude Code's note builds its work list and
    /// its objects from this one snapshot.
    pub async fn object_head_codes(&self, agent: &AgentId) -> anyhow::Result<Vec<ObjectCode>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (o.name) o.object_id, o.name, o.version, o.card, o.sha256, o.python \
             FROM loop_object o WHERE o.agent_id = $1 ORDER BY o.name, o.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let card: String = r.get("card");
                Ok(ObjectCode {
                    object_id: r.get("object_id"),
                    name: r.get("name"),
                    version: r.get("version"),
                    card: Card::parse(&card).map_err(|e| anyhow::anyhow!("a stored card: {e}"))?,
                    sha256: r.get("sha256"),
                    python: r.get("python"),
                })
            })
            .collect()
    }

    /// **One version of the agent's objects**, by its `ob-` identity, or
    /// none where the agent saved none of that identity.
    pub async fn object_version(
        &self,
        agent: &AgentId,
        object_id: &str,
    ) -> anyhow::Result<Option<LoopObject>> {
        let row = sqlx::query(
            "SELECT o.object_id, o.name, o.version, o.card, o.card_sha256, o.python, \
             o.python_sha256, o.test, o.test_sha256, o.prompt_sha256, o.sha256, \
             p.name AS saved_by, o.saved_at \
             FROM loop_object o JOIN person p ON p.person_id = o.saved_by \
             WHERE o.agent_id = $1 AND o.object_id = $2",
        )
        .bind(agent.as_str())
        .bind(object_id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(object_of).transpose()
    }

    /// **A test of a version recorded** (migration `0047`), under the
    /// `test` ask that ran it: only where the two files the runner ran are
    /// the version's own, which the trigger checks again. Answers whether a
    /// row was written; a test of other bytes writes none.
    pub async fn record_object_test(
        &self,
        ask_id: &str,
        agent: &AgentId,
        object: &LoopObject,
        person: &str,
        run: &TestRun<'_>,
    ) -> anyhow::Result<bool> {
        if run.python_sha256 != object.python_sha256 || run.test_sha256 != object.test_sha256 {
            return Ok(false);
        }
        let millis = i64::try_from(run.millis).unwrap_or(i64::MAX);
        sqlx::query(
            "INSERT INTO loop_object_test (ask_id, object_id, agent_id, state, exit, millis, \
             python, python_sha256, test_sha256, tested_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(ask_id)
        .bind(&object.object_id)
        .bind(agent.as_str())
        .bind(run.state)
        .bind(run.exit)
        .bind(millis)
        .bind(run.python)
        .bind(run.python_sha256)
        .bind(run.test_sha256)
        .bind(person)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    /// **A version's last test, and its last pass**, each none where none
    /// is recorded. A version whose last pass is none is not assembled
    /// (Spec 6.3). **Both are read in one statement**, so from one
    /// snapshot: a pass committed between two reads cannot be the last pass
    /// while the last test is none.
    pub async fn object_tested(
        &self,
        object_id: &str,
    ) -> anyhow::Result<(Option<Tested>, Option<Tested>)> {
        let rows = sqlx::query(
            "(SELECT 'last' AS which, state, python, tested_at FROM loop_object_test \
              WHERE object_id = $1 ORDER BY tested_at DESC, ask_id DESC LIMIT 1) \
             UNION ALL \
             (SELECT 'passed' AS which, state, python, tested_at FROM loop_object_test \
              WHERE object_id = $1 AND state = 'passed' \
              ORDER BY tested_at DESC, ask_id DESC LIMIT 1)",
        )
        .bind(object_id)
        .fetch_all(&self.pool)
        .await?;
        let mut last = None;
        let mut passed = None;
        for r in rows {
            let read = Tested {
                state: r.get("state"),
                python: r.get("python"),
                at: r.get("tested_at"),
            };
            match r.get::<String, _>("which").as_str() {
                "last" => last = Some(read),
                _ => passed = Some(read),
            }
        }
        Ok((last, passed))
    }

    /// **The version of a name whose test last passed** (Spec 6.3,
    /// Details; the operator's walk 3 of 2026-12-08): among the agent's
    /// versions of `name`, the one with the latest passed test, by the
    /// test's time and then its ask, as [`Store::object_tested`] orders a
    /// version's tests; none where no version of the name has passed.
    pub async fn object_last_passed(
        &self,
        agent: &AgentId,
        name: &str,
    ) -> anyhow::Result<Option<LoopObject>> {
        let row = sqlx::query(
            "SELECT o.object_id, o.name, o.version, o.card, o.card_sha256, o.python, \
             o.python_sha256, o.test, o.test_sha256, o.prompt_sha256, o.sha256, \
             p.name AS saved_by, o.saved_at \
             FROM loop_object o JOIN person p ON p.person_id = o.saved_by \
             JOIN loop_object_test t ON t.object_id = o.object_id AND t.state = 'passed' \
             WHERE o.agent_id = $1 AND o.name = $2 \
             ORDER BY t.tested_at DESC, t.ask_id DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(object_of).transpose()
    }

    /// **A person's save of an object** at the version of it they read (0
    /// for a new name): in one transaction under the identity exclusion
    /// held shared, the session and the `operator` grant re-checked, then
    /// the version inserted at that object's head plus one only where its
    /// head is still the one read, as a loop's save is. The object is
    /// checked first ([`NewObject::check`]); a refusal there is an error,
    /// since the surface checks before it writes the first record.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_object(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        read: i32,
        object_id: &str,
        object: &NewObject<'_>,
        first: &str,
    ) -> anyhow::Result<Saved> {
        let card = object.check().map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut tx = crate::store::access::shared_hold(self).await?;
        let operator: bool = if session_stands(&mut tx, session_id, person).await? {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
                 AND role = 'operator' AND revoked_at IS NULL)",
            )
            .bind(person)
            .bind(agent.as_str())
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if !operator {
            tx.rollback().await?;
            return Ok(Saved::AuthorityGone);
        }
        // **A version read at the integer's top is stale**, as a loop's is.
        let Some(next) = read.checked_add(1) else {
            tx.rollback().await?;
            return Ok(Saved::Stale);
        };
        let (card_sha256, python_sha256, test_sha256) =
            (digest(&card), digest(object.python), digest(object.test));
        let sha256 = object_sha256(&card_sha256, &python_sha256, &test_sha256);
        let version: Option<i32> = sqlx::query_scalar(
            "INSERT INTO loop_object (object_id, agent_id, name, version, card, card_sha256, \
             python, python_sha256, test, test_sha256, prompt_sha256, sha256, saved_by) \
             SELECT $1, $2, $3, $14, $5, $6, $7, $8, $9, $10, $11, $12, $13 \
             WHERE coalesce((SELECT max(version) FROM loop_object \
                             WHERE agent_id = $2 AND name = $3), 0) = $4 \
             ON CONFLICT (agent_id, name, version) DO NOTHING RETURNING version",
        )
        .bind(object_id)
        .bind(agent.as_str())
        .bind(object.name)
        .bind(read)
        .bind(&card)
        .bind(&card_sha256)
        .bind(object.python)
        .bind(&python_sha256)
        .bind(object.test)
        .bind(&test_sha256)
        .bind(object.prompt_sha256)
        .bind(&sha256)
        .bind(person)
        .bind(next)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(version) = version else {
            tx.rollback().await?;
            return Ok(Saved::Stale);
        };
        commit_with_outcome(tx, "object save", self, first).await?;
        Ok(Saved::Done { version })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leg(verb: &str, noun: &str, ask: &str) -> Leg {
        Leg {
            when: "always".into(),
            verb: verb.into(),
            noun: noun.into(),
            ask: ask.into(),
            keeps: "none".into(),
        }
    }

    /// The card of `board.turn(...)`: a decode, then the end.
    fn turn_card() -> Card {
        Card {
            symbol: Symbol::Process,
            from: "gate".into(),
            to: "decoder".into(),
            legs: vec![leg("put", "turn", "decode"), leg("end", "pass", "end")],
        }
    }

    /// **A step's card stands on its symbol alone** (the Planner's headless
    /// drive of 2026-12-08): no ends and no legs pass a step's check and
    /// read back as written, never an object's check; an end that is
    /// written is still a field; and code held against such a step is not
    /// compared on what the step leaves open, its ends and its asks.
    ///
    /// Perturbations: compare a coded end against an empty drawn end, and
    /// the bare step names a difference; compare asks against a step with no
    /// legs, and it names the Python's asks.
    #[test]
    fn a_steps_card_stands_on_its_symbol_alone() {
        let bare = Card {
            symbol: Symbol::Decision,
            from: String::new(),
            to: String::new(),
            legs: Vec::new(),
        };
        assert!(bare.check().is_err(), "no object's card");
        let text = bare.step_text().expect("a step's card");
        assert_eq!(text, "symbol decision\nfrom \nto \n");
        assert_eq!(Card::parse(&text).unwrap(), bare);
        let spaced = Card {
            from: " gate".into(),
            ..bare.clone()
        };
        assert!(spaced.check_step().is_err(), "a written end is a field");

        let python = "def put_turn(board, text):\n    reply = board.ask(\"decode\", text)\n    board.end(reply)\n";
        let coded = turn_card();
        let drawn = Card {
            symbol: Symbol::Process,
            ..bare.clone()
        };
        assert_eq!(
            differences("put_turn", python, &coded, &drawn),
            Vec::<String>::new()
        );
        let other = Card {
            symbol: Symbol::Decision,
            ..drawn.clone()
        };
        assert_eq!(differences("put_turn", python, &coded, &other).len(), 1);
    }

    /// **A card has one spelling, and reads back as it was written.**
    #[test]
    fn a_card_reads_back_as_written() {
        let card = turn_card();
        let text = card.text().unwrap();
        assert_eq!(
            text,
            "symbol process\nfrom gate\nto decoder\nleg always\tput\tturn\tdecode\tnone\nleg always\tend\tpass\tend\tnone\n"
        );
        assert_eq!(Card::parse(&text).unwrap(), card);
        assert!(card.reaches_end());
        assert_eq!(card.contract_version(), 2);
    }

    /// **A card written for version 1 reads back, and is never written
    /// again**: a stored card naming `turn` or `turn_context` parses, says
    /// version 1, and reaches no `end`; a new card naming either is refused
    /// as outside the list (the Planner's answer of 2026-12-03).
    ///
    /// Perturbation: take [`ASKS_VERSION_1`] at [`Card::check`] too, and a
    /// new card naming `turn` is saved.
    #[test]
    fn a_version_1_card_reads_back_and_is_never_written() {
        for ask in ASKS_VERSION_1 {
            let text = format!(
                "symbol process\nfrom gate\nto decoder\nleg always\tput\tturn\t{ask}\tnone\n"
            );
            let card = Card::parse(&text).unwrap();
            assert_eq!(card.contract_version(), 1, "{ask}");
            assert!(!card.reaches_end(), "{ask}");
            assert!(
                card.text()
                    .unwrap_err()
                    .0
                    .starts_with("Leg 1's ask is not in"),
                "{ask}"
            );
        }
    }

    /// **Any text the card's writer would not write is refused**: no last
    /// line feed, a CRLF, a doubled space, a sixth member, a line out of
    /// place, an ask outside the contract's list, an unknown symbol. A card
    /// with no leg reads back, a step's (`a_steps_card_stands_on_its_symbol_alone`).
    #[test]
    fn a_card_not_in_its_one_spelling_is_refused() {
        let good = turn_card().text().unwrap();
        for bad in [
            good.trim_end().to_owned(),
            good.replace('\n', "\r\n"),
            good.replace("from gate", "from  gate"),
            good.replace("\tnone\n", "\tnone\tmore\n"),
            good.replace("symbol process\nfrom gate\n", "from gate\nsymbol process\n"),
            good.replace("\tdecode\tnone", "\tsend\tnone"),
            good.replace("process", "fork"),
        ] {
            assert!(Card::parse(&bad).is_err(), "{bad:?}");
        }
    }

    /// **A card naming `write` or `read` is written for version 3** of the
    /// loop contract, a card naming a version 1 ask for version 1 whatever
    /// else it names, and any other for version 2; each of the two is in
    /// the closed list, so a card naming it is written.
    ///
    /// Perturbation: drop version 3's asks from the version's reading, and
    /// a card naming `read` reads as version 2.
    #[test]
    fn a_card_naming_write_or_read_is_version_3() {
        assert_eq!(turn_card().contract_version(), 2);
        for ask in ASKS_VERSION_3 {
            assert!(ASKS.contains(ask), "{ask}");
            let mut c = turn_card();
            c.legs[0].ask = (*ask).into();
            assert!(c.text().is_ok(), "{ask}");
            assert_eq!(c.contract_version(), 3, "{ask}");
            c.legs[0].ask = "turn_context".into();
            c.legs.push(Leg {
                ask: (*ask).into(),
                ..c.legs[0].clone()
            });
            assert_eq!(c.contract_version(), 1, "{ask}");
        }
    }

    /// **A card's parts are checked**: an empty field, a control
    /// character, an ask outside the list, no leg, too many legs.
    #[test]
    fn a_cards_parts_are_checked() {
        let mut c = turn_card();
        c.legs[0].verb = String::new();
        assert!(c.text().is_err());
        let mut c = turn_card();
        c.legs[0].keeps = "the\ttext".into();
        assert!(c.text().is_err());
        let mut c = turn_card();
        c.legs[0].ask = "send".into();
        assert_eq!(
            c.text().unwrap_err().0,
            "Leg 1's ask is not in the loop contract's list: seated, first_turn, fullness, \
             flush, recall, shape, decode, write, read, end."
        );
        let mut c = turn_card();
        c.legs.clear();
        assert!(c.text().is_err());
        let mut c = turn_card();
        c.legs = vec![c.legs[0].clone(); LEGS_MOST + 1];
        assert!(c.text().is_err());
        let mut c = turn_card();
        c.legs[1].ask = "fullness".into();
        assert!(!c.reaches_end());
    }

    /// **A written card's legs hold no `|`, and a stored one reads back
    /// whatever it holds** (the review of 2026-12-04): the forms that show
    /// a card's legs split them on it, so every card written can be saved
    /// again from its form as it stands.
    ///
    /// Perturbation: drop the check, and a keeps entry holding `|` is
    /// written.
    #[test]
    fn a_written_cards_legs_hold_no_bar() {
        for member in 0..4 {
            let mut c = turn_card();
            let leg = &mut c.legs[0];
            let field = [&mut leg.when, &mut leg.verb, &mut leg.noun, &mut leg.keeps]
                .into_iter()
                .nth(member)
                .unwrap();
            field.push_str(" | more");
            assert_eq!(
                c.text().unwrap_err().0,
                "Leg 1 holds a |, which splits a leg's members in its form.",
                "member {member}"
            );
            let stored = c.write();
            assert_eq!(Card::parse(&stored).unwrap(), c, "member {member}");
        }
    }

    /// **An object's name is its function's**: the drafts' shape, never
    /// `test_` first, never a reserved name, never a keyword. The reserved
    /// names hold every fixture module the test runner refuses.
    ///
    /// Perturbation: drop the reserved names, and an object named `board`
    /// or `json` passes; drop the builtins, and an object named `len`
    /// passes.
    #[test]
    fn an_objects_name_is_checked() {
        for good in ["put_turn", "w_01", "a"] {
            assert_eq!(check_name(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "Put",
            "1st",
            "put-turn",
            "test_put",
            "on_turn",
            "board",
            "text",
            "json",
            "re",
            "weaver_board",
            "fake_harness",
            "len",
            "print",
            "sentinel",
            "if",
            "match",
            &"a".repeat(65),
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        for module in crate::claude::tester::FIXTURE_MODULES {
            assert!(RESERVED.contains(&module), "{module}");
        }
    }

    /// **A step is never named for a fixed piece** (CodeRabbit on #384): a
    /// save of a drawn card, an object or a proposal's step named `state`,
    /// `tee`, `spu` or `harness` is refused with its sentence, while the
    /// name by an object's rule, which a move, a removal and an assembly
    /// check, still admits it, so a step saved under one before stays in
    /// reach to move, remove and rename; and it is named as a difference
    /// against its wires.
    ///
    /// Perturbations: drop the fixed words from the step's rule, and a
    /// drawn card named `state` is checked; name no difference, and the
    /// step named `tee` agrees with its wires.
    #[test]
    fn a_step_is_never_named_for_a_fixed_piece() {
        for word in FIXED_PIECE_WORDS {
            assert_eq!(check_name(word), Ok(()), "{word} by an object's rule");
            assert_eq!(
                check_step_name(word),
                Err(Refused(fixed_piece_name(word))),
                "{word}"
            );
            let card = Card {
                symbol: Symbol::Process,
                from: "gate".to_owned(),
                to: "gate".to_owned(),
                legs: Vec::new(),
            };
            assert!(
                crate::store::loop_sketch::checked(word, &card).is_err(),
                "{word}"
            );
            assert_eq!(
                crate::store::loop_diagram::asks_against_wires(word, &[], &[]),
                vec![fixed_piece_name(word)],
                "{word}"
            );
        }
        // **The gate's two ends and the SPU's ports** fit no step's name
        // by their shape (CodeRabbit on #384, round 5).
        for word in ["turn-in", "turn-ends", "spu.decoder", "spu.adapter"] {
            assert!(check_name(word).is_err(), "{word}");
            assert!(check_step_name(word).is_err(), "{word}");
        }
        assert_eq!(check_step_name("keep_state"), Ok(()));
        assert_eq!(check_step_name("gate_keeper"), Ok(()));
        assert!(crate::store::loop_diagram::asks_against_wires("keep_state", &[], &[]).is_empty());
    }

    /// **The object's hash covers every part**: a change to a leg's keeps
    /// entry alone, to the Python alone or to the test alone changes it.
    #[test]
    fn the_objects_hash_covers_every_part() {
        let card = turn_card();
        let new = |card: &Card, python: &str, test: &str| {
            NewObject {
                name: "put_turn",
                card,
                python,
                test,
                prompt_sha256: None,
            }
            .sha256()
            .unwrap()
        };
        let base = new(&card, "def put_turn(board, text):\n    pass\n", "# t\n");
        let mut kept = card.clone();
        kept.legs[0].keeps = "the text".into();
        assert_ne!(
            base,
            new(&kept, "def put_turn(board, text):\n    pass\n", "# t\n")
        );
        assert_ne!(
            base,
            new(&card, "def put_turn(board, text):\n    return\n", "# t\n")
        );
        assert_ne!(
            base,
            new(&card, "def put_turn(board, text):\n    pass\n", "# u\n")
        );
        assert_eq!(
            base,
            new(&card, "def put_turn(board, text):\n    pass\n", "# t\n")
        );
    }

    /// **The Python and its legs are read against each other** (the
    /// Planner's rider of 2026-12-03): the function defined at a line's
    /// start, every ask the Python makes named by a leg and every leg's ask
    /// made, through a board method or `board.ask` with a literal name.
    ///
    /// Perturbation: drop the check of the legs' asks the Python never
    /// makes, and a card naming `fullness` beside a Python asking only the
    /// turn passes; take `end` through `board.ask` as any listed ask, and a
    /// Python whose pass the board would refuse passes.
    #[test]
    fn the_python_and_its_legs_are_read_against_each_other() {
        let turn = turn_card();
        let mut both = turn_card();
        both.legs.insert(0, leg("read", "room", "fullness"));
        let def = "def put_turn(board, text):\n";
        let ok = |python: &str, card: &Card| scan("put_turn", python, card);
        assert!(ok(&format!("{def}    board.turn([])\n"), &turn).is_ok());
        assert!(
            ok(
                &format!("{def}    board.wait(board.ask('fullness'))\n    board.turn([])\n"),
                &both
            )
            .is_ok()
        );
        assert!(
            ok(
                &format!("{def}    myboard.fullness()\n    board.turn([])\n"),
                &turn
            )
            .is_ok(),
            "another name ending in board is not the board"
        );
        assert!(
            ok(
                &format!("{def}    board.ended\n    board.turn([])\n"),
                &turn
            )
            .is_ok(),
            "a property read is no ask"
        );
        assert!(
            ok(
                &format!("{def}    board .ask( 'decode' , delta=[])\n    board.end()\n"),
                &turn
            )
            .is_ok(),
            "whitespace between the tokens, the literal alone"
        );
        assert!(
            ok(
                &format!("{def}    board.decode([])\n    board.end(None)\n"),
                &turn
            )
            .is_ok(),
            "a decode and an end made apart are the turn's two asks"
        );
        assert!(
            ok(
                &format!("{def}    board_x.fullness()\n    board.turn([])\n"),
                &turn
            )
            .is_ok(),
            "a name beginning with board is not the board"
        );
        for (python, card, why) in [
            (
                "def other(board, text):\n    board.turn([])\n",
                &turn,
                "the function",
            ),
            (
                "    def put_turn(board, text):\n        board.turn([])\n",
                &turn,
                "at a line's start",
            ),
            (
                &*format!("{def}    board.fullness()\n    board.turn([])\n"),
                &turn,
                "an ask no leg names",
            ),
            (
                &*format!("{def}    board.turn([])\n"),
                &both,
                "a leg's ask never made",
            ),
            (
                &*format!("{def}    board.ask(name)\n    board.turn([])\n"),
                &turn,
                "a name the scan cannot read",
            ),
            (
                &*format!("{def}    board.ask(\"send\")\n    board.turn([])\n"),
                &turn,
                "an ask not in the list",
            ),
            (
                &*format!("{def}    board .fullness()\n    board.turn([])\n"),
                &turn,
                "an ask no leg names, a space before the dot",
            ),
            (
                &*format!("{def}    board. fullness ()\n    board.turn([])\n"),
                &turn,
                "an ask no leg names, spaces after the dot",
            ),
            (
                &*format!("{def}    board.ask('decode' if text else 'seated')\n"),
                &turn,
                "a first argument that only begins with a literal",
            ),
            (
                &*format!("{def}    board.ask('dec' 'ode')\n"),
                &turn,
                "two literals joined",
            ),
            (
                &*format!("{def}    board.decode([])\n    board.ask(\"end\", reply=None)\n"),
                &turn,
                "end through board.ask, which the board refuses",
            ),
            (
                &*format!("{def}    board.decode([])\n    board.ask('end')\n"),
                &turn,
                "end through board.ask, alone",
            ),
        ] {
            assert!(scan("put_turn", python, card).is_err(), "{why}");
        }
        // **`board.turn` makes both asks**: a card naming the decode alone,
        // or the end alone, is refused beside it.
        for missing in ["decode", "end"] {
            let mut one = turn_card();
            one.legs.retain(|l| l.ask != missing);
            assert!(
                scan("put_turn", &format!("{def}    board.turn([])\n"), &one).is_err(),
                "{missing}"
            );
        }
    }
}
