//! conforms: web-the-analysis-tab-shows-what-the-program-says
//!
//! **One turn, as the Analysis tab draws it** (Spec 6.7): read from the one
//! `exchange` that the analysis program answers, member by member as
//! `weaver-analysis-web-contract` sections 2.5 and 2.8 name them. Whether a
//! row stood before the model, how unsure it was and why a turn takes no
//! mark are the program's to say, and nothing here works any of it out. A
//! member that is absent is not said, and a word that this page does not
//! know is shown as it stands.
//!
//! Every string of a turn is a person's or the model's, so no type that
//! holds one derives `Debug`, and each goes through [`plain`].

use std::borrow::Cow;
use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

use super::unshown::plain;
use crate::conversations::Ran;
use crate::past_talk;
use crate::row_change::{self, Came, RowChange};

/// The most rows of one search a page draws.
const FOUND_MOST: usize = 20;
/// The most characters of one row's words, or of one argument.
const WORDS_MOST: usize = 2_000;

/// The `run` line's members that the tab reads.
#[derive(Deserialize)]
pub(super) struct RunLine {
    #[serde(default)]
    prompt: Vec<Prompt>,
    /// The runs to hand over for the words that `prompt` lacks.
    #[serde(default)]
    pub runs_not_held: Vec<String>,
}

#[derive(Deserialize)]
struct Prompt {
    text: Option<String>,
}

impl RunLine {
    /// **The standing instructions**, each text, and whether one of them is
    /// named with no words.
    pub fn instructions(&self) -> Standing {
        let texts = self.prompt.iter().filter_map(|p| p.text.as_deref());
        let lacks = self.prompt.iter().any(|p| p.text.is_none()) || !self.runs_not_held.is_empty();
        Standing {
            texts: texts.map(plain).collect(),
            missing: lacks.then(|| MISSING.to_owned()),
        }
    }
}

/// What a conversation opened under.
#[derive(Default)]
pub(super) struct Standing {
    pub texts: Vec<String>,
    /// Why some of their words are not here.
    pub missing: Option<String>,
}

/// Where the turn may be the sum-up at an unload, which ends so, or not.
const NONE: &str = "No answer was given, and the trace does not say why.";
/// The answer is named, and its words are not there.
const WORDLESS: &str = "The trace does not hold the words of this answer.";
const MISSING: &str = "The trace that Weaver Web keeps does not hold all of their words.";

/// An `exchange` line's members that the tab reads.
#[derive(Deserialize)]
pub(super) struct Exchange {
    pub run: String,
    pub turn: String,
    turn_kind: Option<String>,
    /// The name that came with the message, which the agent did not check.
    person: Option<String>,
    /// The program that sent it and whose it is, by Weaver Web's record.
    #[serde(skip)]
    pub program: Option<String>,
    pub started_wall_ms: Option<i64>,
    closed_wall_ms: Option<i64>,
    #[serde(rename = "loop")]
    of_loop: Option<String>,
    request: Option<String>,
    close: Option<String>,
    reason: Option<String>,
    capped: Option<u64>,
    state_short: Option<String>,
    answer: Option<Said>,
    #[serde(default)]
    steps: Vec<Value>,
    unsure: Option<Unsure>,
    no_unsure: Option<Why>,
    no_mark: Option<Why>,
    reply_end: Option<ReplyEnd>,
}

#[derive(Deserialize)]
struct Said {
    by: Option<String>,
    text: Option<String>,
    /// The sequence of the output that is the answer.
    output: Option<String>,
    #[serde(default)]
    text_unmatched: bool,
}

/// A fixed word, which the tab does not need, and the sentence beside it.
#[derive(Deserialize)]
struct Why {
    words: String,
}

#[derive(Deserialize)]
struct ReplyEnd {
    end: Option<String>,
}

#[derive(Deserialize)]
struct Unsure {
    words: String,
    note: Option<String>,
    #[serde(default)]
    generations: Vec<Generation>,
}

#[derive(Deserialize)]
struct Generation {
    output: Option<String>,
    pieces: Option<u64>,
    written: Option<Vec<Part>>,
    no_written: Option<Why>,
}

/// A part of what the model wrote, as the program cut it.
#[derive(Deserialize)]
pub(super) struct Part {
    pub text: String,
    #[serde(default)]
    pub unsure: bool,
}

impl Exchange {
    /// **What the list calls the turn**: the first line that was typed.
    pub fn label(&self) -> String {
        let typed = self.request.as_deref().map(plain);
        let first = typed
            .iter()
            .flat_map(|t| t.lines())
            .map(str::trim)
            .find(|line| !line.is_empty());
        match (self.turn_kind.as_deref(), first) {
            (Some("wind_down"), _) => "The sum-up as the agent was unloaded".to_owned(),
            (_, Some(line)) => cut(line, 200),
            (_, None) if typed.is_some() => "Nothing was typed".to_owned(),
            (_, None) => "The trace does not hold what was typed".to_owned(),
        }
    }

    /// **The message as a person typed it**, or none where nobody did or the
    /// trace does not hold it.
    pub fn typed(&self) -> Option<&str> {
        let request = self.request.as_deref();
        request.filter(|_| self.turn_kind.is_none())
    }

    /// Whether its end is in the trace.
    pub fn is_over(&self) -> bool {
        self.close.is_some()
    }

