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
    /// No record of the server's names these bytes.
    Outside,
}

impl LastWriter {
    /// When the writer left the bytes, none where it is unknown.
    fn at(&self) -> Option<DateTime<Utc>> {
        match self {
            LastWriter::Person { at, .. } | LastWriter::Turn { at, .. } => Some(*at),
            LastWriter::Outside => None,
        }
    }
}

impl Store {
    /// **Who last wrote `path` in the agent's folder, holding `sha256`**:
    /// the later of the person's save and the column turn that each left
    /// these bytes, or [`LastWriter::Outside`] where neither did.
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
        Ok(later(person, turn))
    }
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
