//! conforms: web-the-tables-are-installed-restoring-then-clearing
//!
//! **The tables installed alone, from the State lane** (Spec 6.5, act d;
//! the operator contract's section 8.18; the operator's approval of s115
//! on 2026-12-18 with its answer Q3). The State lane links "Install the
//! tables", which opens the left column (`open=tables`) on the form, drawn
//! where `install-tables` is granted: offered where Install state is
//! switched on on this server, the agent is down (its load state `unloaded`
//! or not read) and the install the store holds can be made, and disabled
//! with its reason otherwise. Drawing it asks nothing. The install is the
//! nine tables the version laid declares, with the rows Install state
//! sends (`prepare_move::gathered`, judged by `TablesInstall::new`), and
//! the form carries the version laid and the install's digest, as Install
//! state's does.
//!
//! `POST /agents/{agent}/cycle/tables/install`: switched off, 403 with no
//! record; the form (400); the session, the admission and the grant (none:
//! as an unknown agent, with one refusal record); the install the store
//! holds now (422, its sentence) and the one the page showed (409); then the
//! person's `install_tables` through the held ask, in a task the request
//! cannot cut, the save point kept with the `ok` outcome by the connection
//! that took the answer (#472) and read back for the page. A refusal
//! at the run's leave, `save_point_not_taken` or `malformed`, is said not
//! known, never as rows refused (the contract's section 8.18).
//!
//! `open=clear` draws the window's latest tables-form run: its `state.clear`
//! with the tables named, then each row the install laid.

use std::collections::BTreeSet;

use askama::Template;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;

use crate::cycle::TablesRun;
use crate::link::frames::VerbOutcome;
use crate::link::listener::Act;
use crate::link::state_install::TablesInstall;
use crate::store::audit::SavePointOf;
use crate::store::identity::is_agent_id;
use crate::store::{AgentId, Store};
use crate::surfaces::loop_install::{Admitted, admitted, carried};
use crate::surfaces::prepare_move::{INSTALL_STALE, gathered, parse_move, unfit_why, why};
use crate::surfaces::reading::{Seams, fault, session_of};

/// The install's refusal records' action.
pub const INSTALL_ACTION: &str = "tables install";

/// **What the install does**, said beside the form and on the answer.
pub const WHAT_IT_DOES: &str = "Install the tables restores the save point the next load would seat, clears the nine tables, and lays these rows; every other row, entry and event and the prompt are kept; each channel's conversation is emptied.";
/// The agent is not down.
pub const NOT_DOWN: &str =
    "The agent is loaded: unload it first, since an install refuses a running agent.";
/// **Where to unload it**, the link's words beside [`NOT_DOWN`] (Spec 6.5;
/// the Planner's audit of 2026-12-24): the data cycle page holds no
/// lifecycle verb, and Load and Unload stand on the agent's own page.
pub const UNLOAD_THERE: &str = "Unload it on the agent's page";
/// No grant of the line.
pub const NO_TABLES_GRANT: &str = "Your grants lack install-tables.";
/// A form not of its shape.
pub const NOT_THE_FORM: &str =
    "the form is not the tables' install's: the version laid and the digest the page showed";
/// A refusal at the run's leave (the contract's section 8.18).
pub const NOT_KNOWN: &str = "Not known: admin published nothing at the verb, but the install may still lay these tables at the next load; read that load's trace.";
/// An install sent and not answered.
pub const NOT_CONFIRMED: &str = "The install was not confirmed: admin may have laid the tables with no answer of it read here, so read the next load's trace";
/// The answer page's heading where admin answered exit 0.
pub const INSTALLED: &str = "The tables installed";
/// The heading where admin answered and the tables were not installed, or
/// not known to be (#486's review: a heading never says they landed where
/// the answer does not).
pub const ANSWERED: &str = "The tables' install answered";
/// The heading where no answer was read: sent and not confirmed (502), or
/// past the server's wait (202).
pub const UNANSWERED: &str = "The tables' install asked, its answer not read";
/// The heading where the server refused the install before any ask
/// reached admin-con: admin-con away, the link busy, a grant or the
/// ceiling lacking, or an ask already outstanding.
pub const NOT_ASKED: &str = "The tables' install not asked";
/// The answer page's headings, by what came of the install.
const HEADS: super::prompt_box::Heads = super::prompt_box::Heads {
    landed: INSTALLED,
    answered: ANSWERED,
    unanswered: UNANSWERED,
    not_asked: NOT_ASKED,
};
/// The install past the server's wait.
pub const TABLES_PENDING: &str = "The install runs on past the server's wait; its outcome is in the agent's trace: open the tables laid, or read the next load's trace.";
/// The heading of the install refused before any ask.
pub const FORM_REFUSED: &str = "The tables' install refused";

/// After an install, the channels to set again.
pub const EMPTIED: &str =
    "Each channel's conversation was emptied; set them again from the channels' column.";

