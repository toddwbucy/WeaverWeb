//! conforms: web-a-draft-is-written-by-hand-only-over-the-bytes-shown
//! conforms: web-a-drafts-file-names-who-last-wrote-it
//!
//! **A step's code and its test, read, written and tested by hand** (Spec
//! 6.3; the operator's ruling 3 of 2026-12-12): a person opens a drawn
//! step's or a saved object's pair in the agent's drafts folder, edits a
//! line or replaces the whole file, saves it, and runs its test. The files
//! are the same ones Claude Code's session writes, in the agent's one
//! drafts folder, with no lock between the person and the session: a save
//! carries the digest of the bytes the page showed, and the service writes
//! only over those bytes (the `write` ask, Spec 2.16), so a file changed
//! since is never overwritten unseen.
//!
//! Three paths, mounted with the drafts' paths ([`routes`], from
//! [`super::claude_code::drafts_routes`]), so wherever both sockets are
//! named, whether Claude Code's column is on or off (the operator's ruling
//! 2 of 2026-12-12). Each takes one order: a save's form parsed first, as
//! an object's save parses its own, with no record (400, or 422 for a
//! lone carriage return); the name's shape (400); the session; the grant on the agent, `operator`, none answering as an
//! unknown agent (404) and one without `operator` 403, each one refusal
//! record; the agent resolved (404); **a drawn step or a saved object
//! bearing the name** (422 with no record, as the object save refuses);
//! then the asks, each through Claude Code's ask core with its own
//! records.
//!
//! - **`GET /agents/{agent}/loop/drafts/{name}`** reads `<name>.py` and
//!   `test_<name>.py` and shows each in a whole-file editor, with its size,
//!   its digest and **who last wrote it where the server knows it**
//!   ([`Store::draft_last_writer`]): a person's save here, or a turn of
//!   Claude Code's column, else "changed outside Weaver Web". A file that
//!   stands not is shown empty, to be made by its first save.
//! - **`POST /agents/{agent}/loop/drafts/{name}`** writes one of the two,
//!   `wire` or `test`, over the digest the page showed (or `absent`). The
//!   browser's line breaks are folded to line feeds, since a textarea posts
//!   each as a carriage return and a line feed; a carriage return left
//!   alone is refused. A file changed since answers 409 with the file as
//!   it stands now beside the person's text, unsaved.
//! - **`POST /agents/{agent}/loop/drafts/{name}/test`** runs the pair's
//!   test through `weaver-wire-test` and shows its answer. It is recorded
//!   against the object's head version only where the two files it ran are
//!   that version's own ([`Store::record_object_test`]); otherwise nothing
//!   is recorded, and the page says so.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use sha2::Digest as _;

use crate::claude::asks::{Answer, Ask, ConsoleAsk, TestAsk, TestState};
use crate::claude::drafts::{WRITE_BOUND, hex};
use crate::claude::tester;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::draft_write::LastWriter;
use crate::store::identity::is_agent_id;
use crate::store::loop_object::{TestRun, check_step_name};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::claude_code::{NoAnswer, Seams, asked_then};
use crate::surfaces::cycle_loop::percent_decoded;
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{not_found, session_of};

/// The draft page's path.
pub const DRAFT_PATH: &str = "/agents/{agent}/loop/drafts/{name}";
/// The path a draft pair's test is run through from the draft page.
pub const DRAFT_TEST_PATH: &str = "/agents/{agent}/loop/drafts/{name}/test";

pub use super::loop_object::NO_STEP_DRAWN;

/// What is recorded where a draft's page or write is refused for its grant.
pub const DRAFT_REFUSED_ACTION: &str = "draft by hand";
/// What a person without `operator` is told.
pub const OPERATOR_ONLY: &str =
    "only a person holding operator on the agent reads, writes or tests its drafts";
