//! The instrument's surfaces, one module per surface of the charter's
//! section 3, per `weaver-web-Spec` section 1.
//!
//! Every route and asset a browser reaches is one of this tree's modules;
//! the server's binary merges them into one router and lays the `Origin`
//! check over it.
//!
//! **None of them writes the recorded half**, per Spec section 6: a position
//! and a run land by the ingest of section 3.1 alone.

pub mod admin;
pub mod admin_table;
pub mod agent_path;
pub mod agents;
pub mod alerts;
pub mod analysis;
mod analysis_home;
mod analysis_marks;
mod analysis_plan;
mod analysis_play_on;
mod analysis_press;
pub mod analysis_replay;
mod analysis_replayed;
mod analysis_replaying;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) use analysis_replaying::holds_talk;
mod analysis_turn;
pub mod app_prompt;
pub mod ask;
mod benchmark_board;
mod benchmark_game;
pub mod build_status;
pub mod claude_code;
pub mod claude_code_pages;
pub mod claude_context;
pub mod claude_conversation;
pub mod columns;
pub mod contracts;
pub mod cycle;
pub mod cycle_channels;
pub mod cycle_loop;
pub mod cycle_loops;
pub mod cycle_schema;
pub mod cycle_tables;
pub mod declare_pane;
#[cfg(feature = "passkeys")]
pub mod enroll;
pub mod gate;
#[cfg(test)]
pub(crate) mod gate_tests;
pub mod grants;
pub mod grants_again;
pub mod held;
pub mod hugging_face;
pub mod keeping;
#[cfg(feature = "passkeys")]
pub mod keys;
pub mod loop_assemble;
pub mod loop_draft;
pub mod loop_hand;
pub mod loop_install;
pub mod loop_object;
pub mod loop_page;
pub mod loop_parts;
pub mod markdown;
pub mod packs;
pub mod prepare;
pub mod prepare_import;
pub mod prepare_move;
pub mod prepare_rows;
pub mod prepare_schema;
pub mod program_door;
pub mod programs;
pub mod prompt_box;
pub mod reading;
pub mod record;
pub mod retention;
pub mod schema_edit;
pub mod setup;
#[cfg(feature = "passkeys")]
pub mod sign_in;
pub mod step_contracts;
pub mod tables;
pub mod tables_refused;
pub mod talk;
pub mod theme;
pub mod trace_settings;
mod unshown;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};

use crate::store::Store;

/// **What every signed-in page carries above its body** (Spec 2.14): the
/// person's open alerts across the agents they hold a grant on, for the
/// nav, and, on a page about one agent alone, a banner for each plane of
/// that agent the server cannot reach, both read from the store at the
/// request, so a banner shows while its plane is down and is gone at the
/// next page after it reconnects. **Another agent's planes are never a
/// banner here** (the operator's walk of 2026-12-10): an agent switched off
/// is a status on its own rows, `presence`. A page without a session
/// carries none.
#[derive(Debug, Default)]
pub(crate) struct Chrome {
    pub(crate) open_alerts: i64,
    /// The agent the page is about, whose banners it draws and re-fetches;
    /// none on a page about no one agent, which draws no banner.
    pub(crate) agent: Option<String>,
    pub(crate) banners: Vec<Banner>,
    /// **The agent's held turn, a banner too** (Spec 2.14, 6.3): set where
    /// the page or its re-fetch reads the listener's view
    /// ([`Chrome::with_hold`]).
    pub(crate) held: Option<HeldBanner>,
    /// **A Workbench page of the agent being made** (Spec 2.14): the banner
    /// of a gate-con that never connected is not drawn there, nor by its
    /// re-fetch, since the Load step says it.
    pub(crate) making: bool,
}

/// **A held turn's banner** (Spec 2.14): the agent, by box and name, and
/// its chat, which the banner links.
#[derive(Debug)]
pub(crate) struct HeldBanner {
    pub(crate) agent_id: String,
    pub(crate) label: String,
}

/// **Why nothing is asked of an agent whose admin-con is away**, in the one
/// wording that every page's buttons give.
pub(crate) const ADMIN_CON_AWAY: &str = "admin-con is not connected";
/// The same, as a sentence of its own.
pub(crate) const ADMIN_CON_AWAY_SAID: &str = "admin-con is not connected, so nothing can be asked.";

/// **Who every request is served as while sign-in is off** (the config's
/// `no_sign_in_as`), as the config names them; `None` while sign-in is on.
/// The bar and the sign-in page say it. [`gate::guard`] marks it, once for a
/// server's process: a page may be drawn in a task of its own, and every
/// page of the process is served under the one policy.
#[cfg(not(test))]
pub(crate) fn sign_in_off() -> Option<String> {
    SIGN_IN_OFF.get().cloned()
}

#[cfg(not(test))]
static SIGN_IN_OFF: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(not(test))]
fn mark_sign_in_off(name: Option<&str>) {
    if let Some(name) = name {
        let _ = SIGN_IN_OFF.set(name.to_owned());
    }
}

// A test's mark, its own thread's alone, so no other test's pages change.
#[cfg(test)]
thread_local! {
    static SIGN_IN_OFF: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn sign_in_off() -> Option<String> {
    SIGN_IN_OFF.with(|off| off.borrow().clone())
}

#[cfg(test)]
fn mark_sign_in_off(name: Option<&str>) {
    SIGN_IN_OFF.with(|off| *off.borrow_mut() = name.map(str::to_owned));
}

/// **The tab a page belongs to** (Spec 2.8; the operator's words of
/// 2026-11-13 and 2026-11-27, and their approval of 2026-12-30 for Analysis),
/// by the `here` the page declares: `agents` for the Agents list and the pages
/// it opens (the Pair step and its Pair pages, the declaration's pages, the
/// agent's page), all under the sub-tab Agents, and for the Workbench (Spec
/// 6.6), which has its own; `analysis` for Conversations; `operations` for The
/// Record; `iam` for Persons, Grants, Register, Hugging Face and Passkeys. A
/// `here` belongs to one tab, so this one table names it and no page names
/// both. A page of no tab, the sign-in and enrollment pages, has none.
pub(crate) fn tab_of(here: &str) -> &'static str {
    match here {
        "declarations" | "pair" | "agents" | "workbench" => "agents",
        "conversations" | "benchmarks" => "analysis",
        "record" => "operations",
        "admin" | "grants" | "register" | "hugging-face" | "claude-code" | "passkeys" => "iam",
        _ => "",
    }
}

/// **An agent's status on its own rows** (the operator's walk of
/// 2026-12-10; Spec 2.14): where its planes stand, one word in its status
/// hue, drawn on the Agents list, the register and a setup's pairing rows,
/// so an agent switched off reads as not connected where it is listed and never
/// as a banner on another agent's page. From the register row alone:
/// presence is derived and never stored (Spec 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Presence {
    pub(crate) word: &'static str,
    pub(crate) hue: &'static str,
}

/// The row's [`Presence`], in order: none for a row holding no live
/// credential (retired); "paired, setup running" until either connector's
/// service is first admitted, `ok` as Spec 2.12 says; "admin alone", or "admin alone, admin-con
/// down" a fault (Spec 8); "not connected" where no live plane is;
/// "admin-con down" or "gate-con down" where one live plane is not; else
/// "connected".
pub(crate) fn presence(row: &crate::link::register::Agent) -> Option<Presence> {
    use crate::link::register::CredentialState::Live;
    let said = |word, hue| Some(Presence { word, hue });
    let (admin_live, gate_live) = (row.admin.state == Live, row.gate.state == Live);
    if !admin_live && !gate_live {
        return None;
    }
    if row.setup_running {
        return said("paired, setup running", "ok");
    }
    if row.admin_alone() {
        return if row.admin.connected {
            said("admin alone", "ok")
        } else {
            said("admin alone, admin-con down", "fail")
        };
    }
    // **"Not connected" is no live plane connected** (CodeRabbit on #411): a
    // row whose one live plane is down, the other revoked, reads so, not as
    // that plane's connector alone.
    let admin_up = admin_live && row.admin.connected;
    let gate_up = gate_live && row.gate.connected;
    match (admin_live && !admin_up, gate_live && !gate_up) {
        (false, false) => said("connected", "ok"),
        _ if !admin_up && !gate_up => said("not connected", "hold"),
        (true, _) => said("admin-con down", "hold"),
        (_, true) => said("gate-con down", "hold"),
    }
}

/// **When an agent that is "not connected" was last heard**: the end of the
/// later of its live planes' connections. None where one stands, and where
/// none ever did.
pub(crate) fn last_heard(
    row: &crate::link::register::Agent,
) -> Option<chrono::DateTime<chrono::Utc>> {
    let live = |c: &&crate::link::register::Credential| {
        c.state == crate::link::register::CredentialState::Live
    };
    let planes = || [&row.admin, &row.gate].into_iter().filter(live);
    if planes().any(|c| c.connected) {
        return None;
    }
    planes().filter_map(|c| c.link_at).max()
}

