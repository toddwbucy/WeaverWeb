//! conforms: web-an-admins-write-to-a-person-is-checked-in-its-transaction
//! conforms: web-an-admin-write-runs-from-its-first-record-to-its-outcome-in-a-task-the-request-cannot-cancel
//! conforms: web-an-admin-writes-step-four-is-bounded-from-its-place-until-its-commit-is-sent-never-sends-one-past-it-and-runs-to-its-end-once-it-has
//! conforms: web-the-retired-screens-answer-not-found
//!
//! **An admin's writes to persons** (Spec 2.13; act 11, PR 5a): the page
//! that lists every person, and enrolling, issuing a token, disabling,
//! enabling and renaming, each under a session whose person holds a live
//! admin grant. A plain shell, per the operator's ruling of 2026-10-09 that
//! the backend is finished before any presentation.
//!
//! **Each write is audited with the admin as principal by `session`**, its
//! first record before the write and its outcome after, and lands in one
//! identity transaction that re-checks the authority first
//! (`store::admin`). **A session without the grant is refused at the page
//! and at every write**, a write's refusal being one record carrying it, as
//! a verb refused at the first gate is. **An admin never writes their own
//! row** (Spec 2.13: never their own name or state), refused before any
//! record. **A token is shown once**, in the answer to the write that
//! issued it, under `Cache-Control: no-store`, and never in a URL or a log.
//!
//! **Every admin write, here and in `surfaces::grants`, takes one order**
//! (Spec 2.13): (1) every submitted identity parsed to its shape, a
//! malformed one refused with no record; (2) the first gate, a session
//! without a live admin grant refused with one record **before any
//! reference is looked up**, so a non-admin learns nothing of which
//! persons, agents, grants or roles exist, a known reference and an unknown
//! one answering alike; (3) every reference resolved for the admin by the
//! store, an unknown one not found and recorded nowhere; (4) the audited
//! write, whose transaction re-checks authority and standing under the
//! exclusion.

use askama::Template;
use axum::Router;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::fault::Fault;
use crate::store::Store;
use crate::store::admin::{Listed, Refusal};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::{IssuedToken, is_person_id};
use crate::surfaces::gate::{self, Policy, Session};
use crate::surfaces::record::NoSession;

/// The answer to a session whose person holds no live admin grant.
pub(crate) const NOT_AN_ADMIN: &str =
    "this is an admin's page, and this session's person holds no admin grant";

/// The answer to a submitted person that is not a person's identity.
const MALFORMED_PERSON: &str =
    "the person asked for is not a person's identity: `pe-` and sixteen lowercase hex";

/// The answer to an admin's write to their own row.
const OWN_ROW: &str = "an admin never writes their own row; another admin, or the host, does";

/// The admin's surface, taking the session's policy and the configured
/// lifetime of an enrollment token as its own arguments.
pub fn routes(policy: Policy, token_hours: u32) -> Router<Store> {
    let seams = Seams {
        policy,
        token_hours,
    };
    macro_rules! seamed {
        ($handler:ident, $ask:ty) => {{
            let seams = seams.clone();
            move |State(store): State<Store>, headers: HeaderMap, Form(ask): Form<$ask>| {
                let seams = seams.clone();
                async move { $handler(store, &seams, headers, ask).await }
            }
        }};
    }
    let page_seams = seams.clone();
    Router::new()
        .route(
            "/admin/persons",
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = page_seams.clone();
                async move { page(store, &seams, headers).await }
            }),
        )
        .route("/admin/persons/enroll", post(seamed!(enroll, EnrollAsk)))
        .route("/admin/persons/token", post(seamed!(token, PersonAsk)))
        .route("/admin/persons/disable", post(seamed!(disable, VersionAsk)))
        .route("/admin/persons/enable", post(seamed!(enable, VersionAsk)))
        .route("/admin/persons/rename", post(seamed!(rename, RenameAsk)))
        .merge(crate::surfaces::grants::routes(seams.policy.clone()))
        .merge(crate::surfaces::programs::routes(seams.policy))
}

