//! conforms: web-what-goes-of-the-save-points-is-said-before-it-is-asked
//!
//! **The save points on the agent, on the trace store's page** (Spec 7.13;
//! the operator contract's section 8.22): how many of its last states the
//! agent keeps, each save point with who marked it, and a person's own mark,
//! put and taken off. The page draws what the agent said last, with its time,
//! and asks nothing of it. Each press is one ask, whose answer the row holds.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};

use crate::link::admin_service::{KEEP_MAX, OWNER_PERSON};
use crate::link::frames::{VerbFault, VerbOutcome};
use crate::link::keeping::{KeptBack, PersonKeeps};
use crate::link::listener::{Asker, Listener, VerbError, never_ran};
use crate::link::prompt_box::SavePointsBack;
use crate::link::register::Agent;
use crate::store::keeping::{KeptRow, Point};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{Seams, fault, not_found, readable, when};

/// How many save points the page names, beside those that are marked.
const SHOWN: usize = 50;

/// How long a press waits for the agent's answer.
const WAITS: Duration = Duration::from_secs(30);

const NEEDS_NEWER: &str =
    "This needs a newer agent, or its admin does not grant it: this agent takes no such ask.";
const AWAY: &str = "The agent is not connected, so nothing can be asked of it now.";
const WRONG: &str = "Write a whole number, 1 to 1000.";

/// **What a press came to**, a word of the page's own address: each has one
/// sentence, and any other word none.
const SAID: [(&str, &str); 9] = [
    (
        "gone",
        "The agent no longer has that save point, so nothing was marked.",
    ),
    (
        "full",
        "The agent holds 100 marks already, and takes no more. Take one off, or delete a pack that you no longer need: each pack holds one.",
    ),
    ("away", AWAY),
    ("newer", NEEDS_NEWER),
    (
        "late",
        "The agent has not answered yet. Ask it again for its save points to see what stands.",
    ),
    (
        "unwritten",
        "It is done at the agent, and Weaver Web could not write its answer down, so what stands here is from before. Ask the agent again for its save points.",
    ),
    ("busy", "The agent is at something else now. Ask it again."),
    (
        "failed",
        "Weaver Web could not ask the agent, so nothing changed. Try again.",
    ),
    (
        "refused",
        "The agent refused it, and nothing changed. The open alerts and its operations log say more.",
    ),
];

/// **Whether the agent takes the ask now**: none where it is not connected.
pub(super) fn takes(asker: &Listener, id: &AgentId) -> Option<bool> {
    asker.takes_keeps(id)
}

struct Line {
    sha256: String,
    /// Enough of the digest to tell one from another.
    short: String,
    taken: String,
    marked: String,
    /// The person's own mark stands on it.
    own: bool,
    /// A load can restore it.
    loadable: bool,
    /// It may go at the end of the next clean unload.
    goes: bool,
}

/// The part of the page.
#[derive(Template)]
#[template(path = "kept_points.html")]
pub(super) struct Pane {
    agent_id: String,
    /// Whether the reader's roles carry the ask.
    may: bool,
    /// Whether they carry the ask for the list.
    lists: bool,
    /// Why nothing can be asked now; empty where it can.
    never: &'static str,
    /// What a press before this page came to.
    said: &'static str,
    stands: String,
    field: String,
    wrong: &'static str,
    /// The number asked about, where it is another than the one that stands.
    asked: Option<u64>,
    /// What goes with that number, and when.
    goes: String,
    lines: Vec<Line>,
    more: usize,
    /// The agent never gave its list.
    unlisted: bool,
}

/// **The save points that may go at the end of the next clean unload** where the
/// agent keeps its last `keep` states: the ones past them that nobody marked,
/// that unload's own counted among the kept. The agent counts several of the
/// same state as one, which its list does not say, so fewer may go. Of a
/// list that was cut these are the ones it names, and what it leaves out is
/// older and goes before them.
fn going<'a>(points: &'a [Point], row: &KeptRow, keep: u64) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let unmarked = points
        .iter()
        .rev()
        .filter(|p| p.loadable && row.owners(&p.sha256).next().is_none())
        .map(|p| p.sha256.as_str())
        .filter(|sha256| seen.insert(*sha256));
    let kept = usize::try_from(keep).unwrap_or(usize::MAX);
    unmarked.skip(kept.saturating_sub(1)).collect()
}

/// **The list that a count is of, and whether the agent may have run since**
/// (#693): a save point that it took after its list is not counted, so more may
/// go than the count says.
fn counted_from(agent: &Agent, listed: DateTime<Utc>) -> String {
    let loaded = agent.load_state.as_deref().is_some_and(|s| s != "unloaded");
    let changed = agent.load_state_at.is_some_and(|at| at > listed);
    let since = match loaded || changed {
        true => " It may have run since, so more may go.",
        false => "",
    };
    format!(
        " This is counted from the list that the agent gave at {}.{since}",
        when(listed)
    )
}

