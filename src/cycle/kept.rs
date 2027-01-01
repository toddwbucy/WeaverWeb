//! **What the agent's state keeps of an event** (Spec 6.5), read from the
//! election the event's own run was loaded with: the `tee` of its `load`
//! event. It is said by the election and by no look into the state, so it is
//! what the state is to hold, and a run whose state lost events says that
//! elsewhere.
//!
//! The rule is WeaverAgent's own: `distill` in `crates/weaver-trace/src/tee.rs`
//! and `weaver-trace-Spec` section 11, at the commit `Cargo.toml` pins. Which
//! kinds never reach state, reach it whole or reach it with no words is
//! theirs, and is restated here because the record does not say it.

use serde_json::Value;

use super::at;
use crate::traceview::TraceEvent;

/// The kinds no election carries: `distill` in `crates/weaver-trace/src/tee.rs`
/// answers none for each, whatever was elected. `tool.files` is newer than the
/// pin, and an agent that writes it keeps it from state there.
const NEVER: [&str; 3] = ["save_point", "admin.act", "tool.files"];
/// The kinds that cross with no member of their payload.
const NO_WORDS: [&str; 2] = ["turn.path", "match"];
/// The kinds that cross whole under every election. A `message.system` of
/// no turn does too.
const WHOLE: [&str; 7] = [
    "message.restored",
    "state.write",
    "state.clear",
    "state.append",
    "state.change",
    "state.remove",
    "conversation.set",
];
/// What a `turn.started` crosses with under every election, where it stands.
const STARTED: [&str; 3] = ["source", "loop", "conversation"];

/// **The election of one run**, as its `load` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Election {
    /// The run had a state member. Without one nothing is kept.
    state: bool,
    all_kinds: bool,
    /// Each kind elected by name, with its payload paths.
    keys: Vec<(String, Vec<String>)>,
    /// The kinds the operator's rules read.
    ruled: Vec<String>,
}

/// **What the state keeps of one event.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// Every member of its payload.
    Whole,
    /// These members of its payload, by their paths.
    Members(Vec<String>),
    /// That it happened, and no member of its payload.
    Happened,
    /// Nothing: it stands in the trace alone.
    Nothing,
    /// The window does not hold the run's `load`, or that names no election.
    Unknown,
}

impl Election {
    /// The election a `load` event names. None where it names none, or one
    /// not of the shape read here, so nothing is claimed of it.
    pub fn of(load: &TraceEvent) -> Option<Election> {
        let tee = at(&load.raw, "tee")?;
        let kinds = |member: &str| -> Option<Vec<(String, Vec<String>)>> {
            tee.get(member)?
                .as_array()?
                .iter()
                .map(|entry| {
                    let paths = entry.get("paths")?.as_array()?;
                    let paths = paths.iter().map(|p| p.as_str().map(str::to_owned));
                    Some((
                        entry.get("kind")?.as_str()?.to_owned(),
                        paths.collect::<Option<Vec<_>>>()?,
                    ))
                })
                .collect()
        };
        Some(Election {
            // A record from before the member had the state it elected for.
            state: at(&load.raw, "state_member").and_then(Value::as_bool) != Some(false),
            all_kinds: tee.get("all_kinds")?.as_bool()?,
            keys: kinds("keys")?,
            // Absent in a record from before the operator's rules.
            ruled: match tee.get("carried") {
                None => Vec::new(),
                Some(_) => kinds("carried")?
                    .into_iter()
                    .map(|(kind, _)| kind)
                    .collect(),
            },
        })
    }

    /// Whether a rule of the operator's reads events of this kind, so one
    /// may have made a row of it.
    pub fn ruled(&self, kind: &str) -> bool {
        self.state && self.ruled.iter().any(|k| k == kind)
    }

    /// What the state keeps of `event`.
    pub fn kept(&self, event: &TraceEvent) -> Kept {
        let kind = event.kind.as_deref().unwrap_or("");
        if !self.state || NEVER.contains(&kind) {
            return Kept::Nothing;
        }
        if WHOLE.contains(&kind) || (kind == "message.system" && event.turn.is_none()) {
            return Kept::Whole;
        }
        let elected = self.keys.iter().find(|(k, _)| k == kind);
        let mut members: Vec<String> = Vec::new();
        if kind == "turn.started" {
            members.extend(STARTED.iter().map(|m| (*m).to_owned()));
        }
        let always = members.iter().any(|m| at(&event.raw, m).is_some());
        if !self.all_kinds && elected.is_none() && !always && !self.ruled(kind) {
            return Kept::Nothing;
        }
        if NO_WORDS.contains(&kind) {
            return Kept::Happened;
        }
        for path in elected.iter().flat_map(|(_, paths)| paths) {
            if !members.contains(path) {
                members.push(path.clone());
            }
        }
        members.retain(|m| at(&event.raw, m).is_some());
        if members.is_empty() {
            Kept::Happened
        } else {
            Kept::Members(members)
        }
    }
}

impl Kept {
    /// The word on the card's pill.
    pub fn label(&self) -> &'static str {
        match self {
            Kept::Whole | Kept::Members(_) => "kept in state",
            Kept::Happened => "noted in state",
            Kept::Nothing => "trace only",
            Kept::Unknown => "not known",
        }
    }

    /// What is kept, as the end of the mark's sentence.
    pub fn said(&self) -> String {
        match self {
            Kept::Whole => "state keeps all of it".to_owned(),
            Kept::Members(members) => format!("state keeps its {}", listed(members)),
            Kept::Happened => "state keeps that it happened, and none of its words".to_owned(),
            Kept::Nothing => "it stays in the trace only".to_owned(),
            Kept::Unknown => {
                "the window does not hold what this run was loaded with, so what state keeps of it is not known here"
                    .to_owned()
            }
        }
    }
}

/// `a`, `a and b`, `a, b and c`.
fn listed(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}