/// The form's refusal.
pub const NOT_THE_DRAFT_FORM: &str =
    "The form names the file (wire or test), the digest the page showed and the text, each once.";
/// A carriage return the browser's line breaks do not account for.
pub const LONE_CARRIAGE_RETURN: &str = "The text holds a carriage return that is not part of a line break; a draft is saved with line feeds alone. Nothing was saved.";
/// Where the server knows of no write that left the bytes a file holds.
pub const CHANGED_OUTSIDE: &str = "changed outside Weaver Web";
/// What a file that stands not is said to be.
pub const NO_FILE_YET: &str = "no file stands yet; the first save makes it";
/// A test of files no saved version holds.
pub const NOT_A_VERSIONS: &str =
    "These files are not the saved head version's, so nothing was recorded against a version.";

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let (reading, writing, testing) = (seams.clone(), seams.clone(), seams);
    Router::new()
        .route(
            DRAFT_PATH,
            get(
                move |State(store): State<Store>,
                      Path((agent, name)): Path<(String, String)>,
                      headers: HeaderMap| {
                    let seams = reading.clone();
                    async move { page(store, &seams, headers, agent, name).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      Path((agent, name)): Path<(String, String)>,
                      headers: HeaderMap,
                      body: Bytes| {
                    let seams = writing.clone();
                    async move { save(store, &seams, headers, agent, name, body).await }
                },
            ),
        )
        .route(
            DRAFT_TEST_PATH,
            post(
                move |State(store): State<Store>,
                      Path((agent, name)): Path<(String, String)>,
                      headers: HeaderMap,
                      body: Bytes| {
                    let seams = testing.clone();
                    async move { test(store, &seams, headers, agent, name, body).await }
                },
            ),
        )
}

/// **Which file of the pair**: the step's Python, or its test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Wire,
    Test,
}

impl Which {
    fn parse(word: &str) -> Option<Which> {
        match word {
            "wire" => Some(Which::Wire),
            "test" => Some(Which::Test),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Which::Wire => "wire",
            Which::Test => "test",
        }
    }

    fn path(self, name: &str) -> String {
        match self {
            Which::Wire => format!("{name}.py"),
            Which::Test => format!("test_{name}.py"),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Which::Wire => "its code",
            Which::Test => "its test",
        }
    }
}

/// **The steps every path takes before its asks**: the shapes, the
/// session, the grant, the agent and the drawn name. Answers the session
/// and the agent's identity, or what to answer instead.
async fn admitted(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    name: &str,
) -> Result<(Session, AgentId), Response> {
    if !is_agent_id(agent) || !tester::is_draft_name(name) || check_step_name(name).is_err() {
        return Err((
            StatusCode::BAD_REQUEST,
            "the agent or the step asked for is not of its shape",
        )
            .into_response());
    }
    let id: AgentId = agent
        .parse()
        .map_err(|e: String| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, &seams.policy, headers).await?;
    let roles = store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((StatusCode::FORBIDDEN, OPERATOR_ONLY))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        return Err(
            match store
                .audit_refusal(
                    principal,
                    Target::Agent(id.as_str()),
                    DRAFT_REFUSED_ACTION,
                    why,
                )
                .await
            {
                Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
                Ok(_) => (status, why).into_response(),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            },
        );
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    }
    match super::loop_object::drawn(store, &id, name).await {
        Ok(true) => Ok((session, id)),
        Ok(false) => Err((StatusCode::UNPROCESSABLE_ENTITY, NO_STEP_DRAWN).into_response()),
        Err(e) => Err(fault(e)),
    }
}

/// **One file of the pair as the page shows it.**
struct FileView {
    which: &'static str,
    label: &'static str,
    path: String,
    /// Its size and digest, or that no file stands, or why it is unread.
    said: String,
    /// Who last wrote it, where a file stands.
    writer: Option<String>,
    /// The editor's text: the file's, or empty.
    text: String,
    /// The digest the save writes over, or `absent`.
    expected: String,
    /// Whether the editor is offered: not for a file unread or too large.
    editable: bool,
}

