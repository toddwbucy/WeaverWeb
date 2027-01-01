//! conforms: web-a-pack-is-deleted-whole-by-a-person
//!
//! **The packs of an agent's old traces, on its trace store's page** (Spec
//! 7.13): the list, what the page says of a run that is in one, and a person's
//! deletion of one, which says first what goes with it. A conversation's drop
//! (Spec 7.11) says the same of its marks and of the later conversations that
//! need it, so those words live here too.

use std::path::Path;

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use super::analysis;
use super::hugging_face::bytes;
use super::reading::{Seams, fault, not_found, session_of, when};
use crate::link::admin_service::sha256_hex;
use crate::packing::{self, Asked, LOOSE_STAY, delete as delete_pack};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::catch::{Looked, RunRow};
use crate::store::identity::is_agent_id;
use crate::store::pack::{Deleting, PackRow, PackShown, PackState};
use crate::store::{AgentId, Store};

/// The packs that the page lists.
const SHOWN: i64 = 100;
/// The later conversations that are named before a deletion.
const NAMED: usize = 20;
/// The audit's action for a person's deletion of a pack.
pub(super) const ACTION: &str = "trace_pack_delete";

/// "Packs" on the trace store's page.
#[derive(Template)]
#[template(path = "packs.html")]
pub(super) struct Pane {
    agent_id: String,
    operator: bool,
    packs: Vec<Line>,
    /// How many earlier ones there are.
    more: u64,
    /// What is said of each file that stands of a pack that was not made.
    kept: Vec<String>,
}

/// **The files that stand of packs that were not made**, each said with the
/// room that it takes and the reason of its row. One that cannot be looked at is
/// said as such, and only one that is known to be gone is left out: one that is
/// not in the packs' folder while that folder stands.
async fn files_kept(store: &Store, id: &AgentId, dir: &Path) -> anyhow::Result<Vec<String>> {
    let mut kept = Vec::new();
    for row in store.packs_kept(id).await? {
        let (dir, agent, pack) = (dir.to_owned(), id.clone(), row.pack_id.clone());
        let looked =
            tokio::task::spawn_blocking(move || packing::stands(&dir, agent.as_str(), &pack));
        let takes = match looked.await? {
            Ok(Some(length)) => {
                format!("its file {}.tar still takes {}", row.pack_id, bytes(length))
            }
            Ok(None) => continue,
            Err(e) => {
                tracing::error!(agent = %id.as_str(), pack = %row.pack_id, "the file of a pack that was not made could not be looked at: {e}");
                format!(
                    "whether its file {}.tar still stands, and what it takes, could not be checked",
                    row.pack_id
                )
            }
        };
        kept.push(format!(
            "A pack could not be made at {}, and {takes}. Why it was not made: {}",
            row.ended.map(when).unwrap_or_default(),
            row.why.unwrap_or_default()
        ));
    }
    Ok(kept)
}

struct Line {
    pack_id: String,
    count: u32,
    runs: u64,
    plain: String,
    packed: String,
    sealed: String,
    says: String,
    /// Whether an operator may delete it now.
    stands: bool,
}

impl Line {
    fn of(pack: PackShown, retired: bool) -> Line {
        let row = &pack.row;
        let by = pack.deleted_by.as_deref().unwrap_or("a person");
        let says = match (row.state, &row.deletion) {
            (PackState::Making, _) => "being made".to_owned(),
            (PackState::Missing, _) => format!(
                "missing since {}: its file is not in the trace store, is another one or cannot be read. Put it back.",
                row.missing_since.map(when).unwrap_or_default()
            ),
            (PackState::Deleting, Some(d)) => {
                format!("being deleted, asked by {by} at {}", when(d.since))
            }
            (PackState::Deleted, Some(d)) => {
                let kept = match row.mark_off {
                    Some(_) => "",
                    // Nothing is asked of one that is retired.
                    None if retired => "",
                    None => {
                        " The agent still keeps its save point. Weaver Web asks it to let go of that, until it answers."
                    }
                };
                format!(
                    "deleted by {by} at {}.{kept}",
                    when(d.done.unwrap_or(d.since))
                )
            }
            _ => match (row.loose_gone_at, row.sealed_at) {
                (None, Some(at)) => format!(
                    "sealed. The files it was made from stay until {}.",
                    when(at + LOOSE_STAY)
                ),
                _ => "sealed".to_owned(),
            },
        };
        Line {
            stands: matches!(row.state, PackState::Sealed | PackState::Missing),
            pack_id: row.pack_id.clone(),
            count: row.count,
            runs: pack.runs,
            plain: bytes(pack.plain),
            packed: row.file.as_ref().map_or_else(String::new, |f| bytes(f.0)),
            sealed: row.sealed_at.map(when).unwrap_or_default(),
            says,
        }
    }
}

