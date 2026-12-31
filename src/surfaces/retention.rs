//! **"Data retention" on the trace store's page** (Spec 7.13): the time after
//! which an agent's traces are packed, what its first pack would hold, and
//! each run that is old enough and stays loose, with the reason. Everything
//! here is read from the catalog and the lengths of the run files. The one
//! write is an `operator` holder's change of the time, in the admin writes'
//! order.
//!
//! conforms: web-the-days-before-a-pack-are-an-operators

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};

use crate::link::listener::Listener;
use crate::link::register::{Agent, CredentialState};
use crate::pack_ahead::{A_DAY, due, needs, room, runs};
use crate::retention::{
    Choice, Next, Run, Why, can_end, choose_to, made_since, on_its_line, sealed_by,
};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::mark_ahead::AheadRow;
use crate::store::pack::{PackRow, PackState};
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
const NEEDS_NEWER: &str = "This needs a newer agent, or its admin does not grant it. The agent must be able to keep the save point that a pack ends at.";
const AWAY: &str = "The agent is not connected, so it is not known whether it can keep the save point that a pack ends at.";

/// **Whether the agent can keep a pack's save point** (Spec 7.13), without
/// which no pack is made and no time is set; none where it is not connected.
pub(crate) fn keeps_save_points(asker: &Listener, id: &AgentId) -> Option<bool> {
    asker.takes_keeps(id)
}

