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
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use chrono::Utc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, watch};

use super::asks::{Answer, Context, Primitive, Refusal, RunState, Written};
use super::config::ClaudeConfig;
use super::credential::{self, Checked, Kind, Outcome, Secret, Status, Store, Stored};
use super::drafts;

/// The largest message a `send` carries.
pub const MESSAGE_BOUND: usize = 64 << 10;
/// The most context a `send` carries, files and texts together.
pub const CONTEXT_BOUND: usize = 1 << 20;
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

/// The run's fixed prompt; the message and its context follow on standard
/// input. It names the loop contract's version the drafts are written for,
/// `weaver-loop/3` since WeaverAgent's `cffb87ef` (Spec 6.3), so an
/// object's prompt digest says which version its pair was written under.
pub const RUN_PROMPT: &str = "The task and its context are on standard input. Work only in the current folder. Each wire you write is for version 3 of the loop contract, weaver-loop/3, and its test runs one pass of it through fake_harness.run_pass.";

/// **What Claude Code would read as instructions or code from its working
/// folder**: project settings (whose hooks run commands), MCP servers and
/// memory files. The run's working folder is the drafts folder, where it
/// writes, so it may write none of these, and a send is refused while one
/// stands ([`drafts::planted`]).
pub const PLANTED: &[&str] = &[".claude", ".mcp.json", "CLAUDE.md", "CLAUDE.local.md"];