#[derive(Clone)]
struct Seams {
    policy: Policy,
    token_hours: u32,
}

pub(crate) fn fault(e: impl Into<anyhow::Error>) -> Response {
    Fault::from(e.into()).into_response()
}

/// A refused write's answer, in words the admin can act on.
pub(crate) fn refused(refusal: &Refusal) -> Response {
    let status = match refusal {
        Refusal::AuthorityGone | Refusal::OwnGrant | Refusal::HoldsRole | Refusal::Fixed => {
            StatusCode::FORBIDDEN
        }
        Refusal::NoSuchPerson
        | Refusal::NoSuchGrant
        | Refusal::NoSuchRole
        | Refusal::NoSuchAgent
        | Refusal::NoSuchDeclaration
        | Refusal::NotConnected
        | Refusal::NoSuchSetup
        | Refusal::NoSuchModel
        | Refusal::NoSuchChoice
        | Refusal::NoSuchAppPrompt => StatusCode::NOT_FOUND,
        Refusal::Name(_) | Refusal::Scope(_) | Refusal::Vocabulary(_) => StatusCode::BAD_REQUEST,
        Refusal::Stale
        | Refusal::Taken(_)
        | Refusal::HoldsPasskey
        | Refusal::Disabled
        | Refusal::SignsInByToken
        | Refusal::LastAdmin
        | Refusal::Already
        | Refusal::AppPromptUnchanged
        | Refusal::ModeUnchanged
        | Refusal::Held
        | Refusal::Revoked
        | Refusal::Authority(_)
        | Refusal::Retired
        | Refusal::PlaneRevoked
        | Refusal::NotEnrolled
        | Refusal::NotHead
        | Refusal::NameHeld(_)
        | Refusal::NameChanged(_)
        | Refusal::SealDoesNotOpen
        | Refusal::QueueFull(_)
        | Refusal::PullNotRunning(_)
        | Refusal::SetupNameHeld(_)
        | Refusal::SetupNameHeldUnpaired(_)
        | Refusal::Unpickable(_)
        | Refusal::SetupConfirmed
        | Refusal::Unplaceable(_)
        | Refusal::Unconfirmable(_)
        | Refusal::NoAdapterPicked
        | Refusal::SetupUnpaired
        | Refusal::TransferNotOffered(_)
        | Refusal::TransferRunning
        | Refusal::TransferNotAsked(_)
        | Refusal::TransferFailed(_) => StatusCode::CONFLICT,
        Refusal::AdminLinkDown => StatusCode::SERVICE_UNAVAILABLE,
        Refusal::TokenRefused => StatusCode::UNPROCESSABLE_ENTITY,
        Refusal::HandoverFull | Refusal::NoSealKey => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, refusal.to_string()).into_response()
}

/// The session a request carries, its person holding a live admin grant,
/// or the answer that it does not. A refusal for want of the grant is not
/// recorded here; a write records its own.
pub(crate) async fn admin_session(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
) -> Result<Result<Session, Session>, Response> {
    let session = match gate::session(store, policy, headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return Err(NoSession.into_response()),
        Err(e) => return Err(fault(e)),
    };
    match store.is_admin(&session.person_id).await {
        Ok(true) => Ok(Ok(session)),
        Ok(false) => Ok(Err(session)),
        Err(e) => Err(fault(e)),
    }
}

/// **A write's admin, or the write's answer**: no session answers 401; a
/// session whose person holds no live admin grant is refused, one audit
/// record carrying the refusal, a refusal whose record cannot be written
/// answering as the server's failure.
pub(crate) async fn writer(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    target: Target<'_>,
    action: &str,
) -> Result<Session, Response> {
    writer_saying(store, policy, headers, target, action, NOT_AN_ADMIN).await
}

