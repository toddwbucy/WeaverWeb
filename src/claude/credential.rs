//! **The one credential, of one kind** (Spec 2.16; the operator, 2026-11-30:
//! "pasted on the page, and stored only in Claude Code's own folder").
//! Claude Code reads an API key before a long-lived token, and where both
//! stand the key wins and the work bills to the API, so the service keeps
//! one credential of one named kind, in one file of its own state folder:
//! its own, 0600, written to a temporary file there and renamed into place.
//! **The value is a [`Secret`]**, which prints as redacted, so no answer,
//! log line or error can carry it by accident.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Months, Utc};
use serde::{Deserialize, Serialize};
use url::Url;

use super::asks::Refusal;

/// The credential's file in the state folder.
pub const FILE: &str = "credential.json";
/// The largest value taken.
pub const VALUE_BOUND: usize = 8 << 10;
/// The largest credential file read.
const FILE_BOUND: u64 = 16 << 10;
/// The key's check: the whole request, connect included.
pub const CHECK_BOUND: Duration = Duration::from_secs(30);
/// The API version the check sends.
pub const API_VERSION: &str = "2023-06-01";
/// A token lasts a year, so its status warns from eleven months after it was
/// set (the operator, 2026-11-30).
pub const WARN_AFTER_MONTHS: u32 = 11;

/// **The credential's kind**, which names the one variable Claude Code reads
/// it from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// An API key: `ANTHROPIC_API_KEY`.
    ApiKey,
    /// A long-lived token from `claude setup-token`:
    /// `CLAUDE_CODE_OAUTH_TOKEN`.
    OauthToken,
}

impl Kind {
    /// The one variable the child is given.
    pub fn variable(self) -> &'static str {
        match self {
            Kind::ApiKey => "ANTHROPIC_API_KEY",
            Kind::OauthToken => "CLAUDE_CODE_OAUTH_TOKEN",
        }
    }
}

/// **A credential's value**, which prints as redacted.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(redacted)")
    }
}

impl Secret {
    /// The value, for the child's environment and the check's header
    /// alone.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// **In its shape**: 1 to 8 KiB of printable ASCII with no space. The
    /// refusal names the rule, never the value.
    pub fn checked(self) -> Result<Secret, Refusal> {
        if self.0.is_empty()
            || self.0.len() > VALUE_BOUND
            || !self.0.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Refusal::new(
                "malformed",
                "a credential is 1 to 8192 bytes of printable ASCII with no space",
            ));
        }
        Ok(self)
    }
}

/// **A check's outcome** (Spec 2.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The API accepted the key, or the one turn ended at exit 0.
    Accepted,
    /// The API refused it for authentication or permission.
    Refused,
    /// No answer within the bound, or an answer that says neither.
    Unreachable,
}

/// A check's outcome and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    pub outcome: Outcome,
    pub at: DateTime<Utc>,
}

/// **The credential's file**, as written and read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stored {
    pub kind: Kind,
    pub value: Secret,
    pub set_at: DateTime<Utc>,
    pub check: Option<Checked>,
}

/// **What the status answers**: never the value, nor any part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    NotSet,
    Set {
        kind: Kind,
        set_at: DateTime<Utc>,
        check: Option<Checked>,
        /// For a token, eleven months or more since it was set.
        warn: bool,
    },
    /// A file stands that the service will not use: not its own, readable
    /// by others, or not of its shape.
    Unreadable {
        reason: String,
    },
}

/// Whether a token set at `set_at` is eleven months old or more at `now`.
pub fn past_warning(set_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    set_at
        .checked_add_months(Months::new(WARN_AFTER_MONTHS))
        .is_some_and(|warn_from| now >= warn_from)
}

/// **The state folder's credential file**, and the uid that must own it.
#[derive(Debug, Clone)]
pub struct Store {
    state: PathBuf,
    own: u32,
}

impl Store {
    pub fn new(state: &Path) -> Store {
        Store {
            state: state.to_path_buf(),
            // SAFETY: `geteuid` reads this process's effective uid and
            // cannot fail.
            own: unsafe { libc::geteuid() },
        }
    }

    /// The store whose file must be `own`'s: the seam a test drives, since
    /// no test can make a file another uid owns.
    #[cfg(test)]
    pub(crate) fn owned_by(state: &Path, own: u32) -> Store {
        Store {
            state: state.to_path_buf(),
            own,
        }
    }

