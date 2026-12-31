//! conforms: web-reading-an-agent-takes-a-grant-on-it
//! conforms: web-the-agent-page-leads-on-to-record-and-links-no-retired-screen
//! conforms: web-the-agents-list-is-the-agents-tabs-one-page
//! conforms: web-a-runs-time-is-shown-at-version-7
//! conforms: web-the-servers-stop-ends-within-its-bound
//!
//! **Reading an agent** (design sections 6 and 9; Spec 2.12 and 2.13; act
//! 11, PR 6a): the agents a person holds a grant on, one agent's register
//! row with the person's roles on it, and the live trace view. A plain
//! shell, per the operator's backend-first ruling of 2026-10-09.
//!
//! **A person without a grant on an agent sees nothing of it**: it is
//! absent from their list, and its page and its live view answer exactly as
//! an agent that does not exist, so neither is an oracle for agent
//! identities. An admin's list names every agent, as the register does,
//! and says a load state only under a grant (the Agents list, Spec 2.8). The identity is parsed to its shape first. The check is the
//! store's (`Store::roles_on`), at every read, under the identity exclusion
//! held shared for the check alone. No read is audited.
//!
//! **The live view is one request that re-checks**: every fifteen seconds
//! it reads its session again, as every use does (closed, disabled, passkey
//! removed, idle, the twelve-hour limit, the last use refreshed at most once
//! a minute), and the person's grant, and closes at the first that fails.
//! It is the listener's live window, what the server holds in memory now,
//! and says so: not a record.
//!
//! **A person asks a lifecycle verb from the agent's page** (Spec 2.13; act
//! 11, PR 6b2): `POST /agents/{ag}/verb`, the identity and the verb parsed
//! first (400, no record), an agent the register does not hold answered
//! as unknown (404, no record), then the ask through the listener
//! (`Listener::ask_as_person`), which checks the session, the person's
//! grants on the agent and the connection's ceiling under the identity
//! exclusion held shared to the enqueue, each refusal one record: no grant
//! answered exactly as an unknown agent, a grant without the verb 403, the
//! ceiling 403, no connection 503. The page then waits for admin's answer
//! to the silence bound and shows it, or answers 202 naming the first
//! record, its outcome written when admin answers. The page's forms offer
//! the verbs the person's grants carry and the ceiling grants; hiding one
//! is presentation, and the ask checks everything again.

use std::convert::Infallible;
use std::time::Duration;

use askama::Template;
use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use tokio_stream::StreamExt;

use crate::fault::Fault;
use crate::link::listener::{
    Act, Asker, Enqueued, Listener, OtherTalk, TurnError, TurnText, VerbError, fits_the_line,
    for_another_run,
};
use crate::link::register::{Agent, CredentialState};
use crate::store::alerts::{STDERR_BOUND, bounded};
use crate::store::identity::{VOCABULARY, is_agent_id};
use crate::store::{AgentId, Store};
use crate::surfaces::admin_table::{CloseRead, TO_THE_MS};
use crate::surfaces::declare_pane::{DeclarePane, Head};
use crate::surfaces::gate::{self, Policy, Session};
use crate::surfaces::record::NoSession;
use crate::traceview::TraceViews;

/// **How often an open live view re-checks its session and grant**.
pub const RECHECK: Duration = Duration::from_secs(15);

/// The answer to an agent the person may not read, identical to the one
/// for an agent that does not exist.
pub(super) const NO_SUCH_AGENT: &str = "no such agent";

/// **The eight stages and their backing today**, as
/// `docs/design/system/stages.md` states them, its source (a test below
/// reads that file's headings against this table). No stage's backing is
/// derived from the agent: it is about the pane, never about the agent.
const STAGES: [(u8, &str, &str); 8] = [
    (1, "Declare", "partly"),
    (2, "Provision", "partly"),
    (3, "Run", "built"),
    (4, "Observe", "built"),
    (5, "Preserve", "partly"),
    (6, "Diagnose", "unbuilt"),
    (7, "Train", "unbuilt"),
    (8, "Retire", "partly"),
];

/// **The agent page is Run's**: its own forms are Run's, the Observe panes
/// stand beside them, and the step bar alone names a stage, each of the
/// eight once (the operator's design of 2026-11-29).
const CURRENT_STAGE: u8 = 3;

/// One stage on the rail.
struct StageView {
    number: u8,
    name: &'static str,
    backing: &'static str,
    here: bool,
    /// The page this stage has for this agent, where the person may open
    /// it; a span otherwise.
    href: Option<String>,
}

/// The rail's eight stages, the current one marked, each stage named in
/// `links` a link to its page (Spec 2.13).
fn stages(links: &[(u8, String)]) -> Vec<StageView> {
    STAGES
        .into_iter()
        .map(|(number, name, backing)| StageView {
            number,
            name,
            backing,
            here: number == CURRENT_STAGE,
            href: links
                .iter()
                .find(|(n, _)| *n == number && number != CURRENT_STAGE)
                .map(|(_, href)| href.clone()),
        })
        .collect()
}

/// What is left, said at the rail's end: the current stage of the eight
/// and the one after it.
fn left() -> String {
    let next = STAGES
        .iter()
        .find(|(number, _, _)| *number == CURRENT_STAGE + 1)
        .map(|(_, name, _)| *name)
        .unwrap_or("none");
    format!("{CURRENT_STAGE} of {} \u{b7} {next} next", STAGES.len())
}

/// What the live view says it is.
const LIVE_WINDOW: &str = "the live window: what this server holds in memory of the agent's trace now, not a record; a restart or a full ring loses it";

/// **What the reading surface holds beside the store**: the session's
/// policy, the listener's live windows, the re-check's interval, the
/// listener a person's verb is asked through, and the authority and config
/// a loop's install signs and answers gate-con's enrollment with (Spec
/// 7.4, 8.2).
#[derive(Clone)]
pub struct Seams {
    pub policy: Policy,
    pub windows: TraceViews,
    pub recheck: Duration,
    pub asker: Listener,
    pub authority: std::sync::Arc<crate::link::authority::Authority>,
    pub cfg: std::sync::Arc<crate::config::ServerConfig>,
}

