//! conforms: web-a-laid-report-is-read-only-as-weaver-laid-1-and-no-member-of-a-refused-one-is-read
//!
//! **The laid report's reader** (Spec 8.3): the report the appliance's setup
//! script sends once it has tried to lay the agent from the confirmed tuple,
//! which the setup keeps verbatim, read as `weaver-laid/1`, the format stated
//! in the suite repository's `docs/profiles/weaver-laid-format.md`, as merged
//! on its `main` at `4cf760bffc3c113303b7523bccbd096d8cf3d903`
//! (`toddwbucy/WeaverTools#63`), the document's sha256
//! `e53d801416f59bb32ebbe22d07fd76c969c02bf85e6e1244ddb66b089cffc2ef`.
//!
//! A report is read whole or not at all: any cause of the format's section 3
//! refuses it, and no member of a refused one is read. The reader parses the
//! text into the survey reader's tree, which keeps every name an object
//! gives and how each number was written, so a name given twice and an
//! `exit` by its written form are judged on what the box sent. A member the
//! reader does not know is kept and ignored. The reader runs on display
//! alone, never on the write, so a refused report is still kept and shown
//! with its cause.

use std::fmt;

use crate::survey::Node;

/// The one version this reader knows.
pub const FORMAT: &str = "weaver-laid/1";
/// The bound on a report, the one admin-con enforces.
pub const REPORT_BOUND: usize = 65536;
/// The most `lines` a report holds.
pub const LINES_BOUND: usize = 32;
/// The most bytes in one of `lines`, as decoded.
pub const LINE_BYTES: usize = 512;
/// The most bytes in `agent_directory`, as decoded.
pub const DIRECTORY_BYTES: usize = 1024;

/// **A laying's outcome** (the format's section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// This run admitted the agent and `create-agent.sh` exited 0.
    Laid,
    /// This run admitted the agent and `create-agent.sh` exited other than
    /// 0: the agent stands and needs no take-down.
    Admitted,
    /// This run admitted no agent.
    Refused,
}

impl Outcome {
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Laid => "laid",
            Outcome::Admitted => "admitted",
            Outcome::Refused => "refused",
        }
    }

    /// Whether a report of this outcome stands for its tuple's laying: a
    /// `laid` or `admitted` one (the format's section 3).
    pub fn stands(self) -> bool {
        matches!(self, Outcome::Laid | Outcome::Admitted)
    }
}

/// **A laid report, read.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    /// The confirmed tuple's identity as the setup script read it.
    pub tuple: String,
    pub outcome: Outcome,
    /// `create-agent.sh`'s exit status, or `None` where the setup script
    /// refused before it ran it.
    pub exit: Option<u8>,
    /// What explains the outcome, at most 32, in the order written.
    pub lines: Vec<String>,
    /// The folder the agent's territory lies under, or `None` where the
    /// setup script refused before it named one.
    pub agent_directory: Option<String>,
}

/// **A cause of the format's section 3**, by its number there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Encoding,
    TooLarge,
    NameTwice,
    Format,
    Member,
    Tuple,
    Outcome,
    Lines,
    Directory,
}

impl Cause {
    pub fn number(self) -> u8 {
        match self {
            Cause::Encoding => 1,
            Cause::TooLarge => 2,
            Cause::NameTwice => 3,
            Cause::Format => 4,
            Cause::Member => 5,
            Cause::Tuple => 6,
            Cause::Outcome => 7,
            Cause::Lines => 8,
            Cause::Directory => 9,
        }
    }

