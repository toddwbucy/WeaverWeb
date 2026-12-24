//! conforms: web-the-hooks-door-admits-the-configured-uids-alone
//! conforms: web-a-hooks-session-is-paired-by-its-agents-folder
//! conforms: web-a-hooks-session-asks-only-the-listed-asks
//!
//! **The hooks: Weaver Web from an outside coding session** (Spec 2.17; the
//! operator's rulings of 2026-12-12 and of 2026-12-22). The operator's own
//! Claude Code, run under the operator's own account in an agent's folder
//! of the drafts folder, asks Weaver Web through one door: an AF_UNIX
//! stream socket, no network port. Each connection is admitted by the
//! peer's uid as the kernel read it, mapped by the config to one person,
//! and carries one request line and one answer line. Every ask names the
//! session's working folder, which pairs it to the one agent whose folder
//! it is, and its session, which is Claude Code's claim.
//!
//! **What follows binds the door, and the account is the boundary.** The
//! session runs as the operator's account, so whatever that account
//! reaches, it reaches, asked through the door or not. The door refuses
//! what a session may never ask; it does not hold the account back.
//!
//! This module holds the door's config and its frames; [`door`] holds the
//! listener and the asks, [`notes`] what the asks say.

pub mod door;
pub mod notes;

use std::collections::BTreeSet;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

use crate::config::ServerConfig;
use crate::store::key::AgentId;

/// **One person the door admits** (Spec 2.17): a uid and the person it maps
/// to, by their `pe-` identity.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HooksPerson {
    pub uid: u32,
    pub person: String,
}

/// **The door's config checked at load** (Spec 2.17): a socket names the
/// drafts folder, the people it admits and both drafts sockets, since the
/// door lays and lists through `weaver-claude`; no member of the door is
/// named without the socket; and `hooks_people` names no uid 0, no uid or
/// person twice and no identity not of the `pe-` shape. The server's own
/// uid is refused at the start ([`refuses_own_uid`]), where it is known.
pub fn checked_config(cfg: &ServerConfig) -> anyhow::Result<()> {
    let Some(socket) = cfg.hooks_socket.as_deref() else {
        if cfg.hooks_drafts.is_some() || !cfg.hooks_people.is_empty() {
            anyhow::bail!(
                "hooks_drafts or hooks_people is named and hooks_socket is not: the door stands on its socket"
            );
        }
        return Ok(());
    };
    if !socket.is_absolute() {
        anyhow::bail!("hooks_socket is not an absolute path");
    }
    // **The drafts folder in its normal form** (CodeRabbit on #507): a
    // session's `cwd` is judged in that form and compared with this one
    // as written, so a `..` here would pair no folder at all.
    match cfg.hooks_drafts.as_deref() {
        Some(drafts) if drafts.to_str().is_some_and(normal_form) => {}
        Some(_) => anyhow::bail!(
            "hooks_drafts is not an absolute UTF-8 path in its normal form, with no `.`, `..` or empty component"
        ),
        None => anyhow::bail!(
            "hooks_socket is named and hooks_drafts is not: a session is paired by its folder under the drafts folder"
        ),
    }
    if cfg.drafts_sockets()?.is_none() {
        anyhow::bail!(
            "hooks_socket is named and the drafts sockets are not: the door lists and lays through weaver-claude"
        );
    }
    if cfg.hooks_people.is_empty() {
        anyhow::bail!("hooks_socket is named and hooks_people admits no one");
    }
    checked_people(&cfg.hooks_people)
}

/// **`hooks_people` checked** (Spec 2.17), each entry named where it is
/// refused.
pub fn checked_people(people: &[HooksPerson]) -> anyhow::Result<()> {
    let mut uids = BTreeSet::new();
    let mut persons = BTreeSet::new();
    for (n, entry) in people.iter().enumerate() {
        let at = n + 1;
        if entry.uid == 0 {
            anyhow::bail!(
                "hooks_people entry {at} names uid 0, which is root's and never a person's"
            );
        }
        if !crate::store::identity::is_person_id(&entry.person) {
            anyhow::bail!("hooks_people entry {at} names a person not of the pe- shape");
        }
        if !uids.insert(entry.uid) {
            anyhow::bail!("hooks_people entry {at} names uid {} twice", entry.uid);
        }
        if !persons.insert(entry.person.as_str()) {
            anyhow::bail!("hooks_people entry {at} names its person twice");
        }
    }
    Ok(())
}

