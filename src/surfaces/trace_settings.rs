//! **The trace's state, the operator's two settings and the trace store's
//! page** (Spec 7.11, the operator's ruling of 2026-12-21 on where it is
//! drawn): a short line of the trace's state and the two settings' forms on
//! the agent's page, and the runs and breaks on `/agents/{ag}/trace/store`,
//! read only when it is opened. Everything here is read from the catch, its
//! catalog and the agent's `trace_setting` row, never asked of the agent;
//! the one ask is the server's `trace_full` after a person's change, through
//! the listener (D1).
//!
//! conforms: web-the-trace-settings-are-an-operators-in-the-admin-writes-order
//! conforms: web-a-drop-is-an-operators-through-the-catchs-writer

use std::time::Duration;

use askama::Template;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};

use crate::link::admin_service::{BUFFER_FLOOR, OnFull, TraceFull};
use crate::link::listener::{Listener, TraceFullLanded, VerbError};
use crate::link::register::Agent;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::catch::{BreakRow, Dropped, Dropping, FeedRow, RunRow};
use crate::store::identity::is_agent_id;
use crate::store::pack::PackRow;
use crate::store::trace_setting::{self, Changed, Outcome, TraceSetting};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{Seams, fault, in_place, not_found, readable, session_of, when};
use crate::trace_facts::{Replay, ReplayKind};

/// The audit's action for a person's change of the two settings, the
/// action D1's store write names.
pub(super) const ACTION: &str = "trace_setting";

/// **Why the agent's trace is not being caught now** (Spec 7.11), in the
/// order a reader acts on it; `None` where a trace connection carries the
/// feed to a catch that takes it.
pub(super) fn not_caught(listener: &Listener, row: &Agent) -> Option<&'static str> {
    let Some(catch) = listener.catch() else {
        return Some(
            "the server's catch is not open, so nothing is caught and the agent's service holds its lines",
        );
    };
    if listener.too_old(&row.agent_id) {
        return Some(
            "the agent's appliance is older than this server takes, so nothing is caught until it is updated",
        );
    }
    if !row.admin.connected {
        return Some(
            "admin-con is down, so nothing is caught and the agent's service holds its lines",
        );
    }
    if !listener.admitted(&row.agent_id) {
        return Some("admin-con is connected and not yet admitted, so nothing is caught yet");
    }
    let standing = catch.standing(&row.agent_id);
    if standing.failing {
        return Some(
            "the trace store refuses writes: nothing is acknowledged, and the agent's service holds its lines",
        );
    }
    if standing.came_back {
        return Some(crate::link::catch::CAME_BACK);
    }
    if standing.full {
        return Some(
            "the catch is full: the lines arriving are not caught, and the agent's service holds them",
        );
    }
    if !standing.linked {
        return Some("no trace connection carries the feed now");
    }
    None
}

/// **The setting in force when the buffer fills**: the service's last
/// answer, or `hold` where none came, since the service starts every agent
/// at `hold` (contract section 8.5.4).
fn in_force(setting: Option<&TraceSetting>) -> OnFull {
    setting
        .and_then(|s| s.answered.as_ref())
        .map(|(answer, _)| answer.on_full)
        .unwrap_or(OnFull::Hold)
}

/// **The unload's risk under `hold` while the lines are not taken**
/// (contract section 8.5.5), said beside the setting and beside `unload`.
pub(super) const UNLOAD_RISK: &str = "Under hold while Weaver Web is not taking the agent's lines, an unload can lose the run's last records: past the leave's deadline the records still queued are forfeited, the unload's among them, and the unload is refused, so the leave's save point is not published and the next load resets to the latest one published before. Setting mark_gap first lets the drain finish, at the cost of a marked gap.";

/// **Whether `unload` carries the risk now**: the lines not being taken and
/// `hold` in force.
pub(super) async fn unload_at_risk(
    store: &Store,
    listener: &Listener,
    row: &Agent,
) -> anyhow::Result<bool> {
    if not_caught(listener, row).is_none() {
        return Ok(false);
    }
    let setting = store.trace_setting(&row.agent_id).await?;
    Ok(in_force(setting.as_ref()) == OnFull::Hold)
}

/// One line of what stands, as the pane draws it.
pub(super) struct Line {
    pub(super) label: &'static str,
    pub(super) value: String,
    /// The operator's value where it differs from what stands, or waits.
    pub(super) operator: Option<String>,
}

/// **The agent page's trace pane** (Spec 7.11).
pub(super) struct TracePane {
    pub(super) agent_id: String,
    /// Why nothing is caught now; empty where it is.
    pub(super) not_caught: String,
    /// The feed's instance and the highest line stored, said; empty where
    /// the catalog holds no feed.
    pub(super) feed: String,
    pub(super) lines: Vec<Line>,
    /// The last ask's outcome, said; empty where it was answered or none
    /// was asked.
    pub(super) outcome: String,
    /// Where the operator's values wait for an opening of the trace.
    pub(super) waits: bool,
    /// The unload's risk, said, where `hold` is in force and the lines
    /// are not taken.
    pub(super) risk: Option<&'static str>,
    /// The two forms, an `operator` holder's alone.
    pub(super) operator: bool,
    pub(super) version: i64,
    pub(super) hold: bool,
    pub(super) buffer: String,
    /// The bounds the size form states: none before a ceiling is answered.
    pub(super) bounds: String,
    /// **The answer to the person's change**, drawn in the pane that
    /// asked it through htmx; none on the agent's page.
    pub(super) answer: Option<PaneAnswer>,
}