/// **[`writer`], its refusal of a person holding no admin grant in a text
/// of the write's own** (the force-close's, Spec 2.17), the record the same.
pub(crate) async fn writer_saying(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    target: Target<'_>,
    action: &str,
    not_an_admin: &'static str,
) -> Result<Session, Response> {
    match admin_session(store, policy, headers).await? {
        Ok(session) => Ok(session),
        Err(session) => {
            let principal = Principal::Person {
                person_id: &session.person_id,
                method: PersonMethod::Session,
            };
            match store
                .audit_refusal(principal, target, action, "not an admin")
                .await
            {
                Ok(_) => Err((StatusCode::FORBIDDEN, not_an_admin).into_response()),
                Err(e) => {
                    tracing::error!("a refusal of {action} was not recorded: {e:#}");
                    Err(fault(e))
                }
            }
        }
    }
}

/// **Step three of an admin's write: a person reference resolved by the
/// store** for the admin, after the first gate and before any record of
/// the write: an unknown person is not found and recorded nowhere. The
/// write's transaction re-checks the person's standing under the
/// exclusion, since this read comes before the lock.
pub(crate) async fn resolve_person(store: &Store, person: &str) -> Result<(), Response> {
    match store.person(person).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(refused(&Refusal::NoSuchPerson)),
        Err(e) => Err(fault(e)),
    }
}

/// **The first record of an admin's write**, before it acts, an act
/// whose first record cannot be written not acting. Its `ok` outcome is
/// written by the write itself, in its own transaction (`store::commit`).
pub(crate) async fn first_of(
    store: &Store,
    session: &Session,
    target: Target<'_>,
    action: &str,
) -> Result<String, Response> {
    #[cfg(test)]
    hold_after_the_admin_read(&session.person_id).await;
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    store
        .audit_first(principal, target, action)
        .await
        .map_err(fault)
}

/// **A write that did not land, its `failed` outcome written after it**:
/// one that landed wrote its `ok` outcome in its own transaction, and a
/// write rolled back took nothing with it, so the one-outcome index holds.
pub(crate) async fn settled<T>(
    store: &Store,
    first: &str,
    written: &anyhow::Result<Result<T, Refusal>>,
) {
    if matches!(written, Ok(Ok(_))) {
        return;
    }
    // **An unknown outcome is left unwritten**, so a later read of the
    // audit can still settle the act (`store::commit`).
    if matches!(written, Err(e) if e.is::<crate::store::commit::OutcomeUnknown>()) {
        return;
    }
    if let Err(e) = store.audit_outcome(first, false).await {
        tracing::error!("the outcome record of {first} was not written: {e:#}");
    }
}

/// **Step four of an admin's write, in a task a dropped request cannot
/// cut** (Spec 2.13, #150): its first record, the write and its outcome,
/// for a register or a rotation the hand-over, and for a pull's cancel the
/// puller's signal, as an entry's continuation runs (Spec 8.2). The request
/// awaits what the task answers. The refusals of steps one to three stay in
/// the request's own future, where a dropped request loses at most one
/// refusal record and no act. A person's own writes to their passkeys and
/// sessions, and an alert's acknowledgement, run through it too.
///
/// **Step four is bounded from its place until its COMMIT is sent** by the
/// policy's `write_bound`, the silence bound, under
/// [`crate::deadline::until_commit`], which never polls the step at or past
/// its deadline while its COMMIT has not gone out: a step still short of it
/// there is dropped where it stands, its transaction never committed, and
/// the request is answered that the write was not made, which is then
/// true. A dropped request's write can then land at most one bound after
/// its place, its COMMIT's flight aside, never after a retry made later
/// than that. No outcome is sent past the deadline, so its first record
/// stands with none, as a crash leaves one, save a `failed` outcome whose
/// own statement (`settled`) went out before the deadline and answers
/// after it, one statement's flight (Spec 10), beside a 503 that is still
/// true. **Once its COMMIT is sent the step runs to its end**:
/// the COMMIT's answer and the read-back of a lost one
/// (`store::commit`), the token shown once, the hand-over and the puller's
/// signal, so a write that committed is answered as made and nothing it
/// owes the admin is dropped.
pub(crate) async fn step_four<F>(policy: &Policy, step: F) -> Response
where
    F: std::future::Future<Output = Response> + Send + 'static,
{
    match step_four_with(policy, async move { Ok::<Response, Response>(step.await) }).await {
        Ok(answer) | Err(answer) => answer,
    }
}

