//! conforms: web-a-draft-pair-is-saved-as-an-object-only-where-its-asks-are-its-legs
//! conforms: web-an-objects-pass-is-recorded-only-against-its-own-files
//! conforms: web-code-needs-a-drawn-step-for-a-new-save
//!
//! **A draft pair of Claude Code's saved as an object, and its test run**
//! (Spec 6.3; the checkpoint's act C2). Two paths, mounted with Claude
//! Code's asks and nowhere else ([`routes`], from
//! [`super::claude_code::routes`]), so while the switch is off each answers
//! 404 and nothing is dialed.
//!
//! **`POST /agents/{agent}/loop/objects`** saves the pair `<name>.py` and
//! `test_<name>.py` of the drafts folder as the next version of the object
//! `<name>`, with the card the form declares. Its order is a save's, then
//! the asks', then the save's again:
//! 1. the agent's identity and the form parsed, the name and the card
//!    checked, with no record (400);
//! 2. the session;
//! 3. the grant on the agent, as a loop's save reads it: none answers as an
//!    unknown agent (404), one without `operator` is 403, each one refusal
//!    record, before the agent is resolved;
//! 4. the agent resolved (404);
//! 5. **code needs a drawn step** (the board as the business process,
//!    child 5): a name no object version of the agent bears and no standing
//!    step bears is refused, 422 with no record, as the pair's other
//!    refusals, before anything is read; an object saved before stands, so
//!    its next version saves as it did;
//! 6. the `read` of the Python, then the `read` of the test, and where the
//!    form names the run that wrote them, that run's `run`, each through
//!    Claude Code's ask core with its own records;
//! 7. each file refused where it holds a carriage return, since its test
//!    runs the drafts as they stand and a CRLF folded at the save would
//!    never match them, then judged as a wire file is, the test within
//!    1 MiB; where a
//!    run is named, both files must be among what it wrote, at the digests
//!    of the bytes read, and the object takes the digest of the prompt the
//!    run answered; the Python scanned against the legs
//!    ([`crate::store::loop_object::scan`]); a refusal saves nothing;
//! 8. the save, its first record naming the object's name, its hash and its
//!    byte counts, landing only where the version the person read of that
//!    object is still its head.
//!
//! **`POST /agents/{agent}/loop/objects/{object}/test`** asks
//! `weaver-wire-test` to run the version's test, named by the object's
//! name, and records the runner's answer against the version only where
//! the two files it ran are the version's own, by their digests
//! ([`Store::record_object_test`]): a test of other bytes, the drafts
//! folder changed since the save among them, records nothing and says so.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use base64::Engine;

use crate::claude::asks::{Answer, Ask, ConsoleAsk, TestAsk, TestState};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_object::{
    Card, DraftHeld, Leg, NewObject, Symbol, TEST_MOST, TestRun, check_step_name, draft_held, scan,
};
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::claude_code::{Seams, asked_then};
use crate::surfaces::cycle_loop::{judged, judged_as, landed_answer, percent_decoded, version_of};
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{not_found, session_of};

/// The path a draft pair is saved through as an object.
pub const OBJECTS_PATH: &str = "/agents/{agent}/loop/objects";

/// The path an object version's test is run through.
pub const TEST_PATH: &str = "/agents/{agent}/loop/objects/{object}/test";

/// The form's refusal: not exactly its seven fields, each once.
/// **A draft holding a carriage return is refused, never folded** (Spec
/// 6.3): its test runs the drafts folder's files as they stand, so a CRLF
/// the save stored as LF would never match the bytes tested, and the
/// version could never pass.
pub const DRAFT_CARRIAGE_RETURN: &str = "holds a carriage return; an object's test runs the drafts as they stand, so a draft is saved only with line feeds alone. Have Claude Code write it again with line feeds.";

pub const NOT_THE_OBJECT_FORM: &str = "The form names the object, its symbol, its two ends, its legs, the version you read and the run that wrote it, each once.";

/// **What a save is told where its card's wires leave it incomplete**,
/// before what it lacks.
pub const DRAFT_LACKS: &str = "The step's card is not complete as an object's, so no draft is saved as its object yet. It lacks:";

/// A save refused before the pair is read: its hash is not yet known.
pub const OBJECT_REFUSED_ACTION: &str = "object save from a draft";

