//! conforms: web-claude-code-conversation-is-drawn-from-the-store
//!
//! **An agent's conversation with Claude Code on its Loop page** (Spec 6.3,
//! 2.16; act of 2026-12-05, child 5c): the Claude column is a log of turns
//! and one composer.
//!
//! - **The log is drawn from the store** (`Store::claude_transcript`), which
//!   the server's follow fills (`claude::follow`); a page's load asks
//!   weaver-claude nothing. Each turn is one box: its writer, the message
//!   and the chip it rode with, then Claude's reply as it came, each tool
//!   call folded under it (its name, its input in short, the first lines of
//!   its result), and at the turn's end the files the run wrote.
//! - **A running turn's box re-reads itself every second** through htmx,
//!   `GET /agents/{ag}/claude/turns/{ct}`, from the store; the box an ended
//!   turn answers carries no trigger, so the re-reading stops at the end.
//!   No script and no socket.
//! - **The composer posts a turn**, `POST /agents/{ag}/claude/turn`: the
//!   ask core's `send` naming the agent, so it is the admin's write in
//!   section 2.13's order and recorded, and its answer is the new turn's
//!   box.
//! - **The mode line** (Spec 2.16, 6.3): under the column's title, for a
//!   person holding the admin grant, the column's load posts `POST
//!   /admin/claude-code/mode` through htmx, one `credential_status` ask and
//!   so one record, and draws the switch's mode in use, [`APP`] or
//!   [`DEVELOPMENT`], or [`NOT_ADMITTED`] where weaver-claude's config does
//!   not admit it.
//! - **Who reads it**: every holder of a grant on the agent reads the whole
//!   conversation; a person holding none is answered as for an unknown
//!   agent. Writing it takes the admin grant, which the core checks.
//! - **One panel** (act of 2026-12-11, child 1): the column is
//!   [`ClaudePanel`], drawn by `claude_panel.html`, which a page includes
//!   from its member `claude`, and filled by [`conversation_of`]. The Loop
//!   page includes it in its strip, which keeps the tabs and Talk to the
//!   agent's tab.
//! - **Its own page**, `GET /admin/claude-code/agents/{agent}`: the panel
//!   alone, read and written by the same people, with no tie.

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::Value;

use super::claude_code::{AskedFrom, Seams, asked_then_from};
use crate::claude::asks::{Answer, Written};
use crate::claude::config::Mode;
use crate::store::claude_conversation::{Transcript, TurnPage, TurnView};
use crate::store::identity::{is_agent_id, is_turn_id};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::hugging_face::bytes;

/// **How often a running turn's box re-reads itself**, in htmx's words.
pub const EVERY: &str = "every 1s";
/// The most lines of a tool's result a fold shows, and the most bytes.
pub const RESULT_LINES: usize = 12;
pub const RESULT_BYTES: usize = 2048;
/// The most bytes of a tool's input a fold's summary shows.
pub const INPUT_BYTES: usize = 160;

/// **The composer's message field**, its id the one a posted turn's
/// answer replaces out of band, emptied, so a sent message is not sent
/// again by accident and no script is needed.
#[derive(Template)]
#[template(
    source = r#"<textarea id="composer-message" name="message" rows="2" maxlength="{{ bound }}" required aria-label="To Claude Code"{% if oob %} hx-swap-oob="true"{% endif %}></textarea>"#,
    ext = "html"
)]
pub struct Composer {
    pub bound: usize,
    pub oob: bool,
}

impl Composer {
    /// The field as the page draws it, or as a posted turn's answer
    /// replaces it.
    pub fn field(oob: bool) -> String {
        Composer {
            bound: crate::claude::run::MESSAGE_BOUND,
            oob,
        }
        .render()
        .unwrap_or_default()
    }
}

/// **The development line**, said plainly under the column's title.
pub const DEVELOPMENT: &str = "Development mode: Claude Code's full built-in tools, commands and web search among them, its memory, and the project's source to read, within the service's walls.";
/// **The app line**, said plainly under the column's title.
pub const APP: &str = "App mode: Claude Code reads, searches and writes files in this agent's folder alone, as in the application an operator gets.";
/// **The line where the switch names a mode the service does not admit.**
pub const NOT_ADMITTED: &str = "Development mode is switched on, but weaver-claude's config does not admit it, so a message is refused until the config admits it or the switch returns to app.";
/// The mode's path, posted by the column's load.
pub const MODE: &str = "/admin/claude-code/mode";
/// **The shared memory's path**, posted by IAM's Claude Code page at its
/// load; with `/{agent}`, the agent's memory, posted by the panel's.
pub const MEMORY: &str = "/admin/claude-code/memory";

/// **What the memory's view says first** (Spec 2.16): where the memory is
/// kept and when it loads.
pub const MEMORY_SAID: &str = "Claude Code keeps this memory itself, in weaver-claude's own folder and never in a drafts folder. A run in development mode loads it and may write it; a run in app mode loads none of it. It is shown read only.";
/// **What the agent's view says where none stands.**
pub const NO_AGENT_MEMORY: &str = "Claude Code holds no memory of this agent's folder.";
/// **What the shared view says where none stands.**
pub const NO_SHARED_MEMORY: &str = "Claude Code holds no user-level memory.";

/// **One file of a memory view.**
struct MemoryLine {
    name: String,
    size: String,
    sha256: String,
    text: Option<String>,
    why: &'static str,
}

/// **A memory view**, the shared memory or the agent's, drawn in place.
#[derive(Template)]
#[template(
    source = r#"{% if let Some(why) = refused %}<p><span class="status fail">not read</span> {{ why }}</p>{% else %}<p class="note read">{{ said }}</p>
<p class="note read">{{ digest }}</p>
{%- if files.is_empty() %}
<p class="note read">{{ empty }}</p>
{%- endif %}
{%- for f in files %}
<details><summary><span class="mono">{{ f.name }}</span> {{ f.size }}, sha256 <code>{{ f.sha256 }}</code></summary>{% if let Some(text) = f.text %}<pre>{{ text }}</pre>{% else %}<p class="note read">{{ f.why }}</p>{% endif %}</details>
{%- endfor %}
{%- if cut %}
<p class="note read">Files or text past the view's bounds are left out.</p>
{%- endif %}{% endif %}"#,
    ext = "html"
)]
struct MemoryView {
    refused: Option<String>,
    said: &'static str,
    digest: String,
    empty: &'static str,
    files: Vec<MemoryLine>,
    cut: bool,
}

fn memory_line(file: crate::claude::asks::MemoryFile) -> MemoryLine {
    let why = match (&file.sha256, &file.text) {
        (None, _) => "Not a regular file, so it is not read.",
        (Some(_), None) => "Not shown: it is past 64 KiB, not UTF-8 text, or past the view's room.",
        _ => "",
    };
    MemoryLine {
        size: bytes(file.bytes),
        sha256: file
            .sha256
            .as_deref()
            .map(|s| s.get(..12).unwrap_or(s).to_owned())
            .unwrap_or_else(|| "none".to_owned()),
        name: file.name,
        text: file.text,
        why,
    }
}

/// **A memory view as a page of its own**, for a post made without htmx:
/// the view the pane draws in place, and the way back.
#[derive(Template)]
#[template(
    source = r#"{% extends "instrument.html" %}
{% block title %}Claude Code's memory - weaver-web{% endblock %}
{% block body %}
<h1>Claude Code's memory</h1>
<div class="stack">
{{ view|safe }}
<p class="back"><a href="{{ back }}">Back</a></p>
</div>
{% endblock %}"#,
    ext = "html"
)]
struct MemoryPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    view: String,
    back: String,
}