/// **The result of a test run from the page.**
struct TestedView {
    state: &'static str,
    hue: &'static str,
    exit: Option<i32>,
    millis: u64,
    recorded: String,
    output: String,
}

#[derive(Template)]
#[template(path = "loop_hand.html")]
struct DraftPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    files: Vec<FileView>,
    /// **On a save that wrote nothing**: the person's text, unsaved, and
    /// the file it was meant for, shown beside the file as it stands now.
    yours: Option<Yours>,
    tested: Option<TestedView>,
}

/// **The person's text from a save that wrote nothing** (the Planner's
/// round on #440, 2026-12-12): kept on every such answer, 409, 413, 422
/// and 502 alike, whatever the file now is, so no edit is lost to a
/// refusal; offered as a save over the file as it stands only where the
/// page's editor stands for it, else shown read-only.
struct Yours {
    path: String,
    text: String,
    /// The answer's word, in the pane's header.
    status: &'static str,
    /// Why nothing was saved.
    why: String,
    /// The file's word and the digest a save writes over, where the
    /// file's editor stands.
    form: Option<(&'static str, String)>,
}

impl Yours {
    fn new(path: String, text: String, status: &'static str, why: String) -> Yours {
        Yours {
            path,
            text,
            status,
            why,
            form: None,
        }
    }
}

/// The save over the file as it stands offered, where its editor stands.
fn offer(page: &mut DraftPage) {
    let files = &page.files;
    if let Some(y) = page.yours.as_mut() {
        y.form = files
            .iter()
            .find(|f| f.path == y.path && f.editable)
            .map(|f| (f.which, f.expected.clone()));
    }
}

fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

/// **Who last wrote a file, said.**
pub fn writer_said(writer: &LastWriter) -> String {
    match writer {
        LastWriter::Person { name, at } => format!("saved here by {name}, {}", when(*at)),
        LastWriter::Turn { sequence, at } => {
            format!("written by Claude Code's turn {sequence}, {}", when(*at))
        }
        LastWriter::Running { sequence, since } => format!(
            "not recorded yet: Claude Code's turn {sequence} is running (since {}), and its files are named at its end",
            when(*since)
        ),
        LastWriter::Outside => CHANGED_OUTSIDE.to_owned(),
    }
}

/// **One file read, as the page shows it**, its writer read from the
/// store by the digest of the bytes read.
async fn file_view(
    store: &Store,
    id: &AgentId,
    name: &str,
    which: Which,
    answer: Answer,
) -> anyhow::Result<FileView> {
    let path = which.path(name);
    let mut view = FileView {
        which: which.word(),
        label: which.label(),
        path: path.clone(),
        said: String::new(),
        writer: None,
        text: String::new(),
        expected: "absent".to_owned(),
        editable: false,
    };
    match answer {
        Answer::File { bytes, .. } => {
            let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(bytes.as_bytes()) else {
                view.said =
                    "Claude Code's service answered it in a form that is not base64".to_owned();
                return Ok(view);
            };
            let sha256 = hex(&sha2::Sha256::digest(&raw));
            view.writer = Some(writer_said(
                &store.draft_last_writer(id, &path, &sha256).await?,
            ));
            view.said = format!("{} bytes, SHA-256 {sha256}", raw.len());
            view.expected = sha256;
            // **Only text is offered for editing** (the self-check of
            // 2026-12-12): a file past a save's bound, or not text, is
            // shown without an editor, so no save empties it unseen.
            if raw.len() > WRITE_BOUND {
                view.said.push_str(&format!(
                    "; larger than the {WRITE_BOUND} bytes a save holds, so it is not offered for editing here"
                ));
            } else {
                match String::from_utf8(raw) {
                    // A carriage return is refused by the write, and a
                    // browser's editor folds it, so a file holding one is
                    // not offered: a save would change every one unseen.
                    Ok(text) if !text.contains(['\0', '\r']) => {
                        view.text = text;
                        view.editable = true;
                    }
                    Ok(_) => view.said.push_str(
                        "; it holds a carriage return or a NUL, which a save here cannot keep, so it is not offered for editing here",
                    ),
                    Err(_) => view.said.push_str(
                        "; it is not text (not UTF-8), so it is not offered for editing here",
                    ),
                }
            }
        }
        Answer::Refused { word, .. } if word == "not_found" => {
            view.said = NO_FILE_YET.to_owned();
            view.editable = true;
        }
        Answer::Refused { word, message } => {
            view.said = format!("not read ({word}): {message}");
        }
        _ => view.said = "Claude Code's service answered the read with no file".to_owned(),
    }
    Ok(view)
}

/// **The page drawn**, its chrome read for the session's person.
async fn drawn_page(
    store: &Store,
    session: Session,
    status: StatusCode,
    mut page: DraftPage,
) -> Response {
    page.chrome = match super::Chrome::for_agent(store, &session.person_id, &page.agent_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    page.who = session.name;
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

fn blank(agent: &AgentId, name: &str) -> DraftPage {
    DraftPage {
        here: "agents",
        who: String::new(),
        admin: true,
        chrome: super::Chrome::default(),
        agent_id: agent.as_str().to_owned(),
        name: name.to_owned(),
        files: Vec::new(),
        yours: None,
        tested: None,
    }
}

fn read_ask(id: &AgentId, which: Which, name: &str) -> ConsoleAsk {
    ConsoleAsk::Claude(Ask::Read {
        path: which.path(name),
        agent: Some(id.as_str().to_owned()),
    })
}

/// **Both files read, then the page**, with what `then` adds to it. **The
/// person is admitted again as the page is drawn**, by the rule that it is
/// opened by, since a save or a test may have run meanwhile: one who may not
/// open it any more gets that refusal and nothing of the page.
async fn both_read(
    store: Store,
    seams: &Seams,
    headers: &HeaderMap,
    id: AgentId,
    name: String,
    status: StatusCode,
    then: impl FnOnce(&mut DraftPage) + Send + 'static,
) -> Response {
    let (next_store, next_seams, next_headers) = (store.clone(), seams.clone(), headers.clone());
    let ask = read_ask(&id, Which::Wire, &name);
    asked_then(store, seams, headers, ask, move |_, _, wire| {
        Box::pin(async move {
            let ask = read_ask(&id, Which::Test, &name);
            let (last, seams, headers) =
                (next_store.clone(), next_seams.clone(), next_headers.clone());
            asked_then(
                next_store,
                &next_seams,
                &next_headers,
                ask,
                move |_, _, test| {
                    Box::pin(async move {
                        let again = admitted(&last, &seams, &headers, id.as_str(), &name).await;
                        let session = match again {
                            Ok((session, _)) => session,
                            Err(refused) => return refused,
                        };
                        let mut page = blank(&id, &name);
                        for (which, answer) in [(Which::Wire, wire), (Which::Test, test)] {
                            match file_view(&last, &id, &name, which, answer).await {
                                Ok(view) => page.files.push(view),
                                Err(e) => return fault(e),
                            }
                        }
                        then(&mut page);
                        offer(&mut page);
                        drawn_page(&last, session, status, page).await
                    })
                },
            )
            .await
        })
    })
    .await
}

async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    name: String,
) -> Response {
    let (_, id) = match admitted(&store, seams, &headers, &agent, &name).await {
        Ok(admitted) => admitted,
        Err(answer) => return answer,
    };
    both_read(store, seams, &headers, id, name, StatusCode::OK, |_| {}).await
}

/// **The save's form**: the file, the digest shown and the text, each
/// once, the text's line breaks folded to line feeds.
#[derive(Debug, PartialEq, Eq)]
struct DraftForm {
    which: Which,
    expected: String,
    text: String,
}

/// The form read, or the sentence to answer with.
fn parse_form(body: &[u8]) -> Result<DraftForm, &'static str> {
    let (mut which, mut expected, mut text) = (None, None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &[][..]),
        };
        let value = percent_decoded(value)
            .and_then(|v| String::from_utf8(v).ok())
            .ok_or(NOT_THE_DRAFT_FORM)?;
        let slot = match key {
            b"file" => &mut which,
            b"expected" => &mut expected,
            b"text" => &mut text,
            _ => return Err(NOT_THE_DRAFT_FORM),
        };
        if slot.replace(value).is_some() {
            return Err(NOT_THE_DRAFT_FORM);
        }
    }
    let (Some(which), Some(expected), Some(text)) = (which, expected, text) else {
        return Err(NOT_THE_DRAFT_FORM);
    };
    let which = Which::parse(&which).ok_or(NOT_THE_DRAFT_FORM)?;
    if crate::claude::drafts::Expected::parse(&expected).is_none() {
        return Err(NOT_THE_DRAFT_FORM);
    }
    let text = text.replace("\r\n", "\n");
    if text.contains('\r') {
        return Err(LONE_CARRIAGE_RETURN);
    }
    Ok(DraftForm {
        which,
        expected,
        text,
    })
}