/// **Where an agent stands** (the operator's approval of 2026-12-30; Spec
/// 2.14): ready, loaded, or not connected. A connector stands on the
/// agent's machine, so a connected one shows that the machine runs. With
/// none connected nobody here can tell a machine that is off from one that
/// cannot be reached or whose connectors stopped, and the page says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) word: &'static str,
    pub(crate) hue: &'static str,
    /// What is known, in a sentence, and what is not.
    pub(crate) said: String,
}

/// Whether the last reading of the row's load state says loaded: any state
/// but `unloaded`, and none where no state was ever read.
pub(crate) fn loaded(row: &crate::link::register::Agent) -> Option<bool> {
    row.load_state.as_deref().map(|state| state != "unloaded")
}

/// Whether admin-con is connected, which alone reads the agent's state.
pub(crate) fn admin_up(row: &crate::link::register::Agent) -> bool {
    row.admin.state == crate::link::register::CredentialState::Live && row.admin.connected
}

/// Whether gate-con is connected, which alone takes a message.
pub(crate) fn gate_up(row: &crate::link::register::Agent) -> bool {
    row.gate.state == crate::link::register::CredentialState::Live && row.gate.connected
}

/// The row's [`Standing`]. A state is said as the present one only while
/// admin-con is connected, with the time it was read at, and as the last
/// word else. Where a plane has no live credential the sentence says so,
/// since then its connector could not call in whatever the machine does.
pub(crate) fn standing(row: &crate::link::register::Agent) -> Standing {
    use crate::link::register::CredentialState::{Live, None as Never};
    let stands = |word, hue, said: String| Standing { word, hue, said };
    let (admin_live, gate_live) = (row.admin.state == Live, row.gate.state == Live);
    if !admin_live && !gate_live {
        return stands(
            "retired",
            "fail",
            "No credential of it is live, so nothing can call in for it.".to_owned(),
        );
    }
    if row.setup_running {
        return stands(
            "paired, setup running",
            "ok",
            "Its machine is paired, and none of its connectors has called in yet.".to_owned(),
        );
    }
    let time = |at: Option<chrono::DateTime<chrono::Utc>>| {
        at.map(|at| format!(", {},", reading::when(at)))
            .unwrap_or_default()
    };
    if admin_up(row) {
        // One that was never enrolled is the setup's to say, and no loss.
        let more = match gate_live || row.gate.state == Never {
            true => "",
            false => " Also, gate-con has no live credential, so no message reaches the agent.",
        };
        let read = |at: Option<chrono::DateTime<chrono::Utc>>| {
            at.map(|at| format!(" as last read at {}", reading::when(at)))
                .unwrap_or_default()
        };
        if row.in_transition_at.is_some() {
            return stands(
                "in transition",
                "hold",
                format!("Its machine runs. What is under way stands below.{more}"),
            );
        }
        return match loaded(row) {
            Some(true) => stands(
                "loaded",
                "ok",
                format!(
                    "Its machine runs, and the agent is loaded{}.{more}",
                    read(row.load_state_at)
                ),
            ),
            Some(false) => stands(
                "ready",
                "ok",
                format!(
                    "Its machine runs, and the agent is not loaded{}.{more}",
                    read(row.load_state_at)
                ),
            ),
            None => stands(
                "connected",
                "ok",
                format!("Its machine runs. It has not said yet if the agent is loaded.{more}"),
            ),
        };
    }
    let last = match (row.in_transition_at, loaded(row)) {
        (Some(at), _) => format!(
            " At the last word of it{} it was in transition.",
            time(Some(at))
        ),
        (None, Some(loaded)) => format!(
            " At the last word of it{} the agent was {}.",
            time(row.load_state_at),
            if loaded { "loaded" } else { "not loaded" }
        ),
        (None, None) => String::new(),
    };
    let revoked = "admin-con has no live credential, and only admin-con reads the agent's state.";
    if gate_live && row.gate.connected {
        return match admin_live {
            true => stands(
                "admin-con down",
                "hold",
                format!(
                    "Its machine runs, since gate-con is connected. Only admin-con reads the agent's state, and it is not connected.{last}"
                ),
            ),
            false => stands(
                "connected",
                "ok",
                format!("Its machine runs, since gate-con is connected. But {revoked}{last}"),
            ),
        };
    }
    let more = match (admin_live, gate_live) {
        (false, _) => format!(" Also, {revoked}"),
        (_, false) if row.gate.state != Never => {
            " Also, gate-con has no live credential, so it cannot call in.".to_owned()
        }
        _ => String::new(),
    };
    stands(
        "not connected",
        "hold",
        format!(
            "Its machine is off, or cannot be reached, or its connectors do not run. Weaver Web cannot tell which.{more}{last}"
        ),
    )
}

/// One unavailable plane, as its banner says it.
#[derive(Debug)]
pub(crate) struct Banner {
    pub(crate) agent_id: String,
    pub(crate) label: String,
    pub(crate) says: &'static str,
    pub(crate) since: String,
    /// A gate-con that has not connected since the agent was registered.
    awaited: bool,
}

impl Chrome {
    /// The person's chrome on a page about no one agent: the nav's count of
    /// open alerts, and no banner.
    pub(crate) async fn of(store: &Store, person: &str) -> anyhow::Result<Self> {
        Self::about(store, person, None).await
    }

    /// The person's chrome on a page about `agent`: the nav's count and
    /// that agent's banners, scoped by the person's grants as the alerts
    /// are, so an agent they hold no grant on draws none.
    pub(crate) async fn for_agent(
        store: &Store,
        person: &str,
        agent: &str,
    ) -> anyhow::Result<Self> {
        Self::about(store, person, Some(agent)).await
    }

    /// The person's chrome on a setup's page: about the agent the setup
    /// paired, if it has one, else about no one agent. Another agent's
    /// planes are never a banner on it.
    pub(crate) async fn for_setup(
        store: &Store,
        person: &str,
        setup: &crate::store::setup::Setup,
    ) -> anyhow::Result<Self> {
        let paired = setup.paired.as_ref().map(|(agent, _)| agent.as_str());
        Self::about(store, person, paired).await
    }

    async fn about(store: &Store, person: &str, agent: Option<&str>) -> anyhow::Result<Self> {
        let open_alerts = store.open_alerts_counted(person).await?;
        let Some(agent) = agent else {
            return Ok(Self {
                open_alerts,
                agent: None,
                banners: Vec::new(),
                held: None,
                making: false,
            });
        };
        let banners = store
            .unavailable_for(person)
            .await?
            .into_iter()
            .filter(|u| u.agent_id == agent)
            .map(|u| Banner {
                says: if u.plane == "admin" {
                    "agent unavailable, admin-con down"
                } else {
                    "turns unavailable, gate-con down"
                },
                since: u
                    .since
                    .map(|at| format!("since {}", at.format("%Y-%m-%d %H:%M:%S UTC")))
                    .unwrap_or_else(|| "never connected".to_owned()),
                awaited: u.plane == "gate" && u.since.is_none(),
                agent_id: u.agent_id,
                label: u.label,
            })
            .collect();
        Ok(Self {
            open_alerts,
            agent: Some(agent.to_owned()),
            banners,
            held: None,
            making: false,
        })
    }

    /// The chrome of a Workbench page that makes its agent, without the
    /// banner of a gate-con still awaited; every other stands.
    pub(crate) fn making(mut self) -> Self {
        self.banners.retain(|b| !b.awaited);
        self.making = true;
        self
    }

    /// **The page's agent's held turn as a banner** (Spec 2.14, 6.3):
    /// "turn held, waiting for an answer", linking to its chat, while a hold
    /// stands in the listener's view, for a person holding a grant on the
    /// agent. A page about no one agent draws none.
    pub(crate) async fn with_hold(
        mut self,
        store: &Store,
        listener: &crate::link::listener::Listener,
        person: &str,
    ) -> anyhow::Result<Self> {
        let Some(id) = self
            .agent
            .as_deref()
            .and_then(|a| a.parse::<crate::store::AgentId>().ok())
        else {
            return Ok(self);
        };
        if listener.hold(&id).is_none() || store.roles_on(person, &id).await?.is_empty() {
            return Ok(self);
        }
        if let Some(row) = store.agent(&id).await? {
            self.held = Some(HeldBanner {
                agent_id: row.agent_id.as_str().to_owned(),
                label: format!("{}/{}", row.r#box, row.name),
            });
        }
        Ok(self)
    }
}

/// Every surface this tree serves, mounted on the store and nothing else.
///
/// **The state is the store because a surface that renders what is kept
/// reads the store and nothing else**, per Spec section 6. A surface that
/// holds a seam takes it as its own argument rather than widening this:
/// the session's policy is that argument here.
pub fn routes(policy: gate::Policy) -> Router<Store> {
    let landing_policy = policy.clone();
    let router = Router::new()
        .route(
            "/",
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let policy = landing_policy.clone();
                async move { landing(store, policy, headers).await }
            }),
        )
        .merge(record::routes(policy))
        .route("/sign-out", post(gate::sign_out))
        .route("/theme", post(theme::set))
        .route("/loop/columns", post(columns::set))
        .route("/loop/columns.css", get(columns::stylesheet))
        .route("/assets/surfaces/columns.js", get(columns_module))
        .route("/build-status", post(build_status::set))
        .route("/assets/surfaces/instrument.css", get(stylesheet))
        .route("/assets/surfaces/htmx.min.js", get(htmx))
        .route("/assets/surfaces/trace.js", get(trace_module))
        .route("/assets/surfaces/cycle.js", get(cycle_module))
        .route("/assets/surfaces/prepare.js", get(prepare_module))
        .route("/assets/surfaces/chat.js", get(chat_module))
        .route("/assets/surfaces/workbench.js", get(workbench_module))
        .route("/assets/surfaces/analysis.js", get(analysis_module))
        .route("/assets/surfaces/game.js", get(game_module))
        .route("/assets/surfaces/workbench.css", get(workbench_motion))
        .route(
            "/assets/surfaces/prepare_import.js",
            get(prepare_import_module),
        )
        .route("/assets/fonts/{file}", get(font));
    #[cfg(feature = "passkeys")]
    let router = router.route("/assets/surfaces/passkeys.js", get(passkeys_module));
    script_policy(router)
}