/// The view `answer` holds, drawn as [`MemoryPage`] under the session's
/// frame.
async fn memory_page(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    answer: Response,
    back: String,
) -> Response {
    let view = match axum::body::to_bytes(answer.into_body(), 4 << 20).await {
        Ok(view) => String::from_utf8_lossy(&view).into_owned(),
        Err(e) => return fault(e),
    };
    let session = match super::gate::session_in_background(store, &seams.policy, headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return super::record::NoSession.into_response(),
        Err(e) => return fault(e),
    };
    let chrome = match super::Chrome::of(store, &session.person_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    let page = MemoryPage {
        here: "claude-code",
        who: session.name,
        admin: true,
        chrome,
        view,
        back,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **A memory view, asked and drawn** (Spec 2.16): one `memory` ask through
/// the ask core, so one record, its answer drawn as the shared memory or,
/// with `agent`, the agent's.
async fn memory_view(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: Option<String>,
) -> Response {
    if let Some(agent) = &agent
        && !is_agent_id(agent)
    {
        return (
            StatusCode::BAD_REQUEST,
            "an agent is ag- and sixteen lowercase hex",
        )
            .into_response();
    }
    let of_agent = agent.is_some();
    let back = match &agent {
        Some(agent) => talk_href(agent),
        None => super::claude_code_pages::PANEL.to_owned(),
    };
    let answer = super::claude_code::asked(
        store.clone(),
        seams,
        &headers,
        crate::claude::asks::ConsoleAsk::Claude(crate::claude::asks::Ask::Memory { agent }),
        move |answer| {
            let view = match answer {
                Answer::Memory {
                    shared,
                    agent,
                    shared_sha256,
                    agent_sha256,
                    cut,
                } => {
                    let (files, digest, empty) = if of_agent {
                        (agent, agent_sha256, NO_AGENT_MEMORY)
                    } else {
                        (
                            shared.into_iter().collect(),
                            shared_sha256,
                            NO_SHARED_MEMORY,
                        )
                    };
                    MemoryView {
                        refused: None,
                        said: MEMORY_SAID,
                        digest: match digest {
                            Some(d) => format!("Its sha256, as a turn's record takes it: {d}"),
                            None => "It has no sha256: none stands.".to_owned(),
                        },
                        empty,
                        files: files.into_iter().map(memory_line).collect(),
                        cut,
                    }
                }
                Answer::Refused { word, message } => MemoryView {
                    refused: Some(format!(
                        "Claude Code's memory was not read ({word}): {message}"
                    )),
                    said: MEMORY_SAID,
                    digest: String::new(),
                    empty: "",
                    files: Vec::new(),
                    cut: false,
                },
                _ => MemoryView {
                    refused: Some("weaver-claude answered with another kind of answer".to_owned()),
                    said: MEMORY_SAID,
                    digest: String::new(),
                    empty: "",
                    files: Vec::new(),
                    cut: false,
                },
            };
            match view.render() {
                Ok(html) => Html(html).into_response(),
                Err(e) => fault(e),
            }
        },
    )
    .await;
    let htmx = headers.contains_key("hx-request");
    if answer.status().is_success() && !htmx {
        return memory_page(&store, seams, &headers, answer, back).await;
    }
    // A 401 is the frame's to draw, and a bare post's refusal is its words
    // at its status, as every surface's is.
    if answer.status().is_success() || answer.status() == StatusCode::UNAUTHORIZED || !htmx {
        return answer;
    }
    let status = answer.status();
    let words = match axum::body::to_bytes(answer.into_body(), 16 << 10).await {
        Ok(words) => String::from_utf8_lossy(&words).into_owned(),
        Err(_) => "the answer could not be read".to_owned(),
    };
    match (MemoryView {
        refused: Some(format!(
            "Claude Code's memory was not read: {} {words}",
            status.as_u16()
        )),
        said: MEMORY_SAID,
        digest: String::new(),
        empty: "",
        files: Vec::new(),
        cut: false,
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **The line the mode's post draws**: the mode in use, said plainly, or
/// why it was not read.
#[derive(Template)]
#[template(
    source = r#"{% if let Some(words) = words %}<p><span class="status {{ hue }}">{{ word }}</span> {{ words }}</p>{% endif %}"#,
    ext = "html"
)]
struct ModeLine {
    word: &'static str,
    hue: &'static str,
    words: Option<String>,
}

/// **What the column says where no turn has run.**
pub const NO_TURN_YET: &str = "No message has been sent to Claude Code for this agent yet.";
/// **What a reader without the admin grant reads under the log.**
pub const READ_ONLY: &str =
    "You read this conversation. A person holding the admin grant writes to Claude Code.";
/// **The notice where a session after the first begins** (the brief's
/// section 4): Claude Code lost its memory of the earlier turns, the
/// transcript standing.
pub const SESSION_LOST: &str = "Claude Code lost its memory of the turns above and began a new session here. The transcript above stands.";
/// **The notice where a session begins at a switch to app mode** (Spec
/// 2.16).
pub const SWITCHED_TO_APP: &str = "Claude Code's mode was switched to app here, and a fresh session began, carrying nothing of development mode. The transcript above stands.";
/// **The notice where a session begins at a switch to development mode**.
pub const SWITCHED_TO_DEVELOPMENT: &str = "Claude Code's mode was switched to development here, and a fresh session began. The transcript above stands.";

/// **The notice where a session begins**, the turn before it in `before`
/// and the turn beginning it in `now`: a switch where the modes differ, a
/// lost session where they agree.
pub fn session_began(before: Mode, now: Mode) -> &'static str {
    match (before == now, now) {
        (true, _) => SESSION_LOST,
        (false, Mode::App) => SWITCHED_TO_APP,
        (false, Mode::Development) => SWITCHED_TO_DEVELOPMENT,
    }
}

/// **The notice where the latest session has no turn yet**.
pub const SESSION_LOST_NEXT: &str = "Claude Code lost its memory of the turns above. The next message begins a new session; the transcript above stands.";
/// **The notice where turns before the first shown were left out.**
pub const EARLIER: &str = "Earlier turns are kept and not shown here.";

/// The routes, mounted with the ask core's where the switch is on.
pub(super) fn routes(seams: Seams) -> Router<Store> {
    let (turn_seams, post_seams, mode_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (shared_seams, agent_seams) = (seams.clone(), seams.clone());
    let talk_seams = seams;
    Router::new()
        .route(
            TALK,
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = talk_seams.clone();
                    async move { no_store(talk(store, &seams, headers, agent).await) }
                },
            ),
        )
        .route(
            MEMORY,
            post(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = shared_seams.clone();
                async move { no_store(memory_view(store, &seams, headers, None).await) }
            }),
        )
        .route(
            "/admin/claude-code/memory/{agent}",
            post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = agent_seams.clone();
                    async move { no_store(memory_view(store, &seams, headers, Some(agent)).await) }
                },
            ),
        )
        .route(
            MODE,
            post(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = mode_seams.clone();
                async move { no_store(mode(store, &seams, headers).await) }
            }),
        )
        .route(
            "/agents/{agent}/claude/turns/{turn}",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, turn)): Path<(String, String)>,
                      Query(viewing): Query<Viewing>| {
                    let seams = turn_seams.clone();
                    async move {
                        no_store(turn_box(store, &seams, headers, agent, turn, viewing).await)
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/claude/turn",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<TurnForm>, FormRejection>| {
                    let seams = post_seams.clone();
                    async move { no_store(post_turn(store, &seams, headers, agent, form).await) }
                },
            ),
        )
}

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// **One part of Claude's reply**, as a turn's box draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Text Claude wrote.
    Text(String),
    /// A tool call, folded: its name, its input in short, and the first
    /// lines of its result once it came.
    Tool {
        name: String,
        input: String,
        result: Option<String>,
        error: bool,
    },
    /// Claude Code's own word that the turn ended in error.
    Error(String),
}

/// **A turn's reply as its box shows it** (Spec 6.3; the operator's walk of
/// 2026-12-10): Claude's text as markdown in the reading font, and each run
/// of tool calls set apart, folded as one under a line naming its tools,
/// each call folded again inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// Claude's text, its HTML ([`super::markdown::reply_html`]).
    Reply(String),
    /// A run of tool calls with nothing Claude wrote between them.
    Tools(ToolRun),
    /// Claude Code's own word that the turn ended in error.
    Error(String),
}

/// **A run of tool calls**, folded as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRun {
    /// "3 tool calls: Read, Write", its tools in order, each once.
    pub said: String,
    /// Whether any call in it answered in error.
    pub errors: bool,
    pub calls: Vec<ToolCall>,
}

/// **One tool call**, as [`Said::Tool`] holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub name: String,
    pub input: String,
    pub result: Option<String>,
    pub error: bool,
}

