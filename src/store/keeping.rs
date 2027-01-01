//! **What an agent keeps, as it last said** (Spec 7.13, migration `0098`): how
//! many of its newest save points, the marks, and the list of them. The page
//! and the choice of a pack read this row, and an answer of the agent's admin
//! writes it, at the door, whoever asked. Beside each ask's first record
//! stands what was asked.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::types::Json;

use crate::link::admin_service::{KeepAsk, SavePointMark};
use crate::link::keeping::Said;
use crate::store::{AgentId, Store};

/// One save point of the agent's list, as it last gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub sha256: String,
    pub name: String,
    pub taken: DateTime<Utc>,
    /// Whether a load can restore it.
    pub loadable: bool,
}

/// **The agent's row.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRow {
    /// How many of the newest it keeps; none where its root program is from
    /// before the ask.
    pub keep: Option<u32>,
    pub marks: Vec<SavePointMark>,
    /// By their ordinals, the newest last; none where it never gave a list.
    pub points: Option<Vec<Point>>,
    /// Older ones were left out of the list.
    pub cut: bool,
    /// When it last said the number and the marks, and when the list.
    pub said_at: DateTime<Utc>,
    pub listed_at: Option<DateTime<Utc>>,
}

impl KeptRow {
    /// The owners of the marks on a save point.
    pub fn owners<'a>(&'a self, digest: &str) -> impl Iterator<Item = &'a str> {
        let digest = digest.to_owned();
        self.marks
            .iter()
            .filter(move |mark| mark.save_point == digest)
            .map(|mark| mark.owner.as_str())
    }

    /// **Whether the save point stands on the agent**, by its last list: none
    /// where that does not say, since there is no list or it was cut.
    pub fn stands(&self, digest: &str) -> Option<bool> {
        let points = self.points.as_ref()?;
        match points.iter().find(|point| point.sha256 == digest) {
            Some(point) => Some(point.loadable),
            None if self.cut => None,
            None => Some(false),
        }
    }

    /// **Whether the agent lost a save point that it kept at `kept`**: a whole
    /// list that is newer names it no more.
    pub fn lost(&self, digest: &str, kept: Option<DateTime<Utc>>) -> bool {
        let named = |points: &Vec<Point>| points.iter().any(|point| point.sha256 == digest);
        let newer = kept.is_some_and(|kept| self.listed_at.is_some_and(|at| at > kept));
        newer && !self.cut && !self.points.as_ref().is_none_or(named)
    }
}

impl Store {
    /// **What the agent last said that it keeps.**
    pub async fn kept_points(&self, agent: &AgentId) -> anyhow::Result<Option<KeptRow>> {
        let row = sqlx::query(
            "SELECT keep, marks, points, cut, said_at, listed_at FROM trace.kept_points \
             WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| KeptRow {
            keep: row.get::<Option<i32>, _>("keep").map(|n| n as u32),
            marks: row.get::<Json<_>, _>("marks").0,
            points: row
                .get::<Option<Json<_>>, _>("points")
                .map(|points| points.0),
            cut: row.get("cut"),
            said_at: row.get("said_at"),
            listed_at: row.get("listed_at"),
        }))
    }

    /// **An answer of the agent's admin**, as its connection reads them, one
    /// after the other. A state after an ask leaves the list as it was.
    pub async fn points_said(&self, agent: &AgentId, said: &Said) -> anyhow::Result<()> {
        match said {
            Said::Kept(keeps) => {
                sqlx::query(
                    "INSERT INTO trace.kept_points (agent_id, keep, marks) VALUES ($1, $2, $3) \
                     ON CONFLICT (agent_id) DO UPDATE SET keep = $2, marks = $3, \
                     said_at = clock_timestamp()",
                )
                .bind(agent.as_str())
                .bind(i32::try_from(keeps.keep)?)
                .bind(Json(&keeps.marks))
                .execute(&self.pool)
                .await?;
            }
            Said::Listed(listed) => {
                let points: Vec<Point> = listed
                    .lines
                    .iter()
                    .map(|line| Point {
                        sha256: line.sha256.clone(),
                        name: line.name.clone(),
                        taken: line.taken,
                        loadable: line.loadable.is_ok(),
                    })
                    .collect();
                // **A list that was cut says nothing of the marks on what it
                // leaves out**, so those stay as they were said before.
                let mark = |save_point: &str, owner: &String| SavePointMark {
                    save_point: save_point.to_owned(),
                    owner: owner.clone(),
                };
                let mut marks: Vec<SavePointMark> = Vec::new();
                for line in &listed.lines {
                    for owner in line.marks.iter().flatten() {
                        let mark = mark(&line.sha256, owner);
                        if !marks.contains(&mark) {
                            marks.push(mark);
                        }
                    }
                }
                sqlx::query(
                    "INSERT INTO trace.kept_points AS k \
                     (agent_id, keep, marks, points, cut, listed_at) \
                     VALUES ($1, $2, $3, $4, $5, clock_timestamp()) \
                     ON CONFLICT (agent_id) DO UPDATE SET keep = $2, \
                     marks = $3 || CASE WHEN $5 THEN (SELECT COALESCE(jsonb_agg(m), '[]') \
                       FROM jsonb_array_elements(k.marks) AS m WHERE NOT EXISTS (SELECT 1 \
                       FROM jsonb_array_elements($4) AS p WHERE p ->> 'sha256' = m ->> 'save_point')) \
                       ELSE '[]' END, \
                     points = $4, cut = $5, said_at = clock_timestamp(), listed_at = clock_timestamp()",
                )
                .bind(agent.as_str())
                .bind(listed.keep.map(i32::try_from).transpose()?)
                .bind(Json(&marks))
                .bind(Json(&points))
                .bind(listed.cut.is_some())
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    /// **The record beside an ask's first**, before its frame: a person's, or
    /// the server's for a pack.
    pub async fn record_keep(
        &self,
        first: &str,
        agent: &AgentId,
        person_id: Option<&str>,
        asked: &KeepAsk,
    ) -> anyhow::Result<()> {
        let (act, keep, mark) = match asked {
            KeepAsk::Keep(keep) => ("keep", Some(i32::try_from(*keep)?), None),
            KeepAsk::Mark(mark) => ("mark", None, Some(mark)),
            KeepAsk::Unmark(mark) => ("unmark", None, Some(mark)),
        };
        sqlx::query(
            "INSERT INTO keep_ask (first_record, agent_id, person_id, act, keep, save_point, owner) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(first)
        .bind(agent.as_str())
        .bind(person_id)
        .bind(act)
        .bind(keep)
        .bind(mark.map(|m| &m.save_point))
        .bind(mark.map(|m| &m.owner))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The asks of an agent, oldest first: who asked (none for the server),
    /// what, and its values.
    #[cfg(all(test, feature = "passkeys"))]
    #[allow(clippy::type_complexity)]
    pub(crate) async fn keep_asks(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<
        Vec<(
            Option<String>,
            String,
            Option<i32>,
            Option<String>,
            Option<String>,
        )>,
    > {
        Ok(sqlx::query_as(
            "SELECT person_id, act, keep, save_point, owner FROM keep_ask WHERE agent_id = $1 \
             ORDER BY asked_at, first_record",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?)
    }
}