/// **Step four, its result returned** (#394, round 1): as [`step_four`],
/// the step bounded until its COMMIT is sent, but what the step gives back
/// is the caller's, `Err` an answer of its own. A caller that reads again
/// after its write does so once this returns, outside the write's bound.
pub(crate) async fn step_four_with<T, F>(policy: &Policy, step: F) -> Result<T, Response>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, Response>> + Send + 'static,
{
    let deadline = tokio::time::Instant::now() + write_bound(policy);
    #[cfg(test)]
    watched(|w| {
        if w.deadline.get().is_none() {
            w.deadline.set(Some(deadline));
        }
    });
    let bounded = async move {
        #[cfg(test)]
        for point in [
            crate::deadline::hold::Point::AdminWrite,
            crate::deadline::hold::Point::AdminWriteAnswered,
        ] {
            crate::deadline::hold::bound(point, deadline);
        }
        match crate::deadline::until_commit(step, deadline).await {
            Ok(said) => said,
            Err(crate::deadline::Passed) => {
                #[cfg(test)]
                watched(|w| w.passed.notify_one());
                tracing::error!(
                    "a write of a person's or an admin's had not sent its commit within its bound and was dropped unsent"
                );
                Err((
                    StatusCode::SERVICE_UNAVAILABLE,
                    "the store did not answer within the write's bound, so the write was not made; try again",
                )
                    .into_response())
            }
        }
    };
    match tokio::spawn(bounded).await {
        Ok(said) => said,
        Err(e) => Err(fault(anyhow::Error::new(e))),
    }
}

/// The bound step four is placed under: the policy's, or a test's shorter
/// one set on its thread.
fn write_bound(policy: &Policy) -> std::time::Duration {
    #[cfg(test)]
    if let Some(bound) = WRITE_BOUND_FOR_TEST.with(|b| b.get()) {
        return bound;
    }
    policy.write_bound
}

#[cfg(test)]
thread_local! {
    /// A test's shorter step-four bound, read where step four is placed.
    pub(crate) static WRITE_BOUND_FOR_TEST: std::cell::Cell<Option<std::time::Duration>> =
        const { std::cell::Cell::new(None) };
    /// A test's watch on the next step four placed on its thread.
    static WATCHED: std::cell::RefCell<Option<std::rc::Rc<Watched>>> =
        const { std::cell::RefCell::new(None) };
}

/// **A test's watch on step four**: the deadline the first step placed
/// after [`watch`] took, and a permit for each step its deadline dropped.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Watched {
    pub(crate) deadline: std::cell::Cell<Option<tokio::time::Instant>>,
    pub(crate) passed: tokio::sync::Notify,
}

/// Watch the next step four placed on this thread. Its callers are the
/// router's tests, so it needs the `passkeys` feature.
#[cfg(all(test, feature = "passkeys"))]
pub(crate) fn watch() -> std::rc::Rc<Watched> {
    let watched = std::rc::Rc::new(Watched::default());
    WATCHED.with(|w| *w.borrow_mut() = Some(watched.clone()));
    watched
}

#[cfg(test)]
fn watched(f: impl FnOnce(&Watched)) {
    WATCHED.with(|w| {
        if let Some(watched) = w.borrow().as_ref() {
            f(watched);
        }
    });
}

/// Back to the page, the write landed.
pub(crate) fn landed<T>(
    written: anyhow::Result<Result<T, Refusal>>,
    page: &'static str,
) -> Response {
    match written {
        Ok(Ok(_)) => (StatusCode::SEE_OTHER, [(header::LOCATION, page)]).into_response(),
        Ok(Err(refusal)) => refused(&refusal),
        Err(e) => fault(e),
    }
}