impl Pane {
    /// None where the agent has no pack.
    pub(super) async fn of(
        store: &Store,
        id: &AgentId,
        operator: bool,
        dir: &Path,
    ) -> anyhow::Result<Option<Pane>> {
        let (packs, every) = store.packs_shown(id, SHOWN).await?;
        let retired = crate::pack_ahead::retired(store, id).await?;
        let kept = files_kept(store, id, dir).await?;
        Ok((every > 0 || !kept.is_empty()).then(|| Pane {
            kept,
            agent_id: id.as_str().to_owned(),
            operator,
            more: every - packs.len() as u64,
            packs: packs
                .into_iter()
                .map(|pack| Line::of(pack, retired))
                .collect(),
        }))
    }
}

/// **What the page says of a run by its pack**, in place of "kept".
pub(super) fn run_said(pack: &PackRow) -> String {
    let n = pack.count;
    match pack.state {
        PackState::Making => "being packed".to_owned(),
        PackState::Missing => format!(
            "lost with pack {n}, missing since {}",
            pack.missing_since.map(when).unwrap_or_default()
        ),
        PackState::Deleting | PackState::Deleted => format!("with pack {n}"),
        PackState::Sealed | PackState::NotMade => format!("in pack {n}"),
    }
}

/// **What a person is told before traces go** (Spec 7.11, 7.13): how many of
/// their turns are marked, and which later conversations need them.
#[derive(Default)]
pub(super) struct Told {
    pub says: Vec<String>,
    /// Whether a turn is marked, or that is not known: the marks stay then.
    pub marks: Option<bool>,
    /// The word for it that the person's answer carries, so that another state
    /// of things is asked about anew; empty where there is nothing to say.
    pub word: String,
    /// The conversations that this was read from: the drop is made only while
    /// none began since.
    pub looked: Option<Looked>,
}

/// What a person reads whose drop was not made for that.
pub(super) const CHANGED: &str = "What goes with it changed since you were asked: a conversation began, or a file is missing or there again. Nothing was deleted. Load the page again and ask once more.";

/// In a word: the marks could not be read.
const NOT_KNOWN: &str = "not-known";

impl Told {
    /// Of `gone`, each run with its feed's place, as `whole` is called on the
    /// page: "this conversation", "this pack".
    pub(super) async fn of(
        store: &Store,
        analysis: &analysis::Seams,
        id: &AgentId,
        gone: &[(i32, RunRow)],
        whole: &str,
    ) -> Told {
        let mut told = Told::default();
        let runs: Vec<&str> = gone
            .iter()
            .filter_map(|(_, row)| row.run_id.as_deref())
            .collect();
        match analysis::turns_marked(analysis, id, &runs).await {
            Ok(0) => {}
            Ok(n) => {
                let turns = match n {
                    1 => "1 turn".to_owned(),
                    n => format!("{n} turns"),
                };
                let is = if n == 1 { "is" } else { "are" };
                told.says.push(format!("{turns} of {whole} {is} marked."));
                (told.marks, told.word) = (Some(true), n.to_string());
            }
            Err(failed) => {
                told.says.push(format!(
                    "Whether turns of {whole} are marked is not known. {}",
                    super::unshown::plain(&failed.said())
                ));
                (told.marks, told.word) = (Some(false), NOT_KNOWN.to_owned());
            }
        }
        // A replay is no conversation, and none stands under it.
        let talks: Vec<_> = gone
            .iter()
            .filter(|(_, row)| row.facts.replay.is_none())
            .cloned()
            .collect();
        let later = analysis::stand_under(store, analysis, id, &talks, &mut told.looked).await;
        if let Some(says) = later_said(later) {
            let digest = sha256_hex(says.as_bytes());
            told.word = format!("{}+{}", told.word, &digest[..16]);
            told.says.push(says);
        }
        told
    }
}

