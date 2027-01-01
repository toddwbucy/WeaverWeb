//! conforms: web-the-workbench-opens-on-the-step-the-stored-facts-say-comes-next
//! conforms: web-a-workbench-steps-answer-stays-on-the-workbench
//! conforms: web-every-workbench-step-has-one-main-button-at-its-foot
//!
//! **The Workbench** (Spec 6.6; the operator's approval of 2026-12-28): one
//! page where an agent is made, its steps left to right, each drawn at one
//! address. It is new screens over the setup pages' own handlers: a step's
//! post runs the older page's handler with every check it makes, and only
//! where its answer is drawn is new here. The step is read from what is
//! stored at each request, so a reload or a second window opens on the same
//! one.
//!
//! **Its steps**: Pair, Model and Place here, Build and State ([`build`],
//! [`state`]), Loop and Load ([`loops`], [`load`]), and Talk, a page of its
//! own (`surfaces::talk`).

pub(super) mod build;
mod load;
mod loops;
mod queries;
mod start;
mod state;

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use self::loops::LoopStage;
use super::models::{Decoders, Look};
use super::placement::Placing;
use super::refusal::{Here, on_the_page};
use super::{FirstPage, Kept, Seams, first_view};
use crate::store::setup::{Setup, SetupModel};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::{NOT_AN_ADMIN, admin_session, fault};
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{RunShown, shown_run};

/// **The steps of Make an agent, left to right** (Spec 6.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    Pair,
    Model,
    Place,
    Build,
    State,
    Loop,
    Load,
    Talk,
}

impl Step {
    const ALL: [Step; 8] = [
        Step::Pair,
        Step::Model,
        Step::Place,
        Step::Build,
        Step::State,
        Step::Loop,
        Step::Load,
        Step::Talk,
    ];

    fn slug(self) -> &'static str {
        match self {
            Step::Pair => "pair",
            Step::Model => "model",
            Step::Place => "place",
            Step::Build => "build",
            Step::State => "state",
            Step::Loop => "loop",
            Step::Load => "load",
            Step::Talk => "talk",
        }
    }

    /// The step's name in the strip.
    fn name(self) -> &'static str {
        match self {
            Step::Pair => "Pair",
            Step::Model => "Model",
            Step::Place => "Place",
            Step::Build => "Build",
            Step::State => "State",
            Step::Loop => "Loop",
            Step::Load => "Load",
            Step::Talk => "Talk",
        }
    }

    /// The step's heading in the stage.
    fn heading(self) -> &'static str {
        match self {
            Step::Pair => "Pair the appliance and name the agent",
            Step::Model => "Pick the model",
            Step::Place => "Place it on the cards",
            Step::Build => "Build the agent",
            Step::State => "Lay the schema",
            Step::Loop => "Install the loop",
            Step::Load => "Load it onto the cards",
            Step::Talk => "Talk to it",
        }
    }

    /// Whether the step's own stage holds what moves on it.
    fn has_parts(self) -> bool {
        matches!(self, Step::Build | Step::Load)
    }

    fn named(slug: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.slug() == slug)
    }

    /// The step's own address for `setup_id`.
    pub(super) fn href(self, setup_id: &str) -> String {
        if setup_id.is_empty() {
            MAKE.to_owned()
        } else {
            format!("{MAKE}/{setup_id}?step={}", self.slug())
        }
    }
}

/// Make an agent's address, its first step for an agent not yet made.
pub(in crate::surfaces) const MAKE: &str = "/workbench/make";

/// The answer to a `step` that is no step's name.
const NO_SUCH_STEP: &str =
    "a step is pair, model, place, build, state, loop, load or talk, and the address names none";

/// The answer to a pick out of its shape, the Model step's one choice.
const NO_PICK: &str = "Pick a model from the list first.";

pub(super) fn routes(seams: &Seams) -> Router<Store> {
    let (reads, builds, lays) = (seams.clone(), seams.clone(), seams.clone());
    let (start, waits, names, made, picks, places) = (
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
        seams.clone(),
    );
    let router = Router::new()
        .route("/workbench", get(|| async { Redirect::to(MAKE) }))
        .route(
            MAKE,
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = start.clone();
                async move { first(store, &seams, headers).await }
            }),
        )
        .route(
            "/workbench/waiting",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Query(ask): Query<WaitingAsk>| {
                    let seams = waits.clone();
                    async move { waiting(store, &seams, headers, ask).await }
                },
            ),
        )
        .route(
            "/workbench/name",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Query(ask): Query<NameAsk>| {
                    let seams = names.clone();
                    async move { name_said(store, &seams, headers, ask).await }
                },
            ),
        )
        .route(
            "/workbench/make/{setup}",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      Query(ask): Query<StepAsk>| {
                    let seams = made.clone();
                    async move { make(store, &seams, headers, &setup, ask).await }
                },
            ),
        )
        .route(
            "/workbench/make/{setup}/model",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      fields: Result<Form<Vec<(String, String)>>, FormRejection>| {
                    let seams = picks.clone();
                    async move {
                        let answer = match fields.map(|Form(fields)| pick_fields(fields)) {
                            Ok(Some(fields))
                                if picked_already(&store, &seams, &headers, &setup, &fields)
                                    .await =>
                            {
                                onward(&setup)
                            }
                            Ok(Some(fields)) => {
                                super::models::pick(
                                    store.clone(),
                                    &seams,
                                    headers.clone(),
                                    &setup,
                                    fields,
                                )
                                .await
                            }
                            Ok(None) => (StatusCode::BAD_REQUEST, NO_PICK).into_response(),
                            Err(rejected) => rejected.into_response(),
                        };
                        answered(store, &seams, headers, &setup, Step::Model, answer).await
                    }
                },
            ),
        )
        .route(
            "/workbench/make/{setup}/place",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      fields: Result<Form<Vec<(String, String)>>, FormRejection>| {
                    let seams = places.clone();
                    async move {
                        let answer = match fields {
                            Ok(Form(fields)) => {
                                super::placement::save(
                                    store.clone(),
                                    &seams,
                                    headers.clone(),
                                    &setup,
                                    fields,
                                )
                                .await
                            }
                            Err(rejected) => rejected.into_response(),
                        };
                        answered(store, &seams, headers, &setup, Step::Place, answer).await
                    }
                },
            ),
        )
        .route(
            "/workbench/make/{setup}/now",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      Query(ask): Query<StepAsk>| {
                    let seams = reads.clone();
                    async move { now(store, &seams, headers, &setup, ask).await }
                },
            ),
        )
        .route(
            "/workbench/make/{setup}/build",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      fields: Result<Form<Vec<(String, String)>>, FormRejection>| {
                    let seams = builds.clone();
                    async move {
                        let answer = match fields {
                            Ok(Form(fields)) => {
                                build_pressed(
                                    store.clone(),
                                    &seams,
                                    headers.clone(),
                                    &setup,
                                    &fields,
                                )
                                .await
                            }
                            Err(rejected) => rejected.into_response(),
                        };
                        answered(store, &seams, headers, &setup, Step::Build, answer).await
                    }
                },
            ),
        );
    let router =
        [Step::State, Step::Loop, Step::Load]
            .into_iter()
            .fold(router, |router, step| {
                router.route(
                    &format!("/workbench/make/{{setup}}/{}", step.slug()),
                    agent_route(lays.clone(), step, false),
                )
            })
            .route(
                &format!("/workbench/make/{{setup}}/{START_SLUG}"),
                agent_route(lays.clone(), Step::Load, true),
            )
            .route(
                "/workbench/make/{setup}/unload",
                post(
                    move |State(store): State<Store>,
                          headers: HeaderMap,
                          Path(setup): Path<String>,
                          shown: Result<Form<RunShown>, FormRejection>| {
                        let seams = lays.clone();
                        async move {
                            unload_pressed(store, &seams, headers, &setup, shown_run(shown)).await
                        }
                    },
                ),
            );
    #[cfg(feature = "enrollment")]
    let router = router.route(MAKE, pair_route(seams.clone()));
    router
}

