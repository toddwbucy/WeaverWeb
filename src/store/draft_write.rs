//! **Who last wrote a draft's file, where the server knows it** (Spec
//! 6.3; the Planner's note of 2026-12-12 on plan B, addition 1): a file of
//! an agent's draft pair, by its path and the SHA-256 of the bytes it holds
//! now, matched against what the server recorded writing there. A person's
//! save through the draft page (`draft_write`, migration `0071`) and a
//! column turn's files (`claude_turn_end.files`, migration `0052`) each
//! name the bytes they left; the later of the two that names these bytes
//! wrote them, a person's save made while the turn's run ran being the
//! person's, since a run's end lists every file changed while it ran. Where neither does, the file changed outside Weaver Web.
//! The record is the server's own, never a session's word.

use chrono::{DateTime, Utc};
use sqlx::Row;

use super::{AgentId, Store};

/// **Who left the bytes a file holds**, as the server recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastWriter {
    /// A person's save through the draft page: their name and when.
    Person { name: String, at: DateTime<Utc> },
    /// A turn of Claude Code's column: the turn's number in the agent's
    /// conversation and when it ended.
    Turn { sequence: i32, at: DateTime<Utc> },
    /// No record names these bytes, and a turn of the agent's column is
    /// running: its number and when it began (the Planner's round on #440,
    /// 2026-12-12). Its files are listed only at its end.
    Running { sequence: i32, since: DateTime<Utc> },
    /// No record of the server's names these bytes, and no turn runs.
    Outside,
}

impl LastWriter {
    /// When the writer left the bytes, none where it is unknown.
    fn at(&self) -> Option<DateTime<Utc>> {
        match self {
            LastWriter::Person { at, .. } | LastWriter::Turn { at, .. } => Some(*at),
            LastWriter::Running { since, .. } => Some(*since),
            LastWriter::Outside => None,
        }
    }
}

impl Store {
    /// **Who last wrote `path` in the agent's folder, holding `sha256`**:
    /// the later of the person's save and the column turn that each left
    /// these bytes; where neither did, the column's turn still running,
    /// else [`LastWriter::Outside`].
    pub async fn draft_last_writer(
        &self,
        agent: &AgentId,
        path: &str,
        sha256: &str,
    ) -> anyhow::Result<LastWriter> {
        let person = sqlx::query(
            "SELECT p.name, d.written_at FROM draft_write d \
             JOIN person p ON p.person_id = d.person_id \
             WHERE d.agent_id = $1 AND d.path = $2 AND d.sha256 = $3 \
             ORDER BY d.written_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(path)
        .bind(sha256)
        .fetch_optional(&self.pool)
        .await?
        .map(|r| LastWriter::Person {
            name: r.get("name"),
            at: r.get("written_at"),
        });
        let turn = sqlx::query(
            "SELECT t.sequence, t.started_at, e.ended_at FROM claude_turn_end e \
             JOIN claude_turn t ON t.turn_id = e.turn_id \
             JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
             WHERE c.agent_id = $1 \
             AND e.files @> jsonb_build_array(jsonb_build_object('path', $2::text, 'sha256', $3::text)) \
             ORDER BY e.ended_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(path)
        .bind(sha256)
        .fetch_optional(&self.pool)
        .await?
        .map(|r| {
            (
                r.get::<DateTime<Utc>, _>("started_at"),
                LastWriter::Turn {
                    sequence: r.get("sequence"),
                    at: r.get("ended_at"),
                },
            )
        });
        let found = later(person, turn);
        if found != LastWriter::Outside {
            return Ok(found);
        }
        let running = sqlx::query(
            "SELECT t.sequence, t.started_at FROM claude_turn t \
             JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
             WHERE c.agent_id = $1 \
             AND NOT EXISTS (SELECT 1 FROM claude_turn_end e WHERE e.turn_id = t.turn_id) \
             ORDER BY t.sequence DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(|r| LastWriter::Running {
            sequence: r.get("sequence"),
            since: r.get("started_at"),
        });
        Ok(running.unwrap_or(LastWriter::Outside))
    }

    /// **The files people saved at the agent's folder while a run ran**,
    /// each by its path and digest (the Planner's round on #440,
    /// 2026-12-12): a run's files list every file that changed while it
    /// ran, a person's save made meanwhile among them, so these are taken
    /// out before the run is credited with any ([`by_hand_removed`]). From
    /// the send's ask, recorded before the service is dialed, since the
    /// run's own row is written only with the send's outcome; to the
    /// turn's end where it is written, so a later save of the same bytes
    /// takes nothing from the run (the self-check of 2026-12-12). None for
    /// a run the server did not send.
    pub async fn draft_writes_since_run(
        &self,
        agent: &str,
        run: &str,
    ) -> anyhow::Result<Vec<(String, String)>> {
        let rows = sqlx::query(
            "SELECT d.path, d.sha256 FROM claude_run r \
             JOIN claude_ask a ON a.ask_id = r.ask_id \
             LEFT JOIN claude_turn t ON t.run_id = r.run_id \
             LEFT JOIN claude_turn_end e ON e.turn_id = t.turn_id \
             JOIN draft_write d ON d.agent_id::text = $1 AND d.written_at >= a.asked_at \
             AND (e.ended_at IS NULL OR d.written_at <= e.ended_at) \
             WHERE r.run_id = $2",
        )
        .bind(agent)
        .bind(run)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.get("path"), r.get("sha256")))
            .collect())
    }
}