/// Why no pack is made of the agent's runs, whatever its time; empty where
/// one can be.
fn never(seams: &Seams, row: &Agent) -> &'static str {
    if row.gate.state != CredentialState::Live && row.admin.state != CredentialState::Live {
        return RETIRED;
    }
    match keeps_save_points(&seams.asker, &row.agent_id) {
        Some(true) => "",
        Some(false) => NEEDS_NEWER,
        None => AWAY,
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
    /// The save point that the next pack is to end at, and what is said of it.
    ahead: Vec<String>,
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
        let marks = store.marks_ahead(id).await?;
        let dir = &seams.cfg.trace_store;
        let (runs, read) = match by.is_some() || !marks.is_empty() {
            true => runs(store, dir, id).await?,
            false => (Vec::new(), Ok(())),
        };
        let held = store.kept_points(id).await?;
        // A pack ends at a save point that the agent holds. Of one that it made
        // after its last list, and where it never gave one, that is not known.
        let listed = held.as_ref().and_then(|held| held.listed_at);
        let marked = marks.iter().find(|mark| mark.waits()).map(|m| &*m.seal);
        let stands_there = |seal: &str| match (&held, listed) {
            (Some(held), Some(at)) => {
                held.stands(seal) == Some(true)
                    || marked == Some(seal)
                    || made_since(&runs, seal, at)
            }
            _ => true,
        };
        let chosen = |by| choose_to(&runs, by, chrono::Utc::now(), &stands_there);
        // A drive that is away says nothing of a run or its mark.
        let free = read.and_then(|()| room(dir));
        let by = by.filter(|_| free.is_ok());
        let choice = by.map_or_else(Choice::default, chosen);
        let packs = store.packs(id).await?;
        let never = never(seams, row);
        let days_by = days.map(|days| by.unwrap_or(days));
        let mut ahead = match free {
            Ok(_) => ahead_said(&marks, &runs, &packs, days_by, choice.next.as_ref(), never),
            Err(_) => vec![UNREAD.to_owned()],
        };
        if let (None, Some(by), true, true) = (&choice.next, by, ahead.is_empty(), never.is_empty())
        {
            let later = chosen(0).next;
            let ends = later.map(|next| {
                let first = sealed_by(&runs, &next.seal);
                first.map_or(next.ends, |(_, ends)| ends)
            });
            ahead.extend(ends.map(|ends| later_said(ends, due(ends, by, &packs))));
        }
        // The last pack of all, where it was not made and none was begun since.
        let last = packs.iter().max_by_key(|pack| pack.began_at);
        if let Some(pack) = last.filter(|pack| pack.state == PackState::NotMade)
            && let (Some(why), true) = (&pack.why, days.is_some())
        {
            ahead.push(match pack.sealed_at {
                Some(at) => format!(
                    "The pack that was sealed at {} was taken apart again: {why}. Its traces stand in files of their own.",
                    when(at)
                ),
                None => format!(
                    "The pack that was begun at {} was not made: {why}. Its traces stay as they are.",
                    when(pack.began_at)
                ),
            });
        }
        if let (Some(next), Ok(free)) = (&choice.next, free) {
            let need = needs(next);
            if free < need {
                ahead.push(format!(
                    "There is too little room for it: {} are free where the traces stand, and {} have to be before a pack begins.",
                    bytes(free),
                    bytes(need)
                ));
            }
        }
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
            ahead,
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

const UNREAD: &str = "The files of the traces cannot be read now, so nothing is said of the next pack and none begins.";

/// **Where no save point is old enough yet**: the one that the agent is asked
/// to keep once these days are set, and when the pack is made.
fn later_said(ends: DateTime<Utc>, due: DateTime<Utc>) -> String {
    format!(
        "The newest save point that a pack can end at is the one of {}. The agent is asked to keep it, and the next pack is made on {} or soon after.",
        when(ends),
        when(due),
    )
}

/// **What is said of the mark ahead** (Spec 7.13): which save point it is on,
/// when its pack comes, and that it goes where none comes.
fn ahead_said(
    marks: &[AheadRow],
    runs: &[Run],
    packs: &[PackRow],
    days: Option<u32>,
    next: Option<&Next>,
    never: &str,
) -> Vec<String> {
    // Nothing is asked of an agent that is retired.
    if never == RETIRED {
        return Vec::new();
    }
    let of = |mark: &AheadRow| match sealed_by(runs, &mark.seal) {
        Some((_, ends)) => format!("the save point of {}", when(ends)),
        None => format!("the save point {}", &mark.seal[..12]),
    };
    let mut said = Vec::new();
    for mark in marks {
        let point = of(mark);
        if let Some((why, at)) = &mark.refused
            && days.is_some()
            && never.is_empty()
            && chrono::Utc::now() - *at < A_DAY
        {
            said.push(format!(
                "No save point is kept for the next pack: {why}. Weaver Web tries again a day after {}.",
                when(*at)
            ));
            continue;
        }
        if mark.goes() || mark.waits() && (days.is_none() || !can_end(runs, &mark.seal)) {
            said.push(format!(
                "The agent was asked to keep {point} for a pack that is not made now. Weaver Web asks it to let go of that, until it answers."
            ));
            continue;
        }
        let sealed = sealed_by(runs, &mark.seal);
        let (Some(days), true, Some((run, ends))) = (days, mark.waits(), sealed) else {
            continue;
        };
        // A pack that ends at another save point may come first, or hold it.
        let key = (run.row.feed_id.clone(), run.row.run_n);
        let another = next.filter(|next| next.seal != mark.seal);
        if another.is_some_and(|next| next.runs.contains(&key)) {
            continue;
        }
        let (now, mut due) = (chrono::Utc::now(), due(ends, days, packs));
        if another.is_none() && due <= now {
            // Its time has come. What the pack holds is said above already, and
            // here what it still waits for.
            said.push(match mark.stands {
                Some(_) => format!("The agent keeps {point} for the next pack, whose time has come."),
                None => format!(
                    "The agent was asked to keep {point} for the next pack, and has not answered yet. The pack is made once it has."
                ),
            });
        } else {
            let mut which = "The next pack";
            if another.is_some() {
                (which, due) = ("A later pack", due.max(now + A_DAY));
            }
            let keeps = match mark.stands {
                Some(_) => "The agent keeps it until then",
                None => "The agent was asked to keep it until then, and has not answered yet",
            };
            let comes = when(due);
            let comes = match never {
                "" => format!("is made on {comes} or soon after"),
                _ => format!("can be made from {comes} on"),
            };
            said.push(format!("{which} ends at {point} and {comes}. {keeps}."));
        }
        if !on_its_line(runs, &mark.seal) {
            said.push("The agent did not go on from that save point: it was taken back to an older one, or it began anew. This pack holds the traces of the line that it left. A later one holds those of the line that it is on now.".to_owned());
        }
    }
    said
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
