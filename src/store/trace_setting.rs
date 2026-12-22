//! **The trace's two settings for each agent** (Spec 7.11, migration
//! `0081`): the operator's values, which the server asks of the agent's
//! service as `trace_full`, and what the service last answered, kept beside
//! them with the last ask's outcome. The listener writes the asks and their
//! outcomes; a person's change is [`change`], in the admin writes' order.

use chrono::{DateTime, Utc};
use sqlx::Row;

use super::{AgentId, Store};
use crate::link::admin_service::{BUFFER_FLOOR, OnFull, TraceFull};

/// One agent's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceSetting {
    pub agent_id: String,
    /// The operator's values, each none where no person set it.
    pub on_full: Option<OnFull>,
    pub buffer: Option<u64>,
    /// Moved by each change a person writes; 0 before the first.
    pub version: i64,
    pub set_by: Option<String>,
    pub set_at: Option<DateTime<Utc>>,
    pub asked_at: Option<DateTime<Utc>>,
    /// The service's last answer and when it came.
    pub answered: Option<(TraceFull, DateTime<Utc>)>,
    pub outcome: Option<Outcome>,
}

/// **The last ask's outcome**, naming the ask's first record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Answered {
        record: String,
        at: DateTime<Utc>,
    },
    Refused {
        record: String,
        word: String,
        ceiling: Option<u64>,
        at: DateTime<Utc>,
    },
    /// No answer came: the connection was lost, or admin-con's bound
    /// passed, or it answered a fault.
    Unconfirmed {
        record: String,
        at: DateTime<Utc>,
    },
}

impl TraceSetting {
    /// **What the server asks** (Spec 7.11): the store's `on_full` and
    /// `buffer` where each is set; a size a person cleared asked as the
    /// ceiling last answered, since the service keeps the size it was last
    /// given; and neither member, a read, where nothing is set.
    pub fn ask(&self) -> (Option<OnFull>, Option<u64>) {
        let buffer = self.buffer.or_else(|| {
            (self.version > 0)
                .then(|| self.answered.map(|(answer, _)| answer.ceiling))
                .flatten()
        });
        (self.on_full, buffer)
    }
}

/// **A person's size, judged before any record** (Spec 7.11): an integer
/// from the floor to the ceiling last answered, and refused while no
/// ceiling has been answered, since the service names its ceiling only in
/// an answer.
pub fn judge_buffer(buffer: u64, answered: Option<&TraceFull>) -> Result<(), String> {
    let Some(answer) = answered else {
        return Err(
            "the agent's service has not yet named its ceiling, so no size can be judged".into(),
        );
    };
    if (BUFFER_FLOOR..=answer.ceiling).contains(&buffer) {
        Ok(())
    } else {
        Err(format!(
            "the size must be from {BUFFER_FLOOR} to the service's ceiling, {}",
            answer.ceiling
        ))
    }
}

/// What a person's change came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// The session or the `operator` grant ended before the write.
    AuthorityGone,
    /// The row moved past the version the page read.
    Stale,
}

fn on_full_of(text: Option<String>) -> anyhow::Result<Option<OnFull>> {
    text.map(|t| OnFull::parse(&t).ok_or_else(|| anyhow::anyhow!("an on_full of {t:?}")))
        .transpose()
}

fn size(value: Option<i64>) -> anyhow::Result<Option<u64>> {
    value
        .map(|v| u64::try_from(v).map_err(|_| anyhow::anyhow!("a size of {v}")))
        .transpose()
}

fn size_in(value: u64) -> anyhow::Result<i64> {
    i64::try_from(value).map_err(|_| anyhow::anyhow!("a size of {value} the store cannot hold"))
}

