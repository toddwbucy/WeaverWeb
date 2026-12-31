//! conforms: web-the-workbench-starts-an-agent-with-a-route-a-person-approved
//!
//! **What the agent starts with** (Spec 6.6): Load's first screen, until an
//! install of the agent's state is recorded. An agent refuses to load with
//! no row in `routes`, since its gate would admit no one, so one press saves
//! the starting prompt where it is new, writes and approves the first route
//! and each query shown ([`super::queries`]), and then installs the state, each by the older pages' own steps with
//! their own records (Spec 6.4, 7.9). **The press is the approval**, on the
//! operator's word of 2026-12-28: the route and the queries stand on the
//! screen, and only a person who holds `operator` on the agent may press.

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::Go;
use super::queries::{self, Shown};
use crate::link::admin_service::check_prompt;
use crate::schema_file::fixed::{QUERIES, ROUTES};
use crate::schema_file::{fixed_rows, row::judge_object};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::state::WRITE_LINE;
use crate::store::state_row::{APPROVE, RowWrote, SAVE, StateRow};
use crate::store::system_prompt::{SaveOutcome, shipped_default};
use crate::store::{AgentId, Store};
use crate::surfaces::ask::Came;
use crate::surfaces::cycle_schema::{Item, column_href};
use crate::surfaces::prepare::GONE;
use crate::surfaces::prepare_move::{self, INSTALL_ACTION, LayRefused, install_asked};
use crate::surfaces::prepare_rows::{NOT_AN_OPERATOR, closed};
use crate::surfaces::reading::{Seams as Reading, fault, session_of};

/// The step's button.
pub(super) const START: &str = "Approve and install";
/// The first route's place, its key: the one WeaverAgent's own install of a
/// template writes.
const FIRST: i64 = 1;
/// The answer to a post that is not the step's form.
const NOT_THE_FORM: &str = "Load the page again: this was not its own form.";
/// What to do after a refusal that names what is wrong.
const AGAIN: &str = "Put right what it names, then press Approve and install again.";
/// What to do where no answer of the install's was read.
const UNREAD: &str = "Press Approve and install again: it asks for the same state.";
/// The install past the page's wait, which runs on.
const RUNS_ON: &str = "The agent's appliance has not answered yet, and the install runs on. Load this page again in a minute to see what came of it.";

const NO_OPERATOR: &str = "Approving who may talk to the agent needs the operator role on it. Another admin can add it on the Grants page.";
const NO_WRITING: &str = "Your roles on this agent do not carry seed, which writing its prompt and its first route takes. Another admin can add it on the Grants page.";
const NO_GATE_YET: &str = "Waiting for gate-con, the line that carries the talk. It connects by itself, in a minute or less.";
const OTHER_ROUTES: &str = "This agent's routes hold more than the first one. Remove the others on its Rows and install page, then come back here.";
const OTHER_STAGED: &str = "The schema staged for this agent is not the one laid on it. Stage the laid one again in the schema's column on the data cycle, then come back here.";
const LAID_MOVED: &str =
    "The schema laid on this agent is not the one this page read. Load the page again.";
const ROUTE_MOVED: &str = "This agent's first route changed while the press ran, so nothing was installed. Load the page again and read who may talk.";
const LOOP_MOVED: &str = "The loop installed on this agent is not the one this page named. Load the page again and read who may talk.";
const QUERIES_MOVED: &str =
    "This agent's queries changed since this page was drawn. Load the page again and read them.";
const QUERY_MOVED: &str = "One of this agent's queries changed while the press ran, so nothing was installed. Load the page again and read them.";
const NO_LOOP: &str =
    "No loop stands installed for this agent's talk. Go back to Loop and install one.";
const NOT_A_NUMBER: &str = "Type the number of the account gate-con runs as: digits alone.";
const UID_MOVED: &str = "The account gate-con runs as is not the one this page showed. Load the page again and read who may talk.";
const STANDS: &str = "This agent's state is installed already, and installing it again would replace all it remembers. Load this page again to go on.";
const PROMPT_MOVED: &str =
    "The prompt was saved again since this page was drawn. Load the page again and read it.";

