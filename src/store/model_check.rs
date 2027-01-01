//! conforms: web-each-models-check-is-kept-against-the-tuple-and-the-latest-stands
//! conforms: web-an-agents-load-is-refused-while-its-tuple-has-no-model-checked
//!
//! **The model's check, kept against the tuple, and the load it gates**
//! (Spec 6.2 and 7.6; the operator's ruling of 2026-12-10, Q2; migration
//! `0066`). One append-only row per check's outcome, keyed by the ask's
//! first record; the latest row of a tuple stands. A person's `load` of an
//! agent whose tuple's latest check is not `model_checked` at exit 0 is
//! refused, unless the agent's row records a load or it has no confirmed
//! tuple.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::link::frames::VerbOutcome;
use crate::link::listener::VerbError;
use crate::store::tuple::FileType;
use crate::store::{AgentId, Store};

/// **The longest text a check's row keeps in one member**, the store's
/// bound (migration `0066`): a longer one is cut at a character boundary
/// and says so.
const TEXT_BOUND: usize = 4096;

/// **The tuples whose latest answered check has no row** (Spec 6.2, step
/// 3), held in the server's memory alone.
pub type Unkept = std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>;

/// What the Build step says of a check whose row was never kept.
pub const NOT_KEPT: &str = "The check's answer was not kept: press Check the model again.";

/// The advisory key class an agent's check rows are written under.
const CHECK_LOCK_CLASS: i32 = i32::from_be_bytes(*b"wchk");

/// **A check's outcome as its row keeps it** (Spec 6.2, step 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    /// admin's `model_checked` at exit 0: the file type confirmed, the
    /// count of files whose digests matched, and the artifact.
    Checked {
        file_type: FileType,
        files: i64,
        artifact: String,
    },
    /// admin's `model_mismatch` at exit 1: the check that failed
    /// (`file-type` or `base-sha256`), the declared value, the value found
    /// and the path.
    Mismatch {
        check: String,
        declared: String,
        found: String,
        path: String,
    },
    /// admin's `model_unread` at exit 1: the path and why.
    Unread { path: String, reason: String },
    /// Any other refusal, admin's or admin-con's, named in words.
    Refused(String),
    /// A fault, named in words.
    Fault(String),
    /// The answer never came.
    Unknown(String),
}

