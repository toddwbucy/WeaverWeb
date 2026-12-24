//! **Claude Code's run** (Spec 2.16 and 8.4). One run at a time, of a fixed
//! command, in the drafts folder, its environment built from nothing: the
//! config's `PATH`, `HOME` and `CLAUDE_CONFIG_DIR` in the state folder, the
//! traffic switch, and exactly the one credential's variable. The message
//! and its context go in on standard input, closed after them. The child
//! leads a process group of its own, and **every end ends the whole group**
//! before the next run is admitted: an exit, the bound and a `stop` alike.
//! The group is sent `SIGTERM`, and `SIGKILL` once the grace passes with any
//! member left, the leader exited or not, so a process that ignores
//! `SIGTERM` or that the leader left behind goes with it. The group's
//! number is held while any member stands, so it names no other group.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use chrono::Utc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, watch};

use super::asks::{Answer, Context, Credential, Primitive, Provenance, Refusal, RunState, Written};
use super::config::{ClaudeConfig, Mode};
use super::credential::{self, Checked, Kind, Outcome, Secret, Status, Store, Stored};
use super::drafts;
use super::hooks_folder;
use crate::link::dir_at::Dir;
use sha2::Digest;

/// The largest message a `send` carries.
pub const MESSAGE_BOUND: usize = 64 << 10;
/// The most context a `send` carries, files and texts together.
pub const CONTEXT_BOUND: usize = 1 << 20;
/// The most entries a laying of the prepared state names, a seed's own.
pub const STATE_ENTRIES: usize = crate::state_value::ENTRIES_MOST;
/// **The bound of one entry's file of the prepared state**: a value at its
/// bound, 61,440 bytes, with its entry's key and sentence around it, each
/// escaped as JSON at worst six bytes a byte (755 bytes, 4,530 escaped).
pub const STATE_FILE_BOUND: usize = 72 << 10;
/// A run's wall clock.
pub const RUN_BOUND: Duration = Duration::from_secs(15 * 60);
/// How long a run is given to end after `SIGTERM`, before `SIGKILL`.
pub const STOP_GRACE: Duration = Duration::from_secs(10);
/// The largest file `read` answers.
pub const READ_BOUND: u64 = 1 << 20;
/// The largest missing-primitives report read.
pub const MISSING_BOUND: u64 = 256 << 10;
/// The most of a check's output kept to read its outcome.
pub const OUTPUT_KEPT: usize = 64 << 10;
/// The runs a `run` can still name.
pub const RUNS_KEPT: usize = 16;
/// The missing-primitives report, at the drafts folder's root.
pub const MISSING_FILE: &str = "missing.json";
/// Claude Code's own config folder, in the state folder.
pub const CONFIG_DIR: &str = "claude-config";
/// **Where Claude Code keeps its sessions** in its config folder: one
/// folder per working folder, each session a `<uuid>.jsonl` file in it.
/// Claude Code's own layout, read to say a session is gone before a
/// `--resume` that would fail.
pub const SESSIONS_DIR: &str = "projects";
/// The longest event line kept; a longer one is read and let go.
pub const EVENT_LINE_BOUND: usize = 256 << 10;
/// The events a run keeps, by count and by bytes.
pub const EVENTS_KEPT: usize = 4096;
pub const EVENTS_KEPT_BYTES: usize = 4 << 20;
/// The most of a run's events one `run` answers, in bytes, past the first.
pub const EVENTS_ANSWERED: usize = 1 << 20;
/// **The most of a run's files an answer carries**, their JSON's bytes:
/// the first files within it, so every answer of a run, its events, its
/// files and the rest, stays within the client's line.
pub const FILES_ANSWERED: usize = 192 << 10;
const _: () = assert!(
    EVENTS_ANSWERED + EVENT_LINE_BOUND + FILES_ANSWERED + (64 << 10)
        < super::client::ANSWER_LINE_BOUND
);
/// How long the stream's read is given past the run's end, before it is
/// let go: a process outside the group holding the pipe never holds it.
pub const OUTPUT_DRAIN: Duration = Duration::from_secs(2);

/// The run's fixed prompt; the message and its context follow on standard
/// input. It names the loop contract's version the drafts are written for,
/// `weaver-loop/3` since WeaverAgent's `cffb87ef` (Spec 6.3), so an
/// object's prompt digest says which version its pair was written under.
pub const RUN_PROMPT: &str = "The task and its context are on standard input. Work only in the current folder. Each wire you write is for version 3 of the loop contract, weaver-loop/3, and its test runs one pass of it through fake_harness.run_pass. The folder reference/ holds the board, the stand-in and the contract, to read and never to edit.";

/// **The shipped app prompt** (the operator's ruling of 2026-12-05, Spec
/// 2.16): Weaver Web's prose for its own Claude Code, saying what the
/// application is, what an agent and its loop are, where Claude Code fits
/// and why its surroundings are shaped as they are. Distinct from an
/// agent's system prompt, the operator's text seeded into the agent's
/// state. The repository's text, reviewed as code; an admin edits the text
/// in use on IAM's Claude Code page, which the console keeps
/// (`store::app_prompt`) and sends with each send, and a send that carries
/// none runs under this one. The agent's facts follow on standard input,
/// filled by the server at each turn.
pub const APP_PROMPT: &str = include_str!("app-prompt.md");
/// **The shipped development app prompt** (Spec 2.16): the development
/// deployment, Claude Code's role in it, the source it may read, and how
/// it differs from the application an operator gets. Edited in IAM as the
/// app mode's is.
pub const DEVELOPMENT_APP_PROMPT: &str = include_str!("app-prompt-development.md");

/// **The shipped app prompt of `mode`.**
pub fn shipped(mode: Mode) -> &'static str {
    match mode {
        Mode::App => APP_PROMPT,
        Mode::Development => DEVELOPMENT_APP_PROMPT,
    }
}
/// **The most an app prompt may be**, in bytes: 64 KiB, beside the run's
/// message (64 KiB) and context (1 MiB), all three within the service's
/// request line (2 MiB) after JSON's escaping doubles the worst of them.
pub const APP_PROMPT_BOUND: usize = 64 << 10;
const _: () = assert!(APP_PROMPT.len() <= APP_PROMPT_BOUND);
const _: () = assert!(DEVELOPMENT_APP_PROMPT.len() <= APP_PROMPT_BOUND);

/// **The folder of the app prompts' files**, in the state folder: one file
/// a run, named by the run, written before it starts and removed at its
/// end, and the folder swept at the service's start.
pub const APP_PROMPTS_DIR: &str = "app-prompts";

/// **The digest of what a run runs under**: the fixed prompt and the app
/// prompt it was given, so an object's prompt digest says both.
pub fn prompt_sha256(app_prompt: &str) -> String {
    let mut fixed = RUN_PROMPT.as_bytes().to_vec();
    fixed.extend_from_slice(b"\n\n");
    fixed.extend_from_slice(app_prompt.as_bytes());
    super::fixtures::sha256(&fixed)
}

/// **The app prompts' folder stands as a folder of its own**, never a link
/// to another: a development run may write the state folder, and a link
/// put there would carry the sweep's removals and the prompts' files into
/// whatever folder it names.
fn prompts_folder(dir: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(std::io::Error::other(
            "the app prompts' folder is a link or not a folder, and is not followed",
        ));
    }
    Ok(())
}