/// **A run's files less those a person saved while it ran**: each file
/// whose path and digest a save since the run's send recorded, so the run
/// is never credited with a person's bytes, in an object's provenance or
/// in the tests after its turn.
pub fn by_hand_removed(
    files: Vec<crate::claude::asks::Written>,
    by_hand: &[(String, String)],
) -> Vec<crate::claude::asks::Written> {
    files
        .into_iter()
        .filter(|f| {
            !by_hand.iter().any(|(path, sha256)| {
                *path == f.path && f.sha256.as_deref() == Some(sha256.as_str())
            })
        })
        .collect()
}

/// **The writer that left the bytes**: the turn only where its run began
/// after the person's save, since a run's end lists every file that
/// changed while it ran, a person's save made during it among them (the
/// self-check of 2026-12-12); else the person's, and
/// [`LastWriter::Outside`] where neither left them. `turn` carries the
/// turn's start beside it.
pub fn later(person: Option<LastWriter>, turn: Option<(DateTime<Utc>, LastWriter)>) -> LastWriter {
    match (person, turn) {
        (Some(person), Some((started, turn))) if person.at() < Some(started) => turn,
        (Some(person), _) => person,
        (None, Some((_, turn))) => turn,
        (None, None) => LastWriter::Outside,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The later writer is named**: the turn only where its run began
    /// after the person's save; a save made while the run ran is the
    /// person's, as is a save at its start.
    #[test]
    fn the_later_writer_is_named() {
        let at = |s| DateTime::from_timestamp(s, 0).unwrap();
        let person = |s| LastWriter::Person {
            name: "ada".into(),
            at: at(s),
        };
        let turn = |s| LastWriter::Turn {
            sequence: 2,
            at: at(s),
        };
        let ran = |from, to| Some((at(from), turn(to)));
        assert_eq!(later(Some(person(10)), ran(15, 20)), turn(20));
        assert_eq!(
            later(Some(person(17)), ran(15, 20)),
            person(17),
            "during the run"
        );
        assert_eq!(
            later(Some(person(15)), ran(15, 20)),
            person(15),
            "at its start"
        );
        assert_eq!(later(Some(person(30)), ran(15, 20)), person(30));
        assert_eq!(later(None, ran(15, 20)), turn(20));
        assert_eq!(later(Some(person(10)), None), person(10));
        assert_eq!(later(None, None), LastWriter::Outside);
    }
}
