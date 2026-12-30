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

use serde::Deserialize;
use serde_json::Value;

use super::unshown::plain;
use crate::conversations::Ran;
use crate::past_talk;
use crate::row_change::{Came, RowChange};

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

const MISSING: &str = "The trace that Weaver Web keeps does not hold all of their words.";

/// An `exchange` line's members that the tab reads.
#[derive(Deserialize)]
pub(super) struct Exchange {
    pub run: String,
    pub turn: String,
    turn_kind: Option<String>,
    /// The name that came with the message, which the agent did not check.
    person: Option<String>,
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
            (_, None) => "Nothing was typed".to_owned(),
        }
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
    pub fn view(self, ran: Ran) -> TurnView {
        let ran = self.ran(ran);
        let took = self.took();
        let asked_by = match (self.turn_kind.as_deref(), self.person.as_deref()) {
            (None, None) => "A person typed".to_owned(),
            (None, Some(name)) => format!("{} typed", plain(name)),
            (Some("wind_down"), _) => "The system asked, as the agent was unloaded".to_owned(),
            (Some("unsettled"), _) => "The trace does not say who asked".to_owned(),
            (Some(other), _) => format!("Asked by: {}", plain(other)),
        };
        let mut notes = Vec::new();
        let (answer, own) = self.answered(&mut notes);
        self.notes(&mut notes);
        let output = self.answer.as_ref().and_then(|a| a.output.as_deref());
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
            asked: self.request.as_deref().map(plain),
            did: did(&self.steps, output),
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
        let time = ms.map(|(closed, started)| match (closed - started + 500) / 1000 {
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
        let why = match (answer.by.as_deref(), &answer.text) {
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
            (Some("none"), None) if self.close.as_deref() == Some("clean") => {
                Some(past_talk::NOTHING)
            }
            (Some("none"), None) => None,
            (_, None) => Some(past_talk::UNTOLD),
        };
        notes.extend(why.map(str::to_owned));
        (answer.text.clone(), own)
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
    /// The answer, in parts where the program cut it so.
    pub answer: Option<Vec<Part>>,
    pub own: bool,
    pub notes: Vec<String>,
    pub took: Option<String>,
    /// What each ask of the turn put before the model anew.
    pub added: Vec<String>,
    pub sure: Sure,
}

/// **One thing the turn did between the question and the answer**, in a
/// sentence, with what stands under it.
pub(super) enum Act {
    /// A sentence alone.
    Line(String),
    Search(Search),
    /// A sentence and the texts under it, each with its name.
    Texts(String, Vec<(&'static str, String)>),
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

/// **What the turn did, in its order.** `output` is the output that is the
/// answer, which is drawn as the answer and not here.
fn did(steps: &[Value], output: Option<&str>) -> Vec<Act> {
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
                Act::Texts(said.to_owned(), vec![("What it wrote", words)])
            }),
            "flush" => Some(Act::Line(
                "The model's working memory was cleared to make room.".to_owned(),
            )),
            "fault" => Some(Act::Line(format!(
                "A fault of the agent stands here: {}.",
                name_of(text(step, "case"))
            ))),
            "refusal" => Some(Act::Line(format!(
                "The agent refused something here: {}.",
                name_of(text(step, "case").or_else(|| text(step, "seam")))
            ))),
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

fn name_of(name: Option<&str>) -> String {
    name.map_or("one that the trace does not name".to_owned(), plain)
}

fn named(step: &Value, called: &'static str, member: &str) -> Vec<(&'static str, String)> {
    let value = step.get(member).filter(|v| !v.is_null());
    value.map(|v| (called, words(v))).into_iter().collect()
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
            said: match refused.filter(|why| !why.is_null()) {
                Some(why) => format!("{looked}. The search was refused: {}.", words(why)),
                None => format!("{looked}. The trace does not say what came back."),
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
        assert!(said(Value::Null).ends_with("The trace does not say what came back."));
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
            exchange.view(Ran::default())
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