impl CheckOutcome {
    /// The row's `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            CheckOutcome::Checked { .. } => "model_checked",
            CheckOutcome::Mismatch { .. } => "model_mismatch",
            CheckOutcome::Unread { .. } => "model_unread",
            CheckOutcome::Refused(_) => "refused",
            CheckOutcome::Fault(_) => "fault",
            CheckOutcome::Unknown(_) => "unknown",
        }
    }

    /// **The outcome of the ask's answer** (Spec 6.2, step 3): admin's
    /// object where it answered, at its exit; the server's word where it did
    /// not. An answer of a kind it names whose members are missing or out of
    /// shape is a fault, naming what it lacked, and never a check passed.
    pub fn of(answer: &Result<VerbOutcome, VerbError>) -> (Option<i32>, CheckOutcome) {
        let outcome = match answer {
            Ok(outcome) => outcome,
            Err(e @ (VerbError::Unanswered | VerbError::Lost | VerbError::NotConnected)) => {
                return (None, CheckOutcome::Unknown(bounded(&e.to_string())));
            }
            // **admin-con's own refusals are refusals** (Spec 8): nothing
            // ran, and the check may be asked again; a bound passed is
            // admin-con's `unknown`, its fault and the store's `fault`.
            Err(VerbError::Fault(fault)) => {
                use crate::link::frames::VerbFault;
                let words = bounded(&format!("{}: {}", fault.kind, fault.message));
                return (
                    None,
                    match fault.kind.as_str() {
                        VerbFault::UNKNOWN => CheckOutcome::Unknown(words),
                        VerbFault::FAULT | VerbFault::NOT_LANDED => CheckOutcome::Fault(words),
                        _ => CheckOutcome::Refused(words),
                    },
                );
            }
            Err(e) => return (None, CheckOutcome::Fault(bounded(&e.to_string()))),
        };
        let exit = outcome.exit_code;
        let object = outcome.answer.as_ref();
        let kind = object
            .and_then(|a| a.get("kind"))
            .and_then(|k| k.as_str())
            .unwrap_or("");
        let text = |name: &str| -> Option<String> {
            object
                .and_then(|a| a.get(name))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(bounded)
        };
        let missing = |what: &str| {
            CheckOutcome::Fault(bounded(&format!(
                "admin answered {kind} at exit {} without {what}",
                exit.map_or("none".to_owned(), |e| e.to_string())
            )))
        };
        let shaped = match (exit, kind) {
            (Some(0), "model_checked") => {
                let file_type = text("file_type").and_then(|t| FileType::parse(&t));
                let files = object
                    .and_then(|a| a.get("files"))
                    .and_then(|f| f.as_i64())
                    .filter(|f| *f >= 1);
                match (file_type, files, text("artifact")) {
                    (Some(file_type), Some(files), Some(artifact)) => CheckOutcome::Checked {
                        file_type,
                        files,
                        artifact,
                    },
                    _ => missing("a file type of the list, a count of files and an artifact"),
                }
            }
            (Some(1), "model_mismatch") => match (
                text("check").filter(|c| c == "file-type" || c == "base-sha256"),
                text("declared"),
                text("found"),
                text("path"),
            ) {
                (Some(check), Some(declared), Some(found), Some(path)) => CheckOutcome::Mismatch {
                    check,
                    declared,
                    found,
                    path,
                },
                _ => missing("the check, the declared value, the value found and the path"),
            },
            (Some(1), "model_unread") => match (text("path"), text("reason")) {
                (Some(path), Some(reason)) => CheckOutcome::Unread { path, reason },
                _ => missing("the path and the reason"),
            },
            (Some(1), kind) if !kind.is_empty() => {
                CheckOutcome::Refused(bounded(&match text("message") {
                    Some(message) => format!("{kind}: {message}"),
                    None => kind.to_owned(),
                }))
            }
            (exit, _) => CheckOutcome::Fault(bounded(&format!(
                "admin answered at exit {} with no answer the check names{}",
                exit.map_or("none".to_owned(), |e| e.to_string()),
                outcome
                    .stderr
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| format!(": {}", s.trim()))
                    .unwrap_or_default()
            ))),
        };
        (exit, shaped)
    }
}

/// **`ModelUnread`'s reasons, each in plain words** (the operator
/// contract's section 8.13, as `toddwbucy/WeaverAgent#757` closed it at
/// `59b9eb01`): a closed list, so the pane says each word with what it
/// means. A word outside the list is never sent.
pub const REASONS: [(&str, &str); 12] = [
    (
        "off-mount",
        "the artifact's path is relative, holds . or .., or lies off both models roots",
    ),
    (
        "custody",
        "a directory above the root is not root's or is writable by its group or others, a file has a second hard link, or a file or directory of the artifact is one the agent's account owns or can write, or carries an access ACL",
    ),
    (
        "unresolved",
        "a path does not resolve, a file is named with a trailing slash, or a split lacks a shard",
    ),
    ("not-regular", "a file is not a regular file"),
    (
        "off-root",
        "a path leads off the root: an escape, a crossed mount, or an absolute or magic link",
    ),
    (
        "loop",
        "a link loops, or a directory of the walk is one already open on its path",
    ),
    (
        "unreadable",
        "a file resolved and could not be opened or read",
    ),
    (
        "changed",
        "an entry was added, removed or renamed in a directory of the walk between its two listings, or a file ended before the size it had at its open or held a byte past it",
    ),
    (
        "replaced",
        "a path no longer names the object the check opened",
    ),
    ("header-bound", "a header runs past 100,000,000 bytes"),
    (
        "header-unparsed",
        "a header does not parse, a split's later shard is of the other format, or a safetensors dtype is out of its shape or one shard names more than 16 of them",
    ),
    (
        "ambiguous",
        "a directory's top level holds no container, or several that are not one split",
    ),
];

