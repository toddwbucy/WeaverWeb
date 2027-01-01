//! **The asks and the answers** (Spec 2.16): one JSON object on one line
//! each way. An ask is refused by a word and a message; a message never
//! repeats what was asked, so a credential sent in a malformed ask is never
//! read back.

use serde::{Deserialize, Serialize};

use super::config::Mode;
use super::credential::{Kind, Secret, Status};

/// **An ask**, by its `ask` member.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// A run of Claude Code on the message and its context: a turn of the
    /// conversation `session` names, where one is named.
    Send {
        message: String,
        #[serde(default)]
        context: Vec<Context>,
        /// The agent whose drafts folder the run works in, by its `ag-`
        /// identity; absent, the drafts folder itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        /// **The conversation's Claude Code session**, a UUID in its
        /// hyphenated lowercase form: the one value of an ask that enters
        /// the run's command line, and only once it is of that shape.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        /// Whether earlier turns of the session ran: a session named as
        /// continuing that Claude Code no longer holds is refused
        /// `session_lost`, and never begun again under the same identity.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        continues: bool,
        /// **The app prompt the run is given** (Spec 2.16): the text in use
        /// on the console at the send, at most `run::APP_PROMPT_BOUND`;
        /// absent, `weaver-claude`'s own shipped text. Never on the command
        /// line: written to a file of `weaver-claude`'s own making, which
        /// `--append-system-prompt-file` names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_prompt: Option<String>,
        /// **The mode the run is in** (Spec 2.16), the console's switch:
        /// app where absent. One the service's config does not admit is
        /// refused `mode_not_admitted`.
        #[serde(default)]
        mode: Mode,
    },
    /// A run's state, the files it wrote, and its events after the first
    /// `since`.
    Run {
        run: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        since: u64,
    },
    /// One file of the drafts folder, or of the agent's folder in it.
    Read {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    /// **One file of a draft pair written by a person** (Spec 2.16, 6.3;
    /// the operator's ruling 3 of 2026-12-12): `<name>.py` or
    /// `test_<name>.py` at the agent's folder's root, written only where it
    /// still holds the bytes `expected` names, a SHA-256 or `absent`.
    /// Admitted while a run is in flight: no lock between a person and
    /// Claude Code.
    Write {
        agent: String,
        path: String,
        text: String,
        expected: String,
    },
    /// The missing-primitives report the last run wrote.
    Missing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    /// **Claude Code's memory, read** (Spec 2.16): its user-level memory,
    /// and with `agent` its memory of that agent's folder, each file read
    /// only.
    Memory {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    /// A run ended.
    Stop { run: String },
    /// **The agent's prepared state laid for a turn** (Spec 6.4, Prepare
    /// state child 4): `live`, every live entry's identity, and `heads`,
    /// the files of those that fit under the line bound, each written in
    /// the agent's folder's `state/` read-only, and every file there whose
    /// entry `live` does not name removed. Each ask stands on its own, so
    /// one repeated, or a laying split over several, leaves the same
    /// folder. The server's own ask, before a turn's `send`.
    LayState {
        agent: String,
        live: Vec<String>,
        #[serde(default)]
        heads: Vec<StateFile>,
    },
    /// **The agent's folder listed for the hooks' provenance** (Spec 2.17):
    /// each regular file's path, owner, size and SHA-256, a link named and
    /// never followed, a file it cannot read named `unreadable`, within
    /// [`super::hooks_folder::LIST_FILES`] files and
    /// [`super::hooks_folder::LIST_HASHED`] bytes hashed. The server's own
    /// ask.
    List { agent: String },
    /// **One file laid read only under the agent's folder's `reference/`**
    /// (Spec 2.17), by the staging copy and rename `lay_state` uses: `name`
    /// a plain file name of [`super::hooks_folder::reference_name`]'s
    /// shape, `text` at most [`super::hooks_folder::REFERENCE_BOUND`]
    /// bytes. The server's own ask.
    LayReference {
        agent: String,
        name: String,
        text: String,
    },
    /// **The agent's folder opened to the operator's account** (Spec 2.17,
    /// 8.4), made where missing: refused `busy` while a run is in flight,
    /// `planted` where a planted file stands, and `not_configured` where
    /// the service's config names no `hooks_uid`. The server's own ask, at
    /// a switch to `hooks`. `services` are the services' uids the server's
    /// dials read, refused `service_account` as the operator's account
    /// before any access list is written (CodeRabbit on #507).
    HooksOpen {
        agent: String,
        #[serde(default)]
        services: Vec<u32>,
    },
    /// **The agent's folder closed to the operator's account** (Spec 2.17,
    /// 8.4): refused `planted` where a planted file stands, which an
    /// outside session may have left. The server's own ask, at a switch to
    /// `column`.
    HooksClose { agent: String },
    /// **The agent's folder closed to the operator's account at its top
    /// alone** (Spec 2.17, the force-close; the operator's pick of
    /// 2026-12-24): admitted only where `hooks_close`'s own check refuses
    /// the agent's own folder `unreadable` or `not_a_file`, refused
    /// `closable` where it passes, `drafts_unreadable` where the drafts
    /// folder's root cannot be read, and with the check's word where it
    /// refuses otherwise. The server's own ask, at an admin's force-close.
    HooksForceClose { agent: String },
    /// The credential replaced, of the kind named.
    CredentialSet { kind: Kind, value: Secret },
    /// The credential checked.
    CredentialCheck,
    /// The credential's file removed.
    CredentialClear,
    /// The credential's status.
    CredentialStatus,
}

impl Ask {
    /// The ask's word, for a log line: never its members.
    pub fn word(&self) -> &'static str {
        match self {
            Ask::Send { .. } => "send",
            Ask::Run { .. } => "run",
            Ask::Read { .. } => "read",
            Ask::Write { .. } => "write",
            Ask::Missing { .. } => "missing",
            Ask::Memory { .. } => "memory",
            Ask::Stop { .. } => "stop",
            Ask::LayState { .. } => "lay_state",
            Ask::List { .. } => "list",
            Ask::LayReference { .. } => "lay_reference",
            Ask::HooksOpen { .. } => "hooks_open",
            Ask::HooksClose { .. } => "hooks_close",
            Ask::HooksForceClose { .. } => "hooks_force_close",
            Ask::CredentialSet { .. } => "credential_set",
            Ask::CredentialCheck => "credential_check",
            Ask::CredentialClear => "credential_clear",
            Ask::CredentialStatus => "credential_status",
        }
    }
}