/// **The State lane's form, by the person's grants.**
pub(crate) struct TablesForm {
    pub(crate) note: &'static str,
    /// The version laid, the digest and what it sends; or why not.
    pub(crate) offered: Result<(String, String, String), String>,
    /// **The words of the link to the agent's own page**, where the reason
    /// is that the agent is loaded and says to unload it first: this page
    /// offers no verb, so the reason leads to the page that does. None for
    /// every other reason, and where the install is offered.
    pub(crate) unload_there: Option<&'static str>,
}

/// **The form**, none where `install-tables` is not granted.
pub(crate) async fn form(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    granted: &BTreeSet<String>,
    load_state: Option<&str>,
) -> anyhow::Result<Option<TablesForm>> {
    if !granted.contains("install-tables") {
        return Ok(None);
    }
    let offered = if !seams.cfg.install_state {
        Err(why::SWITCHED_OFF.to_owned())
    } else if !matches!(load_state, None | Some("unloaded")) {
        Err(NOT_DOWN.to_owned())
    } else {
        match prepared(store, id).await? {
            Ok(install) => {
                let rows: i64 = install
                    .entries()
                    .iter()
                    .map(|e| i64::from(e.table_rows))
                    .sum();
                Ok((
                    install.laid_version_id().to_owned(),
                    install.sha256().to_owned(),
                    format!(
                        "{} and {}, {} bytes",
                        counted(install.entries().len() as i64, "table"),
                        counted(rows, "row"),
                        install.size()
                    ),
                ))
            }
            Err((why, detail)) => Err(detail.unwrap_or_else(|| why.to_owned())),
        }
    };
    let unload_there =
        matches!(&offered, Err(why) if why.as_str() == NOT_DOWN).then_some(UNLOAD_THERE);
    Ok(Some(TablesForm {
        note: WHAT_IT_DOES,
        offered,
        unload_there,
    }))
}

/// `n` of `what`, in the plural but for one.
fn counted(n: i64, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// **The tables' install the store holds now, or why none can be sent**:
/// the rows Install state gathers, judged for the nine tables alone.
async fn prepared(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Result<TablesInstall, (&'static str, Option<String>)>> {
    Ok(match gathered(store, id).await? {
        Ok(g) => TablesInstall::new(&g.laid_version_id, &g.file, &g.rows).map_err(unfit_why),
        Err(why) => Err(why),
    })
}

/// **The column on the latest tables-form run** (`open=clear`).
pub(crate) fn cleared_lines(run: Option<&TablesRun>) -> Vec<String> {
    let Some(run) = run else {
        return vec![
            "The window holds no install of the tables: no clear of the nine tables.".to_owned(),
        ];
    };
    let mut lines = vec![format!(
        "The install's run {} cleared the tables {}, then laid:",
        run.run,
        if run.tables.is_empty() {
            "absent".to_owned()
        } else {
            run.tables.join(", ")
        }
    )];
    if run.laid.is_empty() {
        lines.push("no row yet.".to_owned());
    }
    lines.extend(
        run.laid
            .iter()
            .map(|(key, value)| format!("{key}: {value}")),
    );
    lines
}

/// The tables' route, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        "/agents/{agent}/cycle/tables/install",
        post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  Path(agent): Path<String>,
                  body: axum::body::Bytes| {
                let seams = seams.clone();
                async move { install(store, &seams, headers, agent, body).await }
            },
        ),
    )
}

#[derive(Template)]
#[template(path = "cycle_tables.html")]
struct TablesPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    what: &'static str,
    landed: bool,
    /// **Refused before any ask**: `said` is its reason.
    refused: bool,
    said: String,
    note: &'static str,
    emptied: &'static str,
}

/// **The install refused before any ask, drawn on the framed page** with
/// the way back (Spec 6.5, act d): the form (400), judged before the grant,
/// so its session is read for the frame alone and it writes no record; the
/// grant of `install-tables` (403, its one record written before this draws
/// it); the install the store holds (422) and the one the page showed (409),
/// after it.
async fn refused(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: String,
    status: StatusCode,
    why: String,
) -> Response {
    let session = match session_of(store, &seams.policy, headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let page = TablesPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        what: FORM_REFUSED,
        landed: false,
        refused: true,
        said: why,
        note: WHAT_IT_DOES,
        emptied: EMPTIED,
    };
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **admin's refusal, said** (the contract's section 8.18): one at the
/// run's leave not known, a check's by its table, row and column, any
/// other in its words.
pub(crate) fn refusal_said(
    outcome: &VerbOutcome,
    keys: &std::collections::BTreeMap<String, Vec<String>>,
) -> String {
    let kind = outcome
        .answer
        .as_ref()
        .and_then(|a| a.get("kind"))
        .and_then(|k| k.as_str());
    match kind {
        Some("save_point_not_taken") | Some("malformed") => format!(
            "{NOT_KNOWN} (admin's answer, in its words: {})",
            super::loop_install::in_its_words(outcome)
        ),
        _ => super::tables_refused::install_refusal_said(outcome, keys),
    }
}