    /// The cause in the format's words.
    pub fn words(self) -> &'static str {
        match self {
            Cause::Encoding => {
                "bytes that are not UTF-8, that are not one JSON object, or that carry \
                 anything after the object except one newline"
            }
            Cause::TooLarge => "more than 64 KiB",
            Cause::NameTwice => "a member name given twice",
            Cause::Format => "a format that is missing, or is not exactly weaver-laid/1",
            Cause::Member => "a member of section 1 that is missing or of the wrong JSON type",
            Cause::Tuple => "a tuple not of the form dt- and sixteen lowercase hex digits",
            Cause::Outcome => {
                "an outcome other than laid, admitted or refused; an exit that is not a \
                 whole number from 0 to 255 as written; laid with an exit other than 0, or \
                 admitted with an exit of 0 or null"
            }
            Cause::Lines => {
                "more than 32 lines, or a line of more than 512 bytes or outside printable \
                 ASCII"
            }
            Cause::Directory => {
                "an agent_directory that does not begin with /, is longer than 1024 bytes \
                 or is outside printable ASCII, or that is null with an exit that is not"
            }
        }
    }
}

/// **A refused report**: the cause, and where the reader met it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub cause: Cause,
    pub detail: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "refused by {FORMAT}'s cause {}: {} ({})",
            self.cause.number(),
            self.cause.words(),
            self.detail
        )
    }
}

impl std::error::Error for Refused {}

fn refused<T>(cause: Cause, detail: impl Into<String>) -> Result<T, Refused> {
    Err(Refused {
        cause,
        detail: detail.into(),
    })
}

