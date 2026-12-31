//! conforms: web-a-mark-is-one-press-and-no-words-are-lost
//!
//! **One press beside the open turn** (Spec 6.7): a mark made or taken back,
//! or its words kept. The analysis program writes each line and this server
//! adds it as it came (Spec 7.14). The file is held from the reading of what
//! stands until the last line is on the disk, and a page that was drawn
//! before another one wrote is told so before it writes over a word.

use std::collections::HashMap;
use std::path::Path;

use axum::http::StatusCode;
use tokio::time::Instant;

use super::analysis::{Seams, WAITS};
use super::analysis_marks::{Asks, Judged, Mine, Pressed, Words, called, were_shown};
use super::analysis_plan::REPLAY;
use super::gate::Session;
use crate::analysis::{Failed, MarkKind};
use crate::conversations::Conversation;
use crate::deadline;
use crate::marks::Writing;
use crate::store::AgentId;

/// Said where a line did not reach the disk.
const NOT_WRITTEN: &str = "This could not be written to the disk, so it is not saved. Weaver Web's own log says why: ask who keeps the server.";
/// Said where the words are of a mark that went meanwhile, in another window.
const GONE: &str = "This mark was taken back or replaced in another window, so these words are not saved. Press the mark to save it with them.";

/// Said of a conversation whose trace is on its way out.
const GOING: &str =
    "The trace of this conversation is being dropped, so it takes no more marks. Nothing is saved.";

/// Said to a page drawn before the box below the marks came.
const NOT_BY_A_MARK: &str = "A turn is replayed by the button under the marks, which makes this mark itself. Load this page again to see it.";

/// Said where a box was written in another window since its page was drawn.
fn written_meanwhile(unseen: &[(String, String)]) -> String {
    let there: Vec<String> = unseen
        .iter()
        .map(|(name, words)| format!("{name}: {words}"))
        .collect();
    format!(
        "Your words are not saved: other ones were written here in another window since. Save again to put yours in their place. They are: {}",
        there.join(" / ")
    )
}

/// What a button asks.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    /// The mark, or its words opened where it stands.
    Press,
    /// The mark, though words go with the one that it replaces.
    Sure,
    /// The words in the boxes.
    Save,
    /// The mark taken back.
    Back,
    /// The mark taken back, though it has words.
    Gone,
    /// Nothing: the question is answered with no.
    Keep,
}

/// Why nothing, or not all, was kept.
enum Lost {
    Program(Failed),
    Disk(std::io::Error),
    Going,
}

/// The turn, the person and their agent's file.
struct Desk<'a> {
    seams: &'a Seams,
    id: &'a AgentId,
    conversation: &'a Conversation,
    turn: &'a str,
    person: &'a Session,
    /// What the form carries of the words that its question showed.
    shown: Option<&'a str>,
    /// The press begins a replay, and no other makes the mark for one.
    replays: bool,
}

/// **What a form asks for, done**, or none where it names no act or no mark
/// that there is. A refusal of the program's answers 409 and a failure 503,
/// each with the words that were typed still in their boxes.
pub(super) async fn press(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    person: &Session,
    kinds: &[MarkKind],
    form: &HashMap<String, String>,
) -> Option<(StatusCode, Pressed)> {
    let kind = |mark: &String| kinds.iter().find(|kind| kind.mark == *mark);
    let acts = [
        ("press", Act::Press),
        ("sure", Act::Sure),
        ("save", Act::Save),
        ("back", Act::Back),
        ("gone", Act::Gone),
        ("keep", Act::Keep),
    ];
    let (act, asked) = acts
        .iter()
        .find_map(|(name, act)| Some((*act, form.get(*name)?)))?;
    let asked = kind(asked)?;
    let desk = Desk {
        seams,
        id,
        conversation,
        turn,
        person,
        shown: form.get("shown").map(String::as_str),
        replays: false,
    };
    Some(desk.press(act, asked, kinds, form).await)
}

/// **The mark that a replay needs, made or taken back** by the press that
/// begins one and by no other: whether a line was written for it. One that the
/// person made before stands already, and one that has words by now stays.
pub(super) async fn replay_mark(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    person: &Session,
    stands: bool,
) -> Result<bool, String> {
    let kinds = seams.program.mark_kinds().await.map_err(|e| e.said())?;
    let kind = kinds.iter().find(|kind| kind.mark == REPLAY);
    let kind = kind.ok_or("The analysis program knows no mark for a replay.")?;
    let desk = Desk {
        seams,
        id,
        conversation,
        turn,
        person,
        shown: None,
        replays: true,
    };
    let act = if stands { Act::Press } else { Act::Gone };
    let (status, pressed) = desk.press(act, kind, &kinds, &HashMap::new()).await;
    match pressed.failed {
        None if status == StatusCode::OK => Ok(pressed.asks.is_none() && pressed.done.is_some()),
        failed => Err(failed.unwrap_or_else(|| "The mark for a replay was not made.".to_owned())),
    }
}