    /// How it ended, in a word or two, where that was not normal.
    pub fn ended_so(&self) -> Option<String> {
        match (self.close.as_deref(), &self.no_mark) {
            (Some("clean"), None) => None,
            (Some("stopped"), _) => Some("Stopped".to_owned()),
            (Some("clean"), Some(_)) => Some("A part is missing".to_owned()),
            (Some(other), _) => Some(format!("Ended: {}", plain(other))),
            (None, _) => Some("No end".to_owned()),
        }
    }

    /// The turn as it is drawn.
    /// The turn as it is drawn, for a person who `operates` the agent or who may
    /// only read it.
    pub fn view(self, ran: Ran, operates: bool) -> TurnView {
        let ran = self.ran(ran);
        let took = self.took();
        // Without the words that were typed, those of the message that the
        // agent made of them, and that is said.
        let asked = self.request.as_deref().map(plain);
        let made = || self.steps.iter().find_map(message);
        let (asked, typed, of_agent) = match asked {
            Some(asked) if self.program.is_some() => (Some(asked), "sent this", ""),
            Some(asked) => (Some(asked), "typed", ""),
            None => match made() {
                Some(made) => (
                    Some(made),
                    "sent a message, and the agent gave the model this:",
                    ". The agent gave the model this:",
                ),
                None => (None, "sent something that the trace does not hold", ""),
            },
        };
        let by = self.program.as_deref().or(self.person.as_deref());
        let asked_by = match (self.turn_kind.as_deref(), by) {
            (None, None) => format!("A person {typed}"),
            (None, Some(name)) => format!("{} {typed}", plain(name)),
            (Some("wind_down"), _) => "The system asked, as the agent was unloaded".to_owned(),
            (Some("unsettled"), _) => format!("The trace does not say who asked{of_agent}"),
            (Some(other), _) => format!("Asked by: {}{of_agent}", plain(other)),
        };
        let mut notes = Vec::new();
        let (answer, own) = self.answered(&mut notes);
        self.notes(&mut notes);
        let output = self.answer.as_ref().and_then(|a| a.output.as_deref());
        let (before, after) = self.steps.split_at(answered_at(&self.steps, output));
        // A row stands before its ask, and the answer may stand between them.
        let rows = rows(&self.steps);
        let did = |steps| did(steps, output, &rows, operates);
        let (did, then) = (did(before), did(after));
        let mut sure = sure(self.unsure, self.no_unsure, output, answer.as_deref());
        let whole = |text: String| {
            vec![Part {
                text: plain(&text),
                unsure: false,
            }]
        };
        TurnView {
            ran,
            asked_by,
            asked,
            did,
            then,
            answer: sure.answer.take().or(answer.map(whole)),
            own,
            notes,
            took,
            added: self.steps.iter().filter_map(rendered).collect(),
            sure,
        }
    }

    fn ran(&self, ran: Ran) -> Option<String> {
        let facts = [
            ran.model.as_deref().map(plain),
            // The record keeps a number of 32 bits, spelled out as one of 64.
            ran.temperature.map(|t| format!("temperature {}", t as f32)),
            self.of_loop
                .as_deref()
                .map(|l| format!("loop {}", plain(l))),
        ];
        let facts: Vec<String> = facts.into_iter().flatten().collect();
        (!facts.is_empty()).then(|| facts.join(", "))
    }

    /// How long it took and how much the model wrote, each where it is known.
    fn took(&self) -> Option<String> {
        let ms = self.closed_wall_ms.zip(self.started_wall_ms);
        // A clock that was set back in between tells no time.
        let ms = ms.map(|(closed, started)| closed - started);
        let time = ms.filter(|ms| *ms >= 0).map(|ms| match (ms + 500) / 1000 {
            ..1 => "Less than a second".to_owned(),
            1 => "1 second".to_owned(),
            seconds => format!("{seconds} seconds"),
        });
        let each = self.unsure.iter().flat_map(|u| &u.generations);
        let tokens: Option<u64> = each.map(|g| g.pieces).sum();
        let tokens = tokens.filter(|n| *n > 0).map(|n| match n {
            1 => "1 token written".to_owned(),
            n => format!("{n} tokens written"),
        });
        let facts: Vec<String> = [time, tokens].into_iter().flatten().collect();
        (!facts.is_empty()).then(|| facts.join(", "))
    }

    /// The answer's text, and whether the loop wrote it.
    fn answered(&self, notes: &mut Vec<String>) -> (Option<String>, bool) {
        let Some(answer) = &self.answer else {
            return (None, false);
        };
        let own = answer.by.as_deref() == Some("loop");
        // One with nothing in it is said and not drawn.
        let empty = answer.text.as_deref().is_some_and(|t| t.trim().is_empty());
        let why = match (answer.by.as_deref(), &answer.text) {
            (Some("model") | None, Some(_)) if empty => Some(past_talk::WORDLESS),
            (Some("loop"), Some(_)) if empty => {
                Some("The agent's loop wrote this answer itself, and it held no text.")
            }
            (Some("loop"), Some(_)) => {
                Some("The agent's loop wrote this answer itself, not the model.")
            }
            (Some("model") | None, Some(_)) => None,
            (Some(other), Some(_)) => {
                notes.push(format!("The trace says of this answer: {}.", plain(other)));
                None
            }
            (Some("loop"), None) if answer.text_unmatched => Some(past_talk::MISMATCH),
            (Some("loop"), None) => Some(past_talk::OWN),
            // The sum-up at an unload always ends so, and nobody chose it.
            (Some("none"), None) if self.turn_kind.as_deref() == Some("wind_down") => None,
            // It may be that sum-up, or not.
            (Some("none"), None) if self.turn_kind.as_deref() == Some("unsettled") => Some(NONE),
            (Some("none"), None) if self.close.as_deref() == Some("clean") => {
                Some(past_talk::NOTHING)
            }
            (Some("none"), None) => None,
            (_, None) if answer.output.is_some() => Some(WORDLESS),
            (_, None) => Some(past_talk::UNTOLD),
        };
        notes.extend(why.map(str::to_owned));
        (answer.text.clone().filter(|_| !empty), own)
    }