/// The reading surface, taking its seams as its own argument, and the
/// Analysis tab's, by which a drop says how many turns are marked.
pub fn routes(seams: Seams, analysis: super::analysis::Seams) -> Router<Store> {
    let (list_seams, page_seams, trace_seams, verb_seams, turn_seams, ack_seams) = (
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
    );
    let choose_seams = seams.clone();
    let grants_seams = seams.clone();
    let (on_full_seams, buffer_seams, store_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (drop_seams, days_seams) = (seams.clone(), seams.clone());
    let points_seams = seams.clone();
    let (pack_seams, pack_analysis) = (seams.clone(), analysis.clone());
    let (loop_seams, prepare_seams) = (seams.clone(), seams.clone());
    let (cycle_seams, talk_seams) = (seams.clone(), seams.clone());
    let import_seams = seams.clone();
    let rows_seams = seams.clone();
    let schema_seams = seams.clone();
    let (held_seams, answer_seams) = (seams.clone(), seams.clone());
    let (banner_seams, planes_seams, run_seams) = (seams.clone(), seams.clone(), seams);
    Router::new()
        .merge(super::cycle::routes(cycle_seams))
        .merge(super::loop_page::routes(loop_seams))
        .merge(super::talk::routes(talk_seams))
        .merge(super::prepare::routes(prepare_seams))
        .merge(super::prepare_import::routes(import_seams))
        .merge(super::prepare_rows::routes(rows_seams))
        .merge(super::prepare_schema::routes(schema_seams))
        .route(
            "/agents",
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = list_seams.clone();
                async move { list(store, &seams, headers).await }
            }),
        )
        .route(
            "/availability",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Query(page): Query<BannersOf>| {
                    let seams = banner_seams.clone();
                    async move { availability(store, &seams, headers, page).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/availability",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = planes_seams.clone();
                    async move { agent_availability(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/run",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = run_seams.clone();
                    async move { agent_run(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/agents/{agent}",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = page_seams.clone();
                    async move { page(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/verb",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(asked): Form<VerbAsk>| {
                    let seams = verb_seams.clone();
                    async move { act(store, &seams, headers, agent, Asking::Verb(asked.verb)).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/held",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = held_seams.clone();
                    async move { held_panel(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/held/{answer}",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, answer)): Path<(String, String)>,
                      Form(asked): Form<HeldAsk>| {
                    let seams = answer_seams.clone();
                    async move { held_answer(store, &seams, headers, agent, answer, asked).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/turn",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(placed): Form<TurnAsk>| {
                    let seams = turn_seams.clone();
                    let asking = Asking::turn(placed.text, placed.run, placed.alone);
                    async move { act(store, &seams, headers, agent, asking).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/grants",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::grants_again::GrantsForm>| {
                    let seams = grants_seams.clone();
                    async move {
                        super::grants_again::read_again(store, &seams, headers, agent, form).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/alerts/{alert}/ack",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, alert)): Path<(String, String)>,
                      Form(form): Form<super::alerts::AckForm>| {
                    let seams = ack_seams.clone();
                    async move {
                        super::alerts::acknowledge(store, &seams, headers, agent, alert, form.version)
                            .await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/alerts/{alert}/choose",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, alert)): Path<(String, String)>,
                      Form(form): Form<super::alerts::ChoiceForm>| {
                    let seams = choose_seams.clone();
                    async move {
                        super::alerts::choose(store, &seams, headers, agent, alert, form.option).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/on-full",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::trace_settings::SettingForm>| {
                    let seams = on_full_seams.clone();
                    async move {
                        super::trace_settings::change(
                            store,
                            &seams,
                            headers,
                            agent,
                            super::trace_settings::Which::OnFull,
                            form,
                        )
                        .await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/buffer",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::trace_settings::SettingForm>| {
                    let seams = buffer_seams.clone();
                    async move {
                        super::trace_settings::change(
                            store,
                            &seams,
                            headers,
                            agent,
                            super::trace_settings::Which::Buffer,
                            form,
                        )
                        .await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/drop",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::trace_settings::DropForm>| {
                    let (seams, analysis) = (drop_seams.clone(), analysis.clone());
                    async move {
                        let of = (&seams, &analysis);
                        super::trace_settings::drop_run(store, of, headers, agent, form).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/pack",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::packs::DeleteForm>| {
                    let (seams, analysis) = (pack_seams.clone(), pack_analysis.clone());
                    async move {
                        let of = (&seams, &analysis);
                        super::packs::delete(store, of, headers, agent, form).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/retention",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::retention::DaysForm>| {
                    let seams = days_seams.clone();
                    async move {
                        super::retention::change(store, &seams, headers, agent, form).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/save-points",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<super::keeping::KeepForm>| {
                    let seams = points_seams.clone();
                    async move {
                        super::keeping::press(store, &seams, headers, agent, form).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace/store",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(query): Query<super::trace_settings::StoreQuery>| {
                    let seams = store_seams.clone();
                    async move {
                        super::trace_settings::store_page(store, &seams, headers, agent, query)
                            .await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/trace",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = trace_seams.clone();
                    async move { trace(store, seams, headers, agent).await }
                },
            ),
        )
}

pub(super) fn fault(e: impl Into<anyhow::Error>) -> Response {
    Fault::from(e.into()).into_response()
}

pub(super) fn not_found() -> Response {
    (StatusCode::NOT_FOUND, NO_SUCH_AGENT).into_response()
}

pub(super) async fn session_of(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
) -> Result<Session, Response> {
    match gate::session(store, policy, headers).await {
        Ok(Some(session)) => Ok(session),
        Ok(None) => Err(NoSession.into_response()),
        Err(e) => Err(fault(e)),
    }
}

/// **An agent the session's person may read**: the identity parsed, the
/// session standing, and a grant held on it; otherwise the same answer as
/// for an agent that does not exist.
pub(super) async fn readable(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    agent: &str,
) -> Result<(Session, AgentId, Vec<String>), Response> {
    if !is_agent_id(agent) {
        return Err((
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response());
    }
    let id: AgentId = agent.parse().map_err(|e| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, policy, headers).await?;
    let roles = store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    if roles.is_empty() {
        return Err(not_found());
    }
    Ok((session, id, roles))
}

/// **One row of the Agents list** (Spec 2.8): an agent or an open setup,
/// by name, with one plain word for where it stands and the way to it.
struct ListRow {
    label: String,
    /// The Workbench's Talk, on an agent the person holds a grant on.
    talk: Option<String>,
    /// **Beside a retired agent's label, that it is retired and its
    /// identity**, since a name retired and registered again is two rows of
    /// the same box and name, and this tells them apart.
    note: Option<String>,
    href: String,
    state: String,
    /// **Its status** (Spec 2.14): where its planes stand, from the
    /// register row, so an agent switched off reads as not connected here and is
    /// no banner on another agent's page. None for an open setup with no
    /// row, or a retired agent.
    presence: Option<super::Presence>,
    /// When it was last heard, on a row that is not connected.
    heard: Option<String>,
    /// Its open alerts, on an agent the person holds a grant on.
    alerts: i64,
    /// **The open requests a session staged that the person may carry
    /// out** (Spec 2.8, 2.17), linking to the agent's Loop lane.
    staged: i64,
    staged_href: String,
    /// **To an admin, that an open request stands no enabled person can
    /// carry out** (Spec 2.8, 2.17).
    stranded: Option<&'static str>,
}

/// **What an admin is told beside an agent** where an open request stands
/// that no enabled person holds the grant its kind takes for (Spec 2.17).
pub const STRANDED: &str = "a staged request no one here can carry out";

/// **One plain word for where an agent stands** (Spec 2.8; the operator's
/// words of 2026-11-27: "on the first tab we should have a list of agents
/// and teh create new agent button that is all"), from its register row,
/// its setup with whether any of the declaration is kept, and whether the
/// person holds a grant on it. **A load state or a transition is said only
/// under a grant** (Spec 2.13): without one the word comes from the
/// register and the setup alone, as the register page shows no agent's
/// state. In order: retired; in transition; the load state where it is
/// not `unloaded`, as `loaded`; the setup's step while it is open (waiting
/// for its appliance, paired, declaring); `ready`; confirmed; registered.
/// **While admin-con is not connected a state is the last word and says
/// so**, "loaded when last heard", and none reads as `ready` (the operator's
/// approval of 2026-12-30).
pub(crate) fn state_word(
    agent: Option<&Agent>,
    setup: Option<(&crate::store::setup::Setup, bool)>,
    granted: bool,
) -> String {
    // A machine paired in another's place has not been heard of: the row's
    // state is of the one before it.
    let granted = granted && !agent.is_some_and(|a| a.setup_running);
    let loaded = agent.filter(|_| granted).and_then(super::loaded);
    let up = agent.is_some_and(super::admin_up);
    if let Some(a) = agent {
        if a.gate.state != CredentialState::Live && a.admin.state != CredentialState::Live {
            return "retired".to_owned();
        }
        if granted && a.in_transition_at.is_some() {
            return if up {
                "in transition"
            } else {
                "in transition when last heard"
            }
            .to_owned();
        }
    }
    if loaded == Some(true) {
        return if up {
            "loaded"
        } else {
            "loaded when last heard"
        }
        .to_owned();
    }
    if let Some((setup, declared)) = setup {
        let step = if setup.in_pairing_step() {
            Some("waiting for its appliance")
        } else if setup.state == "confirmed" {
            None
        } else if declared {
            Some("declaring")
        } else {
            Some("paired")
        };
        if let Some(step) = step {
            return step.to_owned();
        }
    }
    match (loaded, up) {
        (Some(_), true) => "ready",
        (Some(_), false) => "not loaded when last heard",
        (None, _) if setup.is_some() => "confirmed",
        (None, _) => "registered",
    }
    .to_owned()
}

/// **A transition standing, as the pages say it** (Spec 2.12): with no
/// constituents, another command is in progress; with them, the processes
/// still stand, a run starting or ending or an ended run's processes still
/// being ended, which the wire does not tell apart, so the page names both
/// and picks neither. **Never "loading."** Empty where none stands.
fn transition_said(row: &Agent) -> String {
    let Some(at) = row.in_transition_at else {
        return String::new();
    };
    match row.constituents.as_deref() {
        Some(pids) if !pids.is_empty() => {
            let pids: Vec<String> = pids.iter().map(i32::to_string).collect();
            format!(
                "In transition since {}: processes {} still stand: a run starting or ending, or an ended run's processes still being ended",
                when(at),
                pids.join(" ")
            )
        }
        _ => format!(
            "In transition since {}: another command is in progress",
            when(at)
        ),
    }
}

#[derive(Template)]
#[template(path = "agents_list.html")]
struct ListPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    rows: Vec<ListRow>,
    /// The person's programs on agents they may not talk to now.
    programs: Vec<crate::store::programs::Program>,
}

/// **The Agents list** (Spec 2.8; the operator's words of 2026-11-27), the
/// Agents tab's one page: every agent and every open setup for an admin,
/// each by name with one plain state word, and one button, Create new
/// agent, which opens New agent. An admin's row opens the agent's
/// declaration: its Pair page while the setup waits for its appliance,
/// its directories page once paired, and where no setup names the agent,
/// its own page under a grant or else its row on the register. **A person
/// who is not an admin sees the agents they hold a grant on, and no
/// other**, each opening its own page, and no button: a person with none
/// sees an empty list, never an error that reveals there are agents.
async fn list(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let read = async {
        let readable = store.readable_agents(&session.person_id).await?;
        let admin = store.is_admin(&session.person_id).await?;
        let agents = if admin {
            store.agents().await?
        } else {
            readable.clone()
        };
        Ok::<_, anyhow::Error>((
            readable,
            admin,
            agents,
            store.listed_setups().await?,
            store.open_alerts_by_agent(&session.person_id).await?,
            super::Chrome::of(&store, &session.person_id).await?,
            store.loop_requests_for(&session.person_id).await?,
            if admin {
                store.loop_requests_no_one_carries().await?
            } else {
                Vec::new()
            },
            store.programs_without_a_right(&session.person_id).await?,
        ))
    };
    let (readable, admin, agents, setups, open, chrome, staged, stranded, programs) =
        match read.await {
            Ok(read) => read,
            Err(e) => return fault(e),
        };
    let staged_on = |agent: &str| {
        staged
            .iter()
            .find(|(a, _)| a == agent)
            .map_or(0, |(_, n)| *n)
    };
    let open_on = |agent: &str| open.iter().find(|(a, _)| a == agent).map_or(0, |(_, n)| *n);
    // The latest setup its pairing linked to each agent.
    let mut setup_of = std::collections::HashMap::new();
    for (setup, declared) in &setups {
        if let Some((agent_id, _)) = &setup.paired {
            setup_of.insert(agent_id.clone(), (setup, *declared));
        }
    }
    // Sorted by name and box, the live row before a retired one of the same
    // box and name, and then by identity, so the order is fixed.
    let mut rows: Vec<((String, String, bool, String), ListRow)> = agents
        .iter()
        .map(|a| {
            let id = a.agent_id.as_str();
            let retired =
                a.gate.state != CredentialState::Live && a.admin.state != CredentialState::Live;
            let granted = readable.iter().any(|r| r.agent_id == a.agent_id);
            let setup = setup_of.get(id).copied();
            let href = match setup {
                Some((s, _)) if admin => super::setup::declaration_href(s),
                _ if granted => format!("/agents/{id}"),
                _ => "/admin/agents".to_owned(),
            };
            (
                (a.name.clone(), a.r#box.clone(), retired, id.to_owned()),
                ListRow {
                    label: format!("{}/{}", a.r#box, a.name),
                    talk: (granted && !retired).then(|| format!("/workbench/talk/{id}")),
                    note: retired.then(|| format!("retired, {id}")),
                    href,
                    state: state_word(Some(a), setup, granted),
                    presence: super::presence(a),
                    heard: super::last_heard(a).map(when),
                    alerts: if granted { open_on(id) } else { 0 },
                    staged: if granted { staged_on(id) } else { 0 },
                    staged_href: format!("/agents/{id}/cycle?open=staged"),
                    stranded: (admin && stranded.iter().any(|a| a == id)).then_some(STRANDED),
                },
            )
        })
        .collect();
    if admin {
        for (setup, declared) in setups.iter().filter(|(s, _)| s.in_pairing_step()) {
            rows.push((
                (
                    setup.name.clone(),
                    String::new(),
                    false,
                    setup.setup_id.clone(),
                ),
                ListRow {
                    label: setup.name.clone(),
                    talk: None,
                    note: None,
                    href: super::setup::declaration_href(setup),
                    state: state_word(None, Some((setup, *declared)), false),
                    presence: None,
                    heard: None,
                    alerts: 0,
                    staged: 0,
                    staged_href: String::new(),
                    stranded: None,
                },
            ));
        }
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    match (ListPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        rows: rows.into_iter().map(|(_, row)| row).collect(),
        programs,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Template)]
#[template(path = "agent_page.html")]
struct AgentPage {
    /// One door serves both planes (Spec 8), which the page says.
    one_door: bool,
    here: &'static str,
    who: String,
    admin: bool,
    agent_id: String,
    label: String,
    roles: String,
    present: bool,
    /// **"Paired, setup running"** (Spec 2.12), until admin-con's service
    /// is first admitted.
    setup_running: bool,
    /// **"Admin alone"** (Spec 8): the gate plane not enrolled; `ok` while
    /// admin-con is connected, a fault while it is not.
    admin_alone: bool,
    admin_connected: bool,
    gate: String,
    admin_plane: String,
    /// The trace door, said, for the live trace's pane.
    door: String,
    /// **The trace's state and the operator's two settings** (Spec 7.11).
    trace: super::trace_settings::TracePane,
    window: &'static str,
    /// Run's two panes, the load state and the verbs, re-fetched every
    /// 15 s.
    run: RunView,
    /// The person's roles carry `turn` here, whatever is connected.
    may_talk: bool,
    chrome: super::Chrome,
    /// The two connectors, re-fetched every 15 s.
    planes: Vec<PlaneView>,
    alerts: Vec<AlertRow>,
    /// Whether the person holds `operator` here, and so acknowledges.
    can_ack: bool,
    /// The open decision prompt, with the options the person may choose.
    prompt: Option<PromptView>,
    /// The stage rail and what is left.
    stages: Vec<StageView>,
    left: String,
    /// **The page's wait for an ask's answer**, the silence bound in
    /// seconds, which the asking lines name.
    wait: u64,
    /// The Declare pane: the declaration saved under the agent's name, none
    /// where none is saved.
    declaration: Option<DeclarePane>,
    /// **An admin's force-close of the agent's hooks folder**, said with its
    /// remedy (Spec 2.17), none where none holds.
    closed: Option<&'static str>,
}

/// **Run's two panes, the load state and the verbs** (Spec 2.13): the agent
/// page's own and the fragment it re-fetches every 15 s, one view, so a
/// warning never outlives the reading it was drawn from.
struct RunView {
    agent_id: String,
    /// Where the agent stands, and what of it is not known (Spec 2.14).
    now: super::Standing,
    load_state: String,
    tuple: String,
    constituents: String,
    ceiling: String,
    door: String,
    /// The transition standing beside the last state, said; empty where
    /// none stands.
    transition: String,
    /// When the load state was last written, for the pane's source line;
    /// empty where it never was.
    state_at: String,
    /// Every lifecycle verb, each offered or disabled with why.
    verbs: Vec<VerbView>,
    /// **Read the grants again**, rendered, where a verb the person's grants
    /// carry is above the connection's ceiling (Spec 7.2).
    grants_again: Option<String>,
    /// Whether any verb is offered.
    offered: bool,
    /// Whether any offered verb carries a warning, and so whether the pane
    /// names the table's source.
    warned: bool,
    /// The commit admin's state table was read at, which that line names.
    state_table_at: &'static str,
    /// **The unload's risk under `hold` while the lines are not taken**
    /// (Spec 7.11, contract section 8.5.5), said beside the verbs.
    unload_risk: Option<&'static str>,
    /// **What the parts of the agent's latest run wrote last** (Spec 6.6),
    /// each a sentence, where a fault on its trace says so.
    last_words: Vec<String>,
}

impl RunView {
    /// Whether `verb` is among the verbs offered.
    fn offers(&self, verb: &str) -> bool {
        self.verbs.iter().any(|v| v.verb == verb && v.why.is_none())
    }
}

/// Why a verb the person's grants carry is not offered where the
/// connection's ceiling lacks it.
const ABOVE_THE_CEILING: &str = "above the ceiling";

/// **The verbs admin-con's live connection declares it may run**: the
/// ceiling's copy on the row while the admin plane is connected, none
/// otherwise.
pub(super) fn live_ceiling(row: &Agent) -> Vec<String> {
    row.ceiling
        .as_ref()
        .filter(|_| row.admin.connected)
        .cloned()
        .unwrap_or_default()
}

/// The trace door as the pages say it.
fn door_said(row: &Agent) -> String {
    row.trace_door
        .map(|open| {
            format!(
                "{}{}",
                if open { "open" } else { "closed" },
                stamp(row.trace_door_at)
            )
        })
        .unwrap_or_else(|| "not reported".to_owned())
}

impl RunView {
    /// **Run's panes from the row and the person's verbs on the agent.**
    /// **Every lifecycle verb is on the page**: offered where the grants
    /// carry it and the live connection's ceiling grants it, disabled with
    /// why otherwise, never hidden. Presentation alone: the ask checks
    /// everything again. **An offered verb that admin's state table refuses
    /// in the row's last reading carries a warning** and stays offered
    /// ("warn, do not refuse").
    /// `asks_show_at_close` is the listener's word on the live admin
    /// connection ([`Listener::asks_show_at_close`]).
    fn of(
        row: &Agent,
        granted: &std::collections::BTreeSet<String>,
        asks_show_at_close: Option<bool>,
    ) -> RunView {
        let ceiling = live_ceiling(row);
        let read = if !ceiling.iter().any(|c| c == "show") {
            CloseRead::OutsideCeiling
        } else if asks_show_at_close == Some(true) {
            CloseRead::Show
        } else {
            CloseRead::NotAsked
        };
        // **A state by event under a door that closed after it** (Spec
        // 2.12): the load state, the warnings and the constituents read
        // before the close say so.
        let closed = super::admin_table::closed_after_row(row);
        let verbs: Vec<VerbView> = VOCABULARY
            .into_iter()
            .filter(|verb| lifecycle(verb))
            .map(|verb| {
                let why = if !granted.contains(verb) {
                    Some("not in your roles")
                } else if !row.admin.connected {
                    Some("admin-con not connected")
                } else if !ceiling.iter().any(|c| c == verb) {
                    Some(ABOVE_THE_CEILING)
                } else {
                    None
                };
                VerbView {
                    verb,
                    why,
                    warning: why
                        .is_none()
                        .then(|| super::admin_table::warning(verb, row, read))
                        .flatten(),
                }
            })
            .collect();
        let grants_again = verbs
            .iter()
            .any(|v| v.why == Some(ABOVE_THE_CEILING))
            .then(|| {
                let agent = row.agent_id.as_str();
                super::grants_again::form(agent, &format!("/agents/{agent}"))
            })
            .flatten();
        let none = || "none held".to_owned();
        RunView {
            grants_again,
            agent_id: row.agent_id.as_str().to_owned(),
            now: super::standing(row),
            load_state: row
                .load_state
                .as_ref()
                .map(|state| match closed {
                    Some((state_at, door_at)) => format!(
                        "{state}, by event at {}. The trace door closed after it, at {}: no event has moved it since, and {}.",
                        state_at.format(TO_THE_MS),
                        door_at.format(TO_THE_MS),
                        super::admin_table::who_reads(read, "it")
                    ),
                    None => format!(
                        "{state}, by {}{}",
                        row.state_source.as_deref().unwrap_or("an unnamed source"),
                        stamp(row.load_state_at)
                    ),
                })
                .unwrap_or_else(none),
            tuple: row
                .tuple
                .as_ref()
                .map(|tuple| {
                    format!(
                        "{tuple}, by {}{}",
                        row.tuple_source.as_deref().unwrap_or("an unnamed source"),
                        stamp(row.tuple_at)
                    )
                })
                .unwrap_or_else(none),
            constituents: row
                .constituents
                .as_ref()
                .map(|pids| {
                    let pids: Vec<String> = pids.iter().map(i32::to_string).collect();
                    // Read by `show` at or before the close, under a state
                    // by event the close left standing.
                    let before_close = closed.zip(row.constituents_at).filter(|((_, door_at), read_at)| {
                        read_at.timestamp_millis() <= door_at.timestamp_millis()
                    });
                    match before_close {
                        Some(((_, door_at), read_at)) => format!(
                            "{}, by show at {}. The trace door closed after it, at {}: nothing has read them since, and {}.",
                            pids.join(" "),
                            read_at.format(TO_THE_MS),
                            door_at.format(TO_THE_MS),
                            super::admin_table::who_reads(read, "them")
                        ),
                        None => format!("{}{}", pids.join(" "), stamp(row.constituents_at)),
                    }
                })
                .unwrap_or_else(none),
            ceiling: row
                .ceiling
                .as_ref()
                .map(|c| format!("{}{}", c.join(" "), stamp(row.ceiling_at)))
                .unwrap_or_else(|| "none declared".to_owned()),
            door: door_said(row),
            transition: transition_said(row),
            state_at: row.load_state_at.map(when).unwrap_or_default(),
            offered: verbs.iter().any(|v| v.why.is_none()),
            warned: verbs.iter().any(|v| v.warning.is_some()),
            verbs,
            state_table_at: super::admin_table::STATE_TABLE_READ_AT,
            unload_risk: None,
            last_words: Vec::new(),
        }
    }
}

/// **A lifecycle verb on the agent page**: offered as its form, or
/// disabled with why, never hidden (the Controls README).
struct VerbView {
    verb: &'static str,
    why: Option<&'static str>,
    /// **The warning beside an offered verb** that admin's state table
    /// refuses in the row's last reading (`admin_table`, Spec 2.13): the
    /// verb is offered still. None for a disabled verb.
    warning: Option<String>,
}

/// An alert as the agent page lists it.
struct AlertRow {
    alert_id: String,
    kind: String,
    /// Where it came from, said for the page (Spec 2.14).
    from: &'static str,
    subject: String,
    summary: String,
    detail: String,
    occurrences: i32,
    raised: String,
    last: String,
    restored: String,
    acknowledged: String,
    version: i64,
    open: bool,
}

/// One of an agent's two connectors, as the listener knows it: its word,
/// the hue the word stands in, and what the word does not say.
pub(crate) struct PlaneView {
    pub(crate) connector: &'static str,
    pub(crate) word: &'static str,
    pub(crate) hue: &'static str,
    pub(crate) detail: String,
}

/// **An agent's two connectors** (Spec 2.14): a live connection's last
/// frame read, any frame, heartbeats included, from the listener's memory;
/// a plane down since its link state last changed, where the row knows it;
/// a plane whose credential is not live, as such.
pub(crate) fn planes_of(listener: &Listener, row: &Agent) -> Vec<PlaneView> {
    use crate::link::frames::Plane;
    [
        (
            Plane::Admin,
            &row.admin,
            "admin-con",
            "agent unavailable, admin-con down",
        ),
        (
            Plane::Gate,
            &row.gate,
            "gate-con",
            "turns unavailable, gate-con down",
        ),
    ]
    .into_iter()
    .map(|(plane, credential, connector, down)| {
        // **A plane not enrolled is no fault** (Spec 8): gate-con is
        // created at the loop's install, and no "down" is said for it.
        if credential.state == CredentialState::None {
            return PlaneView {
                connector,
                word: "not enrolled",
                hue: "ok",
                detail: format!("{connector} is created at the loop's install"),
            };
        }
        let heard = (credential.state == CredentialState::Live)
            .then(|| listener.last_heard(&row.agent_id, plane))
            .flatten();
        let detail = if credential.state != CredentialState::Live {
            "its credential is not live".to_owned()
        } else if let Some(heard) = heard {
            format!("last heard {} s ago", heard.as_secs())
        } else {
            match credential.link_at {
                Some(at) if !credential.connected => format!("{down} since {}", when(at)),
                None if !credential.connected => format!("{down}, never connected"),
                _ => format!("{down}: its connection is not admitted here"),
            }
        };
        let (word, hue) = if heard.is_some() {
            ("connected", "ok")
        } else {
            ("not connected", "hold")
        };
        PlaneView {
            connector,
            word,
            hue,
            detail,
        }
    })
    .collect()
}

#[derive(Template)]
#[template(path = "availability_banners.html")]
struct BannersFragment {
    chrome: super::Chrome,
}

#[derive(Template)]
#[template(path = "agent_planes.html")]
struct PlanesFragment {
    planes: Vec<PlaneView>,
}

#[derive(Template)]
#[template(path = "agent_run.html")]
struct RunFragment {
    run: RunView,
}

#[derive(Template)]
#[template(path = "refused.html")]
struct RefusedFragment<'a> {
    words: &'a str,
}

/// **A poll's refusal, drawn in the pane it re-fetches** (Spec 2.8), at its
/// own status, which the page-wide configuration swaps in.
fn refused_fragment(status: StatusCode, words: &str) -> Response {
    let mut answer = fragment(RefusedFragment { words }.render());
    if answer.status() == StatusCode::OK {
        *answer.status_mut() = status;
    }
    answer
}

/// A fragment, kept from every cache.
fn fragment(rendered: askama::Result<String>) -> Response {
    match rendered {
        Ok(html) => (
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            Html(html),
        )
            .into_response(),
        Err(e) => fault(e),
    }
}

/// **The session a fragment re-fetch names, its last use left as it was**:
/// a poll is not the person's use.
async fn background_session(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
) -> Result<Session, Response> {
    match gate::session_in_background(store, policy, headers).await {
        Ok(Some(session)) => Ok(session),
        Ok(None) => Err(NoSession.into_response()),
        Err(e) => Err(fault(e)),
    }
}

/// **The agent whose banners a page re-fetches**, named in the query by
/// the page about it; none on a page from before banners were scoped to
/// their agent, which then draws none.
#[derive(Debug, Default, serde::Deserialize)]
struct BannersOf {
    #[serde(default)]
    agent: Option<String>,
    /// A Workbench page of the agent being made ([`super::Chrome::making`]).
    #[serde(default)]
    making: bool,
}

/// **The banners, re-fetched every 15 s by the page itself** (Spec 2.14):
/// the page's own agent's alone, through the session gate and the grant
/// scoping as at the page's load. An identity not of its shape is refused
/// 400; one the person holds no grant on draws no banner, as an unknown
/// one.
async fn availability(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    BannersOf { agent, making }: BannersOf,
) -> Response {
    if agent.as_deref().is_some_and(|a| !is_agent_id(a)) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let session = match background_session(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let chrome = match agent.as_deref() {
        Some(agent) => match super::Chrome::for_agent(&store, &session.person_id, agent).await {
            Ok(chrome) => {
                chrome
                    .with_hold(&store, &seams.asker, &session.person_id)
                    .await
            }
            Err(e) => Err(e),
        },
        None => super::Chrome::of(&store, &session.person_id).await,
    };
    match chrome {
        Ok(chrome) => {
            let chrome = if making { chrome.making() } else { chrome };
            fragment(BannersFragment { chrome }.render())
        }
        Err(e) => fault(e),
    }
}

/// **An agent a fragment re-fetch may read**, as [`readable`] but through
/// [`background_session`]: the identity parsed (400), the session standing
/// (401), a grant held on it (otherwise 404, as an unknown agent).
pub(super) async fn readable_in_background(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    agent: &str,
) -> Result<(Session, AgentId), Response> {
    if !is_agent_id(agent) {
        return Err((
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response());
    }
    let id: AgentId = agent.parse().map_err(|e| fault(anyhow::Error::msg(e)))?;
    let session = background_session(store, policy, headers).await?;
    match store.roles_on(&session.person_id, &id).await {
        Ok(roles) if roles.is_empty() => {
            Err(refused_fragment(StatusCode::NOT_FOUND, NO_SUCH_AGENT))
        }
        Ok(_) => Ok((session, id)),
        Err(e) => Err(fault(e)),
    }
}

/// **One agent's connectors, re-fetched every 15 s by its page**: an agent
/// without a grant answers as an unknown one.
async fn agent_availability(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
) -> Response {
    let (_, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    match store.agent(&id).await {
        Ok(Some(row)) => fragment(
            PlanesFragment {
                planes: planes_of(&seams.asker, &row),
            }
            .render(),
        ),
        Ok(None) => refused_fragment(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
        Err(e) => fault(e),
    }
}

/// **Run's two panes, re-fetched every 15 s by the agent page** (Spec
/// 2.13): the load state and the verbs from the row as it stands, through
/// the session gate without refreshing the session's last use and through
/// the grant scoping as at the page's load, so the state a load answered
/// past the silence bound reaches the page without a reload, and a warning
/// with it.
async fn agent_run(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await
    {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return refused_fragment(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
        Err(e) => return fault(e),
    };
    let granted = match store.verbs_on(&session.person_id, &id).await {
        Ok(granted) => granted,
        Err(e) => return fault(e),
    };
    let mut run = RunView::of(&row, &granted, seams.asker.asks_show_at_close(&id));
    run.last_words = crate::last_words::standing(seams.asker.windows(), id.as_str());
    run.unload_risk = match unload_risk(&store, &seams.asker, &row, &run).await {
        Ok(risk) => risk,
        Err(e) => return fault(e),
    };
    fragment(RunFragment { run }.render())
}

/// **The unload's risk, said beside the verbs** (Spec 7.11), where
/// `unload` is among them offered, `hold` is in force and the lines are not
/// taken; where it is not offered, nothing is read.
async fn unload_risk(
    store: &Store,
    listener: &Listener,
    row: &Agent,
    run: &RunView,
) -> anyhow::Result<Option<&'static str>> {
    if !run.offers("unload") {
        return Ok(None);
    }
    Ok(super::trace_settings::unload_at_risk(store, listener, row)
        .await?
        .then_some(super::trace_settings::UNLOAD_RISK))
}

/// An open decision prompt, as its `<dialog open>` shows it.
struct PromptView {
    alert_id: String,
    summary: String,
    options: Vec<(&'static str, &'static str)>,
}

pub(super) fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

fn stamp(at: Option<chrono::DateTime<chrono::Utc>>) -> String {
    at.map(|at| format!(" (since {})", at.format("%Y-%m-%d %H:%M:%S UTC")))
        .unwrap_or_default()
}

fn plane(credential: &crate::link::register::Credential) -> String {
    let state = match credential.state {
        CredentialState::Live => "live",
        CredentialState::Revoked => "revoked",
        CredentialState::None => {
            return "not enrolled: gate-con is created at the loop's install".to_owned();
        }
    };
    let link = if credential.connected {
        "connected"
    } else {
        "not connected"
    };
    format!("credential {state}, {link}{}", stamp(credential.link_at))
}

/// **One agent's register row and the person's roles on it**, for a
/// person holding a grant: presence per plane, the declared ceiling, the
/// trace door, the load state with its source and date, the run's tuple
/// and constituents where held.
async fn page(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row: Agent = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let admin = match store.is_admin(&session.person_id).await {
        Ok(admin) => admin,
        Err(e) => return fault(e),
    };
    // **The verbs offered**: the person's grants carry them and the live
    // connection's declared ceiling grants them. Presentation alone: the
    // ask checks everything again.
    let granted = match store.verbs_on(&session.person_id, &id).await {
        Ok(granted) => granted,
        Err(e) => return fault(e),
    };
    let ceiling = live_ceiling(&row);
    // **The agent's alerts** (Spec 2.14): seen by every grant holder,
    // acknowledged by an `operator` holder; the open prompt offers only the
    // options the person's grants and the connection's ceiling carry, and
    // each choice is checked again as the person's asks.
    let stored = match store.alerts_on(&id, 50).await {
        Ok(stored) => stored,
        Err(e) => return fault(e),
    };
    let chrome = match super::Chrome::for_agent(&store, &session.person_id, id.as_str()).await {
        Ok(chrome) => match chrome
            .with_hold(&store, &seams.asker, &session.person_id)
            .await
        {
            Ok(chrome) => chrome,
            Err(e) => return fault(e),
        },
        Err(e) => return fault(e),
    };
    // **The declaration saved under the agent's name** (Spec 2.13), for
    // every reader, and no pane where none is saved. **A read that fails here
    // fails the pane alone** (the Planner's read of 2026-11-13): logged, said
    // in the pane, never an error for the page that carries Run.
    let named = store.declaration_named(&row.name).await;
    if let Err(e) = &named {
        tracing::error!(agent = %id.as_str(), "the declaration saved under the name could not be read: {e:#}");
    }
    let declaration = match Head::of(&named) {
        Some(head) => Some(DeclarePane::of(&store, &row, head, admin, &session.person_id).await),
        None => None,
    };
    // **No screen writes a declaration now** (the Planner's brief of
    // 2026-11-28, part 5): the rail links Provision alone, an admin's, and
    // the Agents list opens the agent's declaration on the setup pages.
    let links: Vec<(u8, String)> = if admin {
        vec![(2, "/admin/agents".to_owned())]
    } else {
        Vec::new()
    };
    let can_ack = roles.iter().any(|r| r == "operator");
    let carries = |verb: &str| granted.contains(verb) && ceiling.iter().any(|c| c == verb);
    let prompt = stored
        .iter()
        .find(|a| a.acknowledged_at.is_none() && a.kind == "save_point_missed")
        .map(|a| PromptView {
            alert_id: a.alert_id.clone(),
            summary: a.summary.clone(),
            options: [
                (
                    crate::link::listener::SAVE_POINT_THEN_UNLOAD,
                    "Save point, then unload (the unload only once the save point is taken and read back to its manifest line)",
                    carries("save-point") && carries("unload"),
                ),
                (
                    crate::link::listener::FORCE_UNLOAD,
                    "Force-unload (what came after the last published save point may be lost)",
                    carries("force-unload"),
                ),
            ]
            .into_iter()
            .filter(|(option, _, offered)| {
                *offered && a.options.iter().any(|o| o == option)
            })
            .map(|(option, label, _)| (option, label))
            .collect(),
        });
    let alerts = stored
        .into_iter()
        .map(|a| AlertRow {
            open: a.acknowledged_at.is_none(),
            acknowledged: match (a.acknowledged_at, &a.acknowledged_by) {
                (Some(at), Some(by)) => format!("acknowledged {} by {by}", when(at)),
                _ => String::new(),
            },
            restored: a
                .restored_at
                .map(|at| format!("contact restored {}", when(at)))
                .unwrap_or_default(),
            raised: when(a.raised_at),
            last: when(a.last_at),
            from: match a.source.as_str() {
                "admin" => "the box, not through WeaverWeb",
                "admin-con" => "admin-con",
                "gate-con" => "gate-con",
                "trace" => "the agent's trace",
                _ => "WeaverWeb",
            },
            alert_id: a.alert_id,
            kind: a.kind,
            subject: a.subject,
            summary: a.summary,
            detail: a.detail,
            occurrences: a.occurrences,
            version: a.version,
        })
        .collect();
    let mut run = RunView::of(
        &row,
        &granted,
        seams.asker.asks_show_at_close(&row.agent_id),
    );
    run.last_words = crate::last_words::standing(seams.asker.windows(), id.as_str());
    run.unload_risk = match unload_risk(&store, &seams.asker, &row, &run).await {
        Ok(risk) => risk,
        Err(e) => return fault(e),
    };
    let trace =
        match super::trace_settings::TracePane::of(&store, &seams.asker, &row, can_ack).await {
            Ok(trace) => trace,
            Err(e) => return fault(e),
        };
    let page = AgentPage {
        one_door: seams.asker.one_door(),
        here: "agents",
        who: session.name,
        admin,
        agent_id: row.agent_id.as_str().to_owned(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        present: row.present(),
        admin_alone: row.admin_alone(),
        admin_connected: row.admin.connected,
        setup_running: row.setup_running,
        gate: plane(&row.gate),
        admin_plane: plane(&row.admin),
        door: door_said(&row),
        window: LIVE_WINDOW,
        run,
        trace,
        may_talk: granted.contains("turn"),
        chrome,
        planes: planes_of(&seams.asker, &row),
        alerts,
        can_ack,
        prompt,
        stages: stages(&links),
        left: left(),
        wait: seams.asker.silence().as_secs(),
        declaration,
        closed: match store.agent_path(&row.agent_id).await {
            Ok(held) => held.closed.map(|_| super::agent_path::CLOSED_SAID),
            Err(e) => return fault(e),
        },
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// A verb asked from the agent's page.
#[derive(serde::Deserialize)]
struct VerbAsk {
    verb: String,
}

/// A turn placed on the agent, from Talk or the data cycle: its text, which goes into its
/// frame and nowhere else.
#[derive(serde::Deserialize)]
struct TurnAsk {
    text: String,
    /// The run of the talk that the page showed, empty where it knew none.
    #[serde(default)]
    run: String,
    /// The page shows that talk alone, a fork on the Analysis tab.
    #[serde(default)]
    alone: bool,
}

/// **What a page's form carries of the talk that it shows** (Spec 6.6): the run
/// that is loaded as the page is drawn. An answer that names another puts that
/// one in its place, so that the same words can be sent again on purpose.
#[derive(Template)]
#[template(path = "talk_run.html")]
struct RunNow {
    said: String,
    run: Option<String>,
}

/// What the page asks: a verb, or a turn's text and the run of the talk that
/// the page showed, where it named one, and whether it shows that one alone.
pub(super) enum Asking {
    Verb(String),
    Turn(String, Option<String>, bool),
}

/// Why a message for a fork went nowhere, once another talk stands.
const FORK_IS_OVER: &str = "Your message was not sent. This fork is over, and the agent is in another talk now. Load this page again to see how it stands.";

impl Asking {
    /// A turn as a page's form holds it.
    pub(super) fn turn(text: String, run: String, alone: bool) -> Asking {
        Asking::Turn(text, Some(run).filter(|run| !run.is_empty()), alone)
    }
}

/// **An ask answered, before any page draws it** ([`asked`]).
pub(super) struct Placed {
    pub(super) row: Agent,
    pub(super) person_id: String,
    name: String,
    /// The first record's identity.
    first: String,
    pub(super) shown: Shown,
}

/// **A lifecycle verb**: the roles' vocabulary without `turn`, which is a
/// turn's and not a verb's, without the loop's two lines, which are asked
/// by frames of their own carrying the wire file or reading it back (Spec
/// 7.4), without the prompt's three lines, which the Loop page alone
/// asks (Spec 7.5), without the model's check, which Confirm's pane alone
/// asks (Spec 7.6), without the move's two lines, which the schema's
/// page alone asks (Spec 7.9), without a held turn's two answers,
/// which go by the `held_turn` frame alone (the operator contract's
/// section 8.17), without the faces' three lines, each asked by a
/// frame of its own (Spec 7.12), without a replay (Spec 7.16), and without
/// what the agent keeps, which the trace store's page asks (Spec 7.13);
/// never by the page's plain forms.
fn lifecycle(verb: &str) -> bool {
    verb != "turn"
        && !crate::store::identity::LOOP_LINES.contains(&verb)
        && !crate::store::identity::PROMPT_LINES.contains(&verb)
        && !crate::store::identity::CHECK_LINES.contains(&verb)
        && !crate::store::identity::MOVE_LINES.contains(&verb)
        && !crate::store::identity::HOLD_LINES.contains(&verb)
        && !crate::store::identity::FACE_LINES.contains(&verb)
        && !crate::store::identity::REPLAY_LINES.contains(&verb)
        && !crate::store::identity::KEEP_LINES.contains(&verb)
        && VOCABULARY.contains(&verb)
}

#[derive(Template)]
#[template(path = "verb_answer.html")]
struct VerbPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    answer: Answer,
}

/// **An ask's answer, as the pane that asked and the answer page both draw
/// it** (Spec 2.13): one fragment, `answer.html`, so the two cannot drift.
#[derive(Clone)]
struct Answer {
    agent_id: String,
    label: String,
    /// The verb asked, or `turn`.
    verb: String,
    /// The first record's identity; empty where nothing was asked.
    first: String,
    /// The mark before the words where admin or the gate did not answer:
    /// [`NOT_ASKED`] for a refusal, [`IN_FLIGHT`] past the page's wait.
    mark: Option<&'static str>,
    kind: String,
    detail: String,
    /// admin's exit status where it answered; `None` where it was not run
    /// or not answered, and for a turn.
    exit: Option<i32>,
    /// **How long the run took and when it started**, as the service named
    /// them (its version 7), said beside the exit status; `None` where the
    /// service named no time.
    took: Option<String>,
    /// **The leg an `unload` stopped at its save point missed** (Spec
    /// 2.14), whose prompt the answer states, its options chosen on the
    /// agent's page, where the alert stands.
    missed: Option<String>,
    /// admin's stderr beside its answer, where it wrote any.
    stderr: Option<Said>,
    /// **What the page says of a load the agent's service refused** (Spec
    /// 7.11), with what the operator does.
    feed_said: Option<String>,
}

#[derive(Template)]
#[template(path = "answer.html")]
struct AnswerFragment {
    answer: Answer,
}

/// The mark of an ask the console refused or held: nothing left it.
const NOT_ASKED: &str = "not asked";
/// The mark of an ask not answered within the page's wait.
const IN_FLIGHT: &str = "in flight";

/// **Whether the page's htmx made the request** (Spec 2.13): its
/// `HX-Request` header, which a post made without a script never carries.
pub(super) fn in_place(headers: &HeaderMap) -> bool {
    headers
        .get("hx-request")
        .is_some_and(|v| v.as_bytes() == b"true")
}

/// **An answer drawn in the pane that asked** (Spec 2.13), at its status,
/// kept from every cache.
fn answered_in_place(status: StatusCode, answer: Answer) -> Response {
    let mut drawn = fragment(AnswerFragment { answer }.render());
    if drawn.status() == StatusCode::OK {
        *drawn.status_mut() = status;
    }
    drawn
}

/// **An ask refused before anything left the server**, at its status: in
/// the pane that asked, through htmx, marked [`NOT_ASKED`] and carrying no
/// agent's label and no record, so an agent without a grant answers as an
/// unknown one; as its bare words otherwise, as before.
pub(super) fn refuse(
    htmx: bool,
    status: StatusCode,
    asked: &str,
    words: impl Into<String>,
) -> Response {
    let words = words.into();
    if !htmx {
        return (status, words).into_response();
    }
    answered_in_place(
        status,
        Answer {
            agent_id: String::new(),
            label: String::new(),
            verb: asked.to_owned(),
            first: String::new(),
            mark: Some(NOT_ASKED),
            kind: words,
            detail: String::new(),
            exit: None,
            took: None,
            missed: None,
            stderr: None,
            feed_said: None,
        },
    )
}

/// **A refusal's words in the plane's own terms**: a turn's connector is
/// gate-con, and what it places is a turn, where the listener's words name
/// admin-con and a verb.
/// **The status a refusal of a person's ask is answered at** (Spec 2.8,
/// 2.13), one rule for an ask in place and a decision's steps (Spec 2.14):
/// no grant as an unknown agent (404); the grants' verbs or the ceiling not
/// carrying it (403); the same person's same verb in flight, held, its
/// first named and nothing sent (409); not connected, the persons' slots
/// all taken, the connection lost after the first, or the ask's bound
/// passed on the server's own waits, its asker's deadline where one was
/// given and came first (503). Everything else is the server's
/// own failure, a fault (500).
pub(super) fn refusal_status(refused: &VerbError) -> StatusCode {
    match refused {
        VerbError::NoGrant => StatusCode::NOT_FOUND,
        VerbError::NotGranted { .. } | VerbError::OutsideCeiling { .. } => StatusCode::FORBIDDEN,
        VerbError::AlreadyAsked { .. } | VerbError::CheckOwed { .. } => StatusCode::CONFLICT,
        VerbError::NotConnected
        | VerbError::Busy
        | VerbError::Lost
        | VerbError::Stalled
        | VerbError::PastAskersDeadline => StatusCode::SERVICE_UNAVAILABLE,
        VerbError::Overtaken
        | VerbError::FirstWaits
        | VerbError::OtherTalk(_)
        | VerbError::NotTaken(_) => StatusCode::CONFLICT,
        VerbError::Unanswered
        | VerbError::Fault(_)
        | VerbError::ServerAsksShowOnly { .. }
        | VerbError::Audit
        | VerbError::Server(_)
        | VerbError::Shed => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn refusal_words(refused: &VerbError, turn: bool) -> String {
    match (refused, turn) {
        (VerbError::NotConnected, true) => {
            "no gate-con is connected for this agent: the turn was not placed".to_owned()
        }
        (VerbError::Busy, true) => {
            "gate-con's slots for persons' asks are all taken: the turn was not placed, place it again"
                .to_owned()
        }
        (VerbError::Lost, true) => {
            "the connection ended before the turn left: it was not placed".to_owned()
        }
        _ => refused.to_string(),
    }
}

/// **admin's own words beside its answer** (Spec 2.13): text admin wrote,
/// cut at [`STDERR_BOUND`] bytes at a character boundary as an alert's
/// reason cuts it, shown on the page escaped as every value is, and never
/// parsed or read for meaning by this console.
#[derive(Clone)]
struct Said {
    text: String,
    /// The bound, where the text was cut at it.
    cut_at: Option<usize>,
}

impl Said {
    /// What admin wrote, `None` where it wrote nothing but blanks.
    fn of(text: Option<&str>) -> Option<Said> {
        let text = text.filter(|t| !t.trim().is_empty())?;
        let kept = bounded(text, STDERR_BOUND);
        let cut_at = (kept.len() < text.len()).then_some(STDERR_BOUND);
        Some(Said { text: kept, cut_at })
    }
}

/// admin's or the gate's answer to an ask as its pane shows it.
pub(super) struct Shown {
    pub(super) status: StatusCode,
    mark: Option<&'static str>,
    pub(super) kind: String,
    pub(super) detail: String,
    pub(super) exit: Option<i32>,
    took: Option<String>,
    pub(super) missed: Option<String>,
    stderr: Option<Said>,
    /// admin's answer itself, where it came, for what the page says of it.
    pub(super) outcome: Option<crate::link::frames::VerbOutcome>,
    /// The gate's close of a turn, where it came.
    pub(super) close: Option<crate::adapters::gate::GateClose>,
}

/// **A run's time as the answer says it**: how long it took and when its
/// root program started, as `took 1.84 s, started 2026-12-12 01:20:00
/// UTC`; a start past the clock's range says the duration alone.
fn took_said(took: crate::link::frames::Took) -> String {
    let elapsed = crate::link::admin_service::seconds(took.elapsed_ms);
    match i64::try_from(took.started_ms)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
    {
        Some(at) => format!("took {elapsed}, started {}", when(at)),
        None => format!("took {elapsed}"),
    }
}

impl Shown {
    /// An answer that carried none of admin's words.
    fn bare(kind: impl Into<String>, detail: String) -> Shown {
        Shown {
            status: StatusCode::OK,
            mark: None,
            kind: kind.into(),
            detail,
            exit: None,
            took: None,
            missed: None,
            stderr: None,
            outcome: None,
            close: None,
        }
    }

    /// **Not answered within the page's wait** (Spec 2.13): 202, when the
    /// server took the ask, the wait, that the connection still holds it,
    /// and where its outcome goes. The connection holds it in fact: one
    /// that ended would have answered the ask unanswered, not run out the
    /// wait.
    fn in_flight(said: String) -> Shown {
        Shown {
            status: StatusCode::ACCEPTED,
            mark: Some(IN_FLIGHT),
            ..Shown::bare(said, String::new())
        }
    }
}

/// **A person's verb, asked through the server** (Spec 2.13): parsed,
/// resolved, asked under the listener's hold, and its answer shown, or
/// 202 past the silence bound naming its first record. **Through htmx the
/// answer is drawn in the pane that asked**, refusals among it at their
/// own status; a post without htmx gets the answer page, and a refusal its
/// bare words, as before.
async fn act(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    asking: Asking,
) -> Response {
    let htmx = in_place(&headers);
    let verb = match &asking {
        Asking::Verb(verb) => verb.clone(),
        Asking::Turn(..) => "turn".to_owned(),
    };
    let Placed {
        row,
        person_id,
        name,
        first,
        shown,
    } = match asked(&store, seams, &headers, &agent, asking).await {
        Ok(placed) => placed,
        Err(refused) => return refused,
    };
    let feed_said = match &shown.outcome {
        Some(outcome) => {
            super::trace_settings::load_refusal_said(&store, &row.agent_id, &verb, outcome).await
        }
        None => None,
    };
    let answer = Answer {
        agent_id: row.agent_id.as_str().to_owned(),
        label: format!("{}/{}", row.r#box, row.name),
        verb,
        first,
        mark: shown.mark,
        kind: shown.kind,
        detail: shown.detail,
        exit: shown.exit,
        took: shown.took,
        missed: shown.missed,
        stderr: shown.stderr,
        feed_said,
    };
    if htmx {
        return answered_in_place(shown.status, answer);
    }
    let (admin, chrome) = match (
        store.is_admin(&person_id).await,
        super::Chrome::for_agent(&store, &person_id, row.agent_id.as_str()).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let page = VerbPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        answer,
    };
    match page.render() {
        Ok(html) => (shown.status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The ask itself, as [`act`] and the Workbench's Talk place it** (Spec
/// 2.13, 6.6): every check, the record and the answer, or the refusal drawn
/// for the pane that asked.
pub(super) async fn asked(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    asking: Asking,
) -> Result<Placed, Response> {
    let htmx = in_place(headers);
    let (asked, turn) = match &asking {
        Asking::Verb(verb) => (verb.clone(), false),
        Asking::Turn(..) => ("turn".to_owned(), true),
    };
    let refusal_of = |status: StatusCode, words: String| refuse(htmx, status, &asked, words);
    if !is_agent_id(agent) {
        return Err(refusal_of(
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape".to_owned(),
        ));
    }
    // **The payload parsed first**: a turn's text is checked against the
    // gate's own line bound here, so a `line_too_long` is the ask's fault
    // and never reaches gate-con. Nothing of the text is answered back.
    match &asking {
        Asking::Verb(verb) if !lifecycle(verb) => {
            return Err(refusal_of(
                StatusCode::BAD_REQUEST,
                "not a lifecycle verb".to_owned(),
            ));
        }
        Asking::Turn(text, ..) if text.trim().is_empty() => {
            return Err(refusal_of(
                StatusCode::BAD_REQUEST,
                "a turn needs its text".to_owned(),
            ));
        }
        Asking::Turn(text, ..) if !fits_the_line(text) => {
            return Err(refusal_of(
                StatusCode::BAD_REQUEST,
                "the turn is longer than the gate's line bound".to_owned(),
            ));
        }
        _ => {}
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return Err(fault(anyhow::Error::msg(e))),
    };
    let session = match session_of(store, &seams.policy, headers).await {
        Ok(session) => session,
        Err(answer) => return Err(answer),
    };
    // **Admitted before anything is resolved**: past the server's bound on
    // outstanding asks, or the person's share of it, the request is not
    // taken, a known agent and an unknown one alike, and nothing is
    // recorded, as for a malformed one; a record per shed request would
    // rebuild the growth the bound prevents.
    let Some(admission) = seams.asker.admit_ask(&session.person_id) else {
        return Err(refusal_of(
            StatusCode::SERVICE_UNAVAILABLE,
            VerbError::Shed.to_string(),
        ));
    };
    // **Resolved before any record**: an agent the register does not hold
    // is unknown, and nothing is recorded of it.
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return Err(refusal_of(StatusCode::NOT_FOUND, NO_SUCH_AGENT.to_owned())),
        Err(e) => return Err(fault(e)),
    };
    // **The first message of a talk that plays on goes before any other**
    // (Spec 6.8). Said to who may send one alone; the ask itself refuses
    // anybody else, as at any time.
    if turn && seams.asker.waits_first(&id) {
        match store.verbs_on(&session.person_id, &id).await {
            Ok(verbs) if verbs.contains("turn") => {
                return Err(refusal_of(
                    StatusCode::CONFLICT,
                    VerbError::FirstWaits.to_string(),
                ));
            }
            Ok(_) => {}
            Err(e) => return Err(fault(e)),
        }
    }
    let asker = Asker::session(session.session_id, session.person_id.clone());
    let alone = matches!(asking, Asking::Turn(_, _, true));
    let mut meant = None;
    let act = match asking {
        Asking::Verb(verb) => Act::Verb(verb),
        Asking::Turn(text, run, _) => {
            meant = run.clone();
            Act::Turn(TurnText::of_page(text, run))
        }
    };
    // The page is told which talk stands now, and keeps the words.
    let elsewhere = |other: OtherTalk| {
        let now = match alone && other.run().is_some() {
            true => RunNow {
                run: None,
                said: FORK_IS_OVER.to_owned(),
            },
            false => RunNow {
                run: other.run().map(str::to_owned),
                said: VerbError::OtherTalk(other).to_string(),
            },
        };
        match htmx {
            true => super::talk::drawn_html(StatusCode::CONFLICT, now.render()),
            false => refusal_of(StatusCode::CONFLICT, now.said),
        }
    };
    let enqueued = match seams.asker.ask_as_person(admission, &asker, &id, act).await {
        Ok(enqueued) => enqueued,
        Err(VerbError::OtherTalk(other)) => return Err(elsewhere(other)),
        Err(refusal) => {
            return match refusal_status(&refusal) {
                // **No grant answers as an unknown agent**, so the page is
                // no oracle for agent identities.
                StatusCode::NOT_FOUND => {
                    Err(refusal_of(StatusCode::NOT_FOUND, NO_SUCH_AGENT.to_owned()))
                }
                StatusCode::INTERNAL_SERVER_ERROR => Err(fault(anyhow::Error::new(refusal))),
                status => Err(refusal_of(status, refusal_words(&refusal, turn))),
            };
        }
    };
    let first = enqueued.first.clone();
    // **The page's wait is its own**, bounding nothing of the ask: the
    // outcome is written at the answer whatever this does.
    let bound = seams.asker.silence();
    let shown = if turn {
        turn_shown(bound, enqueued).await
    } else {
        verb_shown(bound, &asked, enqueued).await
    };
    // **The agent's own gate gave it back** (Spec 6.6): it was loaded again
    // before the message's turn opened, and no turn did.
    if shown.close.as_ref().is_some_and(for_another_run) {
        return Err(elsewhere(seams.asker.other_talk(&id, meant.as_deref())));
    }
    Ok(Placed {
        row,
        person_id: session.person_id,
        name: session.name,
        first,
        shown,
    })
}

/// admin's answer to a verb, as the page shows it, with its exit status
/// and the leg an `unload` stopped at its save point missed.
async fn verb_shown(bound: Duration, verb: &str, enqueued: Enqueued) -> Shown {
    let at = enqueued.at;
    match tokio::time::timeout(bound, enqueued.answer()).await {
        Ok(Ok(outcome)) => outcome_shown(verb, &outcome, None),
        Ok(Err(VerbError::Fault(fault))) => Shown::bare(
            "admin-con's fault",
            format!("{}: {}", fault.kind, fault.message),
        ),
        Ok(Err(VerbError::Unanswered)) => Shown::bare(
            "the connection ended with the verb in flight: its outcome is unknown here, and the trace and the next show hold it",
            String::new(),
        ),
        Ok(Err(e)) => Shown::bare("no answer", e.to_string()),
        Err(_) => Shown::in_flight(format!(
            "Asked at {} and not answered within {} s: the connection to admin-con still holds it. Its outcome is written to the audit when admin answers, and the agent page's load state follows the agent's trace.",
            when(at),
            bound.as_secs()
        )),
    }
}

/// **admin's answer to a verb as its pane shows it**: its object, its exit
/// status and its time, the leg an `unload` stopped at its save point
/// missed, and admin's own words; its kind `said` where the caller names
/// it, else admin's answer or refusal by the exit status.
fn outcome_shown(
    verb: &str,
    outcome: &crate::link::frames::VerbOutcome,
    said: Option<String>,
) -> Shown {
    Shown {
        status: StatusCode::OK,
        mark: None,
        kind: said.unwrap_or_else(|| {
            if outcome.exit_code == Some(0) {
                "admin's answer"
            } else {
                "admin's refusal"
            }
            .to_owned()
        }),
        detail: outcome
            .answer
            .as_ref()
            .map(|a| serde_json::to_string_pretty(a).unwrap_or_default())
            .unwrap_or_default(),
        exit: outcome.exit_code,
        took: outcome.took.map(took_said),
        missed: crate::link::listener::stopped_at_save_point(verb, outcome).map(str::to_owned),
        stderr: Said::of(outcome.stderr.as_deref()),
        outcome: Some(outcome.clone()),
        close: None,
    }
}

/// A held turn's answer to post: its run and turn, as the panel's hidden
/// fields carry them from the trace's `held` record.
#[derive(serde::Deserialize)]
struct HeldAsk {
    run: String,
    turn: String,
}

#[derive(Template)]
#[template(path = "held_panel.html")]
struct HeldFragment {
    held: Option<super::held::HeldPanel>,
}

/// **The held turn's panel, re-fetched every 5 s by the agent's chat**
/// (Spec 6.3): through the session gate without refreshing its last use
/// and through the grant scoping as at the page's load; empty where no
/// hold stands.
async fn held_panel(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await
    {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let read = async {
        let row = store.agent(&id).await?;
        let granted = store.verbs_on(&session.person_id, &id).await?;
        Ok::<_, anyhow::Error>((row, granted))
    };
    match read.await {
        Ok((Some(row), granted)) => fragment(
            HeldFragment {
                held: super::held::panel_of(&seams.asker, &row, &granted, chrono::Utc::now()),
            }
            .render(),
        ),
        Ok((None, _)) => refused_fragment(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
        Err(e) => fault(e),
    }
}

/// **A person's answer to a held turn** (Spec 6.3, 7.10): `release` or
/// `refuse`, the run and turn its panel carried, parsed first (400), then
/// the session, the agent resolved (404 as unknown, nothing recorded), and
/// the held ask through [`Listener::answer_hold`], which checks the grant,
/// the ceiling and `hold` with each refusal one record, and asks again on
/// `busy`. Answered in the panel that asked through htmx, else as the
/// answer page, as a verb's is.
async fn held_answer(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    answer: String,
    asked: HeldAsk,
) -> Response {
    use crate::link::admin_service::HeldAnswer;
    use crate::link::listener::HoldAsked;
    let htmx = in_place(&headers);
    let answer = match answer.as_str() {
        "release" => HeldAnswer::Release,
        "refuse" => HeldAnswer::Refuse,
        _ => {
            return refuse(
                htmx,
                StatusCode::BAD_REQUEST,
                "held",
                "not an answer to a held turn: release or refuse",
            );
        }
    };
    let line = answer.line();
    let refused = |status: StatusCode, words: String| refuse(htmx, status, line, words);
    if !is_agent_id(&agent) {
        return refused(
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape".to_owned(),
        );
    }
    let held = match crate::link::held_turn::HeldTurnAnswer::new(answer, &asked.run, &asked.turn) {
        Ok(held) => held,
        Err(why) => return refused(StatusCode::BAD_REQUEST, why),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return refused(StatusCode::NOT_FOUND, NO_SUCH_AGENT.to_owned()),
        Err(e) => return fault(e),
    };
    let asker = Asker::session(session.session_id, session.person_id.clone());
    let wait = seams.asker.silence();
    let at = chrono::Utc::now();
    let shown = match seams.asker.answer_hold(&asker, &id, held, wait).await {
        HoldAsked::Answered(Ok(outcome)) => {
            let kind = outcome
                .answer
                .as_ref()
                .and_then(|a| a.get("kind"))
                .and_then(|k| k.as_str());
            let said = match kind {
                Some("turn_released") => Some(
                    "the turn is released: the panel clears on the trace's record of it".to_owned(),
                ),
                Some("turn_refused") => Some(
                    "the turn is refused: the panel clears on the trace's record of it".to_owned(),
                ),
                Some("not_held") => Some(
                    "the turn is not held: its hold had ended already, and the panel clears"
                        .to_owned(),
                ),
                Some("unanswered") => {
                    Some("the agent did not answer: its hold may stand, so ask again".to_owned())
                }
                _ => None,
            };
            outcome_shown(line, &outcome, said)
        }
        HoldAsked::Answered(Err(VerbError::Fault(fault)))
            if fault.kind == crate::link::frames::VerbFault::NOT_GRANTED =>
        {
            Shown {
                status: StatusCode::FORBIDDEN,
                ..Shown::bare(
                    "the service read the grant and it is not granted: the connection's ceiling moved",
                    format!("{}: {}", fault.kind, fault.message),
                )
            }
        }
        HoldAsked::Answered(Err(VerbError::Fault(fault))) => Shown::bare(
            "admin-con's fault",
            format!("{}: {}", fault.kind, fault.message),
        ),
        HoldAsked::Answered(Err(VerbError::Unanswered)) => Shown::bare(
            "the connection ended with the answer in flight: its outcome is unknown here, and the trace holds it",
            String::new(),
        ),
        HoldAsked::Answered(Err(VerbError::Shed)) => {
            return refused(StatusCode::SERVICE_UNAVAILABLE, VerbError::Shed.to_string());
        }
        HoldAsked::Answered(Err(refusal)) => {
            return match refusal_status(&refusal) {
                StatusCode::NOT_FOUND => refused(StatusCode::NOT_FOUND, NO_SUCH_AGENT.to_owned()),
                StatusCode::INTERNAL_SERVER_ERROR => fault(anyhow::Error::new(refusal)),
                status => refused(status, refusal_words(&refusal, false)),
            };
        }
        HoldAsked::AskingAgain => Shown::in_flight(format!(
            "Asked at {} and the agent's service was busy for {} s: the server asks {line} again every 2 s until a final answer or the hold clears, until 30 s past the hold's deadline. The panel says what it answered.",
            when(at),
            wait.as_secs()
        )),
        HoldAsked::AlreadyAsking(by) => Shown::in_flight(format!(
            "The agent's service is busy, and the server already asks {} again for this hold, from an earlier press: the panel says what it answered.{}",
            by.line(),
            if by == HeldAnswer::Refuse && line != by.line() {
                " A release does not take a refusal's place."
            } else {
                ""
            }
        )),
        HoldAsked::Cleared => Shown::bare(
            "the hold cleared while the server asked again: the trace or a show ended it",
            String::new(),
        ),
        HoldAsked::Superseded(by) => Shown::in_flight(format!(
            "A later press asked {} for this hold, so the server sends {line} no more: the panel says what was answered.",
            by.line()
        )),
    };
    let answer = Answer {
        agent_id: row.agent_id.as_str().to_owned(),
        label: format!("{}/{}", row.r#box, row.name),
        verb: line.to_owned(),
        first: String::new(),
        mark: shown.mark,
        kind: shown.kind,
        detail: shown.detail,
        exit: shown.exit,
        took: shown.took,
        missed: shown.missed,
        stderr: shown.stderr,
        // A held turn's answer: never a load's, so never a load's refusal.
        feed_said: None,
    };
    if htmx {
        return answered_in_place(shown.status, answer);
    }
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, row.agent_id.as_str()).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let page = VerbPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        answer,
    };
    match page.render() {
        Ok(html) => (shown.status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The gate's close of a turn, as the page shows it**, escaped: an
/// answered close's text, marked truncated where `finish` names what cut
/// it, `length` the turn's token limit and `capacity` the agent's full
/// context; an ended close, whose loop chose to give no answer; a stopped or
/// refused close's reason; gate-con's fault; or the connection ended with
/// the turn in flight. The four kinds and the two finishes are the
/// contract's (`weaver-gate-world-contract` section 3).
async fn turn_shown(bound: Duration, enqueued: Enqueued) -> Shown {
    let at = enqueued.at;
    match tokio::time::timeout(bound, enqueued.close()).await {
        Ok(Ok(close)) => {
            let whole = close.clone();
            let shown = match close.kind.as_str() {
                "answered" => Shown::bare(
                    match close.finish.as_deref() {
                        Some("length") => "the agent's answer, truncated at the turn's token limit",
                        Some("capacity") => {
                            "the agent's answer, cut because the agent's context filled"
                        }
                        _ => "the agent's answer",
                    },
                    close.text.unwrap_or_default(),
                ),
                "ended" => Shown::bare(
                    "the turn closed clean: the agent's loop chose to give no answer",
                    String::new(),
                ),
                kind @ ("stopped" | "refused") => Shown::bare(
                    format!("the agent {kind} the turn"),
                    close.reason.unwrap_or_default(),
                ),
                other => Shown::bare(
                    format!("a close of kind {other}"),
                    close.text.or(close.reason).unwrap_or_default(),
                ),
            };
            Shown {
                close: Some(whole),
                ..shown
            }
        }
        Ok(Err(TurnError::Gate(fault))) => Shown::bare(
            "gate-con's fault",
            format!("{}: {}", fault.kind, fault.message),
        ),
        Ok(Err(TurnError::Unanswered)) => Shown::bare(
            "the connection ended with the turn in flight: its outcome is unknown here, and the agent's trace holds it",
            String::new(),
        ),
        Ok(Err(e)) => Shown::bare("no answer", e.to_string()),
        Err(_) => Shown::in_flight(format!(
            "Placed at {} and not answered within {} s: the connection to gate-con still holds it. Its outcome is written to the audit when the gate answers, and the agent's answer is in its trace.",
            when(at),
            bound.as_secs()
        )),
    }
}

/// **The live trace view**: the window's events as they stand, then each
/// as it arrives, the session and the grant re-checked every interval and
/// the view closed, with its reason, at the first check that fails.
async fn trace(store: Store, seams: Seams, headers: HeaderMap, agent: String) -> Response {
    let (_, id, _) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    seams.windows.ensure(id.as_str());
    let (Some(live_rx), Some(held)) = (
        seams.windows.subscribe(id.as_str()),
        seams.windows.snapshot(id.as_str()),
    ) else {
        return fault(anyhow::anyhow!("a live window ensured is not there"));
    };
    let mut first = vec![SseEvent::default().event("window").data(LIVE_WINDOW)];
    let mut cursor = 0u64;
    for event in &held {
        cursor = event.seq;
        first.push(trace_event(event));
    }
    live(
        store,
        &seams,
        headers,
        id,
        first,
        cursor,
        live_rx,
        |landed| match landed {
            Landed::Event(event) => vec![trace_event(event)],
            Landed::Lagged(n) => vec![lag_mark(n)],
        },
    )
}

/// **What reaches a live view's mapper**: an event the window took, or the
/// count of events the view fell behind by, which the broadcast dropped
/// for it; the window itself still holds what its ring keeps.
pub(crate) enum Landed<'a> {
    Event(&'a crate::traceview::TraceEvent),
    Lagged(u64),
}

/// **Why a live view closed at the server's stop** (#476).
pub const SERVER_STOPPING: &str = "the server is stopping";

/// **The server's stop, waited for**: the guard the wait returns is dropped
/// here, never held across a view's later awaits.
async fn stopped(stopping: &mut tokio::sync::watch::Receiver<bool>) {
    let _ = stopping.wait_for(|stopping| *stopping).await;
}

/// **The live view's mark for a view fallen behind the window.**
pub(crate) fn lag_mark(n: u64) -> SseEvent {
    SseEvent::default().event("mark").data(format!(
        "the view fell behind the window: {n} events not shown"
    ))
}

/// **A live view of the window, re-checked** (Spec 2.13; the cycle's too,
/// Spec 6.5): `first` sent, then each event past `cursor` as `map` says it
/// (none, one, or more: the cycle sends a write's card and its entries),
/// a lag as `map` says it (the live view marks it, the cycle reads the
/// window again), and the session and the grant re-checked every interval, the view closed with its reason at the first
/// check that fails.
#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    id: AgentId,
    first: Vec<SseEvent>,
    mut cursor: u64,
    mut live_rx: tokio::sync::broadcast::Receiver<crate::traceview::TraceEvent>,
    mut map: impl FnMut(Landed<'_>) -> Vec<SseEvent> + Send + 'static,
) -> Response {
    let (tx, rx) = tokio::sync::mpsc::channel::<SseEvent>(64);
    let recheck =
        tokio::time::interval_at(tokio::time::Instant::now() + seams.recheck, seams.recheck);
    let (cut, gate) = tokio::sync::watch::channel(None);
    let mut view = View {
        tx,
        recheck,
        stopping: seams.windows.stopping(),
        cut,
        store,
        policy: seams.policy.clone(),
        headers,
        id,
    };
    tokio::spawn(async move {
        for event in first {
            if !view.deliver(event).await {
                return;
            }
        }
        loop {
            let next = tokio::select! {
                // **A viewer gone ends the view at once**: a quiet agent
                // sends nothing, so a send's failure would not notice a
                // closed tab, and the task and its subscription would live
                // until the session's or the grant's end.
                _ = view.tx.closed() => return,
                // **A stopping server ends the view** (#476), with its
                // reason: the body then ends, and the server's graceful
                // stop never waits on an open tab.
                _ = stopped(&mut view.stopping) => {
                    view.cut.send_replace(Some(SERVER_STOPPING));
                    return;
                }
                received = live_rx.recv() => match received {
                    Ok(event) if event.seq > cursor => {
                        cursor = event.seq;
                        map(Landed::Event(&event))
                    }
                    Ok(_) => Vec::new(),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        map(Landed::Lagged(n))
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                },
                _ = view.recheck.tick() => {
                    if !view.still_open().await {
                        return;
                    }
                    Vec::new()
                }
            };
            for event in next {
                if !view.deliver(event).await {
                    return;
                }
            }
        }
    });
    Sse::new(gated(rx, gate).map(Ok::<SseEvent, Infallible>))
        .keep_alive(KeepAlive::default())
        .into_response()
}

/// **The response's body, gated by the view's cut**: before every item it
/// reads the cut, and once the cut is set it yields the closing line and
/// ends, the events still queued in the channel dropped unread, so nothing
/// reaches the reader after access ended, whenever it reads.
fn gated(
    rx: tokio::sync::mpsc::Receiver<SseEvent>,
    gate: tokio::sync::watch::Receiver<Option<&'static str>>,
) -> impl futures::Stream<Item = SseEvent> {
    futures::stream::unfold(
        (rx, gate, true, false),
        |(mut rx, mut gate, gate_live, done)| async move {
            if done {
                return None;
            }
            let closed = |why: &str| SseEvent::default().event("closed").data(why);
            let mut gate_live = gate_live;
            loop {
                let cut = *gate.borrow_and_update();
                if let Some(why) = cut {
                    return Some((closed(why), (rx, gate, gate_live, true)));
                }
                tokio::select! {
                    biased;
                    changed = gate.changed(), if gate_live => {
                        // The view gone without a cut: its sender dropped.
                        if changed.is_err() {
                            gate_live = false;
                        }
                    }
                    item = rx.recv() => {
                        let item = item?;
                        let cut = *gate.borrow();
                        if let Some(why) = cut {
                            return Some((closed(why), (rx, gate, gate_live, true)));
                        }
                        return Some((item, (rx, gate, gate_live, false)));
                    }
                }
            }
        },
    )
}

/// **One open live view's sending half.** **No await in it outlasts the
/// re-check's deadline**: a reader that does not read, or a trace busier
/// than the reader, fills the channel, and a send awaited plainly would
/// hold the task past its re-check, so a revoked grant, a disabled person
/// or a closed session would keep receiving. Every send instead races a
/// slot's reservation against the re-check's tick and the viewer's going:
/// nothing is committed to the channel until a slot is held while access
/// was last found standing, and where the tick wins and access has ended,
/// the pending event is dropped and the view closes.
struct View {
    tx: tokio::sync::mpsc::Sender<SseEvent>,
    recheck: tokio::time::Interval,
    /// The server's stop (#476), raced by every wait of the view's.
    stopping: tokio::sync::watch::Receiver<bool>,
    /// **The cut**: set, with its reason, when the re-check finds access
    /// ended; the response's body reads it before every item (`gated`).
    cut: tokio::sync::watch::Sender<Option<&'static str>>,
    store: Store,
    policy: Policy,
    headers: HeaderMap,
    id: AgentId,
}

impl View {
    /// **One event sent, or the view closed**: `false` where the viewer
    /// went or access ended while the event waited for a slot, the event
    /// then never sent.
    async fn deliver(&mut self, event: SseEvent) -> bool {
        let mut event = Some(event);
        loop {
            let ticked = tokio::select! {
                _ = self.tx.closed() => return false,
                // **A send stuck on a reader that does not read** still
                // closes at the stop, with its reason (#476).
                _ = stopped(&mut self.stopping) => {
                    self.cut.send_replace(Some(SERVER_STOPPING));
                    return false;
                }
                permit = self.tx.reserve() => match permit {
                    Ok(permit) => {
                        if let Some(event) = event.take() {
                            permit.send(event);
                        }
                        return true;
                    }
                    Err(_) => return false,
                },
                _ = self.recheck.tick() => true,
            };
            if ticked && !self.still_open().await {
                return false;
            }
        }
    }

    /// **The re-check**: `true` where the session and the grant stand;
    /// otherwise the view cut, with its reason, and `false`.
    /// **The stop is raced against it** (#476): a store that stalls at
    /// the re-check neither holds the view toward the stop's bound nor
    /// ends it without the stop's reason.
    async fn still_open(&mut self) -> bool {
        let why = tokio::select! {
            biased;
            _ = stopped(&mut self.stopping) => Some(SERVER_STOPPING),
            why = ended(&self.store, &self.policy, &self.headers, &self.id) => why,
        };
        let Some(why) = why else {
            return true;
        };
        // The cut, which the body reads before every item: the events
        // already queued are dropped unread, and the closing line goes out
        // ahead of nothing else.
        self.cut.send_replace(Some(why));
        false
    }
}

/// **What ended the view**, where something did: the session (at its use,
/// which refreshes its last use at most once a minute) or the grant.
async fn ended(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    id: &AgentId,
) -> Option<&'static str> {
    let session = match gate::session(store, policy, headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return Some("the session ended"),
        Err(_) => return Some("the session could not be read"),
    };
    match store.roles_on(&session.person_id, id).await {
        Ok(roles) if !roles.is_empty() => None,
        Ok(_) => Some("the grant on this agent ended"),
        Err(_) => Some("the grant could not be read"),
    }
}

/// **A view's waits at the stop** (#476), the view built directly.
#[cfg(test)]
mod stop_view_tests {
    use super::*;

    /// A view whose re-check is `recheck` away, over a store that never
    /// answers: a listener on loopback that takes the connection and says
    /// nothing, so a re-check that reads the store waits.
    async fn view(
        windows: &crate::traceview::TraceViews,
        recheck: Duration,
    ) -> (
        View,
        tokio::sync::mpsc::Receiver<SseEvent>,
        tokio::sync::watch::Receiver<Option<&'static str>>,
    ) {
        let (tx, rx) = tokio::sync::mpsc::channel::<SseEvent>(64);
        let (cut, gate) = tokio::sync::watch::channel(None);
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = silent.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = silent.accept().await {
                held.push(socket);
            }
        });
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_secs(3600))
            .connect_lazy(&format!("postgres://silent@127.0.0.1:{port}/none"))
            .unwrap();
        let view = View {
            tx,
            recheck: tokio::time::interval_at(tokio::time::Instant::now() + recheck, recheck),
            stopping: windows.stopping(),
            cut,
            store: Store { pool },
            policy: crate::surfaces::gate_tests::policy(),
            // A session's cookie, so the re-check reads the store.
            headers: HeaderMap::from_iter([(
                axum::http::header::COOKIE,
                axum::http::HeaderValue::from_static("__Host-weaver_session=bearer"),
            )]),
            id: "ag-0123456789abcdef".parse().unwrap(),
        };
        (view, rx, gate)
    }

    /// The body's items, with the closing line's reason.
    async fn body(
        rx: tokio::sync::mpsc::Receiver<SseEvent>,
        gate: tokio::sync::watch::Receiver<Option<&'static str>>,
    ) -> Vec<String> {
        tokio::time::timeout(
            Duration::from_secs(5),
            gated(rx, gate)
                .map(|e| format!("{e:?}"))
                .collect::<Vec<_>>(),
        )
        .await
        .expect("the body ends")
    }

    /// **A send stuck on a reader that does not read closes at the stop**:
    /// the channel full, a delivery pending, the stop's signal ends it
    /// unsent and the body says the stop's reason, the queued events
    /// dropped unread.
    ///
    /// Perturbation (measured 2026-12-18): drop the stop from
    /// `View::deliver`'s race, and the delivery is still pending.
    #[tokio::test]
    async fn a_send_stuck_on_a_full_channel_closes_at_the_stop() {
        let windows = crate::traceview::TraceViews::new();
        let (mut view, rx, gate) = view(&windows, Duration::from_secs(3600)).await;
        for n in 0..64 {
            assert!(view.deliver(SseEvent::default().data(n.to_string())).await);
        }
        let pending =
            tokio::spawn(async move { view.deliver(SseEvent::default().data("65")).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!pending.is_finished(), "the channel is full");
        windows.stop();
        let delivered = tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .expect("the delivery ends at the stop")
            .unwrap();
        assert!(!delivered, "the stop sends nothing");
        let items = body(rx, gate).await;
        assert_eq!(items.len(), 1, "the closing line alone: {items:?}");
        assert!(
            items[0].contains("closed") && items[0].contains(SERVER_STOPPING),
            "{items:?}"
        );
    }

    /// **A re-check stalled on the store closes at the stop**: the store
    /// never answering, the stop's signal ends the re-check with the stop's
    /// reason.
    ///
    /// Perturbation (measured 2026-12-18): drop the stop from
    /// `View::still_open`'s race, and the re-check is still waiting.
    #[tokio::test]
    async fn a_recheck_stalled_on_the_store_closes_at_the_stop() {
        let windows = crate::traceview::TraceViews::new();
        let (mut view, rx, gate) = view(&windows, Duration::from_secs(3600)).await;
        let pending = tokio::spawn(async move {
            let open = view.still_open().await;
            drop(view);
            open
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!pending.is_finished(), "the store does not answer");
        windows.stop();
        let open = tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .expect("the re-check ends at the stop")
            .unwrap();
        assert!(!open);
        let items = body(rx, gate).await;
        assert_eq!(items.len(), 1, "{items:?}");
        assert!(items[0].contains(SERVER_STOPPING), "{items:?}");
    }
}

fn trace_event(event: &crate::traceview::TraceEvent) -> SseEvent {
    let event_name = if event.mark.is_some() {
        "mark"
    } else {
        "trace"
    };
    SseEvent::default()
        .event(event_name)
        .id(event.seq.to_string())
        .data(serde_json::to_string(event).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    /// **The rail's table is `stages.md`'s**: each `## <n> <name>, <backing>`
    /// heading of that file, in order, is one row of `STAGES`, so the rail
    /// cannot drift from the design system's record of what backs each
    /// stage.
    #[test]
    fn the_rails_stages_are_stages_md() {
        let headings: Vec<(u8, String, String)> =
            include_str!("../../docs/design/system/stages.md")
                .lines()
                .filter_map(|line| line.strip_prefix("## "))
                .map(|heading| {
                    let (stage, backing) = heading.split_once(", ").unwrap();
                    let (number, name) = stage.split_once(' ').unwrap();
                    (number.parse().unwrap(), name.to_owned(), backing.to_owned())
                })
                .collect();
        let table: Vec<(u8, String, String)> = super::STAGES
            .into_iter()
            .map(|(n, name, backing)| (n, name.to_owned(), backing.to_owned()))
            .collect();
        assert_eq!(table, headings);
    }

    /// **A turn's refusal names gate-con and the turn**, never admin-con or
    /// a verb, where the listener's words name the admin plane's: not
    /// connected, the slots taken, the connection lost before the frame;
    /// a verb's keep the listener's words.
    ///
    /// Perturbation: answer a turn in the listener's words, and the pane
    /// names admin-con for a turn.
    #[test]
    fn a_turns_refusal_names_its_own_connector() {
        use crate::link::listener::VerbError;
        for refused in [VerbError::NotConnected, VerbError::Busy, VerbError::Lost] {
            let words = super::refusal_words(&refused, true);
            assert!(
                words.contains("turn") && !words.contains("admin-con") && !words.contains("verb"),
                "{refused:?}: {words}"
            );
            assert_eq!(super::refusal_words(&refused, false), refused.to_string());
        }
        assert!(super::refusal_words(&VerbError::NotConnected, true).contains("gate-con"));
        assert!(super::refusal_words(&VerbError::Busy, true).contains("gate-con"));
    }

    /// **The answer page and the pane draw one fragment** (Spec 2.13), so
    /// what the pane shows cannot drift from what the page shows: the page
    /// carries the fragment's rendering whole, its decision, its exit mark
    /// and admin's words escaped among it.
    ///
    /// Perturbation: draw the page's answer from markup of its own, and the
    /// page no longer carries the fragment.
    #[test]
    fn the_answer_page_carries_the_panes_fragment_whole() {
        use askama::Template;
        let answer = super::Answer {
            agent_id: "ag-0123456789abcdef".into(),
            label: "box-a/karl".into(),
            verb: "unload".into(),
            first: "au-0123456789abcdef0123456789abcdef".into(),
            mark: None,
            kind: "admin's refusal".into(),
            detail: "{\n  \"kind\": \"save_point_not_taken\"\n}".into(),
            exit: Some(1),
            took: Some("took 1.84 s, started 2026-12-12 01:20:00 UTC".into()),
            missed: Some("finished".into()),
            stderr: super::Said::of(Some("<words> & more")),
            feed_said: None,
        };
        let fragment = super::AnswerFragment {
            answer: answer.clone(),
        }
        .render()
        .unwrap();
        for part in [
            "<dialog open>",
            r#"<span class="status fail">exit 1</span>"#,
            "&#60;words&#62; &#38; more",
            "au-0123456789abcdef0123456789abcdef",
        ] {
            assert!(fragment.contains(part), "{part}: {fragment}");
        }
        let page = super::VerbPage {
            here: "agents",
            who: "ada".into(),
            admin: false,
            chrome: super::super::Chrome::default(),
            answer,
        }
        .render()
        .unwrap();
        assert!(
            page.contains(fragment.trim()),
            "the page carries the fragment whole: {page}"
        );
    }
}