/// **What the box shows of a turn's parts**: each text as its markdown, and
/// consecutive tool calls gathered into one [`ToolRun`].
pub fn shown_of(said: Vec<Said>) -> Vec<Shown> {
    let mut shown: Vec<Shown> = Vec::new();
    for part in said {
        match part {
            Said::Text(text) => shown.push(Shown::Reply(super::markdown::reply_html(&text))),
            Said::Error(words) => shown.push(Shown::Error(words)),
            Said::Tool {
                name,
                input,
                result,
                error,
            } => {
                let call = ToolCall {
                    name,
                    input,
                    result,
                    error,
                };
                match shown.last_mut() {
                    Some(Shown::Tools(run)) => run.calls.push(call),
                    _ => shown.push(Shown::Tools(ToolRun {
                        said: String::new(),
                        errors: false,
                        calls: vec![call],
                    })),
                }
            }
        }
    }
    for part in &mut shown {
        if let Shown::Tools(run) = part {
            let mut names: Vec<&str> = Vec::new();
            for call in &run.calls {
                if !names.contains(&call.name.as_str()) {
                    names.push(&call.name);
                }
            }
            run.said = format!(
                "{} tool call{}: {}",
                run.calls.len(),
                if run.calls.len() == 1 { "" } else { "s" },
                names.join(", ")
            );
            run.errors = run.calls.iter().any(|c| c.error);
        }
    }
    shown
}

/// `text` cut to at most `bound` bytes at a character's edge, marked where
/// cut.
pub fn cut(text: &str, bound: usize) -> String {
    if text.len() <= bound {
        return text.to_owned();
    }
    let mut end = bound;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

/// A tool's input in short: the member that names what it acts on, where
/// it has one, else the input's JSON.
fn input_of(input: &Value) -> String {
    for key in ["file_path", "command", "pattern", "path", "url", "query"] {
        if let Some(text) = input.get(key).and_then(Value::as_str) {
            return cut(text, INPUT_BYTES);
        }
    }
    cut(&input.to_string(), INPUT_BYTES)
}

/// A tool result's text: a string, or the text blocks of an array.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The first [`RESULT_LINES`] lines of a result, within [`RESULT_BYTES`].
fn result_head(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut head = lines
        .iter()
        .take(RESULT_LINES)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    if lines.len() > RESULT_LINES {
        head.push_str(&format!("\n... {} more lines", lines.len() - RESULT_LINES));
    }
    cut(&head, RESULT_BYTES)
}

/// **A turn's events as its box draws them**, in weaver-claude's order:
/// the assistant's text and tool calls, each call's result placed in its
/// fold, and an error ending. Events of any other kind draw nothing.
pub fn said_of(events: &[(i64, String, Value)]) -> Vec<Said> {
    let mut said: Vec<Said> = Vec::new();
    let mut calls: Vec<(String, usize)> = Vec::new();
    for (_, kind, body) in events {
        let blocks = body
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array);
        match kind.as_str() {
            "assistant" => {
                for block in blocks.into_iter().flatten() {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            if let Some(text) = block.get("text").and_then(Value::as_str)
                                && !text.trim().is_empty()
                            {
                                said.push(Said::Text(text.to_owned()));
                            }
                        }
                        Some("tool_use") => {
                            let name = block
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("a tool");
                            if let Some(id) = block.get("id").and_then(Value::as_str) {
                                calls.push((id.to_owned(), said.len()));
                            }
                            said.push(Said::Tool {
                                name: cut(name, 64),
                                input: block.get("input").map(input_of).unwrap_or_default(),
                                result: None,
                                error: false,
                            });
                        }
                        _ => {}
                    }
                }
            }
            "user" => {
                for block in blocks.into_iter().flatten() {
                    if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some((_, at)) = calls.iter().find(|(call, _)| call == id) else {
                        continue;
                    };
                    if let Some(Said::Tool { result, error, .. }) = said.get_mut(*at) {
                        *result = Some(result_head(&result_text(
                            block.get("content").unwrap_or(&Value::Null),
                        )));
                        *error = block
                            .get("is_error")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                    }
                }
            }
            "result" if body.get("is_error").and_then(Value::as_bool) == Some(true) => {
                let words = body
                    .get("result")
                    .and_then(Value::as_str)
                    .unwrap_or("Claude Code ended the turn in error.");
                said.push(Said::Error(cut(words, RESULT_BYTES)));
            }
            _ => {}
        }
    }
    said
}

/// **A file the run wrote**, as the turn's end lists it.
#[derive(Debug, Clone)]
pub struct FileLine {
    pub path: String,
    pub size: String,
}

/// **A test after the turn**, as its box draws it (child 5d).
#[derive(Debug, Clone)]
pub struct TestLine {
    pub draft: String,
    pub word: &'static str,
    pub hue: &'static str,
    /// The exit and the time, or a refusal's words.
    pub said: String,
    pub output: String,
    /// Where the output shown is its tail: every byte it wrote.
    pub cut: Option<String>,
}

/// **How long an ended turn's box waits for its tests**, re-reading
/// itself: well past the runner's bound for each of a few pairs, so a
/// server stopped before its tests ran leaves no page re-reading for ever.
pub const TESTS_AWAITED: chrono::Duration = chrono::Duration::minutes(15);

fn test_line(test: crate::store::claude_conversation::TestRow) -> TestLine {
    let (word, hue) = match test.state.as_str() {
        "passed" => ("passed", "ok"),
        "failed" => ("failed", "fail"),
        "cut" => ("cut at its bound", "fail"),
        "refused" => ("not tested", "fail"),
        _ => ("not tested", "warn"),
    };
    let said = match (test.state.as_str(), test.exit) {
        ("refused" | "unanswered", _) => test.said,
        (_, Some(exit)) => format!("exit {exit}, {} ms", test.millis),
        (_, None) => format!("{} ms", test.millis),
    };
    TestLine {
        cut: (test.output_bytes > test.output.len() as i64).then(|| {
            format!(
                "the last {} of the {} it wrote",
                bytes(test.output.len() as u64),
                bytes(u64::try_from(test.output_bytes).unwrap_or(0))
            )
        }),
        draft: test.draft,
        word,
        hue,
        said,
        output: test.output,
    }
}

/// **One turn's box.**
#[derive(Debug, Clone, Template)]
#[template(path = "claude_turn.html")]
pub struct TurnBox {
    pub agent_id: String,
    pub turn_id: String,
    pub run_id: String,
    pub writer: String,
    pub message: String,
    pub chip: Option<String>,
    pub when: String,
    /// **What the run knew, in one line** (Spec 2.16, 6.3), or empty
    /// where nothing was recorded.
    pub provenance: String,
    pub shown: Vec<Shown>,
    /// Whether the turn runs, offering Stop.
    pub running: bool,
    /// Whether the box re-reads itself: while the turn runs, and after its
    /// end while a draft pair it wrote awaits its test.
    pub polls: bool,
    pub tests: Vec<TestLine>,
    /// What the box says while draft pairs await their test.
    pub awaited: Option<String>,
    pub every: &'static str,
    /// The end's word and hue, where it has ended.
    pub end: Option<(&'static str, &'static str)>,
    /// Where weaver-claude let events go: how many.
    pub dropped: Option<i64>,
    pub files: Vec<FileLine>,
    /// Whether the run wrote the missing-primitives report at the agent's
    /// folder's root (child 5d), which the box offers to read.
    pub missing: bool,
    /// Whether the box is the answer to the conversation's first turn
    /// posted, which deletes the column's line saying no turn has run, out
    /// of band (the Planner's browser check of 2026-12-05).
    pub clears_empty: bool,
    /// Whether the box answers the post of a turn that began a new session
    /// after a loss, which draws the session's notice before it and deletes
    /// the one saying the next message begins it, out of band.
    pub begins_session: bool,
    pub session_began: &'static str,
    /// Whether the reader may stop the run and read its files: the admin
    /// grant.
    pub writes: bool,
    /// **What became of the proposal file the run wrote** (Spec 6.3; the
    /// operator's walk of 2026-12-10, item 8): its status word and hue and
    /// its words, none where the run wrote none.
    pub proposal: Option<(&'static str, &'static str, String)>,
    /// **The page the turn was asked from**, said (migration `0070`).
    pub asked_from: &'static str,
    /// **What became of the state file the run wrote** (Spec 6.4): its
    /// status word and hue and its words, none where it wrote none.
    pub state: Option<(&'static str, &'static str, String)>,
    /// Where each outcome lives: the Loop page, which draws the proposed
    /// diagram, and the Prepare state page, which draws the entries.
    pub loop_href: String,
    pub prepare_href: String,
    /// **The page the box stands on**, whose word its re-read carries.
    pub viewing: &'static str,
    /// **The entries pane's note** (the operator's answer of 2026-12-11):
    /// on the Prepare state page, an ended turn's re-read whose state file
    /// was read back says, out of band, to read the entries again, since a
    /// redraw of the pane would drop unsaved input.
    pub entries_note: Option<&'static str>,
}