/// A test refused before it is asked.
pub const TEST_REFUSED_ACTION: &str = "object test";

/// The most bytes the legs' field holds.
const LEGS_FIELD_MOST: usize = 64 << 10;

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let saving = seams.clone();
    Router::new()
        .route(
            OBJECTS_PATH,
            post(
                move |State(store): State<Store>,
                      Path(agent): Path<String>,
                      headers: HeaderMap,
                      body: Bytes| {
                    let seams = saving.clone();
                    async move { save(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            TEST_PATH,
            post(
                move |State(store): State<Store>,
                      Path((agent, object)): Path<(String, String)>,
                      headers: HeaderMap,
                      body: Bytes| {
                    let seams = seams.clone();
                    async move { test(store, &seams, headers, agent, object, body).await }
                },
            ),
        )
}

/// **The object's form, parsed and checked with no record.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectForm {
    pub name: String,
    pub card: Card,
    pub version: i32,
    /// The run that wrote the pair, by its `cr-` identity, where named.
    pub run: Option<String>,
}

/// **The legs as the form writes them**: one leg a line, its five members
/// split by `|` in the order condition, verb, noun, ask, keeps entry, each
/// trimmed; blank lines skipped. A member holding `|` cannot be written
/// here.
pub fn legs_of(field: &str) -> Result<Vec<Leg>, String> {
    let mut legs = Vec::new();
    for (n, line) in field.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let members: Vec<&str> = line.split('|').map(str::trim).collect();
        let [when, verb, noun, ask, keeps] = members.as_slice() else {
            return Err(format!(
                "Line {} of the legs does not hold five members split by |: condition | verb | noun | ask | keeps.",
                n + 1
            ));
        };
        legs.push(Leg {
            when: (*when).to_owned(),
            verb: (*verb).to_owned(),
            noun: (*noun).to_owned(),
            ask: (*ask).to_owned(),
            keeps: (*keeps).to_owned(),
        });
    }
    Ok(legs)
}

/// Whether `run` is a run's identity: `cr-` and 16 lowercase hex digits.
fn is_run(run: &str) -> bool {
    run.len() == 19
        && run.starts_with("cr-")
        && run[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **The object's form, parsed with no record**: `name`, `symbol`, `from`,
/// `to`, `legs`, `version` and `run`, each once and no other, each value
/// UTF-8; the name and the card checked, the run empty or a run's identity.
pub fn parse_object(body: &[u8]) -> Result<ObjectForm, String> {
    const FIELDS: [&[u8]; 7] = [
        b"name", b"symbol", b"from", b"to", b"legs", b"version", b"run",
    ];
    let mut values: [Option<String>; 7] = Default::default();
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let Some(slot) = FIELDS.iter().position(|f| *f == name) else {
            return Err(NOT_THE_OBJECT_FORM.to_owned());
        };
        if values[slot].is_some() {
            return Err(NOT_THE_OBJECT_FORM.to_owned());
        }
        let decoded = percent_decoded(value).ok_or_else(|| NOT_THE_OBJECT_FORM.to_owned())?;
        let text = String::from_utf8(decoded).map_err(|_| NOT_THE_OBJECT_FORM.to_owned())?;
        values[slot] = Some(text);
    }
    let [
        Some(name),
        Some(symbol),
        Some(from),
        Some(to),
        Some(legs),
        Some(version),
        Some(run),
    ] = values
    else {
        return Err(NOT_THE_OBJECT_FORM.to_owned());
    };
    check_step_name(&name).map_err(|e| e.0)?;
    let Some(symbol) = Symbol::of(&symbol) else {
        return Err("The symbol is not process, decision or in_out.".to_owned());
    };
    if legs.len() > LEGS_FIELD_MOST {
        return Err("The legs are longer than 64 KiB.".to_owned());
    }
    let card = Card {
        symbol,
        from,
        to,
        legs: legs_of(&legs.replace("\r\n", "\n"))?,
    };
    // **Its shape alone** (CodeRabbit on #384, round 4; Spec 6.3): each
    // part it writes is a field, but an end or a leg may be missing, since
    // the save reports what it lacks together once the person's grant
    // stands and the wires have given what they give.
    card.check_step().map_err(|e| e.0)?;
    let version = version_of(version.as_bytes())?;
    let run = match run.as_str() {
        "" => None,
        r if is_run(r) => Some(r.to_owned()),
        _ => return Err("The run is not a run's identity, cr- and 16 hex digits.".to_owned()),
    };
    Ok(ObjectForm {
        name,
        card,
        version,
        run,
    })
}

/// **The grant, before the agent is resolved**, as a loop's save reads it:
/// none answers as an unknown agent, one without `operator` is 403, each
/// with one refusal record naming the object's version.
async fn granted(
    store: &Store,
    session: &Session,
    id: &AgentId,
    object_id: &str,
    action: &str,
) -> Result<(), Response> {
    let roles = store
        .roles_on(&session.person_id, id)
        .await
        .map_err(fault)?;
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent saves or tests its objects",
        ))
    } else {
        None
    };
    let Some((status, why)) = refused else {
        return Ok(());
    };
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    Err(
        match store
            .audit_refusal(principal, Target::Object(object_id), action, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// **An answer said**: its status and its one sentence, made a response
/// where it is given.
type Said = (StatusCode, String);

/// A file's bytes from a `read` answer, or what to answer instead.
fn read_bytes(answer: Answer, which: &str) -> Result<Vec<u8>, Said> {
    match answer {
        Answer::File { bytes, .. } => base64::engine::general_purpose::STANDARD
            .decode(bytes.as_bytes())
            .map_err(|_| {
                (
                    StatusCode::BAD_GATEWAY,
                    format!(
                        "Claude Code's service answered {which} in a form that is not base64. Nothing was saved."
                    ),
                )
            }),
        Answer::Refused { word, message } => Err(unsaved(format!(
            "Claude Code's service refused to read {which} ({word}): {message}"
        ))),
        _ => Err((
            StatusCode::BAD_GATEWAY,
            format!(
                "Claude Code's service answered the read of {which} with no file. Nothing was saved."
            ),
        )),
    }
}

/// **What a save or a draft under a name no step bears is refused with**,
/// here and on the drafts page (`loop_hand`): no page draws a step, so no
/// object of a new name is made here (the operator's word of 2026-12-30).
pub const NO_STEP_DRAWN: &str = "This loop has no step of this name. No new step can be made here. Change a step that is here, or save a whole loop as a wire file.";

/// A refusal of the pair's: 422, nothing saved.
fn unsaved(why: impl std::fmt::Display) -> Said {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{why} Nothing was saved."),
    )
}

async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let form = match parse_object(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let object_id = match store.mint_key("ob").await {
        Ok(object_id) => object_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(&store, &session, &id, &object_id, OBJECT_REFUSED_ACTION).await {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    match drawn(&store, &id, &form.name).await {
        Ok(true) => {}
        Ok(false) => return unsaved(NO_STEP_DRAWN).into_response(),
        Err(e) => return fault(e),
    }
    // **A card its wires do not complete is refused before the reads**
    // (CodeRabbit on #384, round 3), each lack said; the save reads the
    // wires again when the pair is in hand.
    if let Err(answer) = wired(&store, &id, &form).await {
        return answer;
    }
    let ask = ConsoleAsk::Claude(Ask::Read {
        path: format!("{}.py", form.name),
        agent: Some(id.as_str().to_owned()),
    });
    let (next_store, next_seams, next_headers) = (store.clone(), seams.clone(), headers.clone());
    let next_agent = id.as_str().to_owned();
    asked_then(store, seams, &headers, ask, move |_, _, answer| {
        Box::pin(async move {
            let python = match read_bytes(answer, "the Python") {
                Ok(raw) => raw,
                Err(said) => return said.into_response(),
            };
            let ask = ConsoleAsk::Claude(Ask::Read {
                path: format!("test_{}.py", form.name),
                agent: Some(next_agent.clone()),
            });
            let (store, seams, headers) = (next_store.clone(), next_seams.clone(), next_headers);
            asked_then(
                next_store,
                &next_seams,
                &headers.clone(),
                ask,
                move |session, _, answer| {
                    Box::pin(async move {
                        let test = match read_bytes(answer, "the test") {
                            Ok(raw) => raw,
                            Err(said) => return said.into_response(),
                        };
                        match form.run.clone() {
                            None => {
                                landed(
                                    store, session, id, agent, object_id, form, python, test, None,
                                )
                                .await
                            }
                            Some(run) => {
                                let by_hand =
                                    match store.draft_writes_since_run(id.as_str(), &run).await {
                                        Ok(by_hand) => by_hand,
                                        Err(e) => return fault(e),
                                    };
                                let ask = ConsoleAsk::Claude(Ask::Run { run, since: 0 });
                                let last = store.clone();
                                asked_then(
                                    store,
                                    &seams,
                                    &headers,
                                    ask,
                                    move |session, _, answer| {
                                        Box::pin(async move {
                                            let prompt = match prompt_of(
                                                &form.name, &python, &test, answer, &by_hand,
                                            ) {
                                                Ok(prompt) => prompt,
                                                Err(said) => return said.into_response(),
                                            };
                                            landed(
                                                last,
                                                session,
                                                id,
                                                agent,
                                                object_id,
                                                form,
                                                python,
                                                test,
                                                Some(prompt),
                                            )
                                            .await
                                        })
                                    },
                                )
                                .await
                            }
                        }
                    })
                },
            )
            .await
        })
    })
    .await
}

/// **Whether code may be saved under the name**: an object of the agent
/// bears it already, saved before and standing, or a standing step does.
/// **The form's card with each end it leaves empty taken from its step's
/// wires** (CodeRabbit on #384, rounds 3 and 4; Spec 6.3): the wires
/// standing whose ends stand, read now, never stored on the step's card;
/// then the card read whole ([`draft_held`]): 422 with every part it
/// lacks together, or with the first rule the filled card fails, its
/// length among them, never a fault.
async fn wired(store: &Store, id: &AgentId, form: &ObjectForm) -> Result<Card, Response> {
    let filled = if form.card.from.is_empty() || form.card.to.is_empty() {
        let wires = store.wires_whose_ends_stand(id).await.map_err(fault)?;
        crate::store::loop_diagram::with_wired_ends(&form.card, &form.name, &wires)
    } else {
        form.card.clone()
    };
    match draft_held(&form.name, &form.card, &filled) {
        DraftHeld::Takes => Ok(filled),
        DraftHeld::Lacks(lacks) => {
            Err(unsaved(format!("{DRAFT_LACKS} {}", lacks.join(" "))).into_response())
        }
        DraftHeld::Refused(said) => Err(unsaved(said).into_response()),
    }
}

pub(super) async fn drawn(store: &Store, id: &AgentId, name: &str) -> anyhow::Result<bool> {
    Ok(store.object_named(id, name).await? || store.step_stands(id, name).await?)
}

/// **The prompt's digest a run answered**, where the run wrote both files
/// of the pair at the digests of the bytes read, a file a person saved
/// since the run's send not counted as the run's (`by_hand`); else the
/// answer to give.
fn prompt_of(
    name: &str,
    python: &[u8],
    test: &[u8],
    answer: Answer,
    by_hand: &[(String, String)],
) -> Result<String, Said> {
    let (files, prompt) = match answer {
        Answer::Run {
            files,
            prompt_sha256,
            ..
        } => (
            crate::store::draft_write::by_hand_removed(files, by_hand),
            prompt_sha256,
        ),
        Answer::Refused { word, message } => {
            return Err(unsaved(format!(
                "Claude Code's service refused to read the run ({word}): {message}"
            )));
        }
        _ => {
            return Err((
                StatusCode::BAD_GATEWAY,
                "Claude Code's service answered the run's read with no run. Nothing was saved."
                    .to_owned(),
            ));
        }
    };
    let wrote = |path: String, bytes: &[u8]| {
        let sha256 = crate::claude::fixtures::sha256(bytes);
        files
            .iter()
            .any(|f| f.path == path && f.sha256.as_deref() == Some(sha256.as_str()))
    };
    if !(wrote(format!("{name}.py"), python) && wrote(format!("test_{name}.py"), test)) {
        return Err(unsaved(
            "The run named did not write both files of the pair as they now stand; name the run that wrote them, or none.",
        ));
    }
    prompt.ok_or_else(|| {
        unsaved(
            "The run names no prompt's digest: Claude Code's service is older than this server; name no run.",
        )
    })
}

/// **The pair judged, scanned and saved.**
#[allow(clippy::too_many_arguments)]
async fn landed(
    store: Store,
    session: Session,
    id: AgentId,
    agent: String,
    object_id: String,
    form: ObjectForm,
    python: Vec<u8>,
    test: Vec<u8>,
    prompt: Option<String>,
) -> Response {
    for (said, raw) in [("The Python", &python), ("The test", &test)] {
        if raw.contains(&b'\r') {
            return unsaved(format!("{said} {DRAFT_CARRIAGE_RETURN}")).into_response();
        }
    }
    let python = match judged(python) {
        Ok(text) => text,
        Err(why) => return unsaved(format!("The Python: {why}")).into_response(),
    };
    let test = match judged_as(test, TEST_MOST, "a test") {
        Ok(text) => text,
        Err(why) => return unsaved(format!("The test: {why}")).into_response(),
    };
    // **The ends read at the save** (CodeRabbit on #384, round 3): the
    // step's wires standing now give each end its card leaves empty, before
    // the first record, which names the object's hash.
    let card = match wired(&store, &id, &form).await {
        Ok(card) => card,
        Err(answer) => return answer,
    };
    if let Err(why) = scan(&form.name, &python, &card) {
        return unsaved(why.0).into_response();
    }
    let object = NewObject {
        name: &form.name,
        card: &card,
        python: &python,
        test: &test,
        prompt_sha256: prompt.as_deref(),
    };
    let first = match store
        .object_save_first(&session.person_id, &object_id, &object)
        .await
    {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let saved = store
        .save_object(
            session.session_id,
            &session.person_id,
            &id,
            form.version,
            &object_id,
            &object,
            &first,
        )
        .await;
    // **A saved version lands on the panes page**, whose objects pane
    // holds its Test.
    match saved {
        Ok(Saved::Done { .. }) => (
            StatusCode::SEE_OTHER,
            [(
                header::LOCATION,
                super::loop_page::PANES_PATH.replace("{agent}", &agent),
            )],
        )
            .into_response(),
        other => landed_answer(&store, &agent, &first, other).await,
    }
}

async fn test(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    object: String,
    body: Bytes,
) -> Response {
    let shaped = object.len() == 19
        && object.starts_with("ob-")
        && object[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_agent_id(&agent) || !shaped {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the object asked for is not of its identity's shape",
        )
            .into_response();
    }
    if !body.is_empty() {
        return (StatusCode::BAD_REQUEST, "a test's form carries nothing").into_response();
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(&store, &session, &id, &object, TEST_REFUSED_ACTION).await {
        return answer;
    }
    let version = match store.object_version(&id, &object).await {
        Ok(Some(version)) => version,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let ask = ConsoleAsk::Test(TestAsk::Test {
        draft: version.name.clone(),
        agent: Some(id.as_str().to_owned()),
    });
    let recording = store.clone();
    asked_then(store, seams, &headers, ask, move |session, ask_id, answer| {
        Box::pin(async move {
            let Answer::Tested {
                state,
                exit,
                millis,
                output,
                python,
                wire_sha256,
                test_sha256,
                ..
            } = answer
            else {
                return match answer {
                    Answer::Refused { word, message } => (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        format!("The runner refused the test ({word}): {message} Nothing was recorded."),
                    )
                        .into_response(),
                    _ => (
                        StatusCode::BAD_GATEWAY,
                        "The runner answered the test with no result. Nothing was recorded.",
                    )
                        .into_response(),
                };
            };
            let (Some(python), Some(wire_sha256), Some(test_sha256)) =
                (python, wire_sha256, test_sha256)
            else {
                return (
                    StatusCode::BAD_GATEWAY,
                    "The runner names no Python or digests: it is older than this server. Nothing was recorded.",
                )
                    .into_response();
            };
            let word = match state {
                TestState::Passed => "passed",
                TestState::Failed => "failed",
                TestState::Cut => "cut",
            };
            let run = TestRun {
                state: word,
                exit,
                millis,
                python: &python,
                python_sha256: &wire_sha256,
                test_sha256: &test_sha256,
            };
            match recording
                .record_object_test(&ask_id, &id, &version, &session.person_id, &run)
                .await
            {
                Ok(true) if state == TestState::Passed => (
                    StatusCode::SEE_OTHER,
                    [(
                        header::LOCATION,
                        super::loop_page::PANES_PATH.replace("{agent}", &agent),
                    )],
                )
                    .into_response(),
                Ok(true) => (
                    StatusCode::OK,
                    format!(
                        "The test of {} version {} ended {word}{}, under Python {python}, and is recorded. Its output's tail:\n\n{output}",
                        version.name,
                        version.version,
                        exit.map(|e| format!(" with exit {e}")).unwrap_or_default(),
                    ),
                )
                    .into_response(),
                Ok(false) => (
                    StatusCode::CONFLICT,
                    format!(
                        "The drafts folder's {0}.py and test_{0}.py are not version {1}'s: the test ran on other bytes, and nothing was recorded.",
                        version.name, version.version
                    ),
                )
                    .into_response(),
                Err(e) => fault(e.context("the test's result could not be recorded")),
            }
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A run is not credited with a person's save made while it ran**:
    /// the run lists both files at the bytes now standing, and the
    /// prompt's digest is answered only where no save since its send names
    /// either (the Planner's round on #440, 2026-12-12).
    ///
    /// Perturbation (measured 2026-12-12): take the run's files whole, and
    /// a pair the person wrote is credited to the run.
    #[test]
    fn a_run_is_not_credited_with_a_persons_save() {
        let (python, test) = (b"code\n".as_slice(), b"test\n".as_slice());
        let sha = |b: &[u8]| crate::claude::fixtures::sha256(b);
        let run = || -> Answer {
            serde_json::from_value(serde_json::json!({"run": {
                "run": "cr-0123456789abcdef", "state": "done", "exit": 0,
                "files": [
                    {"path": "put_turn.py", "size": 5, "sha256": sha(python)},
                    {"path": "test_put_turn.py", "size": 5, "sha256": sha(test)},
                ],
                "prompt_sha256": "p".repeat(64),
                "events_next": 0, "events_dropped": 0,
            }}))
            .unwrap()
        };
        assert_eq!(
            prompt_of("put_turn", python, test, run(), &[]).unwrap(),
            "p".repeat(64)
        );
        let by_hand = [("put_turn.py".to_owned(), sha(python))];
        assert!(prompt_of("put_turn", python, test, run(), &by_hand).is_err());
        // A save of other bytes, since overwritten by the run, takes
        // nothing out.
        let by_hand = [("put_turn.py".to_owned(), sha(b"other\n"))];
        assert!(prompt_of("put_turn", python, test, run(), &by_hand).is_ok());
    }

    fn body(legs: &str, run: &str) -> String {
        format!("name=put_turn&symbol=process&from=gate&to=decoder&legs={legs}&version=0&run={run}")
    }

    /// **The form names its seven fields once each**, the legs a line each
    /// split by `|`, the run empty or a run's identity.
    #[test]
    fn the_object_form_is_parsed_and_checked() {
        let form = parse_object(body("always+%7C+put+%7C+turn+%7C+decode+%7C+none", "").as_bytes())
            .unwrap();
        assert_eq!(form.name, "put_turn");
        assert_eq!(form.card.legs.len(), 1);
        assert_eq!(form.card.legs[0].ask, "decode");
        assert_eq!(form.run, None);
        let run = format!("cr-{}", "a".repeat(16));
        let form = parse_object(
            body(
                "always|read|room|fullness|none%0D%0A%0D%0Aalways|put|turn|decode|none",
                &run,
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(form.card.legs.len(), 2);
        assert_eq!(form.run, Some(run));
        // **A card missing a part is of the form's shape** (CodeRabbit on
        // #384, round 4): no leg and no ends parse, and the save says what
        // it lacks, together, once the grant stands.
        let bare = parse_object(
            body("", "")
                .replace("from=gate", "from=")
                .replace("to=decoder", "to=")
                .as_bytes(),
        )
        .expect("a card missing its parts is of the shape");
        assert!(bare.card.legs.is_empty() && bare.card.no_ends());
        for bad in [
            body("always|put|turn|decode", ""),
            body("always|put|turn|send|none", ""),
            body("always|put|turn|decode|none", "cr-xyz"),
            body("always|put|turn|decode|none", "").replace("from=gate", "from=+gate"),
            body("always|put|turn|decode|none", "").replace("from=gate", "from=a%09b"),
            format!("{}&name=other", body("always|put|turn|decode|none", "")),
            body("always|put|turn|decode|none", "").replace("name=put_turn", "name=on_turn"),
            body("always|put|turn|decode|none", "").replace("symbol=process", "symbol=fork"),
            body("always|put|turn|decode|none", "").replace("&run=", "&text="),
        ] {
            assert!(parse_object(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}
