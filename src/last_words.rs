//! conforms: web-a-refused-start-shows-the-parts-last-words
//!
//! **What a part of the agent wrote last before it ended** (Spec 6.6): the
//! `last_word` of a `fault` on the agent's trace, said as a sentence. The
//! coordinator keeps the last line a process of the agent wrote and puts it
//! in the fault's account (`toddwbucy/WeaverAgent`, `weaver-coordinator` at
//! `5c4083e`): beside `organ` where that one process died, and by the
//! process's name where the run was unwound. The loop's program, started
//! afresh and failing, has it beside `reason`. A further model's (`organ`
//! `consult`) is said by its `name`, and stands under `consults` where the run
//! was unwound (`weaver-coordinator`'s `engine.rs` and `lifecycle.rs`).
//!
//! **Read from the listener's window and never stored**, cut at
//! [`STDERR_BOUND`] and escaped where it is drawn, as admin's own words are.
//! Nothing here reads it for its meaning.

use std::time::Duration;

use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;

use crate::link::frames::{Took, VerbOutcome};
use crate::store::alerts::{STDERR_BOUND, bounded};
use crate::traceview::{TraceEvent, TraceViews};

/// How long a refused `load` waits for its fault to cross the link: the
/// answer and the trace come by two ways, and either may be first.
pub const FAULT_WAIT: Duration = Duration::from_secs(2);

/// How many sentences are shown at most, the latest.
const SHOWN: usize = 4;

/// The parts of the agent whose last line the coordinator keeps, by the
/// word its account names each with, and as a page calls them.
const PARTS: [(&str, &str); 3] = [
    ("spu", "The model's process"),
    ("gate", "The gate"),
    ("classify", "The classifier"),
];

/// A further model, as a page calls it by the name its agent declares.
fn further(name: &str) -> String {
    format!("The further model {name}")
}

/// The case of the loop's program that did not start again.
const LOOP_NOT_STARTED: &str = "loop_not_started";