async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    name: String,
    body: Bytes,
) -> Response {
    let form = match parse_form(&body) {
        Ok(form) => form,
        Err(why) => {
            let status = if why == LONE_CARRIAGE_RETURN {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::BAD_REQUEST
            };
            return (status, why).into_response();
        }
    };
    drop(body);
    let (admitted_as, id) = match admitted(&store, seams, &headers, &agent, &name).await {
        Ok(admitted) => admitted,
        Err(answer) => return answer,
    };
    let which = form.which;
    let path = which.path(&name);
    if form.text.len() > WRITE_BOUND {
        let why =
            format!("A draft's file is saved at most {WRITE_BOUND} bytes, so nothing was saved.");
        let yours = Yours::new(path, form.text, "too large", why);
        return kept(
            store,
            seams,
            headers,
            admitted_as,
            id,
            name,
            StatusCode::PAYLOAD_TOO_LARGE,
            yours,
        )
        .await;
    }
    let ask = ConsoleAsk::Claude(Ask::Write {
        agent: id.as_str().to_owned(),
        path: path.clone(),
        text: form.text.clone(),
        expected: form.expected,
    });
    let (next_store, next_seams, next_headers) = (store.clone(), seams.clone(), headers.clone());
    let (mine, of, named) = (form.text.clone(), id.clone(), name.clone());
    let their_store = store.clone();
    let answer = asked_then(store, seams, &headers, ask, move |session, _, answer| {
        Box::pin(async move {
            let text = form.text;
            let (status, yours) = match answer {
                Answer::Written { .. } => {
                    return (
                        StatusCode::SEE_OTHER,
                        [(
                            header::LOCATION,
                            format!("/agents/{}/loop/drafts/{name}#{}", id.as_str(), which.word()),
                        )],
                    )
                        .into_response();
                }
                // **A file changed since it was shown** is drawn as it
                // stands now, the person's text beside it, unsaved.
                Answer::Refused { word, .. } if word == "changed" => (
                    StatusCode::CONFLICT,
                    Yours::new(
                        path,
                        text,
                        "changed since shown",
                        "The file changed after the page showed it, so nothing was saved. It is drawn below as it stands now.".to_owned(),
                    ),
                ),
                // The person's text stands, the file it replaced kept
                // aside, so the page never says nothing was saved.
                Answer::Refused { word, message } if word == "not_restored" => (
                    StatusCode::CONFLICT,
                    Yours::new(
                        path,
                        text,
                        "saved over a changed file",
                        format!("Claude Code's service wrote your text over a file that changed since it was shown, and could not put that file back: {message}. The files are drawn below as they stand now."),
                    ),
                ),
                Answer::Refused { word, message } => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Yours::new(
                        path,
                        text,
                        "refused",
                        format!("Claude Code's service refused the save ({word}): {message} Nothing was saved. The files are drawn below as they stand now."),
                    ),
                ),
                _ => (
                    StatusCode::BAD_GATEWAY,
                    Yours::new(
                        path,
                        text,
                        "not known to be saved",
                        "Claude Code's service answered the save with no write, so nothing is known to be saved. The files are drawn below as they stand now.".to_owned(),
                    ),
                ),
            };
            kept(next_store, &next_seams, next_headers, session, id, name, status, yours).await
        })
    })
    .await;
    // **A save without an answer keeps the text too**, and says whether the
    // file may have been written.
    let Some(NoAnswer { sent }) = answer.extensions().get::<NoAnswer>().copied() else {
        return answer;
    };
    let (word, why) = match sent {
        true => ("not known to be saved", SENT_NO_ANSWER),
        false => ("not saved", NOT_SENT),
    };
    let yours = Yours::new(which.path(&named), mine, word, why.to_owned());
    let status = answer.status();
    kept(
        their_store,
        seams,
        headers,
        admitted_as,
        of,
        named,
        status,
        yours,
    )
    .await
}

