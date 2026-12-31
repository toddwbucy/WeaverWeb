//! **What a program sent, by its own numbers** (Spec 2.18; migration
//! `0094`; `docs/project/contract-programs-v1.md`).
//!
//! conforms: web-a-programs-message-goes-once-or-not-at-all
//!
//! **The row is written after the ask's first record and before its frame**,
//! under the lock of the program's own row, where the number, the message
//! under way and the day's count are judged once more. So two asks of one
//! number send one message, and a message whose frame is gone has a row. One
//! whose frame never left gives its number back.
//!
//! **Neither the text nor the reply is here**: a digest and a length of the
//! first, and the second is read from the agent's trace.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, Row};

use crate::store::identity::digest;
use crate::store::programs::Program;
use crate::store::{AgentId, Store};

/// The highest number a program may give, the schema's own bound.
pub const NUMBER_MOST: i64 = 9_007_199_254_740_991;

/// **A message as a program asks for it**, without its text.
#[derive(Debug, Clone)]
pub struct Message {
    pub program: String,
    pub number: i64,
    pub run: String,
    pub text_sha256: String,
    pub text_bytes: i32,
    /// The first record its row was written under, once that was begun.
    written: Arc<Mutex<Option<String>>>,
}

impl Message {
    pub fn new(program: &str, number: i64, run: &str, text: &str) -> Message {
        Message {
            program: program.to_owned(),
            number,
            run: run.to_owned(),
            text_sha256: digest(text),
            text_bytes: i32::try_from(text.len()).unwrap_or(i32::MAX),
            written: Arc::default(),
        }
    }

    /// The first record of the row this ask may have written.
    pub(crate) fn written(&self) -> Option<String> {
        self.written.lock().unwrap().clone()
    }

    fn is(&self, sent: &Sent) -> bool {
        self.number == sent.number && self.run == sent.run && self.text_sha256 == sent.text_sha256
    }
}

/// **What came of a message**, by the schema's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Answered,
    NoReply,
    Stopped,
    Refused,
    NotKnown,
}

impl State {
    pub const ALL: [State; 6] = [
        State::Waiting,
        State::Answered,
        State::NoReply,
        State::Stopped,
        State::Refused,
        State::NotKnown,
    ];

    pub fn word(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Answered => "answered",
            State::NoReply => "no_reply",
            State::Stopped => "stopped",
            State::Refused => "refused",
            State::NotKnown => "not_known",
        }
    }

    /// Whether nothing can come after it.
    pub fn is_end(self) -> bool {
        !matches!(self, State::Waiting | State::NotKnown)
    }
}

/// **What became known of a message.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Came {
    pub state: State,
    pub turn: Option<String>,
    pub why: Option<String>,
    pub cut: Option<String>,
}

impl Came {
    pub fn new(state: State) -> Came {
        Came {
            state,
            turn: None,
            why: None,
            cut: None,
        }
    }
}

/// **A message that stands**, by its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub number: i64,
    pub run: String,
    pub text_sha256: String,
    pub first_record: String,
    pub turn: Option<String>,
    pub state: State,
    pub why: Option<String>,
    /// What cut the reply short: `length` or `capacity`.
    pub cut: Option<String>,
    pub sent_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

fn sent(r: &sqlx::postgres::PgRow) -> anyhow::Result<Sent> {
    let word: String = r.get("state");
    Ok(Sent {
        number: r.get("number"),
        run: r.get("run"),
        text_sha256: r.get("text_sha256"),
        first_record: r.get("first_record"),
        turn: r.get("turn"),
        state: State::ALL
            .into_iter()
            .find(|s| s.word() == word)
            .ok_or_else(|| anyhow::anyhow!("a message stands as {word}, which is no state"))?,
        why: r.get("why"),
        cut: r.get("cut"),
        sent_at: r.get("sent_at"),
        ended_at: r.get("ended_at"),
    })
}