fn row_of(row: &sqlx::postgres::PgRow) -> anyhow::Result<TraceSetting> {
    let answered = match (
        on_full_of(row.try_get("answered_on_full")?)?,
        size(row.try_get("answered_buffer")?)?,
        size(row.try_get("answered_ceiling")?)?,
        row.try_get::<Option<DateTime<Utc>>, _>("answered_at")?,
    ) {
        (Some(on_full), Some(buffer), Some(ceiling), Some(at)) => Some((
            TraceFull {
                on_full,
                buffer,
                ceiling,
            },
            at,
        )),
        _ => None,
    };
    let record: Option<String> = row.try_get("outcome_record")?;
    let at: Option<DateTime<Utc>> = row.try_get("outcome_at")?;
    let outcome = match (
        row.try_get::<Option<String>, _>("outcome")?.as_deref(),
        record,
        at,
    ) {
        (Some("answered"), Some(record), Some(at)) => Some(Outcome::Answered { record, at }),
        (Some("refused"), Some(record), Some(at)) => Some(Outcome::Refused {
            record,
            word: row.try_get("refused_word")?,
            ceiling: size(row.try_get("refused_ceiling")?)?,
            at,
        }),
        (Some("unconfirmed"), Some(record), Some(at)) => Some(Outcome::Unconfirmed { record, at }),
        _ => None,
    };
    Ok(TraceSetting {
        agent_id: row.try_get("agent_id")?,
        on_full: on_full_of(row.try_get("on_full")?)?,
        buffer: size(row.try_get("buffer")?)?,
        version: row.try_get("version")?,
        set_by: row.try_get("set_by")?,
        set_at: row.try_get("set_at")?,
        asked_at: row.try_get("asked_at")?,
        answered,
        outcome,
    })
}