/// A save that was sent and had no answer.
pub(crate) const SENT_NO_ANSWER: &str = "Claude Code's service did not answer the save, so the file may have been written or not. The files are drawn below as they stand now.";
/// A save that never left.
pub(crate) const NOT_SENT: &str =
    "Claude Code's service could not be reached, so nothing was saved.";

/// **Both files read again, the person's text kept beside them.** Where
/// the reads get no answer (a server error from the service's door), the
/// page is drawn with the text alone, so it is never lost to the reads. A
/// read refused for the person's authority (the session ended, the grant
/// gone) answers as it stands: no page is drawn for an authority that no
/// longer stands.
#[allow(clippy::too_many_arguments, reason = "one page's parts, each named")]
async fn kept(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    session: Session,
    id: AgentId,
    name: String,
    status: StatusCode,
    yours: Yours,
) -> Response {
    let slot = std::sync::Arc::new(std::sync::Mutex::new(Some(yours)));
    let taken = slot.clone();
    let answer = both_read(
        store.clone(),
        seams,
        &headers,
        id.clone(),
        name.clone(),
        status,
        move |page| {
            page.yours = taken.lock().unwrap_or_else(|e| e.into_inner()).take();
        },
    )
    .await;
    let left = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    match left {
        Some(mut yours) if answer.status().is_server_error() => {
            yours.why.push_str(&format!(
                " The files could not be read again ({}), so they are not drawn.",
                answer.status()
            ));
            let mut page = blank(&id, &name);
            page.yours = Some(yours);
            drawn_page(&store, session, status, page).await
        }
        _ => answer,
    }
}