/// **`GET /` sends the browser on** (Spec 2.8): to sign-in where the request
/// names no session that serves, and where it names one to [`FIRST_PAGE`].
/// It reads the session as any use does, and is a redirect (`303 See
/// Other`), never a page of its own.
async fn landing(store: Store, policy: gate::Policy, headers: HeaderMap) -> Response {
    match gate::session(&store, &policy, &headers).await {
        Ok(Some(_)) => Redirect::to(FIRST_PAGE).into_response(),
        Ok(None) => Redirect::to("/sign-in").into_response(),
        Err(e) => crate::fault::Fault::from(e).into_response(),
    }
}

/// **Where a session is sent on** (Spec 2.8; the operator's words of
/// 2026-11-27, "on the first tab we should have a list of agents and teh
/// create new agent button that is all"): the Agents list, for every
/// person, which an admin's Create new agent leads on from. `GET /` sends a
/// session here, and every sign-in lands here (the Planner's ruling of
/// 2026-11-25). Each page checks its own gate.
pub(crate) const FIRST_PAGE: &str = "/agents";

/// **A script runs from this server's own files alone**: the surfaces answer
/// with `Content-Security-Policy: script-src 'self'`, which they can carry
/// since none has an inline script, an inline handler or an `eval`, and the
/// passkey module and the trace module are files of this binary's. **htmx
/// holds under it too**, measured on 2026-10-08 in Chromium 153 and Firefox
/// 156: the vendored htmx's `hx-get` and `hx-post` swaps ran with no
/// violation reported, while a control page's inline script was blocked and
/// reported. What would not hold is htmx's evaluating attributes (`hx-on`,
/// `js:` values), which no surface may use while this header stands.
///
/// **The same layer draws the browser's theme and its build-status switch
/// on every page** ([`theme::on_page`], Spec 2.8): every surface's router
/// passes through here, so no page leaves without either set.
pub fn script_policy<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router
        .layer(axum::middleware::map_response(
            |mut response: Response| async move {
                carry_script_policy(&mut response);
                response
            },
        ))
        .layer(axum::middleware::from_fn(theme::on_page))
}

/// The policy's one value, which every answer carrying it takes from here.
pub(crate) const SCRIPT_POLICY: &str = "script-src 'self'";

/// Set the policy on one answer: the layer's, and an answer made outside
/// it, as the `Origin` check's refusal is, since that check wraps the
/// whole router from outside the surfaces' layers.
pub(crate) fn carry_script_policy(response: &mut Response) {
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SCRIPT_POLICY),
    );
}

/// **The passkey ceremonies' browser module** (design section 4), one
/// hand-written file vendored into the binary.
#[cfg(feature = "passkeys")]
async fn passkeys_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/passkeys.js"),
    )
}

/// **The Live trace pane's browser module** (Spec 2.13), one hand-written
/// file vendored into the binary: it reads the stream the agent page's
/// `data-stream` names and places each event's words in the pane.
async fn trace_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/trace.js"),
    )
}

/// **The Workbench's browser module** (Spec 6.6), one hand-written file
/// vendored into the binary: it says which way the steps slide.
async fn workbench_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/workbench.js"),
    )
}

/// **The Analysis tab's browser module** (Spec 6.7), one hand-written file
/// vendored into the binary: its keys press what the page itself offers.
async fn analysis_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/analysis.js"),
    )
}

/// **The browser module of a benchmark's game** (Spec 6.9), one hand-written
/// file vendored into the binary.
async fn game_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/game.js"),
    )
}

/// **The Workbench's motion** (Spec 6.6), apart from the shared stylesheet
/// since its view transition would otherwise run on every page.
async fn workbench_motion() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../../assets/surfaces/workbench.css"),
    )
}

/// **The data cycle's browser module** (Spec 6.5, act b), one hand-written
/// file vendored into the binary: it places each card the cycle's stream
/// sends, rendered by the server, and draws the next turn where the page
/// follows the latest.
async fn cycle_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/cycle.js"),
    )
}

/// **The Prepare state page's module** (Spec 6.4, child 3), one
/// hand-written file vendored into the binary: an entry's value read from
/// a file into its box's field. It writes nothing.
async fn prepare_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/prepare.js"),
    )
}

/// **The agent's chat module** (Spec 6.5; 6.3's act 2c), one hand-written file
/// vendored into the binary: the person's own words drawn in the chat's log
/// as their turn leaves, as text, and the field cleared once answered. It
/// sends nothing and keeps nothing.
async fn chat_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/chat.js"),
    )
}

/// **The CSV import form's module** (Spec 6.4), one hand-written file
/// vendored into the binary: a chosen file read as text into the form's
/// field. It writes nothing.
async fn prepare_import_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/prepare_import.js"),
    )
}

/// **The column module** (Spec 6.3), one hand-written file vendored into
/// the binary: the gap's drag and keys, which resize the Prepare state
/// page's Claude Code panel, each change posted to `POST /loop/columns`.
async fn columns_module() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../assets/surfaces/columns.js"),
    )
}

/// **The vendored htmx, served from the surfaces' own route** (Spec 2.14):
/// the availability fragments are re-fetched by its `hx-trigger`, no
/// inline script, under the script policy above.
async fn htmx() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_bytes!("../../assets/htmx.min.js").as_slice(),
    )
}

/// **The type's four font files** (the unified design of 2026-12-04):
/// Atkinson Hyperlegible Next and Mono, each in its Latin and its Latin
/// Extended range, served from this binary at `/assets/fonts/<file>` and
/// named by `tokens.css`'s `@font-face` rules, so no page fetches a font
/// from the web. Their licence, the SIL Open Font License 1.1, stands
/// beside them in `assets/fonts/`.
pub(crate) const FONTS: [(&str, &[u8]); 4] = [
    (
        "atkinson-hyperlegible-next-latin-wght-normal.woff2",
        include_bytes!("../../assets/fonts/atkinson-hyperlegible-next-latin-wght-normal.woff2"),
    ),
    (
        "atkinson-hyperlegible-next-latin-ext-wght-normal.woff2",
        include_bytes!("../../assets/fonts/atkinson-hyperlegible-next-latin-ext-wght-normal.woff2"),
    ),
    (
        "atkinson-hyperlegible-mono-latin-wght-normal.woff2",
        include_bytes!("../../assets/fonts/atkinson-hyperlegible-mono-latin-wght-normal.woff2"),
    ),
    (
        "atkinson-hyperlegible-mono-latin-ext-wght-normal.woff2",
        include_bytes!("../../assets/fonts/atkinson-hyperlegible-mono-latin-ext-wght-normal.woff2"),
    ),
];

