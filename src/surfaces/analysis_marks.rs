//! conforms: web-a-mark-is-one-press-and-no-words-are-lost
//!
//! **The marks beside the open turn** (Spec 6.7): the buttons that the
//! analysis program names, the words of the mark that is open, and the marks
//! of others. What becomes of a mark, which one takes another's place and
//! what may be written with it are the program's to say
//! (`weaver-analysis-web-contract` section 2.8). This module draws them and
//! says what a press has to send.

use std::collections::HashMap;

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::analysis_plan::REPLAY;
use super::unshown::plain;
use crate::analysis::{Failed, MarkKind, MarkText};

/// One line of `marks`: what became of a mark, and the mark.
#[derive(Deserialize)]
pub(super) struct Judged {
    pub state: String,
    /// Why one is refused, as a fixed word and as a sentence.
    pub reason: Option<String>,
    why: Option<String>,
    pub mark: Mark,
}

/// A mark as its line in the file holds it.
#[derive(Deserialize)]
pub(super) struct Mark {
    pub run: String,
    pub turn: String,
    pub mark: String,
    by: String,
    by_id: Option<String>,
    #[serde(default)]
    at_wall_ms: i64,
    /// The person's words among them.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Judged {
    /// In force, whether the record was asked or not.
    pub fn stands(&self) -> bool {
        matches!(self.state.as_str(), "standing" | "unchecked")
    }

    fn is_of(&self, person: &str) -> bool {
        self.mark.by_id.as_deref() == Some(person)
    }
}

impl Mark {
    fn text(&self, member: &str) -> Option<&str> {
        let text = self.rest.get(member).and_then(Value::as_str);
        text.filter(|text| !text.is_empty())
    }
}

/// **What the program calls each mark**, and its own word for one that it
/// does not name.
pub(super) fn called(kinds: &[MarkKind], mark: &str) -> String {
    let kind = kinds.iter().find(|kind| kind.mark == mark);
    plain(kind.map_or(mark, |kind| &kind.words))
}

/// **What one person has said of one turn**: their marks in force, by name.
pub(super) struct Mine<'a>(HashMap<&'a str, &'a Mark>);

impl<'a> Mine<'a> {
    pub fn of(judged: &'a [Judged], turn: &str, person: &str) -> Mine<'a> {
        let mine = judged
            .iter()
            .filter(|j| j.stands() && j.is_of(person) && j.mark.turn == turn);
        Mine(mine.map(|j| (j.mark.mark.as_str(), &j.mark)).collect())
    }

    pub fn has(&self, mark: &str) -> bool {
        self.0.contains_key(mark)
    }

    /// **The words that stand with `kind`**, as the file holds them.
    pub fn words_of(&self, kind: &MarkKind) -> Words {
        let mark = self.0.get(kind.mark.as_str());
        let texts = kind.texts.iter().filter_map(|t| {
            let words = mark?.text(&t.member)?;
            Some((t.member.clone(), words.to_owned()))
        });
        Words(texts.collect())
    }

    /// **What a new `kind` takes with it, and what it would drop**: the texts
    /// of the marks whose place it takes, those that it takes too and the
    /// others, each by the name of its box.
    pub fn moved_to(&self, kind: &MarkKind, kinds: &[MarkKind]) -> (Words, Vec<(String, String)>) {
        let mut taken = HashMap::new();
        let mut dropped = Vec::new();
        for replaced in kinds.iter().filter(|k| kind.replaces.contains(&k.mark)) {
            let Some(mark) = self.0.get(replaced.mark.as_str()) else {
                continue;
            };
            for text in &replaced.texts {
                let Some(words) = mark.text(&text.member) else {
                    continue;
                };
                if kind.texts.iter().any(|t| t.member == text.member) {
                    taken.insert(text.member.clone(), words.to_owned());
                } else {
                    dropped.push((plain(&text.words), plain(words)));
                }
            }
        }
        (Words(taken), dropped)
    }
}

/// **The words of a mark, by their boxes' names.** A person's own, so it
/// derives no `Debug`.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Words(HashMap<String, String>);

impl Words {
    /// **What the boxes of `kind` were drawn with, and what the person
    /// changed in them**, a browser's line ends made the plain ones. The form
    /// carries both, so a page that was drawn before another one saved takes
    /// nothing back.
    pub fn sent(kind: &MarkKind, form: &HashMap<String, String>) -> (Words, Words) {
        let field = |of: &str, member: &str| {
            let sent = form.get(&format!("{of}-{member}"));
            sent.map(|text| text.replace("\r\n", "\n"))
        };
        let (mut drawn, mut changed) = (HashMap::new(), HashMap::new());
        for text in &kind.texts {
            let Some(sent) = field("text", &text.member) else {
                continue;
            };
            let was = field("was", &text.member).unwrap_or_default();
            if was != sent {
                changed.insert(text.member.clone(), sent);
            }
            drawn.insert(text.member.clone(), was);
        }
        (Words(drawn), Words(changed))
    }