/// **The entries pane's note at a turn's end**, on the Prepare state page.
pub const ENTRIES_NOTE: &str = "Claude Code's turn has ended and its state file was read back. The entries here are as they were drawn: read them again to see what it changed.";

/// **Whether a box carries the entries pane's note** (Spec 6.4): on the
/// Prepare state page, for an ended turn whose state file was read back,
/// whether the box answers a re-read or the turn's own post, since a turn
/// can end before its post draws its box and then is never re-read
/// (CodeRabbit on #431).
pub fn entries_note(viewing: TurnPage, running: bool, state_read: bool) -> Option<&'static str> {
    (viewing == TurnPage::Prepare && !running && state_read).then_some(ENTRIES_NOTE)
}

/// **A turn's state file in its box** (Spec 6.4): the word, its hue and
/// the words, from the outcome `state_proposal_said` keeps.
pub fn state_line(said: Option<(String, String)>) -> Option<(&'static str, &'static str, String)> {
    let (outcome, said) = said?;
    Some(match outcome.as_str() {
        "landed" => (
            "state proposed",
            "ok",
            format!("Its state file was read: {said}"),
        ),
        "read" => (
            "state read",
            "hold",
            format!("Its state file was read, and some of it landed nothing: {said}"),
        ),
        _ => (
            "state refused",
            "fail",
            format!("None of its state file was taken: {said}"),
        ),
    })
}

/// **A turn's page in its box.**
pub fn asked_from_said(page: TurnPage) -> &'static str {
    match page {
        TurnPage::Loop => "asked from the Loop page or the agent's Claude Code page",
        TurnPage::Prepare => "asked from the Prepare state page",
    }
}

/// **A turn's proposal kept**, in its box.
pub const PROPOSAL_KEPT_SAID: &str =
    "Its proposed diagram was kept over the board for the operator to accept or discard.";

/// **A turn's proposal in its box**: the word, its hue and the words.
pub fn proposal_line(
    said: Option<crate::store::claude_conversation::ProposalSaid>,
) -> Option<(&'static str, &'static str, String)> {
    use crate::store::claude_conversation::ProposalSaid;
    match said? {
        ProposalSaid::Kept(None) => Some(("proposed", "ok", PROPOSAL_KEPT_SAID.to_owned())),
        ProposalSaid::Kept(Some(left)) => {
            Some(("proposed", "ok", format!("{PROPOSAL_KEPT_SAID} {left}")))
        }
        ProposalSaid::Refused(why) if crate::store::loop_proposal::not_read_back(&why) => Some((
            "proposal not read",
            "hold",
            format!("None of the proposed diagram is drawn. {why}"),
        )),
        ProposalSaid::Refused(why) => Some((
            "proposal refused",
            "fail",
            format!("None of the proposed diagram is drawn. {why}"),
        )),
    }
}

/// A digest as the line shows it: its first twelve characters.
fn short(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

/// **Where weaver-claude named what the run knew in a form not readable**:
/// the turn records none of it and says so in its line.
pub const PROVENANCE_UNREADABLE: &str = "what the run knew was not readable";
/// **Where weaver-claude named nothing of what a development run knew**, a
/// service built before it: the turn records none, which is not a memory
/// of none, and its line says so. A development turn that named it always
/// records its source copies, an empty list where the config names none.
pub const PROVENANCE_NOT_NAMED: &str = "what the run knew was not named by the service";

/// **What a turn's run knew, in one line** (Spec 2.16, 6.3): the mode, the
/// app prompt's digest, and in development the memory's digests and each
/// source copy's commit, each cut to twelve characters, the record holding
/// them whole; empty for a turn recorded before any of it.
pub fn provenance_line(turn: &TurnView) -> String {
    let Some(app) = &turn.app_prompt_sha256 else {
        return String::new();
    };
    let mut parts = vec![
        format!("{} mode", turn.mode.word()),
        format!("app prompt {}", short(app)),
    ];
    if turn.provenance_unreadable {
        parts.push(PROVENANCE_UNREADABLE.to_owned());
    } else if turn.mode == Mode::Development && turn.source_commits.is_none() {
        parts.push(PROVENANCE_NOT_NAMED.to_owned());
    } else if turn.mode == Mode::Development {
        let memory = |d: &Option<String>| d.as_deref().map(short).unwrap_or("none").to_owned();
        parts.push(format!(
            "shared memory {}",
            memory(&turn.shared_memory_sha256)
        ));
        parts.push(format!(
            "agent memory {}",
            memory(&turn.agent_memory_sha256)
        ));
        for source in turn.source_commits.iter().flatten() {
            parts.push(format!(
                "{} {}",
                source.name,
                source
                    .commit
                    .as_deref()
                    .map(short)
                    .unwrap_or("no commit read")
            ));
        }
    }
    parts.join(", ")
}

/// The end's words and hue for a state the store keeps.
fn end_of(state: &str) -> (&'static str, &'static str) {
    match state {
        "done" => ("done", "ok"),
        "failed" => ("failed", "fail"),
        "cut" => ("cut at its bound", "fail"),
        "stopped" => ("stopped", "warn"),
        _ => (
            "lost: weaver-claude no longer holds this run, so its events after those shown are not known",
            "fail",
        ),
    }
}

fn file_line(w: Written) -> FileLine {
    FileLine {
        size: bytes(w.size),
        path: w.path,
    }
}

impl TurnBox {
    /// The box of `turn`, drawn for the page `viewing`.
    pub fn of(agent: &str, turn: TurnView, writes: bool, viewing: TurnPage) -> TurnBox {
        let provenance = provenance_line(&turn);
        let tested = turn.tests.len();
        let (end, dropped, files, awaited) = match turn.end {
            Some(end) => {
                let pairs = crate::claude::follow::pairs(&end.files).len();
                let awaited = if end.at > chrono::Utc::now() - TESTS_AWAITED {
                    pairs.saturating_sub(tested)
                } else {
                    0
                };
                (
                    Some(end_of(&end.state)),
                    Some(end.dropped).filter(|n| *n > 0),
                    end.files.into_iter().map(file_line).collect(),
                    awaited,
                )
            }
            None => (None, None, Vec::new(), 0),
        };
        let missing = files
            .iter()
            .any(|f: &FileLine| f.path == crate::claude::run::MISSING_FILE);
        TurnBox {
            agent_id: agent.to_owned(),
            shown: shown_of(said_of(&turn.events)),
            proposal: proposal_line(turn.proposal),
            asked_from: asked_from_said(turn.page),
            state: state_line(turn.state),
            loop_href: TurnPage::Loop.href(agent),
            prepare_href: TurnPage::Prepare.href(agent),
            viewing: viewing.word(),
            entries_note: None,
            running: end.is_none(),
            polls: end.is_none() || awaited > 0,
            tests: turn.tests.into_iter().map(test_line).collect(),
            missing,
            clears_empty: false,
            begins_session: false,
            session_began: SESSION_LOST,
            awaited: match awaited {
                0 => None,
                1 => Some("Testing 1 draft pair with weaver-wire-test.".to_owned()),
                n => Some(format!("Testing {n} draft pairs with weaver-wire-test.")),
            },
            every: EVERY,
            end,
            dropped,
            files,
            turn_id: turn.turn_id,
            run_id: turn.run_id,
            writer: turn.writer,
            message: turn.message,
            chip: turn.chip,
            when: turn.started_at.format("%Y-%m-%d %H:%M UTC").to_string(),
            provenance,
            writes,
        }
    }
}

/// **The composer's tie to the selection** (act J3, child 3): the selected
/// object's or drawn card's name and its card's text, carried by the
/// composer and sent with the message.
#[derive(Debug, Clone)]
pub(crate) struct Tie {
    pub(crate) name: String,
    pub(crate) card: String,
    /// **A piece of the platform** (Todd's walk of main, 2026-12-08, item
    /// 4): the send names it alone, and the server carries its contract
    /// card.
    pub(crate) part: bool,
    /// The chip's word: an object, or a drawn card.
    pub(crate) kind: &'static str,
    /// The chip's removal: the page's address with no selection, so it
    /// needs no script.
    pub(crate) clear: String,
    /// **A state entry**, on the Prepare state page: its identity, which
    /// the send carries in place of an object and its card.
    pub(crate) entry: Option<String>,
}

/// What Claude Code's tab says where the switch is off.
pub(crate) const STRIP_OFF: &str = "Claude Code is off on this server: its config sets claude_code off. The config is the switch, read at the server's start; no page changes it.";

/// **The talk page's path** (Spec 2.16): an agent's conversation on a page
/// of its own.
const TALK: &str = "/admin/claude-code/agents/{agent}";

/// The talk page of `agent`.
pub(crate) fn talk_href(agent: &str) -> String {
    TALK.replace("{agent}", agent)
}

/// **The panel's rule** on the Loop page and the talk page (the unified
/// design's LoopWide).
pub const CLAUDE_RULES: &str =
    "Edits this loop's files. Changes reach the agent only through Assemble, Apply and Reload.";

/// **The same rule on the agent's Claude Code page**, which stands apart from
/// the loop and its three buttons.
const TALK_RULES: &str = "Edits the files of this agent's loop. Changes reach the agent only through Assemble, Apply and Reload on the Loop page.";

#[derive(Template)]
#[template(path = "claude_talk.html")]
struct TalkPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    claude: ClaudePanel,
}