/// **`GET /assets/fonts/{file}`**: one of [`FONTS`] by its exact name, or
/// 404. A day's cache, since a page reads the same four on every visit.
async fn font(Path(file): Path<String>) -> Response {
    match FONTS.iter().find(|(name, _)| *name == file) {
        Some((_, bytes)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "font/woff2"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            *bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The instrument's stylesheet, served from this binary.
async fn stylesheet() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../../assets/surfaces/instrument.css"),
    )
}

/// **What every served page carries** (the pane grammar,
/// `docs/design/system/components/Workspace`): the masthead, the workspace
/// and the stylesheet, and nothing the page census refuses ([`census`]).
/// Each test that renders a page asserts it of that page.
#[cfg(test)]
pub(crate) fn assert_framed(page: &str) {
    for mark in [
        r#"<nav class="masthead">"#,
        r#"<main class="workspace"#,
        r#"<link rel="stylesheet" href="/assets/surfaces/instrument.css">"#,
    ] {
        assert!(page.contains(mark), "a served page carries {mark}: {page}");
    }
    let faults = census(page);
    assert!(
        faults.is_empty(),
        "a served page the census refuses:\n{}",
        faults.join("\n")
    );
}

/// **The classes a template names for a test or a script to find a region
/// by**, which draw nothing of their own. Every other class a page names is
/// one the stylesheet draws ([`census`]).
#[cfg(test)]
pub(crate) const HOOK_CLASSES: [&str; 24] = [
    "back",
    "choice",
    "found",
    "gate",
    "header-facts",
    "legs",
    "loop",
    "next",
    "objects",
    "others",
    "parts",
    "refusal",
    "rule",
    "saved",
    "shared-turn",
    "state",
    "table",
    "tabs",
    "theme",
    "truth",
    "warning",
    "why",
    "window",
    "words",
];

/// The classes the served stylesheet draws: every `.name` in its rules, its
/// comments and its `url(...)` values left out.
#[cfg(test)]
pub(crate) fn stylesheet_classes() -> std::collections::BTreeSet<String> {
    let mut css = String::new();
    let mut rest = include_str!("../../assets/surfaces/instrument.css");
    while let Some(at) = rest.find("/*") {
        css.push_str(&rest[..at]);
        rest = rest[at..]
            .find("*/")
            .map_or("", |end| &rest[at + end + 2..]);
    }
    css.push_str(rest);
    let mut classes = std::collections::BTreeSet::new();
    let mut text = css.as_str();
    let mut kept = String::new();
    while let Some(at) = text.find("url(") {
        kept.push_str(&text[..at]);
        text = text[at..].find(')').map_or("", |end| &text[at + end + 1..]);
    }
    kept.push_str(text);
    let bytes = kept.as_bytes();
    for (at, _) in kept.match_indices('.') {
        let name: String = kept[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let starts = bytes
            .get(at + 1)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_');
        if starts {
            classes.insert(name);
        }
    }
    classes
}

/// **The page census** (the unified design of 2026-12-04): what a page or a
/// template draws in the grammar alone. No `style` attribute and no
/// `<style>` element, so every value comes from the stylesheet's tokens; and
/// every class it names is one the stylesheet draws or one of
/// [`HOOK_CLASSES`], so a page left in a grammar the stylesheet no longer
/// draws is found. A template's askama tags and comments are read as
/// nothing. Answers each fault in words, none where it passes.
#[cfg(test)]
pub(crate) fn census(text: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        plain.push_str(&rest[..at]);
        let close = match rest[at..].chars().nth(1) {
            Some('{') => "}}",
            Some('%') => "%}",
            Some('#') => "#}",
            _ => {
                plain.push('{');
                rest = &rest[at + 1..];
                continue;
            }
        };
        plain.push(' ');
        rest = rest[at..]
            .find(close)
            .map_or("", |end| &rest[at + end + 2..]);
    }
    plain.push_str(rest);
    let mut faults = Vec::new();
    if plain.contains(" style=") {
        faults.push("a style attribute".to_owned());
    }
    if plain.contains("<style") {
        faults.push("a style element".to_owned());
    }
    let drawn = stylesheet_classes();
    let mut from = 0;
    while let Some(at) = plain[from..].find(" class=\"") {
        let start = from + at + " class=\"".len();
        let Some(len) = plain[start..].find('"') else {
            break;
        };
        for class in plain[start..start + len].split_whitespace() {
            if !drawn.contains(class) && !HOOK_CLASSES.contains(&class) {
                faults.push(format!(
                    "the class {class}, which the stylesheet does not draw"
                ));
            }
        }
        from = start + len;
    }
    faults
}

/// **The input types the stylesheet draws** (the operator's walk of
/// 2026-11-19). A field is `text` or `password`, the two types the field
/// rules draw on `inset`; every other input is `hidden`, `checkbox`,
/// `radio` or `file`, which carry no typed text. A `file` input (the
/// Prepare state page's picker, Spec 6.4) names its file in the page's
/// own text colour on the page's background, under its own rule.
#[cfg(test)]
pub(crate) const FIELD_TYPES: [&str; 2] = ["text", "password"];
#[cfg(test)]
pub(crate) const OTHER_TYPES: [&str; 4] = ["hidden", "checkbox", "radio", "file"];

/// The inputs in `text` whose type the stylesheet does not draw: no
/// `type`, or one outside [`FIELD_TYPES`] and [`OTHER_TYPES`].
#[cfg(test)]
pub(crate) fn undrawn_inputs(text: &str) -> Vec<&str> {
    input_tags(text)
        .into_iter()
        .filter(|tag| {
            attribute(tag, "type")
                .is_none_or(|t| !FIELD_TYPES.contains(&t) && !OTHER_TYPES.contains(&t))
        })
        .collect()
}

/// **Every input a served page carries is one the stylesheet draws.** Each
/// end-to-end test that reads a setup page asserts it of that page. Those
/// tests stand under the `passkeys` and `enrollment` features, and so does
/// this.
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
pub(crate) fn assert_inputs_drawn(page: &str) {
    let undrawn = undrawn_inputs(page);
    assert!(
        undrawn.is_empty(),
        "inputs the stylesheet does not draw: {undrawn:?}"
    );
}

/// The `<input ...>` tags of a template, each from `<input` to the `>`
/// that closes it outside an askama block, expression or comment.
#[cfg(test)]
pub(crate) fn input_tags(text: &str) -> Vec<&str> {
    let mut tags = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<input") {
        let tag = &rest[at..];
        if !tag["<input".len()..].starts_with(|c: char| c.is_whitespace() || c == '>') {
            rest = &tag["<input".len()..];
            continue;
        }
        let bytes = tag.as_bytes();
        let mut i = 0;
        let mut end = None;
        while i < bytes.len() {
            if bytes[i] == b'{' && matches!(bytes.get(i + 1), Some(b'%' | b'{' | b'#')) {
                let close = match bytes[i + 1] {
                    b'%' => "%}",
                    b'{' => "}}",
                    _ => "#}",
                };
                let Some(j) = tag[i + 2..].find(close) else {
                    break;
                };
                i += 2 + j + 2;
                continue;
            }
            if bytes[i] == b'>' {
                end = Some(i);
                break;
            }
            i += 1;
        }
        let end = end.expect("an input tag closes");
        tags.push(&tag[..=end]);
        rest = &tag[end + 1..];
    }
    tags
}