    /// Why the turn takes no mark, in the program's words.
    pub fn no_mark(&self) -> Option<String> {
        self.no_mark.as_ref().map(|why| plain(&why.words))
    }

    /// How it ended, and what else a reader of the answer has to know.
    fn notes(&self, notes: &mut Vec<String>) {
        notes.extend(self.no_mark());
        match (self.close.as_deref(), self.capped) {
            (Some("clean"), Some(cap)) => notes.push(format!(
                "{} It answered with what it had.",
                past_talk::sentence(&past_talk::capped_words(Some(cap)))
            )),
            (Some("clean") | None, _) => {}
            (Some("stopped"), Some(cap)) if self.reason.as_deref() == Some("capped") => {
                notes.push(past_talk::sentence(&past_talk::capped_words(Some(cap))));
            }
            (close, _) => notes.push(plain(&past_talk::sentence(&past_talk::talk_words(
                close,
                self.reason.as_deref(),
            )))),
        }
        if self.state_short.is_some() {
            notes.push("The agent's state may have lacked a part of its record in this turn, so a search that found nothing here does not say that nothing was there.".to_owned());
        }
        match self.reply_end.as_ref().map(|r| r.end.as_deref()) {
            None | Some(Some("delivered")) => {}
            Some(Some("failed")) => {
                notes.push("The agent could not hand this answer on, so nobody got it.".to_owned())
            }
            Some(_) => notes.push("What became of this answer is not known.".to_owned()),
        }
    }
}

/// **The turn as the page draws it**, every text of it made plain.
pub(super) struct TurnView {
    /// The model, its temperature and the loop.
    pub ran: Option<String>,
    pub asked_by: String,
    pub asked: Option<String>,
    pub did: Vec<Act>,
    /// What it did after the answer, where the record names the answer.
    pub then: Vec<Act>,
    /// The answer, in parts where the program cut it so.
    pub answer: Option<Vec<Part>>,
    pub own: bool,
    pub notes: Vec<String>,
    pub took: Option<String>,
    /// What each ask of the turn put before the model anew.
    pub added: Vec<String>,
    pub sure: Sure,
}

/// **One thing the turn did**, in a
/// sentence, with what stands under it.
pub(super) enum Act {
    /// A sentence alone.
    Line(String),
    Search(Search),
    /// A sentence and the texts under it, each with its name.
    Texts(String, Vec<(Cow<'static, str>, String)>),
    Row(RowChange),
}

pub(super) struct Search {
    pub said: String,
    pub asked: Vec<(String, String)>,
    pub rows: Vec<(String, String)>,
    /// How many rows are not drawn.
    pub more: usize,
}

fn text<'a>(step: &'a Value, name: &str) -> Option<&'a str> {
    step.get(name).and_then(Value::as_str)
}

/// The texts of a `model.request`.
fn rendered(step: &Value) -> Option<String> {
    let request = text(step, "kind") == Some("model.request");
    text(step, "rendered").filter(|_| request).map(plain)
}

/// Where in `steps` the answer stands, or their end where the record does not
/// name it.
fn answered_at(steps: &[Value], output: Option<&str>) -> usize {
    let is = |step: &Value| output.is_some() && text(step, "sequence") == output;
    steps.iter().position(is).unwrap_or(steps.len())
}

/// The texts of a `message.user`.
fn message(step: &Value) -> Option<String> {
    let user = text(step, "kind") == Some("message.user");
    let content = step.get("content").filter(|_| user)?;
    let blocks = content.as_array().into_iter().flatten();
    let texts: Vec<&str> = match content.as_str() {
        Some(whole) => vec![whole],
        None => blocks.filter_map(|block| text(block, "text")).collect(),
    };
    (!texts.is_empty()).then(|| plain(&texts.join("\n\n")))
}