/// **A post's answer, on the Workbench** (Spec 6.6): a success leads to the
/// setup's address with no step named, so the step that comes next opens;
/// anything else is drawn on the step it was posted from, as a setup page's
/// refusal is.
async fn answered(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    step: Step,
    answer: Response,
) -> Response {
    // A step that leads back to itself names it: a pasted loop, drawn back.
    let again = format!("{MAKE}/{setup_id}?step={}", step.slug());
    let answer = if answer.status().is_redirection()
        && answer
            .headers()
            .get(header::LOCATION)
            .is_none_or(|to| to != again.as_str())
    {
        onward(setup_id)
    } else {
        answer
    };
    on_the_page(
        store,
        seams,
        headers,
        setup_id,
        Here::Workbench(step),
        answer,
    )
    .await
}

fn onward(setup_id: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [(header::LOCATION, format!("{MAKE}/{setup_id}"))],
    )
        .into_response()
}

/// **The Model step's one choice as the models handler's fields**: the
/// setup's version and `pick`, a repository, its commit and the choice,
/// `owner/name@commit:path`. The handler judges each; none where the form
/// carries no such pick.
fn pick_fields(fields: Vec<(String, String)>) -> Option<Vec<(String, String)>> {
    let one = |name: &str| {
        let mut all = fields.iter().filter(|(n, _)| n == name).map(|(_, v)| v);
        all.next().filter(|_| all.next().is_none())
    };
    let version = one("version")?.clone();
    let (repository, rest) = one("pick")?.split_once('@')?;
    let (commit, choice) = rest.split_once(':')?;
    Some(
        [
            ("version", version.as_str()),
            ("role", "decoder"),
            ("repository", repository),
            ("commit", commit),
            ("choice", choice),
        ]
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .to_vec(),
    )
}

/// **Whether an admin's pick names the decoder this open setup holds**, its
/// download queued, running, or done with every file still in the cache:
/// going on from the step then writes nothing and starts no download again.
/// Anything unread answers no, and the handler judges the pick.
async fn picked_already(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    setup_id: &str,
    fields: &[(String, String)],
) -> bool {
    let Ok((_, setup)) = super::declaration_read(store, seams, headers, setup_id).await else {
        return false;
    };
    let Ok(models) = store.setup_models(setup_id).await else {
        return false;
    };
    let is = |name: &str, value: &str| fields.iter().any(|(n, v)| n == name && v == value);
    let held = models.iter().find(|m| {
        m.role == "decoder"
            && is("repository", &m.repository)
            && is("commit", &m.commit)
            && is("choice", &m.choice)
    });
    let Some(held) =
        held.filter(|_| setup.state == "open" && is("version", &setup.version.to_string()))
    else {
        return false;
    };
    match held.pull_state.as_str() {
        "queued" | "running" => true,
        "verified" => super::models::pulled_stands(store, seams, held)
            .await
            .unwrap_or(false),
        _ => false,
    }
}

/// The value of a pick's radio, which [`pick_fields`] reads.
fn pick_value(repository: &str, commit: &str, choice: &str) -> String {
    format!("{repository}@{commit}:{choice}")
}

// ---- the page ----

/// **A step as the strip draws it**: done with its result and a link, the
/// one open, or not yet reached and no link.
pub(in crate::surfaces) struct Tab {
    pub(in crate::surfaces) number: usize,
    pub(in crate::surfaces) name: &'static str,
    pub(in crate::surfaces) here: bool,
    /// Whether it stands before the next step; that one is open and not done.
    pub(in crate::surfaces) done: bool,
    /// Its result in a few words, where it is done.
    pub(in crate::surfaces) result: Option<String>,
    pub(in crate::surfaces) href: Option<String>,
}