impl Desk<'_> {
    /// The act done, or why not, with the words that came with it.
    async fn press(
        &self,
        act: Act,
        asked: &MarkKind,
        kinds: &[MarkKind],
        form: &HashMap<String, String>,
    ) -> (StatusCode, Pressed) {
        let kind = |mark: &String| kinds.iter().find(|kind| kind.mark == *mark);
        let open = form.get("open").and_then(kind);
        let sent = open.map_or_else(Default::default, |open| Words::sent(open, form));
        let changed = sent.1.clone();
        let mut pressed = Pressed::default();
        let done = self.done(act, asked, open, kinds, sent, &mut pressed).await;
        let status = match done {
            Ok(()) if pressed.failed.is_some() => StatusCode::CONFLICT,
            Ok(()) => StatusCode::OK,
            Err(lost) => {
                let (status, said) = match lost {
                    Lost::Program(failed @ Failed::Refused { .. }) => {
                        (StatusCode::CONFLICT, failed.said())
                    }
                    Lost::Program(failed) => (StatusCode::SERVICE_UNAVAILABLE, failed.said()),
                    Lost::Going => (StatusCode::CONFLICT, GOING.to_owned()),
                    Lost::Disk(e) => {
                        tracing::error!("a mark was not written: {}", e.kind());
                        (StatusCode::SERVICE_UNAVAILABLE, NOT_WRITTEN.to_owned())
                    }
                };
                // What was typed and is not kept stays where it was typed.
                if let Some(open) = open {
                    let lost = pressed.done.is_none() && !changed.is_empty();
                    pressed.unsaved = Some(changed).filter(|_| lost);
                    pressed.open = Some(open.mark.clone());
                }
                pressed.failed = Some(match pressed.done.take() {
                    Some(kept) => format!("{kept} What you pressed was not done. {said}"),
                    None => said,
                });
                status
            }
        };
        (status, pressed)
    }
}

/// The marks of one run, held to its record.
pub(super) async fn judged_of(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    file: &Path,
) -> Result<Vec<Judged>, Failed> {
    let record = conversation.record(&seams.trace_store, id);
    let options = ["--run", &conversation.run, "--brief"];
    let args = ["marks", spelled(file)?];
    let answer = seams
        .program
        .ask_of(&args, vec![record], &options, None)
        .await?;
    answer.of("mark")
}

/// What the file alone says of every mark in it.
pub(super) async fn every(seams: &Seams, file: &Path) -> Result<Vec<Judged>, Failed> {
    let answer = seams.program.ask(&["marks", spelled(file)?], None).await?;
    answer.of("mark")
}

pub(super) fn spelled(file: &Path) -> Result<&str, Failed> {
    file.to_str()
        .ok_or_else(|| Failed::Broke("the marks file's path is no text".to_owned()))
}