/// **What the turn did, in its order.** `output` is the output that is the
/// answer, which is drawn as the answer and not here.
/// `rows` are the rows of the whole turn.
fn did(steps: &[Value], output: Option<&str>, rows: &HashSet<u64>, operates: bool) -> Vec<Act> {
    let mut acts = Vec::new();
    // The answer's own output comes last of what the model wrote, so where
    // the record does not name it nothing here is called an earlier text.
    let wrote = |step: &Value| {
        let sequence = text(step, "sequence");
        let words = text(step, "emission").filter(|t| !t.trim().is_empty())?;
        (output.is_none() || sequence != output).then(|| plain(words))
    };
    for step in steps {
        let act = match text(step, "kind").unwrap_or_default() {
            "loop.ask" if text(step, "ask") == Some("query") => Some(Act::Search(search(step))),
            // One whose row is a step of this turn stands as that row.
            "loop.ask" if text(step, "ask") == Some("change_state") => {
                let row = row_change::written(step);
                let said = row.is_none_or(|row| !rows.contains(&row));
                let said = said.then(|| change(step, row.is_some())).flatten();
                said.map(|said| Act::Texts(said, named(step, "What it asked", "arguments")))
            }
            "tool.call.started" => Some(Act::Texts(
                format!("It used the tool {}.", name_of(text(step, "name"))),
                named(step, "What it asked", "arguments"),
            )),
            "tool.call.completed" => {
                let came = match text(step, "outcome") {
                    Some("result") => "The tool answered.".to_owned(),
                    Some(other) => format!("The tool ended with: {}.", plain(other)),
                    None => "The tool ended, and the trace does not say how.".to_owned(),
                };
                Some(Act::Texts(came, named(step, "Its answer", "content")))
            }
            "model.output" => wrote(step).map(|words| {
                let said = match output {
                    Some(_) => "The model wrote this too, apart from the answer.",
                    None => "The model wrote this.",
                };
                Act::Texts(said.to_owned(), vec![("What it wrote".into(), words)])
            }),
            "flush" | "elision" => Some(Act::Line(cut_back(step))),
            "fault" => Some(recorded(
                match text(step, "case") {
                    Some("state_unanswered") => UNANSWERED.to_owned(),
                    case => format!("A fault of the agent stands here: {}.", name_of(case)),
                },
                Recorded::of_fault(step),
                operates,
            )),
            "refusal" => Some(recorded(
                format!("The agent refused something here: {}.", turned_away(step)),
                Recorded::of_refusal(step),
                operates,
            )),
            kind => {
                let came = match text(step, "landing") {
                    Some("landed") => Came::Landed,
                    Some("refused") => Came::Refused,
                    _ => Came::Unknown,
                };
                RowChange::read(kind, step, came).map(Act::Row)
            }
        };
        acts.extend(act);
    }
    acts
}

/// One question of the turn to the agent's state got no answer in its time.
/// Nothing of the state is lost by it.
const UNANSWERED: &str = "The agent's state did not answer one question of this turn in time, and the turn went on without the answer.";

