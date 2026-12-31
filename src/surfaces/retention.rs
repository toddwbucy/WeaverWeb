//! **"Data retention" on the trace store's page** (Spec 7.13): the time after
//! which an agent's traces are packed, what its first pack would hold, and
//! each run that is old enough and stays loose, with the reason. Everything
//! here is read from the catalog and the lengths of the run files. The one
//! write is an `operator` holder's change of the time, in the admin writes'
//! order.
//!
//! conforms: web-the-days-before-a-pack-are-an-operators

use std::path::PathBuf;

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::link::listener::Listener;
use crate::link::register::{Agent, CredentialState};
use crate::retention::{Choice, Why, choose};
use crate::run_bytes::loose_length;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::retention::{self, Retention};
use crate::store::trace_setting::Changed;
use crate::store::{AgentId, Store};
use crate::surfaces::hugging_face::bytes;
use crate::surfaces::reading::{Seams, fault, not_found, session_of, when};

/// The audit's action for a person's change of the time.
pub(super) const ACTION: &str = "trace_retention";
/// The most days that the page takes, about a hundred years.
const MOST: u32 = 36500;
/// How many of the runs that stay loose the page names.
const LEFT_SHOWN: usize = 100;
const RETIRED: &str = "This agent is retired: nothing more is packed.";
const NEEDS_NEWER: &str = "This needs a newer agent. The agent must be able to keep the save point that a pack ends at, and no agent can do that yet.";

/// **Whether the agent can keep a pack's save point** (Spec 7.13), without
/// which no pack is made and no time is set. The ask is not in WeaverAgent's
/// contract yet, so none can.
fn keeps_save_points(_: &Listener, _: &Agent) -> bool {
    #[cfg(test)]
    return KEEPS_FOR_TEST.with(|keeps| keeps.get());
    #[cfg(not(test))]
    false
}

#[cfg(test)]
thread_local! {
    pub(crate) static KEEPS_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Why no pack is made of the agent's runs, whatever its time; empty where
/// one can be.
fn never(seams: &Seams, row: &Agent) -> &'static str {
    if row.gate.state != CredentialState::Live && row.admin.state != CredentialState::Live {
        RETIRED
    } else if keeps_save_points(&seams.asker, row) {
        ""
    } else {
        NEEDS_NEWER
    }
}

/// The part of the page.
#[derive(Template)]
#[template(path = "trace_retention.html")]
pub(super) struct Pane {
    agent_id: String,
    operator: bool,
    /// Why no pack is made of this agent's runs, whatever the time.
    never: &'static str,
    /// The time that is set, or that nothing is packed.
    stands: String,
    /// Whether a time is set.
    on: bool,
    /// The days in the field: those asked for, else those set.
    field: String,
    /// What is wrong with the days asked for.
    wrong: &'static str,
    /// The days asked for, where they are a time that may be set.
    asked: Option<(u32, String)>,
    /// What the next pack holds, by the days asked for or set.
    first: String,
    /// How many runs are too young or have not ended.
    young: String,
    left: Vec<(String, String)>,
    /// How many more there are than are named.
    more: usize,
    version: i64,
}

/// Whole days, one the shortest.
fn days_of(text: &str) -> Option<u32> {
    let days = text.trim().parse().ok()?;
    (1..=MOST).contains(&days).then_some(days)
}

fn in_days(days: u32) -> String {
    match days {
        1 => "1 day".to_owned(),
        days => format!("{days} days"),
    }
}

fn in_runs(runs: usize) -> String {
    match runs {
        1 => "1 run".to_owned(),
        runs => format!("{runs} runs"),
    }
}

fn first_said(choice: &Choice, days: u32) -> String {
    let after = in_days(days);
    match &choice.next {
        None if (choice.left.len(), choice.young, choice.open) == (0, 0, 1) => {
            "Nothing to pack: this run has not ended.".to_owned()
        }
        None => format!("With {after}, nothing can be packed now."),
        Some(next) => format!(
            "With {after}, the next pack holds {}, {} before they are compressed. It ends at the save point of {}.",
            in_runs(next.runs.len()),
            bytes(next.bytes),
            when(next.ends),
        ),
    }
}

fn young_said(choice: &Choice) -> String {
    let said = |n, one: &str, more: &str| match n {
        0 => String::new(),
        1 => format!("1 run {one}."),
        n => format!("{n} runs {more}."),
    };
    let young = said(choice.young, "is not old enough", "are not old enough");
    let open = said(choice.open, "has not ended", "have not ended");
    format!("{young} {open}").trim().to_owned()
}

/// **The runs that stay, by name and reason, and how many more there are**:
/// first those with a reason of their own, since the others wait for them, and
/// of each kind the latest first.
pub(crate) fn named(left: &[(String, Why)]) -> (Vec<(String, String)>, usize) {
    let follows = |why: &Why| matches!(why, Why::Young(_) | Why::Waits(_) | Why::Later);
    let mut left: Vec<_> = left.iter().rev().collect();
    left.sort_by_key(|(_, why)| follows(why));
    let shown = left.iter().take(LEFT_SHOWN);
    let shown = shown.map(|(name, why)| (name.clone(), why.said()));
    (shown.collect(), left.len().saturating_sub(LEFT_SHOWN))
}