    /// **Every temporary copy a write left** (a write cut between its
    /// create and its rename) removed, at the service's start and at a
    /// clear, so no copy of the value outlives its file. The count removed.
    pub fn sweep(&self) -> std::io::Result<usize> {
        let prefix = format!(".{FILE}.");
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.state)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.starts_with(&prefix) && name.ends_with(".tmp") {
                std::fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn path(&self) -> PathBuf {
        self.state.join(FILE)
    }

    /// **The stored credential**, or none: read without following a link,
    /// and refused where it is not a regular file of this process's own uid
    /// that no group or other may read, or not of its shape.
    pub fn read(&self) -> Result<Option<Stored>, String> {
        let mut file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.path())
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("the credential's file could not be opened: {e}")),
        };
        let meta = file
            .metadata()
            .map_err(|e| format!("the credential's file could not be read: {e}"))?;
        if !meta.is_file() {
            return Err("the credential's file is not a regular file".to_owned());
        }
        if meta.uid() != self.own {
            return Err("the credential's file is not this service's own".to_owned());
        }
        if meta.mode() & 0o077 != 0 {
            return Err("the credential's file may be read by a group or by others".to_owned());
        }
        if meta.len() > FILE_BOUND {
            return Err("the credential's file is past 16 KiB".to_owned());
        }
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| format!("the credential's file could not be read: {e}"))?;
        // **The parse's own error is not shown**: serde's message may quote
        // the text, and the text holds the value.
        let stored: Stored = serde_json::from_str(&text)
            .map_err(|_| "the credential's file is not of its shape".to_owned())?;
        stored
            .value
            .clone()
            .checked()
            .map_err(|_| "the credential's file holds a value not of its shape".to_owned())?;
        Ok(Some(stored))
    }

    /// **`stored` written in place of what stood**: a new temporary file in
    /// the state folder, 0600, written and synced, then renamed over the
    /// credential's name, and the folder synced.
    pub fn write(&self, stored: &Stored) -> std::io::Result<()> {
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|e| std::io::Error::other(e.to_string()))?;
        let temporary = self
            .state
            .join(format!(".{FILE}.{}.tmp", super::drafts::hex(&nonce)));
        let written = (|| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&temporary)?;
            let text = serde_json::to_vec(stored).map_err(std::io::Error::other)?;
            file.write_all(&text)?;
            file.sync_all()?;
            std::fs::rename(&temporary, self.path())
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written?;
        std::fs::File::open(&self.state)?.sync_all()
    }

    /// The file removed, and every temporary copy; none standing is no
    /// error.
    pub fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_file(self.path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        self.sweep().map(|_| ())
    }

    /// **The status at `now`.**
    pub fn status_at(&self, now: DateTime<Utc>) -> Status {
        match self.read() {
            Ok(None) => Status::NotSet,
            Ok(Some(stored)) => Status::Set {
                kind: stored.kind,
                set_at: stored.set_at,
                check: stored.check,
                warn: stored.kind == Kind::OauthToken && past_warning(stored.set_at, now),
            },
            Err(reason) => Status::Unreadable { reason },
        }
    }
}

/// **An API key's check** (Spec 2.16): a token count of a one-word message
/// at `base`, which the API does not bill. 200 is `accepted`, 401 and 403
/// `refused`, and anything else, or no answer within the bound, is
/// `unreachable`. No proxy is read from the environment, and no redirect is
/// followed, so the key reaches only the base named.
pub async fn check_key(base: &Url, key: &Secret, model: &str, bound: Duration) -> Outcome {
    let Ok(url) = base.join("v1/messages/count_tokens") else {
        return Outcome::Unreachable;
    };
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return Outcome::Unreachable;
    };
    let request = client
        .post(url)
        .header("x-api-key", key.expose())
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .body(
            serde_json::json!({
                "model": model,
                "messages": [{"role": "user", "content": "Hello"}],
            })
            .to_string(),
        );
    match tokio::time::timeout(bound, request.send()).await {
        Ok(Ok(answer)) => match answer.status().as_u16() {
            200 => Outcome::Accepted,
            401 | 403 => Outcome::Refused,
            _ => Outcome::Unreachable,
        },
        _ => Outcome::Unreachable,
    }
}