/// **The socket's folder and every folder above it held** (Spec 2.17;
/// CodeRabbit on #507), checked at the start before the bind: the path in
/// its normal form, and each folder from the root down a folder and never
/// a link, owned by root or the server's own account, that no other
/// account may write. A folder above the socket's own may be one others
/// write where it is root's and sticky, since no account may then rename
/// or remove an entry it does not own, and the entry below it is checked
/// as the server's or root's. So no other account can move a part of the
/// path and put a socket of its own at its name.
pub fn socket_folder_held(socket: &Path, own: u32) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let text = socket
        .to_str()
        .filter(|t| normal_form(t) && !t.ends_with('/'))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "hooks_socket is not an absolute UTF-8 path in its normal form, with no `.`, `..` or empty component"
            )
        })?;
    let folder = Path::new(text)
        .parent()
        .ok_or_else(|| anyhow::anyhow!("hooks_socket names no folder"))?;
    // From the root down to the socket's own folder.
    let mut chain: Vec<&Path> = folder.ancestors().collect();
    chain.reverse();
    let last = chain.len() - 1;
    for (n, at) in chain.into_iter().enumerate() {
        let meta = std::fs::symlink_metadata(at).map_err(|e| {
            anyhow::anyhow!(
                "hooks_socket's folder {} could not be read: {e}",
                at.display()
            )
        })?;
        let owner = meta.uid() == 0 || meta.uid() == own;
        let shared = meta.mode() & 0o022 != 0;
        let sticky_roots = meta.uid() == 0 && meta.mode() & 0o1000 != 0;
        let held = if n == last {
            meta.uid() == own && !shared
        } else {
            owner && (!shared || sticky_roots)
        };
        if !meta.is_dir() || !held {
            anyhow::bail!(
                "hooks_socket's folder, and each folder above it, must be a folder and not a link, owned by root or the server's own account, that no other account can write ({} is not)",
                at.display()
            );
        }
    }
    Ok(())
}

/// **The server's own uid is never a person** (Spec 2.17): checked at the
/// start, entry named.
pub fn refuses_own_uid(people: &[HooksPerson], own: u32) -> anyhow::Result<()> {
    if let Some(at) = people.iter().position(|p| p.uid == own) {
        anyhow::bail!(
            "hooks_people entry {} names the server's own uid, which is never a person",
            at + 1
        );
    }
    Ok(())
}

/// **The longest request line**, its newline included (Spec 2.17): no ask
/// carries a file, so 16 KiB holds every one.
pub const REQUEST_BOUND: usize = 16 << 10;
/// **The longest answer line** (Spec 2.17).
pub const ANSWER_BOUND: usize = 1 << 20;
/// **The connections served at once** (Spec 2.17).
pub const CONNECTIONS: usize = 8;
/// **The connections served at once from one uid** (Spec 2.17), so one
/// looping process cannot take the door from another person.
pub const PER_UID: usize = 2;
/// **The least time between two `brief` asks, or two `turn_ended` asks**,
/// of one uid for one agent (Spec 2.17), since each lists the agent's
/// folder: a sooner one is answered `too_soon`, with no listing.
pub const LISTED_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
/// **The bound on one ask's work at the door**, under the tool's own bound
/// of 4 s and the hook's of 5 s, so an answer a hook would not wait for is
/// not worked for. The asks a person types take their own.
pub const ASK_BOUND: std::time::Duration = std::time::Duration::from_secs(4);
/// **The bound on an ask a person types from the shell**, `facts` among
/// them: the listing and the layings it waits for, each bounded by the
/// service's own wait.
pub const TYPED_ASK_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// **The asks the door serves** (Spec 2.17), by the word a request names.
/// Every other word, each item of what a session may never do among them,
/// is answered `ask_unknown`.
pub const ASKS: &[&str] = &["brief", "changes", "turn_ended", "facts"];