    /// The words in the box of `member`, or none.
    fn at(&self, member: &str) -> &str {
        self.0.get(member).map_or("", String::as_str)
    }

    /// **Those of `kind` that a change would write over unseen**: the box was
    /// drawn with other words than `self` holds of it, by its name.
    pub fn unseen(&self, kind: &MarkKind, drawn: &Words, changed: &Words) -> Vec<(String, String)> {
        let of = |text: &MarkText| {
            let (here, member) = (self.at(&text.member), text.member.as_str());
            let sent = changed.0.get(member)?;
            let unseen = !here.is_empty() && here != drawn.at(member) && here != sent;
            unseen.then(|| (plain(&text.words), plain(here)))
        };
        kind.texts.iter().filter_map(of).collect()
    }

    /// All of `kind` that hold words, by the names of their boxes.
    pub fn named(&self, kind: &MarkKind) -> Vec<(String, String)> {
        let of = |text: &MarkText| (plain(&text.words), plain(self.at(&text.member)));
        let all = kind.texts.iter().map(of);
        all.filter(|(_, words)| !words.is_empty()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// These with `changed` in their places.
    pub fn with(mut self, changed: Words) -> Words {
        self.0.extend(changed.0);
        self
    }

    /// As the program reads them from its standard input.
    pub fn json(&self) -> Vec<u8> {
        let texts = self.0.iter().filter(|(_, text)| !text.is_empty());
        let texts: Map<String, Value> = texts.map(|(k, v)| (k.clone(), v.clone().into())).collect();
        Value::Object(texts).to_string().into_bytes()
    }
}

/// **What a press left to say**, beside the marks as they stand after it.
#[derive(Default)]
pub(super) struct Pressed {
    /// The mark whose words are open.
    pub open: Option<String>,
    /// What was done, in a sentence.
    pub done: Option<String>,
    /// What failed, in one.
    pub failed: Option<String>,
    /// The words that were not kept: they stay in their boxes.
    pub unsaved: Option<Words>,
    pub asks: Option<Asks>,
}

/// **What is asked before words are dropped**: the mark, and the words that
/// go where it is made, or where it is taken back.
pub(super) struct Asks {
    pub mark: String,
    pub back: bool,
    pub drops: Vec<(String, String)>,
}

/// **The words of a question by their digests**, as its form carries them
/// back: a yes is to these words and to no others.
fn shown_as(drops: &[(String, String)]) -> String {
    let of = |(name, words): &(String, String)| {
        let digest = Sha256::digest(format!("{name}\0{words}"));
        crate::claude::drafts::hex(&digest)
    };
    drops.iter().map(of).collect::<Vec<_>>().join(" ")
}

/// Whether the question that was answered showed all of `drops`, by what its
/// form carries of it.
pub(super) fn were_shown(drops: &[(String, String)], shown: Option<&str>) -> bool {
    let shown: Vec<&str> = shown.unwrap_or_default().split(' ').collect();
    let now = shown_as(drops);
    drops.is_empty() || now.split(' ').all(|one| shown.contains(&one))
}

/// The right column.
#[derive(Default)]
pub(super) struct MarksView {
    /// The program's sentence where the turn takes no mark.
    pub none: Option<String>,
    pub buttons: Vec<Button>,
    pub open: Option<Open>,
    pub done: Option<String>,
    pub failed: Option<String>,
    pub question: Option<Question>,
    pub others: Vec<Other>,
}

pub(super) struct Button {
    pub mark: String,
    pub words: String,
    /// The key that presses it, for the first nine.
    pub key: Option<usize>,
    pub on: bool,
}

/// The mark whose words are open.
pub(super) struct Open {
    pub mark: String,
    pub words: String,
    pub boxes: Vec<TextBox>,
}

pub(super) struct TextBox {
    pub member: String,
    pub words: String,
    pub text: String,
    /// What the file holds of it, which is another text where the last one
    /// was not kept.
    pub was: String,
}

impl MarksView {
    /// Whether a box holds words that were not kept.
    pub fn unsaved(&self) -> bool {
        let boxes = self.open.iter().flat_map(|open| &open.boxes);
        boxes.into_iter().any(|one| one.text != one.was)
    }
}

/// **Asked before words are dropped.**
pub(super) struct Question {
    pub says: String,
    pub drops: Vec<(String, String)>,
    /// The same by [`shown_as`], for the answer to carry.
    pub shown: String,
    /// The button that goes on, by its act, and its mark.
    pub act: &'static str,
    pub mark: String,
    pub yes: String,
    /// The mark that stays otherwise.
    pub keeps: String,
    pub no: String,
}

pub(super) struct Other {
    pub by: String,
    pub words: String,
    pub texts: Vec<(String, String)>,
    pub at: String,
    /// Why it no longer counts, in the program's sentence.
    pub why: Option<String>,
}

impl MarksView {
    /// **Why no marks are drawn**, with what the press before it did, and
    /// the words that it did not keep still in their boxes.
    pub fn failed(kinds: &[MarkKind], failed: &Failed, pressed: Pressed) -> MarksView {
        let kind = |mark: String| kinds.iter().find(|kind| kind.mark == mark);
        let open = pressed.open.and_then(kind).zip(pressed.unsaved);
        MarksView {
            failed: Some(pressed.failed.unwrap_or_else(|| plain(&failed.said()))),
            done: pressed.done,
            open: open.map(|(kind, unsaved)| Open {
                mark: kind.mark.clone(),
                words: plain(&kind.words),
                boxes: boxes(kind, &Words::default(), Some(&unsaved)),
            }),
            ..MarksView::default()
        }
    }

    /// **The marks of the turn as `person` sees them.** `none` is the
    /// program's sentence for a turn that takes no mark.
    pub fn of(
        kinds: &[MarkKind],
        judged: &[Judged],
        turn: &str,
        person: &str,
        none: Option<String>,
        pressed: Pressed,
    ) -> MarksView {
        let mine = Mine::of(judged, turn, person);
        // Without a word from the press, the last that this person made.
        let latest = || {
            let last = mine.0.values().max_by_key(|mark| mark.at_wall_ms);
            last.map(|mark| mark.mark.clone())
        };
        // Words that were not kept stay on the page, though their mark is gone.
        let stays = |mark: &String| mine.has(mark) || pressed.unsaved.is_some();
        let open = pressed.open.filter(stays).or_else(latest);
        let kind = |name: &str| kinds.iter().find(|kind| kind.mark == name);
        let open = open.as_deref().and_then(kind);
        let question = pressed.asks.and_then(|Asks { mark, back, drops }| {
            let kind = kind(&mark)?;
            let old = match back {
                true => kind,
                false => kinds.iter().find(|k| {
                    k.mark != kind.mark && kind.replaces.contains(&k.mark) && mine.has(&k.mark)
                })?,
            };
            let (new, stays) = (plain(&kind.words), plain(&old.words));
            let (act, says, yes) = match back {
                true => (
                    "gone",
                    format!("These words go when {new} is taken back:"),
                    format!("Take back {new}"),
                ),
                false => (
                    "sure",
                    format!(
                        "{new} takes the place of {stays}, and these words of yours would go with it:"
                    ),
                    format!("Mark it {new}"),
                ),
            };
            Some(Question {
                says,
                shown: shown_as(&drops),
                drops,
                act,
                mark,
                yes,
                keeps: old.mark.clone(),
                no: format!("Keep {stays}"),
            })
        });
        // One that was given up keeps its place only where it stands, and so
        // does the one that a replay makes itself.
        let offered = |k: &&MarkKind| !k.retired && k.mark != REPLAY || mine.has(&k.mark);
        let offered = kinds.iter().filter(offered);
        let buttons = offered.enumerate().map(|(n, kind)| Button {
            mark: kind.mark.clone(),
            words: plain(&kind.words),
            key: (n < 9).then_some(n + 1),
            on: mine.has(&kind.mark),
        });
        MarksView {
            buttons: match none {
                None => buttons.collect(),
                Some(_) => Vec::new(),
            },
            open: open.map(|kind| Open {
                mark: kind.mark.clone(),
                words: plain(&kind.words),
                boxes: boxes(kind, &mine.words_of(kind), pressed.unsaved.as_ref()),
            }),
            done: pressed.done,
            failed: pressed.failed.as_deref().map(plain),
            question,
            others: judged
                .iter()
                .filter(|j| j.mark.turn == turn)
                .filter_map(|j| other(j, kinds, person))
                .collect(),
            none,
        }
    }
}

/// The boxes of the reader's own words, each as it was typed: one that was
/// made plain would lose its marks with the next change.
fn boxes(kind: &MarkKind, kept: &Words, unsaved: Option<&Words>) -> Vec<TextBox> {
    let of = |text: &MarkText| {
        let was = kept.at(&text.member).to_owned();
        let sent = unsaved.and_then(|words| words.0.get(&text.member));
        TextBox {
            member: text.member.clone(),
            words: plain(&text.words),
            text: sent.unwrap_or(&was).clone(),
            was,
        }
    };
    kind.texts.iter().map(of).collect()
}

/// **A mark that another person made, or one that no longer counts**, a mark
/// of the reader's own among the latter: the turn holds other lines than it
/// was made on. A taking back that found nothing is no mark.
fn other(judged: &Judged, kinds: &[MarkKind], person: &str) -> Option<Other> {
    let refused = judged.state == "refused" && judged.reason.as_deref() != Some("not_in_force");
    if !refused && (!judged.stands() || judged.is_of(person)) {
        return None;
    }
    let mark = &judged.mark;
    let kind = kinds.iter().find(|kind| kind.mark == mark.mark);
    let texts = kind.into_iter().flat_map(|kind| &kind.texts);
    let texts = texts.filter_map(|text| {
        let words = mark.text(&text.member)?;
        Some((plain(&text.words), plain(words)))
    });
    let at = DateTime::from_timestamp_millis(mark.at_wall_ms);
    Some(Other {
        by: plain(&mark.by),
        words: called(kinds, &mark.mark),
        texts: texts.collect(),
        at: at.map_or(String::new(), |at| {
            at.format("%-d %B %Y, %H:%M UTC").to_string()
        }),
        why: judged.why.as_deref().filter(|_| refused).map(plain),
    })
}

/// **What the list says of the marks**: for each run the turns that are
/// marked, and for each of these the marks in force, whoever made them.
#[derive(Default)]
pub(super) struct Listed(HashMap<String, HashMap<String, Vec<String>>>);

impl Listed {
    pub fn of<'a>(kinds: &[MarkKind], judged: impl Iterator<Item = &'a Judged> + Clone) -> Listed {
        let mut runs: HashMap<String, HashMap<String, Vec<String>>> = HashMap::new();
        // In the order of the buttons, each once.
        for kind in kinds {
            for j in judged.clone().filter(|j| j.stands()) {
                if j.mark.mark != kind.mark {
                    continue;
                }
                let turns = runs.entry(j.mark.run.clone()).or_default();
                let words = turns.entry(j.mark.turn.clone()).or_default();
                let called = plain(&kind.words);
                if !words.contains(&called) {
                    words.push(called);
                }
            }
        }
        Listed(runs)
    }

    /// How many turns of the run are marked.
    pub fn marked(&self, run: &str) -> usize {
        self.0.get(run).map_or(0, HashMap::len)
    }

    pub fn on(&self, run: &str, turn: &str) -> Option<String> {
        Some(self.0.get(run)?.get(turn)?.join(", "))
    }
}