/// **The screen as it draws.**
pub(super) struct StartStage {
    /// The version laid, which the press names.
    pub(super) laid: String,
    pub(super) prompt: String,
    /// The prompt's newest saved version, 0 where none is saved.
    pub(super) read: i64,
    /// The name of the loop installed last, which the route leads to.
    pub(super) looped: String,
    /// The queries it starts with, and their digest, which the press names.
    pub(super) queries: Vec<Shown>,
    pub(super) digest: String,
    /// The template it is made from, as it stands.
    pub(super) template: Option<String>,
    /// The uid gate-con stated, or none.
    pub(super) uid: Option<u32>,
    /// Whether gate-con is connected and stated none, so the person types it.
    pub(super) types: bool,
    /// Whether other rows and entries saved for the agent go with it.
    pub(super) beside: i64,
    /// The agent's Prepare state page, where the button waits on its rows.
    pub(super) prepare: Option<String>,
    /// The data cycle's schema column on the version laid, where the button
    /// waits on the staging.
    pub(super) schema: Option<String>,
}

/// **The first route as the press writes it**, its approval left out: the
/// account gate-con runs as, to the loop `looped`.
fn route(uid: u32, looped: &str) -> Map<String, Value> {
    let mut row = Map::new();
    row.insert("position".to_owned(), json!(FIRST));
    row.insert("caller_kind".to_owned(), json!("uid"));
    row.insert("caller".to_owned(), json!(uid));
    row.insert("loop".to_owned(), json!(looped));
    row
}

/// A row's values without its approval's two, or none where it reads not.
pub(super) fn unapproved(row: &StateRow) -> Option<Map<String, Value>> {
    let mut object: Map<String, Value> = serde_json::from_str(row.value.as_deref()?).ok()?;
    object.remove(fixed_rows::APPROVED_BY);
    object.remove(fixed_rows::APPROVED_AT);
    Some(object)
}

/// The agent's live routes: the first, and whether another stands.
async fn routes_of(store: &Store, agent: &AgentId) -> anyhow::Result<(Option<StateRow>, bool)> {
    let first = FIRST.to_string();
    let (mut own, others): (Vec<_>, Vec<_>) = store
        .state_rows(agent, ROUTES)
        .await?
        .into_iter()
        .filter(|r| r.value.is_some())
        .partition(|r| r.key == first);
    Ok((own.pop(), !others.is_empty()))
}