async fn test(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    name: String,
    body: Bytes,
) -> Response {
    if !body.is_empty() {
        return (StatusCode::BAD_REQUEST, "a test's form carries nothing").into_response();
    }
    let (_, id) = match admitted(&store, seams, &headers, &agent, &name).await {
        Ok(admitted) => admitted,
        Err(answer) => return answer,
    };
    let ask = ConsoleAsk::Test(TestAsk::Test {
        draft: name.clone(),
        agent: Some(id.as_str().to_owned()),
    });
    let (next_store, next_seams, next_headers) = (store.clone(), seams.clone(), headers.clone());
    asked_then(
        store,
        seams,
        &headers,
        ask,
        move |session, ask_id, answer| {
            Box::pin(async move {
                let tested =
                    match tested_view(&next_store, &session, &ask_id, &id, &name, answer).await {
                        Ok(tested) => tested,
                        Err(answer) => return answer,
                    };
                both_read(
                    next_store,
                    &next_seams,
                    &next_headers,
                    id,
                    name,
                    StatusCode::OK,
                    move |page| page.tested = Some(tested),
                )
                .await
            })
        },
    )
    .await
}

/// **The runner's answer, recorded where it is the head version's own.**
async fn tested_view(
    store: &Store,
    session: &Session,
    ask_id: &str,
    id: &AgentId,
    name: &str,
    answer: Answer,
) -> Result<TestedView, Response> {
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
        return Err(match answer {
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
        });
    };
    let (word, hue) = match state {
        TestState::Passed => ("passed", "ok"),
        TestState::Failed => ("failed", "fail"),
        TestState::Cut => ("cut", "fail"),
    };
    let head = store
        .object_heads(id)
        .await
        .map_err(fault)?
        .into_iter()
        .find(|o| o.name == name);
    let recorded = match (head, python, wire_sha256, test_sha256) {
        (Some(head), Some(python), Some(wire), Some(test)) => {
            let run = TestRun {
                state: word,
                exit,
                millis,
                python: &python,
                python_sha256: &wire,
                test_sha256: &test,
            };
            match store
                .record_object_test(ask_id, id, &head, &session.person_id, &run)
                .await
            {
                Ok(true) => format!("Recorded against {name} version {}.", head.version),
                Ok(false) => NOT_A_VERSIONS.to_owned(),
                Err(e) => return Err(fault(e.context("the test's result could not be recorded"))),
            }
        }
        (None, ..) => format!("No object {name} is saved yet, so nothing was recorded against a version."),
        _ => "The runner names no Python or digests: it is older than this server. Nothing was recorded.".to_owned(),
    };
    Ok(TestedView {
        state: word,
        hue,
        exit,
        millis,
        recorded,
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The form names its three fields once each**, the browser's line
    /// breaks folded to line feeds and a carriage return alone refused.
    #[test]
    fn the_draft_form_is_parsed_and_its_line_breaks_folded() {
        let sha = "a".repeat(64);
        let form = parse_form(
            format!("file=wire&expected={sha}&text=def+f%28%29%3A%0D%0A++pass%0D%0A").as_bytes(),
        )
        .unwrap();
        assert_eq!(form.which, Which::Wire);
        assert_eq!(form.expected, sha);
        assert_eq!(form.text, "def f():\n  pass\n");
        let form = parse_form(b"file=test&expected=absent&text=").unwrap();
        assert_eq!((form.which, form.text.as_str()), (Which::Test, ""));
        assert_eq!(
            parse_form(b"file=test&expected=absent&text=a%0Db"),
            Err(LONE_CARRIAGE_RETURN)
        );
        for bad in [
            &b"file=wire&expected=absent"[..],
            b"file=wire&expected=absent&text=a&text=b",
            b"file=other&expected=absent&text=a",
            b"file=wire&expected=ABC&text=a",
            b"file=wire&expected=absent&text=a&extra=1",
            b"file=wire&expected=absent&text=%zz",
        ] {
            assert_eq!(
                parse_form(bad),
                Err(NOT_THE_DRAFT_FORM),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    /// **Who last wrote a file is said in one line each way.**
    #[test]
    fn a_writer_is_said() {
        let at = chrono::DateTime::from_timestamp(1_765_555_200, 0).unwrap();
        assert_eq!(
            writer_said(&LastWriter::Person {
                name: "ada".into(),
                at
            }),
            "saved here by ada, 2025-12-12 16:00:00 UTC"
        );
        assert_eq!(
            writer_said(&LastWriter::Turn { sequence: 3, at }),
            "written by Claude Code's turn 3, 2025-12-12 16:00:00 UTC"
        );
        assert_eq!(writer_said(&LastWriter::Outside), CHANGED_OUTSIDE);
    }
}
