//! conforms: web-claude-code-off-answers-404-and-dials-nothing
//! conforms: web-claude-code-every-ask-audited
//!
//! **Claude Code's asks through the server** (Spec 2.16): `POST
//! /admin/claude-code/ask` takes one ask of section 2.16's vocabulary as a
//! JSON object, for a session whose person holds a live admin grant, and
//! answers the service's answer as JSON. The forms that ask the same asks,
//! in the Loop page's strip and on the credential's page, post to
//! [`super::claude_code_pages`]'s routes, over the one core here,
//! [`asked`].
//!
//! **The switch.** The surface is mounted only where `claude_code` is on
//! ([`routes_for`]), so while it is off every path of it answers 404 and no
//! socket is dialed: the client is never made.
//!
//! **Each ask takes the admin writes' order** (Spec 2.13): the body parsed
//! to an ask and measured against its bounds, before anything is recorded;
//! the admin gate with its one refusal record; then, in a task a dropped
//! request cannot cut, the person's grant on the agent where the ask is of
//! one ([`granted`]), the ask's first record, its row written in the
//! identity transaction that re-checks both grants (`store::claude`), the
//! service dialed, and the outcome: `ok` where the service answered with
//! anything but a refusal, a `send`'s run committed with it, and `failed`
//! where it refused or was not sent the ask. **An ask sent and given no
//! readable answer has an unknown outcome**, left unwritten as
//! `store::commit` leaves one, since the service may have acted on it.
//!
//! **The credential's value enters no record, log line or answer of this
//! surface**: the row keeps its kind and its size, the ask's type prints
//! it as redacted, and every answer is `no-store`.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

use crate::claude::asks::{Answer, Ask, ConsoleAsk, Context, ProvenanceAnswer, TestAsk};
use crate::claude::client::Client;
use crate::claude::credential::Kind;
use crate::claude::{run, service, tester};
use crate::config::ServerConfig;
use crate::store::AgentId;
use crate::store::Store;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::claude::{AskRow, draw_ask_id, is_run_id};
use crate::store::claude_conversation::{
    Awaited, Conversation, OpenTurn, TurnPage, TurnRow, draw_turn_id,
};
use crate::surfaces::admin::{fault, first_of, refused, step_four, step_four_with, writer};
use crate::surfaces::gate::{Policy, Session};
use sha2::Digest as _;

/// The one path of this surface.
pub const ASK_PATH: &str = "/admin/claude-code/ask";

/// The longest path a `read` may carry, and the longest run identity a
/// `run` or a `stop` may: the row's own bounds.
const PATH_BOUND: usize = 4096;
const RUN_BOUND: usize = 64;

/// What the surface takes beside the store.
#[derive(Clone)]
pub struct Seams {
    pub policy: Policy,
    pub client: Client,
}

/// **The surface, where the switch is on**: `None` while `claude_code` is
/// off, so the server mounts nothing and dials nothing; on, the surface
/// over the two configured sockets. A switch on without both sockets is
/// the config's refusal.
pub fn routes_for(cfg: &ServerConfig, policy: Policy) -> anyhow::Result<Option<Router<Store>>> {
    let column = cfg.claude_code;
    Ok(cfg.drafts_sockets()?.map(|(claude, wire_test)| {
        let seams = Seams {
            policy,
            client: Client::new(claude, wire_test),
        };
        if column {
            routes(seams)
        } else {
            drafts_routes(seams)
        }
    }))
}

/// **The drafts' paths alone** (Spec 2.16, 6.3; the operator's ruling 2 of
/// 2026-12-12): a draft read, written and tested, and a draft saved as a
/// loop or an object, mounted wherever both sockets are named, so a person
/// works a draft by hand with Claude Code's column off. Each still takes
/// the ask core's admin gate and records.
pub fn drafts_routes(seams: Seams) -> Router<Store> {
    super::loop_draft::routes(seams.clone())
        .merge(super::loop_object::routes(seams.clone()))
        .merge(super::loop_hand::routes(seams))
        .layer(DefaultBodyLimit::max(service::REQUEST_BOUND))
}

/// **Whether the bar names Claude Code's pages**: on the pages themselves,
/// and on every page of a server that mounted them, which the binary marks
/// at its start ([`mark_mounted`]). A test's server never marks it, so the
/// bar of every other test's pages stands as it did.
pub(crate) fn shown(here: &str) -> bool {
    #[cfg(test)]
    if MOUNTED_HERE.get() {
        return true;
    }
    here == "claude-code" || MOUNTED.load(std::sync::atomic::Ordering::Relaxed)
}

static MOUNTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// A test's mark, its own thread's alone, so no other test's bar changes.
#[cfg(test)]
thread_local! {
    pub(crate) static MOUNTED_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The binary's mark that the switch is on and the pages are mounted.
pub fn mark_mounted() {
    MOUNTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn routes(seams: Seams) -> Router<Store> {
    super::claude_code_pages::routes(seams.clone())
        .merge(super::app_prompt::routes(seams.clone()))
        .merge(super::agent_path::routes(seams.clone()))
        .merge(super::claude_conversation::routes(seams.clone()))
        .merge(drafts_routes(seams.clone()))
        .route(
            ASK_PATH,
            post(
                move |State(store): State<Store>, headers: HeaderMap, body: Bytes| {
                    let seams = seams.clone();
                    async move { no_store(ask(store, &seams, headers, body).await) }
                },
            ),
        )
        .layer(DefaultBodyLimit::max(service::REQUEST_BOUND))
}

/// Every answer of this surface is kept by no cache.
fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// **What a send is told where the hooks hold the agent** (Spec 2.17).
pub const HOOKS_HOLD: &str = "The hooks hold this agent, so Claude Code's column sends nothing for it: an outside session works in its folder. An operator switches it back to the column on the admin's Claude Code page. Nothing was sent.";

fn bad(status: StatusCode, why: &'static str) -> Response {
    (status, why).into_response()
}

/// **The ask's row**, measured against the bounds section 2.16 names, or
/// the answer that it is out of them. A message past 64 KiB is refused
/// here, so the record holds every message whole.
fn row_of(ask: &ConsoleAsk) -> Result<AskRow, (StatusCode, &'static str)> {
    let mut row = AskRow {
        ask: ask.word(),
        ..AskRow::default()
    };
    match ask {
        ConsoleAsk::Claude(Ask::Send {
            message,
            context,
            agent,
            ..
        }) => {
            if agent
                .as_deref()
                .is_some_and(|agent| !crate::store::identity::is_agent_id(agent))
            {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "an agent is ag- and sixteen lowercase hex",
                ));
            }
            if message.len() > run::MESSAGE_BOUND {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, "a message is at most 64 KiB"));
            }
            let carried = carried(context);
            if carried > run::CONTEXT_BOUND {
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "the context is at most 1 MiB in all",
                ));
            }
            row.message = Some(message.clone());
            row.context_items = i32::try_from(context.len()).ok();
            row.context_bytes = i32::try_from(carried).ok();
        }
        ConsoleAsk::Claude(Ask::Run { run, .. } | Ask::Stop { run }) => {
            if run.len() > RUN_BOUND {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "a run's identity is cr- and sixteen lowercase hex",
                ));
            }
            row.run_id = Some(run.clone());
        }
        // **The prepared state is laid by the server alone**, before a
        // turn's send (Spec 6.4): a post naming it is refused before any
        // record.
        ConsoleAsk::Claude(Ask::LayState { .. }) => {
            return Err((
                StatusCode::BAD_REQUEST,
                "lay_state is the server's own ask, sent before a turn",
            ));
        }
        // **The hooks' asks of the service are the server's own** (Spec
        // 2.17): the door's listing and laying, and the path's switch, so a
        // post naming one is refused before any record.
        ConsoleAsk::Claude(
            Ask::List { .. }
            | Ask::LayReference { .. }
            | Ask::HooksOpen { .. }
            | Ask::HooksClose { .. }
            | Ask::HooksForceClose { .. },
        ) => {
            return Err((
                StatusCode::BAD_REQUEST,
                "the hooks' asks are the server's own, sent by the door and the path's switch",
            ));
        }
        // **A read and a test name the agent whose folder they act in**
        // (the Planner's round on #440, 2026-12-12).
        ConsoleAsk::Claude(Ask::Read { path, agent }) => {
            if path.len() > PATH_BOUND {
                return Err((StatusCode::BAD_REQUEST, "a path is at most 4096 bytes"));
            }
            if agent
                .as_deref()
                .is_some_and(|agent| !crate::store::identity::is_agent_id(agent))
            {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "an agent is ag- and sixteen lowercase hex",
                ));
            }
            row.path = Some(path.clone());
            row.agent_id = agent.clone();
        }
        // **A person's write** (Spec 2.16, 6.3): one file of a pair, its
        // text measured here so the record names its digest and size.
        ConsoleAsk::Claude(Ask::Write {
            agent,
            path,
            text,
            expected,
        }) => {
            if !crate::store::identity::is_agent_id(agent) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "an agent is ag- and sixteen lowercase hex",
                ));
            }
            if crate::claude::drafts::pair_file(path).is_none() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "a person writes <name>.py or test_<name>.py of a draft pair",
                ));
            }
            if crate::claude::drafts::Expected::parse(expected).is_none() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "expected is a SHA-256 in lowercase hex, or absent",
                ));
            }
            if text.len() > crate::claude::drafts::WRITE_BOUND {
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "a draft's file is written at most 256 KiB",
                ));
            }
            row.path = Some(path.clone());
            row.agent_id = Some(agent.clone());
            row.expected = Some(expected.clone());
            row.text_sha256 = Some(crate::claude::drafts::hex(&sha2::Sha256::digest(
                text.as_bytes(),
            )));
            row.text_bytes = i32::try_from(text.len()).ok();
        }
        ConsoleAsk::Claude(Ask::CredentialSet { kind, value }) => {
            let size = value.expose().len();
            if size > crate::claude::credential::VALUE_BOUND {
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "a credential is at most 8 KiB",
                ));
            }
            row.credential_kind = Some(match kind {
                Kind::ApiKey => "api_key",
                Kind::OauthToken => "oauth_token",
            });
            row.value_bytes = i32::try_from(size).ok();
        }
        ConsoleAsk::Test(TestAsk::Test { draft, agent }) => {
            if agent
                .as_deref()
                .is_some_and(|agent| !crate::store::identity::is_agent_id(agent))
            {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "an agent is ag- and sixteen lowercase hex",
                ));
            }
            if draft.len() > tester::NAME_BOUND {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "a draft's name is at most 64 bytes",
                ));
            }
            row.draft = Some(draft.clone());
            row.agent_id = agent.clone();
        }
        ConsoleAsk::Claude(
            Ask::Missing { .. }
            | Ask::Memory { .. }
            | Ask::CredentialCheck
            | Ask::CredentialClear
            | Ask::CredentialStatus,
        ) => {}
    }
    Ok(row)
}