/// **What the record says of a fault or a refusal**, each member by its name and
/// as it was recorded, one that this page does not know too (the analysis web
/// contract's section 2.5).
struct Recorded {
    /// What every reader of the agent sees.
    open: Vec<(Cow<'static, str>, String)>,
    /// What may hold a path of the operator's machine.
    held: Vec<(Cow<'static, str>, String)>,
}

impl Recorded {
    /// The accounts of two cases can hold no path, by the contract.
    fn of_fault(step: &Value) -> Recorded {
        let account = members(step.get("account"), &[]);
        match text(step, "case") {
            Some("state_answer_past_bound" | "state_lost") => Recorded {
                open: account,
                held: Vec::new(),
            },
            _ => Recorded {
                open: Vec::new(),
                held: account,
            },
        }
    }

    /// Only the `name` and the `code` are words that hold no path for certain.
    /// The word of `refusal` that the sentence says stands in it alone.
    fn of_refusal(step: &Value) -> Recorded {
        let named = |name: &'static str| Some((name.into(), as_recorded(step.get(name)?)));
        let refusal = step.get("refusal");
        let said = match text(step, "case") {
            Some(_) => None,
            None => refusal.and_then(why),
        };
        let mut held: Vec<_> = named("detail").into_iter().collect();
        held.extend(members(refusal, said.map(|(name, _)| name).as_slice()));
        Recorded {
            open: [named("name"), named("code")]
                .into_iter()
                .flatten()
                .collect(),
            held,
        }
    }
}

/// The members of an object, or the one value that stands in its place.
fn members(of: Option<&Value>, but: &[&str]) -> Vec<(Cow<'static, str>, String)> {
    match of {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(members)) => members
            .iter()
            .filter(|(name, _)| !but.contains(&name.as_str()))
            .map(|(name, value)| (plain(name).into(), as_recorded(value)))
            .collect(),
        Some(other) => vec![("recorded".into(), as_recorded(other))],
    }
}

/// A text as it stands, and any other value as the record spells it.
fn as_recorded(value: &Value) -> String {
    match value {
        Value::String(text) => plain(text),
        other => plain(&other.to_string()),
    }
}

/// The sentence with what is recorded under it. **A person who may only read the
/// agent is told that there is more**, and not what it is.
fn recorded(mut said: String, what: Recorded, operates: bool) -> Act {
    let Recorded { mut open, held } = what;
    match operates {
        true => open.extend(held),
        false if held.is_empty() => {}
        false => said.push_str(MORE_IS_RECORDED),
    }
    Act::Texts(said, open)
}

const MORE_IS_RECORDED: &str =
    " More is recorded of it, and a person who operates this agent can read it here.";

/// The member of a `refusal` that says why, and its word.
fn why(refusal: &Value) -> Option<(&'static str, &str)> {
    let of = |name: &'static str| Some((name, text(refusal, name)?));
    of("kind").or_else(|| of("case"))
}

/// **What was turned away at a seam, and why** where the record says it: its
/// own `case`, or the seam with the `kind` or the `case` of its `refusal`.
/// Each word stands as the record has it.
fn turned_away(step: &Value) -> String {
    if let Some(case) = text(step, "case") {
        return plain(case);
    }
    let why = step.get("refusal").and_then(why).map(|(_, word)| word);
    match (text(step, "seam"), why) {
        (Some(seam), Some(why)) => format!("{}, {}", plain(seam), plain(why)),
        (seam, why) => name_of(seam.or(why)),
    }
}

/// The sequences of the changed rows among `steps`.
fn rows(steps: &[Value]) -> HashSet<u64> {
    let row = |step: &&Value| {
        let kind = text(step, "kind").unwrap_or_default();
        RowChange::read(kind, step, Came::Unknown).is_some()
    };
    let sequence = |step: &Value| row_change::sequence(step.get("sequence")?);
    steps.iter().filter(row).filter_map(sequence).collect()
}

/// **What came of a change whose row does not stand in its turn**: most often
/// one that was refused before the record held a row. `row` says that the ask
/// names one all the same. A record before that name shows its rows and says
/// nothing of them at the ask, so a change that landed is not said twice.
fn change(step: &Value, row: bool) -> Option<String> {
    let value = step.get("value");
    let refused = value.and_then(|v| v.get("refused"));
    let came = match (Came::of(step), refused.filter(|why| !why.is_null())) {
        (_, Some(why)) => format!(", and was refused: {}.", words(why)),
        (Came::Refused, None) => ", and was refused.".to_owned(),
        (Came::Landed, _) if !row => return None,
        (Came::Landed, _) => ". It was done, and the trace does not show the row.".to_owned(),
        // It may have been done all the same, so this says less than a search
        // with no answer does.
        _ if value.is_some_and(Value::is_null) => {
            ". No answer came, and the trace does not say whether it was done.".to_owned()
        }
        _ => ". The trace does not say what came of it.".to_owned(),
    };
    Some(format!("It asked to change its tables{came}"))
}

/// The record gives no reason, and what is left may be some of it.
fn cut_back(step: &Value) -> String {
    let resident = |member| step.get(member).and_then(Value::as_u64);
    match (resident("resident_before"), resident("resident_after")) {
        (Some(before), Some(after)) => {
            format!("The model's working memory was cut back from {before} tokens to {after}.")
        }
        _ => "The model's working memory was cut back.".to_owned(),
    }
}

fn name_of(name: Option<&str>) -> String {
    name.map_or("one that the trace does not name".to_owned(), plain)
}

fn named(step: &Value, called: &'static str, member: &str) -> Vec<(Cow<'static, str>, String)> {
    let value = step.get(member).filter(|v| !v.is_null());
    value
        .map(|v| (called.into(), words(v)))
        .into_iter()
        .collect()
}

/// **One search**: its name and what it was asked with, what came back, and
/// beside each row whether the program found it before the model.
fn search(step: &Value) -> Search {
    let name = step.pointer("/arguments/name").and_then(Value::as_str);
    let asked = step.pointer("/arguments/params").and_then(Value::as_object);
    let asked = asked
        .into_iter()
        .flatten()
        .map(|(name, value)| (plain(name), words(value)))
        // One that was left empty asks nothing.
        .filter(|(_, value)| !value.is_empty())
        .collect();
    let looked = format!("It looked in its tables with {}", name_of(name));
    let rows = step.pointer("/value/rows").and_then(Value::as_array);
    let Some(rows) = rows else {
        let refused = step.pointer("/value/refused");
        return Search {
            said: match (refused.filter(|why| !why.is_null()), step.get("value")) {
                (Some(why), _) => format!("{looked}. The search was refused: {}.", words(why)),
                (None, Some(Value::Null)) => format!("{looked}. No answer came."),
                (None, _) => format!("{looked}. The trace does not say what came back."),
            },
            asked,
            rows: Vec::new(),
            more: 0,
        };
    };
    let shown = step.get("rows_shown").and_then(Value::as_array);
    let shown = |at: usize| shown.and_then(|shown| shown.get(at));
    let word = |at| shown(at).and_then(|s| text(s, "found"));
    let whole = (0..rows.len()).all(|at| word(at) == Some("whole"));
    // The search gives a bounded number of rows and says that more matched.
    let bounded = step.pointer("/value/more").and_then(Value::as_bool) == Some(true);
    let count = match rows.len() {
        0 if bounded => "got no row back".to_owned(),
        0 => "found nothing".to_owned(),
        1 => "found 1 row".to_owned(),
        n => format!("found {n} rows"),
    };
    let before = match (rows.len(), whole) {
        (0, _) | (_, false) => "",
        (1, true) => " It stood before the model.",
        (2, true) => " Both stood before the model.",
        (_, true) => " All of these stood before the model.",
    };
    let more = if bounded { " More rows matched." } else { "" };
    let drawn = rows.iter().take(FOUND_MOST).enumerate();
    Search {
        said: format!("{looked} and {count}.{before}{more}"),
        asked,
        rows: drawn
            .map(|(at, row)| {
                let cell = shown(at)
                    .and_then(|s| s.get("cell"))
                    .and_then(Value::as_u64);
                let cell = cell.and_then(|cell| row.get(cell as usize));
                (row_words(cell.unwrap_or(row)), stood(word(at)))
            })
            .collect(),
        more: rows.len().saturating_sub(FOUND_MOST),
    }
}

/// **What the program found of a row** (`weaver-analysis-Spec` section
/// 13.1), in a few words. "No" is never said as "not shown".
fn stood(found: Option<&str>) -> String {
    match found {
        Some("whole") => "shown whole".to_owned(),
        Some("beginning") => "shown in part".to_owned(),
        Some("no") => "not found in what the model was given after it".to_owned(),
        Some("no_request") => "the model was not asked after it".to_owned(),
        Some("no_text") => "holds no words to look for".to_owned(),
        Some("unknown") | None => "not known whether it was shown".to_owned(),
        Some(other) => plain(other),
    }
}

/// A row, or the one cell that holds its words.
fn row_words(row: &Value) -> String {
    match row {
        Value::Array(cells) => {
            let cells: Vec<String> = cells.iter().filter(|c| !c.is_null()).map(words).collect();
            cut(&cells.join(", "), WORDS_MOST)
        }
        one => words(one),
    }
}

/// A value in words, cut where it is long.
fn words(value: &Value) -> String {
    let all = match value {
        Value::String(text) => plain(text),
        other => plain(&other.to_string()),
    };
    cut(&all, WORDS_MOST)
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// **How unsure the model was**, in the program's words.
#[derive(Default)]
pub(super) struct Sure {
    pub words: Option<String>,
    pub note: Option<String>,
    /// The answer's own parts, where they are the answer letter for letter.
    answer: Option<Vec<Part>>,
    /// The parts of the answer that the model was unsure in, for a reader
    /// who does not see their colour.
    pub in_answer: Vec<String>,
    /// The parts of every other text that the model was unsure in.
    pub others: Vec<Vec<Part>>,
    /// Why no words are named, or how many of the unsure pieces wrote none.
    pub not_named: Option<String>,
}

impl Sure {
    /// Whether there is a place to show.
    pub fn has_where(&self) -> bool {
        !self.in_answer.is_empty() || !self.others.is_empty()
    }
}

fn sure(
    unsure: Option<Unsure>,
    none: Option<Why>,
    output: Option<&str>,
    answer: Option<&str>,
) -> Sure {
    let Some(unsure) = unsure else {
        return Sure {
            words: none.map(|why| plain(&why.words)),
            ..Sure::default()
        };
    };
    let mut sure = Sure {
        words: Some(plain(&unsure.words)),
        note: unsure.note.as_deref().map(plain),
        ..Sure::default()
    };
    let mut silent = 0_u64;
    for generation in unsure.generations {
        if let Some(why) = generation.no_written {
            sure.not_named = Some(plain(&why.words));
        }
        let Some(mut parts) = generation.written else {
            continue;
        };
        // **The answer itself is marked only where the parts are it**, by the
        // step the answer names and letter for letter (contract section 2.8).
        let is_answer = output.is_some()
            && generation.output.as_deref() == output
            && answer.is_some_and(|text| {
                parts.iter().map(|p| p.text.as_str()).collect::<String>() == text
            });
        // A piece may write nothing, as the one that ends an answer.
        let shows = |part: &&Part| part.unsure && !part.text.is_empty();
        let any = parts.iter().any(|part| shows(&part));
        silent += parts.iter().filter(|p| p.unsure && !shows(p)).count() as u64;
        for part in &mut parts {
            part.text = plain(&part.text);
        }
        match is_answer {
            true => {
                let unsure = parts.iter().filter(shows).map(|p| p.text.trim().to_owned());
                sure.in_answer.extend(unsure);
                sure.answer = Some(parts);
            }
            false if any => sure.others.push(parts),
            false => {}
        }
    }
    let wrote_none = match silent {
        0 => None,
        1 => Some("One of these pieces wrote no words.".to_owned()),
        n => Some(format!("{n} of these pieces wrote no words.")),
    };
    sure.not_named = sure.not_named.or(wrote_none);
    sure
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// **What came back of a search is said as the record has it**: a refused
    /// one, and one that more rows matched than it gave.
    #[test]
    fn a_search_says_a_refusal_and_that_more_matched() {
        let said = |value: Value| search(&json!({"name": "search_said", "value": value})).said;
        let refused = said(json!({"refused": "unknown_query"}));
        assert!(refused.ends_with("The search was refused: unknown_query."));
        assert!(said(Value::Null).ends_with(". No answer came."));
        let absent = search(&json!({"name": "search_said"})).said;
        assert!(absent.ends_with("The trace does not say what came back."));
        let rows = json!([["a"], ["b"], ["c"]]);
        let cut = said(json!({"columns": ["c"], "rows": rows, "more": true}));
        assert!(cut.ends_with(" More rows matched."), "{cut}");
        let whole = said(json!({"columns": ["c"], "rows": rows, "more": false}));
        assert!(whole.ends_with("found 3 rows."), "{whole}");
        let none = said(json!({"columns": ["c"], "rows": [], "more": true}));
        assert!(
            none.ends_with("got no row back. More rows matched."),
            "{none}"
        );
    }

    /// The turn as it is drawn, of an `exchange` with these members beside
    /// the least that one holds.
    fn view(more: Value) -> TurnView {
        exchange(more).view(Ran::default(), true)
    }

    fn exchange(more: Value) -> Exchange {
        let mut exchange = json!({"run": "r", "turn": "t", "close": "clean"});
        let members = more.as_object().unwrap().clone();
        exchange.as_object_mut().unwrap().extend(members);
        serde_json::from_value(exchange).unwrap()
    }

    fn lines(acts: &[Act]) -> Vec<String> {
        let mut said = Vec::new();
        for act in acts {
            match act {
                Act::Line(line) | Act::Texts(line, _) => said.push(line.clone()),
                Act::Row(_) => said.push("a row".to_owned()),
                Act::Search(_) => said.push("a search".to_owned()),
            }
        }
        said
    }

    /// **A refusal says why as well as where**: a decoder's, a lifecycle's
    /// and a plan's `refusal` name the reason, a case stands by itself, and a
    /// seam with neither is named alone.
    ///
    /// Perturbation: read the `case`, else the seam, and no more.
    #[test]
    fn a_refusal_says_why_as_the_record_has_it() {
        let said = |step: Value| lines(&did(&[step], None, &HashSet::new(), true)).remove(0);
        let of = |why: &str| format!("The agent refused something here: {why}.");
        let decode = json!({"kind": "refusal", "seam": "decode", "asked": {"ask": "open"},
            "refusal": {"kind": "overflow", "resident": 9, "requested": 9, "capacity": 9}});
        assert_eq!(said(decode), of("decode, overflow"));
        let lifecycle = json!({"kind": "refusal", "seam": "lifecycle",
            "asked": {"ask": "unload"}, "refusal": {"kind": "activity_not_at_rest"}});
        assert_eq!(said(lifecycle), of("lifecycle, activity_not_at_rest"));
        let plan = json!({"kind": "refusal", "seam": "plan_operation",
            "refusal": {"case": "a_later_case", "detail": "d"}});
        assert_eq!(said(plan), of("plan_operation, a_later_case"));
        let input = json!({"kind": "refusal", "seam": "input", "case": "non_ste100"});
        assert_eq!(said(input), of("non_ste100"));
        let placement = json!({"kind": "refusal", "seam": "placement"});
        assert_eq!(said(placement), of("placement"));
    }

    /// **What the record says went wrong is shown as it was recorded**, each
    /// member by its name and one that the page does not know too. What may hold
    /// a path is an operator's to read, and any other reader is told that there
    /// is more.
    ///
    /// Perturbations: show a reader what is held back; say nothing of it; hold
    /// back the account of an answer that was too large; leave out a member that
    /// is no text; show the word of the sentence a second time.
    #[test]
    fn what_went_wrong_is_shown_as_recorded_and_paths_to_operators() {
        let drawn = |step: &Value, operates: bool| {
            let acts = did(std::slice::from_ref(step), None, &HashSet::new(), operates);
            let Some(Act::Texts(said, under)) = acts.into_iter().next() else {
                panic!("no sentence with what is under it");
            };
            let under: Vec<String> = under.iter().map(|(n, t)| format!("{n}: {t}")).collect();
            (said, under.join("; "))
        };
        let broke = json!({"kind": "fault", "case": "loop_broke", "account": {
            "reason": "no file /a/b", "later": {"n": [1, null]}, "code": 3}});
        let (said, under) = drawn(&broke, true);
        assert_eq!(said, "A fault of the agent stands here: loop_broke.");
        assert_eq!(
            under,
            r#"code: 3; later: {"n":[1,null]}; reason: no file /a/b"#
        );
        let (said, under) = drawn(&broke, false);
        assert!(
            said.ends_with(&format!("loop_broke.{MORE_IS_RECORDED}")),
            "{said}"
        );
        assert_eq!(under, "");

        let large = json!({"kind": "fault", "case": "state_answer_past_bound",
            "account": {"ask": "recall", "bytes": 9, "bound": 8}});
        assert_eq!(drawn(&large, false), drawn(&large, true));
        assert_eq!(drawn(&large, false).1, "ask: recall; bound: 8; bytes: 9");

        // What was asked and how long it was waited for is an operator's.
        let late = json!({"kind": "fault", "case": "state_unanswered",
            "account": {"organ": "state", "ask": "query", "waited_ms": 2000}});
        let under = "ask: query; organ: state; waited_ms: 2000".to_owned();
        assert_eq!(drawn(&late, true), (UNANSWERED.to_owned(), under));
        let (said, under) = drawn(&late, false);
        assert_eq!(said, format!("{UNANSWERED}{MORE_IS_RECORDED}"));
        assert_eq!(under, "");

        let consult = json!({"kind": "refusal", "seam": "consult", "name": "b",
            "refusal": {"kind": "overflow", "capacity": 9}});
        assert_eq!(drawn(&consult, true).1, "name: b; capacity: 9");
        let (said, under) = drawn(&consult, false);
        assert!(
            said.ends_with(&format!("consult, overflow.{MORE_IS_RECORDED}")),
            "{said}"
        );
        assert_eq!(under, "name: b");

        let placement = json!({"kind": "refusal", "seam": "placement", "code": "no_card",
            "detail": "no card at /dev/x"});
        assert_eq!(
            drawn(&placement, true).1,
            "code: no_card; detail: no card at /dev/x"
        );
        assert_eq!(drawn(&placement, false).1, "code: no_card");
        // An agent or a program from before says no more, and so does the page.
        let bare = json!({"kind": "fault", "case": "loop_broke"});
        let alone = (
            "A fault of the agent stands here: loop_broke.".to_owned(),
            String::new(),
        );
        assert_eq!(drawn(&bare, false), alone);
    }

    /// **The page says no more than the record does**: nobody chose to give
    /// no answer to the sum-up at an unload, a shorter memory has no reason,
    /// a time that runs back is no time, and words that are missing are not
    /// called an answer that cannot be told.
    #[test]
    fn a_turn_says_no_more_than_the_record_does() {
        let none = json!({"answer": {"by": "none"}, "request": "q"});
        assert_eq!(view(none).notes, [past_talk::NOTHING]);
        let end = view(json!({"answer": {"by": "none"}, "turn_kind": "wind_down"}));
        assert!(end.notes.is_empty(), "{:?}", end.notes);
        let unsettled = view(json!({"answer": {"by": "none"}, "turn_kind": "unsettled"}));
        assert_eq!(unsettled.notes, [NONE]);

        let named = view(json!({"answer": {"by": "model", "decode": 1, "output": "8"}}));
        assert_eq!(named.notes, [WORDLESS]);
        let unnamed = view(json!({"answer": {"by": "model", "decode": 3}}));
        assert_eq!(unnamed.notes, [past_talk::UNTOLD]);

        // An answer with nothing in it is said, and no empty one is drawn.
        for text in ["", " \n"] {
            let empty = view(json!({"answer": {"by": "model", "text": text}}));
            assert_eq!(empty.notes, [past_talk::WORDLESS]);
            assert!(empty.answer.is_none());
            let own = view(json!({"answer": {"by": "loop", "text": text}}));
            assert!(own.notes[0].ends_with("itself, and it held no text."));
            assert!(own.answer.is_none());
        }

        let took =
            |closed: i64| view(json!({"started_wall_ms": 5_000, "closed_wall_ms": closed})).took;
        assert_eq!(took(4_999), None);
        assert_eq!(took(5_000).as_deref(), Some("Less than a second"));

        let cut = view(json!({"steps": [
            {"kind": "flush", "resident_before": 6400, "resident_after": 31},
            {"kind": "elision"},
        ]}));
        assert_eq!(
            lines(&cut.did),
            [
                "The model's working memory was cut back from 6400 tokens to 31.",
                "The model's working memory was cut back.",
            ]
        );
    }

    /// **A request that is absent is not an empty one**: the words of the
    /// message stand for it, and it is said that they are those.
    #[test]
    fn a_missing_question_is_not_called_an_empty_one() {
        assert_eq!(
            exchange(json!({"request": " "})).label(),
            "Nothing was typed"
        );
        let absent = exchange(json!({}));
        assert_eq!(absent.label(), "The trace does not hold what was typed");
        let absent = view(json!({"person": "Ann"}));
        assert_eq!(
            absent.asked_by,
            "Ann sent something that the trace does not hold"
        );
        assert_eq!(absent.asked, None);
        let content = json!([{"type": "text", "text": "old"}, {"type": "text", "text": "words"}]);
        let made = view(json!({"steps": [{"kind": "message.user", "content": content}]}));
        assert_eq!(
            made.asked_by,
            "A person sent a message, and the agent gave the model this:"
        );
        assert_eq!(made.asked.as_deref(), Some("old\n\nwords"));

        // Of a turn that nobody is named for, the agent's words are said to
        // be the agent's too.
        let steps = json!([{"kind": "message.user",
            "content": [{"type": "text", "text": "words"}]}]);
        for (kind, who) in [
            ("unsettled", "The trace does not say who asked"),
            ("timer", "Asked by: timer"),
        ] {
            let made = view(json!({"turn_kind": kind, "steps": steps}));
            assert_eq!(
                made.asked_by,
                format!("{who}. The agent gave the model this:")
            );
            assert_eq!(made.asked.as_deref(), Some("words"));
            let typed = view(json!({"turn_kind": kind, "steps": steps, "request": "q"}));
            assert_eq!(typed.asked_by, who);
        }
    }

    /// **A change that was refused before the record held its row is said**,
    /// and one whose row is a step of its own is not said twice. What the
    /// turn did after its answer stands after it.
    #[test]
    fn a_refused_change_is_said_and_the_answer_stands_in_its_place() {
        let ask = |came: Value| {
            let mut ask = json!({"kind": "loop.ask", "ask": "change_state",
                "arguments": {"table": "notes"}});
            let members = came.as_object().unwrap().clone();
            ask.as_object_mut().unwrap().extend(members);
            ask
        };
        let landed = json!({"landed": true});
        let digest = |value: &str| crate::link::admin_service::sha256_hex(value.as_bytes());
        let turn = view(json!({
            "answer": {"by": "model", "output": "5", "text": "Hello."},
            "steps": [
                ask(json!({"value": {"refused": "no_such_table"}})),
                {"kind": "state.append", "sequence": "2", "table": "notes", "values": {}},
                ask(json!({"value_sha256": digest(r#"{"refused":"landing-refused"}"#)})),
                ask(json!({"value": landed})),
                ask(json!({"value": null})),
                ask(json!({})),
                ask(json!({"value": landed, "written": {"sequence": "9"}})),
                {"kind": "model.output", "sequence": "5", "emission": "Hello."},
                // Its row stands before the answer.
                ask(json!({"value": landed, "written": {"sequence": "2"}})),
                {"kind": "tool.call.started", "sequence": "6", "name": "late"},
            ],
        }));
        assert_eq!(
            lines(&turn.did),
            [
                "It asked to change its tables, and was refused: no_such_table.",
                "a row",
                "It asked to change its tables, and was refused.",
                "It asked to change its tables. No answer came, and the trace does not say whether it was done.",
                "It asked to change its tables. The trace does not say what came of it.",
                "It asked to change its tables. It was done, and the trace does not show the row.",
            ]
        );
        assert_eq!(lines(&turn.then), ["It used the tool late."]);
    }

    /// **Who asked is said with the name that came with the message**, and a
    /// word that this page does not know as it stands.
    #[test]
    fn who_asked_and_who_answered_are_said_as_the_record_says() {
        let view = |more: Value| {
            let mut exchange = json!({"run": "r", "turn": "t", "request": "q",
                "answer": {"by": "relay", "text": "a"}});
            let members = more.as_object().unwrap().clone();
            exchange.as_object_mut().unwrap().extend(members);
            let exchange: Exchange = serde_json::from_value(exchange).unwrap();
            exchange.view(Ran::default(), true)
        };
        assert_eq!(view(json!({})).asked_by, "A person typed");
        assert_eq!(view(json!({"person": "Ann\u{202e}"})).asked_by, "Ann typed");
        let later = view(json!({"turn_kind": "timer"}));
        assert_eq!(later.asked_by, "Asked by: timer");
        assert!(
            later.notes.iter().any(|n| n.contains("relay")),
            "{:?}",
            later.notes
        );
    }
}