/// **A part of a run's context**: a file of the drafts folder by its path,
/// or a text the server sends under a name.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Context {
    File(String),
    Text { name: String, text: String },
}

/// **One entry's file of the prepared state**: the entry's identity, which
/// names the file, and its text, the server's own spelling of the entry and
/// its head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateFile {
    pub entry: String,
    pub text: String,
}

/// A run's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    /// Ended with exit 0.
    Done,
    /// Ended with another exit, or could not start.
    Failed,
    /// Ended at the run's bound.
    Cut,
    /// Ended by a `stop`.
    Stopped,
}

/// A file a run wrote or changed, by its path in the drafts folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub path: String,
    pub size: u64,
    /// Absent for a file past the listing's hash bound.
    pub sha256: Option<String>,
}

/// One line of the missing-primitives report (Spec 2.16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Primitive {
    pub primitive: String,
    pub why: String,
}

/// **`weaver-wire-test`'s one ask** (Spec 2.16): a draft's test run, the
/// draft named by its name alone, in the agent's folder where the ask names
/// an agent (act of 2026-12-05, child 5d), else at the drafts folder's root.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum TestAsk {
    Test {
        draft: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
}

/// **An ask the console sends** (Spec 2.16): one of `weaver-claude`'s, or
/// `weaver-wire-test`'s `test`, as the server's client half parses an
/// admin's ask and writes it to the service that serves it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConsoleAsk {
    Claude(Ask),
    Test(TestAsk),
}

impl ConsoleAsk {
    /// The ask's word, as its `ask` member names it.
    pub fn word(&self) -> &'static str {
        match self {
            ConsoleAsk::Claude(ask) => ask.word(),
            ConsoleAsk::Test(TestAsk::Test { .. }) => "test",
        }
    }

    /// **The agent the ask names**, whose folder, conversation or memory it
    /// is of; none where it names none. Every kind is listed, so a new one
    /// says which it is.
    pub fn agent(&self) -> Option<&str> {
        match self {
            ConsoleAsk::Claude(
                Ask::Send { agent, .. }
                | Ask::Read { agent, .. }
                | Ask::Missing { agent }
                | Ask::Memory { agent },
            )
            | ConsoleAsk::Test(TestAsk::Test { agent, .. }) => agent.as_deref(),
            ConsoleAsk::Claude(
                Ask::Write { agent, .. }
                | Ask::LayState { agent, .. }
                | Ask::List { agent }
                | Ask::LayReference { agent, .. }
                | Ask::HooksOpen { agent, .. }
                | Ask::HooksClose { agent }
                | Ask::HooksForceClose { agent },
            ) => Some(agent),
            ConsoleAsk::Claude(
                Ask::Run { .. }
                | Ask::Stop { .. }
                | Ask::CredentialSet { .. }
                | Ask::CredentialCheck
                | Ask::CredentialClear
                | Ask::CredentialStatus,
            ) => None,
        }
    }
}