/// **One ask posted as JSON**: parsed, then [`asked`], its answer drawn as
/// the service's answer line.
async fn ask(store: Store, seams: &Seams, headers: HeaderMap, body: Bytes) -> Response {
    let Ok(ask) = serde_json::from_slice::<ConsoleAsk>(&body) else {
        return bad(
            StatusCode::BAD_REQUEST,
            "an ask is one JSON object of section 2.16's vocabulary",
        );
    };
    drop(body);
    // **A person's write is the draft page's own ask** (Spec 2.16, 6.3),
    // taken there under the drawn step's check, never posted here.
    if matches!(ask, ConsoleAsk::Claude(Ask::Write { .. })) {
        return bad(
            StatusCode::BAD_REQUEST,
            "write is the draft page's own ask, sent from its form",
        );
    }
    asked(
        store,
        seams,
        &headers,
        ask,
        |answer| match serde_json::to_string(&answer) {
            Ok(json) => (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                json,
            )
                .into_response(),
            Err(e) => fault(e),
        },
    )
    .await
}

/// **One ask, end to end**, in the admin writes' order, the service's
/// answer drawn by `draw` once its outcome is written: the JSON route's
/// answer line, or a page's pane. Every other answer, a refusal before the
/// ask or a failure to have the service's, is this function's own.
pub(crate) async fn asked(
    store: Store,
    seams: &Seams,
    headers: &HeaderMap,
    ask: ConsoleAsk,
    draw: impl FnOnce(Answer) -> Response + Send + 'static,
) -> Response {
    asked_then(store, seams, headers, ask, move |_, _, answer| {
        Box::pin(async move { draw(answer) })
    })
    .await
}

/// **Where a send was asked from** (Spec 2.16, 6.4; migration `0070`):
/// the page whose composer posted it, and on the Prepare state page the
/// entry selected there, by its identity, which the send checks is one of
/// the agent's live entries.
#[derive(Debug, Clone, Default)]
pub(crate) struct AskedFrom {
    pub(crate) page: TurnPage,
    pub(crate) entry: Option<String>,
}

/// The refusal of an entry tie naming no live entry of the agent.
pub const NOT_AN_ENTRY: &str =
    "The entry the send is tied to is not one of this agent's live state entries.";

/// **The mark of an ask that the service did not answer**, and whether it was
/// sent, so a page that took a person's text draws it again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NoAnswer {
    pub(crate) sent: bool,
}

fn no_answer(sent: bool, said: String) -> Response {
    let mut answer = (StatusCode::BAD_GATEWAY, said).into_response();
    answer.extensions_mut().insert(NoAnswer { sent });
    answer
}