fn goes_said(row: Option<&KeptRow>, keep: u64) -> String {
    let when = "Nothing is removed now.";
    let Some((row, points)) = row.and_then(|row| Some((row, row.points.as_ref()?))) else {
        return format!(
            "{when} Which ones go is not known, since the agent has not listed its save points here. They go at the end of the next clean unload."
        );
    };
    let goes = going(points, row, keep).len();
    if row.cut {
        let listed = match goes {
            0 => "none".to_owned(),
            n => format!("at most {n}"),
        };
        return format!(
            "{when} How many go at the end of the next clean unload is not known here, since the agent has older ones that its list leaves out. The oldest that nobody marked go first, and of those in the list {listed}."
        );
    }
    match goes {
        0 => format!("{when} No save point goes at the end of the next clean unload."),
        1 => format!(
            "{when} At the end of the next clean unload at most 1 save point goes, the oldest that nobody marked."
        ),
        n => format!(
            "{when} At the end of the next clean unload at most {n} save points go, the oldest that nobody marked."
        ),
    }
}

/// Who marked a save point, in a person's words, `packs` naming each number
/// that this server drew.
fn marked(
    owners: impl Iterator<Item = impl AsRef<str>>,
    packs: &HashMap<String, String>,
) -> String {
    let who = |owner: &str| match (owner, packs.get(owner)) {
        (OWNER_PERSON, _) => "a person".to_owned(),
        (_, Some(named)) => named.clone(),
        _ => "Weaver Web".to_owned(),
    };
    let owners: Vec<_> = owners.map(|owner| who(owner.as_ref())).collect();
    owners.join(", ")
}

impl Pane {
    pub(super) async fn of(
        store: &Store,
        seams: &Seams,
        row: &Agent,
        person: &str,
        asked: Option<&str>,
        said: Option<&str>,
    ) -> anyhow::Result<Pane> {
        let id = &row.agent_id;
        let verbs = store.verbs_on(person, id).await?;
        let may = verbs.contains("keep-save-points");
        let kept = store.kept_points(id).await?;
        let packs = store.packs(id).await?;
        let mut packs: HashMap<String, String> = packs
            .into_iter()
            .map(|p| (p.pack_id, format!("pack {}", p.count)))
            .collect();
        let ahead = store.marks_ahead(id).await?.into_iter();
        packs.extend(ahead.map(|m| match m.waits() {
            true => (m.pack_id, "the next pack".to_owned()),
            false => (m.pack_id, "a pack that is not made now".to_owned()),
        }));
        let keep = kept.as_ref().and_then(|kept| kept.keep).map(u64::from);
        let wanted = asked.map(|n| {
            n.trim()
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=KEEP_MAX).contains(n))
        });
        let number = wanted.flatten().filter(|&n| Some(n) != keep);
        let points = kept.as_ref().and_then(|kept| kept.points.as_deref());
        let going = match (kept.as_ref(), points, number.or(keep)) {
            (Some(kept), Some(points), Some(keep)) => going(points, kept, keep),
            _ => HashSet::new(),
        };
        let mut lines: Vec<Line> = points
            .unwrap_or_default()
            .iter()
            .rev()
            .zip(kept.iter().cycle())
            .map(|(point, kept)| Line {
                short: point.sha256.chars().take(12).collect(),
                taken: when(point.taken),
                marked: marked(kept.owners(&point.sha256), &packs),
                own: kept.owners(&point.sha256).any(|o| o == OWNER_PERSON),
                loadable: point.loadable,
                goes: going.contains(point.sha256.as_str()),
                sha256: point.sha256.clone(),
            })
            .collect();
        let every = lines.len();
        let mut unmarked = 0;
        lines.retain(|line| {
            unmarked += usize::from(line.marked.is_empty());
            unmarked <= SHOWN || !line.marked.is_empty()
        });
        Ok(Pane {
            agent_id: id.as_str().to_owned(),
            may,
            lists: verbs.contains("list-save-points"),
            never: match takes(&seams.asker, id) {
                Some(true) => "",
                Some(false) => NEEDS_NEWER,
                None => AWAY,
            },
            said: SAID
                .iter()
                .find(|(word, _)| Some(*word) == said)
                .map_or("", |(_, said)| said),
            stands: stands(kept.as_ref()),
            field: match (asked, keep) {
                (Some(asked), _) => asked.chars().take(16).collect(),
                (None, Some(keep)) => keep.to_string(),
                (None, None) => String::new(),
            },
            wrong: match wanted {
                Some(None) => WRONG,
                _ => "",
            },
            goes: number.map_or_else(String::new, |n| {
                let listed = kept.as_ref().and_then(|kept| kept.listed_at);
                let from = listed.map_or_else(String::new, |at| counted_from(row, at));
                goes_said(kept.as_ref(), n) + &from
            }),
            asked: number,
            more: every - lines.len(),
            unlisted: points.is_none(),
            lines,
        })
    }
}