/// **An app prompt's file for the run `id`**, written new (never over a
/// file or through a link), readable by this service's user alone. The
/// folder is made where it is missing, and refused where it is a link.
fn write_app_prompt(state: &Path, id: &str, text: &str) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let dir = state.join(APP_PROMPTS_DIR);
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => prompts_folder(&dir)?,
        Err(e) => return Err(e),
    }
    let path = dir.join(format!("{id}.md"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(path)
}

/// **The app prompts' files a run left**, removed: at the service's start,
/// where a run was cut by the service's own end. The count removed. A
/// folder that is a link is refused, and nothing it names is removed.
pub fn sweep_app_prompts(state: &Path) -> std::io::Result<usize> {
    let dir = state.join(APP_PROMPTS_DIR);
    match prompts_folder(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    }
    let entries = std::fs::read_dir(&dir)?;
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// **What Claude Code would read as instructions or code from its working
/// folder**: project settings (whose hooks run commands), MCP servers and
/// memory files. The run's working folder is the drafts folder, where it
/// writes, so it may write none of these, and a send is refused while one
/// stands ([`drafts::planted`]).
pub const PLANTED: &[&str] = &[".claude", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md"];

/// **The denials both modes carry**: every MCP tool, WebFetch, every
/// write to the working folder's settings, MCP and memory files, and every
/// write to the reference folder. Measured honoured under
/// `bypassPermissions` with Claude Code 2.1.337 on 2026-12-05: WebFetch and
/// an MCP tool denied are not offered at all, and a write denied is
/// refused.
pub const DENIED: &str = "mcp__*,WebFetch,Edit(./.claude/**),Write(./.claude/**),\
     Edit(./.mcp.json),Write(./.mcp.json),Edit(./CLAUDE.md),Write(./CLAUDE.md),\
     Edit(./CLAUDE.local.md),Write(./CLAUDE.local.md),\
     Edit(./reference/**),Write(./reference/**)";

/// App: the built-in tools restricted to reading, searching, listing
/// and writing files, reads and writes pre-approved under the working
/// folder alone. Glob and Grep take the read rule, so a search outside the
/// folder is denied with the read (measured with Claude Code 2.1.337 on
/// 2026-12-05: Glob and Grep in the folder answered, on another path
/// denied).
pub const CONTAINED_TOOLS: &str = "Read,Edit,Write,Glob,Grep";
pub const CONTAINED_ALLOWED: &str = "Read(./**),Edit(./**),Write(./**)";
/// **App mode denies WebSearch too**, beside [`DENIED`]: the search runs
/// on the API's side, past the unit's network limit, so only development
/// mode keeps it (the Planner's answer of 2026-12-05).
pub const APP_DENIED_TOO: &str = "WebSearch";
/// Development: Claude Code's built-in tools, every call allowed but the
/// denials (`bypassPermissions`), with the operating system as the
/// boundary: the service's account and its unit's walls.
pub const DEVELOPMENT_TOOLS: &str = "default";

/// **The session's argument**: a new session begun under the identity the
/// server minted, or one Claude Code holds resumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session<'a> {
    Begin(&'a str),
    Resume(&'a str),
}

/// **A run's command after the program** (Spec 8.4), for each mode. Both:
/// print mode with the fixed prompt; the run's own app prompt file; the
/// user's settings alone, never the working folder's; no MCP configuration
/// but one named here, and none is; [`DENIED`]; the stream of events out;
/// and the session's argument. **App** adds safe mode, which loads no hook,
/// MCP server, memory file, skill or plugin; the contained tools with
/// reads and writes pre-approved under the working folder; WebSearch
/// denied; and every other call denied (`dontAsk`). **Development** runs
/// without safe mode, so Claude Code's user-level memory and its own memory
/// of the working folder load, with its built-in tools and every call
/// allowed but the denials (`bypassPermissions`), and each source copy of
/// `sources` given to read (`--add-dir`) and denied every write by its
/// absolute path (`//` and the path without its own leading `/`: measured
/// with Claude Code 2.1.337 on 2026-12-05, a denial written with one `/`
/// is read against the working folder and a write went through). The
/// source paths come from the service's config, never an ask. Nothing of
/// an ask enters the line but the session's identity, and only once
/// [`is_session`] holds of it. Not `--bare`, which reads no long-lived
/// token.
pub fn run_args(
    mode: Mode,
    session: Option<Session<'_>>,
    app_prompt: &str,
    sources: &[&str],
) -> Vec<String> {
    let app_denied = format!("{DENIED},{APP_DENIED_TOO}");
    let development_denied = std::iter::once(DENIED.to_owned())
        .chain(sources.iter().flat_map(|path| {
            let path = path.trim_end_matches('/');
            [format!("Edit(/{path}/**)"), format!("Write(/{path}/**)")]
        }))
        .collect::<Vec<_>>()
        .join(",");
    let mut args: Vec<&str> = vec![
        "-p",
        RUN_PROMPT,
        // **The flag carries the app prompt**, never an agent's system
        // prompt: it names the run's own file, a path of this service's
        // making, so nothing of an ask enters the line.
        "--append-system-prompt-file",
        app_prompt,
    ];
    match mode {
        Mode::App => args.extend([
            "--safe-mode",
            "--setting-sources",
            "user",
            "--strict-mcp-config",
            "--tools",
            CONTAINED_TOOLS,
            "--allowedTools",
            CONTAINED_ALLOWED,
            "--disallowedTools",
            &app_denied,
            "--permission-mode",
            "dontAsk",
        ]),
        Mode::Development => {
            args.extend([
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--tools",
                DEVELOPMENT_TOOLS,
                "--disallowedTools",
                &development_denied,
                "--permission-mode",
                "bypassPermissions",
            ]);
            for path in sources {
                args.extend(["--add-dir", path]);
            }
        }
    }
    args.extend(["--output-format", "stream-json", "--verbose"]);
    let mut args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    match session {
        Some(Session::Begin(id)) => args.extend(["--session-id".to_owned(), id.to_owned()]),
        Some(Session::Resume(id)) => args.extend(["--resume".to_owned(), id.to_owned()]),
        None => {}
    }
    args
}

/// **Whether `id` is a session's identity**: a UUID in its hyphenated
/// lowercase form, and nothing else, since it enters the command line.
pub fn is_session(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok_and(|u| u.hyphenated().to_string() == id)
}

/// The most sessions' folders a search for a session walks.
pub const SESSION_FOLDERS: usize = 4096;

/// **Whether Claude Code holds the session `id`**: its file stands, a
/// regular file, in one of the sessions' folders of its config folder;
/// none where that folder is missing. Refused `unreadable` where the
/// search cannot say the file is absent: the folder not listed, or more
/// than [`SESSION_FOLDERS`] in it, so `session_lost` is only ever said of
/// a session searched for in every folder.
fn session_stands(state: &Path, id: &str) -> Result<bool, Refusal> {
    let unreadable = |e: std::io::Error| {
        Refusal::new(
            "unreadable",
            format!("Claude Code's sessions could not be listed: {e}"),
        )
    };
    let folders = match std::fs::read_dir(state.join(CONFIG_DIR).join(SESSIONS_DIR)) {
        Ok(folders) => folders,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(unreadable(e)),
    };
    let name = format!("{id}.jsonl");
    for (walked, folder) in folders.enumerate() {
        if walked == SESSION_FOLDERS {
            return Err(Refusal::new(
                "unreadable",
                format!(
                    "Claude Code keeps more than {SESSION_FOLDERS} sessions' folders, so whether it holds the session is not known"
                ),
            ));
        }
        let folder = folder.map_err(unreadable)?;
        if folder.file_type().is_ok_and(|t| t.is_dir())
            && std::fs::symlink_metadata(folder.path().join(&name)).is_ok_and(|m| m.is_file())
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The token's check: one turn with no tool, under the run's safe mode and
/// settings, which spends one turn of the subscription. With no tool to
/// call, one turn is all it can spend.
pub const CHECK_ARGS: &[&str] = &[
    "-p",
    "Reply with the single word ok.",
    "--safe-mode",
    "--setting-sources",
    "user",
    "--strict-mcp-config",
    "--tools",
    "",
    "--output-format",
    "json",
];

/// The words of a failed turn that read as the credential refused: Claude
/// Code prints a failure inside the run, missing authentication among
/// them, as the result on standard output (its headless page).
const REFUSED_WORDS: &[&str] = &[
    "authentication",
    "unauthorized",
    "401",
    "invalid api key",
    "invalid bearer",
    "oauth token",
    "/login",
];

/// The bounds, a seam the tests shorten.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    pub run: Duration,
    pub stop_grace: Duration,
    pub check: Duration,
}

impl Default for Bounds {
    fn default() -> Bounds {
        Bounds {
            run: RUN_BOUND,
            stop_grace: STOP_GRACE,
            check: credential::CHECK_BOUND,
        }
    }
}

/// A run as `run` answers it.
#[derive(Debug, Clone)]
struct Record {
    id: String,
    state: RunState,
    exit: Option<i32>,
    files: Vec<Written>,
    events: Arc<Mutex<Events>>,
    /// The digest of the fixed prompt and the app prompt the run was given.
    prompt_sha256: String,
}

/// **A run's events**, each with its length, as the stream wrote them, and
/// the count let go.
#[derive(Debug, Default)]
struct Events {
    kept: Vec<(serde_json::Value, usize)>,
    bytes: usize,
    dropped: u64,
}

impl Events {
    /// One line of the stream: kept where it is a JSON object within the
    /// run's bounds, otherwise counted; an empty line is neither.
    fn line(&mut self, line: &[u8]) {
        if line.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        // **An event is measured as it is answered**, written again from
        // its value, which may be longer than its line (`1e15` is written
        // `1000000000000000.0`), so the bounds hold of the answer.
        let event = serde_json::from_slice::<serde_json::Value>(line)
            .ok()
            .filter(serde_json::Value::is_object)
            .and_then(|event| {
                let len = serde_json::to_vec(&event).ok()?.len();
                (len <= EVENT_LINE_BOUND
                    && self.kept.len() < EVENTS_KEPT
                    && self.bytes + len <= EVENTS_KEPT_BYTES)
                    .then_some((event, len))
            });
        match event {
            Some((event, len)) => {
                self.bytes += len;
                self.kept.push((event, len));
            }
            None => self.dropped += 1,
        }
    }
}

/// The run in flight.
struct Current {
    id: String,
    stop: Option<oneshot::Sender<()>>,
    ended: watch::Receiver<bool>,
}

#[derive(Default)]
struct Inner {
    current: Option<Current>,
    runs: VecDeque<Record>,
}

/// **The runner**: the run in flight, the runs kept, and the credential.
pub struct Runner {
    cfg: Arc<ClaudeConfig>,
    bounds: Bounds,
    store: Store,
    inner: Mutex<Inner>,
    /// Holds a credential write or check, so they never interleave.
    credential: tokio::sync::Mutex<()>,
    /// Holds a laying of the prepared state, so two never remove each
    /// other's staging files, and a run's start, so none starts mid-laying.
    laying: Mutex<()>,
    /// **The order connections were accepted in**, one number each.
    order: std::sync::atomic::AtomicU64,
    /// **Each agent's folder's last open or close**, by its connection's
    /// number, read and written under `laying`.
    switched: Mutex<std::collections::HashMap<String, u64>>,
}

/// How a run ended.
enum End {
    Exited(Option<i32>),
    Cut,
    Stopped,
    Lost,
}

impl Runner {
    pub fn new(cfg: Arc<ClaudeConfig>, bounds: Bounds) -> Runner {
        let store = Store::new(&cfg.state);
        match store.sweep() {
            Ok(0) => {}
            Ok(n) => tracing::warn!(
                n,
                "temporary copies of the credential a cut write left were removed"
            ),
            Err(e) => {
                tracing::error!("the state folder could not be swept of temporary copies: {e}")
            }
        }
        match sweep_app_prompts(&cfg.state) {
            Ok(0) => {}
            Ok(n) => tracing::warn!(
                n,
                "app prompt files runs cut at the service's end left were removed"
            ),
            Err(e) => tracing::error!("the app prompts' folder could not be swept: {e}"),
        }
        Runner {
            cfg,
            bounds,
            store,
            inner: Mutex::new(Inner::default()),
            credential: tokio::sync::Mutex::new(()),
            laying: Mutex::new(()),
            order: std::sync::atomic::AtomicU64::new(0),
            switched: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// **The next connection's number**, taken as it is accepted.
    pub fn accepted(&self) -> u64 {
        self.order.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }

    /// **An open or a close in its turn** (CodeRabbit and the Planner's
    /// review of #507): one whose connection was accepted before the
    /// agent's last open or close carried out is refused `superseded` and
    /// does nothing, so an open the server gave up on and set back with a
    /// close never runs after that close. Called under `laying`.
    fn in_turn(&self, agent: &str, ordinal: u64) -> Result<(), Refusal> {
        let mut switched = self.switched.lock().unwrap_or_else(|e| e.into_inner());
        if switched.get(agent).is_some_and(|last| *last > ordinal) {
            return Err(Refusal::new(
                "superseded",
                "a later open or close of this folder ran first, so this one did nothing",
            ));
        }
        switched.insert(agent.to_owned(), ordinal);
        Ok(())
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The stored credential, or the refusal that says why there is none.
    fn stored(&self) -> Result<Stored, Refusal> {
        match self.store.read() {
            Ok(Some(stored)) => Ok(stored),
            Ok(None) => Err(Refusal::new("not_set", "no credential is set")),
            Err(reason) => Err(Refusal::new("unreadable", reason)),
        }
    }

    /// **The prompt's body**: the message, then each part of the context
    /// under its name, all of it within the bounds.
    fn body(&self, message: &str, context: &[Context]) -> Result<Vec<u8>, Refusal> {
        if message.len() > MESSAGE_BOUND {
            return Err(Refusal::new(
                "too_large",
                format!("a message is at most {MESSAGE_BOUND} bytes"),
            ));
        }
        let mut body = message.as_bytes().to_vec();
        let mut used = 0usize;
        for part in context {
            let left = CONTEXT_BOUND.saturating_sub(used);
            let (name, text) = match part {
                Context::File(path) => {
                    let bytes = drafts::read(&self.cfg.drafts, path, left as u64).map_err(|r| {
                        if r.word == "too_large" {
                            Refusal::new(
                                "too_large",
                                format!("the context is at most {CONTEXT_BOUND} bytes"),
                            )
                        } else {
                            r
                        }
                    })?;
                    (format!("file {path}"), bytes)
                }
                Context::Text { name, text } => (name.clone(), text.as_bytes().to_vec()),
            };
            used += text.len();
            if used > CONTEXT_BOUND {
                return Err(Refusal::new(
                    "too_large",
                    format!("the context is at most {CONTEXT_BOUND} bytes"),
                ));
            }
            body.extend_from_slice(format!("\n\n--- {name} ---\n").as_bytes());
            body.extend_from_slice(&text);
        }
        Ok(body)
    }

    /// **The folder an ask works in**: the drafts folder, or the agent's
    /// folder in it, made where `make` holds; refused `not_found` where it
    /// is missing and not made.
    fn folder(&self, agent: Option<&str>, make: bool) -> Result<PathBuf, Refusal> {
        Ok(self.folder_dir(agent, make)?.0)
    }

    /// The folder an ask works in, as [`Self::folder`], with the directory
    /// the agent's folder was checked on, which a run starts in.
    fn folder_dir(
        &self,
        agent: Option<&str>,
        make: bool,
    ) -> Result<(PathBuf, Option<Dir>), Refusal> {
        let Some(agent) = agent else {
            return Ok((self.cfg.drafts.clone(), None));
        };
        let (path, dir) = drafts::agent_dir(&self.cfg.drafts, agent, make)?
            .ok_or_else(|| Refusal::new("not_found", "no drafts folder stands for that agent"))?;
        Ok((path, Some(dir)))
    }

    /// **`send`**: a run begun, its identity answered at once. Refused
    /// `busy` while one runs, `not_set` with no credential, `too_large`
    /// past a bound, `planted` while a file Claude Code would read stands,
    /// `malformed` for a session not of its shape, and `session_lost` for a
    /// session named as continuing that Claude Code no longer holds.
    pub fn send(self: &Arc<Self>, turn: Turn<'_>) -> Result<(String, Provenance), Refusal> {
        // **A run in flight is said first**: its session's file may not
        // stand yet, which no later check reads as a session lost.
        if self.inner().current.is_some() {
            return Err(Refusal::new(
                "busy",
                "a run is in flight, and one runs at a time",
            ));
        }
        if !self.cfg.admits(turn.mode) {
            return Err(Refusal::new(
                "mode_not_admitted",
                format!(
                    "this service's config does not admit {} mode, so the run is refused",
                    turn.mode.word()
                ),
            ));
        }
        let app_prompt = turn.app_prompt.unwrap_or(shipped(turn.mode));
        if app_prompt.is_empty() || app_prompt.len() > APP_PROMPT_BOUND {
            return Err(Refusal::new(
                "too_large",
                format!(
                    "an app prompt is 1 to {APP_PROMPT_BOUND} bytes, and this one is {}",
                    app_prompt.len()
                ),
            ));
        }
        let body = self.body(turn.message, turn.context)?;
        let (folder, dir) = self.folder_dir(turn.agent, true)?;
        unplanted(&self.cfg.drafts, dir.as_ref(), false)?;
        drafts::lay_reference(&self.cfg.drafts, dir.as_ref())?;
        let session = match turn.session {
            None => None,
            Some(id) if !is_session(id) => {
                return Err(Refusal::new(
                    "malformed",
                    "a session is named by a UUID in its hyphenated lowercase form",
                ));
            }
            Some(id) => match (session_stands(&self.cfg.state, id)?, turn.continues) {
                (true, _) => Some(Session::Resume(id)),
                (false, true) => {
                    return Err(Refusal::new(
                        "session_lost",
                        "Claude Code no longer holds the session, so the earlier turns are not in its memory",
                    ));
                }
                (false, false) => Some(Session::Begin(id)),
            },
        };
        let stored = self.stored()?;
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| Refusal::new("failed", e.to_string()))?;
        let id = format!("cr-{}", drafts::hex(&nonce));
        let file = write_app_prompt(&self.cfg.state, &id, app_prompt).map_err(|e| {
            Refusal::new(
                "failed",
                format!("the app prompt's file could not be written: {e}"),
            )
        })?;
        let Some(named) = file.to_str() else {
            let _ = std::fs::remove_file(&file);
            return Err(Refusal::new(
                "failed",
                "the state folder's path is not UTF-8",
            ));
        };
        let sources: Vec<&str> = self
            .cfg
            .sources
            .iter()
            .filter_map(|s| s.path.to_str())
            .collect();
        let args = run_args(turn.mode, session, named, &sources);
        // **What the run knew**, taken before it starts.
        let provenance = super::provenance::taken(
            turn.mode,
            &self.cfg.state.join(CONFIG_DIR),
            &folder,
            &self.cfg.sources,
        );
        let (stop_tx, stop_rx) = oneshot::channel();
        let (ended_tx, ended_rx) = watch::channel(false);
        let events = Arc::new(Mutex::new(Events::default()));
        {
            // **No run starts while the state is being laid** (CodeRabbit
            // on #416): the laying is held across the check and the set, as
            // `lay_state` holds it across its own check and its writing, so
            // the two exclude each other and a run reads a whole laying.
            let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
            // **No run starts in a folder the hooks hold** (Spec 2.17; the
            // Planner's round 1 on #507): this service owns whether the
            // agent's folder is open to the operator's account, and reads it
            // under the laying, which `hooks_open` holds across its own
            // check of a run in flight, so the two exclude each other.
            if let (Some(uid), Some(dir)) = (self.cfg.hooks_uid, dir.as_ref()) {
                let open = hooks_folder::opened_to(dir, uid);
                if !matches!(open, Ok(false)) {
                    let _ = std::fs::remove_file(&file);
                    return Err(open.err().unwrap_or_else(|| {
                        Refusal::new(
                            "hooks_hold",
                            "the agent's folder is open to the operator's account, so the hooks hold it and no run starts there",
                        )
                    }));
                }
            }
            let mut inner = self.inner();
            if inner.current.is_some() {
                drop(inner);
                let _ = std::fs::remove_file(&file);
                return Err(Refusal::new(
                    "busy",
                    "a run is in flight, and one runs at a time",
                ));
            }
            inner.current = Some(Current {
                id: id.clone(),
                stop: Some(stop_tx),
                ended: ended_rx,
            });
            inner.runs.push_back(Record {
                id: id.clone(),
                state: RunState::Running,
                exit: None,
                files: Vec::new(),
                events: Arc::clone(&events),
                prompt_sha256: prompt_sha256(app_prompt),
            });
            while inner.runs.len() > RUNS_KEPT {
                inner.runs.pop_front();
            }
        }
        tracing::info!(run = %id, "a run of Claude Code begins");
        let runner = Arc::clone(self);
        let run = id.clone();
        tokio::spawn(async move {
            let (state, exit, files) = runner
                .drive(
                    stored,
                    body,
                    stop_rx,
                    Ran {
                        folder,
                        dir,
                        args,
                        events,
                    },
                )
                .await;
            // **The app prompt's file goes with its run**, before the next
            // may start.
            if let Err(e) = std::fs::remove_file(&file) {
                tracing::warn!(run = %run, "the run's app prompt file could not be removed: {e}");
            }
            {
                let mut inner = runner.inner();
                if let Some(record) = inner.runs.iter_mut().find(|r| r.id == run) {
                    record.state = state;
                    record.exit = exit;
                    record.files = answered_files(files);
                }
                inner.current = None;
            }
            tracing::info!(run = %run, state = ?state, exit = ?exit, "a run of Claude Code ended");
            let _ = ended_tx.send(true);
        });
        Ok((id, provenance))
    }

    /// The run from its start to its end, and what it wrote.
    async fn drive(
        &self,
        stored: Stored,
        body: Vec<u8>,
        stop: oneshot::Receiver<()>,
        ran: Ran,
    ) -> (RunState, Option<i32>, Vec<Written>) {
        let Ran {
            folder,
            dir,
            args,
            events,
        } = ran;
        // **What the run wrote is found in the folder it ran in**, the
        // directory its check held, never by the path again.
        let root = folder.clone();
        let Ok((before, dir)) = tokio::task::spawn_blocking(move || {
            let before = drafts::listing_at(&root, dir.as_ref());
            (before, dir)
        })
        .await
        else {
            tracing::error!("a run of Claude Code could not list its folder before it started");
            return (RunState::Failed, None, Vec::new());
        };
        let mut child = match spawn(
            &self.cfg,
            (&folder, dir.as_ref()),
            stored.kind,
            &stored.value,
            &args,
            [Stdio::piped(), Stdio::piped(), Stdio::null()],
        ) {
            Ok(child) => child,
            Err(e) => {
                tracing::error!("a run of Claude Code could not start: {e}");
                return (RunState::Failed, None, Vec::new());
            }
        };
        // The body is written by a task of its own, so a child that reads
        // none of it never holds the wait.
        if let Some(mut stdin) = child.stdin.take() {
            tokio::spawn(async move {
                let _ = stdin.write_all(&body).await;
                let _ = stdin.shutdown().await;
            });
        }
        let mut reading = child
            .stdout
            .take()
            .map(|out| tokio::spawn(read_events(out, events)));
        let end = self.ended(&mut child, Some(stop), self.bounds.run).await;
        // **The stream read to its end**, which the group's end brings;
        // a process that left the group and holds the pipe is let go.
        if let Some(reading) = reading.as_mut()
            && tokio::time::timeout(OUTPUT_DRAIN, &mut *reading)
                .await
                .is_err()
        {
            reading.abort();
        }
        let (state, exit) = match end {
            End::Exited(Some(0)) => (RunState::Done, Some(0)),
            End::Exited(code) => (RunState::Failed, code),
            End::Cut => (RunState::Cut, None),
            End::Stopped => (RunState::Stopped, None),
            End::Lost => (RunState::Failed, None),
        };
        let files =
            tokio::task::spawn_blocking(move || drafts::written_at(&folder, dir.as_ref(), &before))
                .await
                .unwrap_or_default();
        (state, exit, files)
    }

    /// **The child's end**: its exit, or the bound or a stop; then, on every
    /// end, its whole group ended ([`Runner::end_group`]).
    async fn ended(
        &self,
        child: &mut Child,
        stop: Option<oneshot::Receiver<()>>,
        bound: Duration,
    ) -> End {
        let group = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());
        let stop = async move {
            match stop {
                Some(stop) => {
                    if stop.await.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
                None => std::future::pending::<()>().await,
            }
        };
        let end = tokio::select! {
            status = child.wait() => match status {
                Ok(status) => End::Exited(status.code()),
                Err(_) => End::Lost,
            },
            () = tokio::time::sleep(bound) => End::Cut,
            () = stop => End::Stopped,
        };
        self.end_group(child, group).await;
        end
    }

    async fn end_group(&self, child: &mut Child, group: Option<libc::pid_t>) {
        end_group(child, group, self.bounds.stop_grace).await;
    }

    /// **`run`**: a kept run's state, what it wrote, and its events after
    /// the first `since`.
    pub fn record(&self, id: &str, since: u64) -> Result<Answer, Refusal> {
        let inner = self.inner();
        let record = inner
            .runs
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Refusal::new("unknown_run", "no run of that identity is kept"))?;
        Ok(answer_of(record, since))
    }

    /// **`stop`**: the run in flight ended, answered once it has; a run
    /// already ended is answered as it ended.
    pub async fn stop(&self, id: &str) -> Result<Answer, Refusal> {
        let ended = {
            let mut inner = self.inner();
            match inner.current.as_mut() {
                Some(current) if current.id == id => {
                    if let Some(stop) = current.stop.take() {
                        let _ = stop.send(());
                    }
                    Some(current.ended.clone())
                }
                _ => None,
            }
        };
        if let Some(mut ended) = ended {
            let wait = async {
                while !*ended.borrow_and_update() {
                    if ended.changed().await.is_err() {
                        break;
                    }
                }
            };
            tokio::select! {
                () = wait => {}
                () = tokio::time::sleep(self.bounds.stop_grace + Duration::from_secs(5)) => {}
            }
        }
        self.record(id, 0)
    }

    /// The run in flight, stopped, for the service's own end.
    pub async fn stop_all(&self) {
        let id = self.inner().current.as_ref().map(|c| c.id.clone());
        if let Some(id) = id {
            let _ = self.stop(&id).await;
        }
    }

    /// **`lay_state`** (Spec 6.4, Prepare state child 4): the agent's
    /// prepared state laid in its folder's `state/`, made where missing,
    /// before a turn's `send`. Refused `busy` while a run is in flight,
    /// since a run reads the folder; `malformed` where `live` names more
    /// than [`STATE_ENTRIES`] entries, an identity not an entry's or one
    /// twice, or where a head names an entry `live` does not, one named
    /// twice, or a text past [`STATE_FILE_BOUND`].
    pub fn lay_state(
        &self,
        agent: &str,
        live: &[String],
        heads: &[crate::claude::asks::StateFile],
    ) -> Result<Answer, Refusal> {
        let malformed = |why: &str| Refusal::new("malformed", why.to_owned());
        let entry_id = |e: &str| {
            e.len() == 19
                && e.starts_with("se-")
                && e[3..]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        fn distinct<'a>(ids: impl Iterator<Item = &'a str>) -> bool {
            let mut seen = std::collections::BTreeSet::new();
            ids.into_iter().all(|id| seen.insert(id))
        }
        if live.len() > STATE_ENTRIES
            || !live.iter().all(|e| entry_id(e))
            || !distinct(live.iter().map(String::as_str))
        {
            return Err(malformed(
                "live names at most 32 entries, each an entry's identity once",
            ));
        }
        if !heads.iter().all(|h| live.contains(&h.entry))
            || !distinct(heads.iter().map(|h| h.entry.as_str()))
            || heads.iter().any(|h| h.text.len() > STATE_FILE_BOUND)
        {
            return Err(malformed(&format!(
                "each head names a live entry once, its text at most {STATE_FILE_BOUND} bytes"
            )));
        }
        // The laying is taken before the run's check and held to its end, so
        // a `send` that sets its run waits for it (see `send`).
        let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
        if self.inner().current.is_some() {
            return Err(Refusal::new(
                "busy",
                "a run is in flight, and reads the agent's folder",
            ));
        }
        let (_, dir) = self.folder_dir(Some(agent), true)?;
        let dir = dir.ok_or_else(|| Refusal::new("not_found", "no agent's folder stands"))?;
        let (written, removed) = drafts::lay_state(&dir, live, heads)?;
        if let Some(uid) = self.cfg.hooks_uid {
            hooks_folder::settle(&dir, uid)?;
        }
        Ok(Answer::Laid { written, removed })
    }

    /// **The agent's folder for a hooks ask** (Spec 2.17): checked as
    /// every agent's folder is, `make` where it may be made.
    pub(crate) fn hooks_dir(&self, agent: &str, make: bool) -> Result<Dir, Refusal> {
        let (_, dir) = self.folder_dir(Some(agent), make)?;
        dir.ok_or_else(|| Refusal::new("not_found", "no agent's folder stands"))
    }

    /// **`lay_reference`** (Spec 2.17): one file laid read only under the
    /// agent's folder's `reference/`, its name of
    /// [`hooks_folder::reference_name`]'s shape and its text within
    /// [`hooks_folder::REFERENCE_BOUND`], and `reference/` and `state/`
    /// read only again to the operator's account where the folder is open
    /// to it. Held by the laying, as `lay_state` is; refused `busy` while a
    /// run is in flight, since a run reads the folder.
    pub fn lay_reference_file(
        &self,
        agent: &str,
        name: &str,
        text: &str,
    ) -> Result<Answer, Refusal> {
        if !hooks_folder::reference_name(name) {
            return Err(Refusal::new(
                "malformed",
                "a reference file's name is lower-case letters, digits, `.`, `_` and `-`, at most 128",
            ));
        }
        if text.len() > hooks_folder::REFERENCE_BOUND {
            return Err(Refusal::new(
                "too_large",
                format!(
                    "a reference file is at most {} bytes",
                    hooks_folder::REFERENCE_BOUND
                ),
            ));
        }
        let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
        if self.inner().current.is_some() {
            return Err(Refusal::new(
                "busy",
                "a run is in flight, and reads the agent's folder",
            ));
        }
        let dir = self.hooks_dir(agent, false)?;
        let written = hooks_folder::lay_reference(&dir, name, text.as_bytes())?;
        if let Some(uid) = self.cfg.hooks_uid {
            hooks_folder::settle(&dir, uid)?;
        }
        Ok(Answer::Referenced {
            path: format!("{}/{name}", super::fixtures::REFERENCE_DIR),
            size: text.len() as u64,
            sha256: drafts::hex(&sha2::Sha256::digest(text.as_bytes())),
            written,
        })
    }

    /// **`hooks_open`** (Spec 2.17, 8.4): the agent's folder made where
    /// missing and opened to the operator's account. Refused
    /// `not_configured` where the config names no `hooks_uid`, `busy` while
    /// a run is in flight, so no run meets a session, and `planted` where a
    /// planted file stands, since this service's account could have left
    /// one for the operator's Claude Code to load.
    pub fn hooks_open(
        &self,
        agent: &str,
        services: &[u32],
        ordinal: u64,
    ) -> Result<Answer, Refusal> {
        let uid = self.hooks_uid()?;
        // **Never a service's account** (CodeRabbit on #507), refused
        // before any access list is written: the services' uids the
        // server's dials read, `weaver-wire-test`'s among them, which this
        // service's config cannot name.
        if services.contains(&uid) {
            return Err(Refusal::new(
                "service_account",
                "the operator's account this service's config names is one of the services' accounts, so the folder was not opened to it",
            ));
        }
        let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
        self.in_turn(agent, ordinal)?;
        if self.inner().current.is_some() {
            return Err(Refusal::new(
                "busy",
                "a run is in flight, and the folder is not opened under it",
            ));
        }
        let dir = self.hooks_dir(agent, true)?;
        unplanted(&self.cfg.drafts, Some(&dir), false)?;
        let set = hooks_folder::open_to(&dir, uid)?;
        Ok(Answer::HooksFolder {
            uid,
            open: true,
            set,
        })
    }

    /// **`hooks_close`** (Spec 2.17, 8.4): the agent's folder closed to the
    /// operator's account. Refused `planted` where a planted file stands,
    /// which an outside session may have left, so the column never runs
    /// where it would read one; a folder never made is closed already.
    pub fn hooks_close(&self, agent: &str, ordinal: u64) -> Result<Answer, Refusal> {
        let uid = self.hooks_uid()?;
        let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
        self.in_turn(agent, ordinal)?;
        let dir = match self.hooks_dir(agent, false) {
            Ok(dir) => dir,
            Err(refusal) if refusal.word == "not_found" => {
                return Ok(Answer::HooksFolder {
                    uid,
                    open: false,
                    set: 0,
                });
            }
            Err(refusal) => return Err(refusal),
        };
        // **Nothing but files and folders stays for the column** (the
        // Planner's review of #507): a link the operator's account left
        // would let the column's Claude Code, running as this service's
        // account, read or write where it points.
        unplanted(&self.cfg.drafts, Some(&dir), true)?;
        let set = hooks_folder::close_to(&dir, uid)?;
        Ok(Answer::HooksFolder {
            uid,
            open: false,
            set,
        })
    }

    /// **`hooks_force_close`** (Spec 2.17; the operator's pick of
    /// 2026-12-24): the agent's folder closed to the operator's account at
    /// its top alone, where `hooks_close` cannot take it. **Its check is the
    /// close's own** (`unplanted`, files only): a bounded walk of names and
    /// kinds that reads no file and follows no link. Where it passes the
    /// switch is the way, refused `closable`; where it refuses other than
    /// `unreadable` or `not_a_file`, that refusal stands, and a drafts
    /// folder's root that cannot be read is no reason of the agent's
    /// folder, refused `drafts_unreadable` (`force_reason`). Otherwise the
    /// folder's own access list loses the account's entry and its default
    /// list goes, and nothing in the folder is touched: the account reaches
    /// the folder through that entry alone (Spec 8.4), so what is inside
    /// reaches nothing. Held by the laying and the order of opens and
    /// closes, as `hooks_close` is.
    pub fn hooks_force_close(&self, agent: &str, ordinal: u64) -> Result<Answer, Refusal> {
        let uid = self.hooks_uid()?;
        let _laying = self.laying.lock().unwrap_or_else(|e| e.into_inner());
        self.in_turn(agent, ordinal)?;
        let dir = self.hooks_dir(agent, false)?;
        let reason = force_reason(&self.cfg.drafts, &dir)?;
        hooks_folder::close_top(&dir, uid)?;
        Ok(Answer::HooksForceClosed { uid, reason })
    }

    fn hooks_uid(&self) -> Result<u32, Refusal> {
        self.cfg.hooks_uid.ok_or_else(|| {
            Refusal::new(
                "not_configured",
                "this service's config names no operator's account to open an agent's folder to",
            )
        })
    }

    /// **`write`** (Spec 2.16, 6.3; the operator's ruling 3 of
    /// 2026-12-12): one file of a draft pair at the agent's folder's root,
    /// written where it still holds what `expected` names. The agent's
    /// folder is made at its first write, as at its first send. Admitted
    /// while a run is in flight, since no lock stands between a person and
    /// Claude Code.
    pub async fn write(
        &self,
        agent: &str,
        path: String,
        text: String,
        expected: &str,
    ) -> Result<Answer, Refusal> {
        if drafts::pair_file(&path).is_none() {
            return Err(Refusal::new(
                "not_a_draft",
                "a person writes one file of a draft pair, <name>.py or test_<name>.py, at the agent's folder's root",
            ));
        }
        let Some(expected) = drafts::Expected::parse(expected) else {
            return Err(Refusal::new(
                "malformed",
                "expected is a SHA-256 in lowercase hex, or absent",
            ));
        };
        if text.len() > drafts::WRITE_BOUND {
            return Err(Refusal::new(
                "too_large",
                format!(
                    "a draft's file is written at most {} bytes",
                    drafts::WRITE_BOUND
                ),
            ));
        }
        if text.contains('\r') || text.contains('\0') {
            return Err(Refusal::new(
                "malformed",
                "a draft's file holds neither a carriage return nor a NUL",
            ));
        }
        let (_, dir) = self.folder_dir(Some(agent), true)?;
        let dir = dir.ok_or_else(|| Refusal::new("not_found", "no agent's folder stands"))?;
        let name = path.clone();
        let size = text.len() as u64;
        let (previous, sha256) = tokio::task::spawn_blocking(move || {
            drafts::write_pair_file(&dir, &name, text.as_bytes(), &expected)
        })
        .await
        .map_err(|e| Refusal::new("failed", e.to_string()))??;
        Ok(Answer::Written {
            path,
            size,
            sha256,
            previous,
        })
    }

    /// **`read`**: one file of the drafts folder, or of the agent's
    /// folder in it.
    pub async fn read(&self, path: String, agent: Option<&str>) -> Result<Answer, Refusal> {
        let root = self
            .folder(agent, false)
            .map_err(|r| drafts::in_agent_folder(r, agent))?;
        let rel = path.clone();
        let bytes = tokio::task::spawn_blocking(move || drafts::read(&root, &rel, READ_BOUND))
            .await
            .map_err(|e| Refusal::new("failed", e.to_string()))?
            .map_err(|r| drafts::in_agent_folder(r, agent))?;
        Ok(Answer::File {
            path,
            size: bytes.len() as u64,
            bytes: base64::engine::general_purpose::STANDARD.encode(&bytes),
        })
    }

    /// **`memory`** (Spec 2.16): Claude Code's user-level memory, and with
    /// `agent` its memory of that agent's folder, read only; an agent whose
    /// folder stands not has no memory of it. A memory a run of either mode
    /// would not load is read all the same, since the view says what
    /// development mode would.
    pub async fn memory(&self, agent: Option<&str>) -> Result<Answer, Refusal> {
        let folder = match agent {
            None => None,
            Some(agent) => drafts::agent_dir(&self.cfg.drafts, agent, false)?.map(|(p, _)| p),
        };
        let config = self.cfg.state.join(CONFIG_DIR);
        tokio::task::spawn_blocking(move || super::provenance::memory(&config, folder.as_deref()))
            .await
            .map_err(|e| Refusal::new("failed", e.to_string()))
    }

    /// **`missing`**: the report the last run wrote, read against its shape
    /// (Spec 2.16): `not_written` where none stands, `unreadable` where it is
    /// not of its shape, never an empty list for either.
    pub async fn missing(&self, agent: Option<&str>) -> Result<Answer, Refusal> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Report {
            missing: Vec<Primitive>,
        }
        let root = self.folder(agent, false)?;
        let read =
            tokio::task::spawn_blocking(move || drafts::read(&root, MISSING_FILE, MISSING_BOUND))
                .await
                .map_err(|e| Refusal::new("failed", e.to_string()))?;
        let bytes = match read {
            Ok(bytes) => bytes,
            Err(r) if r.word == "not_found" => {
                return Err(Refusal::new(
                    "not_written",
                    "no missing-primitives report stands",
                ));
            }
            Err(r) => return Err(r),
        };
        let report: Report = serde_json::from_slice(&bytes).map_err(|_| {
            Refusal::new(
                "unreadable",
                "the missing-primitives report is not of its shape",
            )
        })?;
        Ok(Answer::Missing {
            missing: report.missing,
        })
    }

    /// **`credential_set`**: the one credential replaced, of `kind`, its
    /// check cleared.
    pub async fn set(&self, kind: Kind, value: Secret) -> Result<Answer, Refusal> {
        let value = value.checked()?;
        let _held = self.credential.lock().await;
        let stored = Stored {
            kind,
            value,
            set_at: Utc::now(),
            check: None,
        };
        self.store.write(&stored).map_err(|e| {
            Refusal::new(
                "failed",
                format!("the credential could not be written: {e}"),
            )
        })?;
        tracing::info!(kind = ?kind, "the credential was set");
        Ok(self.status())
    }

    /// **`credential_clear`**: the file removed.
    pub async fn clear(&self) -> Result<Answer, Refusal> {
        let _held = self.credential.lock().await;
        self.store.clear().map_err(|e| {
            Refusal::new(
                "failed",
                format!("the credential could not be removed: {e}"),
            )
        })?;
        tracing::info!("the credential was cleared");
        Ok(self.status())
    }

    /// **`credential_status`**.
    pub fn status(&self) -> Answer {
        self.credential(self.store.status_at(Utc::now()))
    }

    /// The credential's answer: `status` and the service's tools mode.
    fn credential(&self, status: Status) -> Answer {
        Answer::Credential(Credential {
            status,
            modes: self.cfg.modes.clone(),
        })
    }

    /// **`credential_check`** (Spec 2.16): a key by a token count, a token
    /// by one turn. The outcome is kept on the file where the credential
    /// checked is still the one stored, and the status answered.
    pub async fn check(&self) -> Result<Answer, Refusal> {
        let _held = self.credential.lock().await;
        let stored = match self.stored() {
            Ok(stored) => stored,
            Err(r) if r.word == "not_set" => return Ok(self.credential(Status::NotSet)),
            Err(r) => return Err(r),
        };
        let outcome = match stored.kind {
            Kind::ApiKey => {
                let base = self
                    .cfg
                    .api_base_url()
                    .map_err(|e| Refusal::new("failed", e.to_string()))?;
                credential::check_key(
                    &base,
                    &stored.value,
                    &self.cfg.check_model,
                    self.bounds.check,
                )
                .await
            }
            Kind::OauthToken => self.one_turn(&stored).await,
        };
        tracing::info!(kind = ?stored.kind, outcome = ?outcome, "the credential was checked");
        if let Ok(Some(now)) = self.store.read()
            && now.kind == stored.kind
            && now.set_at == stored.set_at
        {
            let checked = Stored {
                check: Some(Checked {
                    outcome,
                    at: Utc::now(),
                }),
                ..now
            };
            self.store
                .write(&checked)
                .map_err(|e| Refusal::new("failed", format!("the check could not be kept: {e}")))?;
        }
        Ok(self.status())
    }

    /// **A token's check by one turn**: exit 0 is `accepted`; a failure
    /// whose output names authentication is `refused`; anything else, the
    /// bound included, is `unreachable`.
    async fn one_turn(&self, stored: &Stored) -> Outcome {
        let mut child = match spawn(
            &self.cfg,
            (&self.cfg.drafts, None),
            stored.kind,
            &stored.value,
            CHECK_ARGS,
            [Stdio::null(), Stdio::piped(), Stdio::piped()],
        ) {
            Ok(child) => child,
            Err(e) => {
                tracing::error!("the token's check could not start: {e}");
                return Outcome::Unreachable;
            }
        };
        let kept = Arc::new(Mutex::new(Vec::new()));
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(tokio::spawn(keep(out, Arc::clone(&kept))));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(tokio::spawn(keep(err, Arc::clone(&kept))));
        }
        let end = self.ended(&mut child, None, self.bounds.check).await;
        for reader in readers {
            let _ = reader.await;
        }
        match end {
            End::Exited(Some(0)) => Outcome::Accepted,
            End::Exited(_) => {
                let said = String::from_utf8_lossy(&kept.lock().unwrap_or_else(|e| e.into_inner()))
                    .to_lowercase();
                if REFUSED_WORDS.iter().any(|w| said.contains(w)) {
                    Outcome::Refused
                } else {
                    Outcome::Unreachable
                }
            }
            End::Cut | End::Stopped | End::Lost => Outcome::Unreachable,
        }
    }
}

/// **The files a run's answers carry**: the files at the folder's root
/// first, where every draft pair stands, then the rest, each in its order;
/// the first of them whose JSON, with a comma each, is within
/// [`FILES_ANSWERED`].
pub fn answered_files(mut files: Vec<Written>) -> Vec<Written> {
    files.sort_by_key(|file| file.path.contains('/'));
    let mut used = 2usize;
    let kept = files
        .iter()
        .take_while(|file| {
            used += serde_json::to_vec(file).map_or(usize::MAX / 2, |json| json.len()) + 1;
            used <= FILES_ANSWERED
        })
        .count();
    files.truncate(kept);
    files
}

/// **No file Claude Code would read stands** at the drafts folder's root
/// or in the agent's folder, read through the directory its check held.
fn unplanted(drafts: &Path, held: Option<&Dir>, files_only: bool) -> Result<(), Refusal> {
    let planted = match drafts::planted(drafts, PLANTED)? {
        Some(name) => Some(name),
        None => match held {
            Some(dir) => drafts::planted_within(dir, PLANTED, files_only)?,
            None => None,
        },
    };
    match planted {
        Some(name) => Err(planted_refusal(&name)),
        None => Ok(()),
    }
}

fn planted_refusal(name: &str) -> Refusal {
    Refusal::new(
        "planted",
        format!(
            "{name} stands in the drafts folder, and Claude Code is never run where it could read one"
        ),
    )
}

/// **The word a force-close is admitted under**: what the close's check
/// (`unplanted`, files only) refuses the agent's own folder with,
/// `unreadable` or `not_a_file`. Refused `closable` where the check passes,
/// and with the check's own refusal otherwise. **The drafts folder's root
/// is read apart from the agent's folder** (the Planner's review of #519):
/// `unplanted` gives a root it cannot read the word it gives an agent's
/// folder past its bounds, and the operator's pick of 2026-12-24 admits a
/// force-close only where the agent's own folder fails the check. A root
/// that cannot be read is the host's fault and nothing a session left, and
/// the mark's reason and the remedy the pages give would name the wrong
/// folder, so it is refused `drafts_unreadable` and nothing is closed.
fn force_reason(drafts: &Path, dir: &Dir) -> Result<String, Refusal> {
    match drafts::planted(drafts, PLANTED) {
        Ok(None) => {}
        Ok(Some(name)) => return Err(planted_refusal(&name)),
        Err(refusal) => return Err(Refusal::new("drafts_unreadable", refusal.message)),
    }
    match drafts::planted_within(dir, PLANTED, true) {
        Ok(None) => Err(Refusal::new(
            "closable",
            "the agent's folder passes the close's check, so the switch to the column takes it",
        )),
        Ok(Some(name)) => Err(planted_refusal(&name)),
        Err(refusal) if matches!(refusal.word, "unreadable" | "not_a_file") => {
            Ok(refusal.word.to_owned())
        }
        Err(refusal) => Err(refusal),
    }
}

/// **A command run in `folder`**, or in `dir`, the directory a check held,
/// by `fchdir` in the child between its fork and its exec.
fn in_folder(command: &mut std::process::Command, folder: &Path, dir: Option<&Dir>) {
    use std::os::unix::process::CommandExt;
    let Some(dir) = dir else {
        command.current_dir(folder);
        return;
    };
    let fd = dir.raw_fd();
    // SAFETY: the closure runs in the child between its fork and its exec,
    // and calls only `fchdir`, which is async-signal-safe, on a descriptor
    // the child inherited open (it closes at the exec), allocating nothing.
    unsafe {
        command.pre_exec(move || {
            if libc::fchdir(fd) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
}

/// **A run's answer**, its events after the first `since`: at most
/// [`EVENTS_ANSWERED`] bytes of them past the first, so an answer stays
/// within the client's line.
fn answer_of(record: &Record, since: u64) -> Answer {
    let events = record.events.lock().unwrap_or_else(|e| e.into_inner());
    let from = usize::try_from(since)
        .unwrap_or(usize::MAX)
        .min(events.kept.len());
    let mut answered = Vec::new();
    let mut used = 0usize;
    for (event, len) in &events.kept[from..] {
        if !answered.is_empty() && used + len > EVENTS_ANSWERED {
            break;
        }
        used += len;
        answered.push(event.clone());
    }
    Answer::Run {
        run: record.id.clone(),
        state: record.state,
        exit: record.exit,
        files: record.files.clone(),
        prompt_sha256: Some(record.prompt_sha256.clone()),
        events_next: (from + answered.len()) as u64,
        events: answered,
        events_dropped: events.dropped,
    }
}

/// **A turn as `send` asks it.**
#[derive(Debug, Clone, Copy)]
pub struct Turn<'a> {
    pub message: &'a str,
    pub context: &'a [Context],
    pub agent: Option<&'a str>,
    pub session: Option<&'a str>,
    pub continues: bool,
    /// The app prompt the console sent, or none for the mode's shipped
    /// text.
    pub app_prompt: Option<&'a str>,
    /// The mode the console's switch chose.
    pub mode: Mode,
}

/// What a run is given beside its credential and body: its folder, its
/// command and where its events are kept.
struct Ran {
    folder: PathBuf,
    /// The agent's folder as its check held it, which the run starts in.
    dir: Option<Dir>,
    args: Vec<String>,
    events: Arc<Mutex<Events>>,
}

/// **Claude Code's stream read**, one event a line, each line at most
/// [`EVENT_LINE_BOUND`] bytes: a longer one is read to its newline and
/// counted as let go, so the child never blocks on a full pipe.
async fn read_events(mut out: impl tokio::io::AsyncRead + Unpin, events: Arc<Mutex<Events>>) {
    let mut buf = vec![0u8; 64 << 10];
    let mut line = Vec::new();
    let mut over = false;
    let take = |line: &[u8], over: bool| {
        let mut events = events.lock().unwrap_or_else(|e| e.into_inner());
        if over {
            events.dropped += 1;
        } else {
            events.line(line);
        }
    };
    loop {
        let n = match out.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut rest = &buf[..n];
        while let Some(at) = rest.iter().position(|b| *b == b'\n') {
            let over_now = over || line.len() + at > EVENT_LINE_BOUND;
            if !over_now {
                line.extend_from_slice(&rest[..at]);
            }
            take(&line, over_now);
            line.clear();
            over = false;
            rest = &rest[at + 1..];
        }
        if !over && line.len() + rest.len() > EVENT_LINE_BOUND {
            over = true;
            line.clear();
        } else if !over {
            line.extend_from_slice(rest);
        }
    }
    if over || !line.is_empty() {
        take(&line, over);
    }
}

/// **The events a stream yields**, kept and let go, read as a run's are:
/// the tests' way to the reader with reads of their own choosing.
#[cfg(test)]
pub(crate) async fn events_read(
    out: impl tokio::io::AsyncRead + Unpin,
) -> (Vec<serde_json::Value>, u64) {
    let events = Arc::new(Mutex::new(Events::default()));
    read_events(out, events.clone()).await;
    let events = events.lock().unwrap_or_else(|e| e.into_inner());
    (
        events.kept.iter().map(|(event, _)| event.clone()).collect(),
        events.dropped,
    )
}

/// At most [`OUTPUT_KEPT`] bytes of a stream kept, the rest read and let go,
/// so the child never blocks on a full pipe.
async fn keep(mut stream: impl tokio::io::AsyncRead + Unpin, kept: Arc<Mutex<Vec<u8>>>) {
    let mut buf = vec![0u8; 8 << 10];
    loop {
        match stream.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let mut kept = kept.lock().unwrap_or_else(|e| e.into_inner());
                let room = OUTPUT_KEPT.saturating_sub(kept.len());
                kept.extend_from_slice(&buf[..n.min(room)]);
            }
        }
    }
}

/// **A child's process group ended, whatever its leader did**: `SIGTERM`
/// to it, then, once the leader is reaped and no member stands, done;
/// otherwise `SIGKILL` to the group when `grace` passes, the leader exited
/// or not, and the leader reaped. `weaver-claude`'s runs and
/// `weaver-wire-test`'s tests end alike.
pub(crate) async fn end_group(child: &mut Child, group: Option<libc::pid_t>, grace: Duration) {
    let Some(group) = group else {
        return;
    };
    signal_group(group, libc::SIGTERM);
    let until = tokio::time::Instant::now() + grace;
    loop {
        let reaped = matches!(child.try_wait(), Ok(Some(_)));
        if reaped && !group_stands(group) {
            return;
        }
        if tokio::time::Instant::now() >= until {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    signal_group(group, libc::SIGKILL);
    let _ = child.wait().await;
}

/// `signal` sent to the process group `group`, the child's, which it
/// leads. The number stays the group's while any member stands, a zombie
/// leader not yet reaped among them, so it names no other group.
fn signal_group(group: libc::pid_t, signal: libc::c_int) {
    // SAFETY: `kill` with a negative pid signals that process group and
    // touches no memory.
    unsafe {
        libc::kill(-group, signal);
    }
}

/// Whether any member of `group` stands: a signal of 0 reaches one (or
/// reaches one this process may not signal).
fn group_stands(group: libc::pid_t) -> bool {
    // SAFETY: `kill` with signal 0 sends nothing and touches no memory.
    let sent = unsafe { libc::kill(-group, 0) };
    sent == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// **Claude Code spawned**: `args` after the program, in `folder`, or in
/// the directory its check held where one is given (`fchdir` between the
/// fork and the exec, so a folder that took the name since is never the
/// one), the environment cleared and built from the config and the one
/// credential, in a process group of its own, its standard input, output
/// and error as given.
fn spawn(
    cfg: &ClaudeConfig,
    (folder, dir): (&Path, Option<&Dir>),
    kind: Kind,
    value: &Secret,
    args: &[impl AsRef<std::ffi::OsStr>],
    [stdin, out, err]: [Stdio; 3],
) -> std::io::Result<Child> {
    #[cfg(test)]
    stand_in_only(cfg)?;
    let config_dir = cfg.state.join(CONFIG_DIR);
    {
        use std::os::unix::fs::DirBuilderExt;
        let made = std::fs::DirBuilder::new().mode(0o700).create(&config_dir);
        if let Err(e) = made
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
    }
    let mut command = Command::new(&cfg.claude);
    in_folder(command.as_std_mut(), folder, dir);
    command
        .args(args)
        .env_clear()
        .env("PATH", &cfg.path)
        .env("HOME", &cfg.state)
        .env("CLAUDE_CONFIG_DIR", &config_dir)
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env(kind.variable(), value.expose())
        .process_group(0)
        .stdin(stdin)
        .stdout(out)
        .stderr(err)
        .kill_on_drop(true)
        .spawn()
}

/// The file whose presence marks a test's stand-in folder.
#[cfg(test)]
pub const STAND_IN_MARK: &str = ".weaver-test-stand-in";

/// **Under test, the stand-in alone** (the rule of 2026-11-18): the
/// program must stand in a folder the test marked, and that folder must be
/// the whole `PATH`, so no test reaches a real `claude`.
#[cfg(test)]
fn stand_in_only(cfg: &ClaudeConfig) -> std::io::Result<()> {
    let refuse = || std::io::Error::other("refusing to spawn under test without the stand-in");
    let folder = cfg.claude.parent().ok_or_else(refuse)?;
    if !folder.join(STAND_IN_MARK).is_file() || std::path::Path::new(&cfg.path) != folder {
        return Err(refuse());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The board's section of a prompt**: from its heading to the next.
    fn board_section(prompt: &str) -> Option<&str> {
        let at = prompt.find("\n## The board comes first\n")?;
        let rest = &prompt[at + 1..];
        let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 3);
        Some(&rest[..end])
    }

    /// **Both modes' prompts carry the board's rules** (Spec 2.16): the
    /// development prompt carries the application's section whole, after
    /// its drafts and before the source it may read, the person named the
    /// developer, as this deployment names them, and nothing else changed.
    ///
    /// Perturbation: remove the section from the development prompt, and
    /// it is missing.
    #[test]
    fn both_prompts_carry_the_boards_rules() {
        let app = board_section(APP_PROMPT).expect("the application's prompt carries it");
        let development =
            board_section(DEVELOPMENT_APP_PROMPT).expect("the development prompt carries it");
        let changed = app
            .replace("The operator", "The developer")
            .replace("the operator", "the developer");
        assert_eq!(development, changed);
        let at = |heading: &str| DEVELOPMENT_APP_PROMPT.find(heading).expect(heading);
        assert!(at("## Drafts, as in the application") < at("## The board comes first"));
        assert!(at("## The board comes first") < at("## The source you may read"));
    }

    /// **Both prompts say the console stands on two pages as one
    /// conversation** (the Prepare console, 2026-12-11, child 3): the Loop
    /// page and the Prepare state page, the note's `Asked from:` line, the
    /// note the same whichever page asked, and both files read back from
    /// either; the development text names the developer where the
    /// application's names the operator.
    ///
    /// Perturbation (measured 2026-12-11): drop the passage from the
    /// development text, and the test fails.
    #[test]
    fn both_prompts_say_the_console_stands_on_two_pages() {
        let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let said = |who: &str| {
            format!(
                "You stand on two pages as one conversation: the Loop page, where the loop is drawn and its files are made, and the Prepare state page, where the agent's prepared state is kept. The {who} may ask from either. The note's line `Asked from:` names the page and what is selected on it, an object or piece on the Loop page or an entry on the Prepare state page; the rest of the note is the same whichever page asked, and both files you may write, a proposed drawing and a proposed state, are read back whichever page asked."
            )
        };
        assert!(flat(APP_PROMPT).contains(&said("operator")));
        assert!(flat(DEVELOPMENT_APP_PROMPT).contains(&said("developer")));
    }

    /// **The gate's two ends are said as a save writes them** (CodeRabbit
    /// on #384, round 5): both prompts and the note's wires tell Claude
    /// Code that an object's card writes `turn-in` and `turn-ends`, as the
    /// drafts' save takes them from the wires, and that `gate` is the older
    /// word the board still reads; neither says to write `gate`.
    ///
    /// Perturbation: put back the sentence that writes either as `gate`,
    /// in a prompt or in the note, and the test fails (measured
    /// 2026-12-08).
    #[test]
    fn the_gate_ends_are_said_as_a_save_writes_them() {
        let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let prompt_said = "with turn in and turn ends written `turn-in` and `turn-ends`, as the note gives them. An older card writes `gate` for either; the board still reads it, but write the two ends.";
        for (which, prompt) in [
            ("application", APP_PROMPT),
            ("development", DEVELOPMENT_APP_PROMPT),
        ] {
            let text = flat(prompt);
            assert!(text.contains(prompt_said), "{which}");
            assert!(!text.contains("written as `gate`"), "{which}");
        }
        let note = crate::surfaces::claude_context::WIRES_SAID;
        assert!(
            note.contains("an object's card writes them turn-in and turn-ends, as its wires do; an older card writes gate for either, which the board still reads, but write the two ends."),
            "{note}"
        );
        assert!(!note.contains("writes either as gate"), "{note}");
    }

    /// **A run starts in the folder its check held**: the agent's folder
    /// moved aside and another made under its name after the check, the
    /// child's folder is still the checked one.
    #[test]
    fn a_run_starts_in_the_folder_its_check_held() {
        let base = crate::test_dir::tempdir().unwrap();
        let (path, dir) = drafts::agent_dir(base.path(), "ag-0123456789abcdef", true)
            .unwrap()
            .unwrap();
        std::fs::rename(&path, base.path().join("moved")).unwrap();
        std::fs::create_dir(&path).unwrap();
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", "pwd -P"]);
        in_folder(&mut command, &path, Some(&dir));
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let checked = std::fs::canonicalize(base.path().join("moved")).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            checked.to_str().unwrap()
        );
    }

    /// **A force-close is admitted by the agent's own folder alone** (the
    /// Planner's review of #519; Spec 2.17): a link in the agent's folder
    /// admits it `not_a_file`; with the same folder held and a drafts
    /// folder's root that cannot be opened, it is refused
    /// `drafts_unreadable`, never admitted `unreadable` as though the
    /// agent's folder had failed the check. A folder the check passes is
    /// refused `closable`, and a planted file `planted`. Perturbation: give
    /// the root's refusal its own word back in `force_reason`, as
    /// `unplanted` does, and the root's failure admits the force-close.
    #[test]
    fn a_force_close_is_admitted_by_the_agents_own_folder_alone() {
        let base = crate::test_dir::tempdir().unwrap();
        let (path, dir) = drafts::agent_dir(base.path(), "ag-0123456789abcdef", true)
            .unwrap()
            .unwrap();
        assert_eq!(
            force_reason(base.path(), &dir).unwrap_err().word,
            "closable"
        );
        std::os::unix::fs::symlink("/", path.join("out")).unwrap();
        assert_eq!(force_reason(base.path(), &dir).unwrap(), "not_a_file");
        let refused = force_reason(&base.path().join("gone"), &dir).unwrap_err();
        assert_eq!(refused.word, "drafts_unreadable", "{}", refused.message);
        assert!(
            refused.message.contains("the drafts folder"),
            "{}",
            refused.message
        );
        std::fs::remove_file(path.join("out")).unwrap();
        std::fs::write(path.join("CLAUDE.md"), "planted\n").unwrap();
        assert_eq!(force_reason(base.path(), &dir).unwrap_err().word, "planted");
    }

    /// **The check and the listing read the folder held**: a folder moved
    /// and replaced after its check is still the one checked and listed.
    #[test]
    fn the_folder_held_is_the_one_checked_and_listed() {
        let base = crate::test_dir::tempdir().unwrap();
        let (path, dir) = drafts::agent_dir(base.path(), "ag-0123456789abcdef", true)
            .unwrap()
            .unwrap();
        std::fs::write(path.join("CLAUDE.md"), "planted\n").unwrap();
        std::fs::rename(&path, base.path().join("moved")).unwrap();
        std::fs::create_dir(&path).unwrap();
        let refused = unplanted(base.path(), Some(&dir), false).unwrap_err();
        assert_eq!(refused.word, "planted");
        std::fs::remove_file(base.path().join("moved").join("CLAUDE.md")).unwrap();
        unplanted(base.path(), Some(&dir), false).unwrap();
        let before = drafts::listing_at(&path, Some(&dir));
        std::fs::write(base.path().join("moved").join("wire.py"), "w\n").unwrap();
        let written = drafts::written_at(&path, Some(&dir), &before);
        assert_eq!(
            written.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(),
            ["wire.py"]
        );
    }

    /// **The files at the folder's root are answered first**, so a draft
    /// pair is never the file the bound leaves out while deeper files fit.
    #[test]
    fn a_runs_root_files_are_answered_first() {
        let deep = |n: usize| Written {
            path: format!("{}/{n}.txt", "deep/".repeat(40)),
            size: 1,
            sha256: Some("0".repeat(64)),
        };
        let mut files: Vec<Written> = (0..4096).map(deep).collect();
        for name in ["wire.py", "test_wire.py"] {
            files.push(Written {
                path: name.to_owned(),
                size: 1,
                sha256: None,
            });
        }
        let kept = answered_files(files);
        assert_eq!(kept[0].path, "wire.py");
        assert_eq!(kept[1].path, "test_wire.py");
        assert!(kept[2].path.starts_with("deep/"));
    }

    /// **A run's files are answered within their bound**, the first of
    /// them, and every one where they fit.
    #[test]
    fn a_runs_files_are_answered_within_their_bound() {
        let file = |n: usize| Written {
            path: format!("{}/{n}.py", "deep/".repeat(40)),
            size: 1,
            sha256: Some("0".repeat(64)),
        };
        let many: Vec<Written> = (0..4096).map(file).collect();
        let kept = answered_files(many.clone());
        assert!(!kept.is_empty() && kept.len() < many.len());
        assert_eq!(kept[..], many[..kept.len()]);
        assert!(serde_json::to_vec(&kept).unwrap().len() <= FILES_ANSWERED);
        let few: Vec<Written> = (0..8).map(file).collect();
        assert_eq!(answered_files(few.clone()), few);
    }

    /// **An event is measured as it is answered**, written from its value:
    /// a line whose numbers are written longer is kept by that length.
    #[test]
    fn an_event_is_measured_as_it_is_answered() {
        let mut events = Events::default();
        let line = format!("{{\"n\":[{}1e15]}}", "1e15,".repeat(99));
        events.line(line.as_bytes());
        let (event, len) = &events.kept[0];
        assert_eq!(*len, serde_json::to_vec(event).unwrap().len());
        assert!(*len > line.len(), "{len} against {}", line.len());
    }
}