/// How a draft's test ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestState {
    /// Exit 0.
    Passed,
    /// Another exit, or ended by a signal of its own.
    Failed,
    /// Ended at the test's bound.
    Cut,
}

/// **An answer**, by its one member's name.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// **Claude Code's memory** (Spec 2.16): its user-level memory, the
    /// files of its memory of the agent's folder named, and the two
    /// digests a run's provenance takes, none where a memory stands not.
    Memory {
        shared: Option<MemoryFile>,
        #[serde(default)]
        agent: Vec<MemoryFile>,
        shared_sha256: Option<String>,
        agent_sha256: Option<String>,
        /// Whether files or text past the answer's bounds were left out.
        #[serde(default)]
        cut: bool,
    },
    Sent {
        run: String,
        /// **What the run knew** (Spec 2.16, 6.3): its mode, the digests of
        /// Claude Code's memory and the source copies' commits, taken at
        /// the send. Absent from a service built before it; a value that
        /// does not decode is read as [`ProvenanceAnswer::Unreadable`], so
        /// a run that started never loses its answer for want of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provenance: Option<ProvenanceAnswer>,
    },
    Run {
        run: String,
        state: RunState,
        exit: Option<i32>,
        files: Vec<Written>,
        /// **The digest of what the run ran under**, the fixed prompt and the
        /// app prompt (`run::prompt_sha256`, Spec 2.16), lowercase hex:
        /// what an object saved from the run's
        /// pair names (Spec 6.3). Absent from a service built before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt_sha256: Option<String>,
        /// **The run's events after the `since` asked**, each one JSON
        /// object as Claude Code's stream wrote it, in order, at most
        /// [`super::run::EVENTS_ANSWERED`] bytes of them in one answer.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        events: Vec<serde_json::Value>,
        /// The count of events kept before the first one not answered: the
        /// next ask's `since`.
        #[serde(default)]
        events_next: u64,
        /// The events the run's bounds let go: a line past
        /// [`super::run::EVENT_LINE_BOUND`], one not a JSON object, or one
        /// past the run's kept bound.
        #[serde(default)]
        events_dropped: u64,
    },
    File {
        path: String,
        size: u64,
        /// The bytes, base64.
        bytes: String,
    },
    Missing {
        missing: Vec<Primitive>,
    },
    /// **A draft's file written** by `write`: its path, its size, its
    /// SHA-256 now, and the SHA-256 it held before, none where it stood
    /// not.
    Written {
        path: String,
        size: u64,
        sha256: String,
        previous: Option<String>,
    },
    /// **The prepared state laid**: the files written and the files
    /// removed.
    Laid {
        written: u64,
        removed: u64,
    },
    /// **The agent's folder listed** (`list`).
    Listed(Listed),
    /// **A reference file laid** (`lay_reference`): its path in the
    /// agent's folder, its size, its SHA-256, and whether it was written,
    /// an identical copy standing being kept.
    Referenced {
        path: String,
        size: u64,
        sha256: String,
        written: bool,
    },
    /// **The agent's folder opened or closed to the operator's account**
    /// (`hooks_open`, `hooks_close`): whether it is now open, and the
    /// files and folders whose access lists were set.
    HooksFolder {
        /// The operator's account the folder was opened or closed to.
        uid: u32,
        open: bool,
        set: u64,
    },
    /// **The agent's folder closed at its top alone** (`hooks_force_close`):
    /// the account it was closed to, and the word `hooks_close`'s check
    /// refused with, `unreadable` or `not_a_file`.
    HooksForceClosed {
        uid: u32,
        reason: String,
    },
    Credential(Credential),
    /// A draft's test, run: its end, its exit, its time, and the tail of
    /// its output, standard output and error together, with the count of
    /// every byte it wrote.
    Tested {
        draft: String,
        state: TestState,
        exit: Option<i32>,
        millis: u64,
        output: String,
        output_bytes: u64,
        /// **The Python the runner checked the test's against**, its major
        /// and minor version, and **the digests of the two files it ran**,
        /// the wire's and the test's, lowercase hex: what a pass is recorded
        /// against (Spec 6.3). Absent from a runner built before them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        python: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wire_sha256: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        test_sha256: Option<String>,
    },
    Refused {
        word: String,
        message: String,
    },
}