/// What the agent said last, and when.
fn stands(kept: Option<&KeptRow>) -> String {
    match kept {
        None => "The agent has not said here how many save points it keeps.".to_owned(),
        Some(row) => match row.keep {
            None => format!(
                "As of {}, the agent did not say how many it keeps.",
                when(row.said_at)
            ),
            Some(1) => format!(
                "The agent keeps its last state, as it said at {}.",
                when(row.said_at)
            ),
            Some(keep) => format!(
                "The agent keeps its last {keep} states, as it said at {}. Save points of the same state count as one.",
                when(row.said_at)
            ),
        },
    }
}

/// The press: a number to keep, a mark put or taken off, or a new listing.
#[derive(serde::Deserialize)]
pub(super) struct KeepForm {
    act: String,
    #[serde(default)]
    value: String,
}

enum Press {
    List,
    Keeps(PersonKeeps),
}

impl KeepForm {
    fn press(&self) -> Option<Press> {
        let keeps = match self.act.as_str() {
            "list" => return Some(Press::List),
            "keep" => PersonKeeps::number(self.value.parse().ok()?),
            "mark" => PersonKeeps::mark(&self.value, true),
            "unmark" => PersonKeeps::mark(&self.value, false),
            _ => None,
        };
        keeps.map(Press::Keeps)
    }
}

/// The word of a refusal, which is the agent's own answer that nothing changed.
fn refused(outcome: &VerbOutcome) -> &'static str {
    let kind = outcome.answer.as_ref().and_then(|a| a.get("kind"));
    match kind.and_then(|kind| kind.as_str()) {
        Some("invocation_in_flight") => "busy",
        _ => "refused",
    }
}

/// **A person's press** (Spec 7.13): the form parsed (400), the reader as every
/// page's, and then one ask with its own checks and records. Its answer is the
/// page again, with a sentence where it was not done. An ask that is not
/// answered in time goes on, and the row holds its answer. **Where the row could
/// not take an answer the page says so**, and shows no older one as the state
/// after the press.
pub(super) async fn press(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    form: KeepForm,
) -> Response {
    let Some(press) = form.press() else {
        return (
            StatusCode::BAD_REQUEST,
            "the ask is not a number of save points, a mark, or a listing",
        )
            .into_response();
    };
    let (session, id, _) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let said_at = async || anyhow::Ok(store.kept_points(&id).await?.map(|row| row.said_at));
    let before = match said_at().await {
        Ok(before) => before,
        Err(e) => return fault(e),
    };
    let by = Asker::session(session.session_id, session.person_id.clone());
    let (asker, of) = (seams.asker.clone(), id.clone());
    let asked = tokio::spawn(async move {
        match press {
            Press::List => asker
                .save_points_for_person(&by, &of)
                .await
                .map(|b| match b {
                    SavePointsBack::Listed(_) => "",
                    SavePointsBack::Refused(outcome) => refused(&outcome),
                }),
            Press::Keeps(keeps) => asker
                .keep_for_person(&by, &of, keeps)
                .await
                .map(|b| match b {
                    KeptBack::Kept(_) => "",
                    KeptBack::NotHere => "gone",
                    KeptBack::Full => "full",
                    KeptBack::Refused(outcome) => refused(&outcome),
                }),
        }
    });
    let word = match tokio::time::timeout(WAITS, asked).await {
        Err(_) => "late",
        Ok(Err(_)) => "late",
        // The door writes the row before it hands the answer over.
        Ok(Ok(Ok(""))) => match said_at().await {
            Ok(now) if now != before => "",
            _ => "unwritten",
        },
        Ok(Ok(Ok(word))) => word,
        Ok(Ok(Err(e))) => match e {
            VerbError::NoGrant => return not_found(),
            VerbError::NotGranted { .. } => {
                return (StatusCode::FORBIDDEN, e.to_string()).into_response();
            }
            VerbError::NotConnected | VerbError::Lost => "away",
            VerbError::OutsideCeiling { .. } => "newer",
            VerbError::Unanswered => "late",
            VerbError::Fault(fault) if fault.kind == VerbFault::BUSY => "busy",
            VerbError::Fault(fault) if never_ran(&fault) => "refused",
            // Whether it was done is not known.
            VerbError::Fault(_) => "late",
            VerbError::Busy | VerbError::Shed => "busy",
            _ => "failed",
        },
    };
    let said = match word {
        "" => String::new(),
        word => format!("?said={word}"),
    };
    let page = format!("/agents/{}/trace/store{said}#save-points", id.as_str());
    (StatusCode::SEE_OTHER, [(header::LOCATION, page)]).into_response()
}