/// **The talk page**, read as the Loop page is: a grant on the agent reads
/// it, the admin grant writes, and a load asks weaver-claude nothing. It is
/// mounted only where the switch is on.
async fn talk(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id, _) =
        match super::reading::readable(&store, &seams.policy, &headers, &agent).await {
            Ok(read) => read,
            Err(answer) => return answer,
        };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return super::reading::not_found(),
        Err(e) => return fault(e),
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let conversation = match conversation_of(
        &store,
        &session.person_id,
        &id,
        &agent,
        admin,
        TurnPage::Loop,
    )
    .await
    {
        Ok(Some(view)) => view,
        Ok(None) => return super::reading::not_found(),
        Err(e) => return fault(e),
    };
    let claude = ClaudePanel::of(
        &agent,
        TALK_RULES,
        STRIP_OFF,
        true,
        admin,
        None,
        conversation,
        TurnPage::Loop,
    )
    .held_by_hooks(hooks_hold(&store, &agent).await);
    let page = TalkPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        label: format!("{}/{}", row.r#box, row.name),
        agent_id: agent,
        claude,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **The Claude Code panel** (Spec 6.3, 2.16): one component, drawn by
/// `claude_panel.html` on each page that includes it from a member named
/// `claude`. It is the agent's one conversation with Claude Code: the head
/// with the page's rule and the mode line, the log, the composer and the
/// memory. Each page gives it the rule it says and the tie its selection
/// makes; everything else is the conversation's.
pub(crate) struct ClaudePanel {
    pub(crate) agent: String,
    /// The rule under the panel's title.
    pub(crate) rules: &'static str,
    /// Why the panel holds no form, where it holds none.
    pub(crate) said: Option<&'static str>,
    /// **That the hooks hold the agent**, said at the head of the
    /// conversation, which stands beneath it (CodeRabbit on #507).
    pub(crate) held: Option<&'static str>,
    /// The composer's tie to the selection, where the composer stands.
    pub(crate) tie: Option<Tie>,
    /// **The agent's conversation with Claude Code** (child 5c), drawn
    /// from the store where the switch is on.
    pub(crate) conversation: ConversationView,
    /// Whether the person writes to it: the admin grant.
    pub(crate) writes: bool,
    /// **Whether a turn's Read and Stop answer here**: the admin grant, also
    /// where the hooks hold the agent, whose earlier turns keep the two.
    pub(crate) answers: bool,
    /// The line a reader without the admin grant reads under the log.
    pub(crate) read_only: &'static str,
    pub(crate) no_turn: &'static str,
    pub(crate) earlier_said: &'static str,
    /// The composer's message field, rendered.
    pub(crate) composer: String,
    /// The development line's post, made by the panel's load.
    pub(crate) mode: &'static str,
    /// **The page the panel stands on**, which its composer posts.
    pub(crate) page: &'static str,
    /// **The panel's label in its head**, where no tab carries it.
    pub(crate) label: Option<&'static str>,
}

/// **What Claude Code edits**, said on the Claude Code tab on the Loop page
/// and in the panel's head on the Prepare state page (the operator's
/// answer of 2026-12-11).
pub const EDITS: &str = "edits the loop and the state";

impl ClaudePanel {
    /// The panel for `agent`: `rules` the page's rule, `off` what it says
    /// where the switch is off, `on` the switch, `admin` whether the person
    /// holds the admin grant, `tie` the page's selection, `page` the page
    /// it stands on.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn of(
        agent: &str,
        rules: &'static str,
        off: &'static str,
        on: bool,
        admin: bool,
        tie: Option<Tie>,
        conversation: ConversationView,
        page: TurnPage,
    ) -> ClaudePanel {
        ClaudePanel {
            agent: agent.to_owned(),
            rules,
            said: (!on).then_some(off),
            held: None,
            tie: if on && admin { tie } else { None },
            conversation,
            writes: on && admin,
            answers: on && admin,
            read_only: READ_ONLY,
            no_turn: NO_TURN_YET,
            earlier_said: EARLIER,
            composer: Composer::field(false),
            mode: MODE,
            page: page.word(),
            label: (page == TurnPage::Prepare).then_some(EDITS),
        }
    }
}

impl ClaudePanel {
    /// **The panel where the hooks hold the agent** (Spec 2.17): it says so,
    /// in [`hooks_hold`]'s words, and holds no composer, since the column
    /// sends nothing for the agent. The conversation's log stands, with its
    /// turns' Read and Stop.
    pub(crate) fn held_by_hooks(mut self, said: Option<&'static str>) -> ClaudePanel {
        if let Some(said) = said {
            self.held = Some(said);
            self.tie = None;
            self.writes = false;
        }
        self
    }
}

/// **What the column says where the hooks hold the agent** (Spec 2.17).
pub const HOOKS_HOLD_PANEL: &str = "The hooks hold this agent: an outside session, the operator's own Claude Code, works in its folder, so nothing is sent to Claude Code for it here. An operator switches it back on the admin's Claude Code page.";

/// **What the panel says where the hooks hold the agent**, none where the
/// column does: an admin's force-close is said with its remedy (Spec 2.17).
/// A path that cannot be read is logged and read as the column's, since
/// the send's own check refuses a send under the hooks whatever the page
/// drew.
pub(crate) async fn hooks_hold(store: &Store, agent: &str) -> Option<&'static str> {
    let Ok(id) = agent.parse::<AgentId>() else {
        return None;
    };
    match store.agent_path(&id).await {
        Ok(held) if held.closed.is_some() => Some(super::agent_path::CLOSED_SAID),
        Ok(held) => (held.path == crate::store::hooks::Path::Hooks).then_some(HOOKS_HOLD_PANEL),
        Err(e) => {
            tracing::error!("the path holding {agent} could not be read for its panel: {e:#}");
            None
        }
    }
}

/// **The conversation a panel draws**, from the store alone: a page's load
/// asks weaver-claude nothing. `None` where the person holds no grant on
/// the agent, which a page answers as for an unknown agent.
pub(crate) async fn conversation_of(
    store: &Store,
    person: &str,
    id: &AgentId,
    agent: &str,
    writes: bool,
    viewing: TurnPage,
) -> anyhow::Result<Option<ConversationView>> {
    match store.claude_transcript(person, id).await? {
        Some(transcript) => ConversationView::of(agent, transcript, writes, viewing).map(Some),
        None => Ok(None),
    }
}

/// **The conversation as the column draws it**: each turn's box rendered,
/// with the notices between them.
#[derive(Debug, Clone, Default)]
pub struct ConversationView {
    /// Each entry a turn's box, rendered, or a notice's words.
    pub entries: Vec<Entry>,
    pub earlier: bool,
}