/// **[`asked`], its answer handed on**: the same order and records, and
/// then `then` with the session, the ask's identity and the service's
/// answer, so a write that follows the ask, a draft saved as a loop
/// (Spec 7.4), runs inside the ask's bounded step and can name it. A send
/// is asked from the Loop page.
pub(crate) async fn asked_then(
    store: Store,
    seams: &Seams,
    headers: &HeaderMap,
    ask: ConsoleAsk,
    then: impl FnOnce(
        Session,
        String,
        Answer,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response> + Send>>
    + Send
    + 'static,
) -> Response {
    asked_then_from(store, seams, headers, ask, AskedFrom::default(), then).await
}

/// **[`asked_then`], from a page named**: a send's turn records the page
/// it was asked from, and its facts name it and its selection.
pub(crate) async fn asked_then_from(
    store: Store,
    seams: &Seams,
    headers: &HeaderMap,
    ask: ConsoleAsk,
    from: AskedFrom,
    then: impl FnOnce(
        Session,
        String,
        Answer,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response> + Send>>
    + Send
    + 'static,
) -> Response {
    let mut ask = ask;
    let mut row = match row_of(&ask) {
        Ok(row) => row,
        Err((status, why)) => return bad(status, why),
    };
    // **The session is the server's** (Spec 2.16): a send names none of
    // its own; a turn's is the agent's conversation's, filled in below.
    if let ConsoleAsk::Claude(Ask::Send {
        session,
        continues,
        app_prompt,
        mode,
        ..
    }) = &mut ask
    {
        *session = None;
        *continues = false;
        // **The app prompt and the mode are the store's**, filled below: a
        // post names neither of its own.
        *app_prompt = None;
        *mode = crate::claude::config::Mode::App;
    }
    // The line the service reads is at most its request bound, newline
    // included.
    let line = serde_json::to_vec(&ask).map(|line| line.len() + 1);
    match line {
        Ok(bytes) if bytes <= service::REQUEST_BOUND => {
            row.line_bytes = i32::try_from(bytes).unwrap_or(i32::MAX);
        }
        _ => {
            return bad(
                StatusCode::PAYLOAD_TOO_LARGE,
                "an ask's line is at most 2 MiB",
            );
        }
    }
    let ask_id = draw_ask_id();
    let action = format!("claude-code {}", ask.word());
    let session = match writer(
        &store,
        &seams.policy,
        headers,
        Target::Ask(&ask_id),
        &action,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let (client, policy) = (seams.client.clone(), seams.policy.clone());
    // **Two bounded steps, and the wait for the agent between them** (#773):
    // what the ask is made of is read in the first, and the second records it
    // and sends it. The wait stands outside the bound of either, since another
    // send may hold the agent for longer, and a dropped request cuts neither
    // the steps nor the wait.
    let steps = async move {
        let reads = (store.clone(), ask_id.clone(), action.clone());
        let read = step_four_with(&policy, async move {
            let (store, ask_id, action) = reads;
            // **An ask of an agent takes a grant on it** (Spec 2.16), before
            // anything of the agent is read; the ask's row reads it again.
            let of = match granted(&store, &session, &ask, &ask_id, &action).await {
                Ok(of) => of,
                Err(answer) => return Err(answer),
            };
            // **A send naming an agent is a turn of its conversation**: the
            // conversation opened at its first turn, the send carrying its
            // latest session, begun or continued, before any record.
            let mut ask = ask;
            // **Every send carries the mode in use at its start and that mode's
            // app prompt in use then** (Spec 2.16), the console's switch,
            // whatever a post named, both read in one statement, so a switch or
            // an edit while the send waits never pairs one mode with another
            // moment's text. Read for a send alone: no other ask, `stop` among
            // them, waits for or fails on it.
            let start = match &ask {
                ConsoleAsk::Claude(Ask::Send { .. }) => match store.claude_send_start().await {
                    Ok(start) => Some(start),
                    Err(e) => return Err(fault(e)),
                },
                _ => None,
            };
            // The context parts the person's post holds: any past them are the
            // server's.
            let own = match &ask {
                ConsoleAsk::Claude(Ask::Send { context, .. }) => context.len(),
                _ => 0,
            };
            let mut turn = match &start {
                Some((mode, _)) => match turn_of(&store, &mut ask, *mode, &from).await {
                    Ok(turn) => turn,
                    Err(answer) => return Err(answer),
                },
                None => None,
            };
            // **Every send carries its mode's app prompt in use at its start**
            // (Spec 2.16): its text in the ask, never on the command line, and
            // its digest on the turn where the send is one. Measured with the
            // line below, so a text at its bound still fits the service's.
            if let (
                Some((mode, in_use)),
                ConsoleAsk::Claude(Ask::Send {
                    app_prompt,
                    mode: sent,
                    ..
                }),
            ) = (start, &mut ask)
            {
                if let Some((_, turn)) = &mut turn {
                    turn.app_prompt_sha256 = Some(in_use.sha256);
                }
                *app_prompt = Some(in_use.text);
                *sent = mode;
            }
            Ok((session, ask, of, own, turn))
        })
        .await;
        let (session, mut ask, of, own, mut turn) = match read {
            Ok(read) => read,
            Err(answer) => return answer,
        };
        // **The agent is reserved before the send is recorded, and until it is
        // answered** (CodeRabbit on #416, #773), so another turn's laying never
        // lands between this one's laying and its send: once the send is
        // answered its run is the service's current one, and a later laying is
        // refused `busy` until it ends. What the send carries stands from here,
        // so its row holds the size of the line that is sent, and a send that
        // waits here has no record yet.
        let held = match (&turn, &ask) {
            (
                Some(_),
                ConsoleAsk::Claude(Ask::Send {
                    agent: Some(agent), ..
                }),
            ) => Some(reserved(agent).lock_owned().await),
            _ => None,
        };
        step_four(&policy, async move {
            // **The path is read again under the reservation** (Spec 2.17; the
            // Planner's round 1 on #507): the path's switch holds the same
            // reservation over its whole act, so no switch to the hooks lands
            // between this read and the run's start, and once the run is
            // answered `hooks_open` is refused `busy` until it ends.
            if held.is_some()
                && let Some((id, _)) = &turn
            {
                match store.agent_path(id).await {
                    Ok(path) if path.path == crate::store::hooks::Path::Hooks => {
                        return bad(StatusCode::CONFLICT, HOOKS_HOLD);
                    }
                    Ok(_) => {}
                    Err(e) => return fault(e),
                }
            }
            // **A turn that resumes a session reads it again under the
            // reservation** (#366): another send may have run a turn since the
            // first read, in this session or in one opened after it, and this
            // one resumes or opens by what stands now, so it never commits to a
            // session a later one superseded.
            if held.is_some()
                && let Some((id, turn)) = &mut turn
                && turn.opens.is_none()
                && let ConsoleAsk::Claude(Ask::Send {
                    session, continues, ..
                }) = &mut ask
            {
                match store.claude_conversation(id).await {
                    Ok(Some(now)) => {
                        (turn.ordinal, turn.opens) = session_of(&now, turn.mode, session, continues);
                    }
                    Ok(None) => return bad(StatusCode::NOT_FOUND, NO_SUCH_AGENT),
                    Err(e) => return fault(e),
                }
            }
            fit_line(&mut ask, own);
            if let Some(bytes) = serde_json::to_vec(&ask)
                .ok()
                .map(|line| line.len() + 1)
                .filter(|bytes| *bytes <= service::REQUEST_BOUND)
            {
                row.line_bytes = i32::try_from(bytes).unwrap_or(i32::MAX);
            } else {
                return bad(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "an ask's line is at most 2 MiB",
                );
            }
            let first = match first_of(&store, &session, Target::Ask(&ask_id), &action).await {
                Ok(first) => first,
                Err(answer) => return answer,
            };
            match store
                .claude_ask_row(
                    &session.person_id,
                    session.session_id,
                    &first,
                    &ask_id,
                    &row,
                    of.as_ref(),
                )
                .await
            {
                Ok(Ok(())) => {}
                Ok(Err(refusal)) => {
                    failed(&store, &first).await;
                    return refused(&refusal);
                }
                Err(e) => {
                    failed(&store, &first).await;
                    return fault(e);
                }
            }
            // **A turn's agent's prepared state is laid before its send**
            // (Spec 6.4): every live entry's file under `state/`, and a turn
            // whose laying is refused is not sent.
            if turn.is_some()
                && let ConsoleAsk::Claude(Ask::Send {
                    agent: Some(agent), ..
                }) = &ask
                && let Err(why) = lay_state(&store, &client, agent).await
            {
                failed(&store, &first).await;
                return (StatusCode::BAD_GATEWAY, why).into_response();
            }
            let answered = client.ask(&ask).await;
            drop(held);
            drop(ask);
            let answer = match answered {
                Ok(answer) => answer,
                Err(unanswered) if unanswered.sent() => {
                    tracing::error!(
                        %action,
                        "an ask to Claude Code's services was sent and had no answer, its outcome unknown and {first} left with none: {unanswered}"
                    );
                    let said = format!("{unanswered}; whether the service acted on the ask is unknown");
                    return no_answer(true, said);
                }
                Err(unanswered) => {
                    tracing::warn!(%action, "an ask to Claude Code's services was not sent: {unanswered}");
                    failed(&store, &first).await;
                    return no_answer(false, unanswered.to_string());
                }
            };
            let run = match &answer {
                // **A run not of its shape is no readable answer**: the service
                // may have started a run, so, as for an ask sent and given no
                // readable answer, no outcome is written.
                Answer::Sent { run, .. } if !is_run_id(run) => {
                    tracing::error!(
                        %action,
                        "Claude Code's service answered a send with a run not of its shape, its outcome unknown and {first} left with none"
                    );
                    return (
                        StatusCode::BAD_GATEWAY,
                        "the service answered a run not of its shape; whether it acted on the ask is unknown",
                    )
                        .into_response();
                }
                Answer::Sent { run, .. } => Some(run.as_str()),
                _ => None,
            };
            // **What the run knew lands on its turn** (Spec 2.16, migrations
            // `0055` and `0058`), where it decodes, is of its shape and is of
            // the mode the turn was sent in; otherwise the turn records none and
            // says it was not readable, and the run stands.
            if let (Answer::Sent { provenance, .. }, Some((_, turn))) = (&answer, &mut turn) {
                (turn.provenance, turn.provenance_unreadable) = match provenance {
                    Some(ProvenanceAnswer::Read(p)) if p.checked() && p.mode == turn.mode => {
                        (Some(p.clone()), false)
                    }
                    Some(_) => {
                        tracing::warn!(
                            %action,
                            "weaver-claude's provenance was not readable, not of its shape or not of its mode, so the turn records none"
                        );
                        (None, true)
                    }
                    None => (None, false),
                };
            }
            // **A person's write lands with its outcome** (migration `0071`):
            // the file's digest as the service answered it, kept only where it
            // is the digest of the text the server sent at the path it sent, so
            // the record never names bytes or a file the person did not write.
            let written = match (&answer, &row) {
                (
                    Answer::Written {
                        path,
                        sha256,
                        previous,
                        ..
                    },
                    AskRow {
                        agent_id: Some(agent_id),
                        path: Some(sent_path),
                        text_sha256: Some(sent),
                        text_bytes: Some(bytes),
                        ..
                    },
                ) if sha256 == sent
                    && path == sent_path
                    && previous
                        .as_deref()
                        .is_none_or(crate::claude::asks::is_sha256) =>
                {
                    Some(crate::store::claude::DraftWritten {
                        agent_id: agent_id.clone(),
                        path: path.clone(),
                        sha256: sha256.clone(),
                        previous: previous.clone(),
                        bytes: *bytes,
                    })
                }
                (Answer::Written { .. }, _) => {
                    tracing::warn!(
                        %action,
                        "weaver-claude answered a write with a digest or a path not of what was sent, so no person's save is recorded against the file"
                    );
                    None
                }
                _ => None,
            };
            if let Answer::Refused { word, .. } = &answer {
                failed(&store, &first).await;
                // **A session Claude Code lost**: the conversation's next one
                // is opened, so the next turn begins it; the transcript stands.
                if let (Some((agent, turn)), "session_lost") = (&turn, word.as_str())
                    && let Err(e) = store
                        .claude_session_lost(agent, &turn.conversation_id, turn.ordinal, turn.mode)
                        .await
                {
                    // **No next session is promised that was not opened**: the
                    // send was refused, and the next send meets the loss again.
                    tracing::error!(
                        "the next session of {agent}'s conversation was not opened: {e:#}"
                    );
                    return (StatusCode::SERVICE_UNAVAILABLE, NEXT_NOT_OPENED).into_response();
                }
            } else if let Err(e) = store
                .claude_ask_answered(
                    &first,
                    &ask_id,
                    &session.person_id,
                    run,
                    turn.as_ref().map(|(_, turn)| turn),
                    written.as_ref(),
                )
                .await
                .map(|follow| {
                    // **The server follows the turn** to its run's end.
                    if let (Some(follow), Some(run), Some((agent, turn))) = (follow, run, &turn) {
                        crate::claude::follow::spawn(
                            store.clone(),
                            client.clone(),
                            OpenTurn {
                                turn_id: turn.turn_id.clone(),
                                agent: agent.as_str().to_owned(),
                                run_id: run.to_owned(),
                                follow_record: follow,
                                events: 0,
                            },
                            crate::claude::follow::FOLLOW_EVERY,
                        );
                    }
                })
            {
                // **An ask the service answered is never `failed`**: it acted,
                // a run started or a credential set among its acts, so where
                // its record cannot be written the outcome is left unwritten,
                // the first record standing alone as an unknown one does, and
                // the answer says the service acted. A commit whose answer was
                // lost is said to be unknown, since it may have landed
                // (`store::commit`).
                let acted = match run {
                    Some(run) => format!("the service acknowledged the ask as the run {run}"),
                    None => "the service answered the ask".to_owned(),
                };
                let recorded = if e.is::<crate::store::commit::OutcomeUnknown>() {
                    "whether the server recorded it is unknown"
                } else {
                    "the server could not record it"
                };
                tracing::error!(%action, "{acted} ({first}), and {recorded}: {e:#}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("{acted}, and {recorded}"),
                )
                    .into_response();
            }
            then(session, ask_id, answer).await
        })
        .await
    };
    match tokio::spawn(steps).await {
        Ok(answer) => answer,
        Err(e) => fault(anyhow::Error::new(e)),
    }
}

/// **The agent an ask is of, once the person holds a live grant on it**
/// (Spec 2.16): the one it names, or the one whose turn the run it reads
/// is. A person with no grant on it is answered as for an unknown agent,
/// with one refusal record. `None` for an ask that is of no agent, and for
/// a `stop`, which reads nothing of the agent's and ends the one run that
/// every other ask waits for.
async fn granted(
    store: &Store,
    session: &Session,
    ask: &ConsoleAsk,
    ask_id: &str,
    action: &str,
) -> Result<Option<AgentId>, Response> {
    let of = match (ask.agent(), ask) {
        (Some(agent), _) => Some(agent.parse::<AgentId>().map_err(|_| {
            bad(
                StatusCode::BAD_REQUEST,
                "an agent is ag- and sixteen lowercase hex",
            )
        })?),
        (None, ConsoleAsk::Claude(Ask::Run { run, .. })) => {
            store.claude_agent_of_run(run).await.map_err(fault)?
        }
        (None, _) => None,
    };
    let Some(of) = of else {
        return Ok(None);
    };
    let roles = store
        .roles_on(&session.person_id, &of)
        .await
        .map_err(fault)?;
    if !roles.is_empty() {
        return Ok(Some(of));
    }
    // One that is not in the register is unknown to everybody: no record.
    if store.agent(&of).await.map_err(fault)?.is_none() {
        return Err(bad(StatusCode::NOT_FOUND, NO_SUCH_AGENT));
    }
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    match store
        .audit_refusal(
            principal,
            Target::Ask(ask_id),
            action,
            "no grant on the agent",
        )
        .await
    {
        Ok(_) => Err(bad(StatusCode::NOT_FOUND, NO_SUCH_AGENT)),
        Err(e) => Err(fault(e.context("the refusal could not be recorded"))),
    }
}

/// What an ask of an agent answers where the register holds no such agent,
/// and where the person holds no grant on it.
pub(crate) const NO_SUCH_AGENT: &str = "no agent of that identity";

/// **The turn a send naming an agent is**, its conversation opened at its
/// first, and the send given the conversation's latest session: begun
/// where no turn has run in it, continued where one has in `mode`, and the
/// next begun where the latest ran in the other mode (Spec 2.16), so a run
/// never carries the other mode's context. `None` for any other ask; an
/// agent not in the register answers 404.
async fn turn_of(
    store: &Store,
    ask: &mut ConsoleAsk,
    mode: crate::claude::config::Mode,
    from: &AskedFrom,
) -> Result<Option<(AgentId, TurnRow)>, Response> {
    let ConsoleAsk::Claude(Ask::Send {
        agent: Some(agent),
        session,
        continues,
        context,
        ..
    }) = ask
    else {
        return Ok(None);
    };
    let Ok(id) = agent.parse::<AgentId>() else {
        return Err(bad(
            StatusCode::BAD_REQUEST,
            "an agent is ag- and sixteen lowercase hex",
        ));
    };
    let conversation = match store.claude_conversation(&id).await {
        Ok(Some(conversation)) => conversation,
        Ok(None) => return Err(bad(StatusCode::NOT_FOUND, NO_SUCH_AGENT)),
        Err(e) => return Err(fault(e)),
    };
    // **Under the hooks, the column sends nothing for the agent** (Spec
    // 2.17): one path holds an agent, and an outside session holds this
    // one, so no run meets it.
    match store.agent_path(&id).await {
        Ok(held) if held.path == crate::store::hooks::Path::Hooks => {
            return Err(bad(StatusCode::CONFLICT, HOOKS_HOLD));
        }
        Ok(_) => {}
        Err(e) => return Err(fault(e)),
    }
    let (ordinal, opens) = session_of(&conversation, mode, session, continues);
    // **A turn waits for the last turn's tests**: one sent while a draft
    // pair the last turn wrote awaits its test would run without its
    // result and could rewrite the files before they are tested.
    let awaited = store
        .claude_tests_awaited(
            &conversation.conversation_id,
            super::claude_conversation::TESTS_AWAITED,
        )
        .await
        .map_err(fault)?;
    if let Some(awaited) = awaited {
        return Err((StatusCode::CONFLICT, tests_running(&awaited)).into_response());
    }
    // **The tests after the last turn ride with this one** (child 5d), each
    // a named text after the person's own context, within the room the
    // person's context leaves in the run's bound, the last cut to its tail.
    let tests = store
        .claude_last_tests(&conversation.conversation_id)
        .await
        .map_err(fault)?;
    // **The agent's facts ride with every turn**, after the person's own
    // context and before the tests, filled from the store (Spec 2.16):
    // the app prompt says what never changes, this what the agent is now.
    // They take the room the person's context leaves, cut to it, and are
    // left out where it is under their floor.
    // **The entry selected on the Prepare state page**, one of the agent's
    // live entries, named by its key in the facts and on the turn's chip.
    let entry = match &from.entry {
        Some(entry_id) => {
            let entries = store.state_entries(&id).await.map_err(fault)?;
            match entries.into_iter().find(|e| &e.entry_id == entry_id) {
                Some(e) => Some(e.key),
                None => return Err(bad(StatusCode::BAD_REQUEST, NOT_AN_ENTRY)),
            }
        }
        None => None,
    };
    let room = run::CONTEXT_BOUND.saturating_sub(carried(context));
    let asked = super::claude_context::Asked {
        page: from.page,
        entry: entry.as_deref(),
    };
    if let Some(facts) = super::claude_context::agent_context(store, &id, asked, room)
        .await
        .map_err(fault)?
    {
        context.push(facts);
    }
    carry(context, tests.iter().map(test_context).collect());
    Ok(Some((
        id,
        TurnRow {
            turn_id: draw_turn_id(),
            conversation_id: conversation.conversation_id,
            ordinal,
            chip: entry,
            app_prompt_sha256: None,
            mode,
            opens,
            provenance: None,
            provenance_unreadable: false,
            page: from.page,
        },
    )))
}

/// **The session a send in `mode` runs in, set on its ask**: its ordinal,
/// and the UUID it opens where it opens one. **A send resumes the latest
/// session only in that session's mode** (Spec 2.16): where the session is
/// of another mode, or of none known, a fresh one is drawn and opened in the
/// commit of the turn that runs in it, so a send the service refuses opens
/// none; the transcript stands.
fn session_of(
    conversation: &Conversation,
    mode: crate::claude::config::Mode,
    session: &mut Option<String>,
    continues: &mut bool,
) -> (i32, Option<String>) {
    match conversation.mode {
        Some(recorded) if recorded == mode => {
            session.clone_from(&conversation.session);
            *continues = conversation.continues;
            (conversation.ordinal, None)
        }
        _ => {
            let fresh = crate::store::claude_conversation::draw_session();
            *session = Some(fresh.clone());
            *continues = false;
            (conversation.ordinal + 1, Some(fresh))
        }
    }
}

/// **A session lost whose next could not be opened**: the send refused.
pub const NEXT_NOT_OPENED: &str = "Claude Code no longer holds this conversation's session, and the next one could not be opened. The message was not sent; send it again.";

/// **A turn refused while the last turn's tests are awaited**: why, and
/// when sending opens again (the Planner's condition of 2026-12-05), so a
/// test that hangs is never a send closed without a reason.
pub const TESTS_RUNNING: &str = "A test of the last turn is still running";

/// **A turn refused while the last turn has no end**: its run in flight,
/// or ended and its end not yet written.
pub const TURN_NOT_ENDED: &str = "The last turn has not ended";

/// The 409's words: what is awaited and when sending opens.
pub fn tests_running(awaited: &Awaited) -> String {
    match awaited {
        Awaited::Unended { until } => format!(
            "{TURN_NOT_ENDED}: its run is in flight, or its end is being written. Sending opens again once its end and its tests are drawn above, and at the latest at {}, the run's bound and 15 minutes after that turn began.",
            until.format("%H:%M:%S UTC")
        ),
        Awaited::Tests { awaited, until } => {
            let tests = if *awaited == 1 {
                "1 draft awaits its test".to_owned()
            } else {
                format!("{awaited} drafts await their tests")
            };
            format!(
                "{TESTS_RUNNING} ({tests}). Sending opens again once its results are drawn above, so they ride with the message, and at the latest at {}, 15 minutes after that turn ended.",
                until.format("%H:%M:%S UTC")
            )
        }
    }
}

/// **The tests a turn carries, within the room left**: each appended to
/// `context` where it fits in the run's bound beside what is there, the
/// first that does not cut to its tail where 64 bytes of it fit, and none
/// after it.
pub fn carry(context: &mut Vec<Context>, tests: Vec<Context>) {
    let mut room = run::CONTEXT_BOUND.saturating_sub(carried(context));
    for test in tests {
        let Context::Text { name, text } = test else {
            continue;
        };
        let need = name.len() + text.len();
        if need <= room {
            room -= need;
            context.push(Context::Text { name, text });
        } else {
            if room >= name.len() + 64 {
                let text =
                    crate::store::claude_conversation::tail(&text, room - name.len()).to_owned();
                context.push(Context::Text { name, text });
            }
            break;
        }
    }
}

/// **The server's parts of a send's context, cut to the request line as it
/// is encoded** (#365): the line is JSON, where one byte may take six, so
/// the raw room they were fitted to says nothing of it. The parts past
/// `own`, the person's, are cut from the last until the line fits: the
/// agent's facts keep their head and a test its tail, and a part left under
/// its floor goes. Each raw byte cut is at least one byte of the line.
fn fit_line(ask: &mut ConsoleAsk, own: usize) {
    use super::claude_context::{AGENT_FLOOR, AGENT_TEXT, bounded};
    loop {
        let Ok(line) = serde_json::to_vec(ask) else {
            return;
        };
        let over = (line.len() + 1).saturating_sub(service::REQUEST_BOUND);
        let ConsoleAsk::Claude(Ask::Send { context, .. }) = ask else {
            return;
        };
        if over == 0 || context.len() <= own {
            return;
        }
        let Some(Context::Text { name, text }) = context.pop() else {
            return;
        };
        // Eight more, for the facts' line that says they were cut.
        let keep = text.len().saturating_sub(over + 8);
        let text = if name == AGENT_TEXT {
            (keep >= AGENT_FLOOR).then(|| bounded(text, keep))
        } else {
            (keep >= 64).then(|| crate::store::claude_conversation::tail(&text, keep).to_owned())
        };
        if let Some(text) = text {
            context.push(Context::Text { name, text });
        }
    }
}

/// **The context's bytes as the send's bound counts them**: a text by its
/// name and its text, a file by its path (its bytes are the service's to
/// count).
pub fn carried(context: &[Context]) -> usize {
    context
        .iter()
        .map(|c| match c {
            Context::File(path) => path.len(),
            Context::Text { name, text } => name.len() + text.len(),
        })
        .sum()
}

/// The most of a test's output a next turn carries, its tail.
pub const TEST_CONTEXT_OUTPUT: usize = 8 << 10;

/// **A test after the last turn as the next turn's context**: a text named
/// for its draft, its end and the tail of its output, or why it did not
/// run.
pub fn test_context(test: &crate::store::claude_conversation::TestRow) -> Context {
    let head = match (test.state.as_str(), test.exit) {
        ("refused" | "unanswered", _) => format!("{}: {}", test.state, test.said),
        (state, Some(exit)) => format!("{state}, exit {exit}, in {} ms", test.millis),
        (state, None) => format!("{state}, in {} ms", test.millis),
    };
    let output = crate::store::claude_conversation::tail(&test.output, TEST_CONTEXT_OUTPUT);
    Context::Text {
        name: format!("the test of {} after the last turn", test.draft),
        text: if output.is_empty() {
            head
        } else {
            format!("{head}\n{output}")
        },
    }
}

/// The ask's `failed` outcome, its failure to be written logged.
/// **The agent's prepared state laid for a turn** (Spec 6.4; the Planner's
/// answer of 2026-12-11): each live entry with its head, in the order first
/// declared, sent as `lay_state` asks that each name every live entry
/// (`claude::laying`); the first that is not answered as laid says why the
/// turn is not sent. No value enters the sentence or a log line.
/// **The agent's reservation from a turn's laying to its send's answer**,
/// one per agent the server has sent a turn to, kept for the process's
/// life: the register bounds them. The path's switch holds it over its
/// whole act (Spec 2.17), so a switch and a send never interleave.
pub(crate) fn reserved(agent: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static HELD: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::LazyLock::new(Default::default);
    HELD.lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(agent.to_owned())
        .or_default()
        .clone()
}

/// **A switch waiting for an agent's reservation, counted** (the Planner's
/// review of #509): taken before the switch queues on the lock and given
/// back once it holds it, or where its step is dropped while it waits. A
/// hooks act that gets the lock while a switch waits lets it go at once,
/// so the person's switch comes next.
pub(crate) struct SwitchWaits(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl SwitchWaits {
    pub(crate) fn begin(agent: &str) -> SwitchWaits {
        let count = waiting(agent);
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        SwitchWaits(count)
    }
}

impl Drop for SwitchWaits {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Whether a switch of `agent`'s path is waiting for its reservation.
pub(crate) fn a_switch_waits(agent: &str) -> bool {
    waiting(agent).load(std::sync::atomic::Ordering::SeqCst) > 0
}

/// The count of switches waiting on `agent`, kept as [`reserved`] keeps
/// its lock.
fn waiting(agent: &str) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    static WAITING: std::sync::LazyLock<
        std::sync::Mutex<
            std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicUsize>>,
        >,
    > = std::sync::LazyLock::new(Default::default);
    WAITING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(agent.to_owned())
        .or_default()
        .clone()
}

pub(crate) async fn lay_state(store: &Store, client: &Client, agent: &str) -> Result<(), String> {
    use crate::claude::asks::StateFile;
    use crate::claude::laying::{asks, file_text};
    let not_read = |e: anyhow::Error| {
        tracing::error!("the prepared state of {agent} was not read for a turn: {e:#}");
        "the agent's prepared state could not be read, so the turn was not sent".to_owned()
    };
    let id: AgentId = agent.parse().map_err(|e| not_read(anyhow::Error::msg(e)))?;
    let entries = store.state_entries(&id).await.map_err(not_read)?;
    let mut live = Vec::with_capacity(entries.len());
    let mut files = Vec::with_capacity(entries.len());
    for entry in &entries {
        let head = store
            .state_draft_head(&entry.entry_id)
            .await
            .map_err(not_read)?;
        live.push(entry.entry_id.clone());
        files.push(StateFile {
            entry: entry.entry_id.clone(),
            text: file_text(
                &entry.entry_id,
                &entry.key,
                &entry.sentence,
                entry.shape.word(),
                head.as_ref().map_or(0, |h| h.version),
                head.as_ref().map(|h| h.value.as_str()),
            ),
        });
    }
    for ask in asks(agent, &live, files) {
        let why = match client.ask(&ConsoleAsk::Claude(ask)).await {
            Ok(Answer::Laid { .. }) => continue,
            Ok(Answer::Refused { word, message }) => format!("{word}: {message}"),
            Ok(_) => "the service answered with another kind of answer".to_owned(),
            Err(unanswered) => unanswered.to_string(),
        };
        tracing::warn!("the prepared state of {agent} was not laid for a turn: {why}");
        return Err(format!(
            "the agent's prepared state was not laid for the turn ({why}), so the turn was not sent"
        ));
    }
    Ok(())
}

async fn failed(store: &Store, first: &str) {
    if let Err(e) = store.audit_outcome(first, false).await {
        tracing::error!("the outcome record of {first} was not written: {e:#}");
    }
}
