//! conforms: web-a-persons-prompt-asks-go-through-the-held-ask
//!
//! **What the server asks of the prompt box and what comes back** (Spec
//! 7.5, 2.13; the prompt box, child 2): a prompt to install, checked by the
//! carried length's rule before anything is recorded; a save point to name;
//! the prompt read back in one of its four answers; and the save points
//! listed, each line judged against section 8.12 of
//! `weaver-admin-operator-contract`. The listener asks them through its
//! held ask (`Listener::install_prompt_for_person` and its three siblings),
//! and checks every answer at the door against these shapes.

use crate::link::admin_service::{self, PromptUnfit};
use crate::link::frames::VerbOutcome;
use chrono::{DateTime, NaiveDateTime, Utc};

/// **A prompt to install** (Spec 7.5): the bytes of its text, as the
/// person wrote them, line breaks sent as received, and their digest.
/// Checked by [`admin_service::check_prompt`] when it is made, before any
/// record. **The bytes go into the frame alone**, never a record, a log line
/// or an error (the Planner's ruling of 2026-12-05: the audit keeps the
/// digest and the length), and its `Debug` names their size alone.
pub struct PromptInstall {
    pub(super) sha256: String,
    pub(super) bytes: Vec<u8>,
}

impl PromptInstall {
    /// The install of `text`, or why it may not be sent: empty, holding a
    /// control character other than tab, line feed and carriage return, or
    /// past 32,768 bytes as the agent carries it.
    pub fn new(text: &str) -> Result<Self, PromptUnfit> {
        admin_service::check_prompt(text)?;
        let bytes = text.as_bytes().to_vec();
        Ok(Self {
            sha256: admin_service::sha256_hex(&bytes),
            bytes,
        })
    }

    /// The prompt's digest, over the bytes sent.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The prompt's length in bytes, as sent.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }
}

impl std::fmt::Debug for PromptInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PromptInstall({}, {} bytes)",
            self.sha256,
            self.bytes.len()
        )
    }
}

/// **A save point to name for the next load** (Spec 7.5): a published name
/// or a 64-hex digest, 1 to 255 bytes with no control character
/// ([`admin_service::is_save_point`]), checked when it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveName(String);

impl SaveName {
    /// The name `text`, or why not.
    pub fn new(text: &str) -> Result<Self, String> {
        if admin_service::is_save_point(text) {
            Ok(Self(text.to_owned()))
        } else {
            Err("a save point is 1 to 255 bytes with no control character".to_owned())
        }
    }

    /// The name as sent.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// **What a read of the prompt found** (Spec 7.5), checked at the door:
/// the prompt kept, with its text; none; a prompt whose copy is not kept;
/// a save point whose line names no prompt; or admin's refusal. **Its
/// `Debug` names the kept text's size alone**, so a log line never carries
/// it.
#[derive(Clone)]
pub enum PromptBack {
    /// The prompt the next load seats, its digest and the save point that
    /// holds it, its text checked against the digest as UTF-8.
    Kept {
        sha256: String,
        save_point: String,
        text: String,
    },
    /// No save point stands, or the latest holds no prompt.
    None,
    /// The latest holds a prompt entered before version 4, whose copy is
    /// not kept.
    Unkept { sha256: String, save_point: String },
    /// The latest's manifest line carries no `prompt` member.
    Unknown { save_point: String },
    /// admin's refusal (exit 1), which says why.
    Refused(VerbOutcome),
}

impl std::fmt::Debug for PromptBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PromptBack::Kept {
                sha256,
                save_point,
                text,
            } => write!(f, "Kept({sha256}, {save_point}, {} bytes)", text.len()),
            PromptBack::None => f.write_str("None"),
            PromptBack::Unkept { sha256, save_point } => {
                write!(f, "Unkept({sha256}, {save_point})")
            }
            PromptBack::Unknown { save_point } => write!(f, "Unknown({save_point})"),
            PromptBack::Refused(outcome) => f.debug_tuple("Refused").field(outcome).finish(),
        }
    }
}