/// **Why a message was not taken**, judged by the program's own rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotTaken {
    /// The very same one stands already, so nothing is sent and it answers
    /// how it stands.
    Stands(Box<Sent>),
    /// The number stands with another run or text.
    NumberUsed,
    /// It was never sent, and a higher one was.
    NumberPassed {
        last: i64,
    },
    OneUnderWay {
        number: i64,
    },
    DayUsed {
        again_at: DateTime<Utc>,
    },
    /// No run is loaded, or its name is not known.
    NotLoaded,
    /// Another run is loaded than the one it was written for.
    AnotherRun {
        run: String,
    },
    /// The run takes messages later: recorded turns are being played to it.
    Later,
    /// The run never takes one.
    TakesNone,
}

impl std::fmt::Display for NotTaken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotTaken::Stands(_) => f.write_str("this very message was taken already"),
            NotTaken::NumberUsed => f.write_str("the number stands with another run or text"),
            NotTaken::NumberPassed { last } => {
                write!(
                    f,
                    "the number was never sent, and {last}, a higher one, was"
                )
            }
            NotTaken::OneUnderWay { number } => {
                write!(f, "message {number} of this program has no end yet")
            }
            NotTaken::NotLoaded => f.write_str("no run is loaded, or its name is not known"),
            NotTaken::AnotherRun { run } => write!(f, "another run is loaded, {run}"),
            NotTaken::Later => f.write_str("the run takes messages later"),
            NotTaken::TakesNone => f.write_str("the run never takes a message"),
            NotTaken::DayUsed { again_at } => write!(
                f,
                "the day's count is used up, and begins again at {}",
                again_at.format("%Y-%m-%d %H:%M UTC")
            ),
        }
    }
}

/// **A program's numbers as they stand.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbers {
    /// The highest number ever sent, 0 at first.
    pub last: i64,
    pub under_way: Option<i64>,
    /// How many it sent this day, in UTC, how many it may, and when the
    /// count begins again.
    pub today: i64,
    pub most: i32,
    pub again_at: DateTime<Utc>,
}

impl Numbers {
    /// What the number alone refuses, or the same message that stands.
    pub fn of_number(&self, message: &Message, stands: Option<&Sent>) -> Result<(), NotTaken> {
        match stands {
            Some(sent) if message.is(sent) => Err(NotTaken::Stands(Box::new(sent.clone()))),
            Some(_) => Err(NotTaken::NumberUsed),
            None if message.number < self.last => Err(NotTaken::NumberPassed { last: self.last }),
            None => Ok(()),
        }
    }

    /// What refuses any new message, whatever its number.
    pub fn of_place(&self) -> Result<(), NotTaken> {
        if let Some(number) = self.under_way {
            return Err(NotTaken::OneUnderWay { number });
        }
        if self.today >= i64::from(self.most) {
            return Err(NotTaken::DayUsed {
                again_at: self.again_at,
            });
        }
        Ok(())
    }
}

const NUMBERS: &str = "SELECT g.day_most, \
     (SELECT coalesce(max(number), 0) FROM program_message m \
       WHERE m.program_id = g.program_id) AS last, \
     (SELECT number FROM program_message m WHERE m.program_id = g.program_id \
       AND m.state = 'waiting') AS under_way, \
     (SELECT count(*) FROM program_message m WHERE m.program_id = g.program_id \
       AND m.sent_at >= date_trunc('day', now(), 'UTC')) AS today, \
     date_trunc('day', now(), 'UTC') + interval '24 hours' AS again_at \
     FROM program g WHERE g.program_id = $1";

async fn numbers_on(conn: &mut PgConnection, program: &str) -> anyhow::Result<Numbers> {
    let r = sqlx::query(NUMBERS).bind(program).fetch_one(conn).await?;
    Ok(Numbers {
        last: r.get("last"),
        under_way: r.get("under_way"),
        today: r.get("today"),
        most: r.get("day_most"),
        again_at: r.get("again_at"),
    })
}

const MESSAGE: &str = "SELECT number, run, text_sha256, first_record, turn, state, why, cut, \
     sent_at, ended_at \
     FROM program_message ";