/// **The credential's answer**: its status and the service's tools mode
/// (Spec 8.4), which the page names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credential {
    #[serde(flatten)]
    pub status: Status,
    /// **The modes the service's config admits**; app alone from a service
    /// built before the modes.
    #[serde(default = "app_only")]
    pub modes: Vec<Mode>,
}

fn app_only() -> Vec<Mode> {
    vec![Mode::App]
}

/// **What a run knew, taken at its send** (Spec 2.16, 6.3): the mode it ran
/// in; the SHA-256 of Claude Code's user-level memory and of its memory of
/// the agent's folder, a manifest of that folder's files, each where it
/// stands and its mode loads it (development alone); and each source
/// copy's name with the commit its `COMMIT` names, where it reads as one,
/// in development alone. The app prompt's digest is the console's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub mode: Mode,
    #[serde(default)]
    pub shared_memory_sha256: Option<String>,
    #[serde(default)]
    pub agent_memory_sha256: Option<String>,
    #[serde(default)]
    pub sources: Vec<SourceCommit>,
}

/// **A send's provenance as answered**: read where it decodes, and
/// otherwise kept as the value that came, which the turn records as none
/// and says was not readable (Spec 2.16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProvenanceAnswer {
    Read(Provenance),
    Unreadable(serde_json::Value),
}

/// **One file of Claude Code's memory**: its name, its size, its SHA-256
/// where it is a regular file, and its text where it is one of at most
/// 64 KiB in UTF-8 with no NUL and the answer had room for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: Option<String>,
    pub text: Option<String>,
}

/// **A source copy's commit**, none where its `COMMIT` did not read as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCommit {
    pub name: String,
    pub commit: Option<String>,
}

/// Whether `text` is a SHA-256 in lowercase hex.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `text` is a commit's name: 40 or 64 lowercase hex.
pub fn is_commit(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64)
        && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Provenance {
    /// **Whether the provenance is of its shape**, as the store's checks
    /// hold it: each digest a SHA-256, each source named once by a
    /// source's name with a commit's name or none, at most
    /// [`super::config::SOURCES_BOUND`].
    pub fn checked(&self) -> bool {
        let digest = |d: &Option<String>| d.as_deref().is_none_or(is_sha256);
        digest(&self.shared_memory_sha256)
            && digest(&self.agent_memory_sha256)
            && self.sources.len() <= super::config::SOURCES_BOUND
            && self.sources.iter().enumerate().all(|(n, s)| {
                super::config::is_source_name(&s.name)
                    && s.commit.as_deref().is_none_or(is_commit)
                    && !self.sources[..n].iter().any(|t| t.name == s.name)
            })
    }
}

/// **A refusal**: its word, one of a fixed set, and a message naming no
/// value the ask carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub word: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(word: &'static str, message: impl Into<String>) -> Refusal {
        Refusal {
            word,
            message: message.into(),
        }
    }
}

impl From<Refusal> for Answer {
    fn from(r: Refusal) -> Answer {
        Answer::Refused {
            word: r.word.to_owned(),
            message: r.message,
        }
    }
}

/// An ask's `since` of zero is written as an ask before it was named.
fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// **An agent's folder, listed** (Spec 2.17): its files in path order, and
/// whether the listing passed one of its bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub files: Vec<ListedFile>,
    pub cut: bool,
}

/// **One entry of a listing**: its path relative to the agent's folder,
/// its owner's uid, its size, what it is, and its SHA-256 where it is a
/// regular file read whole within the bound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListedFile {
    pub path: String,
    /// The owner's uid, none where its status could not be read.
    pub owner: Option<u32>,
    pub size: u64,
    pub kind: ListedKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// **What a listed entry is.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListedKind {
    /// A regular file, hashed.
    File,
    /// A link, named and never followed.
    Link,
    /// A file or folder the service could not open or read.
    Unreadable,
    /// A regular file past the listing's hashed bound, or past the file
    /// bound of the hash, named with no digest.
    Unhashed,
}