fn later_said(later: Result<analysis::Later, crate::analysis::Failed>) -> Option<String> {
    let later = match later {
        Ok(later) => later,
        Err(failed) => {
            return Some(format!(
                "Whether a later conversation took its standing instructions from it is not known. {}",
                super::unshown::plain(&failed.said())
            ));
        }
    };
    let count = later.names.len();
    let named = later.names.iter().take(NAMED).map(String::as_str);
    let named = super::unshown::plain(&named.collect::<Vec<_>>().join(", "));
    let and = match count.saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let needs = match count {
        0 => String::new(),
        1 => format!(
            "A later conversation took its standing instructions from it: {named}. No turn of that one can be replayed after this either."
        ),
        _ => format!(
            "{count} later conversations took their standing instructions from it: {named}{and}. No turn of those can be replayed after this either."
        ),
    };
    let unread = match later.unread {
        true => {
            "Not every later conversation was looked at, since there is too much of them. Whether the others took their standing instructions from it is not known."
        }
        false => "",
    };
    let says = format!("{needs} {unread}").trim().to_owned();
    (!says.is_empty()).then_some(says)
}

/// The form: the pack, and what the person was told of it.
#[derive(serde::Deserialize)]
pub(super) struct DeleteForm {
    pack: Option<String>,
    /// The [`word`](Told::word) that [`Asks`] showed, or none before it did.
    told: Option<String>,
}

/// **Asked before a pack is deleted**, always.
#[derive(Template)]
#[template(path = "pack_delete.html")]
struct Asks {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    count: u32,
    holds: String,
    says: Vec<String>,
    /// As [`Told::marks`].
    marks: Option<bool>,
    missing: bool,
    pack: String,
    told: String,
}

fn holds(runs: &[(i32, RunRow)]) -> String {
    let name = |(place, row): &(i32, RunRow)| {
        let stands = || format!("run {} of feed {place}", row.run_n);
        super::unshown::plain(&row.run_id.clone().unwrap_or_else(stands))
    };
    match runs {
        [] => "It holds no run.".to_owned(),
        [one] => format!("It holds 1 run: {}.", name(one)),
        [first, .., last] => format!(
            "It holds {} runs, from {} to {}.",
            runs.len(),
            name(first),
            name(last)
        ),
    }
}

fn is_pack_id(text: &str) -> bool {
    let hex = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
    text.strip_prefix("tp-")
        .is_some_and(|n| n.len() == 16 && n.bytes().all(hex))
}

const GONE: &str =
    "the pack does not stand: it is being made or deleted, or was deleted; load the page again";