/// The words of a change's answer, above the pane's forms.
pub(super) struct PaneAnswer {
    pub(super) mark: Option<&'static str>,
    pub(super) said: String,
    pub(super) first: String,
}

fn size_said(bytes: u64) -> String {
    let mib = bytes as f64 / 1_048_576.0;
    format!("{bytes} bytes ({mib:.0} MiB)")
}

fn on_full_said(on_full: OnFull) -> &'static str {
    match on_full {
        OnFull::Hold => "hold: the agent takes no new turn until room returns",
        OnFull::MarkGap => "mark_gap: the agent drops lines and says how many",
    }
}

/// **A refusal of `trace_full` in Weaver Web's words** (Spec 7.11).
fn refused_said(word: &str, ceiling: Option<u64>, answered: Option<&TraceFull>) -> String {
    let standing = answered
        .map(|a| format!("; the size in force stays {}", size_said(a.buffer)))
        .unwrap_or_default();
    match word {
        "buffer_refused" => format!(
            "the agent's service refused the size: its ceiling is {}{standing}",
            ceiling.map(size_said).unwrap_or_else(|| "not named".to_owned())
        ),
        "buffer_full" => "the agent's service refused the change, its buffer full: nothing changed, the size included, and the settings above are still in force".to_owned(),
        "agent_unknown" => "the agent's service holds no agent of that name, so nothing was changed".to_owned(),
        other => format!("the agent's service refused the change ({other}): nothing changed"),
    }
}

impl TracePane {
    /// The pane from the store, the catch and the listener.
    pub(super) async fn of(
        store: &Store,
        listener: &Listener,
        row: &Agent,
        operator: bool,
    ) -> anyhow::Result<TracePane> {
        let setting = store.trace_setting(&row.agent_id).await?;
        let feed = store.latest_feed(&row.agent_id).await?;
        let not = not_caught(listener, row);
        let answered = setting.as_ref().and_then(|s| s.answered.as_ref());
        let mut lines = Vec::new();
        let (stored_on_full, stored_buffer) = setting
            .as_ref()
            .map(|s| (s.on_full, s.buffer))
            .unwrap_or((None, None));
        match answered {
            Some((answer, at)) => {
                lines.push(Line {
                    label: "When the buffer fills",
                    value: format!("{}, read {}", on_full_said(answer.on_full), when(*at)),
                    operator: stored_on_full
                        .filter(|o| *o != answer.on_full)
                        .map(|o| format!("the operator's: {}", o.as_str())),
                });
                lines.push(Line {
                    label: "Buffer",
                    value: format!(
                        "{} for the next run, of a ceiling of {}",
                        size_said(answer.buffer),
                        size_said(answer.ceiling)
                    ),
                    operator: stored_buffer
                        .filter(|b| *b != answer.buffer)
                        .map(|b| format!("the operator's: {}", size_said(b))),
                });
            }
            None => {
                lines.push(Line {
                    label: "When the buffer fills",
                    value: "not yet answered: the agent's service starts every agent at hold"
                        .to_owned(),
                    operator: stored_on_full.map(|o| format!("the operator's: {}", o.as_str())),
                });
                lines.push(Line {
                    label: "Buffer",
                    value:
                        "not yet answered: the agent's service starts every agent at its ceiling"
                            .to_owned(),
                    operator: stored_buffer.map(|b| format!("the operator's: {}", size_said(b))),
                });
            }
        }
        let outcome = match setting.as_ref().and_then(|s| s.outcome.as_ref()) {
            Some(Outcome::Refused {
                word, ceiling, at, ..
            }) => format!(
                "The last change was refused {}: {}.",
                when(*at),
                refused_said(word, *ceiling, answered.map(|(a, _)| a))
            ),
            Some(Outcome::Unconfirmed { at, .. }) => format!(
                "The last change was asked and not confirmed {}: what stands is the service's last answer.",
                when(*at)
            ),
            _ => String::new(),
        };
        let differs = lines.iter().any(|l| l.operator.is_some());
        Ok(TracePane {
            agent_id: row.agent_id.as_str().to_owned(),
            not_caught: not.unwrap_or_default().to_owned(),
            feed: feed.map(|f| feed_said(&f)).unwrap_or_default(),
            lines,
            outcome,
            waits: differs && not.is_some(),
            risk: (not.is_some() && in_force(setting.as_ref()) == OnFull::Hold)
                .then_some(UNLOAD_RISK),
            operator,
            version: setting.as_ref().map(|s| s.version).unwrap_or(0),
            hold: stored_on_full.unwrap_or_else(|| in_force(setting.as_ref())) == OnFull::Hold,
            buffer: stored_buffer.map(|b| b.to_string()).unwrap_or_default(),
            bounds: answered
                .map(|(a, _)| format!("from {BUFFER_FLOOR} to the ceiling, {}", a.ceiling))
                .unwrap_or_default(),
            answer: None,
        })
    }
}

/// A feed as its state line says it.
fn feed_said(feed: &FeedRow) -> String {
    format!(
        "instance {}, line {} the highest stored{}",
        feed.instance,
        feed.last_n,
        feed.last_at
            .map(|at| format!(", {}", when(at)))
            .unwrap_or_default()
    )
}

