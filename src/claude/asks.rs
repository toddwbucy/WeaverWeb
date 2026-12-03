//! **The asks and the answers** (Spec 2.16): one JSON object on one line
//! each way. An ask is refused by a word and a message; a message never
//! repeats what was asked, so a credential sent in a malformed ask is never
//! read back.

use serde::{Deserialize, Serialize};

use super::credential::{Kind, Secret, Status};

/// **An ask**, by its `ask` member.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// A run of Claude Code on the message and its context.
    Send {
        message: String,
        #[serde(default)]
        context: Vec<Context>,
    },
    /// A run's state and the files it wrote.
    Run { run: String },
    /// One file of the drafts folder.
    Read { path: String },
    /// The missing-primitives report the last run wrote.
    Missing,
    /// A run ended.
    Stop { run: String },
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
            Ask::Missing => "missing",
            Ask::Stop { .. } => "stop",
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
/// draft named by its name alone.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum TestAsk {
    Test { draft: String },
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
    Sent {
        run: String,
    },
    Run {
        run: String,
        state: RunState,
        exit: Option<i32>,
        files: Vec<Written>,
        /// **The digest of the fixed prompt the run ran under** (`RUN_PROMPT`,
        /// Spec 2.16), lowercase hex: what an object saved from the run's
        /// pair names (Spec 6.3). Absent from a service built before it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt_sha256: Option<String>,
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
    Credential(Status),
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
