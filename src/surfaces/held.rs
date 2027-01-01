//! conforms: web-a-held-turns-panel-draws-each-button-only-where-every-condition-holds
//!
//! **A held turn's panel, in the agent's chat** (Spec 6.3, s107c): above the
//! composer, while a hold stands in the server's view. It says what held
//! the turn, a loop's tripwire or its hold step (WeaverAgent #814); it holds
//! the English with each risky word marked where the record carries it, its
//! STE beside it where the record carries one with each expected verb the
//! STE lacks listed under it (the operator's approval of 2026-12-16), the
//! deadline as text, and Release and Refuse as two plain forms. **Each button is drawn only where every condition
//! holds**, otherwise disabled with why: admin-con connected, the
//! connection's ceiling naming the button's line, the person's grant on the
//! agent carrying it, and admin-con having stated `hold`. The fourth, a hold
//! standing, is the panel's own: no hold, no panel. Hiding a button is
//! presentation: the ask checks again.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};

use crate::link::admin_service::HeldAnswer;
use crate::link::hold::{self, HeldBy, Hold, Stretch};
use crate::link::listener::Listener;
use crate::link::register::Agent;

/// **One of the panel's two buttons**: drawn, or disabled with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Button {
    pub(crate) drawn: bool,
    pub(crate) why: String,
}

/// **The panel as the chat draws it.**
#[derive(Debug, Clone)]
pub(crate) struct HeldPanel {
    pub(crate) agent_id: String,
    pub(crate) run: String,
    pub(crate) turn: String,
    /// What held the turn, said in one sentence.
    pub(crate) by: &'static str,
    /// The English, each risky word marked, where the record carries it.
    pub(crate) english: Option<Vec<Stretch>>,
    /// The STE, where the record carries it.
    pub(crate) ste: Option<String>,
    /// **Each expected verb the STE lacks**, under it, one line per risky
    /// row whose verb the STE does not hold.
    pub(crate) lacks: Vec<String>,
    /// The deadline as text, `held until 13:42:10 UTC`.
    pub(crate) until: String,
    /// The deadline in Unix milliseconds, which the chat's script counts
    /// down to.
    pub(crate) deadline_ms: u64,
    pub(crate) lapsed: bool,
    /// Where the server asks an answer again on `busy`, what it asks.
    pub(crate) asking: Option<String>,
    /// What the last answer to this hold said.
    pub(crate) said: Option<String>,
    pub(crate) release: Button,
    pub(crate) refuse: Button,
}

/// **Why a button for `line` is disabled**, the first condition that fails
/// in the order the Spec lists them, or none where every one holds.
fn why_not(
    row: &Agent,
    granted: &BTreeSet<String>,
    takes_holds: Option<bool>,
    line: &str,
) -> Option<String> {
    if !row.admin.connected || takes_holds.is_none() {
        return Some(crate::surfaces::ADMIN_CON_AWAY.to_owned());
    }
    if !crate::surfaces::reading::live_ceiling(row)
        .iter()
        .any(|v| v == line)
    {
        return Some(format!("the connection's ceiling does not name {line}"));
    }
    if !granted.contains(line) {
        return Some(format!("your roles on this agent do not carry {line}"));
    }
    if takes_holds == Some(false) {
        return Some(
            "admin-con did not state the hold capability: it speaks a version below 9".to_owned(),
        );
    }
    None
}

fn button(
    row: &Agent,
    granted: &BTreeSet<String>,
    takes_holds: Option<bool>,
    line: &str,
) -> Button {
    match why_not(row, granted, takes_holds, line) {
        Some(why) => Button { drawn: false, why },
        None => Button {
            drawn: true,
            why: String::new(),
        },
    }
}

/// **Each expected verb the STE lacks**: the risky rows whose verb is not
/// a whole word of the STE, as `expected "remove" (for "wipe"), not in the
/// STE`.
fn lacks(ste: &str, hold: &Hold) -> Vec<String> {
    hold.risky
        .iter()
        .filter(|r| {
            !hold::marked(
                ste,
                &[hold::Risky {
                    word: r.verb.clone(),
                    verb: String::new(),
                }],
            )
            .iter()
            .any(|s| s.marked)
        })
        .map(|r| {
            format!(
                "expected \"{}\" (for \"{}\"), not in the STE",
                r.verb, r.word
            )
        })
        .collect()
}

/// **What held the turn**, as the panel says it.
fn by_said(by: HeldBy) -> &'static str {
    match by {
        HeldBy::Tripwire => {
            "The agent's tripwire held this turn: its English holds a risky word that its STE came out without."
        }
        HeldBy::Hold => {
            "A hold step of the agent's loop held this turn: it holds every turn of its source until a person answers, and its record carries none of the turn's text."
        }
        HeldBy::Unknown => "The agent's loop held this turn.",
    }
}

/// **The panel for the agent's hold**, where one stands in the server's
/// view, for a person whose grants on it are `granted`, at `now`.
pub(crate) fn panel_of(
    listener: &Listener,
    row: &Agent,
    granted: &BTreeSet<String>,
    now: DateTime<Utc>,
) -> Option<HeldPanel> {
    let hold = listener.hold(&row.agent_id)?;
    let takes_holds = listener.takes_holds(&row.agent_id);
    let asking = hold.asking.map(|a| {
        format!(
            "The agent's service is busy: the server asks {} again every 2 s until a final answer or the hold clears, until 30 s past its deadline.",
            a.line()
        )
    });
    Some(HeldPanel {
        agent_id: row.agent_id.as_str().to_owned(),
        by: by_said(hold.by),
        english: hold
            .english
            .as_deref()
            .map(|e| hold::marked(e, &hold.risky)),
        lacks: hold
            .ste
            .as_deref()
            .map(|s| lacks(s, &hold))
            .unwrap_or_default(),
        ste: hold.ste.clone(),
        until: hold.until_said(),
        deadline_ms: hold.deadline_wall_ms,
        lapsed: hold.lapsed(now),
        asking,
        said: hold.said.clone(),
        release: button(row, granted, takes_holds, HeldAnswer::Release.line()),
        refuse: button(row, granted, takes_holds, HeldAnswer::Refuse.line()),
        run: hold.run,
        turn: hold.turn,
    })
}