/// **A request**, by its `ask` member, each naming the session's working
/// folder and its session.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// SessionStart's: what the session is given at its start.
    Brief { cwd: String, session: String },
    /// UserPromptSubmit's: what moved since this session's last ask.
    Changes { cwd: String, session: String },
    /// Stop's: the turn's end, whose provenance the server records.
    TurnEnded { cwd: String, session: String },
    /// `reference/facts.md` and `state/` laid in the agent's folder.
    Facts { cwd: String, session: String },
}

impl Request {
    pub fn word(&self) -> &'static str {
        match self {
            Request::Brief { .. } => "brief",
            Request::Changes { .. } => "changes",
            Request::TurnEnded { .. } => "turn_ended",
            Request::Facts { .. } => "facts",
        }
    }

    pub fn cwd(&self) -> &str {
        match self {
            Request::Brief { cwd, .. }
            | Request::Changes { cwd, .. }
            | Request::TurnEnded { cwd, .. }
            | Request::Facts { cwd, .. } => cwd,
        }
    }

    pub fn session(&self) -> &str {
        match self {
            Request::Brief { session, .. }
            | Request::Changes { session, .. }
            | Request::TurnEnded { session, .. }
            | Request::Facts { session, .. } => session,
        }
    }

    /// **Whether the ask acts on the agent**, and so is refused
    /// `not_this_path` under the column; `brief` and `changes` answer there
    /// with one line instead.
    pub fn acts(&self) -> bool {
        matches!(self, Request::TurnEnded { .. } | Request::Facts { .. })
    }

    /// Whether the ask lists the agent's folder, and so is bounded by
    /// [`LISTED_EVERY`].
    pub fn lists(&self) -> bool {
        matches!(self, Request::Brief { .. } | Request::TurnEnded { .. })
    }
}

/// **An answer**, by its one member's name (Spec 2.17).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// `brief`'s text, at most [`notes::BRIEF_MOST`] characters.
    Brief { text: String },
    /// `changes`' text, empty where nothing moved, at most
    /// [`notes::CHANGES_MOST`] characters.
    Changes { text: String },
    /// `turn_ended`'s: whether a row was recorded. A Stop hook prints
    /// nothing, whatever this says.
    TurnEnded { recorded: bool },
    /// `facts`': the note laid, its path in the agent's folder, its size
    /// and its digest; `state/` laid beside it.
    Facts {
        path: String,
        size: u64,
        sha256: String,
    },
    /// A refusal: a word and a message, which never repeats what the ask
    /// carried.
    Refused { word: String, message: String },
}

impl Answer {
    pub fn refused(word: &str, message: impl Into<String>) -> Answer {
        Answer::Refused {
            word: word.to_owned(),
            message: message.into(),
        }
    }
}

/// **The one line a folder of no agent is answered** (Spec 2.17).
pub const NOT_PAIRED: &str = "this folder is not an agent's folder in Weaver Web";

/// **A session's identifier in its shape**: Claude Code's, at most 128
/// letters, digits and `-`. It is recorded as a claim and never trusted.
pub fn is_session(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= 128
        && session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// **The agent a working folder is in** (Spec 2.17): `cwd` absolute, of
/// plain components, under `drafts`, and the first component under it an
/// agent's `ag-` identity. The tool resolved `cwd` without following a
/// link; the server takes it as a string and opens nothing. `None` for a
/// folder of no agent.
/// **An absolute path in its normal form**: from the root, with no `.`,
/// `..` or empty component, a trailing `/` allowed. A session's `cwd` and
/// the configured drafts folder are both judged by it.
fn normal_form(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    rest.is_empty()
        || !rest
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == "..")
}

pub fn agent_of(drafts: &Path, cwd: &str) -> Option<AgentId> {
    if cwd.len() > 4096 || cwd.contains('\0') {
        return None;
    }
    // **A `cwd` in its normal form alone** (the Planner's answer of
    // 2026-12-23): the tool sends the real path it resolved, so a `.`, a
    // `..` or an empty component is refused as a string, before any
    // component is read, and no spelling of another folder pairs.
    if !normal_form(cwd) {
        return None;
    }
    let cwd = Path::new(cwd);
    let under = cwd.strip_prefix(drafts).ok()?;
    let Some(Component::Normal(first)) = under.components().next() else {
        return None;
    };
    let first = first.to_str()?;
    if !crate::store::identity::is_agent_id(first) {
        return None;
    }
    first.parse().ok()
}