impl Pane {
    pub(super) async fn of(
        store: &Store,
        seams: &Seams,
        row: &Agent,
        operator: bool,
        asked: Option<&str>,
    ) -> anyhow::Result<Pane> {
        let id = &row.agent_id;
        let set = store.retention(id).await?;
        let days = set.as_ref().and_then(|set| set.days);
        let wanted = asked.map(days_of);
        let by = wanted.unwrap_or(days);
        let choice = match by {
            Some(by) => choice(store, seams.cfg.trace_store.clone(), id, by).await?,
            None => Choice::default(),
        };
        let never = never(seams, row);
        let (left, more) = named(&choice.left);
        Ok(Pane {
            agent_id: id.as_str().to_owned(),
            operator,
            never,
            stands: stands(set.as_ref(), never),
            on: days.is_some(),
            field: match (asked, days) {
                (Some(asked), _) => asked.chars().take(16).collect(),
                (None, Some(days)) => days.to_string(),
                (None, None) => String::new(),
            },
            wrong: match wanted {
                Some(None) => "Write a number of whole days, 1 or more.",
                _ => "",
            },
            asked: wanted
                .flatten()
                .filter(|&wanted| Some(wanted) != days)
                .map(|wanted| (wanted, in_days(wanted))),
            first: by.map_or_else(String::new, |by| first_said(&choice, by)),
            young: young_said(&choice),
            left,
            more,
            version: set.map_or(0, |set| set.version),
        })
    }
}

/// What is set, `never` saying why no pack is made whatever it is.
fn stands(set: Option<&Retention>, never: &str) -> String {
    match set {
        None => "Off. No time is set, so every trace stays as it is.".to_owned(),
        Some(set) => {
            let (by, at) = (&set.by, when(set.at));
            match set.days {
                Some(days) if !never.is_empty() => {
                    format!(
                        "Set to {} by {by} at {at}. Nothing is packed.",
                        in_days(days)
                    )
                }
                Some(days) => format!(
                    "Traces older than {} are packed. Set by {by} at {at}.",
                    in_days(days)
                ),
                None => format!("Off. Every trace stays as it is. Set by {by} at {at}."),
            }
        }
    }
}

/// The choice by `days`, each loose run's file measured as it stands.
async fn choice(store: &Store, dir: PathBuf, id: &AgentId, days: u32) -> anyhow::Result<Choice> {
    let mut runs = store.runs_to_pack(id).await?;
    let agent = id.as_str().to_owned();
    let chosen = tokio::task::spawn_blocking(move || {
        for run in runs.iter_mut().filter(|run| run.loose()) {
            run.held = loose_length(&dir, &agent, (&run.row.feed_id, run.row.run_n));
        }
        choose(&runs, days, chrono::Utc::now())
    });
    Ok(chosen.await?)
}

/// The form: the days, or none for off, and the version that the page read.
#[derive(serde::Deserialize)]
pub(super) struct DaysForm {
    days: Option<String>,
    version: String,
}

/// **A person's change of the time** (Spec 7.13): the form parsed (400); the
/// session; the grant, none answered as an unknown agent and an observer 403,
/// each one refusal record; a time refused 409 for an agent that cannot keep a
/// save point, before any record; then the first record and the write, which
/// checks the session and the grant again. Off is taken for every agent.
pub(super) async fn change(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    form: DaysForm,
) -> Response {
    let refused = |status: StatusCode, words: &'static str| (status, words).into_response();
    if !is_agent_id(&agent) {
        return refused(
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        );
    }
    let version = form.version.parse::<i64>().ok().filter(|v| *v >= 0);
    let Some(version) = version else {
        return refused(StatusCode::BAD_REQUEST, "the version is not a number");
    };
    let days = match form.days.as_deref().map(days_of) {
        None => None,
        Some(Some(days)) => Some(days),
        Some(None) => {
            return refused(
                StatusCode::BAD_REQUEST,
                "the days are not a whole number, 1 or more",
            );
        }
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    let roles = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => roles,
        Err(e) => return fault(e),
    };
    let refusal = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent sets when its traces are packed",
        ))
    } else {
        None
    };
    let target = Target::Agent(id.as_str());
    if let Some((status, why)) = refusal {
        return match store.audit_refusal(principal, target, ACTION, why).await {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => refused(status, why),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    if days.is_some() {
        match store.agent(&id).await {
            Ok(Some(row)) => match never(seams, &row) {
                "" => {}
                never => return refused(StatusCode::CONFLICT, never),
            },
            Ok(None) => return not_found(),
            Err(e) => return fault(e),
        }
    }
    let first = match store.audit_first(principal, target, ACTION).await {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let person = &session.person_id;
    let landed = retention::change(
        &store,
        session.session_id,
        person,
        &id,
        days,
        version,
        &first,
    )
    .await;
    let unknown = crate::store::commit::outcome_unknown(&landed);
    if !matches!(landed, Ok(Changed::Done)) && !unknown {
        let _ = store.audit_outcome(&first, false).await;
    }
    match landed {
        Ok(Changed::Done) => {
            let page = format!("/agents/{}/trace/store#data-retention", id.as_str());
            (StatusCode::SEE_OTHER, [(header::LOCATION, page)]).into_response()
        }
        Ok(Changed::AuthorityGone) => refused(
            StatusCode::FORBIDDEN,
            "your session or your operator grant ended before the change",
        ),
        Ok(Changed::Stale) => refused(
            StatusCode::CONFLICT,
            "the time changed since you read it; load the page again",
        ),
        Err(e) => fault(e),
    }
}