/// An attribute's value in a tag, where its name follows whitespace, so
/// `type` is never read out of `inputmode`.
#[cfg(test)]
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let mut from = 0;
    while let Some(at) = tag[from..].find(&key) {
        let at = from + at;
        if tag[..at].ends_with(char::is_whitespace) {
            let value = &tag[at + key.len()..];
            return value.find('"').map(|end| &value[..end]);
        }
        from = at + key.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// The served stylesheet with its comments left out.
    fn css() -> String {
        let mut css = String::new();
        let mut rest = include_str!("../../assets/surfaces/instrument.css");
        while let Some(at) = rest.find("/*") {
            css.push_str(&rest[..at]);
            rest = rest[at..]
                .find("*/")
                .map_or("", |end| &rest[at + end + 2..]);
        }
        css.push_str(rest);
        css
    }

    /// Every declaration of the stylesheet, as its property and its value.
    fn declarations(css: &str) -> Vec<(String, String)> {
        css.split(['{', '}', ';'])
            .filter_map(|d| d.split_once(':'))
            .filter(|(p, _)| {
                let p = p.trim();
                !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
            .map(|(p, v)| (p.trim().to_owned(), v.trim().to_owned()))
            .collect()
    }

    /// The body of the first rule whose selector is `selector`, exactly.
    fn block<'a>(css: &'a str, selector: &str) -> &'a str {
        let open = format!("{selector} {{");
        let at = css
            .find(&open)
            .unwrap_or_else(|| panic!("no rule {selector}"));
        let body = &css[at + open.len()..];
        &body[..body.find('}').expect("the rule closes")]
    }

    /// A rule: its selector, its body and the width that its `@media` begins
    /// or ends at, as whether it is a least width, and which.
    type Rule<'a> = (String, &'a str, Option<(bool, u32)>);

    /// Every rule of the stylesheet, in its order.
    fn ruled(css: &str) -> Vec<Rule<'_>> {
        let mut rules = Vec::new();
        let (mut within, mut rest) = (None, css);
        while let Some(at) = rest.find(['{', '}']) {
            let (head, after) = (rest[..at].trim(), &rest[at + 1..]);
            rest = after;
            if css[css.len() - after.len() - 1..].starts_with('}') {
                within = None;
            } else if head.starts_with('@') {
                let of = |key: &str| {
                    let (_, width) = head.split_once(key)?;
                    width.split("px").next()?.trim().parse().ok()
                };
                let least = of("min-width:").map(|width| (true, width));
                within = least.or_else(|| of("max-width:").map(|width| (false, width)));
            } else {
                let end = after.find('}').expect("the rule closes");
                for selector in head.split(',') {
                    rules.push((selector.trim().to_owned(), &after[..end], within));
                }
                rest = &after[end + 1..];
            }
        }
        rules
    }

    /// **A rule for a window's width stands after the rule that it changes**,
    /// and one for a wider window after the narrower, since of two equal ones
    /// the later counts.
    ///
    /// Perturbation: put `.game .look` after its breakpoints, or its rule for
    /// 2000 pixels after the one for 2200.
    #[test]
    fn a_breakpoint_stands_after_what_it_changes() {
        let css = css();
        // Of each selector's property, the least and the most width so far.
        let mut last = std::collections::HashMap::new();
        let mut wide = 0;
        for (selector, body, within) in ruled(&css) {
            for (property, _) in declarations(body) {
                let key = (selector.clone(), property);
                let before: (Option<u32>, Option<u32>) =
                    last.get(&key).copied().unwrap_or_default();
                let (right, now) = match within {
                    None => (before == (None, None), before),
                    Some((true, least)) => (
                        before.0.is_none_or(|one| one <= least),
                        (Some(least), before.1),
                    ),
                    Some((false, most)) => (
                        before.1.is_none_or(|one| one >= most),
                        (before.0, Some(most)),
                    ),
                };
                assert!(right, "{key:?}: {within:?} stands after {before:?}");
                wide += usize::from(within.is_some());
                last.insert(key, now);
            }
        }
        assert!(wide > 50, "the breakpoints were read: {wide}");
    }

    /// The custom properties a block defines, with their values.
    fn defined(block: &str) -> Vec<(String, String)> {
        declarations(block)
            .into_iter()
            .filter(|(p, _)| p.starts_with("--"))
            .map(|(p, v)| (p[2..].to_owned(), v))
            .collect()
    }

    const DARK: &str = r#":root, :root[data-theme="dark"]"#;
    const LIGHT_AUTO: &str = ":root:not([data-theme])";
    const LIGHT: &str = r#":root[data-theme="light"]"#;

    /// **Nothing is set under 14px, and nothing carries letter spacing**
    /// (the unified design of 2026-12-04: "Nothing is set smaller than
    /// 14px"; "No letter spacing anywhere"). Every `font-size`, every `font`
    /// shorthand and every `--type-` token is read for its size in pixels.
    ///
    /// Perturbation: set a pane footer's type at 13px, and it fails.
    #[test]
    fn nothing_is_set_under_14px_and_nothing_carries_letter_spacing() {
        let css = css();
        let mut read = 0;
        for (property, value) in declarations(&css) {
            if property != "font-size" && property != "font" && !property.starts_with("--type-") {
                continue;
            }
            let Some(size) = value.split_whitespace().find_map(|t| {
                let t = t.split('/').next()?;
                t.strip_suffix("px")?.parse::<f64>().ok()
            }) else {
                continue;
            };
            read += 1;
            assert!(size >= 14.0, "{property}: {value} is under the 14px floor");
        }
        assert!(read >= 20, "the sizes were read: {read}");
        assert!(
            !css.contains("letter-spacing"),
            "no rule carries letter spacing"
        );
    }

    /// **The two themes define the same properties, and every property the
    /// stylesheet uses is defined**: the dark block, the light block a
    /// browser preferring light gets, and the light block `data-theme`
    /// names hold the same names, and every `var(--x)` is one of them or of
    /// a block that holds under either theme.
    ///
    /// Perturbation: drop `--ok-word` from the light block `data-theme`
    /// names, and it fails.
    #[test]
    fn the_themes_define_the_same_properties_and_every_one_used() {
        let css = css();
        let names =
            |b: &str| -> BTreeSet<String> { defined(b).into_iter().map(|(n, _)| n).collect() };
        let dark = names(block(&css, DARK));
        assert!(dark.len() > 30, "{dark:?}");
        assert_eq!(
            names(block(&css, LIGHT_AUTO)),
            dark,
            "the light a browser preferring light gets"
        );
        assert_eq!(
            names(block(&css, LIGHT)),
            dark,
            "the light data-theme names"
        );
        let all: BTreeSet<String> = defined(&css).into_iter().map(|(n, _)| n).collect();
        let mut rest = css.as_str();
        let mut used = 0;
        while let Some(at) = rest.find("var(--") {
            let name: String = rest[at + 6..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            assert!(all.contains(&name), "var(--{name}) is defined nowhere");
            used += 1;
            rest = &rest[at + 6..];
        }
        assert!(used > 100, "{used}");
    }

    /// The unified design's tokens, read from the record.
    fn tokens() -> serde_json::Value {
        serde_json::from_str(include_str!("../../docs/design/system/tokens.json"))
            .expect("tokens.json parses")
    }

    /// One token's value under a theme, a color's or a shadow's.
    fn token(tokens: &serde_json::Value, name: &str, theme: &str) -> Option<String> {
        ["color", "shadow"].iter().find_map(|kind| {
            tokens[kind]["tokens"]
                .as_array()?
                .iter()
                .find(|t| t["name"] == name)?["value"][theme]
                .as_str()
                .map(str::to_owned)
        })
    }

    /// **Each theme's colors are the unified design's**, value for value:
    /// every property of the dark block and of both light blocks that
    /// `tokens.json` names holds that token's value for the theme, and each
    /// role name the stylesheet aliases is the alias `tokens.json` gives it.
    ///
    /// Perturbation: change one hex digit of `--surface` in the dark block,
    /// and it fails.
    #[test]
    fn each_themes_colors_are_the_unified_designs() {
        let css = css();
        let tokens = tokens();
        for (selector, theme) in [(DARK, "dark"), (LIGHT_AUTO, "light"), (LIGHT, "light")] {
            let mut held = 0;
            for (name, value) in defined(block(&css, selector)) {
                if let Some(expected) = token(&tokens, &name, theme) {
                    assert_eq!(value, expected, "--{name} under {selector}");
                    held += 1;
                }
            }
            assert!(held >= 30, "{selector}: {held}");
        }
        let mut aliases = 0;
        for (name, value) in defined(block(&css, ":root")) {
            if let Some(target) = value
                .strip_prefix("var(--")
                .and_then(|v| v.strip_suffix(')'))
                && let Some(alias) = token(&tokens, &name, "dark")
            {
                assert_eq!(alias, format!("{{{target}}}"), "--{name}");
                aliases += 1;
            }
        }
        assert_eq!(aliases, 14, "every role name is an alias");
    }

    /// **Every `url(` the stylesheet names is a font this server serves**,
    /// and every font it serves is named there and in `tokens.json`: no font
    /// is fetched from the web. Each answers 200 as `font/woff2` with its
    /// file's bytes, and any other name 404.
    ///
    /// Perturbation: name a font on another host in `tokens.css`, and it
    /// fails.
    #[tokio::test]
    async fn every_url_is_a_font_this_server_serves() {
        use super::{FONTS, font};
        use axum::extract::Path;
        use axum::http::{StatusCode, header};
        let css = css();
        let mut named = BTreeSet::new();
        let mut rest = css.as_str();
        while let Some(at) = rest.find("url(") {
            let value = &rest[at + 4..];
            let value = &value[..value.find(')').expect("the url closes")];
            let value = value.trim_matches('"');
            let file = value
                .strip_prefix("/assets/fonts/")
                .unwrap_or_else(|| panic!("url({value}) is not a font this server serves"));
            named.insert(file.to_owned());
            rest = &rest[at + 4..];
        }
        let served: BTreeSet<String> = FONTS.iter().map(|(n, _)| (*n).to_owned()).collect();
        assert_eq!(named, served);
        let recorded: BTreeSet<String> = tokens()["type"]["fonts"]
            .as_array()
            .expect("the fonts")
            .iter()
            .map(|f| {
                f["file"]
                    .as_str()
                    .expect("a file")
                    .trim_start_matches("fonts/")
                    .to_owned()
            })
            .collect();
        assert_eq!(recorded, served);
        for (name, bytes) in FONTS {
            assert!(bytes.starts_with(b"wOF2"), "{name} is a WOFF2 file");
            let answer = font(Path(name.to_owned())).await;
            assert_eq!(answer.status(), StatusCode::OK, "{name}");
            assert_eq!(answer.headers()[header::CONTENT_TYPE], "font/woff2");
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
                .await
                .expect("the body");
            assert_eq!(&body[..], bytes, "{name}");
        }
        for odd in [
            "Cargo.toml",
            "../Cargo.toml",
            "atkinson-hyperlegible-next-latin-wght-normal.ttf",
            "",
        ] {
            assert_eq!(
                font(Path(odd.to_owned())).await.status(),
                StatusCode::NOT_FOUND,
                "{odd}"
            );
        }
    }

    /// A color of `tokens.json`, `#rgb`, `#rrggbb` or `rgba(r, g, b, a)`,
    /// as its channels and its alpha.
    fn color(value: &str) -> ([f64; 3], f64) {
        if let Some(hex) = value.strip_prefix('#') {
            let hex: String = if hex.len() == 3 {
                hex.chars().flat_map(|c| [c, c]).collect()
            } else {
                hex.to_owned()
            };
            let at = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"));
            return ([at(0), at(2), at(4)], 1.0);
        }
        let inner = value
            .strip_prefix("rgba(")
            .and_then(|v| v.strip_suffix(')'))
            .unwrap_or_else(|| panic!("a color: {value}"));
        let parts: Vec<f64> = inner
            .split(',')
            .map(|p| p.trim().parse().expect("a channel"))
            .collect();
        ([parts[0], parts[1], parts[2]], parts[3])
    }

    /// `over` composited on `under`, which is opaque.
    fn composite(over: ([f64; 3], f64), under: [f64; 3]) -> [f64; 3] {
        let (c, a) = over;
        [0, 1, 2].map(|i| c[i] * a + under[i] * (1.0 - a))
    }

    /// WCAG's contrast ratio of two opaque colors.
    fn ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
        let lum = |c: [f64; 3]| {
            let l = c.map(|v| {
                let v = v / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
        };
        let (hi, lo) = {
            let (x, y) = (lum(a), lum(b));
            if x > y { (x, y) } else { (y, x) }
        };
        (hi + 0.05) / (lo + 0.05)
    }

    /// **Text and every status word stand at 4.5:1 or above, in both
    /// themes**, computed from `tokens.json`: the three text steps on
    /// `surface`; each status word (its word role: the status color in dark,
    /// its text color in light) on `surface` and on its own tint laid over
    /// `surface`; `blocked` likewise; the primary button's ink pair; and the
    /// focus ring at 3:1, since it is no text. The six light kind and method
    /// colors the design keeps for dots and lines are not text here.
    ///
    /// Perturbation: draw light's ok word in `ok` rather than `ok-text`, and
    /// it fails.
    #[test]
    fn text_and_every_status_word_stand_at_4_5_to_1_in_both_themes() {
        let tokens = tokens();
        for theme in ["dark", "light"] {
            let get = |name: &str| token(&tokens, name, theme).unwrap_or_else(|| panic!("{name}"));
            let surface = color(&get("surface")).0;
            for text in ["text", "text-2", "text-3", "err-text"] {
                let r = ratio(color(&get(text)).0, surface);
                assert!(r >= 4.5, "{theme}: {text} on surface is {r:.2}:1");
            }
            let words: [(&str, &str); 4] = if theme == "dark" {
                [
                    ("ok", "ok-bg"),
                    ("sev-medium", "warn-bg"),
                    ("sev-high", "fail-bg"),
                    ("blocked", "blocked-bg"),
                ]
            } else {
                [
                    ("ok-text", "ok-bg"),
                    ("warn-text", "warn-bg"),
                    ("err-text", "fail-bg"),
                    ("blocked", "blocked-bg"),
                ]
            };
            for (word, tint) in words {
                let w = color(&get(word)).0;
                let on_tint = composite(color(&get(tint)), surface);
                for (ground, under) in [("surface", surface), (tint, on_tint)] {
                    let r = ratio(w, under);
                    assert!(r >= 4.5, "{theme}: {word} on {ground} is {r:.2}:1");
                }
            }
            let r = ratio(color(&get("on-text")).0, color(&get("on")).0);
            assert!(r >= 4.5, "{theme}: on-text on on is {r:.2}:1");
            let ring = composite(color(&get("ring")), surface);
            let r = ratio(ring, surface);
            assert!(r >= 3.0, "{theme}: the ring on surface is {r:.2}:1");
        }
    }

    /// **Every template draws in the grammar alone** (the page census): no
    /// `style` attribute or element, and every class it names is one the
    /// stylesheet draws or a named hook; and each hook draws nothing and is
    /// named by a template, so the list holds no stale name. A page each
    /// test renders is held to the same census by `assert_framed`.
    ///
    /// Perturbation: give a template a class the stylesheet does not draw,
    /// and it fails.
    #[test]
    fn every_template_draws_in_the_grammar_alone() {
        use super::{HOOK_CLASSES, census, stylesheet_classes};
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surfaces/templates");
        let mut paths: Vec<_> = std::fs::read_dir(&dir)
            .expect("the templates' directory")
            .map(|entry| entry.expect("a template's entry").path())
            .filter(|path| path.extension().is_some_and(|x| x == "html"))
            .collect();
        paths.sort();
        assert!(paths.len() >= 50, "{}", paths.len());
        let mut faults = Vec::new();
        let mut all = String::new();
        for path in &paths {
            let text = std::fs::read_to_string(path).expect("a template");
            for fault in census(&text) {
                faults.push(format!(
                    "{}: {fault}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            all.push_str(&text);
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        let drawn = stylesheet_classes();
        for hook in HOOK_CLASSES {
            assert!(
                !drawn.contains(hook),
                "the hook {hook} is drawn; take it off the list"
            );
            assert!(
                all.contains(&format!("class=\"{hook}"))
                    || all.contains(&format!(" {hook}\""))
                    || all.contains(&format!("\"{hook} "))
                    || all.contains(&format!(" {hook} ")),
                "no template names the hook {hook}"
            );
        }
    }

    /// Every rule of the stylesheet, innermost, as its selector list and
    /// its body, in order; a rule inside an at-rule keeps that at-rule's
    /// prelude beside it.
    fn rules(css: &str) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        let mut at_rule = String::new();
        let mut depth = 0;
        let mut rest = css;
        while let Some(open) = rest.find('{') {
            let close = rest.find('}').unwrap_or(rest.len());
            if close < open {
                depth -= 1;
                if depth == 0 {
                    at_rule.clear();
                }
                rest = &rest[close + 1..];
                continue;
            }
            let prelude = rest[..open].trim().to_owned();
            let after = &rest[open + 1..];
            let (next_open, next_close) = (after.find('{'), after.find('}'));
            if prelude.starts_with('@') && next_open.is_some_and(|o| Some(o) < next_close) {
                at_rule = prelude;
                depth += 1;
                rest = after;
                continue;
            }
            let end = next_close.expect("a rule closes");
            out.push((at_rule.clone(), prelude, after[..end].to_owned()));
            rest = &after[end + 1..];
        }
        out
    }

    /// The value the last rule naming `selector` among its selectors gives
    /// `property`, as the cascade leaves it for equal weight.
    fn last_value(css: &str, selector: &str, property: &str) -> Option<String> {
        rules(css)
            .into_iter()
            .filter(|(_, s, _)| s.split(',').any(|one| one.trim() == selector))
            .filter_map(|(_, _, body)| {
                declarations(&body)
                    .into_iter()
                    .rev()
                    .find(|(p, _)| p == property)
                    .map(|(_, v)| v)
            })
            .next_back()
    }

    /// **A thing in flight is its hold mark, breathing** (the look of
    /// 2026-12-07): the `flight` mark takes the hold border on the hold
    /// mark's tint and word, no hue of its own, and its dot moves only
    /// where the person's preference allows motion.
    ///
    /// Perturbation: move the breathing out of its media query, and it
    /// fails.
    #[test]
    fn a_thing_in_flight_is_its_hold_mark_breathing_only_where_motion_is_allowed() {
        let css = css();
        assert_eq!(
            last_value(&css, ".status.flight", "border-color").as_deref(),
            Some("var(--hold)")
        );
        let mut animated = 0;
        for (at_rule, selectors, body) in rules(&css) {
            for (property, _) in declarations(&body) {
                if property.starts_with("animation")
                    || (property.starts_with("transition") && selectors.contains("flight"))
                {
                    animated += 1;
                    assert_eq!(
                        at_rule, "@media (prefers-reduced-motion: no-preference)",
                        "{selectors}: motion only where it is allowed"
                    );
                }
            }
            if selectors.contains("flight") {
                for (property, value) in declarations(&body) {
                    assert!(
                        !value.contains('#') && !value.contains("rgb"),
                        "{selectors} {{ {property}: {value} }}: no hue of its own"
                    );
                }
            }
        }
        assert!(animated >= 1, "the dot breathes somewhere");
    }

    /// **Every corner is a radius token** (the look of 2026-12-07): a
    /// control 12px, a pane and a box 20px, a floating panel 24px, as
    /// `tokens.json`'s radius says, the older names aliases of them; every
    /// `border-radius` the stylesheet sets names a token, `0` or `50%` (a
    /// dot), so every page takes the corners from one place.
    ///
    /// Perturbation: give the pane a literal 10px, and it fails.
    #[test]
    fn every_corner_is_a_radius_token_and_the_tokens_are_the_designs() {
        let css = css();
        let tokens = tokens();
        let radius = tokens["radius"]["tokens"]
            .as_array()
            .expect("radius tokens");
        let all: Vec<(String, String)> = rules(&css)
            .into_iter()
            .filter(|(_, s, _)| s == ":root")
            .flat_map(|(_, _, body)| defined(&body))
            .collect();
        let of = |name: &str| all.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        for name in ["r-ctl", "r-card", "r-panel"] {
            let want = radius
                .iter()
                .find(|t| t["name"] == name)
                .and_then(|t| t["value"].as_str())
                .unwrap_or_else(|| panic!("tokens.json names {name}"));
            assert_eq!(of(name).as_deref(), Some(want), "{name}");
        }
        assert_eq!(of("radius-sm").as_deref(), Some("var(--r-ctl)"));
        assert_eq!(of("radius-md").as_deref(), Some("var(--r-card)"));
        assert_eq!(
            last_value(&css, ".pane", "border-radius").as_deref(),
            Some("var(--radius-md)")
        );
        assert_eq!(
            last_value(&css, ".loop-box", "border-radius").as_deref(),
            Some("var(--r-card)")
        );
        let mut read = 0;
        for (property, value) in declarations(&css) {
            if property != "border-radius" {
                continue;
            }
            read += 1;
            assert!(
                value
                    .split_whitespace()
                    .all(|v| v.starts_with("var(--") || v == "0" || v == "50%"),
                "border-radius: {value} names a token"
            );
        }
        assert!(read >= 15, "the corners were read: {read}");
    }

    /// **The served stylesheet is the design system's, byte for byte**:
    /// `tokens.css`, then `bundle.css` without its import line, and nothing
    /// else, so the copy served cannot drift from the copy that is the
    /// record.
    #[test]
    fn the_stylesheet_is_the_design_systems() {
        let tokens = include_str!("../../docs/design/system/tokens.css");
        let bundle = include_str!("../../docs/design/system/components/bundle.css");
        let derived: String = std::iter::once(tokens)
            .chain(
                bundle
                    .split_inclusive('\n')
                    .filter(|l| !l.starts_with("@import ")),
            )
            .collect();
        assert!(
            derived == include_str!("../../assets/surfaces/instrument.css"),
            "assets/surfaces/instrument.css has drifted from the design system; regenerate it \
             from the repository's root with: {{ cat docs/design/system/tokens.css; sed \
             '/^@import /d' docs/design/system/components/bundle.css; }} > \
             assets/surfaces/instrument.css"
        );
    }

    /// **Every input a template draws carries a type the stylesheet draws**
    /// (the operator's walk of 2026-11-19: inputs with no `type`, and one of
    /// `type="number"`, missed the stylesheet's field rule, so the browser's
    /// white field met Slate's near-white text and nothing typed could be
    /// read). The stylesheet is the design system's, so the rule is held in
    /// the templates. A field is `text` or `password`, the
    /// two types the field rules draw on `inset`. Every other input is
    /// `hidden`, `checkbox`, `radio` or `file`, which carry no typed text,
    /// a `file` input under a rule of its own. An input with no type, or of
    /// any other type, fails here.
    #[test]
    fn every_input_carries_a_type_the_stylesheet_draws() {
        use super::{FIELD_TYPES, input_tags, undrawn_inputs};
        let css = include_str!("../../assets/surfaces/instrument.css");
        for field in FIELD_TYPES {
            let selector = format!("input[type={field}]");
            assert!(
                css.lines().any(|rule| {
                    rule.split_once('{').is_some_and(|(selectors, body)| {
                        selectors.split(',').any(|s| s.trim() == selector)
                            && body.contains("background: var(--inset)")
                    })
                }),
                "the stylesheet's field rule names {selector} on the inset background"
            );
        }
        assert!(
            css.lines()
                .any(|rule| rule.starts_with("input[type=file] {")),
            "the stylesheet draws input[type=file] under a rule of its own"
        );
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surfaces/templates");
        let mut paths: Vec<_> = std::fs::read_dir(&dir)
            .expect("the templates' directory")
            .map(|entry| entry.expect("a template's entry").path())
            .filter(|path| path.extension().is_some_and(|x| x == "html"))
            .collect();
        paths.sort();
        let mut inputs = 0;
        let mut missed = Vec::new();
        for path in &paths {
            let text = std::fs::read_to_string(path).expect("a template");
            inputs += input_tags(&text).len();
            for tag in undrawn_inputs(&text) {
                missed.push(format!(
                    "{}: {tag}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
        assert!(inputs > 0, "the templates draw inputs");
        assert!(
            missed.is_empty(),
            "inputs the stylesheet does not draw:\n{}",
            missed.join("\n")
        );
    }

    /// **Neither file picker reads a file lossily**: each decodes it with
    /// the strict UTF-8 decoder over its bytes, so a byte that is not UTF-8
    /// is refused beside the picker and never turned into U+FFFD. A return
    /// to `file.text()` fails here.
    ///
    /// Perturbation (measured 2026-12-14): `prepare.js` taken back to its
    /// lossy read (`text = await file.text()`), and the test fails naming
    /// it.
    #[test]
    fn the_pickers_decode_strictly() {
        for (name, module) in [
            (
                "prepare.js",
                include_str!("../../assets/surfaces/prepare.js"),
            ),
            (
                "prepare_import.js",
                include_str!("../../assets/surfaces/prepare_import.js"),
            ),
        ] {
            let code: String = module
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(!code.contains(".text()"), "{name} reads a file lossily");
            assert!(code.contains("await file.arrayBuffer()"), "{name}");
            assert!(
                code.contains("new TextDecoder(\"utf-8\", { fatal: true }).decode(bytes)"),
                "{name}"
            );
            assert!(code.contains("The file is not UTF-8"), "{name}");
            // Every refusal of a file clears the selection first, so the
            // same file chosen again is a change the picker hears
            // (CodeRabbit on #444). Perturbation (measured 2026-12-14):
            // drop the clear from the not-UTF-8 branch, and it fails.
            let lines: Vec<&str> = code.lines().map(str::trim).collect();
            let refusals: Vec<usize> = (0..lines.len())
                .filter(|&i| lines[i].starts_with("say(input, \"The file"))
                .collect();
            assert_eq!(refusals.len(), 3, "{name}: {refusals:?}");
            for i in refusals {
                assert_eq!(lines[i - 1], "input.value = \"\";", "{name}: {}", lines[i]);
            }
        }
    }

    /// **A role's boxes go on in the next line** and do not run past their pane
    /// (#670).
    ///
    /// Perturbations: leave the wrap out of the rule, or let another rule that
    /// reaches a form keep its parts on one line.
    #[test]
    fn the_role_forms_checkboxes_wrap() {
        let css = css();
        let page = include_str!("templates/admin_grants.html");
        let at = page
            .find(r#"action="/admin/roles/set""#)
            .expect("the role form");
        let open = page[..at].rfind("<form").unwrap();
        let tag = &page[open..at + page[at..].find('>').unwrap()];
        let classes: Vec<&str> = tag.split_once("class=\"").map_or(Vec::new(), |(_, rest)| {
            rest.split('"').next().unwrap().split_whitespace().collect()
        });
        // Every rule whose last part names a form, whatever it stands in, at
        // any width of the page.
        let reaches = |selector: &str| {
            let last = selector.rsplit([' ', '>', '+', '~']).next().unwrap();
            let last = last.split([':', '[']).next().unwrap();
            let mut parts = last.split('.');
            ["form", "*", ""].contains(&parts.next().unwrap())
                && !last.is_empty()
                && parts.all(|class| classes.contains(&class))
        };
        let mut wraps = 0;
        for (at_rule, selectors, body) in rules(&css) {
            let selectors: Vec<&str> = selectors.split(',').map(str::trim).collect();
            for (property, value) in declarations(&body) {
                if !["flex-wrap", "flex-flow"].contains(&property.as_str())
                    || !selectors.iter().any(|one| reaches(one))
                {
                    continue;
                }
                let whole = value.split_whitespace().any(|word| word == "wrap");
                assert!(whole, "{at_rule} {selectors:?} {{ {property}: {value} }}");
                wraps += usize::from(at_rule.is_empty() && selectors.contains(&"td > form"));
            }
        }
        assert!(wraps > 0, "no rule of the role form wraps it");
    }
}

#[cfg(test)]
mod presence_tests {
    use crate::link::register::{Agent, Credential, CredentialState};

    fn plane(state: CredentialState, connected: bool) -> Credential {
        Credential {
            fingerprint: None,
            authority: None,
            state,
            state_at: chrono::Utc::now(),
            connected,
            link_at: None,
            incarnation: None,
            address: None,
            address_at: None,
        }
    }

    fn row(admin: Credential, gate: Credential) -> Agent {
        Agent {
            agent_id: "ag-0000000000000001".parse().unwrap(),
            name: "karl".to_owned(),
            r#box: "box-a".to_owned(),
            author: None,
            version: 1,
            registered_at: chrono::Utc::now(),
            gate,
            admin,
            tuple: None,
            tuple_at: None,
            load_state: None,
            load_state_at: None,
            state_source: None,
            tuple_source: None,
            ceiling: None,
            ceiling_at: None,
            constituents: None,
            constituents_at: None,
            trace_door: None,
            trace_door_at: None,
            in_transition_at: None,
            setup_running: false,
        }
    }

    /// **"Not connected" is no live plane connected** (Spec 2.14; CodeRabbit
    /// on #411): a row whose one live plane is down and whose other is revoked
    /// reads so, either way round; one live plane down beside one
    /// connected names its connector; both connected read connected.
    ///
    /// Perturbation (measured 2026-12-10): read not connected only where both
    /// planes are live and down, and the row with its admin plane revoked
    /// reads "gate-con down".
    #[test]
    fn not_connected_is_no_live_plane_connected() {
        use CredentialState::{Live, Revoked};
        let word = |admin, gate| super::presence(&row(admin, gate)).map(|p| (p.word, p.hue));
        for (admin, gate, said) in [
            (
                plane(Revoked, false),
                plane(Live, false),
                ("not connected", "hold"),
            ),
            (
                plane(Live, false),
                plane(Revoked, false),
                ("not connected", "hold"),
            ),
            (
                plane(Live, false),
                plane(Live, false),
                ("not connected", "hold"),
            ),
            (
                plane(Live, false),
                plane(Live, true),
                ("admin-con down", "hold"),
            ),
            (
                plane(Live, true),
                plane(Live, false),
                ("gate-con down", "hold"),
            ),
            (
                plane(Revoked, false),
                plane(Live, true),
                ("connected", "ok"),
            ),
            (plane(Live, true), plane(Live, true), ("connected", "ok")),
        ] {
            assert_eq!(word(admin, gate), Some(said));
        }
        assert_eq!(word(plane(Revoked, true), plane(Revoked, true)), None);
    }

    /// **A row that is not connected says when it was last heard**, by the
    /// later of its live planes, and no other row says one.
    ///
    /// Perturbations: take a plane that is not live, the earlier one, or say
    /// it while one is connected.
    #[test]
    fn a_row_that_is_not_connected_says_when_it_was_last_heard() {
        use CredentialState::{Live, Revoked};
        let ended = |state, connected, minute: i64| {
            let mut plane = plane(state, connected);
            plane.link_at = chrono::DateTime::from_timestamp(60 * minute, 0);
            plane
        };
        let heard =
            |admin, gate| super::last_heard(&row(admin, gate)).map(|at| at.timestamp() / 60);
        assert_eq!(heard(ended(Live, false, 5), ended(Live, false, 7)), Some(7));
        assert_eq!(
            heard(ended(Live, false, 5), ended(Revoked, false, 7)),
            Some(5)
        );
        assert_eq!(heard(ended(Live, false, 5), ended(Live, true, 7)), None);
        assert_eq!(heard(plane(Live, false), plane(Live, false)), None);
    }

    /// **An agent stands ready, loaded or not connected** (the operator's
    /// approval of 2026-12-30; Spec 2.14): its state is the present one only
    /// under a connected admin-con, and the last word else, on the page and
    /// on the list alike. With gate-con alone the machine is known to run.
    ///
    /// Perturbations (measured 2026-12-30): take admin-con as connected
    /// always, and an agent that is off reads ready or loaded, on its page
    /// or on the list; leave gate-con out, and a machine that runs reads as
    /// one that may be off; say that the machine is off, and the page claims
    /// what nobody knows; drop the list's grant, and a state is said to a
    /// person holding none; leave the setup under way out, and a machine
    /// never heard of reads as off; take a revoked admin-con for a live one,
    /// and its silence is laid on the connector; leave the transition out of
    /// the last word, or the time out of the present one, and each is
    /// missed.
    #[test]
    fn an_agent_is_ready_loaded_or_not_connected() {
        use CredentialState::{Live, Revoked};
        let at = "2026-12-30T10:00:00Z".parse().unwrap();
        let agent = |admin, gate, state: Option<&str>, moving: bool| Agent {
            load_state: state.map(str::to_owned),
            load_state_at: state.map(|_| at),
            in_transition_at: moving.then_some(at),
            ..row(plane(Live, admin), plane(Live, gate))
        };
        let last = |word| format!("At the last word of it, 2026-12-30 10:00:00 UTC, {word}.");
        let off = "Its machine is off, or cannot be reached, or its connectors do not run. Weaver Web cannot tell which.";
        let half = "Its machine runs, since gate-con is connected. Only admin-con";
        let now = |word| format!("the agent is {word} as last read at 2026-12-30 10:00:00 UTC.");
        for (row, word, hue, said, list) in [
            (
                agent(true, true, Some("unloaded"), false),
                "ready",
                "ok",
                now("not loaded"),
                "ready",
            ),
            (
                agent(true, false, Some("idle"), false),
                "loaded",
                "ok",
                now("loaded"),
                "loaded",
            ),
            (
                agent(true, true, Some("active"), false),
                "loaded",
                "ok",
                now("loaded"),
                "loaded",
            ),
            (
                agent(true, true, None, false),
                "connected",
                "ok",
                "It has not said yet".into(),
                "registered",
            ),
            (
                agent(true, true, Some("idle"), true),
                "in transition",
                "hold",
                "stands below".into(),
                "in transition",
            ),
            (
                agent(false, false, None, false),
                "not connected",
                "hold",
                off.into(),
                "registered",
            ),
            (
                agent(false, false, Some("unloaded"), false),
                "not connected",
                "hold",
                last("the agent was not loaded"),
                "not loaded when last heard",
            ),
            (
                agent(false, false, Some("active"), false),
                "not connected",
                "hold",
                format!("{off} {}", last("the agent was loaded")),
                "loaded when last heard",
            ),
            (
                agent(false, false, Some("idle"), true),
                "not connected",
                "hold",
                format!("{off} {}", last("it was in transition")),
                "in transition when last heard",
            ),
            (
                agent(false, true, Some("idle"), false),
                "admin-con down",
                "hold",
                half.into(),
                "loaded when last heard",
            ),
            (
                agent(false, true, Some("unloaded"), false),
                "admin-con down",
                "hold",
                last("the agent was not loaded"),
                "not loaded when last heard",
            ),
        ] {
            let stands = super::standing(&row);
            assert_eq!((stands.word, stands.hue), (word, hue), "{row:?}");
            assert!(stands.said.contains(&said), "{word}: {}", stands.said);
            assert_eq!(super::reading::state_word(Some(&row), None, true), list);
            // Without a grant the list says no state of it.
            assert_eq!(
                super::reading::state_word(Some(&row), None, false),
                "registered"
            );
        }
        // One plane revoked: its connector could not call in, and that is
        // said and not laid on the machine.
        for (gate, word, starts) in [
            (
                true,
                "connected",
                "Its machine runs, since gate-con is connected. But admin-con has no live credential",
            ),
            (
                false,
                "not connected",
                &format!("{off} Also, admin-con has no live credential") as &str,
            ),
        ] {
            let half = row(plane(Revoked, false), plane(Live, gate));
            let stands = super::standing(&half);
            assert_eq!(stands.word, word);
            assert_eq!(
                super::presence(&half).unwrap().word,
                word,
                "the list agrees"
            );
            assert!(stands.said.starts_with(starts), "{}", stands.said);
        }
        let half = row(plane(Live, false), plane(Revoked, false));
        let said = super::standing(&half).said;
        assert!(
            said.ends_with("Also, gate-con has no live credential, so it cannot call in."),
            "{said}"
        );
        // It is said beside a connected admin-con too, whatever it reads, and a
        // gate-con that was never enrolled is not called so.
        let more = " Also, gate-con has no live credential, so no message reaches the agent.";
        for (state, moving) in [
            (Some("idle"), false),
            (Some("unloaded"), false),
            (None, false),
            (None, true),
        ] {
            for (gate, said) in [(Revoked, true), (CredentialState::None, false)] {
                let half = Agent {
                    load_state: state.map(str::to_owned),
                    in_transition_at: moving.then_some(at),
                    ..row(plane(Live, true), plane(gate, false))
                };
                let stands = super::standing(&half).said;
                assert_eq!(stands.ends_with(more), said, "{stands}");
                assert_eq!(stands.contains("credential"), said, "{stands}");
            }
        }
        let half = row(plane(Live, false), plane(CredentialState::None, false));
        let said = super::standing(&half).said;
        assert!(!said.contains("credential"), "{said}");
        // Paired and never heard of: nothing is said of its machine.
        let new = Agent {
            setup_running: true,
            ..agent(false, false, None, false)
        };
        let stands = super::standing(&new);
        assert_eq!(stands.word, "paired, setup running");
        assert!(!stands.said.contains("off"), "{}", stands.said);
        // A replaced machine: the row's state is the old one's, said nowhere.
        let replaced = Agent {
            setup_running: true,
            ..agent(false, false, Some("active"), false)
        };
        assert_eq!(
            super::reading::state_word(Some(&replaced), None, true),
            "registered"
        );
        let gone = row(plane(Revoked, false), plane(Revoked, false));
        assert_eq!(super::standing(&gone).word, "retired");
    }
}