/// **The screen read**, and the button, held with its reason where the
/// install could not be asked now. Presentation alone: the press checks
/// everything again.
pub(super) async fn stage(
    store: &Store,
    reading: Option<&Reading>,
    person: &str,
    agent: &AgentId,
) -> anyhow::Result<(StartStage, Go)> {
    let saved = store.system_prompt_latest(agent).await?;
    let (_, others) = routes_of(store, agent).await?;
    let mut beside = store.state_entries_count(agent).await?;
    for (table, rows) in store.state_row_counts(agent).await? {
        if table != ROUTES && table != QUERIES {
            beside += rows;
        }
    }
    let gate = reading.and_then(|r| r.asker.gate_uid(agent));
    let laid = store.schema_laid(agent).await?.map(|l| l.version_id);
    let staged = store.staged_schema(agent).await?;
    let other_staged = staged.map(|s| s.version.version_id) != laid;
    let looped = super::loops::talks(store, agent).await?;
    let queries = queries::shown(store, agent, laid.as_deref()).await?;
    let template = laid.as_deref().and_then(crate::template_library::of_schema);
    let stage = StartStage {
        digest: queries::digest(&queries)?,
        queries,
        template: queries::template_said(store, agent, laid.as_deref()).await?,
        prepare: others.then(|| format!("/agents/{agent}/prepare/schema")),
        schema: other_staged
            .then(|| column_href(&agent.to_string(), &Item::Overview, laid.as_deref())),
        laid: laid.unwrap_or_default(),
        read: saved.as_ref().map_or(0, |s| s.version),
        prompt: saved.map_or_else(
            || {
                template
                    .map_or_else(shipped_default, |t| t.prompt)
                    .to_owned()
            },
            |s| s.text,
        ),
        looped: looped.map(|(name, ..)| name).unwrap_or_default(),
        uid: gate.flatten(),
        types: gate == Some(None),
        beside,
    };
    let held = match (reading, store.agent(agent).await?) {
        (None, _) => Some("This build of Weaver Web asks agents nothing."),
        (_, None) => Some(prepare_move::why::NOT_READ),
        (Some(seams), Some(row)) => {
            let granted = store.verbs_on(person, agent).await?;
            let roles = store.roles_on(person, agent).await?;
            let carried = prepare_move::carried(
                "install-state",
                &granted,
                seams.asker.takes_moves(agent),
                &crate::surfaces::reading::live_ceiling(&row),
                row.load_state.as_deref(),
                row.in_transition_at.is_some(),
            );
            carried
                .or((!roles.iter().any(|r| r == "operator")).then_some(NO_OPERATOR))
                .or((!granted.contains(WRITE_LINE)).then_some(NO_WRITING))
                .or(other_staged.then_some(OTHER_STAGED))
                .or(others.then_some(OTHER_ROUTES))
                .or(gate.is_none().then_some(NO_GATE_YET))
        }
    };
    let go = match held {
        Some(why) => Go::Held {
            words: START,
            why: why.to_owned(),
        },
        None => Go::Submit(START),
    };
    Ok((stage, go))
}

/// **What a press's form holds**: the version laid, the prompt with the
/// version it was edited from, the loop and the queries' digest shown, and
/// the uid shown or typed.
struct Pressed {
    laid: String,
    looped: String,
    queries: String,
    prompt: String,
    read: i64,
    uid: u32,
}

fn pressed(fields: &[(String, String)]) -> Result<Pressed, &'static str> {
    let one = |name: &str| {
        let mut all = fields.iter().filter(|(n, _)| n == name).map(|(_, v)| v);
        all.next().filter(|_| all.next().is_none())
    };
    let (Some(laid), Some(prompt), Some(read), Some(uid), Some(looped), Some(queries)) = (
        one("laid"),
        one("prompt"),
        one("read"),
        one("uid"),
        one("loop"),
        one("queries"),
    ) else {
        return Err(NOT_THE_FORM);
    };
    let digits = uid.trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(NOT_A_NUMBER);
    }
    Ok(Pressed {
        laid: laid.clone(),
        looped: looped.clone(),
        queries: queries.clone(),
        // A browser posts a line break as two characters.
        prompt: prompt.replace("\r\n", "\n"),
        read: read.parse().map_err(|_| NOT_THE_FORM)?,
        uid: digits.parse().map_err(|_| NOT_A_NUMBER)?,
    })
}

/// **The press**: the form, the session and the grants with their one
/// refusal record; then the prompt saved where it is not the newest, the
/// first route and each query written where it is not the one shown and
/// approved where its approval does not stand, and the install asked. `None` where it landed.
/// A press refused at a later part leaves the earlier ones saved, and the
/// next press writes none of them twice.
pub(super) async fn press(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    fields: &[(String, String)],
) -> Option<Response> {
    pressing(store, seams, headers, agent, fields).await.err()
}