/// **An enrollment that may have landed**, said: its token is dropped, and
/// is shown nowhere.
pub(crate) const ENROLL_UNKNOWN: &str = "It is not known whether the person was enrolled: the store did not say. The token was dropped. Wait a moment and load the Persons page. Where the person stands there, issue a new token. Where they do not, enroll them again.";

/// **A token that may have landed**, said: another replaces it either way.
pub(crate) const TOKEN_UNKNOWN: &str = "It is not known whether the token was issued: the store did not say. It was dropped, and where it was issued, the person's earlier token no longer works. Issue another token.";

/// One row of the page.
struct Row {
    listed: Listed,
    own: bool,
}

#[derive(Template)]
#[template(path = "admin_persons.html")]
struct PersonsPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    rows: Vec<Row>,
}

/// **Every person**, enabled or not, whether they hold a passkey, whether a
/// token is outstanding, whether they hold the admin grant. Nothing of an
/// agent.
async fn page(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let session = match admin_session(&store, &seams.policy, &headers).await {
        Ok(Ok(session)) => session,
        Ok(Err(_)) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(answer) => return answer,
    };
    let listed = match store.listed_persons().await {
        Ok(listed) => listed,
        Err(e) => return fault(e),
    };
    let rows = listed
        .into_iter()
        .map(|listed| Row {
            own: listed.person_id == session.person_id,
            listed,
        })
        .collect();
    let chrome = match super::Chrome::of(&store, &session.person_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    match (PersonsPage {
        here: "admin",
        who: session.name,
        admin: true,
        chrome,
        rows,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Template)]
#[template(path = "admin_token.html")]
struct TokenPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    name: String,
    token: String,
    expires: String,
}

/// **The token, shown once**: the one answer that carries it, kept from
/// every cache.
async fn shown_once(
    store: &Store,
    session: Session,
    name: String,
    issued: IssuedToken,
) -> Response {
    // **Never at the cost of what is shown once**: the chrome unread is
    // logged and left empty rather than losing the page.
    let chrome = super::Chrome::of(store, &session.person_id)
        .await
        .unwrap_or_else(|e| {
            tracing::error!("the page's chrome could not be read: {e:#}");
            super::Chrome::default()
        });
    match (TokenPage {
        here: "admin",
        who: session.name,
        admin: true,
        chrome,
        name,
        token: issued.value,
        expires: issued.expires_at.format("%Y-%m-%d %H:%M UTC").to_string(),
    })
    .render()
    {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Deserialize)]
pub struct EnrollAsk {
    name: String,
}

/// **A person enrolled**: the row and a token for it, the token shown once.
async fn enroll(store: Store, seams: &Seams, headers: HeaderMap, ask: EnrollAsk) -> Response {
    const ACTION: &str = "person enroll";
    let person = match store.mint_key("pe").await {
        Ok(person) => person,
        Err(e) => return fault(e),
    };
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Person(&person),
        ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let token_hours = seams.token_hours;
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Person(&person), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_enroll(
                &session.person_id,
                session.session_id,
                &first,
                &person,
                &ask.name,
                token_hours,
            )
            .await;
        settled(&store, &first, &written).await;
        match written {
            Ok(Ok(issued)) => shown_once(&store, session, ask.name.trim().to_owned(), issued).await,
            Ok(Err(refusal)) => refused(&refusal),
            Err(e) => Fault(e).saying(ENROLL_UNKNOWN),
        }
    })
    .await
}

#[derive(Deserialize)]
pub struct PersonAsk {
    person: String,
}