/// **The tables' install** (`POST`, Spec 6.5, act d).
async fn install(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    if !seams.cfg.install_state {
        return (StatusCode::FORBIDDEN, why::SWITCHED_OFF).into_response();
    }
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let (read, digest) = match parse_move(&body, "laid", NOT_THE_FORM) {
        Ok(read) => read,
        Err(why) => {
            return refused(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::BAD_REQUEST,
                why.to_owned(),
            )
            .await;
        }
    };
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = match admitted(&store, seams, &headers, &agent, INSTALL_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    match carried(
        &store,
        &asker,
        &id,
        "install-tables",
        INSTALL_ACTION,
        NO_TABLES_GRANT,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => {
            return refused(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::FORBIDDEN,
                why.to_owned(),
            )
            .await;
        }
        Err(answer) => return answer,
    }
    let install = match prepared(&store, &id).await {
        Ok(Ok(install)) => install,
        // **No held change reaches this form**: `gathered` reads no seed,
        // whose held confirm is Install state's alone, so every reason the
        // install cannot be made now is 422.
        Ok(Err((why, detail))) => {
            return refused(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::UNPROCESSABLE_ENTITY,
                detail.unwrap_or_else(|| why.to_owned()),
            )
            .await;
        }
        Err(e) => return fault(e),
    };
    if install.laid_version_id() != read || install.sha256() != digest {
        return refused(
            &store,
            seams,
            &headers,
            agent,
            StatusCode::CONFLICT,
            INSTALL_STALE.to_owned(),
        )
        .await;
    }
    let (tables, rows) = (
        install.entries().len(),
        install
            .entries()
            .iter()
            .map(|e| i64::from(e.table_rows))
            .sum::<i64>(),
    );
    let keys = install.row_keys().clone();
    let person = asker.person_id.clone();
    let (listener, task_store, task_id) = (seams.asker.clone(), store.clone(), id.clone());
    // **The ask and its answer in a task the request cannot cut**, as
    // Install state's. The save point is kept with the `ok` outcome by the
    // connection that took the answer (#472); the page reads what was kept,
    // and says a save point that was not, or one it could not read.
    let unkept = std::sync::Arc::new(std::sync::OnceLock::<&'static str>::new());
    let task_unkept = unkept.clone();
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &asker, &task_id, Act::InstallTables(install))
            .await;
        let enqueued = asked?;
        let first = enqueued.first.clone();
        let answer = enqueued.answer().await;
        if let Ok(outcome) = &answer
            && outcome.exit_code == Some(0)
        {
            match task_store
                .save_point_kept(SavePointOf::Tables, &first)
                .await
            {
                Ok(Some(_)) => {}
                Ok(None) => {
                    let _ = task_unkept.set(super::prepare_move::INSTALL_UNKEPT);
                }
                Err(e) => {
                    tracing::error!(
                        "{task_id}: whether the save point stands beside the tables' install's record {first} could not be read: {e:#}"
                    );
                    let _ = task_unkept.set(super::prepare_move::INSTALL_UNCHECKED);
                }
            }
        }
        answer
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    let (status, came, said) = match super::prompt_box::written(
        asked,
        |outcome| {
            let said = format!(
                "Installed the tables: {} and {}, save point {}. Every other row, entry and event and the prompt are kept.",
                counted(tables as i64, "table"),
                counted(rows, "row"),
                outcome
                    .answer
                    .as_ref()
                    .and_then(|a| a.get("save_point"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("not named")
            );
            match unkept.get() {
                Some(why) => format!("{said} {why}"),
                None => said,
            }
        },
        |outcome| refusal_said(outcome, &keys),
        NOT_CONFIRMED,
        TABLES_PENDING,
    ) {
        Ok(said) => said,
        Err(answer) => return *answer,
    };
    let read = async {
        let admin = store.is_admin(&person).await?;
        let chrome = super::Chrome::for_agent(&store, &person, &agent).await?;
        Ok::<_, anyhow::Error>((admin, chrome))
    };
    // **The install's outcome is never lost to the page's chrome**
    // (CodeRabbit on #486), as the prompt box's: the ask has settled, so a
    // chrome that cannot be read is logged and the result drawn under a
    // bare frame, never a fault that would have the person ask again.
    let (admin, chrome) = match read.await {
        Ok(read) => read,
        Err(e) => {
            tracing::error!("the tables' install's page chrome could not be read: {e:#}");
            (false, super::Chrome::default())
        }
    };
    let page = TablesPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent,
        what: HEADS.of(came),
        landed: came == super::prompt_box::Came::Landed,
        // **Refused before any ask** is drawn as the form's refusals are,
        // never under admin's answer.
        refused: came == super::prompt_box::Came::NotAsked,
        said,
        note: WHAT_IT_DOES,
        emptied: EMPTIED,
    };
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
