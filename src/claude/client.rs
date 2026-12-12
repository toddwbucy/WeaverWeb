//! **The server's client half** (Spec 2.16): one ask line written to the
//! socket of the service that serves it, `weaver-claude`'s or
//! `weaver-wire-test`'s, and one answer line read back, each step bounded.
//! The server dials; it starts no program and reads no credential's file.
//! Nothing here records or logs what an ask carries: an error names the
//! step that failed and never the ask.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use super::asks::{Answer, Ask, ConsoleAsk};

/// How long a service's socket is given to take the connection.
pub const CONNECT_BOUND: Duration = Duration::from_secs(2);
/// How long the ask's line, at most `service::REQUEST_BOUND`, is given to
/// be written.
pub const WRITE_BOUND: Duration = Duration::from_secs(10);
/// **The longest answer line read**: past every answer a service's bounds
/// allow but a run's listing. A `tested` answer is at most
/// `tester::ANSWER_BOUND` (1,573,888 bytes); a `read` answers at most 1 MiB
/// in base64 (1,398,104 bytes) and its path; `missing` answers a report of
/// at most 256 KiB, each byte escaped to at most six. A run's listing names
/// up to 4096 paths and has no bound of its own in bytes, so a listing past
/// this line is answered as unreadable, never cut.
pub const ANSWER_LINE_BOUND: usize = 4 << 20;
const _: () = assert!(super::tester::ANSWER_BOUND < ANSWER_LINE_BOUND);
/// The wait for an answer that comes at once: `send`, `run`, `read`,
/// `missing` and the credential's `set`, `clear` and `status`.
pub const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// The wait for `stop`: the run's grace, then its group killed, and a
/// margin.
pub const STOP_WAIT: Duration =
    Duration::from_secs(super::run::STOP_GRACE.as_secs() + ANSWER_WAIT.as_secs());
/// The wait for `credential_check`: the check's bound and a margin.
pub const CHECK_WAIT: Duration =
    Duration::from_secs(super::credential::CHECK_BOUND.as_secs() + ANSWER_WAIT.as_secs());
/// The wait for `test`: the Python's version read, the test's bound, its
/// group's grace and its output's drain, and a margin.
pub const TEST_WAIT: Duration = Duration::from_secs(
    super::tester::VERSION_BOUND.as_secs()
        + super::tester::TEST_BOUND.as_secs()
        + super::tester::STOP_GRACE.as_secs()
        + super::tester::OUTPUT_DRAIN.as_secs()
        + ANSWER_WAIT.as_secs(),
);

/// **The two services' sockets**, the install's, from the server's config.
#[derive(Debug, Clone)]
pub struct Client {
    claude: PathBuf,
    wire_test: PathBuf,
}

/// **Why an ask has no answer**, naming the step and never the ask.
#[derive(Debug)]
pub enum Unanswered {
    /// The service's socket took no connection.
    Unreachable(String),
    /// The ask's line could not be written within its bound.
    Unsent,
    /// No whole answer line came within the ask's wait.
    NoAnswer,
    /// The answer's line ran past [`ANSWER_LINE_BOUND`].
    TooLong,
    /// The answer's line is not of its shape, at this line and column.
    Unreadable(String),
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unanswered::Unreachable(why) => write!(f, "the service could not be reached: {why}"),
            Unanswered::Unsent => write!(f, "the ask could not be sent within its bound"),
            Unanswered::NoAnswer => write!(f, "the service gave no answer within its wait"),
            Unanswered::TooLong => write!(
                f,
                "the service's answer ran past {ANSWER_LINE_BOUND} bytes, so it is not read"
            ),
            Unanswered::Unreadable(at) => {
                write!(f, "the service's answer is not of its shape, at {at}")
            }
        }
    }
}

impl Unanswered {
    /// **Whether the ask's whole line went out**, so the service may have
    /// acted on it: its outcome is then unknown, not failed. A line cut
    /// short is never acted on, since a service reads a whole line or
    /// none.
    pub fn sent(&self) -> bool {
        matches!(
            self,
            Unanswered::NoAnswer | Unanswered::TooLong | Unanswered::Unreadable(_)
        )
    }
}

impl Client {
    pub fn new(claude: PathBuf, wire_test: PathBuf) -> Client {
        Client { claude, wire_test }
    }

    /// `weaver-claude`'s socket, as the client dials it.
    pub fn claude_socket(&self) -> &std::path::Path {
        &self.claude
    }

    /// `weaver-wire-test`'s socket, as the client dials it.
    pub fn wire_test_socket(&self) -> &std::path::Path {
        &self.wire_test
    }

    /// **The ask answered** by the service that serves it, within the
    /// ask's wait.
    pub async fn ask(&self, ask: &ConsoleAsk) -> Result<Answer, Unanswered> {
        let (socket, wait) = match ask {
            ConsoleAsk::Test(_) => (&self.wire_test, TEST_WAIT),
            ConsoleAsk::Claude(Ask::Stop { .. }) => (&self.claude, STOP_WAIT),
            ConsoleAsk::Claude(Ask::CredentialCheck) => (&self.claude, CHECK_WAIT),
            ConsoleAsk::Claude(_) => (&self.claude, ANSWER_WAIT),
        };
        let mut line = serde_json::to_vec(ask).map_err(|_| Unanswered::Unsent)?;
        line.push(b'\n');
        let mut stream =
            match tokio::time::timeout(CONNECT_BOUND, UnixStream::connect(socket)).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(e)) => return Err(Unanswered::Unreachable(e.kind().to_string())),
                Err(_) => {
                    return Err(Unanswered::Unreachable(format!(
                        "no connection within {CONNECT_BOUND:?}"
                    )));
                }
            };
        match tokio::time::timeout(WRITE_BOUND, stream.write_all(&line)).await {
            Ok(Ok(())) => {}
            _ => return Err(Unanswered::Unsent),
        }
        drop(line);
        let mut answer = Vec::new();
        let mut reader = BufReader::new(stream).take(ANSWER_LINE_BOUND as u64 + 1);
        match tokio::time::timeout(wait, reader.read_until(b'\n', &mut answer)).await {
            Ok(Ok(_)) => {}
            Ok(Err(_)) | Err(_) => return Err(Unanswered::NoAnswer),
        }
        if answer.last() != Some(&b'\n') {
            return Err(if answer.len() > ANSWER_LINE_BOUND {
                Unanswered::TooLong
            } else {
                Unanswered::NoAnswer
            });
        }
        answer.pop();
        serde_json::from_slice(&answer)
            .map_err(|e| Unanswered::Unreadable(format!("line {} column {}", e.line(), e.column())))
    }
}