async fn pressing(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    fields: &[(String, String)],
) -> Result<(), Response> {
    let said = |status: StatusCode, words: &str| (status, words.to_owned()).into_response();
    let form = pressed(fields).map_err(|why| said(StatusCode::BAD_REQUEST, why))?;
    if let Err(unfit) = check_prompt(&form.prompt) {
        let why = crate::surfaces::prompt_box::unfit_said(&unfit);
        return Err(said(StatusCode::UNPROCESSABLE_ENTITY, why));
    }
    let session = session_of(store, &seams.policy, headers).await?;
    let person = session.person_id.as_str();
    let verbs = store.verbs_on(person, agent).await.map_err(fault)?;
    let roles = store.roles_on(person, agent).await.map_err(fault)?;
    let refused = if !verbs.contains("install-state") {
        Some(prepare_move::why::INSTALL_NOT_GRANTED)
    } else if !roles.iter().any(|r| r == "operator") {
        Some(NOT_AN_OPERATOR)
    } else if !verbs.contains(WRITE_LINE) {
        Some(NO_WRITING)
    } else {
        None
    };
    if let Some(why) = refused {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        return Err(
            match store
                .audit_refusal(
                    principal,
                    Target::Agent(agent.as_str()),
                    INSTALL_ACTION,
                    why,
                )
                .await
            {
                Ok(_) => said(StatusCode::FORBIDDEN, why),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            },
        );
    }
    // **Never over a state that stands**: an install replaces all of it, so a
    // page drawn before the agent ran may not press again after.
    match store.state_stands(agent, &form.laid).await {
        Ok(false) => {}
        Ok(true) => return Err(said(StatusCode::CONFLICT, STANDS)),
        Err(e) => return Err(fault(e)),
    }
    // The one laid is the one read, and the rows are saved under the one
    // staged, so both are read before anything is written.
    let laid = store.schema_laid(agent).await.map_err(fault)?;
    if laid.map(|l| l.version_id).as_ref() != Some(&form.laid) {
        return Err(said(StatusCode::CONFLICT, LAID_MOVED));
    }
    let staged = store.staged_schema(agent).await.map_err(fault)?;
    if staged.map(|s| s.version.version_id).as_ref() != Some(&form.laid) {
        return Err(said(StatusCode::CONFLICT, OTHER_STAGED));
    }
    // **What gate-con states is what is written**: a page drawn before it
    // connected as another account names a number no one approved.
    match seams.asker.gate_uid(agent) {
        None => return Err(said(StatusCode::CONFLICT, NO_GATE_YET)),
        Some(Some(stated)) if stated != form.uid => {
            return Err(said(StatusCode::CONFLICT, UID_MOVED));
        }
        Some(_) => {}
    }
    let (first, others) = routes_of(store, agent).await.map_err(fault)?;
    if others {
        return Err(said(StatusCode::CONFLICT, OTHER_ROUTES));
    }
    match super::loops::talks(store, agent).await.map_err(fault)? {
        Some((name, ..)) if name == form.looped => {}
        Some(_) => return Err(said(StatusCode::CONFLICT, LOOP_MOVED)),
        None => return Err(said(StatusCode::CONFLICT, NO_LOOP)),
    }
    // **What stood on the screen is what is approved**, to the last byte.
    let shown = queries::shown(store, agent, Some(&form.laid))
        .await
        .map_err(fault)?;
    if queries::digest(&shown).map_err(fault)? != form.queries {
        return Err(said(StatusCode::CONFLICT, QUERIES_MOVED));
    }
    // **What the install is sure to refuse is refused before a write**: a
    // schema that reads no more, and a query out of its place.
    let unfit = |why: String| (StatusCode::UNPROCESSABLE_ENTITY, why).into_response();
    let file = match crate::surfaces::tables::gathered(store, agent)
        .await
        .map_err(fault)?
    {
        Ok(gathered) => gathered.file,
        Err((why, detail)) => return Err(unfit(detail.unwrap_or_else(|| why.to_owned()))),
    };
    if let Some((at, why)) =
        fixed_rows::query_misplaced(shown.iter().map(|s| &s.object), &file.queries)
    {
        let name = shown[at].text("name");
        return Err(unfit(format!(
            "The query {name} does not fit: {why}. {AGAIN}"
        )));
    }
    prompt_saved(store, seams, session.session_id, person, agent, &form).await?;
    let writer = Writer {
        store,
        seams,
        session_id: session.session_id,
        person,
        agent,
        laid: &form.laid,
    };
    let route = Shown {
        object: route(form.uid, &form.looped),
        row: first,
    };
    writer
        .approved(ROUTES, "The first route", route, ROUTE_MOVED)
        .await?;
    for query in shown {
        let what = format!("The query {}", query.text("name"));
        writer.approved(QUERIES, &what, query, QUERY_MOVED).await?;
    }
    installed(store, seams, headers, agent, &form.laid).await
}