#[derive(Debug, Clone)]
pub enum Entry {
    Turn(String),
    Notice(&'static str),
    /// The notice that the next message begins a new session, which the
    /// turn beginning it deletes, out of band.
    Next(&'static str),
}

impl ConversationView {
    /// The view of `transcript`, or the empty view where no turn has run.
    pub fn of(
        agent: &str,
        transcript: Option<Transcript>,
        writes: bool,
        viewing: TurnPage,
    ) -> anyhow::Result<ConversationView> {
        let Some(transcript) = transcript else {
            return Ok(ConversationView::default());
        };
        let latest = transcript.sessions.iter().map(|(o, _)| *o).max();
        let mut entries = Vec::new();
        let mut last: Option<(i32, Mode)> = None;
        for turn in transcript.turns {
            if let Some((ordinal, mode)) = last
                && turn.ordinal > ordinal
            {
                entries.push(Entry::Notice(session_began(mode, turn.mode)));
            }
            last = Some((turn.ordinal, turn.mode));
            entries.push(Entry::Turn(
                TurnBox::of(agent, turn, writes, viewing).render()?,
            ));
        }
        if let (Some((last, _)), Some(latest)) = (last, latest)
            && latest > last
        {
            entries.push(Entry::Next(SESSION_LOST_NEXT));
        }
        Ok(ConversationView {
            entries,
            earlier: transcript.earlier,
        })
    }
}

/// **The mode, read**: the console's switch, beside the modes the core's
/// `credential_status` says its config admits, drawn as the line.
async fn mode(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let in_use = match store.claude_mode_in_use().await {
        Ok(in_use) => in_use.mode,
        Err(e) => return fault(e),
    };
    let answer = super::claude_code::asked(
        store,
        seams,
        &headers,
        crate::claude::asks::ConsoleAsk::Claude(crate::claude::asks::Ask::CredentialStatus),
        move |answer| {
            let line = match answer {
                Answer::Credential(c) if !c.modes.contains(&in_use) => ModeLine {
                    word: "not admitted",
                    hue: "fail",
                    words: Some(NOT_ADMITTED.to_owned()),
                },
                Answer::Credential(_) => match in_use {
                    Mode::Development => ModeLine {
                        word: "development",
                        hue: "warn",
                        words: Some(DEVELOPMENT.to_owned()),
                    },
                    Mode::App => ModeLine {
                        word: "app",
                        hue: "ok",
                        words: Some(APP.to_owned()),
                    },
                },
                Answer::Refused { word, message } => ModeLine {
                    word: "not read",
                    hue: "fail",
                    words: Some(format!(
                        "Claude Code's mode was not read ({word}): {message}"
                    )),
                },
                _ => ModeLine {
                    word: "not read",
                    hue: "fail",
                    words: Some("weaver-claude answered with another kind of answer".to_owned()),
                },
            };
            match line.render() {
                Ok(html) => {
                    let mut answer = Html(html).into_response();
                    answer.extensions_mut().insert(Drawn);
                    answer
                }
                Err(e) => fault(e),
            }
        },
    )
    .await;
    if answer.status().is_success() || answer.status() == StatusCode::UNAUTHORIZED {
        return answer;
    }
    let status = answer.status();
    let words = match axum::body::to_bytes(answer.into_body(), 16 << 10).await {
        Ok(words) => String::from_utf8_lossy(&words).into_owned(),
        Err(_) => "the answer could not be read".to_owned(),
    };
    match (ModeLine {
        word: "not read",
        hue: "fail",
        words: Some(format!(
            "Claude Code's mode was not read: {} {words}",
            status.as_u16()
        )),
    })
    .render()
    {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **The page a box is re-read on**, its query member `page`: the Loop
/// page's where it names none.
#[derive(Deserialize, Default)]
pub(super) struct Viewing {
    #[serde(default)]
    page: Option<String>,
}

/// **A running turn's box, re-read**: the session read without refreshing
/// its last use, the grant checked, the turn from the store, drawn for the
/// page it stands on.
async fn turn_box(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    turn: String,
    viewing: Viewing,
) -> Response {
    let viewing = match viewing.page.as_deref() {
        None | Some("") => TurnPage::Loop,
        Some(word) => match TurnPage::of(word) {
            Some(page) => page,
            None => return (StatusCode::BAD_REQUEST, NOT_A_PAGE).into_response(),
        },
    };
    let (session, id) =
        match super::reading::readable_in_background(&store, &seams.policy, &headers, &agent).await
        {
            Ok(read) => read,
            Err(answer) => return answer,
        };
    if !is_turn_id(&turn) {
        return (
            StatusCode::BAD_REQUEST,
            "a turn is ct- and sixteen lowercase hex",
        )
            .into_response();
    }
    drawn(&store, &session.person_id, &id, &turn, false, viewing).await
}

/// The turn's box as the person reads it, or 404 where it is not theirs to
/// read; `posted` where it answers the turn's post, so the conversation's
/// first turn clears the column's empty line; `viewing` the page it stands
/// on, whose box of an ended turn whose state file was read back on the
/// Prepare state page carries the entries pane's note ([`entries_note`]).
async fn drawn(
    store: &Store,
    person: &str,
    agent: &AgentId,
    turn: &str,
    posted: bool,
    viewing: TurnPage,
) -> Response {
    let (view, writes) = match (
        store.claude_turn_view(person, agent, turn).await,
        store.is_admin(person).await,
    ) {
        (Ok(view), Ok(writes)) => (view, writes),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let Some(view) = view else {
        return (StatusCode::NOT_FOUND, super::reading::NO_SUCH_AGENT).into_response();
    };
    let first = view.sequence == 1;
    let before = if posted && !first {
        match store.claude_turn_begins_session(turn).await {
            Ok(before) => before,
            Err(e) => return fault(e),
        }
    } else {
        None
    };
    let mode = view.mode;
    let mut turn_box = TurnBox::of(agent.as_str(), view, writes, viewing);
    turn_box.clears_empty = posted && first;
    turn_box.entries_note = entries_note(viewing, turn_box.running, turn_box.state.is_some());
    if let Some(before) = before {
        turn_box.begins_session = true;
        turn_box.session_began = session_began(before, mode);
    }
    match turn_box.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **The composer's form**: the message, the drafts folder's files to read
/// with it, and the selection's tie, as the strip's send carries them.
#[derive(Deserialize)]
pub(super) struct TurnForm {
    message: String,
    #[serde(default)]
    context: String,
    #[serde(default)]
    object: String,
    #[serde(default)]
    card: String,
    /// **The piece of the platform the send is tied to** (Todd's walk of
    /// main, 2026-12-08, item 4), by its word, or none.
    #[serde(default)]
    part: String,
    /// **The page the composer stands on** (migration `0070`): `loop` or
    /// `prepare`, the Loop page's where a form names none.
    #[serde(default)]
    page: String,
    /// **The state entry the send is tied to**, on the Prepare state page,
    /// by its identity, or none.
    #[serde(default)]
    entry: String,
}

/// The refusal of a page the console does not stand on, or an entry tie
/// from elsewhere than the Prepare state page or beside another tie.
pub const NOT_A_PAGE: &str = "A send names the page it was asked from, loop or prepare, and only a send from the Prepare state page is tied to a state entry, by its identity, and to nothing else.";

/// **Where a composer's form says it was asked from**: its page, the Loop
/// page's where it names none, and its entry tie, checked for its shape
/// here and as one of the agent's live entries at the send.
fn asked_from(form: &TurnForm) -> Result<AskedFrom, &'static str> {
    let page = match form.page.as_str() {
        "" => TurnPage::Loop,
        word => TurnPage::of(word).ok_or(NOT_A_PAGE)?,
    };
    let entry = match form.entry.as_str() {
        "" => None,
        entry
            if page == TurnPage::Prepare
                && crate::store::state_proposal::is_entry_id(entry)
                && form.object.is_empty()
                && form.card.is_empty()
                && form.part.is_empty() =>
        {
            Some(entry.to_owned())
        }
        _ => return Err(NOT_A_PAGE),
    };
    Ok(AskedFrom { page, entry })
}

/// **The words of a turn the composer could not place**, drawn where the
/// next turn's box would stand.
#[derive(Template)]
#[template(path = "claude_turn_refused.html")]
struct Refused {
    /// `not sent`, `not confirmed` or `sent`.
    label: &'static str,
    hue: &'static str,
    words: String,
}

/// **A sent turn the server could not draw**: it stands, and a reload
/// shows it.
pub const SENT_NOT_DRAWN: &str =
    "The message was sent, and its turn could not be drawn here. Reload the page to see it.";
/// **What an answer of unknown outcome adds**, so a message is not sent
/// twice.
pub const RELOAD_FIRST: &str =
    "Reload the page to see whether its turn stands before sending it again.";

/// **What a lost session's refusal says**: the next session is open, so
/// sending again begins it.
pub const SEND_AGAIN: &str = "Claude Code lost its memory of this conversation's session. The next message begins a new session: send it again.";

/// **A turn posted**: the core's send naming the agent; its answer the new
/// turn's box through htmx, else the page it was asked from, the talk page
/// standing for the Loop page.
async fn post_turn(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    form: Result<Form<TurnForm>, FormRejection>,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let htmx = super::reading::in_place(&headers);
    let ask = match form {
        Ok(Form(f)) => asked_from(&f).and_then(|from| {
            super::claude_code_pages::send_ask(
                f.message,
                &f.context,
                &f.object,
                &f.card,
                &f.part,
                Some(agent.clone()),
            )
            .map(|ask| (ask, from))
        }),
        Err(_) => Err(super::claude_code_pages::NOT_OF_THE_FORM),
    };
    let (ask, from) = match ask {
        Ok(ask) => ask,
        Err(why) => return refused(htmx, StatusCode::BAD_REQUEST, why.to_owned()),
    };
    let page = from.page;
    let back = match page {
        TurnPage::Loop => format!("{}#claude", talk_href(&agent)),
        TurnPage::Prepare => format!("{}#claude", super::prepare::database_href(&agent)),
    };
    let answer = asked_then_from(
        store.clone(),
        seams,
        &headers,
        ask,
        from,
        move |session, ask_id, answer| {
            Box::pin(async move {
                match answer {
                    Answer::Sent { .. } if !htmx => Redirect::to(&back).into_response(),
                    Answer::Sent { .. } => {
                        let Ok(id) = agent.parse::<AgentId>() else {
                            return fault(anyhow::anyhow!("an agent checked is not of its shape"));
                        };
                        match store.claude_turn_of_ask(&ask_id).await {
                            Ok(Some(turn)) => {
                                let answer =
                                    drawn(&store, &session.person_id, &id, &turn, true, page).await;
                                if !answer.status().is_success() {
                                    return sent_not_drawn(anyhow::anyhow!(
                                        "the turn's box answered {}",
                                        answer.status()
                                    ));
                                }
                                // The composer's field emptied, out of band.
                                match axum::body::to_bytes(answer.into_body(), usize::MAX).await {
                                    Ok(html) => Html(format!(
                                        "{}{}",
                                        String::from_utf8_lossy(&html),
                                        Composer::field(true)
                                    ))
                                    .into_response(),
                                    Err(e) => sent_not_drawn(anyhow::Error::from(e)),
                                }
                            }
                            // **A sent turn not drawn is said to be sent**,
                            // the composer emptied, never "not sent".
                            Ok(None) => {
                                sent_not_drawn(anyhow::anyhow!("a turn's send has no turn"))
                            }
                            Err(e) => sent_not_drawn(e),
                        }
                    }
                    Answer::Refused { word, .. } if word == "session_lost" => {
                        refused(htmx, StatusCode::CONFLICT, SEND_AGAIN.to_owned())
                    }
                    Answer::Refused { word, message } => refused(
                        htmx,
                        StatusCode::BAD_GATEWAY,
                        format!("Claude Code refused the message ({word}): {message}"),
                    ),
                    _ => refused(
                        htmx,
                        StatusCode::BAD_GATEWAY,
                        "weaver-claude answered the message with another kind of answer".to_owned(),
                    ),
                }
            })
        },
    )
    .await;
    // **A refusal before the ask** is drawn in place through htmx, since
    // the page's htmx swaps no 4xx or 5xx; a 401 is the frame's to draw.
    if !htmx
        || answer.status().is_success()
        || answer.status() == StatusCode::UNAUTHORIZED
        || answer.extensions().get::<Drawn>().is_some()
    {
        return answer;
    }
    let status = answer.status();
    let words = match axum::body::to_bytes(answer.into_body(), 16 << 10).await {
        Ok(words) => String::from_utf8_lossy(&words).into_owned(),
        Err(_) => "the answer could not be read".to_owned(),
    };
    // **An answer of unknown outcome is never "not sent"**: past the ask,
    // the service may have acted.
    if status.is_server_error() && status != StatusCode::SERVICE_UNAVAILABLE {
        return drawn_as(
            "not confirmed",
            "warn",
            format!("{} {words} {RELOAD_FIRST}", status.as_u16()),
        );
    }
    refused(true, status, words)
}

/// A sent turn the server could not draw: said to be sent, the composer
/// emptied out of band, the fault logged.
fn sent_not_drawn(e: anyhow::Error) -> Response {
    tracing::error!("a sent turn could not be drawn: {e:#}");
    let fragment = Refused {
        label: "sent",
        hue: "ok",
        words: SENT_NOT_DRAWN.to_owned(),
    };
    match fragment.render() {
        Ok(html) => {
            let mut answer = Html(format!("{html}{}", Composer::field(true))).into_response();
            answer.extensions_mut().insert(Drawn);
            answer
        }
        Err(e) => fault(e),
    }
}

/// The mark of a refusal already drawn, on the answer's extensions alone.
#[derive(Clone, Copy)]
struct Drawn;

/// A refusal's words: through htmx a fragment at 200 naming its status,
/// else the bare words at their status.
fn refused(htmx: bool, status: StatusCode, words: String) -> Response {
    if !htmx {
        return (status, words).into_response();
    }
    let words = if status.is_success() {
        words
    } else {
        format!("{} {}", status.as_u16(), words)
    };
    drawn_as("not sent", "fail", words)
}

/// A fragment in the next turn's place, labelled, marked drawn.
fn drawn_as(label: &'static str, hue: &'static str, words: String) -> Response {
    match (Refused { label, hue, words }).render() {
        Ok(html) => {
            let mut answer = Html(html).into_response();
            answer.extensions_mut().insert(Drawn);
            answer
        }
        Err(e) => fault(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(n: i64, body: Value) -> (i64, String, Value) {
        let kind = body["type"].as_str().unwrap_or("").to_owned();
        (n, kind, body)
    }

    /// **A turn's events are drawn as its reply**: text, each tool call
    /// folded with its input in short and its result's first lines, and an
    /// error ending; the session's opening and a clean ending draw nothing.
    ///
    /// Perturbations (measured 2026-12-05): place a result by its order
    /// rather than its call's identity, and the second call takes the first
    /// result; show every line of a result, and the long one is not cut.
    #[test]
    fn a_turns_events_are_drawn_as_its_reply() {
        let long: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let events = vec![
            ev(0, json!({"type": "system", "subtype": "init"})),
            ev(
                1,
                json!({"type": "assistant", "message": {"content": [
                    {"type": "text", "text": "Writing the wire."},
                    {"type": "tool_use", "id": "t1", "name": "Write", "input": {"file_path": "put_turn.py", "content": "x"}},
                    {"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": "python3 test_put_turn.py"}}
                ]}}),
            ),
            ev(
                2,
                json!({"type": "user", "message": {"content": [
                    {"type": "tool_result", "tool_use_id": "t2", "content": [{"type": "text", "text": long}], "is_error": true},
                    {"type": "tool_result", "tool_use_id": "t1", "content": "written"}
                ]}}),
            ),
            ev(
                3,
                json!({"type": "result", "is_error": false, "result": "Done."}),
            ),
            ev(
                4,
                json!({"type": "result", "is_error": true, "result": "the bound was met"}),
            ),
        ];
        let said = said_of(&events);
        assert_eq!(said.len(), 4, "{said:?}");
        assert_eq!(said[0], Said::Text("Writing the wire.".into()));
        assert_eq!(
            said[1],
            Said::Tool {
                name: "Write".into(),
                input: "put_turn.py".into(),
                result: Some("written".into()),
                error: false
            }
        );
        let Said::Tool {
            input,
            result: Some(result),
            error: true,
            ..
        } = &said[2]
        else {
            panic!("the second call carries its own result: {said:?}");
        };
        assert_eq!(input, "python3 test_put_turn.py");
        assert!(result.starts_with("line 1\n"), "{result}");
        assert!(result.ends_with("line 12\n... 8 more lines"), "{result}");
        assert_eq!(said[3], Said::Error("the bound was met".into()));
    }

    /// **A run of tool calls is set apart and folded as one, and the text
    /// between runs is markdown** (Spec 6.3; the operator's walk of
    /// 2026-12-10): two calls with nothing written between them are one
    /// run naming each tool once, its error marked where any call erred;
    /// the text after them is another part, drawn by the markdown writer.
    ///
    /// Perturbations (measured 2026-12-10): start a run at every call, and
    /// the two calls are two runs; drop the run's error, and it is false.
    #[test]
    fn a_run_of_tool_calls_is_one_fold_and_the_text_is_markdown() {
        let call = |name: &str, error: bool| Said::Tool {
            name: name.into(),
            input: "x".into(),
            result: Some("y".into()),
            error,
        };
        let shown = shown_of(vec![
            Said::Text("Reading **two** files.".into()),
            call("Read", false),
            call("Read", true),
            call("Write", false),
            Said::Text("Done.".into()),
            call("Bash", false),
            Said::Error("the bound was met".into()),
        ]);
        assert_eq!(shown.len(), 5, "{shown:?}");
        assert_eq!(
            shown[0],
            Shown::Reply("<p>Reading <strong>two</strong> files.</p>\n".into())
        );
        let Shown::Tools(run) = &shown[1] else {
            panic!("{shown:?}");
        };
        assert_eq!(run.calls.len(), 3);
        assert_eq!(run.said, "3 tool calls: Read, Write");
        assert!(run.errors);
        assert_eq!(shown[2], Shown::Reply("<p>Done.</p>\n".into()));
        let Shown::Tools(run) = &shown[3] else {
            panic!("{shown:?}");
        };
        assert_eq!(
            (run.said.as_str(), run.errors),
            ("1 tool call: Bash", false)
        );
        assert_eq!(shown[4], Shown::Error("the bound was met".into()));
    }

    /// **The message's field grows with the message and can be drawn
    /// taller** (Spec 6.3; the operator's walk of 2026-12-10): the
    /// composer's rule sizes the field by its content and keeps it
    /// resizable: up to a third of the laptop pattern's fixed strip, so the
    /// log keeps its rows (CodeRabbit on #411), and up to a third of the
    /// window in the wide grid's full-height column.
    ///
    /// Perturbation (measured 2026-12-10): drop `field-sizing`, and the
    /// rule is missing; bound the field by the window in the strip too, and
    /// the strip's rule is missing.
    #[test]
    fn the_message_field_grows_with_the_message() {
        let sheet = include_str!("../../assets/surfaces/instrument.css");
        assert!(
            sheet.contains(
                ".strip-compose textarea { flex: 1 1 12em; min-height: 2lh; max-height: calc(var(--loop-strip-h) / 3); field-sizing: content; resize: vertical; }"
            ),
            "the composer's rule in the strip"
        );
        let wide = sheet
            .split("@container fit (min-width: 3072px) {")
            .nth(1)
            .and_then(|rest| rest.split("\n}").next())
            .expect("the wide grid's block");
        assert!(
            wide.contains(".loop-strip .strip-compose textarea { max-height: 33vh; }"),
            "the composer's rule in the wide grid"
        );
    }

    fn ended_turn(files: &[&str], at: chrono::DateTime<chrono::Utc>, tested: bool) -> TurnView {
        TurnView {
            turn_id: "ct-0000000000000001".into(),
            sequence: 1,
            ordinal: 1,
            mode: Mode::App,
            app_prompt_sha256: None,
            shared_memory_sha256: None,
            agent_memory_sha256: None,
            source_commits: None,
            provenance_unreadable: false,
            writer: "ada".into(),
            message: "Draft it.".into(),
            chip: None,
            run_id: "cr-0000000000000001".into(),
            started_at: at,
            end: Some(crate::store::claude_conversation::Ended {
                state: "done".into(),
                events: 0,
                dropped: 0,
                at,
                files: files
                    .iter()
                    .map(|path| Written {
                        path: (*path).into(),
                        size: 1,
                        sha256: None,
                    })
                    .collect(),
            }),
            events: Vec::new(),
            proposal: None,
            page: TurnPage::Loop,
            state: None,
            tests: if tested {
                vec![crate::store::claude_conversation::TestRow {
                    draft: "put_turn".into(),
                    state: "passed".into(),
                    exit: Some(0),
                    millis: 42,
                    output: String::new(),
                    output_bytes: 0,
                    said: String::new(),
                }]
            } else {
                Vec::new()
            },
        }
    }

    /// **The entries pane's note** stands on the Prepare state page alone,
    /// for an ended turn whose state file was read back, whether the box
    /// answers a re-read or the turn's own post (CodeRabbit on #431): a
    /// turn ended before its post drew its box is never re-read.
    ///
    /// `drawn` sets the note from this alone, whatever `posted`, so a
    /// post's answer of an ended turn carries it as a re-read does.
    ///
    /// Perturbation (measured 2026-12-11): drop `!running` from
    /// `entries_note`, and a running turn's box carries the note.
    #[test]
    fn the_entries_note_stands_for_an_ended_turn_on_prepare_alone() {
        assert_eq!(
            entries_note(TurnPage::Prepare, false, true),
            Some(ENTRIES_NOTE)
        );
        assert_eq!(entries_note(TurnPage::Prepare, true, true), None);
        assert_eq!(entries_note(TurnPage::Prepare, false, false), None);
        assert_eq!(entries_note(TurnPage::Loop, false, true), None);
    }

    /// **An ended turn's box re-reads itself while a draft pair it wrote
    /// awaits its test** (child 5d), and stops once the test is written or
    /// the wait has passed; a turn that wrote no pair stops at its end. A
    /// pair is a `<name>.py` at the folder's root with its `test_<name>.py`,
    /// under a name the runner takes.
    ///
    /// Perturbation (measured 2026-12-05): re-read only while the turn
    /// runs, and the box awaiting its test does not re-read.
    #[test]
    fn an_ended_box_re_reads_while_its_test_is_awaited() {
        let now = chrono::Utc::now();
        let pair = ["put_turn.py", "test_put_turn.py"];
        let awaiting = TurnBox::of(
            "ag-0000000000000001",
            ended_turn(&pair, now, false),
            true,
            TurnPage::Loop,
        );
        assert!(awaiting.polls && !awaiting.running);
        assert_eq!(
            awaiting.awaited.as_deref(),
            Some("Testing 1 draft pair with weaver-wire-test.")
        );
        assert!(
            !TurnBox::of(
                "ag-0000000000000001",
                ended_turn(&pair, now, true),
                true,
                TurnPage::Loop
            )
            .polls
        );
        let old = now - TESTS_AWAITED - chrono::Duration::minutes(1);
        assert!(
            !TurnBox::of(
                "ag-0000000000000001",
                ended_turn(&pair, old, false),
                true,
                TurnPage::Loop
            )
            .polls
        );
        for files in [
            &["put_turn.py"][..],
            &["test_put_turn.py"],
            &["sub/put_turn.py", "sub/test_put_turn.py"],
            &["fake_harness.py", "test_fake_harness.py"],
        ] {
            assert!(
                !TurnBox::of(
                    "ag-0000000000000001",
                    ended_turn(files, now, false),
                    true,
                    TurnPage::Loop
                )
                .polls,
                "{files:?}"
            );
        }
    }

    /// **An input or a result past its bound is cut at a character's
    /// edge**, never inside one.
    #[test]
    fn a_cut_falls_at_a_characters_edge() {
        let text = "\u{e9}".repeat(200);
        let short = cut(&text, INPUT_BYTES);
        assert!(short.len() <= INPUT_BYTES + 3);
        assert!(short.ends_with("..."));
        assert_eq!(cut("short", INPUT_BYTES), "short");
    }
}