/// A last line as a page shows it: a text as it is, a JSON object by its
/// members, cut at the bound. `None` for none or blanks.
fn text_of(word: &Value) -> Option<String> {
    let text = match word {
        Value::Null => return None,
        Value::String(text) => text.trim().to_owned(),
        Value::Object(members) => members
            .iter()
            .map(|(name, value)| match value.as_str() {
                Some(text) => format!("{name} {text}"),
                None => format!("{name} {value}"),
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    };
    if text.is_empty() {
        return None;
    }
    let kept = bounded(&text, STDERR_BOUND);
    Some(if kept.len() < text.len() {
        format!("{kept} (cut at {STDERR_BOUND} bytes)")
    } else {
        text
    })
}

/// **The sentences of one event**: none for any kind but `fault`, for a
/// fault with no last word, and for a part this server does not know.
fn of(event: &TraceEvent) -> Vec<String> {
    let fault = event.kind.as_deref() == Some("fault");
    let Some(payload) = event.raw.get("payload").filter(|_| fault) else {
        return Vec::new();
    };
    let account = &payload["account"];
    let word = &account["last_word"];
    let said = |who: &str, word: &Value| Some(format!("{who} wrote last: {}", text_of(word)?));
    if payload["case"] == LOOP_NOT_STARTED {
        return said("The loop's program", word).into_iter().collect();
    }
    // One further model's own fault names it beside `organ`.
    if account["organ"] == "consult" {
        let name = account["name"].as_str();
        return name
            .and_then(|name| said(&further(name), word))
            .into_iter()
            .collect();
    }
    let mut lines: Vec<String> = PARTS
        .iter()
        .filter_map(|(part, who)| match account["organ"].as_str() {
            Some(organ) if organ == *part => said(who, word),
            // The run's own unwinding: each process's line by its name.
            Some(organ) if PARTS.iter().all(|(p, _)| *p != organ) => said(who, word.get(part)?),
            _ => None,
        })
        .collect();
    // The unwinding holds the further models' lines by name under one member,
    // which no fault of one part's own has.
    let unwound = account["organ"]
        .as_str()
        .is_some_and(|organ| PARTS.iter().all(|(p, _)| *p != organ));
    if let Some(models) = word["consults"].as_object().filter(|_| unwound) {
        let each = |(name, word): (&String, &Value)| said(&further(name), word);
        lines.extend(models.iter().filter_map(each));
    }
    lines
}

/// The sentences of `events`, each once and at its latest place, the latest
/// [`SHOWN`].
fn all_of<'a>(events: impl Iterator<Item = &'a TraceEvent>) -> Vec<String> {
    let mut said: Vec<String> = Vec::new();
    for sentence in events.flat_map(of) {
        said.retain(|earlier| *earlier != sentence);
        said.push(sentence);
    }
    said.split_off(said.len().saturating_sub(SHOWN))
}

/// Whether `event` was written while the verb ran, by the appliance's own
/// clock on both sides.
fn within(event: &TraceEvent, took: Took) -> bool {
    event
        .raw
        .get("wall_ms")
        .and_then(Value::as_u64)
        .is_some_and(|at| {
            (took.started_ms..=took.started_ms.saturating_add(took.elapsed_ms)).contains(&at)
        })
}

/// **What the parts of a refused `load` wrote last**, waited for up to
/// [`FAULT_WAIT`]. **That load's own fault is known by its time**: the
/// service says when the verb started and how long it ran, and the trace
/// dates each event, both by the appliance's clock, so no older run's fault
/// is taken for it, whether replayed or live. Each sentence begins a line of
/// its own, to follow the answer's words. An answer that names no time says
/// nothing here.
pub async fn of_load(views: &TraceViews, agent: &str, outcome: &VerbOutcome) -> String {
    let lines = |said: Vec<String>| -> String { said.iter().map(|s| format!("\n{s}")).collect() };
    let Some(took) = outcome.took else {
        return String::new();
    };
    // Subscribed before the window is read, so nothing falls between.
    let Some(mut live) = views.subscribe(agent) else {
        return String::new();
    };
    let until = tokio::time::Instant::now() + FAULT_WAIT;
    loop {
        let window = views.snapshot(agent).unwrap_or_default();
        let said = all_of(window.iter().filter(|e| within(e, took)));
        if !said.is_empty() || tokio::time::Instant::now() >= until {
            return lines(said);
        }
        // The next fault with a last word, or events dropped here, which the
        // window holds.
        loop {
            match tokio::time::timeout_at(until, live.recv()).await {
                Ok(Ok(event)) if of(&event).is_empty() => {}
                Ok(Ok(_) | Err(RecvError::Lagged(_))) => break,
                Ok(Err(RecvError::Closed)) | Err(_) => return String::new(),
            }
        }
    }
}

/// **What the parts of the agent's latest run wrote last**, for its page:
/// gone from it once a later run's first event is in the window.
pub fn standing(views: &TraceViews, agent: &str) -> Vec<String> {
    let window = views.snapshot(agent).unwrap_or_default();
    let Some(latest) = window.iter().rev().find_map(|e| e.run.as_deref()) else {
        return Vec::new();
    };
    all_of(window.iter().filter(|e| e.run.as_deref() == Some(latest)))
}

/// **What admin wrote beside its answer**, cut as its answer page cuts it, on
/// a line of its own to follow the answer's words; empty where it wrote
/// nothing. `who` is admin by the page's own name for it.
pub fn beside(who: &str, outcome: &VerbOutcome) -> String {
    let wrote = outcome.stderr.as_deref().map(Value::from);
    match wrote.as_ref().and_then(text_of) {
        Some(text) => format!("\n{who} also wrote: {text}"),
        None => String::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// A `fault` of `run` at `wall_ms`, its account and case as given.
    pub(crate) fn fault(
        seq: u64,
        run: &str,
        wall_ms: u64,
        case: &str,
        account: Value,
    ) -> TraceEvent {
        TraceEvent {
            seq,
            mark: None,
            run: Some(run.into()),
            turn: None,
            kind: Some("fault".into()),
            raw: json!({"kind": "fault", "run": run, "wall_ms": wall_ms,
                        "payload": {"case": case, "account": account}}),
            replayed: false,
        }
    }

    fn said(case: &str, account: Value) -> Vec<String> {
        of(&fault(1, "r", 1, case, account))
    }

    /// **Each shape the coordinator writes is said, and nothing else is.**
    /// The first is the fault of a real load of 2026-12-30 whose model's
    /// process ended at its start.
    ///
    /// Perturbations (each measured 2026-12-30): read `last_word` whatever
    /// the kind, and another event is said; take the unwinding's object as
    /// one part's text, and both parts are said as one.
    #[test]
    fn a_parts_last_line_is_said_by_the_part_that_wrote_it() {
        let died = "organ_death_observed";
        assert_eq!(
            said(
                died,
                json!({"death": "channel closed, the run standing", "organ": "spu",
                       "last_word": {"start_refused": "the domain was not entered"}}),
            ),
            ["The model's process wrote last: start_refused the domain was not entered"]
        );
        assert_eq!(
            said(
                died,
                json!({"organ": "harness", "service-ended": "x",
                       "last_word": {"spu": "no card", "gate": " closed\n", "other": "z"}}),
            ),
            [
                "The model's process wrote last: no card",
                "The gate wrote last: closed"
            ]
        );
        assert_eq!(
            said(
                LOOP_NOT_STARTED,
                json!({"reason": "ended", "last_word": "SyntaxError"})
            ),
            ["The loop's program wrote last: SyntaxError"]
        );
        for account in [
            json!({"organ": "spu"}),
            json!({"organ": "spu", "last_word": null}),
            json!({"organ": "spu", "last_word": " \n"}),
            json!({"organ": "harness", "last_word": "a text of no part"}),
            json!({"last_word": "no organ"}),
        ] {
            assert!(said(died, account.clone()).is_empty(), "{account}");
        }
        let mut other = fault(1, "r", 1, died, json!({"organ": "spu", "last_word": "x"}));
        other.kind = Some("load".into());
        assert!(of(&other).is_empty());
        let long = said(
            died,
            json!({"organ": "gate", "last_word": "x".repeat(STDERR_BOUND + 1)}),
        );
        assert!(long[0].ends_with(&format!("(cut at {STDERR_BOUND} bytes)")));
    }

    /// **A further model's last line is said by its name**, from its own fault
    /// and from the unwinding of the run.
    ///
    /// Perturbation: take the `consult` branch out, and its own fault says
    /// nothing; read no `consults`, and the unwinding names no further model.
    #[test]
    fn a_further_models_last_line_is_said_by_its_name() {
        let died = "organ_death_observed";
        assert_eq!(
            said(
                died,
                json!({"organ": "consult", "name": "b",
                       "death": "its channel was lost in a consult", "last_word": "no card"}),
            ),
            ["The further model b wrote last: no card"]
        );
        assert_eq!(
            said(
                died,
                json!({"organ": "coordinator", "service-ended": "x",
                       "last_word": {"gate": "closed", "consults": {"b": {"said": "talks"}}}}),
            ),
            [
                "The gate wrote last: closed",
                "The further model b wrote last: said talks"
            ]
        );
    }

    /// **A sentence said again stands at its latest place**, so it is not
    /// cut off as an old one.
    ///
    /// Perturbation (measured 2026-12-30): keep a sentence's first place, and
    /// the first word is gone.
    #[test]
    fn a_sentence_said_again_stands_at_its_latest_place() {
        let words = ["a", "b", "c", "d", "a", "e"];
        let events: Vec<_> = words
            .iter()
            .map(|w| fault(1, "r", 1, "x", json!({"organ": "gate", "last_word": w})))
            .collect();
        let wanted = ["c", "d", "a", "e"].map(|w| format!("The gate wrote last: {w}"));
        assert_eq!(all_of(events.iter()), wanted);
    }

    /// **A fault is a load's own only by its time**, both ends of the verb
    /// among it.
    ///
    /// Perturbation (measured 2026-12-30): answer true for an event before
    /// the verb began, and an older run's fault is taken.
    #[test]
    fn a_fault_is_a_loads_own_by_its_time() {
        let took = Took {
            started_ms: 100,
            elapsed_ms: 50,
        };
        let at = |ms| within(&fault(1, "r", ms, "c", json!({})), took);
        assert_eq!([99, 100, 150, 151].map(at), [false, true, true, false]);
    }
}