/// **The prompt saved as the agent's next version**, unless the newest holds
/// it already, with its own first record. **A refused press leaves the page as
/// it was**, naming the version before the one it saved, so the person's own
/// newer save is the one written over; another person's is refused.
async fn prompt_saved(
    store: &Store,
    seams: &Reading,
    session_id: i64,
    person: &str,
    agent: &AgentId,
    form: &Pressed,
) -> Result<(), Response> {
    let newest = store.system_prompt_latest(agent).await.map_err(fault)?;
    let read = match newest {
        Some(saved) if saved.text == form.prompt => return Ok(()),
        Some(saved) if saved.person_id == person => saved.version.max(form.read),
        _ => form.read,
    };
    let draft = store.mint_key("sp").await.map_err(fault)?;
    let (s, person, agent) = (store.clone(), person.to_owned(), agent.clone());
    let text = form.prompt.clone();
    let wrote = crate::surfaces::admin::step_four_with(&seams.policy, async move {
        let first = s
            .system_prompt_save_first(&person, &draft)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = s
            .save_system_prompt(session_id, &person, &agent, &draft, &text, read, &first)
            .await;
        let unknown = crate::store::commit::outcome_unknown(&wrote);
        if !unknown && !matches!(wrote, Ok(SaveOutcome::Done(_))) {
            let _ = s.audit_outcome(&first, false).await;
        }
        wrote.map_err(fault)
    })
    .await?;
    match wrote {
        SaveOutcome::Done(_) | SaveOutcome::Unchanged => Ok(()),
        SaveOutcome::AuthorityGone => Err((StatusCode::FORBIDDEN, GONE).into_response()),
        SaveOutcome::Stale => Err((StatusCode::CONFLICT, PROMPT_MOVED).into_response()),
    }
}

/// Who writes a press's rows, and over which schema.
struct Writer<'a> {
    store: &'a Store,
    seams: &'a Reading,
    session_id: i64,
    person: &'a str,
    agent: &'a AgentId,
    laid: &'a str,
}