async fn message_on(
    conn: &mut PgConnection,
    program: &str,
    number: i64,
) -> anyhow::Result<Option<Sent>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{MESSAGE} WHERE program_id = $1 AND number = $2"
    )))
    .bind(program)
    .bind(number)
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(sent).transpose()
}

/// **Whether a program may ask of `agent` now**, read under the ask's own
/// hold: it stands, on that agent, with the key it asked by, and its owner is
/// enabled. The owner's grant is read beside it as any person's is.
pub(crate) async fn program_stands_in(
    conn: &mut PgConnection,
    asks: &AsProgram,
    owner: &str,
    agent: &AgentId,
) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM program g JOIN person p ON p.person_id = g.owner \
         WHERE g.program_id = $1 AND g.key_digest = $2 AND g.owner = $3 AND g.agent_id = $4 \
         AND g.ended_at IS NULL AND p.enabled)",
    )
    .bind(&asks.program)
    .bind(&asks.key_digest)
    .bind(owner)
    .bind(agent.as_str())
    .fetch_one(conn)
    .await?)
}

/// **A program as it asks**: which one, and the digest of the key it gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsProgram {
    pub program: String,
    pub key_digest: String,
}

/// Who sent a turn that may be a message's whose own turn is not known.
pub const EITHER: &str = "a person or a program";

/// How far the clock of a turn may stand from this server's.
const NEAR: chrono::TimeDelta = chrono::TimeDelta::days(1);

/// **What programs said in some runs**, as Weaver Web's record has it.
#[derive(Debug, Default)]
pub struct Spoke {
    turns: HashMap<(String, String), String>,
    /// The run, the text's digest and the time of each message whose turn is
    /// not known yet.
    open: Vec<(String, String, DateTime<Utc>)>,
    /// The run that a talk plays on from, and its last turn that was fed.
    played: Option<(String, String, u64)>,
}

impl Spoke {
    /// **`run` plays on from `source`**: its turns through `through` are that
    /// run's, played to the agent again under the same names, so whoever sent
    /// them there sent them here.
    pub fn played_on(&mut self, run: &str, source: &str, through: u64) {
        self.played = Some((run.to_owned(), source.to_owned(), through));
    }

    /// **Who sent the turn, where it was no person, or may have been none**:
    /// the program and whose it is; or, for a turn with the text of a message
    /// whose own turn is not known yet, that it was one of the two. Such a
    /// message may have gone into a run that Weaver Web had not heard of, so
    /// it is held by the time of both, or by its run where the turn has none.
    pub fn who(
        &self,
        run: &str,
        turn: &str,
        asked: Option<&str>,
        at: Option<DateTime<Utc>>,
    ) -> Option<String> {
        let nth = turn.strip_prefix("t-").and_then(|n| n.parse::<u64>().ok());
        let fed = self
            .played
            .as_ref()
            .filter(|(of, _, through)| of == run && nth.is_some_and(|nth| nth <= *through));
        // It was fed later than it was asked.
        let (run, at) = match fed {
            Some((_, source, _)) => (source.as_str(), None),
            None => (run, at),
        };
        if let Some(said) = self.turns.get(&(run.to_owned(), turn.to_owned())) {
            return Some(said.clone());
        }
        let text = digest(asked?);
        let may = self.open.iter().any(|(of, sent, when)| {
            *sent == text
                && match at {
                    Some(at) => (at - *when).abs() <= NEAR,
                    None => of == run,
                }
        });
        may.then(|| EITHER.to_owned())
    }
}

/// **A talk of programs with an agent**: one run in which one sent at least
/// one message that reached a turn or may yet.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub(crate) struct ProgramTalk {
    pub agent_id: String,
    pub run: String,
    /// Each program and whose it is, as "hero, of Ann".
    pub players: Vec<String>,
    pub messages: i64,
    pub began: DateTime<Utc>,
}