/// **A reason in plain words**, where it is one of the contract's. A word
/// outside the list, which admin never sends, is said as it came.
pub fn reason_said(word: &str) -> Option<&'static str> {
    REASONS
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, said)| *said)
}

/// **A mismatch's declared and found values as the pane says them** (the
/// contract's section 8.13): for the file type, `found` is a GGUF's
/// `general.file_type` in decimal, a safetensors artifact's distinct
/// `dtype`s sorted and comma-joined, or `absent`, digits alone said as
/// either, since a `dtype` may be digits; for the base's digest at a
/// digest of the wrong shape, `declared` and `found` are the count of
/// digests and the count of files. Any other value, a file type in
/// neither shape among them, is said as it came.
pub fn mismatch_words(check: &str, declared: &str, found: &str) -> (String, String) {
    let decimal = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    // A safetensors `dtype` is 1 to 16 bytes of capitals, digits and `_`
    // (the contract's section 8.13); `found` is the distinct ones,
    // comma-joined.
    let dtypes = |v: &str| {
        v.split(',').all(|d| {
            (1..=16).contains(&d.len())
                && d.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
    };
    match check {
        "file-type" => (
            declared.to_owned(),
            if found == "absent" {
                "absent: a GGUF naming no general.file_type, or safetensors headers naming no tensor"
                    .to_owned()
            } else if decimal(found) {
                // **Digits alone name no format** (CodeRabbit on #420): a
                // safetensors `dtype` is 1 to 16 capitals, digits and `_`,
                // so `1` is a GGUF's file type or a dtype of that name.
                format!("{found}, a GGUF's general.file_type or a safetensors dtype of that name")
            } else if dtypes(found) {
                format!("{found}, the safetensors dtypes")
            } else {
                // **A value of neither shape is said as it came** (CodeRabbit
                // on #420), labelled as no format.
                found.to_owned()
            },
        ),
        "base-sha256" if decimal(declared) && decimal(found) => {
            (format!("{declared} digests"), format!("{found} files"))
        }
        _ => (declared.to_owned(), found.to_owned()),
    }
}

/// **A text the row can store**: each NUL written as `\u0000`, since
/// PostgreSQL's `text` holds none, then cut to the row's bound at a
/// character boundary. Every other character is kept as admin sent it.
fn bounded(text: &str) -> String {
    let escaped;
    let text = if text.contains('\0') {
        escaped = text.replace('\0', "\\u0000");
        escaped.as_str()
    } else {
        text
    };
    if text.len() <= TEXT_BOUND {
        return text.to_owned();
    }
    let mut end = TEXT_BOUND - 3;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

/// **One check's row** as the pane reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCheck {
    pub first_record: String,
    pub tuple_id: String,
    pub person_id: String,
    pub asked_at: DateTime<Utc>,
    pub answered_at: DateTime<Utc>,
    pub exit_code: Option<i32>,
    pub outcome: CheckOutcome,
}

impl ModelCheck {
    /// Whether this check passed: `model_checked` at exit 0.
    pub fn passed(&self) -> bool {
        matches!(self.outcome, CheckOutcome::Checked { .. }) && self.exit_code == Some(0)
    }
}

/// **What the load's gate found** (Spec 6.2): the tuple whose check is
/// owed, where one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadHeld {
    pub tuple_id: String,
    pub setup_id: String,
}

impl Store {
    /// **A check's outcome kept against its tuple** (Spec 6.2, step 3),
    /// once: a second write under the same first record keeps the first. It
    /// waits for an admitted `load` of the agent that has read the check
    /// ([`Store::hold_checks_on`]) to place its frame.
    #[allow(clippy::too_many_arguments)]
    pub async fn keep_model_check(
        &self,
        first_record: &str,
        tuple_id: &str,
        agent_id: &str,
        person_id: &str,
        asked_at: DateTime<Utc>,
        exit_code: Option<i32>,
        outcome: &CheckOutcome,
    ) -> anyhow::Result<()> {
        let (mut file_type, mut files, mut artifact) = (None, None, None);
        let (mut mismatch, mut declared, mut found, mut path, mut reason, mut refusal) =
            (None, None, None, None, None, None);
        match outcome {
            CheckOutcome::Checked {
                file_type: t,
                files: n,
                artifact: a,
            } => {
                file_type = Some(t.word());
                files = Some(*n);
                artifact = Some(a.as_str());
            }
            CheckOutcome::Mismatch {
                check,
                declared: d,
                found: f,
                path: p,
            } => {
                mismatch = Some(check.as_str());
                declared = Some(d.as_str());
                found = Some(f.as_str());
                path = Some(p.as_str());
            }
            CheckOutcome::Unread { path: p, reason: r } => {
                path = Some(p.as_str());
                reason = Some(r.as_str());
            }
            CheckOutcome::Refused(w) | CheckOutcome::Fault(w) | CheckOutcome::Unknown(w) => {
                refusal = Some(w.as_str());
            }
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
            .bind(CHECK_LOCK_CLASS)
            .bind(agent_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO model_check (first_record, tuple_id, agent_id, person_id, asked_at, \
             exit_code, kind, file_type, files, artifact, mismatch, declared, found, path, \
             reason, refusal) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
             ON CONFLICT (first_record) DO NOTHING",
        )
        .bind(first_record)
        .bind(tuple_id)
        .bind(agent_id)
        .bind(person_id)
        .bind(asked_at)
        .bind(exit_code)
        .bind(outcome.kind())
        .bind(file_type)
        .bind(files)
        .bind(artifact)
        .bind(mismatch)
        .bind(declared)
        .bind(found)
        .bind(path)
        .bind(reason)
        .bind(refusal)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.unkept_checks.lock().unwrap().remove(tuple_id);
        Ok(())
    }

    /// **A check answered and its row given up**: until a later one is kept,
    /// no older row of the tuple is drawn as its check.
    pub(crate) fn check_not_kept(&self, tuple_id: &str) {
        self.unkept_checks
            .lock()
            .unwrap()
            .insert(tuple_id.to_owned());
    }

    /// Whether the tuple's latest answered check has no row.
    pub fn check_unkept(&self, tuple_id: &str) -> bool {
        self.unkept_checks.lock().unwrap().contains(tuple_id)
    }

    /// **The tuple's latest check**, which stands (Spec 6.2, step 4).
    pub async fn latest_model_check(&self, tuple_id: &str) -> anyhow::Result<Option<ModelCheck>> {
        let Some(r) = sqlx::query(
            "SELECT * FROM model_check WHERE tuple_id = $1 \
             ORDER BY answered_at DESC, first_record DESC LIMIT 1",
        )
        .bind(tuple_id)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let kind: String = r.try_get("kind")?;
        let text = |name: &str| -> anyhow::Result<String> {
            r.try_get::<Option<String>, _>(name)?
                .ok_or_else(|| anyhow::anyhow!("a {kind} check holds no {name}"))
        };
        let outcome = match kind.as_str() {
            "model_checked" => CheckOutcome::Checked {
                file_type: FileType::parse(&text("file_type")?)
                    .ok_or_else(|| anyhow::anyhow!("a check's file type is not of the list"))?,
                files: r.try_get::<Option<i64>, _>("files")?.unwrap_or_default(),
                artifact: text("artifact")?,
            },
            "model_mismatch" => CheckOutcome::Mismatch {
                check: text("mismatch")?,
                declared: text("declared")?,
                found: text("found")?,
                path: text("path")?,
            },
            "model_unread" => CheckOutcome::Unread {
                path: text("path")?,
                reason: text("reason")?,
            },
            "refused" => CheckOutcome::Refused(text("refusal")?),
            "fault" => CheckOutcome::Fault(text("refusal")?),
            "unknown" => CheckOutcome::Unknown(text("refusal")?),
            other => anyhow::bail!("a check of kind {other:?}"),
        };
        Ok(Some(ModelCheck {
            first_record: r.try_get("first_record")?,
            tuple_id: r.try_get("tuple_id")?,
            person_id: r.try_get("person_id")?,
            asked_at: r.try_get("asked_at")?,
            answered_at: r.try_get("answered_at")?,
            exit_code: r.try_get("exit_code")?,
            outcome,
        }))
    }

    /// **Whether this server has loaded the agent before** (migration
    /// `0066`): a load made at the appliance alone records no first load.
    pub async fn loaded_before(&self, agent: &AgentId) -> anyhow::Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT first_loaded_at IS NOT NULL FROM agent WHERE agent_id = $1")
                .bind(agent.as_str())
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or(false),
        )
    }

    /// **Whether a person's `load` of the agent is held for its check**
    /// (Spec 6.2): its tuple is the one its latest confirmed setup wrote,
    /// and the load is held where that tuple's latest check is not
    /// `model_checked` at exit 0. Not held where the agent's row records a
    /// load (rule B: no deployment that ran before this act is stopped), and
    /// not where it has no confirmed tuple, registered by the host's
    /// commands. One statement, so the facts are of one snapshot.
    pub async fn load_held(&self, agent_id: &str) -> anyhow::Result<Option<LoadHeld>> {
        let mut conn = self.pool.acquire().await?;
        Self::load_held_on(&mut conn, agent_id).await
    }

    /// **No check of the agent is written while the caller's transaction
    /// stands** (Spec 6.2): the held `load` takes this before it reads the
    /// check, so what it read still stands when its frame is placed. Shared,
    /// so one load does not wait for another.
    pub(crate) async fn hold_checks_on(
        conn: &mut sqlx::PgConnection,
        agent_id: &str,
    ) -> anyhow::Result<()> {
        sqlx::query("SELECT pg_advisory_xact_lock_shared($1, hashtext($2))")
            .bind(CHECK_LOCK_CLASS)
            .bind(agent_id)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }

    /// The same read on a connection the caller holds: the held ask's, under
    /// the identity exclusion it reads the grants under.
    pub(crate) async fn load_held_on(
        conn: &mut sqlx::PgConnection,
        agent_id: &str,
    ) -> anyhow::Result<Option<LoadHeld>> {
        let held = sqlx::query(
            "SELECT t.tuple_id, t.setup_id FROM agent a \
             JOIN agent_setup s ON s.agent_id = a.agent_id \
             JOIN deployment_tuple t ON t.setup_id = s.setup_id \
             WHERE a.agent_id = $1 AND a.first_loaded_at IS NULL \
             AND NOT EXISTS ( \
               SELECT 1 FROM ( \
                 SELECT kind, exit_code FROM model_check c WHERE c.tuple_id = t.tuple_id \
                 ORDER BY c.answered_at DESC, c.first_record DESC LIMIT 1 \
               ) latest WHERE latest.kind = 'model_checked' AND latest.exit_code = 0 \
             ) \
             AND t.confirmed_at = ( \
               SELECT max(t2.confirmed_at) FROM agent_setup s2 \
               JOIN deployment_tuple t2 ON t2.setup_id = s2.setup_id \
               WHERE s2.agent_id = a.agent_id \
             ) \
             ORDER BY t.tuple_id DESC LIMIT 1",
        )
        .bind(agent_id)
        .fetch_optional(&mut *conn)
        .await?;
        Ok(match held {
            Some(r) => Some(LoadHeld {
                tuple_id: r.try_get("tuple_id")?,
                setup_id: r.try_get("setup_id")?,
            }),
            None => None,
        })
    }

    /// **The agent's tuple**, the one its latest confirmed setup wrote, with
    /// that setup, where it has one.
    pub async fn agent_tuple(&self, agent_id: &str) -> anyhow::Result<Option<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT t.tuple_id, t.setup_id FROM agent_setup s \
             JOIN deployment_tuple t ON t.setup_id = s.setup_id \
             WHERE s.agent_id = $1 ORDER BY t.confirmed_at DESC, t.tuple_id DESC LIMIT 1",
        )
        .bind(agent_id)
        .fetch_optional(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod words_tests {
    use super::*;

    /// **Each of the contract's twelve reasons is said in plain words**,
    /// none twice, and a word outside the list is said as it came, marked;
    /// a mismatch's found value is said as the contract writes it.
    ///
    /// Perturbations (measured 2026-12-11): drop `ambiguous` from the list,
    /// and its word is said as outside it; change one meaning in the list,
    /// and its pinned meaning is missing; label every value that is not
    /// digits as the safetensors dtypes, and `hello!` is labelled.
    #[test]
    fn each_reason_and_found_value_is_said_as_the_contract_writes_it() {
        let words = [
            (
                "off-mount",
                "the artifact's path is relative, holds . or .., or lies off both models roots",
            ),
            (
                "custody",
                "a directory above the root is not root's or is writable by its group or others, a file has a second hard link, or a file or directory of the artifact is one the agent's account owns or can write, or carries an access ACL",
            ),
            (
                "unresolved",
                "a path does not resolve, a file is named with a trailing slash, or a split lacks a shard",
            ),
            ("not-regular", "a file is not a regular file"),
            (
                "off-root",
                "a path leads off the root: an escape, a crossed mount, or an absolute or magic link",
            ),
            (
                "loop",
                "a link loops, or a directory of the walk is one already open on its path",
            ),
            (
                "unreadable",
                "a file resolved and could not be opened or read",
            ),
            (
                "changed",
                "an entry was added, removed or renamed in a directory of the walk between its two listings, or a file ended before the size it had at its open or held a byte past it",
            ),
            (
                "replaced",
                "a path no longer names the object the check opened",
            ),
            ("header-bound", "a header runs past 100,000,000 bytes"),
            (
                "header-unparsed",
                "a header does not parse, a split's later shard is of the other format, or a safetensors dtype is out of its shape or one shard names more than 16 of them",
            ),
            (
                "ambiguous",
                "a directory's top level holds no container, or several that are not one split",
            ),
        ];
        // **Each meaning pinned as the contract writes it** (CodeRabbit on
        // #420), not read back from the list under test.
        for (word, meaning) in words {
            assert_eq!(reason_said(word), Some(meaning), "{word}");
        }
        let mut seen: Vec<&str> = REASONS.iter().map(|(w, _)| *w).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 12);
        assert_eq!(reason_said("gone"), None);
        assert_eq!(
            mismatch_words("file-type", "bf16", "1"),
            (
                "bf16".into(),
                "1, a GGUF's general.file_type or a safetensors dtype of that name".into()
            )
        );
        assert_eq!(
            mismatch_words("file-type", "bf16", "BF16,F32"),
            ("bf16".into(), "BF16,F32, the safetensors dtypes".into())
        );
        for odd in ["hello!", "bf16", "BF16,", "F8_E4M3_AND_MORE_X"] {
            assert_eq!(
                mismatch_words("file-type", "bf16", odd),
                ("bf16".into(), odd.into()),
                "{odd}"
            );
        }
        assert!(
            mismatch_words("file-type", "bf16", "absent")
                .1
                .starts_with("absent: ")
        );
        assert_eq!(
            mismatch_words("base-sha256", "1", "2"),
            ("1 digests".into(), "2 files".into())
        );
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        assert_eq!(
            mismatch_words("base-sha256", &a, &b),
            (a.clone(), b.clone())
        );
    }
}