/// **A person's deletion of a pack** (Spec 7.13), in the admin writes' order:
/// the form parsed (400); the session; the grant, none answered as an unknown
/// agent (404) and one without `operator` 403, each one refusal record; the
/// agent and the pack resolved (unknown: 404, no record); a pack that does not
/// stand 409, before any record; a server with no trace store 503; **then the
/// person is told what goes with it**, until the form names just that; then the
/// first record and the deletion, which goes on though the person is gone. It
/// answers 303 to the trace store's page, or 202 where the files take longer
/// than the page waits.
pub(super) async fn delete(
    store: Store,
    (seams, analysis): (&Seams, &analysis::Seams),
    headers: HeaderMap,
    agent: String,
    form: DeleteForm,
) -> Response {
    let refused = |status: StatusCode, why: &'static str| (status, why).into_response();
    if !is_agent_id(&agent) {
        return refused(
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        );
    }
    let Some(pack_id) = form.pack.filter(|pack| is_pack_id(pack)) else {
        return refused(
            StatusCode::BAD_REQUEST,
            "the pack asked for is not of its number's shape",
        );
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
    let target = Target::Agent(id.as_str());
    let roles = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => roles,
        Err(e) => return fault(e),
    };
    let refusal = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent deletes a pack of its traces",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refusal {
        return match store.audit_refusal(principal, target, ACTION, why).await {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => refused(status, why),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let pack = match store.pack(&pack_id).await {
        Ok(Some(pack)) if pack.agent_id == id.as_str() => pack,
        Ok(_) => return refused(StatusCode::NOT_FOUND, "the agent has no such pack"),
        Err(e) => return fault(e),
    };
    if !matches!(pack.state, PackState::Sealed | PackState::Missing) {
        return refused(StatusCode::CONFLICT, GONE);
    }
    if seams.asker.catch().is_none() {
        return refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "the server's catch is not open, so no pack can be deleted",
        );
    }
    let runs = match store.runs_in_pack(&pack_id).await {
        Ok(runs) => runs,
        Err(e) => return fault(e),
    };
    // From before the counting until the pack is gone its runs take no mark,
    // so none is lost that the person was not told of.
    let names = runs.iter().filter_map(|(_, run)| run.run_id.as_deref());
    let going: Vec<_> = names.map(|run| analysis.marks.goes(&id, run)).collect();
    let told = Told::of(&store, analysis, &id, &runs, "this pack").await;
    // One word at least, so that a pack is never deleted unasked.
    let missing = pack.state == PackState::Missing;
    let word = format!(
        "asked-{}{}",
        if missing { "missing-" } else { "" },
        told.word
    );
    if form.told.as_ref() != Some(&word) {
        let (admin, chrome) = match (
            store.is_admin(&session.person_id).await,
            super::Chrome::for_agent(&store, &session.person_id, id.as_str()).await,
        ) {
            (Ok(admin), Ok(chrome)) => (admin, chrome),
            (Err(e), _) | (_, Err(e)) => return fault(e),
        };
        let asks = Asks {
            here: "agents",
            who: session.name,
            admin,
            chrome,
            agent_id: id.as_str().to_owned(),
            label: format!("{}/{}", row.r#box, row.name),
            count: pack.count,
            holds: holds(&runs),
            says: told.says,
            marks: told.marks,
            missing,
            pack: pack_id,
            told: word,
        };
        return match asks.render() {
            Ok(html) => Html(html).into_response(),
            Err(e) => fault(e),
        };
    }
    let first = match store.audit_first(principal, target, ACTION).await {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let page = format!("/agents/{}/trace/store#packs", id.as_str());
    let asked = Asked {
        session_id: session.session_id,
        person: session.person_id,
        agent: id,
        pack_id,
        missing,
        told: told.looked,
        first,
    };
    let dir = seams.cfg.trace_store.clone();
    let done = tokio::spawn(async move {
        let done = delete_pack(&store, &dir, &asked).await;
        drop(going);
        done
    });
    match tokio::time::timeout(super::trace_settings::drop_wait(), done).await {
        Ok(Ok(Ok((Deleting::Begun, None)))) => {
            (StatusCode::SEE_OTHER, [(header::LOCATION, page)]).into_response()
        }
        Ok(Ok(Ok((Deleting::Begun, Some(_))))) => refused(
            StatusCode::OK,
            "Deleted: nobody can read the pack any more. The removal of its files did not come to its end. The server's log says why, and its next start goes on with it.",
        ),
        Ok(Ok(Ok((Deleting::AuthorityGone, _)))) => refused(
            StatusCode::FORBIDDEN,
            "your session or your operator grant ended before the deletion",
        ),
        Ok(Ok(Ok((Deleting::NotStanding, _)))) => refused(StatusCode::CONFLICT, GONE),
        Ok(Ok(Ok((Deleting::Changed, _)))) => refused(StatusCode::CONFLICT, CHANGED),
        Ok(Ok(Err(e))) => fault(e),
        Ok(Err(_)) => fault(anyhow::anyhow!("the deletion of a pack did not finish")),
        Err(_) => refused(
            StatusCode::ACCEPTED,
            "Asked: the pack is being deleted. Its page says when that is done.",
        ),
    }
}