/// **A run's command after the program, a constant**: print mode; safe
/// mode, which loads no hook, MCP server, memory file, skill or plugin and
/// leaves the credential and the built-in tools as they are; the user's
/// settings alone, never the working folder's; no MCP configuration but
/// one named here, and none is; the built-in tools restricted to reading
/// and writing files; writes pre-approved under the working folder alone,
/// and denied to its settings, MCP and memory files; every MCP tool and
/// every other call denied; JSON out. Nothing of an ask enters it. Not
/// `--bare`, which reads no long-lived token.
pub const RUN_ARGS: &[&str] = &[
    "-p",
    RUN_PROMPT,
    "--safe-mode",
    "--setting-sources",
    "user",
    "--strict-mcp-config",
    "--tools",
    "Read,Edit,Write",
    "--allowedTools",
    "Edit(./**),Write(./**)",
    "--disallowedTools",
    "mcp__*,Edit(./.claude/**),Write(./.claude/**),Edit(./.mcp.json),Write(./.mcp.json),\
     Edit(./CLAUDE.md),Write(./CLAUDE.md),Edit(./CLAUDE.local.md),Write(./CLAUDE.local.md)",
    "--permission-mode",
    "dontAsk",
    "--output-format",
    "json",
];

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
        Runner {
            cfg,
            bounds,
            store,
            inner: Mutex::new(Inner::default()),
            credential: tokio::sync::Mutex::new(()),
        }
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

    /// **`send`**: a run begun, its identity answered at once. Refused
    /// `busy` while one runs, `not_set` with no credential, `too_large`
    /// past a bound.
    pub fn send(self: &Arc<Self>, message: &str, context: &[Context]) -> Result<String, Refusal> {
        let body = self.body(message, context)?;
        if let Some(name) = drafts::planted(&self.cfg.drafts, PLANTED)? {
            return Err(Refusal::new(
                "planted",
                format!(
                    "{name} stands in the drafts folder, and Claude Code is never run where it could read one"
                ),
            ));
        }
        let stored = self.stored()?;
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| Refusal::new("failed", e.to_string()))?;
        let id = format!("cr-{}", drafts::hex(&nonce));
        let (stop_tx, stop_rx) = oneshot::channel();
        let (ended_tx, ended_rx) = watch::channel(false);
        {
            let mut inner = self.inner();
            if inner.current.is_some() {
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
            });
            while inner.runs.len() > RUNS_KEPT {
                inner.runs.pop_front();
            }
        }
        tracing::info!(run = %id, "a run of Claude Code begins");
        let runner = Arc::clone(self);
        let run = id.clone();
        tokio::spawn(async move {
            let (state, exit, files) = runner.drive(stored, body, stop_rx).await;
            {
                let mut inner = runner.inner();
                if let Some(record) = inner.runs.iter_mut().find(|r| r.id == run) {
                    record.state = state;
                    record.exit = exit;
                    record.files = files;
                }
                inner.current = None;
            }
            tracing::info!(run = %run, state = ?state, exit = ?exit, "a run of Claude Code ended");
            let _ = ended_tx.send(true);
        });
        Ok(id)
    }

    /// The run from its start to its end, and what it wrote.
    async fn drive(
        &self,
        stored: Stored,
        body: Vec<u8>,
        stop: oneshot::Receiver<()>,
    ) -> (RunState, Option<i32>, Vec<Written>) {
        let root = self.cfg.drafts.clone();
        let before = tokio::task::spawn_blocking(move || drafts::listing(&root))
            .await
            .unwrap_or_default();
        let mut child = match spawn(
            &self.cfg,
            stored.kind,
            &stored.value,
            RUN_ARGS,
            [Stdio::piped(), Stdio::null(), Stdio::null()],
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
        let end = self.ended(&mut child, Some(stop), self.bounds.run).await;
        let (state, exit) = match end {
            End::Exited(Some(0)) => (RunState::Done, Some(0)),
            End::Exited(code) => (RunState::Failed, code),
            End::Cut => (RunState::Cut, None),
            End::Stopped => (RunState::Stopped, None),
            End::Lost => (RunState::Failed, None),
        };
        let root = self.cfg.drafts.clone();
        let files = tokio::task::spawn_blocking(move || drafts::written(&root, &before))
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

    /// **`run`**: a kept run's state and what it wrote.
    pub fn record(&self, id: &str) -> Result<Answer, Refusal> {
        let inner = self.inner();
        let record = inner
            .runs
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Refusal::new("unknown_run", "no run of that identity is kept"))?;
        Ok(answer_of(record))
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
        self.record(id)
    }

    /// The run in flight, stopped, for the service's own end.
    pub async fn stop_all(&self) {
        let id = self.inner().current.as_ref().map(|c| c.id.clone());
        if let Some(id) = id {
            let _ = self.stop(&id).await;
        }
    }

    /// **`read`**: one file of the drafts folder.
    pub async fn read(&self, path: String) -> Result<Answer, Refusal> {
        let root = self.cfg.drafts.clone();
        let rel = path.clone();
        let bytes = tokio::task::spawn_blocking(move || drafts::read(&root, &rel, READ_BOUND))
            .await
            .map_err(|e| Refusal::new("failed", e.to_string()))??;
        Ok(Answer::File {
            path,
            size: bytes.len() as u64,
            bytes: base64::engine::general_purpose::STANDARD.encode(&bytes),
        })
    }

    /// **`missing`**: the report the last run wrote, read against its shape
    /// (Spec 2.16): `not_written` where none stands, `unreadable` where it is
    /// not of its shape, never an empty list for either.
    pub async fn missing(&self) -> Result<Answer, Refusal> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Report {
            missing: Vec<Primitive>,
        }
        let root = self.cfg.drafts.clone();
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
        Answer::Credential(self.store.status_at(Utc::now()))
    }

    /// **`credential_check`** (Spec 2.16): a key by a token count, a token
    /// by one turn. The outcome is kept on the file where the credential
    /// checked is still the one stored, and the status answered.
    pub async fn check(&self) -> Result<Answer, Refusal> {
        let _held = self.credential.lock().await;
        let stored = match self.stored() {
            Ok(stored) => stored,
            Err(r) if r.word == "not_set" => return Ok(Answer::Credential(Status::NotSet)),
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

/// A run's answer.
fn answer_of(record: &Record) -> Answer {
    Answer::Run {
        run: record.id.clone(),
        state: record.state,
        exit: record.exit,
        files: record.files.clone(),
        prompt_sha256: Some(super::fixtures::sha256(RUN_PROMPT.as_bytes())),
    }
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

/// **Claude Code spawned**: `args` after the program, in the drafts folder,
/// the environment cleared and built from the config and the one credential,
/// in a process group of its own, its standard input, output and error as
/// given.
fn spawn(
    cfg: &ClaudeConfig,
    kind: Kind,
    value: &Secret,
    args: &[&str],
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
    Command::new(&cfg.claude)
        .args(args)
        .current_dir(&cfg.drafts)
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