impl Desk<'_> {
    async fn done(
        &self,
        act: Act,
        asked: &MarkKind,
        open: Option<&MarkKind>,
        kinds: &[MarkKind],
        (drawn, changed): (Words, Words),
        pressed: &mut Pressed,
    ) -> Result<(), Lost> {
        pressed.open = Some(asked.mark.clone());
        let file = self.seams.marks.writing(self.id);
        let file = deadline::before(file, Instant::now() + WAITS).await;
        let mut file = file
            .map_err(|_| Lost::Program(Failed::Busy))?
            .map_err(Lost::Disk)?;
        // Asked with the file held, as [`crate::marks::Marks::goes`] says.
        if self.seams.marks.is_going(self.id, &self.conversation.run) {
            return Err(Lost::Going);
        }
        let mut judged = self.standing(&file).await?;
        let words = called(kinds, &asked.mark);
        let own = open.is_some_and(|open| open.mark == asked.mark);
        let typed = !changed.is_empty();

        // **Words typed for the open mark are kept first**, whichever button
        // is pressed, but for one that makes or takes back this very mark:
        // they go with it below.
        if let Some(open) = open.filter(|_| typed) {
            let mine = Mine::of(&judged, self.turn, &self.person.person_id);
            let stands = mine.has(&open.mark);
            let below = own
                && match act {
                    Act::Press | Act::Sure => !stands,
                    Act::Back | Act::Gone => stands,
                    Act::Save | Act::Keep => false,
                };
            if !below {
                let kept = mine.words_of(open);
                let unseen = kept.unseen(open, &drawn, &changed);
                let lost = match (stands, unseen.is_empty()) {
                    (false, _) => Some(GONE.to_owned()),
                    (true, false) => Some(written_meanwhile(&unseen)),
                    (true, true) => None,
                };
                if lost.is_some() {
                    pressed.open = Some(open.mark.clone());
                    pressed.unsaved = Some(changed);
                    pressed.failed = lost;
                    return Ok(());
                }
                let whole = kept.with(changed.clone());
                self.add(&mut file, open, Some(&whole)).await?;
                let saved = called(kinds, &open.mark);
                pressed.done = Some(format!("{saved} is saved with its words."));
                judged = self.standing(&file).await?;
            }
        }

        let mine = Mine::of(&judged, self.turn, &self.person.person_id);
        let stands = mine.has(&asked.mark);
        match act {
            Act::Keep | Act::Save => {}
            Act::Back | Act::Gone if !stands => {
                pressed.open = None;
                pressed.done = Some(format!("{words} did not stand here any more."));
            }
            Act::Back | Act::Gone => {
                let mut goes = mine.words_of(asked);
                let mut drops = Vec::new();
                if own {
                    // Words of another window's go too, though this one's
                    // boxes were emptied over them.
                    drops = goes.unseen(asked, &drawn, &changed);
                    goes = goes.with(changed.clone());
                }
                drops.extend(goes.named(asked));
                if self.asks_first(act, &drops) {
                    pressed.asks = Some(Asks {
                        mark: asked.mark.clone(),
                        back: true,
                        drops,
                    });
                    pressed.unsaved = Some(changed).filter(|_| own && typed);
                    return Ok(());
                }
                self.add(&mut file, asked, None).await?;
                pressed.open = None;
                pressed.done = Some(format!("{words} is taken back."));
            }
            // It stands already: its words are opened, and nothing is written.
            Act::Press | Act::Sure if stands => {}
            Act::Press | Act::Sure if asked.mark == REPLAY && !self.replays => {
                pressed.open = open.map(|open| open.mark.clone());
                pressed.failed = Some(NOT_BY_A_MARK.to_owned());
            }
            Act::Press | Act::Sure => {
                let (mut taken, mut drops) = mine.moved_to(asked, kinds);
                if own {
                    drops.extend(taken.unseen(asked, &drawn, &changed));
                }
                if self.asks_first(act, &drops) {
                    pressed.asks = Some(Asks {
                        mark: asked.mark.clone(),
                        back: false,
                        drops,
                    });
                    pressed.open = open.map(|open| open.mark.clone());
                    pressed.unsaved = Some(changed).filter(|_| own && typed);
                    return Ok(());
                }
                if own {
                    taken = taken.with(changed);
                }
                self.add(&mut file, asked, Some(&taken)).await?;
                pressed.done = Some(match asked.texts.is_empty() {
                    true => format!("{words} is saved."),
                    false => format!("{words} is saved. You can add words."),
                });
            }
        }
        Ok(())
    }

    /// **Whether these words are asked about before they go**: always at a
    /// first press, and at a yes where the question showed others, since
    /// another window may have written since it was drawn.
    fn asks_first(&self, act: Act, drops: &[(String, String)]) -> bool {
        let answered = matches!(act, Act::Sure | Act::Gone);
        !(drops.is_empty() || answered && were_shown(drops, self.shown))
    }

    async fn standing(&self, file: &Writing) -> Result<Vec<Judged>, Lost> {
        let judged = judged_of(self.seams, self.id, self.conversation, file.path());
        judged.await.map_err(Lost::Program)
    }

    /// **One line, by the program, added as it came**: the mark with these
    /// words, or without any the mark taken back.
    async fn add(
        &self,
        file: &mut Writing,
        kind: &MarkKind,
        words: Option<&Words>,
    ) -> Result<(), Lost> {
        let mut options = vec![
            "--run",
            &self.conversation.run,
            "--turn",
            self.turn,
            "--as",
            &kind.mark,
            "--by",
            &self.person.name,
            "--by-id",
            &self.person.person_id,
        ];
        options.extend(match words {
            Some(_) => &["--texts", "-"][..],
            None => &["--withdraw"][..],
        });
        let record = self.conversation.record(&self.seams.trace_store, self.id);
        let words = words.map(Words::json);
        let answer = self
            .seams
            .program
            .ask_of(&["mark"], vec![record], &options, words.as_deref());
        let answer = answer.await.map_err(Lost::Program)?;
        let mut lines = answer.lines();
        let (Some(line), None) = (lines.next(), lines.next()) else {
            let how = "its answer to `mark` is not one line";
            tracing::error!("the analysis program failed: {how}");
            return Err(Lost::Program(Failed::Broke(how.to_owned())));
        };
        file.add(line).await.map_err(Lost::Disk)
    }
}