/// The setting's form, either of the two.
#[derive(serde::Deserialize)]
pub(super) struct SettingForm {
    version: String,
    on_full: Option<String>,
    buffer: Option<String>,
}

/// Which of the two settings a post changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    OnFull,
    Buffer,
}

/// **A change refused before its agent is resolved**, in the pane's
/// answer slot through htmx, at its status, marked not asked and naming no
/// agent, the pane left as it stood.
#[derive(Template)]
#[template(path = "trace_setting_answer.html")]
struct AnswerFragment {
    mark: Option<&'static str>,
    said: String,
    first: String,
}

/// **The pane, drawn again with a change's answer above its forms**, for
/// htmx: the forms then carry the version the change wrote and the values
/// that stand.
#[derive(Template)]
#[template(path = "agent_trace.html")]
struct PaneFragment {
    trace: TracePane,
}

/// **A change refused before its agent is resolved**, at its status: in
/// the pane's answer slot through htmx (`hx-retarget`), marked not asked
/// and naming no agent; as its words otherwise.
fn refused(htmx: bool, status: StatusCode, words: impl Into<String>) -> Response {
    let words = words.into();
    if !htmx {
        return (status, words).into_response();
    }
    match (AnswerFragment {
        mark: Some("not asked"),
        said: words,
        first: String::new(),
    })
    .render()
    {
        Ok(html) => (
            status,
            [
                ("hx-retarget", "#trace-setting-answer"),
                ("hx-reswap", "innerHTML"),
            ],
            Html(html),
        )
            .into_response(),
        Err(e) => fault(e),
    }
}