/// How a save point became the latest: taken at a clean leave and
/// published, or named by a restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveHow {
    Published,
    Named,
}

/// **One line of the manifest** (contract section 8.12's `SavePoints`):
/// its name, digest and ordinal, when it was taken (UTC to the second), how
/// it became the latest, the digest of the prompt it holds or none, and
/// whether a load can restore it, or why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePoint {
    pub name: String,
    pub sha256: String,
    pub ordinal: u64,
    pub taken: DateTime<Utc>,
    pub how: SaveHow,
    pub prompt: Option<String>,
    pub loadable: Result<(), String>,
}

/// **The save points a load can restore** (Spec 7.5): the manifest's lines
/// in ordinal order, newest last, the last the one the next load restores;
/// `cut` where older lines were left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePoints {
    pub lines: Vec<SavePoint>,
    pub cut: bool,
}

/// The longest reason a line says it is not loadable: the root program's
/// object stays within 64 KiB (contract section 8.12).
const REASON_BOUND: usize = 4096;

impl SavePoints {
    /// **A listing's answer object, judged** (contract section 8.12): kind
    /// `save_points`; `lines` an array of objects, each a save point's name,
    /// a digest, an ordinal, `taken` as UTC to the second, `how` one of
    /// `published` and `named`, `prompt` a digest or null, and `loadable`
    /// true or a reason; the ordinals rising; `cut` a boolean where it
    /// stands. Members beyond these are left unread.
    pub fn of(answer: &serde_json::Value) -> Result<Self, &'static str> {
        if answer.get("kind").and_then(|k| k.as_str()) != Some("save_points") {
            return Err("its answer is not save_points");
        }
        let cut = match answer.get("cut") {
            None => false,
            Some(cut) => cut.as_bool().ok_or("its cut is not a boolean")?,
        };
        let Some(lines) = answer.get("lines").and_then(|l| l.as_array()) else {
            return Err("its save_points carries no lines array");
        };
        let mut read = Vec::with_capacity(lines.len());
        for line in lines {
            let text = |key: &str| line.get(key).and_then(|v| v.as_str());
            let name = text("name")
                .filter(|n| admin_service::is_save_point(n))
                .ok_or("a line's name is not a save point's")?;
            let sha256 = text("sha256")
                .filter(|s| admin_service::is_sha256(s))
                .ok_or("a line's sha256 is not a digest")?;
            let ordinal = line
                .get("ordinal")
                .and_then(|o| o.as_u64())
                .ok_or("a line's ordinal is not a count")?;
            if read
                .last()
                .is_some_and(|last: &SavePoint| last.ordinal >= ordinal)
            {
                return Err("the lines' ordinals do not rise");
            }
            let taken = text("taken")
                .and_then(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%SZ").ok())
                .ok_or("a line's taken is not UTC to the second")?
                .and_utc();
            let how = match text("how") {
                Some("published") => SaveHow::Published,
                Some("named") => SaveHow::Named,
                _ => return Err("a line's how is neither published nor named"),
            };
            let prompt = match line.get("prompt") {
                Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(s)) if admin_service::is_sha256(s) => {
                    Some(s.clone())
                }
                _ => return Err("a line's prompt is neither a digest nor null"),
            };
            let loadable = match line.get("loadable") {
                Some(serde_json::Value::Bool(true)) => Ok(()),
                Some(serde_json::Value::String(why))
                    if !why.is_empty() && why.len() <= REASON_BOUND =>
                {
                    Err(why.clone())
                }
                _ => return Err("a line's loadable is neither true nor a reason"),
            };
            read.push(SavePoint {
                name: name.to_owned(),
                sha256: sha256.to_owned(),
                ordinal,
                taken,
                how,
                prompt,
                loadable,
            });
        }
        Ok(Self { lines: read, cut })
    }
}

/// **What a listing of the save points found** (Spec 7.5): the lines, or
/// admin's refusal.
#[derive(Debug, Clone)]
pub enum SavePointsBack {
    Listed(SavePoints),
    Refused(VerbOutcome),
}