/// Whether every byte is printable ASCII, 0x20 to 0x7E.
fn printable(s: &str) -> bool {
    s.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Whether `tuple` is `dt-` and sixteen lowercase hex digits.
fn tuple_shaped(tuple: &str) -> bool {
    tuple.len() == 19
        && tuple.starts_with("dt-")
        && tuple[3..]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **Read a report**, its bytes as the setup keeps them.
pub fn read(report: &[u8]) -> Result<Laid, Refused> {
    if report.len() > REPORT_BOUND {
        return refused(Cause::TooLarge, format!("{} bytes", report.len()));
    }
    let tree = crate::survey::parse(report).map_err(|r| Refused {
        cause: Cause::Encoding,
        detail: r.detail,
    })?;
    if let Some(path) = crate::survey::name_twice(&tree, "") {
        return refused(Cause::NameTwice, path);
    }
    let Node::Object(top) = &tree else {
        return refused(Cause::Encoding, "the report is not one JSON object");
    };
    let find = |name: &str| {
        top.iter()
            .find(|(n, _)| n.as_slice() == name.as_bytes())
            .map(|(_, v)| v)
    };
    match find("format") {
        Some(Node::String(format)) if format == FORMAT => {}
        Some(Node::String(other)) => {
            return refused(
                Cause::Format,
                format!(
                    "format {} read; {FORMAT} taken",
                    crate::survey::quoted(other)
                ),
            );
        }
        Some(_) => return refused(Cause::Format, "format is not a string"),
        None => return refused(Cause::Format, "format is missing"),
    }
    // **Cause 5 first, for every member**: each is present and of its type
    // before any value is judged.
    let missing = |name: &str| refused(Cause::Member, format!("{name} is missing"));
    let wrong = |name: &str, what: &str| refused(Cause::Member, format!("{name} is not {what}"));
    let tuple = match find("tuple") {
        Some(Node::String(s)) => s,
        Some(_) => return wrong("tuple", "a string"),
        None => return missing("tuple"),
    };
    let outcome = match find("outcome") {
        Some(Node::String(s)) => s,
        Some(_) => return wrong("outcome", "a string"),
        None => return missing("outcome"),
    };
    // An `exit` written with a sign, a fraction or an exponent is a number,
    // so of its type, and refused by cause 7 below.
    let exit = match find("exit") {
        Some(Node::Whole(n)) => Some(Some(*n)),
        Some(Node::OtherNumber) => None,
        Some(Node::Null) => Some(None),
        Some(_) => return wrong("exit", "an integer or null"),
        None => return missing("exit"),
    };
    let lines = match find("lines") {
        Some(Node::Array(items)) => {
            let mut lines = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                match item {
                    Node::String(s) => lines.push(s),
                    _ => return wrong(&format!("lines[{i}]"), "a string"),
                }
            }
            lines
        }
        Some(_) => return wrong("lines", "an array of strings"),
        None => return missing("lines"),
    };
    let agent_directory = match find("agent_directory") {
        Some(Node::String(s)) => Some(s),
        Some(Node::Null) => None,
        Some(_) => return wrong("agent_directory", "a string or null"),
        None => return missing("agent_directory"),
    };
    if !tuple_shaped(tuple) {
        return refused(
            Cause::Tuple,
            format!("tuple {}", crate::survey::quoted(tuple)),
        );
    }
    let outcome = match outcome.as_str() {
        "laid" => Outcome::Laid,
        "admitted" => Outcome::Admitted,
        "refused" => Outcome::Refused,
        other => {
            return refused(
                Cause::Outcome,
                format!("outcome {}", crate::survey::quoted(other)),
            );
        }
    };
    let exit = match exit {
        Some(None) => None,
        Some(Some(n)) if n <= 255 => Some(n as u8),
        Some(Some(n)) => return refused(Cause::Outcome, format!("exit {n} is above 255")),
        None => {
            return refused(
                Cause::Outcome,
                "exit is not written as digits alone: a sign, a fraction, an exponent, or past 2^64 - 1",
            );
        }
    };
    match (outcome, exit) {
        (Outcome::Laid, Some(0)) => {}
        (Outcome::Laid, _) => {
            return refused(Cause::Outcome, "laid with an exit other than 0");
        }
        (Outcome::Admitted, None | Some(0)) => {
            return refused(Cause::Outcome, "admitted with an exit of 0 or null");
        }
        (Outcome::Admitted, Some(_)) | (Outcome::Refused, _) => {}
    }
    if lines.len() > LINES_BOUND {
        return refused(
            Cause::Lines,
            format!("{} lines, past {LINES_BOUND}", lines.len()),
        );
    }
    for (i, line) in lines.iter().enumerate() {
        if line.len() > LINE_BYTES {
            return refused(
                Cause::Lines,
                format!("lines[{i}] is {} bytes, past {LINE_BYTES}", line.len()),
            );
        }
        if !printable(line) {
            return refused(
                Cause::Lines,
                format!("lines[{i}] holds a byte outside printable ASCII"),
            );
        }
    }
    match (agent_directory, exit) {
        (None, Some(_)) => {
            return refused(
                Cause::Directory,
                "agent_directory is null and exit is not: a run of create-agent.sh always names its folder",
            );
        }
        (Some(dir), _) if !dir.starts_with('/') => {
            return refused(Cause::Directory, "agent_directory does not begin with /");
        }
        (Some(dir), _) if dir.len() > DIRECTORY_BYTES => {
            return refused(
                Cause::Directory,
                format!(
                    "agent_directory is {} bytes, past {DIRECTORY_BYTES}",
                    dir.len()
                ),
            );
        }
        (Some(dir), _) if !printable(dir) => {
            return refused(
                Cause::Directory,
                "agent_directory holds a byte outside printable ASCII",
            );
        }
        _ => {}
    }
    Ok(Laid {
        tuple: tuple.clone(),
        outcome,
        exit,
        lines: lines.into_iter().cloned().collect(),
        agent_directory: agent_directory.cloned(),
    })
}

/// **One kept report, as a page reads it**: its place, when it arrived, and
/// the report read or refused.
#[derive(Debug, Clone)]
pub struct Kept {
    pub seq: i32,
    pub arrived_at: chrono::DateTime<chrono::Utc>,
    pub read: Result<Laid, Refused>,
}

/// **What the kept reports say of a tuple's laying** (the format's
/// section 3): the latest `laid` or `admitted` report naming it stands for
/// its laying, and a later `refused` one is shown beside it, never in its
/// place. A report of another tuple, or one refused, stands for nothing.
pub fn standing<'a>(kept: &'a [Kept], tuple: &str) -> Option<&'a Kept> {
    kept.iter()
        .filter(|k| {
            k.read
                .as_ref()
                .is_ok_and(|laid| laid.tuple == tuple && laid.outcome.stands())
        })
        .max_by_key(|k| k.seq)
}