/// **The one main button** (Spec 6.6), at the foot's right in every step.
pub(in crate::surfaces) enum Go {
    /// The submit of the step's one form.
    Submit(&'static str),
    Link {
        words: &'static str,
        href: String,
    },
    /// The act cannot be taken, for the reason beside it.
    Held {
        words: &'static str,
        why: String,
    },
}

/// A choice of the Model step, as a radio.
struct Offer {
    value: String,
    name: String,
    said: String,
    chosen: bool,
    /// Why it is offered with no radio, where a part does not stand.
    missing: Option<String>,
}

/// What the Model step draws of a repository looked up.
struct Looked {
    title: String,
    trouble: Option<String>,
    accept: Option<(String, String)>,
    offers: Vec<Offer>,
}

struct ModelStage {
    held: Vec<Offer>,
    looked: Option<Looked>,
    repository: String,
    revision: String,
    adapter: Option<String>,
}

/// A setup paired and not yet built, as Pair lists it.
struct Unbuilt {
    name: String,
    href: String,
}

struct PairStage {
    first: Box<FirstPage>,
    unbuilt: Vec<Unbuilt>,
}

/// What a step's stage draws.
enum Stage {
    Pair(PairStage),
    Model(ModelStage),
    Place(Placing),
    Build(Vec<Part>),
    State(state::StateStage),
    Loop(LoopStage),
    /// Load's first screen: what the agent starts with.
    Start(start::StartStage),
    Load(Vec<Part>),
    /// The step's child has not landed: the older page does its work.
    Later(&'static str),
    /// A step done whose setup is confirmed and never changes: its facts.
    Kept(Vec<(&'static str, String)>),
}

#[derive(Template)]
#[template(path = "workbench.html")]
struct Bench {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: crate::surfaces::Chrome,
    /// The agent's name, once it has one.
    agent: String,
    setup_id: String,
    version: i64,
    tabs: Vec<Tab>,
    step: Step,
    number: usize,
    back: Option<String>,
    go: Go,
    /// The button is drawn in its page, not swapped into one.
    swapped: bool,
    /// A refused Finalize, drawn, to a plain post; empty otherwise.
    refused: String,
    /// Whether the step is read again every 3 seconds: something it waits
    /// for can move with no press.
    polls: bool,
    /// The agent so far, drawn beside the stage in a wide window; empty
    /// where nothing is paired.
    side: Vec<(&'static str, Option<String>)>,
    stage: Stage,
}

/// **Pair's list as it is read again** (Spec 6.6): the appliances waiting,
/// and the main button, since the first appliance's arrival frees it.
#[derive(Template)]
#[template(path = "workbench_waiting.html")]
struct WaitingFragment {
    first: Box<FirstPage>,
    go: Go,
    swapped: bool,
}

/// **A refused Finalize alone**, as the step's notice region draws it.
#[derive(Template)]
#[template(path = "pair_refused.html")]
struct PairRefused {
    name: String,
    entered: Option<super::pair::Entered>,
    rows: Option<Vec<super::pair::RowView>>,
}

/// What a refused Finalize drew, taken out of `kept`, and empty where
/// nothing was refused.
fn refused_said(kept: &mut Kept) -> askama::Result<String> {
    let (entered, rows) = (kept.entered.take(), kept.rows.take());
    if entered.is_none() && rows.is_none() {
        return Ok(String::new());
    }
    PairRefused {
        name: kept.name.clone(),
        entered,
        rows,
    }
    .render()
}

/// What is said beside the name, alone.
#[derive(Template)]
#[template(path = "pair_beside.html")]
struct Beside {
    beside: String,
    /// Swapped in out of band, beside another answer.
    swapped: bool,
}

/// The first step's button, held while no appliance waits.
fn pair_go(first: &FirstPage) -> Go {
    if !first.live {
        Go::Held {
            words: PAIR,
            why: "This build of Weaver Web serves no pairing.".to_owned(),
        }
    } else if first.waiting.is_empty() {
        Go::Held {
            words: PAIR,
            why: "Waiting for an appliance to dial in.".to_owned(),
        }
    } else {
        Go::Submit(PAIR)
    }
}

const PAIR: &str = "Pair";

/// The handles of the appliances listed, which a read again compares.
pub(super) fn seen(first: &FirstPage) -> String {
    first
        .waiting
        .iter()
        .map(|w| w.handle.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

async fn first(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let session = match admin_session(&store, &seams.policy, &headers).await {
        Ok(Ok(session)) => session,
        Ok(Err(_)) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(answer) => return answer,
    };
    pair_page(&store, seams, &session, StatusCode::OK, Kept::default()).await
}

/// Pair for an agent not yet made, drawn at `status` with what a post kept.
async fn pair_page(
    store: &Store,
    seams: &Seams,
    session: &Session,
    status: StatusCode,
    mut kept: Kept,
) -> Response {
    let refused = match refused_said(&mut kept) {
        Ok(refused) => refused,
        Err(e) => return fault(e),
    };
    let read = async {
        let first = Box::new(first_view(store, seams, kept).await?);
        let unbuilt = store
            .unbuilt_setups()
            .await?
            .into_iter()
            .map(|s| Unbuilt {
                href: format!("{MAKE}/{}", s.setup_id),
                name: s.name,
            })
            .collect();
        let chrome = crate::surfaces::Chrome::of(store, &session.person_id).await?;
        Ok::<_, anyhow::Error>((first, unbuilt, chrome))
    };
    let (first, unbuilt, chrome) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let bench = Bench {
        here: "workbench",
        who: session.name.clone(),
        admin: true,
        chrome,
        agent: String::new(),
        setup_id: String::new(),
        version: 0,
        tabs: tabs("", Step::Pair, Step::Pair, |_| None),
        step: Step::Pair,
        number: 1,
        back: None,
        go: pair_go(&first),
        swapped: false,
        refused,
        polls: false,
        side: Vec::new(),
        stage: Stage::Pair(PairStage { first, unbuilt }),
    };
    match bench.render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **A Finalize refused, on the Workbench's Pair** (Spec 6.6): to htmx the
/// refusal alone, into the step's notice region, so every field stands as
/// it was, with what is said beside the name where the name is taken; to a
/// plain post the step drawn again with it.
#[cfg(feature = "enrollment")]
pub(super) async fn pair_answer(
    store: &Store,
    seams: &Seams,
    session: &Session,
    status: StatusCode,
    mut kept: Kept,
    htmx: bool,
) -> Response {
    if !htmx {
        return pair_page(store, seams, session, status, kept).await;
    }
    let beside = Beside {
        beside: std::mem::take(&mut kept.beside),
        swapped: true,
    };
    let said = match beside.beside.is_empty() {
        true => Ok(String::new()),
        false => beside.render(),
    };
    match refused_said(&mut kept).and_then(|html| Ok(html + &said?)) {
        Ok(html) => (
            StatusCode::OK,
            [("hx-retarget", "#refusal"), ("hx-reswap", "innerHTML")],
            Html(html),
        )
            .into_response(),
        Err(e) => fault(e),
    }
}

#[cfg(feature = "enrollment")]
fn pair_route(seams: Seams) -> axum::routing::MethodRouter<Store> {
    use super::pair::{FinalizeAsk, finalize};
    post(
        move |State(store): State<Store>,
              headers: HeaderMap,
              ask: Result<Form<FinalizeAsk>, FormRejection>| {
            let seams = seams.clone();
            async move {
                let htmx = super::refusal::is_htmx(&headers);
                let answer = match ask {
                    Ok(Form(ask)) => {
                        finalize(store.clone(), &seams, headers.clone(), ask, htmx).await
                    }
                    Err(rejected) => rejected.into_response(),
                };
                // The setup the exchange made is the one its answer leads to.
                let made = answer
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|to| to.to_str().ok())
                    .and_then(|to| to.strip_prefix("/pair/"))
                    .unwrap_or_default()
                    .to_owned();
                answered(store, &seams, headers, &made, Step::Pair, answer).await
            }
        },
    )
}

#[derive(Deserialize)]
pub(super) struct WaitingAsk {
    /// The handles the page holds, so an unchanged list is left alone; none
    /// where the page holds no list, as after a sign-in's words took its
    /// place.
    #[serde(default)]
    seen: Option<String>,
    /// The appliance chosen on the page, kept chosen.
    #[serde(default)]
    appliance: String,
    /// The name as typed so far.
    #[serde(default)]
    name: String,
}

/// An admin's session, read without refreshing its last use, for the reads
/// the page makes by itself.
async fn reads_by_itself(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
) -> Result<Session, Response> {
    let session =
        match crate::surfaces::gate::session_in_background(store, &seams.policy, headers).await {
            Ok(Some(session)) => session,
            Ok(None) => return Err(crate::surfaces::record::NoSession.into_response()),
            Err(e) => return Err(fault(e)),
        };
    match store.is_admin(&session.person_id).await {
        Ok(true) => Ok(session),
        Ok(false) => Err((StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response()),
        Err(e) => Err(fault(e)),
    }
}

#[derive(Deserialize)]
struct NameAsk {
    #[serde(default)]
    name: String,
    /// The appliance chosen on the page, by its handle.
    #[serde(default)]
    appliance: String,
}

/// **What is said of a name as it is typed** (Spec 8.2), beside it on
/// Pair: whether an agent of that name stands on the machine the
/// chosen appliance claims to be. Nothing where no appliance is chosen.
async fn name_said(store: Store, seams: &Seams, headers: HeaderMap, ask: NameAsk) -> Response {
    if let Err(answer) = reads_by_itself(&store, seams, &headers).await {
        return answer;
    }
    let waiting = seams.enrollment.as_ref().map(|e| e.listener.waiting());
    let chosen = waiting
        .unwrap_or_default()
        .into_iter()
        .find(|w| w.handle == ask.appliance);
    let beside = match chosen {
        Some(w) => match super::pair::said_of(&store, &ask.name, &w.r#box).await {
            Ok(beside) => beside,
            Err(e) => return fault(e),
        },
        None => String::new(),
    };
    match (Beside {
        beside,
        swapped: false,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **Pair's list, read again every 3 seconds** (Spec 6.6), without
/// refreshing the session's last use: 204 where the same appliances wait,
/// which htmx swaps nothing for, so the form is never touched for no news.
async fn waiting(store: Store, seams: &Seams, headers: HeaderMap, ask: WaitingAsk) -> Response {
    if let Err(answer) = reads_by_itself(&store, seams, &headers).await {
        return answer;
    }
    let kept = Kept {
        appliance: ask.appliance,
        name: ask.name,
        ..Kept::default()
    };
    let first = match first_view(&store, seams, kept).await {
        Ok(first) => Box::new(first),
        Err(e) => return fault(e),
    };
    if ask.seen.as_deref() == Some(seen(&first).as_str()) {
        return StatusCode::NO_CONTENT.into_response();
    }
    let go = pair_go(&first);
    match (WaitingFragment {
        first,
        go,
        swapped: true,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct StepAsk {
    #[serde(default)]
    step: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    revision: Option<String>,
    /// The Loop step's entry whose text is read.
    #[serde(default, rename = "loop")]
    pick: Option<String>,
}

/// **What is stored past the declaration**: the model's check, the schema
/// laid and the loop installed by their names, the template they are of, and
/// whether the agent is loaded and its gate-con connected.
#[derive(Default)]
struct Past {
    checked: Option<crate::store::model_check::ModelCheck>,
    /// A later check answered and its row was not kept: `checked` is then
    /// none, whatever older row stands.
    unkept: bool,
    laid: Option<String>,
    /// The saved version laid.
    laid_id: Option<String>,
    /// The template it is made from, as it stands.
    template: Option<String>,
    installed: Option<String>,
    /// Whether the agent's state stands installed, its first route in it.
    started: bool,
    loaded: bool,
    talks: bool,
}

/// Whether the agent's row reads loaded.
pub(super) fn reads_loaded(row: &crate::link::register::Agent) -> bool {
    row.load_state.as_deref().is_some_and(|s| s != "unloaded")
}

impl Past {
    async fn read(store: &Store, setup: &Setup, agent: Option<&AgentId>) -> anyhow::Result<Past> {
        if setup.state == "open" {
            return Ok(Past::default());
        }
        let row = match agent {
            Some(agent) => store.agent(agent).await?,
            None => None,
        };
        let laid_id = match agent {
            Some(agent) => store.schema_laid(agent).await?.map(|l| l.version_id),
            None => None,
        };
        let (started, template) = match (agent, laid_id.as_deref()) {
            (Some(agent), Some(laid)) => (
                store.state_stands(agent, laid).await?,
                queries::template_said(store, agent, Some(laid)).await?,
            ),
            _ => (false, None),
        };
        let tuple = store
            .deployment_tuple(&setup.setup_id)
            .await?
            .map(|c| c.tuple_id);
        let unkept = tuple.as_deref().is_some_and(|t| store.check_unkept(t));
        Ok(Past {
            unkept,
            started,
            laid_id,
            template,
            installed: match agent {
                Some(agent) => loops::installed(store, agent).await?,
                None => None,
            },
            loaded: row.as_ref().is_some_and(reads_loaded),
            talks: row.as_ref().is_some_and(|r| r.gate.connected),
            checked: match tuple {
                Some(tuple) if !unkept => store.latest_model_check(&tuple).await?,
                _ => None,
            },
            laid: match agent {
                Some(agent) => state::laid_name(store, agent).await?,
                None => None,
            },
        })
    }

    fn passed(&self) -> bool {
        self.checked.as_ref().is_some_and(|c| c.passed())
    }
}

/// **The step that comes next, by the stored facts alone** (Spec 6.6). A
/// setup read here is paired.
fn next_step(setup: &Setup, models: &[SetupModel], placed: bool, past: &Past) -> Step {
    if past.passed() {
        if past.laid.is_none() {
            Step::State
        } else if past.installed.is_none() {
            Step::Loop
        } else if !(past.loaded && past.talks) {
            Step::Load
        } else {
            Step::Talk
        }
    } else if setup.state != "open" {
        Step::Build
    } else if !models.iter().any(|m| m.role == "decoder") {
        Step::Model
    } else if !placed {
        Step::Place
    } else {
        Step::Build
    }
}

/// The strip: every step before `next` done, with its result.
fn tabs(
    setup_id: &str,
    next: Step,
    open: Step,
    result: impl Fn(Step) -> Option<String>,
) -> Vec<Tab> {
    Step::ALL
        .into_iter()
        .enumerate()
        .map(|(i, step)| Tab {
            number: i + 1,
            name: step.name(),
            here: step == open,
            done: step < next,
            result: (step < next).then(|| result(step)).flatten(),
            href: (step <= next && step != open).then(|| step.href(setup_id)),
        })
        .collect()
}

/// **The step `step` drawn as a link opens it**: what a refused write draws
/// its notice on.
pub(super) async fn drawn(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    step: Step,
) -> Response {
    if setup_id.is_empty() {
        return first(store, seams, headers).await;
    }
    let ask = StepAsk {
        step: Some(step.slug().to_owned()),
        ..StepAsk::default()
    };
    make(store, seams, headers, setup_id, ask).await
}

/// **Make an agent for a setup** (Spec 6.6): the step the stored facts say
/// comes next, or a step already reached that the address names.
async fn make(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    ask: StepAsk,
) -> Response {
    let look = Look {
        repository: ask.repository,
        revision: ask.revision,
        pick: ask.pick,
    };
    let asked = match ask.step.as_deref() {
        None => None,
        Some(slug) => match Step::named(slug) {
            Some(step) => Some(step),
            None => return (StatusCode::BAD_REQUEST, NO_SUCH_STEP).into_response(),
        },
    };
    let (session, setup) = match super::declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    match bench(&store, seams, &session, &setup, asked, &look).await {
        // **The last step is Talk**, at an address every grant holder opens.
        Ok(bench) if bench.step == Step::Talk => {
            Redirect::to(&talk_href(agent_of(&setup).as_ref())).into_response()
        }
        Ok(bench) => match bench.render() {
            Ok(html) => Html(html).into_response(),
            Err(e) => fault(e),
        },
        Err(e) => fault(e),
    }
}

/// **What the stored rows say of a paired setup** (Spec 6.6), read once for
/// a page: the strip's results, the step that comes next, and the panel.
struct Stored {
    models: Vec<SetupModel>,
    appliance: String,
    past: Past,
    /// The setup's last word on where it stands.
    next: Step,
}

impl Stored {
    async fn read(
        store: &Store,
        setup: &Setup,
        models: Vec<SetupModel>,
        placed: bool,
    ) -> anyhow::Result<Stored> {
        let agent = agent_of(setup);
        let appliance = match &agent {
            Some(id) => store.agent(id).await?.map(|row| row.r#box),
            None => None,
        }
        .unwrap_or_default();
        let past = Past::read(store, setup, agent.as_ref()).await?;
        let next = next_step(setup, &models, placed, &past);
        Ok(Stored {
            models,
            appliance,
            past,
            next,
        })
    }

    /// The step's result in a few words, where the rows hold one.
    fn result(&self, setup: &Setup, step: Step) -> Option<String> {
        match step {
            Step::Pair => Some(self.appliance.clone()),
            Step::Model => self
                .models
                .iter()
                .find(|m| m.role == "decoder")
                .map(model_said),
            Step::Place => setup.context_length.map(|n| {
                let cards = setup.devices.as_deref().unwrap_or_default();
                format!("{}, {n} tokens", cards_said(cards))
            }),
            Step::Build => Some("model checked".to_owned()),
            Step::State => self.past.laid.clone(),
            Step::Loop => self.past.installed.clone(),
            Step::Load => Some("loaded".to_owned()),
            Step::Talk => None,
        }
    }

    /// **The agent so far**: each member of the declaration, none where it
    /// is not fixed yet.
    fn side(&self, setup: &Setup) -> Vec<(&'static str, Option<String>)> {
        let model = |role: &str| self.models.iter().find(|m| m.role == role);
        vec![
            ("Agent", Some(setup.name.clone())),
            ("Appliance", Some(self.appliance.clone())),
            ("Model", model("decoder").map(model_said)),
            (
                "Adapter",
                match (model("adapter"), model("decoder")) {
                    (Some(adapter), _) => Some(file_name(&adapter.choice).to_owned()),
                    (None, Some(_)) => Some("none".to_owned()),
                    (None, None) => None,
                },
            ),
            (
                "Cards",
                setup
                    .devices
                    .as_deref()
                    .filter(|d| !d.is_empty())
                    .map(cards_said),
            ),
            (
                "Context length",
                setup.context_length.map(|n| format!("{n} tokens")),
            ),
            (
                "Between turns",
                setup.context_length.and(setup.turn_context.clone()),
            ),
            (
                "Model check",
                self.past.passed().then(|| "passed".to_owned()),
            ),
            (
                "Template",
                self.past
                    .template
                    .clone()
                    .or_else(|| self.past.laid.as_ref().map(|_| "none".to_owned())),
            ),
            ("Schema", self.past.laid.clone()),
            ("Loop", self.past.installed.clone()),
            ("Load", self.past.loaded.then(|| "loaded".to_owned())),
        ]
    }
}

/// **The panel's facts for Talk**, which every person with a grant opens:
/// the setup's where one stands, else what the agent's row holds.
pub(in crate::surfaces) async fn side_facts(
    store: &Store,
    setup: Option<&Setup>,
    row: &crate::link::register::Agent,
) -> anyhow::Result<Vec<(&'static str, Option<String>)>> {
    match setup.filter(|s| s.state != "open") {
        Some(setup) => {
            let models = store.setup_models(&setup.setup_id).await?;
            Ok(Stored::read(store, setup, models, true).await?.side(setup))
        }
        None => Ok(vec![
            ("Agent", Some(row.name.clone())),
            ("Appliance", Some(row.r#box.clone())),
            (
                "Load",
                row.load_state.as_deref().map(|state| match state {
                    // A turn's state moves with each message, and the panel
                    // is not drawn again for one.
                    "idle" | "active" => "loaded".to_owned(),
                    other => other.to_owned(),
                }),
            ),
        ]),
    }
}

/// The strip over Talk, for an admin and an agent whose setup is built.
pub(in crate::surfaces) async fn talk_tabs(
    store: &Store,
    setup: &Setup,
) -> anyhow::Result<Vec<Tab>> {
    if setup.state == "open" {
        return Ok(Vec::new());
    }
    let models = store.setup_models(&setup.setup_id).await?;
    let stored = Stored::read(store, setup, models, true).await?;
    Ok(tabs(&setup.setup_id, stored.next, Step::Talk, |step| {
        stored.result(setup, step)
    }))
}

async fn bench(
    store: &Store,
    seams: &Seams,
    session: &Session,
    setup: &Setup,
    asked: Option<Step>,
    look: &Look,
) -> anyhow::Result<Bench> {
    let chrome = crate::surfaces::Chrome::for_setup(store, &session.person_id, setup)
        .await?
        .making();
    let models = store.setup_models(&setup.setup_id).await?;
    let placing = super::placement::placing(store, seams, setup, &models).await?;
    let agent = agent_of(setup);
    let stored = Stored::read(store, setup, models, placing.stands).await?;
    let next = stored.next;
    let step = asked.filter(|s| *s <= next).unwrap_or(next);
    let side = stored.side(setup);
    let result = |step: Step| stored.result(setup, step);
    let tabs = tabs(&setup.setup_id, next, step, result);
    let Stored {
        models,
        appliance,
        past,
        ..
    } = &stored;
    let open = setup.state == "open";
    let onward = || Go::Link {
        words: "Go on",
        href: format!("{MAKE}/{}", setup.setup_id),
    };
    let (stage, go) = match step {
        Step::Pair => (
            Stage::Kept(vec![
                ("Appliance", appliance.clone()),
                ("Agent", setup.name.clone()),
            ]),
            onward(),
        ),
        Step::Model if open => {
            let decoders = super::models::decoders(store, seams, setup, look).await?;
            let go = match (&decoders.no_pick, offers_any(&decoders, models)) {
                (Some(why), _) => Go::Held {
                    words: USE_MODEL,
                    why: why.clone(),
                },
                (None, false) => Go::Held {
                    words: USE_MODEL,
                    why: "Look up a repository to list its models.".to_owned(),
                },
                (None, true) => Go::Submit(USE_MODEL),
            };
            (Stage::Model(model_stage(decoders, models, look)), go)
        }
        Step::Place if open => {
            let go =
                match (placing.context.max, &placing.cards) {
                    (None, _) => Go::Held {
                        words: USE_PLACE,
                        why: placing.context.none_fits.clone().unwrap_or_else(|| {
                            format!("The step waits on {}.", placing.context.waits)
                        }),
                    },
                    (_, None) => Go::Held {
                        words: USE_PLACE,
                        why: "The step waits on the appliance's report, which names its cards."
                            .to_owned(),
                    },
                    (_, Some(cards)) if cards.is_empty() => Go::Held {
                        words: USE_PLACE,
                        why: "The appliance reported no card.".to_owned(),
                    },
                    _ => Go::Submit(USE_PLACE),
                };
            (Stage::Place(placing), go)
        }
        Step::Model => (Stage::Kept(model_kept(models)), onward()),
        Step::Place => (
            Stage::Kept(vec![
                (
                    "Cards",
                    cards_said(setup.devices.as_deref().unwrap_or_default()),
                ),
                (
                    "Context length",
                    setup
                        .context_length
                        .map_or_else(|| "none kept".to_owned(), |n| format!("{n} tokens")),
                ),
                (
                    "Turn context",
                    setup.turn_context.clone().unwrap_or_default(),
                ),
            ]),
            onward(),
        ),
        Step::Build => {
            let (parts, go) = building(store, seams, &session.person_id, setup, past).await?;
            (Stage::Build(parts), go.unwrap_or_else(onward))
        }
        Step::State if past.laid.is_some() => (
            Stage::Kept(vec![("Schema", past.laid.clone().unwrap_or_default())]),
            onward(),
        ),
        Step::State => {
            let agent = agent.as_ref().ok_or_else(|| {
                anyhow::anyhow!("the setup {} names no paired agent", setup.setup_id)
            })?;
            let (stage, go) =
                state::stage(store, seams.reading.as_ref(), &session.person_id, agent, setup.context_length).await?;
            (Stage::State(stage), go)
        }
        Step::Loop if past.loaded && past.installed.is_some() => (
            Stage::Kept(vec![("Loop", past.installed.clone().unwrap_or_default())]),
            onward(),
        ),
        // **Loaded from elsewhere with no loop of this server's to talk
        // through**: an install would change no running agent (Spec 7.4), so
        // the way on is its page, where it is unloaded.
        Step::Loop if past.loaded => (
            Stage::Kept(vec![(
                "Loop",
                "The agent is loaded, and Weaver Web knows of no loop installed for its talk, or the talk's own line was closed. Unload the agent on its page, then come back here and install a loop.".to_owned(),
            )]),
            Go::Link {
                words: "Open the agent's page",
                href: format!("/agents/{}", agent.as_ref().map_or("", AgentId::as_str)),
            },
        ),
        Step::Loop => {
            let agent = agent.as_ref().ok_or_else(|| {
                anyhow::anyhow!("the setup {} names no paired agent", setup.setup_id)
            })?;
            let (stage, go) = loops::stage(
                store,
                seams.reading.as_ref(),
                &session.person_id,
                agent,
                past.laid_id.as_deref(),
                look.pick.as_deref(),
            )
            .await?;
            (Stage::Loop(stage), go)
        }
        Step::Load => {
            let agent = agent.as_ref().ok_or_else(|| {
                anyhow::anyhow!("the setup {} names no paired agent", setup.setup_id)
            })?;
            if !past.started && !past.loaded {
                let (stage, go) =
                    start::stage(store, seams.reading.as_ref(), &session.person_id, agent).await?;
                (Stage::Start(stage), go)
            } else {
            let (parts, go) =
                loading(store, seams, &session.person_id, setup, agent, past).await?;
            (Stage::Load(parts), go.unwrap_or_else(onward))
            }
        }
        // The address of Make an agent leads to Talk's own; this is the
        // strip's link followed from a step before it.
        Step::Talk => (
            Stage::Later("The agent is loaded, and its line for talk is open."),
            Go::Link {
                words: "Talk",
                href: talk_href(agent.as_ref()),
            },
        ),
    };
    // **A held button waits on something no press here moves**, and so does
    // a running build: the step is read again until it can be taken.
    let polls = step == next && matches!(go, Go::Held { .. }) && step > Step::Model;
    let number = Step::ALL.iter().position(|s| *s == step).unwrap_or(0);
    Ok(Bench {
        here: "workbench",
        who: session.name.clone(),
        admin: true,
        chrome,
        agent: setup.name.clone(),
        setup_id: setup.setup_id.clone(),
        version: setup.version,
        tabs,
        step,
        number: number + 1,
        back: number
            .checked_sub(1)
            .map(|before| Step::ALL[before].href(&setup.setup_id)),
        go,
        swapped: false,
        refused: String::new(),
        polls,
        side,
        stage,
    })
}

/// Talk's address for the agent.
fn talk_href(agent: Option<&AgentId>) -> String {
    format!("/workbench/talk/{}", agent.map_or("", AgentId::as_str))
}

/// The agent a paired setup names.
fn agent_of(setup: &Setup) -> Option<AgentId> {
    setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse().ok())
}

/// **One part of Build as it draws.**
struct Part {
    name: &'static str,
    state: PartState,
    /// What it waits for, what it found, or why it stopped.
    said: String,
    progress: Option<super::models::Progress>,
    /// **The unload offered beside a load refused since the agent runs**:
    /// the agent it is asked of, and the run that is loaded.
    unload: Option<(String, String)>,
    /// **Read the grants again**, rendered, beside the agent's making where
    /// the connection's ceiling lacks `check-model` (Spec 7.2).
    grants: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::surfaces) enum PartState {
    Done,
    Now,
    Waits,
    Failed,
}

impl PartState {
    pub(in crate::surfaces) fn word(self) -> &'static str {
        match self {
            PartState::Done => "done",
            PartState::Now => "now",
            PartState::Waits => "waits",
            PartState::Failed => "stopped",
        }
    }

    pub(in crate::surfaces) fn hue(self) -> &'static str {
        match self {
            PartState::Done => "ok",
            PartState::Now => "hold flight",
            PartState::Waits => "",
            PartState::Failed => "fail",
        }
    }
}

const BUILD: &str = "Build it";
const CHECK: &str = "Check the model";

/// **Build's four parts and its button** (Spec 6.6), read from the rows, and
/// from memory what runs now. No button where every part is done.
async fn building(
    store: &Store,
    seams: &Seams,
    person: &str,
    setup: &Setup,
    past: &Past,
) -> anyhow::Result<(Vec<Part>, Option<Go>)> {
    use build::Part as At;
    let standing = seams.builds.standing(&setup.setup_id);
    let running = standing.as_ref().filter(|s| s.failed.is_none());
    let stopped = standing.as_ref().and_then(|s| {
        let (why, at) = s.failed.clone()?;
        Some((s.part, why, at))
    });
    // **A row written after the build stopped says more than its words.**
    let later = |at: chrono::DateTime<chrono::Utc>| stopped.as_ref().is_none_or(|(.., t)| at > *t);
    let stopped_at = |part: At| {
        stopped
            .as_ref()
            .filter(|(at, ..)| *at == part)
            .map(|(_, why, _)| why.clone())
    };
    let open = setup.state == "open";
    // One part's state by where the build is, with a failure's words.
    let part = |name, at: At, done: bool, said: &str| {
        let (state, said) = if done {
            (PartState::Done, String::new())
        } else if let Some(why) = stopped_at(at) {
            (PartState::Failed, why)
        } else if running.is_some_and(|s| s.part == at) {
            (PartState::Now, said.to_owned())
        } else {
            (PartState::Waits, String::new())
        };
        Part {
            name,
            state,
            said,
            progress: None,
            unload: None,
            grants: None,
        }
    };
    let mut ready = Part {
        name: "The model is ready on this server",
        state: PartState::Done,
        said: String::new(),
        progress: None,
        unload: None,
        grants: None,
    };
    let mut held = None;
    if open {
        let downloads = super::models::downloads(store, seams, &setup.setup_id).await?;
        let unread = store
            .members(setup, seams.boxes.as_ref())
            .await?
            .tuple()
            .err();
        if let Some(why) = downloads.failed {
            ready.state = PartState::Failed;
            ready.said = why;
            held = Some("The model is not on this server.");
        } else if let Some(unread) = unread {
            ready.state = PartState::Now;
            if downloads.progress.is_some() || !downloads.said.is_empty() {
                ready.said = downloads.said;
                ready.progress = downloads.progress;
                held = Some("The button opens when the model is ready.");
            } else {
                ready.name = "What the agent needs is known";
                ready.said = format!(
                    "Still to come: {}. If it does not come, look at the appliance's console.",
                    unread.join("; ")
                );
                held = Some("The button opens when nothing is still to come.");
            }
        }
    }
    let mut copied = part(
        "The model is copied to the appliance",
        At::Copy,
        !open,
        "The appliance copies each file and checks its digest.",
    );
    if open
        && let Some(t) = store.transfer_of(&setup.setup_id).await?
        && (copied.state != PartState::Failed || later(t.asked_at))
    {
        if t.state == "running" {
            copied.progress = super::confirm::copied(seams, setup, &t);
            if copied.state != PartState::Now {
                copied.state = PartState::Now;
                copied.said = "A copy begun earlier runs.".to_owned();
                held = Some("The button opens when the copy that runs has ended.");
            }
        } else if copied.state == PartState::Now {
        } else if matches!(t.state.as_str(), "failed" | "ended") {
            // A build this server no longer remembers: its row says why.
            copied.state = PartState::Failed;
            copied.said = build::copy_failed(&t);
        } else if let Some(why) = t.tuple_refused {
            copied.state = PartState::Failed;
            copied.said = build::copy_stopped(&why);
        }
    }
    let agent = agent_of(setup);
    let made = past.passed()
        || (!open && agent.as_ref().and_then(|a| seams.checks.carries(a)) == Some(true));
    let mut checked = part(
        "The model is checked there",
        At::Check,
        past.passed(),
        "The appliance reads the copy and compares it with what was picked.",
    );
    if !open
        && running.is_none()
        && let Some(check) = past.checked.as_ref().filter(|c| !c.passed())
        && (checked.state == PartState::Waits || later(check.answered_at))
    {
        checked.state = PartState::Failed;
        checked.said = super::confirm::check_said(check);
    }
    if !open && running.is_none() && past.unkept {
        checked.state = PartState::Failed;
        checked.said = crate::store::model_check::NOT_KEPT.to_owned();
    }
    let mut agent_made = part(
        "The appliance makes the agent",
        At::Made,
        made,
        "Its console shows each part of it. This takes some minutes.",
    );
    if agent_made.state == PartState::Now
        && agent
            .as_ref()
            .is_some_and(|a| seams.checks.takes(a).is_none())
    {
        agent_made.said = "The appliance is not connected to Weaver Web now. This goes on once it is. Look at its console if it stays so.".to_owned();
    }
    if !open
        && !made
        && let Some(agent) = &agent
    {
        agent_made.grants = grants_form(
            store,
            seams,
            person,
            agent,
            &setup.setup_id,
            running.is_some(),
        )
        .await?;
    }
    let parts = vec![ready, copied, agent_made, checked];
    let words = if open { BUILD } else { CHECK };
    let go = if past.passed() {
        None
    } else if running.is_some() {
        Some(Go::Held {
            words,
            why: "The build runs by itself. You can leave this page.".to_owned(),
        })
    } else if let Some(why) = held {
        Some(Go::Held {
            words,
            why: why.to_owned(),
        })
    } else {
        Some(Go::Submit(words))
    };
    Ok((parts, go))
}

/// **Read the grants again on Build** (Spec 7.2), where the connection's
/// ceiling lacks `check-model` and the person's grants on the agent carry
/// it, since a press without one is refused. A build that runs reads an
/// empty ceiling again by itself, so the form waits for its end there.
async fn grants_form(
    store: &Store,
    seams: &Seams,
    person: &str,
    agent: &AgentId,
    setup_id: &str,
    running: bool,
) -> anyhow::Result<Option<String>> {
    if seams.checks.takes(agent) != Some(true) || seams.checks.carries(agent) != Some(false) {
        return Ok(None);
    }
    if running {
        let row = store.agent(agent).await?;
        if row.is_none_or(|row| crate::surfaces::reading::live_ceiling(&row).is_empty()) {
            return Ok(None);
        }
    }
    let granted = store.verbs_on(person, agent).await?;
    Ok(granted
        .contains("check-model")
        .then(|| crate::surfaces::grants_again::form(agent.as_str(), &Step::Build.href(setup_id)))
        .flatten())
}

/// **Load's parts and its button** (Spec 6.6): what runs or stopped from
/// memory, and once loaded, from the row. No button where every part is done.
async fn loading(
    store: &Store,
    seams: &Seams,
    person: &str,
    setup: &Setup,
    agent: &AgentId,
    past: &Past,
) -> anyhow::Result<(Vec<Part>, Option<Go>)> {
    use build::Part as At;
    if past.loaded {
        seams.builds.settled(&setup.setup_id);
    }
    // **A load refused since the agent ran is said no more once an unload
    // ended**, whoever asked it and from whichever page.
    if let Some((_, at)) = seams.builds.ran_already(&setup.setup_id)
        && store.unloaded_since(agent, at).await?
    {
        seams.builds.settled(&setup.setup_id);
    }
    let standing = seams.builds.standing(&setup.setup_id);
    let running = standing.as_ref().is_some_and(|s| s.failed.is_none());
    // **The agent's own words take a grant on it** (Spec 2.13), which an
    // admin's setup pages do not.
    let wrote = match &standing {
        Some(s) if !s.wrote.is_empty() => match store.roles_on(person, agent).await?.is_empty() {
            true => "",
            false => s.wrote.as_str(),
        },
        _ => "",
    };
    // The unload a load refused `agent_running` asks for: offered where the
    // person can ask it, and otherwise who can.
    let (unload, told) = match &standing {
        Some(s) if s.runs && !past.loaded => {
            let granted = store.verbs_on(person, agent).await?;
            let row = store.agent(agent).await?;
            match row.is_some_and(|row| load::unloads(&granted, &row)) {
                true => {
                    let run = seams
                        .reading
                        .as_ref()
                        .and_then(|r| r.asker.run_loaded(agent));
                    let of = (agent.as_str().to_owned(), run.unwrap_or_default());
                    (Some(of), "")
                }
                false => (None, NO_UNLOAD),
            }
        }
        _ => (None, ""),
    };
    let part = |name, at: At, said: &str| {
        let here = standing.as_ref().filter(|s| s.part == at);
        let (state, said) = match (&standing, here) {
            _ if past.loaded => (PartState::Done, String::new()),
            (_, Some(s)) => match &s.failed {
                Some((why, _)) => (PartState::Failed, format!("{why}{told}{wrote}")),
                None => (PartState::Now, said.to_owned()),
            },
            (Some(s), None) if s.part > at && s.part <= At::Load => {
                (PartState::Done, String::new())
            }
            _ => (PartState::Waits, String::new()),
        };
        Part {
            name,
            state,
            said,
            progress: None,
            unload: unload.clone().filter(|_| state == PartState::Failed),
            grants: None,
        }
    };
    let mut line = Part {
        name: "Its line for talk is open",
        state: PartState::Waits,
        said: String::new(),
        progress: None,
        unload: None,
        grants: None,
    };
    if past.loaded {
        line.state = if past.talks {
            PartState::Done
        } else {
            PartState::Now
        };
        if !past.talks {
            line.said = "It connects by itself, in a minute or less. If it does not, look at the appliance's console.".to_owned();
        }
    }
    let parts = vec![
        part(
            "The agent's parts are valid together",
            At::Validate,
            "The appliance reads each part and starts nothing.",
        ),
        part(
            "The agent is loaded",
            At::Load,
            "The model moves into the cards. This can take some minutes.",
        ),
        line,
    ];
    let held = |why: &str| {
        Some(Go::Held {
            words: load::LOAD,
            why: why.to_owned(),
        })
    };
    let go = if past.loaded && past.talks {
        None
    } else if past.loaded {
        held("The agent is loaded. Waiting for its line for talk.")
    } else if running {
        held("The load runs by itself. You can leave this page.")
    } else if seams.reading.is_none() {
        held("This build of Weaver Web asks agents nothing.")
    } else {
        match store.agent(agent).await? {
            Some(row) => Some(load::go(&store.verbs_on(person, agent).await?, &row)),
            None => held("The agent's row could not be read."),
        }
    };
    Ok((parts, go))
}

/// **A step read again while it waits** (Spec 6.6), without refreshing the
/// session's last use. Where another step comes next now, the page goes
/// there; where Place's bounds came, it is drawn whole again; else what
/// moves and the button.
async fn now(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    ask: StepAsk,
) -> Response {
    let session =
        match crate::surfaces::gate::session_in_background(&store, &seams.policy, &headers).await {
            Ok(Some(session)) => session,
            Ok(None) => return crate::surfaces::record::NoSession.into_response(),
            Err(e) => return fault(e),
        };
    match store.is_admin(&session.person_id).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(e) => return fault(e),
    }
    if !crate::store::identity::is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, super::MALFORMED_SETUP).into_response();
    }
    let reads_start = ask.step.as_deref() == Some(START_SLUG);
    let step = if reads_start {
        Some(Step::Load)
    } else {
        ask.step.as_deref().and_then(Step::named)
    };
    let Some(step) = step else {
        return (StatusCode::BAD_REQUEST, NO_SUCH_STEP).into_response();
    };
    let setup = match store.setup(setup_id).await {
        Ok(Some(setup)) if setup.paired.is_some() => setup,
        Ok(_) => return super::refused(&super::Refusal::NoSuchSetup),
        Err(e) => return fault(e),
    };
    let read = bench(&store, seams, &session, &setup, None, &Look::default()).await;
    let bench = match read {
        Ok(bench) => bench,
        Err(e) => return fault(e),
    };
    // Load's first screen is read again as `start`, so that it is drawn whole
    // once gate-con has said which account it runs as, and left once done.
    let starting = matches!(bench.stage, Stage::Start(_));
    if bench.step != step
        || starting != reads_start
        || ((starting || step == Step::Place) && !bench.polls)
    {
        let to = format!("{MAKE}/{setup_id}");
        return (StatusCode::OK, [("HX-Redirect", to)]).into_response();
    }
    if starting {
        return match (StartNow {
            setup_id: bench.setup_id,
            go: bench.go,
            swapped: true,
        })
        .render()
        {
            Ok(html) => Html(html).into_response(),
            Err(e) => fault(e),
        };
    }
    let parts = match bench.stage {
        Stage::Build(parts) | Stage::Load(parts) => Some(parts),
        _ => None,
    };
    match (NowFragment {
        setup_id: bench.setup_id,
        step,
        polls: bench.polls,
        parts,
        go: bench.go,
        swapped: true,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// Load's first screen read again while its button is held.
#[derive(Template)]
#[template(path = "workbench_start_now.html")]
struct StartNow {
    setup_id: String,
    go: Go,
    swapped: bool,
}

/// What moves on a step, and its button beside it, out of band.
#[derive(Template)]
#[template(path = "workbench_now_alone.html")]
struct NowFragment {
    setup_id: String,
    step: Step,
    polls: bool,
    parts: Option<Vec<Part>>,
    go: Go,
    swapped: bool,
}

/// **A press's first gate** (Spec 2.13), as the older handlers': the setup's
/// shape, then the admin gate with its one refusal record.
async fn writes(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    setup_id: &str,
    action: &str,
) -> Result<(), Response> {
    if !crate::store::identity::is_setup_id(setup_id) {
        return Err((StatusCode::BAD_REQUEST, super::MALFORMED_SETUP).into_response());
    }
    let target = crate::store::audit::Target::Setup(setup_id);
    crate::surfaces::admin::writer(store, &seams.policy, headers, target, action)
        .await
        .map(|_| ())
}

/// **The press of Build** (Spec 6.6): the version the page read, then the
/// build begun in its own task, or refused where one runs. Each part keeps
/// its own handler's checks.
async fn build_pressed(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    fields: &[(String, String)],
) -> Response {
    if let Err(answer) = writes(&store, seams, &headers, setup_id, super::confirm::ACTION).await {
        return answer;
    }
    let (_, setup) = match super::declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let version = match fields {
        [(name, value)] if name == "version" => value.parse::<i64>().ok(),
        _ => None,
    };
    // **The version guards the copy alone**: Confirm moves it, and the step
    // redraws its parts and its button and not its form, so once the setup
    // is confirmed a press asks the check whatever version the form holds.
    if version.is_none() || (setup.state == "open" && version != Some(setup.version)) {
        return super::refused(&super::Refusal::Stale);
    }
    match build::begin(store, seams, headers, &setup, setup.version) {
        Ok(()) => onward(setup_id),
        Err(why) => (StatusCode::CONFLICT, why).into_response(),
    }
}

/// **The press of Load's Unload** (Spec 6.6), answered in its own place.
async fn unload_pressed(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    run: Option<String>,
) -> Response {
    if let Err(answer) = writes(&store, seams, &headers, setup_id, "unload").await {
        return answer;
    }
    let (_, setup) = match super::declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let (Some(agent), Some(reading)) = (agent_of(&setup), seams.reading.as_ref()) else {
        return super::refused(&super::Refusal::SetupUnpaired);
    };
    load::unload(&store, reading, &headers, &agent, run).await
}

/// Said beside a load refused since the agent runs, where this page cannot
/// ask the unload.
const NO_UNLOAD: &str = " You cannot press Unload here: your roles on this agent, or what the appliance takes now, do not carry it. A person who can presses it on the agent's page.";

/// Load's first screen in an address: its post and its read again.
const START_SLUG: &str = "start";

/// The post of a step whose act is the agent's: State, Loop or Load, whose
/// first screen's is its own (`starts`).
fn agent_route(seams: Seams, step: Step, starts: bool) -> axum::routing::MethodRouter<Store> {
    post(
        move |State(store): State<Store>,
              headers: HeaderMap,
              Path(setup): Path<String>,
              fields: Result<Form<Vec<(String, String)>>, FormRejection>| {
            let seams = seams.clone();
            async move {
                let answer = match fields {
                    Ok(Form(fields)) => {
                        let (store, headers) = (store.clone(), headers.clone());
                        agent_pressed(store, &seams, headers, &setup, (step, starts), &fields).await
                    }
                    Err(rejected) => rejected.into_response(),
                };
                answered(store, &seams, headers, &setup, step, answer).await
            }
        },
    )
}

/// **The press of State, Loop or Load** (Spec 6.6).
async fn agent_pressed(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    (step, starts): (Step, bool),
    fields: &[(String, String)],
) -> Response {
    let action = match step {
        Step::Load if starts => crate::surfaces::prepare_move::INSTALL_ACTION,
        Step::Loop => crate::surfaces::cycle_loops::INSTALL_ACTION,
        Step::Load => "load",
        _ => crate::surfaces::prepare_move::LAY_ACTION,
    };
    if let Err(answer) = writes(&store, seams, &headers, setup_id, action).await {
        return answer;
    }
    let (_, setup) = match super::declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let (Some(agent), Some(reading)) = (agent_of(&setup), seams.reading.as_ref()) else {
        return super::refused(&super::Refusal::SetupUnpaired);
    };
    let answer = match step {
        Step::Loop => loops::press(&store, reading, &headers, setup_id, &agent, fields).await,
        Step::Load if starts => start::press(&store, reading, &headers, &agent, fields).await,
        Step::Load => {
            let builds = &seams.builds;
            load::press(&store, reading, builds, &headers, setup_id, &agent).await
        }
        _ => state::lay(&store, reading, &headers, &agent, fields).await,
    };
    match answer {
        None => onward(setup_id),
        Some(refusal) => refusal,
    }
}

const USE_MODEL: &str = "Use this model";
const USE_PLACE: &str = "Use this placement";

/// A path's last part, as a person knows a model's file.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// **The model and its precision, for the strip**: its file's name without
/// the ending, and the precision after it where the name does not say it.
fn model_said(decoder: &SetupModel) -> String {
    let name = file_name(&decoder.choice);
    let name = name.strip_suffix(".gguf").unwrap_or(name);
    match super::models::precision_of(decoder) {
        Some(p) if !name.to_lowercase().contains(&p.to_lowercase()) => format!("{name}, {p}"),
        _ => name.to_owned(),
    }
}

/// `card 0`, or `cards 0, 1`.
fn cards_said(cards: &[i32]) -> String {
    let named: Vec<String> = cards.iter().map(i32::to_string).collect();
    match named.len() {
        0 => "no card".to_owned(),
        1 => format!("card {}", named[0]),
        _ => format!("cards {}", named.join(", ")),
    }
}

fn model_kept(models: &[SetupModel]) -> Vec<(&'static str, String)> {
    let mut kept = Vec::new();
    for m in models {
        kept.push((
            if m.role == "decoder" {
                "Model"
            } else {
                "Adapter"
            },
            m.choice.clone(),
        ));
        kept.push(("From", format!("{} at {}", m.repository, m.commit)));
        if let Some(precision) = super::models::precision_of(m) {
            kept.push(("Precision", precision));
        }
    }
    kept
}

fn offers_any(decoders: &Decoders, models: &[SetupModel]) -> bool {
    models.iter().any(|m| m.role == "decoder")
        || !decoders.held.is_empty()
        || decoders.listing.as_ref().is_some_and(|l| {
            l.trouble.is_none()
                && l.gated.is_none()
                && l.choices.iter().any(|c| c.missing.is_none())
        })
}

fn model_stage(decoders: Decoders, models: &[SetupModel], look: &Look) -> ModelStage {
    let picked = models
        .iter()
        .find(|m| m.role == "decoder")
        .map(|m| pick_value(&m.repository, &m.commit, &m.choice));
    let mut held: Vec<Offer> = decoders
        .held
        .into_iter()
        .map(|d| {
            let value = pick_value(&d.repository, &d.commit, &d.choice);
            Offer {
                chosen: picked.as_ref() == Some(&value),
                value,
                name: file_name(&d.choice).to_owned(),
                said: format!(
                    "{}, {}, up to {} tokens, from {}",
                    d.precision, d.size, d.most, d.repository
                ),
                missing: None,
            }
        })
        .collect();
    // **The decoder picked is always listed**, its download still running or
    // failed, so the step opened again shows what it holds.
    if let Some(d) = models.iter().find(|m| m.role == "decoder")
        && !held.iter().any(|h| h.chosen)
    {
        held.insert(
            0,
            Offer {
                value: pick_value(&d.repository, &d.commit, &d.choice),
                name: file_name(&d.choice).to_owned(),
                said: match d.pull_state.as_str() {
                    "queued" | "running" => format!("downloading, from {}", d.repository),
                    "verified" => format!("picked, from {}", d.repository),
                    state => format!("its download {state}: pick it again to try once more"),
                },
                chosen: true,
                missing: None,
            },
        );
    }
    let picked_said = held.iter().position(|h| h.chosen);
    let looked = decoders.listing.map(|l| {
        let commit = l.commit.clone().unwrap_or_default();
        let shut = l.gated.is_some();
        Looked {
            title: format!("{} at {}", l.repository, l.revision),
            trouble: l.trouble,
            accept: l.gated.map(|g| (g.accept, g.again)),
            offers: if shut {
                Vec::new()
            } else {
                l.choices
                    .into_iter()
                    .map(|c| {
                        let value = pick_value(&l.repository, &commit, &c.name);
                        Offer {
                            chosen: picked.as_ref() == Some(&value),
                            value,
                            said: format!(
                                "{}, {} part{}",
                                c.size,
                                c.parts,
                                if c.parts == 1 { "" } else { "s" }
                            ),
                            name: c.name,
                            missing: c.missing,
                        }
                    })
                    .collect()
            },
        }
    });
    // **One radio stands for the pick**: the listing's, which is drawn first,
    // where it holds the one picked.
    if let (Some(at), Some(l)) = (picked_said, looked.as_ref())
        && l.offers.iter().any(|o| o.chosen)
    {
        held[at].chosen = false;
    }
    ModelStage {
        held,
        looked,
        repository: look.repository.clone().unwrap_or_default(),
        revision: look.revision.clone().unwrap_or_else(|| "main".to_owned()),
        adapter: models
            .iter()
            .find(|m| m.role == "adapter")
            .map(|m| file_name(&m.choice).to_owned()),
    }
}