impl Writer<'_> {
    /// **A row the screen showed, written and approved** (Spec 6.4): written
    /// where the live row does not hold these values, and approved where its
    /// approval does not stand, each with its own first record, as the rows
    /// pane's Save and Approve write. `what` names it in a refusal, and
    /// `moved` is the answer where another write came between.
    async fn approved(
        &self,
        table: &'static str,
        what: &str,
        Shown { mut object, row }: Shown,
        moved: &'static str,
    ) -> Result<(), Response> {
        let shape = crate::schema_file::fixed::shape(table)
            .map(|s| s.table())
            .ok_or_else(|| fault(anyhow::anyhow!("{table} has no fixed shape")))?;
        let same = row.as_ref().and_then(unapproved).as_ref() == Some(&object);
        if same && row.as_ref().is_some_and(StateRow::approval_stands) {
            return Ok(());
        }
        let (row_id, read) = match &row {
            Some(row) => (row.row_id.clone(), row.version),
            None => (self.store.mint_key("sr").await.map_err(fault)?, 0),
        };
        let judge = |object: &Map<String, Value>| {
            judge_object(&shape, object)
                .and_then(|v| fixed_rows::judge_values(table, object).map(|()| v))
                .map_err(|r| format!("{what} does not fit: {r}. {AGAIN}"))
        };
        let unfit = |why: String| (StatusCode::UNPROCESSABLE_ENTITY, why).into_response();
        let plain = judge(&object).map_err(unfit)?;
        object.insert(fixed_rows::APPROVED_BY.to_owned(), json!(self.person));
        let at = fixed_rows::approved_at(chrono::Utc::now());
        object.insert(fixed_rows::APPROVED_AT.to_owned(), json!(at));
        let approved = judge(&object).map_err(unfit)?;
        let (s, person, agent) = (
            self.store.clone(),
            self.person.to_owned(),
            self.agent.clone(),
        );
        let (session_id, laid) = (self.session_id, self.laid.to_owned());
        let wrote = crate::surfaces::admin::step_four_with(&self.seams.policy, async move {
            let unwritten =
                |e: anyhow::Error| fault(e.context("the first record could not be written"));
            let mut read = read;
            if !same {
                let record = s
                    .state_first(&person, Target::StateRow(&row_id), SAVE)
                    .await
                    .map_err(unwritten)?;
                let wrote = s
                    .save_state_row(
                        session_id, &person, &agent, &laid, table, &row_id, read, &plain, &record,
                    )
                    .await;
                match closed(&s, &record, wrote).await? {
                    RowWrote::Done(version) => read = version,
                    other => return Ok(other),
                }
            }
            let record = s
                .state_first(&person, Target::StateRow(&row_id), APPROVE)
                .await
                .map_err(unwritten)?;
            let wrote = s
                .approve_state_row(
                    session_id, &person, &agent, &laid, table, &row_id, read, &approved, &record,
                )
                .await;
            closed(&s, &record, wrote).await
        })
        .await?;
        match wrote {
            RowWrote::Done(_) => Ok(()),
            RowWrote::AuthorityGone => Err((StatusCode::FORBIDDEN, GONE).into_response()),
            RowWrote::Stale(_)
            | RowWrote::StagingMoved(_)
            | RowWrote::KeyTaken
            | RowWrote::Unknown
            | RowWrote::Unchanged => Err((StatusCode::CONFLICT, moved).into_response()),
            other => Err(fault(anyhow::anyhow!(
                "a write of {table} answered {other:?}"
            ))),
        }
    }
}

/// **The install of what the store holds now**, by the Move pane's own
/// ask (Spec 7.9), unless another press's landed while this one wrote.
async fn installed(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    laid: &str,
) -> Result<(), Response> {
    if store.state_stands(agent, laid).await.map_err(fault)? {
        return Err((StatusCode::CONFLICT, STANDS).into_response());
    }
    let body = match prepare_move::install_prepared(store, agent).await {
        Ok(Ok(install)) => format!(
            "laid={}&digest={}",
            install.laid_version_id(),
            install.sha256()
        ),
        Ok(Err((why, detail))) => {
            let why = detail.unwrap_or_else(|| why.to_owned());
            return Err(
                (StatusCode::UNPROCESSABLE_ENTITY, format!("{why} {AGAIN}")).into_response()
            );
        }
        Err(e) => return Err(fault(e)),
    };
    match install_asked(store, seams, headers, agent.as_str(), body.as_bytes()).await {
        Ok(answered) if answered.came == Came::Landed => Ok(()),
        Ok(answered) => {
            let refused = answered.status.is_client_error() || answered.status.is_server_error();
            let (status, what) = match answered.came {
                Came::Unanswered if !refused => {
                    return Err((StatusCode::BAD_GATEWAY, RUNS_ON).into_response());
                }
                Came::Unanswered => (answered.status, UNREAD),
                _ if refused => (answered.status, AGAIN),
                _ => (StatusCode::CONFLICT, AGAIN),
            };
            let words = answered.said.trim_end().trim_end_matches('.').to_owned();
            Err((status, format!("{words}. {what}{}", answered.wrote)).into_response())
        }
        Err(LayRefused::Said(status, said)) => Err((status, said).into_response()),
        Err(LayRefused::Answer(answer)) => Err(answer),
    }
}