/// **A change answered once its agent is resolved** (Spec 7.11): through
/// htmx, the pane drawn again at 200 with the words above its forms, as the
/// prompt box answers, so a refusal is shown and the next change carries
/// the version this one left; as its words at `status` otherwise, a done
/// change 303 to the agent's page.
async fn answered(
    store: &Store,
    listener: &Listener,
    row: &Agent,
    htmx: bool,
    status: StatusCode,
    answer: PaneAnswer,
) -> Response {
    if !htmx {
        if status == StatusCode::OK {
            return (
                StatusCode::SEE_OTHER,
                [(
                    axum::http::header::LOCATION,
                    format!("/agents/{}", row.agent_id.as_str()),
                )],
            )
                .into_response();
        }
        return (status, answer.said).into_response();
    }
    let mut trace = match TracePane::of(store, listener, row, true).await {
        Ok(trace) => trace,
        Err(e) => return fault(e),
    };
    trace.answer = Some(answer);
    match (PaneFragment { trace }).render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// A refusal's words in the pane, marked not asked.
fn not_asked(words: impl Into<String>) -> PaneAnswer {
    PaneAnswer {
        mark: Some("not asked"),
        said: words.into(),
        first: String::new(),
    }
}

/// **The value's bounds** (Spec 7.11), before any record: `hold` or
/// `mark_gap`; a size an integer from the floor to the ceiling last
/// answered, refused while none was answered; an empty size clears it.
fn judged(
    which: Which,
    form: &SettingForm,
    setting: Option<&TraceSetting>,
) -> Result<(Option<OnFull>, Option<u64>), String> {
    let (on_full, buffer) = setting
        .map(|s| (s.on_full, s.buffer))
        .unwrap_or((None, None));
    match which {
        Which::OnFull => {
            let asked = form.on_full.as_deref().unwrap_or_default();
            let on_full = OnFull::parse(asked)
                .ok_or_else(|| "when the buffer fills is hold or mark_gap".to_owned())?;
            Ok((Some(on_full), buffer))
        }
        Which::Buffer => {
            let asked = form.buffer.as_deref().unwrap_or_default().trim();
            if asked.is_empty() {
                return Ok((on_full, None));
            }
            let size: u64 = asked
                .parse()
                .map_err(|_| "the size is a whole number of bytes".to_owned())?;
            trace_setting::judge_buffer(
                size,
                setting.and_then(|s| s.answered.as_ref()).map(|(a, _)| a),
            )?;
            Ok((on_full, Some(size)))
        }
    }
}

/// **How long the page waits for the service's answer**: the silence
/// bound, the verbs' own page wait. The ask runs in a task of the listener's
/// that the request cannot cut, and the row takes its answer whatever the
/// page does.
async fn landed_within(listener: &Listener, id: &AgentId, wait: Duration) -> String {
    let Some(told) = listener.ask_trace_full_apart(id) else {
        return "Stored. Too many asks are waiting now, so the setting is asked at the next opening of the trace connection.".to_owned();
    };
    match tokio::time::timeout(wait, told).await {
        Ok(Ok(Ok(TraceFullLanded::Answered(answer)))) => format!(
            "The agent's service answered: when the buffer fills, {}; the buffer {} for the next run, of a ceiling of {}.",
            answer.on_full.as_str(),
            size_said(answer.buffer),
            size_said(answer.ceiling)
        ),
        Ok(Ok(Ok(TraceFullLanded::Refused(refusal)))) => format!(
            "Stored, and {}.",
            refused_said(&refusal.word, refusal.ceiling, None)
        ),
        Ok(Ok(Ok(TraceFullLanded::Unconfirmed(why)))) => {
            format!("Stored, and asked: not confirmed ({why}). What stands is the service's last answer.")
        }
        Ok(Ok(Err(VerbError::NotConnected))) => "Stored. No admin-con of the agent states the feed now, so the setting waits for the next opening of the trace connection, where it is asked.".to_owned(),
        Ok(Ok(Err(e))) => format!("Stored, and the ask failed: {e}. The next opening of the trace connection asks it again."),
        Ok(Err(_)) => "Stored. The server is stopping, so the setting is asked at the next opening of the trace connection.".to_owned(),
        Err(_) => format!(
            "Stored and asked, and not answered within the page's wait of {} s: the agent's row takes the answer when it comes.",
            wait.as_secs()
        ),
    }
}

/// **A person's change of one of the two settings** (Spec 7.11), in the
/// admin writes' order: the form parsed (400); the session; the grant, none
/// answered as an unknown agent (404) and one without `operator` 403, each
/// one refusal record; the agent resolved; the value's bounds (422) before
/// any record; the version read, a stale one 409; then the audited write
/// and the server's ask in a task the request cannot cut.
pub(super) async fn change(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    which: Which,
    form: SettingForm,
) -> Response {
    let htmx = in_place(&headers);
    if !is_agent_id(&agent) {
        return refused(
            htmx,
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        );
    }
    let Ok(version) = form.version.parse::<i64>() else {
        return refused(htmx, StatusCode::BAD_REQUEST, "the version is not a number");
    };
    let carried = match which {
        Which::OnFull => form.on_full.is_some(),
        Which::Buffer => form.buffer.is_some(),
    };
    if !carried {
        return refused(htmx, StatusCode::BAD_REQUEST, "the form carries no setting");
    }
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
            "only a person holding operator on the agent sets its trace",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refusal {
        return match store
            .audit_refusal(principal, Target::Agent(id.as_str()), ACTION, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => {
                if htmx {
                    refused(htmx, status, super::reading::NO_SUCH_AGENT)
                } else {
                    not_found()
                }
            }
            Ok(_) => refused(htmx, status, why),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return refused(htmx, StatusCode::NOT_FOUND, super::reading::NO_SUCH_AGENT),
        Err(e) => return fault(e),
    };
    let setting = match store.trace_setting(&id).await {
        Ok(setting) => setting,
        Err(e) => return fault(e),
    };
    let (on_full, buffer) = match judged(which, &form, setting.as_ref()) {
        Ok(values) => values,
        Err(why) => {
            return answered(
                &store,
                &seams.asker,
                &row,
                htmx,
                StatusCode::UNPROCESSABLE_ENTITY,
                not_asked(why),
            )
            .await;
        }
    };
    let first = match store
        .audit_first(principal, Target::Agent(id.as_str()), ACTION)
        .await
    {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let landed = trace_setting::change(
        &store,
        session.session_id,
        &session.person_id,
        &id,
        on_full,
        buffer,
        version,
        &first,
    )
    .await;
    let unknown = crate::store::commit::outcome_unknown(&landed);
    match landed {
        Ok(Changed::Done) => {}
        Ok(Changed::AuthorityGone) => {
            let _ = store.audit_outcome(&first, false).await;
            return answered(
                &store,
                &seams.asker,
                &row,
                htmx,
                StatusCode::FORBIDDEN,
                not_asked("your session or your operator grant ended before the change"),
            )
            .await;
        }
        Ok(Changed::Stale) => {
            let _ = store.audit_outcome(&first, false).await;
            return answered(
                &store,
                &seams.asker,
                &row,
                htmx,
                StatusCode::CONFLICT,
                not_asked("the settings changed since you read them; read them again"),
            )
            .await;
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(&first, false).await;
            }
            return fault(e);
        }
    }
    let said = landed_within(&seams.asker, &id, seams.asker.silence()).await;
    answered(
        &store,
        &seams.asker,
        &row,
        htmx,
        StatusCode::OK,
        PaneAnswer {
            mark: None,
            said,
            first,
        },
    )
    .await
}

/// A run as the store's page lists it.
pub(super) struct RunLine {
    run_n: u64,
    run_id: String,
    /// That it is a replay, and of what; empty for a conversation.
    replay: String,
    started: String,
    size: String,
    on_full: String,
    lines: String,
    end: String,
    bytes: u64,
    /// **Who dropped the run's trace and when**, said; empty while it is
    /// kept.
    dropped: String,
    /// Whether the run is closed and kept, so an operator may drop it.
    droppable: bool,
    /// What its pack says of it, empty where it is in none.
    pack: String,
    feed_id: String,
}

/// A break as the store's page lists it.
pub(super) struct BreakLine {
    n: u64,
    kind: &'static str,
    said: String,
}

/// A feed with its runs and breaks.
pub(super) struct FeedView {
    said: String,
    place: i32,
    began: String,
    closed: bool,
    joined: String,
    runs: Vec<RunLine>,
    /// The feed's runs not shown, the earliest, past [`crate::store::catch::RUNS_SHOWN`].
    runs_before: u64,
    breaks: Vec<BreakLine>,
    /// The feed's breaks not shown, the earliest, past [`crate::store::catch::BREAKS_SHOWN`].
    breaks_before: u64,
}

fn run_line(run: RunRow, feed_closed: bool, pack: Option<&PackRow>) -> RunLine {
    let droppable = run.droppable(feed_closed) && pack.is_none();
    let pack = pack.map_or_else(String::new, super::packs::run_said);
    RunLine {
        droppable,
        feed_id: run.feed_id.clone(),
        dropped: run.dropped.as_ref().map_or_else(String::new, |d| {
            let by = d.name.as_deref().unwrap_or(d.by.as_str());
            match pack.as_str() {
                "" => format!("dropped by {by} at {}", when(d.at)),
                with => format!("deleted {with} by {by} at {}", when(d.at)),
            }
        }),
        pack,
        run_n: run.run_n,
        run_id: run.run_id.unwrap_or_default(),
        replay: run
            .facts
            .replay
            .as_ref()
            .map_or_else(String::new, replay_said),
        started: run.started.unwrap_or_default(),
        size: run
            .buffer
            .map(size_said)
            .unwrap_or_else(|| "not named".to_owned()),
        on_full: run.on_full.unwrap_or_else(|| "not named".to_owned()),
        lines: format!("{} to {}", run.run_n, run.last_n),
        end: match (run.end_reason, run.closed) {
            (Some(reason), _) => format!("ended: {reason}"),
            (None, true) => "closed, its end not caught".to_owned(),
            (None, false) => "open".to_owned(),
        },
        bytes: run.file_bytes,
    }
}

/// What a replay is, in words. No page shows its text as an answer.
fn replay_said(replay: &Replay) -> String {
    match (replay.kind, &replay.source) {
        (ReplayKind::Replay, Some((run, turn))) => format!("A replay of {run}, up to turn {turn}."),
        (ReplayKind::Replay, None) => "A replay of an earlier conversation.".to_owned(),
        (ReplayKind::PlayOn, Some((run, turn))) => {
            format!("Played on from {run} after turn {turn}.")
        }
        (ReplayKind::PlayOn, None) => "Played on from an earlier conversation.".to_owned(),
    }
}

fn break_line(b: BreakRow) -> BreakLine {
    BreakLine {
        n: b.n,
        kind: b.kind,
        said: b.said,
    }
}

#[derive(Template)]
#[template(path = "trace_store.html")]
struct StorePage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    /// "Data retention" ([`super::retention`]), empty on a page of older feeds.
    retention: String,
    /// "Save points on the agent" ([`super::keeping`]), empty as that is.
    points: String,
    /// "Packs" ([`super::packs`]), empty where the agent has none, and on a page
    /// of older feeds.
    packs: String,
    feeds: Vec<FeedView>,
    /// The page of older feeds, where any stands past these.
    older: Option<String>,
    /// Whether this page starts past the latest feeds.
    paged: bool,
    /// The page's `before`, empty for the latest feeds, which a drop's form
    /// carries back.
    before: String,
    /// Whether the reader holds `operator` on the agent, and so is offered
    /// each closed run's drop.
    operator: bool,
    /// **The trace store's folder as the config names it**, or its default
    /// (Spec 7.11 and 8.5), which the page's one fixed line on the backup
    /// prints, so the line names the folder that holds the only copy.
    trace_store: String,
    /// **Weaver Web's state, the two folders that line names beside the
    /// trace store** (Spec 8.5), since the trace and the state are backed
    /// up and restored together: the authority's folder as the config
    /// names it, or its default, and the dumps' folder, which no setting
    /// moves ([`crate::config::DUMP_DIR`]).
    authority_dir: String,
    dump_dir: &'static str,
}

/// The store page's query: `before`, a feed's place, for older feeds.
#[derive(serde::Deserialize)]
pub(super) struct StoreQuery {
    before: Option<String>,
    /// The days that "Data retention" is asked about, not set by it.
    days: Option<String>,
    /// The number of states that "Save points on the agent" is asked about.
    keep: Option<String>,
    /// What a press on that part came to, one of its own words.
    said: Option<String>,
}

/// **The trace store's page** (Spec 7.11): the agent's latest
/// [`crate::store::catch::FEEDS_SHOWN`] feeds, or those before a place, with a link to older
/// ones, each with its latest [`crate::store::catch::RUNS_SHOWN`] runs and [`crate::store::catch::BREAKS_SHOWN`]
/// breaks and a count of the rest, in one read per level, for every grant
/// holder; no grant answers as an unknown agent, and the identity's shape
/// and the query's are checked first.
pub(super) async fn store_page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: StoreQuery,
) -> Response {
    let Some(before) = place_of(query.before.as_deref()) else {
        return place_refused();
    };
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let (rows, older) = match store.feeds_shown(&id, before).await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let ids: Vec<String> = rows.iter().map(|f| f.feed_id.clone()).collect();
    let (mut runs, mut breaks) =
        match (store.runs_shown(&ids).await, store.breaks_shown(&ids).await) {
            (Ok(runs), Ok(breaks)) => (runs, breaks),
            (Err(e), _) | (_, Err(e)) => return fault(e),
        };
    let packs = match store.packs_of_runs(&ids).await {
        Ok(packs) => packs,
        Err(e) => return fault(e),
    };
    let older = older
        .then(|| rows.last().map(|f| f.place))
        .flatten()
        .map(|place| format!("/agents/{}/trace/store?before={place}", id.as_str()));
    let mut feeds = Vec::new();
    for feed in rows {
        let (runs, every_run) = runs.remove(&feed.feed_id).unwrap_or_default();
        let (breaks, every_break) = breaks.remove(&feed.feed_id).unwrap_or_default();
        feeds.push(FeedView {
            said: feed_said(&feed),
            place: feed.place,
            began: when(feed.began_at),
            closed: feed.closed,
            joined: feed.joined.clone().unwrap_or_default(),
            runs_before: every_run.saturating_sub(runs.len() as u64),
            runs: runs
                .into_iter()
                .map(|run| {
                    let pack = packs.get(&(run.feed_id.clone(), run.run_n));
                    run_line(run, feed.closed, pack)
                })
                .collect(),
            breaks_before: every_break.saturating_sub(breaks.len() as u64),
            breaks: breaks.into_iter().map(break_line).collect(),
        });
    }
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, id.as_str()).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let operator = roles.iter().any(|r| r == "operator");
    let retention = match before {
        Some(_) => Ok(String::new()),
        None => super::retention::Pane::of(&store, seams, &row, operator, query.days.as_deref())
            .await
            .and_then(|pane| Ok(pane.render()?)),
    };
    let asked = (query.keep.as_deref(), query.said.as_deref());
    let points = match before {
        Some(_) => Ok(String::new()),
        None => super::keeping::Pane::of(&store, seams, &row, &session.person_id, asked.0, asked.1)
            .await
            .and_then(|pane| Ok(pane.render()?)),
    };
    let packs = match before {
        Some(_) => Ok(None),
        None => super::packs::Pane::of(&store, &id, operator, &seams.cfg.trace_store).await,
    };
    let packs = packs.and_then(|pane| Ok(pane.map(|pane| pane.render()).transpose()?));
    let (retention, points, packs) = match (retention, points, packs) {
        (Ok(retention), Ok(points), Ok(packs)) => (retention, points, packs.unwrap_or_default()),
        (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => return fault(e),
    };
    match (StorePage {
        retention,
        points,
        packs,
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: id.as_str().to_owned(),
        label: format!("{}/{}", row.r#box, row.name),
        feeds,
        older,
        paged: before.is_some(),
        before: before.map(|place| place.to_string()).unwrap_or_default(),
        operator,
        trace_store: seams.cfg.trace_store.display().to_string(),
        authority_dir: seams.cfg.authority_dir.display().to_string(),
        dump_dir: crate::config::DUMP_DIR,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **The store page's `before`**, a feed's place, a whole number from 1:
/// none for the latest feeds, and any other value refused, with
/// [`place_refused`]'s 400. The drop's form carries it back, so a drop
/// answers with the page it was asked from.
fn place_of(raw: Option<&str>) -> Option<Option<i32>> {
    match raw {
        None => Some(None),
        Some(place) => match place.parse::<i32>() {
            Ok(place) if place >= 1 => Some(Some(place)),
            _ => None,
        },
    }
}

/// A `before` that names no feed's place, refused.
fn place_refused() -> Response {
    (
        StatusCode::BAD_REQUEST,
        "before names a feed's place, a whole number from 1",
    )
        .into_response()
}

/// A pack is deleted whole, on a page of its own (Spec 7.13).
const IN_PACK: &str = "the run is in a pack, or is being packed: it is not dropped by itself";

/// The audit's action for a person's drop of a run's trace.
pub(super) const DROP_ACTION: &str = "trace_drop";

/// **How long the page waits for the catch's writer to take a drop**: a
/// writer the trace store refuses, or one behind a long batch, takes it
/// later, and the act's record is closed by the writer.
pub(crate) const DROP_WAIT: Duration = Duration::from_secs(10);

/// A drop the stopping server's writer did not take, said.
const NOT_TAKEN: &str = "the server is stopping, and the trace store's writer did not take the drop; ask it again once the server is back";

/// The page's wait for the writer: [`DROP_WAIT`], or a test's own.
pub(super) fn drop_wait() -> Duration {
    #[cfg(test)]
    if let Some(wait) = DROP_WAIT_FOR_TEST.with(|w| w.get()) {
        return wait;
    }
    DROP_WAIT
}

#[cfg(test)]
thread_local! {
    /// **A test's own wait for the writer**, on the test's thread, where its
    /// request runs.
    pub(crate) static DROP_WAIT_FOR_TEST: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

/// The drop's form: the run's feed and its `run` line.
#[derive(serde::Deserialize)]
pub(super) struct DropForm {
    feed: Option<String>,
    run: Option<String>,
    /// The store page's `before` the drop was asked from, if any.
    before: Option<String>,
    /// **What the person was told of the run's marks**, from the page that
    /// asks ([`DropAsked`]): [`Told::word`](super::packs::Told::word).
    marked: Option<String>,
}

/// **Asked before a run goes that has marked turns, or that a later
/// conversation needs** (Spec 7.11).
#[derive(Template)]
#[template(path = "trace_drop.html")]
struct DropAsked {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    says: Vec<String>,
    /// As [`Told::marks`](super::packs::Told::marks).
    marks: Option<bool>,
    feed: String,
    run_n: u64,
    before: String,
    marked: String,
    back: String,
}

/// **A person's drop of a run's trace** (Spec 7.11), in the admin writes'
/// order: the form parsed (400); the session; the grant, none answered as
/// an unknown agent (404) and one without `operator` 403, each one refusal
/// record; the agent and the run resolved (unknown: 404, no record); a run
/// not closed, dropped already, or with no `end` on an open feed, 409
/// before any record; the server's catch not open
/// 503; **a run with marked turns is asked about, with their number**, until
/// the form names it; then the first record and the drop through the catch's
/// writer for
/// the agent, which closes the record. A done drop answers 303 to the trace
/// store's page; one the writer has not taken within [`DROP_WAIT`] answers
/// 202, and the writer takes it later.
pub(super) async fn drop_run(
    store: Store,
    (seams, analysis): (&Seams, &super::analysis::Seams),
    headers: HeaderMap,
    agent: String,
    form: DropForm,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let feed_id = form.feed.unwrap_or_default();
    if !crate::link::catch::is_feed_id(&feed_id) {
        return (
            StatusCode::BAD_REQUEST,
            "the feed asked for is not of its identity's shape",
        )
            .into_response();
    }
    let Some(run_n) = form
        .run
        .as_deref()
        .and_then(|r| r.parse::<u64>().ok())
        .filter(|r| (1..=crate::link::catch::MAX_N).contains(r))
    else {
        return (
            StatusCode::BAD_REQUEST,
            "the run is named by its run line, a whole number from 1",
        )
            .into_response();
    };
    let Some(before) = place_of(form.before.as_deref().filter(|b| !b.is_empty())) else {
        return place_refused();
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
            "only a person holding operator on the agent drops a run's trace",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refusal {
        return match store
            .audit_refusal(principal, Target::Agent(id.as_str()), DROP_ACTION, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let (run, feed_closed) = match store.run_on(&id, &feed_id, run_n).await {
        Ok(Some(found)) => found,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                "the agent's trace store holds no such run",
            )
                .into_response();
        }
        Err(e) => return fault(e),
    };
    if run.dropped.is_some() {
        return (StatusCode::CONFLICT, "the run's trace is dropped already").into_response();
    }
    if run.packed.is_some() {
        return (StatusCode::CONFLICT, IN_PACK).into_response();
    }
    if !run.is_closed() {
        return (
            StatusCode::CONFLICT,
            "the run is not closed: its file is being written, and it can be dropped once its end is caught or its feed closes at a new instance",
        )
            .into_response();
    }
    if !run.droppable(feed_closed) {
        return (
            StatusCode::CONFLICT,
            "the run's end was not caught, so the last line it holds is kept nowhere but its file: it can be dropped once its feed closes at a new instance",
        )
            .into_response();
    }
    let Some(catch) = seams.asker.catch() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "the server's catch is not open, so no run's trace can be dropped",
        )
            .into_response();
    };
    let back = match before {
        Some(place) => format!("/agents/{}/trace/store?before={place}", id.as_str()),
        None => format!("/agents/{}/trace/store", id.as_str()),
    };
    // Asked again where the marks are others than the person was told of.
    // **The number stands until the run is gone**: from before the counting
    // it takes no mark, past this page's wait too, so none is lost unasked.
    let run_id = run.run_id.as_deref();
    let going = run_id.map(|run| analysis.marks.goes(&id, run));
    let gone = match store.run_placed(&id, &feed_id, run_n).await {
        Ok(gone) => Vec::from_iter(gone),
        Err(e) => return fault(e),
    };
    let told = super::packs::Told::of(&store, analysis, &id, &gone, "this conversation").await;
    if !told.word.is_empty() && form.marked.as_ref() != Some(&told.word) {
        let (admin, chrome) = match (
            store.is_admin(&session.person_id).await,
            super::Chrome::for_agent(&store, &session.person_id, id.as_str()).await,
        ) {
            (Ok(admin), Ok(chrome)) => (admin, chrome),
            (Err(e), _) | (_, Err(e)) => return fault(e),
        };
        let asked = DropAsked {
            here: "agents",
            who: session.name,
            admin,
            chrome,
            agent_id: id.as_str().to_owned(),
            label: format!("{}/{}", row.r#box, row.name),
            says: told.says,
            marks: told.marks,
            feed: feed_id,
            run_n,
            before: before.map(|place| place.to_string()).unwrap_or_default(),
            marked: told.word,
            back,
        };
        return match asked.render() {
            Ok(html) => Html(html).into_response(),
            Err(e) => fault(e),
        };
    }
    let first = match store
        .audit_first(principal, Target::Agent(id.as_str()), DROP_ACTION)
        .await
    {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let asked = Dropping {
        feed_id,
        run_n,
        session_id: session.session_id,
        person: session.person_id,
        first: first.clone(),
        told: told.looked,
    };
    let taken = match catch.drop_run(&id, asked).await {
        Ok(taken) => taken,
        Err(e) => {
            let _ = store.audit_outcome(&first, false).await;
            if e.is::<crate::link::catch::Stopping>() {
                return (StatusCode::SERVICE_UNAVAILABLE, NOT_TAKEN).into_response();
            }
            return fault(e);
        }
    };
    let taken = tokio::spawn(async move {
        let done = taken.await;
        drop(going);
        done
    });
    let wait = drop_wait();
    match tokio::time::timeout(wait, taken).await {
        Ok(Ok(Ok(Ok(done)))) => match (done.dropped, done.left) {
            (Dropped::Done { .. }, None) => (
                StatusCode::SEE_OTHER,
                [(axum::http::header::LOCATION, back)],
            )
                .into_response(),
            (Dropped::Done { .. }, Some(_)) => (
                StatusCode::OK,
                "Dropped: the run's row is marked, and a file of it could not be removed; the server's log says why, and its next start removes or cuts the file.",
            )
                .into_response(),
            (Dropped::AuthorityGone, _) => (
                StatusCode::FORBIDDEN,
                "your session or your operator grant ended before the drop",
            )
                .into_response(),
            (Dropped::NotClosed, _) => (StatusCode::CONFLICT, "the run is not closed").into_response(),
            (Dropped::Already, _) => {
                (StatusCode::CONFLICT, "the run's trace is dropped already").into_response()
            }
            (Dropped::InPack, _) => (StatusCode::CONFLICT, IN_PACK).into_response(),
            (Dropped::Changed, _) => {
                (StatusCode::CONFLICT, super::packs::CHANGED).into_response()
            }
        },
        Ok(Ok(Ok(Err(e)))) => fault(e),
        // The writer, stopping, closed the record and dropped the answer.
        Ok(Ok(Err(_)) | Err(_)) => (StatusCode::SERVICE_UNAVAILABLE, NOT_TAKEN).into_response(),
        Err(_) => (
            StatusCode::ACCEPTED,
            format!(
                "Asked: the drop waits behind the trace store's writes and is done when its writer reaches it, past the page's wait of {} s.",
                wait.as_secs()
            ),
        )
            .into_response(),
    }
}

/// **Whether the catch caught the last run's `end`**, read from the
/// catalog: a run of the latest feed neither ended nor closed.
async fn last_run_open(store: &Store, id: &AgentId) -> anyhow::Result<bool> {
    Ok(match store.latest_feed(id).await? {
        Some(feed) => store
            .runs_of_feed(&feed.feed_id)
            .await?
            .iter()
            .any(|r| r.end_reason.is_none() && !r.closed),
        None => false,
    })
}

/// **A load refused naming `busy`, said by the catalog** (Spec 7.11): a
/// run whose `end` the catch did not take is the lines an unload under
/// `hold` left; none is another reason; a catalog that cannot be read is
/// Weaver Web's own fault, never said as either.
pub(crate) fn busy_said(open: anyhow::Result<bool>) -> String {
    match open {
        Ok(true) => "The agent's service refused the load, naming busy: it still holds the run's last lines, which an unload under hold left while Weaver Web was away. A load proceeds once Weaver Web has taken them.".to_owned(),
        Ok(false) => "The agent's service refused the load, naming busy: it is busy for another reason. Ask the load again.".to_owned(),
        Err(e) => {
            tracing::error!("the trace store's catalog could not be read for a load's refusal: {e:#}");
            "The agent's service refused the load, naming busy. Weaver Web could not read its trace store to say whether the service still holds the last run's lines; its own log says why. Ask the load again.".to_owned()
        }
    }
}

/// What the agent's page says of a load refused `agent_running` (Spec 2.13),
/// whose Verbs offer the unload where the roles and the ceiling carry it.
const RUNS_ALREADY: &str = "The agent runs already, or a part of a run that broke off still stands, so nothing was loaded. It must be unloaded first, then loaded again. The agent's page offers unload among its verbs where your roles carry it. Where it does not, ask a person whose roles do.";

/// **What the page says of a load refused** `agent_running`, **or by the
/// service** (Spec 7.11,
/// contract sections 8.2 and 8.5.5), with what the operator does: one
/// sentence for `descriptors_unusable`, and the service's word named only
/// where one of the answer's members is one of its three. `None` for any
/// other answer.
pub(super) async fn load_refusal_said(
    store: &Store,
    id: &AgentId,
    verb: &str,
    outcome: &crate::link::frames::VerbOutcome,
) -> Option<String> {
    if verb != "load" || outcome.exit_code != Some(1) {
        return None;
    }
    // An unload ends a standing run and what a broken one left alike.
    if super::ask::runs_already(outcome) {
        return Some(RUNS_ALREADY.to_owned());
    }
    let answer = outcome.answer.as_ref()?.as_object()?;
    if answer.get("kind").and_then(|k| k.as_str()) != Some("descriptors_unusable") {
        return None;
    }
    let word = answer
        .iter()
        .filter(|(name, _)| name.as_str() != "kind")
        .filter_map(|(_, v)| v.as_str())
        .find(|v| matches!(*v, "busy" | "stopping" | "buffer_full" | "buffer_short"));
    Some(match word {
        Some("busy") => busy_said(last_run_open(store, id).await),
        Some("stopping") => "The agent's service refused the load, naming stopping: it is stopping. Ask the load again after it starts.".to_owned(),
        Some("buffer_short") => "The agent's service refused the load, naming buffer_short: the room in the agent's buffer is less than this run needs. Ask the load again once its lines are taken, or make the buffer larger.".to_owned(),
        Some(_) => "The agent's service refused the load, naming buffer_full: the agent's buffer has no room for the service's own lines until lines are taken.".to_owned(),
        None => "The agent's service did not open the run's record. Ask the load again once the trace's state on the agent's page shows lines taken and the service standing.".to_owned(),
    })
}