impl Store {
    /// **The agent's row**, none before its first ask or change.
    pub async fn trace_setting(&self, agent: &AgentId) -> anyhow::Result<Option<TraceSetting>> {
        let row = sqlx::query(
            "SELECT agent_id, on_full, buffer, version, set_by, set_at, asked_at, \
             answered_on_full, answered_buffer, answered_ceiling, answered_at, outcome, \
             outcome_record, outcome_at, refused_word, refused_ceiling \
             FROM trace_setting WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_of).transpose()
    }

    /// **An ask made**, by its first record, the row made where it is the
    /// agent's first: written before the frame is sent (Spec 7.11), so no
    /// landing of the ask meets a row that does not yet name it.
    pub async fn trace_asked(&self, agent: &AgentId, record: &str) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO trace_setting (agent_id, asked_record, asked_at) \
             VALUES ($1, $2, clock_timestamp()) \
             ON CONFLICT (agent_id) DO UPDATE \
             SET asked_record = EXCLUDED.asked_record, asked_at = EXCLUDED.asked_at",
        )
        .bind(agent.as_str())
        .bind(record)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **The service's answer to the ask `record`**, kept as what stands.
    /// **The values land whatever ask they answer**: the server sends its
    /// asks of an agent one at a time in the order written, and admin-con
    /// carries the service's answers in the order received, so they come
    /// in the order the service applied them; only admin-con's own faults
    /// (`busy`, `not_started`) come out of that order, and they carry no
    /// values. **The outcome lands only where `record` is still the row's
    /// last ask**, so an older ask's answer never writes over a later ask's
    /// outcome (Spec 7.11).
    pub async fn trace_answered(
        &self,
        agent: &AgentId,
        record: &str,
        answer: &TraceFull,
    ) -> anyhow::Result<()> {
        #[cfg(test)]
        if FAIL_TRACE_ANSWERED.with(|f| f.replace(false)) {
            anyhow::bail!("a test fault refused the answer's landing");
        }
        sqlx::query(
            "UPDATE trace_setting SET answered_on_full = $2, answered_buffer = $3, \
             answered_ceiling = $4, answered_at = clock_timestamp(), \
             outcome = CASE WHEN asked_record = $5 THEN 'answered' ELSE outcome END, \
             outcome_record = CASE WHEN asked_record = $5 THEN asked_record \
             ELSE outcome_record END, \
             outcome_at = CASE WHEN asked_record = $5 THEN clock_timestamp() \
             ELSE outcome_at END, \
             refused_word = CASE WHEN asked_record = $5 THEN NULL ELSE refused_word END, \
             refused_ceiling = CASE WHEN asked_record = $5 THEN NULL \
             ELSE refused_ceiling END \
             WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .bind(answer.on_full.as_str())
        .bind(size_in(answer.buffer)?)
        .bind(size_in(answer.ceiling)?)
        .bind(record)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **The service's refusal of the ask `record`**: its word and the
    /// ceiling it named, the last answer kept beside it, written only where
    /// `record` is still the row's last ask.
    pub async fn trace_refused(
        &self,
        agent: &AgentId,
        record: &str,
        word: &str,
        ceiling: Option<u64>,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE trace_setting SET outcome = 'refused', outcome_record = asked_record, \
             outcome_at = clock_timestamp(), refused_word = $3, refused_ceiling = $4 \
             WHERE agent_id = $1 AND asked_record = $2",
        )
        .bind(agent.as_str())
        .bind(record)
        .bind(word)
        .bind(ceiling.map(size_in).transpose()?)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **admin-con's fault for the ask `record`**, written not confirmed
    /// as it lands at the door, only where `record` is still the row's last
    /// ask: a fault comes at once (`busy` past four waiting), ahead of the
    /// answers to the asks before it, and those land after it on the values
    /// alone.
    pub async fn trace_faulted(&self, agent: &AgentId, record: &str) -> anyhow::Result<()> {
        sqlx::query(
            "UPDATE trace_setting SET outcome = 'unconfirmed', outcome_record = asked_record, \
             outcome_at = clock_timestamp(), refused_word = NULL, refused_ceiling = NULL \
             WHERE agent_id = $1 AND asked_record = $2",
        )
        .bind(agent.as_str())
        .bind(record)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// **The ask `record` not confirmed**, where it is still the agent's
    /// last ask and no outcome of it landed: a later ask's outcome, or this
    /// one's answer landing first, is never overwritten. True where it
    /// was written.
    pub async fn trace_unconfirmed(&self, agent: &AgentId, record: &str) -> anyhow::Result<bool> {
        let done = sqlx::query(
            "UPDATE trace_setting SET outcome = 'unconfirmed', outcome_record = $2, \
             outcome_at = clock_timestamp(), refused_word = NULL, refused_ceiling = NULL \
             WHERE agent_id = $1 AND asked_record = $2 \
             AND outcome_record IS DISTINCT FROM $2",
        )
        .bind(agent.as_str())
        .bind(record)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}

/// **A person's change of the two settings** (Spec 7.11, 2.13), its first
/// record `first` written already by the caller: under the identity
/// exclusion held shared, the session and the `operator` grant on the agent
/// checked again, then the row moved from the version the page read, and
/// the outcome committed with it. The server's ask follows, the caller's.
#[allow(clippy::too_many_arguments)]
pub async fn change(
    store: &Store,
    session_id: i64,
    person: &str,
    agent: &AgentId,
    on_full: Option<OnFull>,
    buffer: Option<u64>,
    version: i64,
    first: &str,
) -> anyhow::Result<Changed> {
    let mut tx = super::access::shared_hold(store).await?;
    let operator: bool = if super::identity::session_stands(&mut tx, session_id, person).await? {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
             AND role = 'operator' AND revoked_at IS NULL)",
        )
        .bind(person)
        .bind(agent.as_str())
        .fetch_one(&mut *tx)
        .await?
    } else {
        false
    };
    if !operator {
        tx.rollback().await?;
        return Ok(Changed::AuthorityGone);
    }
    // **A first change makes the row or moves one an ask made**, at
    // version 0 alone; a later one moves the version it read.
    let sql = if version == 0 {
        "INSERT INTO trace_setting (agent_id, on_full, buffer, version, set_by, set_at, set_record) \
         VALUES ($1, $2, $3, 1, $4, clock_timestamp(), $5) \
         ON CONFLICT (agent_id) DO UPDATE SET on_full = EXCLUDED.on_full, \
         buffer = EXCLUDED.buffer, version = trace_setting.version + 1, \
         set_by = EXCLUDED.set_by, set_at = EXCLUDED.set_at, set_record = EXCLUDED.set_record \
         WHERE trace_setting.version = $6"
    } else {
        "UPDATE trace_setting SET on_full = $2, buffer = $3, version = version + 1, \
         set_by = $4, set_at = clock_timestamp(), set_record = $5 \
         WHERE agent_id = $1 AND version = $6"
    };
    let moved = sqlx::query(sql)
        .bind(agent.as_str())
        .bind(on_full.map(OnFull::as_str))
        .bind(buffer.map(size_in).transpose()?)
        .bind(person)
        .bind(first)
        .bind(version)
        .execute(&mut *tx)
        .await?;
    if moved.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok(Changed::Stale);
    }
    super::commit::commit_with_outcome(tx, "trace setting change", store, first).await?;
    Ok(Changed::Done)
}

#[cfg(test)]
thread_local! {
    /// **A test's fault at the next answer's landing**, taken once, on the
    /// test's thread, where the listener's connection runs.
    pub(crate) static FAIL_TRACE_ANSWERED: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}