impl Store {
    /// **The latest talks of programs with these agents**, newest first, at
    /// most `limit`, or those of one `run`. A message that was refused began
    /// none.
    pub(crate) async fn talks_of_programs(
        &self,
        agents: &[String],
        run: Option<&str>,
        limit: i64,
    ) -> anyhow::Result<Vec<ProgramTalk>> {
        Ok(sqlx::query_as(
            "SELECT g.agent_id::text, m.run, \
             array_agg(DISTINCT g.name || ', of ' || p.name) AS players, count(*) AS messages, min(m.sent_at) AS began \
             FROM program_message m JOIN program g USING (program_id) \
             JOIN person p ON p.person_id = g.owner \
             WHERE g.agent_id::text = ANY($1) AND m.state <> 'refused' \
             AND ($3::text IS NULL OR m.run = $3) \
             GROUP BY g.agent_id, m.run ORDER BY began DESC, m.run LIMIT $2",
        )
        .bind(agents)
        .bind(limit)
        .bind(run)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **The program a key is of**, ended or not. A key that was renewed is
    /// of none.
    pub async fn program_of_key(&self, key: &str) -> anyhow::Result<Option<(Program, AsProgram)>> {
        let key_digest = digest(key);
        let id: Option<String> =
            sqlx::query_scalar("SELECT program_id FROM program WHERE key_digest = $1")
                .bind(&key_digest)
                .fetch_optional(&self.pool)
                .await?;
        let Some(program) = id else {
            return Ok(None);
        };
        let entry = self.program(&program).await?;
        Ok(entry.map(|entry| {
            let asks = AsProgram {
                program,
                key_digest,
            };
            (entry, asks)
        }))
    }

    /// **The program that asked by that key**, none where its key was renewed
    /// since.
    pub async fn program_with_key(&self, asks: &AsProgram) -> anyhow::Result<Option<Program>> {
        let holds: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM program WHERE program_id = $1 AND key_digest = $2)",
        )
        .bind(&asks.program)
        .bind(&asks.key_digest)
        .fetch_one(&self.pool)
        .await?;
        match holds {
            true => self.program(&asks.program).await,
            false => Ok(None),
        }
    }

    pub async fn program_numbers(&self, program: &str) -> anyhow::Result<Numbers> {
        let mut conn = self.pool.acquire().await?;
        numbers_on(&mut conn, program).await
    }

    /// A message by its number.
    pub async fn program_message(
        &self,
        program: &str,
        number: i64,
    ) -> anyhow::Result<Option<Sent>> {
        let mut conn = self.pool.acquire().await?;
        message_on(&mut conn, program, number).await
    }

    /// **A message's row**, written once its ask's first record stands and
    /// before its frame, or why it is not taken.
    pub(crate) async fn write_program_message(
        &self,
        message: &Message,
        first: &str,
    ) -> anyhow::Result<Result<(), NotTaken>> {
        let mut tx = self.pool.begin().await?;
        // The program's own row orders its messages, and what gives one back.
        sqlx::query("SELECT 1 FROM program WHERE program_id = $1 FOR UPDATE")
            .bind(&message.program)
            .execute(&mut *tx)
            .await?;
        let stands = message_on(&mut tx, &message.program, message.number).await?;
        let numbers = numbers_on(&mut tx, &message.program).await?;
        let judged = numbers.of_number(message, stands.as_ref());
        if let Err(refused) = judged.and_then(|()| numbers.of_place()) {
            return Ok(Err(refused));
        }
        // From here the row may stand, whatever becomes of this answer.
        *message.written.lock().unwrap() = Some(first.to_owned());
        sqlx::query(
            "INSERT INTO program_message (program_id, number, run, text_sha256, text_bytes, \
             first_record) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&message.program)
        .bind(message.number)
        .bind(&message.run)
        .bind(&message.text_sha256)
        .bind(message.text_bytes)
        .bind(first)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(()))
    }