/// **A token issued** for a person holding no passkey, shown once.
async fn token(store: Store, seams: &Seams, headers: HeaderMap, ask: PersonAsk) -> Response {
    const ACTION: &str = "person token";
    if !is_person_id(&ask.person) {
        return (StatusCode::BAD_REQUEST, MALFORMED_PERSON).into_response();
    }
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Person(&ask.person),
        ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = resolve_person(&store, &ask.person).await {
        return answer;
    }
    if ask.person == session.person_id {
        return (StatusCode::FORBIDDEN, OWN_ROW).into_response();
    }
    let token_hours = seams.token_hours;
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Person(&ask.person), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_issue_token(
                &session.person_id,
                session.session_id,
                &first,
                &ask.person,
                token_hours,
            )
            .await;
        settled(&store, &first, &written).await;
        match written {
            Ok(Ok((issued, name))) => shown_once(&store, session, name, issued).await,
            Ok(Err(refusal)) => refused(&refusal),
            Err(e) => Fault(e).saying(TOKEN_UNKNOWN),
        }
    })
    .await
}

#[derive(Deserialize)]
pub struct VersionAsk {
    person: String,
    version: i64,
}

/// **A person disabled**, their outstanding tokens revoked in the same
/// write, never the last enabled admin.
async fn disable(store: Store, seams: &Seams, headers: HeaderMap, ask: VersionAsk) -> Response {
    const ACTION: &str = "person disable";
    if !is_person_id(&ask.person) {
        return (StatusCode::BAD_REQUEST, MALFORMED_PERSON).into_response();
    }
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Person(&ask.person),
        ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = resolve_person(&store, &ask.person).await {
        return answer;
    }
    if ask.person == session.person_id {
        return (StatusCode::FORBIDDEN, OWN_ROW).into_response();
    }
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Person(&ask.person), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_disable(
                &session.person_id,
                session.session_id,
                &first,
                &ask.person,
                ask.version,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, "/admin/persons")
    })
    .await
}

/// **A disabled person enabled again.**
async fn enable(store: Store, seams: &Seams, headers: HeaderMap, ask: VersionAsk) -> Response {
    const ACTION: &str = "person enable";
    if !is_person_id(&ask.person) {
        return (StatusCode::BAD_REQUEST, MALFORMED_PERSON).into_response();
    }
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Person(&ask.person),
        ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = resolve_person(&store, &ask.person).await {
        return answer;
    }
    if ask.person == session.person_id {
        return (StatusCode::FORBIDDEN, OWN_ROW).into_response();
    }
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Person(&ask.person), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_enable(
                &session.person_id,
                session.session_id,
                &first,
                &ask.person,
                ask.version,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, "/admin/persons")
    })
    .await
}

#[derive(Deserialize)]
pub struct RenameAsk {
    person: String,
    version: i64,
    name: String,
}

/// **A person renamed**, the canonical name unique and never an identity's
/// shape.
async fn rename(store: Store, seams: &Seams, headers: HeaderMap, ask: RenameAsk) -> Response {
    const ACTION: &str = "person rename";
    if !is_person_id(&ask.person) {
        return (StatusCode::BAD_REQUEST, MALFORMED_PERSON).into_response();
    }
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Person(&ask.person),
        ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = resolve_person(&store, &ask.person).await {
        return answer;
    }
    if ask.person == session.person_id {
        return (StatusCode::FORBIDDEN, OWN_ROW).into_response();
    }
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Person(&ask.person), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_rename(
                &session.person_id,
                session.session_id,
                &first,
                &ask.person,
                ask.version,
                &ask.name,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, "/admin/persons")
    })
    .await
}

/// A hold in a write after the surface read its admin, before the write's
/// transaction, keyed by the admin, one of a list so tests running at once
/// each keep their own.
#[cfg(test)]
pub(crate) static READ_HOLD: std::sync::Mutex<Vec<crate::store::admin::AdminHold>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
async fn hold_after_the_admin_read(admin: &str) {
    let hold = {
        let mut holds = READ_HOLD.lock().unwrap();
        holds
            .iter()
            .position(|(key, ..)| key == admin)
            .map(|at| holds.remove(at))
    };
    if let Some((_, read, release)) = hold {
        read.notify_one();
        release.notified().await;
    }
}