    /// **A message whose frame never left gives its number back.** By its
    /// first record, so another ask's row of that number is not touched, and
    /// behind the program's own row, so a write still on its way is waited
    /// for.
    pub(crate) async fn forget_program_message(
        &self,
        program: &str,
        first: &str,
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM program WHERE program_id = $1 FOR UPDATE")
            .bind(program)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM program_message WHERE program_id = $1 AND first_record = $2")
            .bind(program)
            .bind(first)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// **What came of a message**, over a state that can still change and
    /// never over an end. Answers whether it was written.
    pub(crate) async fn end_program_message(
        &self,
        first: &str,
        came: &Came,
    ) -> anyhow::Result<bool> {
        let Came {
            state,
            turn,
            why,
            cut,
        } = came;
        let done = sqlx::query(
            "UPDATE program_message SET state = $2, turn = coalesce($3, turn), \
             why = left($4, 1024), cut = $6, \
             ended_at = CASE WHEN $5 THEN clock_timestamp() END \
             WHERE first_record = $1 AND state IN ('waiting', 'not_known')",
        )
        .bind(first)
        .bind(state.word())
        .bind(turn)
        // A character that the store does not hold loses no end.
        .bind(
            why.as_deref()
                .map(|why| why.replace('\0', " "))
                .filter(|why| !why.is_empty()),
        )
        .bind(state.is_end())
        .bind(cut)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// **The messages that are under way**: agent, program and number.
    pub(crate) async fn waiting_messages(&self) -> anyhow::Result<Vec<(String, String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT g.agent_id, m.program_id, m.number FROM program_message m \
             JOIN program g USING (program_id) WHERE m.state = 'waiting'",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// **A message whose turn was found and is not over**: it has the turn,
    /// and is under way again, unless another of its program is by now.
    pub(crate) async fn program_message_runs(
        &self,
        program: &str,
        first: &str,
        turn: &str,
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM program WHERE program_id = $1 FOR UPDATE")
            .bind(program)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE program_message m SET turn = $2, \
             state = CASE WHEN w.other THEN m.state ELSE 'waiting' END, \
             why = CASE WHEN w.other THEN m.why END \
             FROM (SELECT EXISTS (SELECT 1 FROM program_message o WHERE o.program_id = $3 \
               AND o.state = 'waiting' AND o.first_record <> $1) AS other) w \
             WHERE m.first_record = $1 AND m.state IN ('waiting', 'not_known')",
        )
        .bind(first)
        .bind(turn)
        .bind(program)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// **The turns of a run that programs' messages have**, but for the one
    /// under `first`.
    pub(crate) async fn turns_of_programs(
        &self,
        agent: &AgentId,
        run: &str,
        first: &str,
    ) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT m.turn FROM program_message m JOIN program g USING (program_id) \
             WHERE g.agent_id = $1 AND m.run = $2 AND m.turn IS NOT NULL AND m.first_record <> $3",
        )
        .bind(agent.as_str())
        .bind(run)
        .bind(first)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **Whether anyone else asked the agent for a turn that may have begun
    /// between `since` and `until`**, by the record. An agent takes one turn
    /// after another, so an ask is over that had its answer before, that went
    /// before one that had its answer before, or that came before the run
    /// `began`. One of a program whose turn is known is that turn. **An ask's
    /// frame goes within `leaves` of its record**, so of two that stand closer
    /// the record does not say which one went first.
    pub(crate) async fn another_asked_a_turn(
        &self,
        agent: &AgentId,
        first: &str,
        began: Option<DateTime<Utc>>,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
        leaves: std::time::Duration,
    ) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM audit a WHERE a.target_kind = 'agent' \
             AND a.target_id = $1 AND a.action = 'turn' AND a.answers IS NULL \
             AND a.refusal IS NULL AND a.audit_id <> $2 AND a.at <= $4 \
             AND ($5::timestamptz IS NULL OR a.at >= $5) \
             AND NOT EXISTS (SELECT 1 FROM audit o WHERE o.answers = a.audit_id AND o.at < $3) \
             AND NOT EXISTS (SELECT 1 FROM audit b JOIN audit o ON o.answers = b.audit_id \
               WHERE b.target_kind = 'agent' AND b.target_id = $1 AND b.action = 'turn' \
               AND b.at > a.at + $6 * interval '1 second' AND o.outcome = 'ok' AND o.at < $3) \
             AND NOT EXISTS (SELECT 1 FROM program_message m \
               WHERE m.first_record = a.audit_id AND m.turn IS NOT NULL))",
        )
        .bind(agent.as_str())
        .bind(first)
        .bind(since)
        .bind(until)
        .bind(began)
        .bind(leaves.as_secs_f64())
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Which program sent the turn**: its identity, its name and the
    /// message's number.
    pub async fn program_of_turn(
        &self,
        agent: &AgentId,
        run: &str,
        turn: &str,
    ) -> anyhow::Result<Option<(String, String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT g.program_id, g.name, m.number FROM program_message m \
             JOIN program g USING (program_id) \
             WHERE g.agent_id = $1 AND m.run = $2 AND m.turn = $3 \
             ORDER BY m.sent_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(run)
        .bind(turn)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// **Which of the turns of those runs programs sent**, for the pages that
    /// say who spoke (Spec 2.18).
    pub async fn spoke_in(&self, agent: &AgentId, runs: &[String]) -> anyhow::Result<Spoke> {
        let turns: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT m.run, m.turn, g.name, p.name FROM program_message m \
             JOIN program g USING (program_id) JOIN person p ON p.person_id = g.owner \
             WHERE g.agent_id = $1 AND m.run = ANY($2) AND m.turn IS NOT NULL",
        )
        .bind(agent.as_str())
        .bind(runs)
        .fetch_all(&self.pool)
        .await?;
        let open = sqlx::query_as(
            "SELECT m.run, m.text_sha256, m.sent_at FROM program_message m \
             JOIN program g USING (program_id) \
             WHERE g.agent_id = $1 AND m.turn IS NULL AND m.state IN ('waiting', 'not_known')",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        let said = turns.into_iter().map(|(run, turn, program, owner)| {
            ((run, turn), format!("{program}, a program of {owner}'s"))
        });
        Ok(Spoke {
            turns: said.collect(),
            open,
            played: None,
        })
    }

    /// Whether a program's message of that run and text has no turn yet, so
    /// a turn with that text may be its.
    pub async fn a_program_may_have_sent(
        &self,
        agent: &AgentId,
        run: &str,
        text_sha256: &str,
    ) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM program_message m JOIN program g USING (program_id) \
             WHERE g.agent_id = $1 AND m.run = $2 AND m.text_sha256 = $3 AND m.turn IS NULL \
             AND m.state IN ('waiting', 'not_known'))",
        )
        .bind(agent.as_str())
        .bind(run)
        .bind(text_sha256)
        .fetch_one(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A turn that was fed again is whose it was the first time**, and the
    /// first one after it is not, though it has the same name there. A message
    /// whose turn is not known is looked for near its own time.
    #[test]
    fn a_fed_turn_is_whose_it_was() {
        let now = Utc::now();
        let key = |run: &str, turn: &str| (run.to_owned(), turn.to_owned());
        let mut spoke = Spoke {
            turns: [(key("a", "t-2"), "one"), (key("a", "t-3"), "two")]
                .map(|(key, said)| (key, said.to_owned()))
                .into(),
            open: vec![("a".to_owned(), digest("Go on."), now)],
            played: None,
        };
        let who = |spoke: &Spoke, run, turn, asked, at| spoke.who(run, turn, Some(asked), at);
        assert_eq!(who(&spoke, "b", "t-2", "x", Some(now)), None);
        spoke.played_on("b", "a", 2);
        assert_eq!(
            who(&spoke, "b", "t-2", "x", Some(now)).as_deref(),
            Some("one")
        );
        assert_eq!(who(&spoke, "b", "t-3", "x", Some(now)), None);
        assert_eq!(who(&spoke, "c", "t-2", "x", Some(now)), None);

        let either = Some(EITHER.to_owned());
        assert_eq!(who(&spoke, "c", "t-9", "Go on.", Some(now)), either);
        let before = now - NEAR - chrono::TimeDelta::minutes(1);
        assert_eq!(who(&spoke, "a", "t-9", "Go on.", Some(before)), None);
        assert_eq!(who(&spoke, "a", "t-9", "Go on.", None), either);
        assert_eq!(who(&spoke, "c", "t-9", "Go on.", None), None);
        assert_eq!(who(&spoke, "b", "t-1", "Go on.", Some(before)), either);
    }
}
