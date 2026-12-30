//! **An agent's conversation with Claude Code at the store** (Spec 2.16,
//! migration `0052`): one conversation per agent, opened at its first turn;
//! its sessions, the latest the one a turn resumes; its turns, each a
//! `send` weaver-claude acknowledged with a run; each turn's events as the
//! server's follow copied them (`claude::follow`); and each turn's end,
//! written once with the follow's outcome. Every table is append-only.
//!
//! **The session is the server's**: its UUID is drawn here, from the
//! operating system's random source, and never taken from an ask. **Reading
//! the conversation takes a grant on the agent**, any role, as every read of
//! an agent does (`store::access`): a person holding none reads nothing,
//! not even that a conversation exists.

use sqlx::Row;

use crate::claude::asks::Written;
use crate::claude::config::Mode;
use crate::store::audit::{Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::{AgentId, Store};

/// **The follow's action** in the audit, the server its principal and the
/// turn its target.
pub const FOLLOW_ACTION: &str = "claude-code follow";

/// The most turns a transcript read carries, the latest of them.
pub const TRANSCRIPT_TURNS: i64 = 64;

/// **An agent's conversation as a turn takes it**: its identity, its
/// latest session's ordinal and UUID, and whether a turn has run in that
/// session, so the next one continues it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub conversation_id: String,
    /// The latest session's ordinal, 0 where none is open yet.
    pub ordinal: i32,
    /// The latest session, none where none is open yet.
    pub session: Option<String>,
    /// Whether a turn has run in the latest session.
    pub continues: bool,
    /// **The latest session's mode**, recorded on the session when it was
    /// opened (migration `0057`), or none where it is not known (a session
    /// before `0057` in which no turn ran) or none is open: a send resumes
    /// the session only in its mode, and otherwise opens the next.
    pub mode: Option<Mode>,
}

/// **The turn a send's commit writes**: drawn before the send, so the
/// conversation and the session it ran in are the ones its ask named.
#[derive(Debug, Clone)]
pub struct TurnRow {
    pub turn_id: String,
    pub conversation_id: String,
    pub ordinal: i32,
    pub chip: Option<String>,
    /// **The digest of the app prompt the turn was sent with** (Spec 2.16,
    /// migration `0053`): the text in use at the send.
    pub app_prompt_sha256: Option<String>,
    /// **The mode the turn was sent in** (Spec 2.16, migration `0054`).
    pub mode: Mode,
    /// **The session this turn opens**, where the latest session is not of
    /// its mode or its mode is not known (Spec 2.16): drawn before the send
    /// and opened in the turn's commit, under the conversation's lock, at
    /// the conversation's next ordinal then, which the turn records and
    /// which `ordinal` only foresees. A send refused, `mode_not_admitted`
    /// among the refusals, opens no session.
    pub opens: Option<String>,
    /// **What the run knew** (migration `0055`), as weaver-claude took it
    /// at the send, filled from its answer; none where it named none.
    pub provenance: Option<crate::claude::asks::Provenance>,
    /// **Whether weaver-claude named a provenance that was not readable**
    /// (migration `0058`): not decoded, not of its shape or not of the
    /// turn's mode, so the turn records none and says so.
    pub provenance_unreadable: bool,
    /// **The page the turn was asked from** (migration `0070`).
    pub page: TurnPage,
}

/// **The page a turn was asked from** (Spec 2.16, migration `0070`): the
/// Loop page or the Prepare state page, each drawing the agent's one
/// conversation. **The agent's Claude Code page keeps the Loop page's word**,
/// so every sentence of that word names both. A turn saved before `0070` has none and is read as the
/// Loop page's, where every earlier turn was asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TurnPage {
    #[default]
    Loop,
    Prepare,
}

impl TurnPage {
    /// The stored word, and the form's.
    pub fn word(self) -> &'static str {
        match self {
            TurnPage::Loop => "loop",
            TurnPage::Prepare => "prepare",
        }
    }

    /// The page a stored or posted word names.
    pub fn of(word: &str) -> Option<TurnPage> {
        match word {
            "loop" => Some(TurnPage::Loop),
            "prepare" => Some(TurnPage::Prepare),
            _ => None,
        }
    }

    /// The page's name in a sentence.
    pub fn said(self) -> &'static str {
        match self {
            TurnPage::Loop => "the Loop page or the agent's Claude Code page",
            TurnPage::Prepare => "the Prepare state page",
        }
    }

    /// The page's address for an agent.
    pub fn href(self, agent: &str) -> String {
        match self {
            // **The board** (Spec 6.3, act 2b), where the panel stands and
            // the diagram a turn proposed is drawn. It stays the board's
            // while the board stands: the data cycle draws neither (Spec
            // 6.5, act (e), R0), and the board's retirement repoints it.
            TurnPage::Loop => crate::surfaces::loop_grid::board_href(agent),
            // **The agent page with its database open** (Spec 6.3), where
            // the Prepare state page stood.
            TurnPage::Prepare => crate::surfaces::prepare::database_href(agent),
        }
    }
}

/// **A turn with no end**, which a follow takes up: its run, its follow's
/// first record and the count of its events copied so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTurn {
    pub turn_id: String,
    /// The agent whose conversation the turn is of, by its `ag-` identity.
    pub agent: String,
    pub run_id: String,
    pub follow_record: String,
    pub events: u64,
}

/// **How a turn ended**: the run's last state as weaver-claude answered
/// it, or lost where weaver-claude no longer holds the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEnd {
    Done,
    Failed,
    Cut,
    Stopped,
    Lost,
}

impl TurnEnd {
    pub fn word(self) -> &'static str {
        match self {
            TurnEnd::Done => "done",
            TurnEnd::Failed => "failed",
            TurnEnd::Cut => "cut",
            TurnEnd::Stopped => "stopped",
            TurnEnd::Lost => "lost",
        }
    }
}

/// **A conversation as a grant holder reads it.**
#[derive(Debug, Clone)]
pub struct Transcript {
    pub conversation_id: String,
    /// Each session by its ordinal, with its opening: a session after the
    /// first says Claude Code's memory of the turns before it was lost.
    pub sessions: Vec<(i32, chrono::DateTime<chrono::Utc>)>,
    /// The latest [`TRANSCRIPT_TURNS`] turns, oldest first.
    pub turns: Vec<TurnView>,
    /// Whether turns before the first carried were left out.
    pub earlier: bool,
}

/// **One turn as the transcript carries it.**
#[derive(Debug, Clone)]
pub struct TurnView {
    pub turn_id: String,
    pub sequence: i32,
    pub ordinal: i32,
    /// The mode the turn ran in, app for a turn before migration `0054`.
    pub mode: Mode,
    /// **What the turn's run knew** (migrations `0053` to `0055`): its
    /// app prompt's digest, its memory's and its source copies' commits,
    /// each none where none was recorded.
    pub app_prompt_sha256: Option<String>,
    pub shared_memory_sha256: Option<String>,
    pub agent_memory_sha256: Option<String>,
    pub source_commits: Option<Vec<crate::claude::asks::SourceCommit>>,
    /// Whether weaver-claude named a provenance the turn could not read
    /// (migration `0058`).
    pub provenance_unreadable: bool,
    pub writer: String,
    pub message: String,
    pub chip: Option<String>,
    pub run_id: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    /// The turn's end, where it has ended.
    pub end: Option<Ended>,
    /// The events, in weaver-claude's order: its count, `type` and body.
    pub events: Vec<(i64, String, serde_json::Value)>,
    /// The tests after the turn, by draft (child 5d).
    pub tests: Vec<TestRow>,
    /// **What became of the proposal file its run wrote** (migrations
    /// `0061` and `0067`), none where it wrote none or before `0067` with
    /// none kept.
    pub proposal: Option<ProposalSaid>,
    /// **The page the turn was asked from** (migration `0070`), the Loop
    /// page's for a turn saved before it.
    pub page: TurnPage,
    /// **What became of the state file its run wrote** (migration `0069`):
    /// its outcome's word and its sentence, none where it wrote none.
    pub state: Option<(String, String)>,
}

/// **A turn's proposal in words** (migration `0067`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalSaid {
    /// Kept, with what was left out of it where anything was.
    Kept(Option<String>),
    /// None of it kept, and why.
    Refused(String),
}

/// **The action of the test after a turn** in the audit, the server its
/// principal and the turn its target.
pub const TEST_ACTION: &str = "claude-code test";
/// The most of a test's output its row keeps, its tail.
pub const TEST_OUTPUT_KEPT: usize = 64 << 10;

/// **A test after a turn**, as weaver-wire-test answered it or why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRow {
    pub draft: String,
    /// `passed`, `failed`, `cut`, `refused` or `unanswered`.
    pub state: String,
    pub exit: Option<i32>,
    pub millis: i64,
    /// The output's tail, at most [`TEST_OUTPUT_KEPT`].
    pub output: String,
    pub output_bytes: i64,
    /// A refusal's word and message, or why the runner was not reached.
    pub said: String,
}

/// `text`'s tail of at most `bound` bytes, starting at a character's edge.
pub fn tail(text: &str, bound: usize) -> &str {
    if text.len() <= bound {
        return text;
    }
    let mut from = text.len() - bound;
    while !text.is_char_boundary(from) {
        from += 1;
    }
    &text[from..]
}

/// **A turn's end as a reader sees it**: the state, the events copied and
/// those weaver-claude let go, when, and the files the run wrote.
#[derive(Debug, Clone)]
pub struct Ended {
    pub state: String,
    pub events: i64,
    pub dropped: i64,
    pub at: chrono::DateTime<chrono::Utc>,
    pub files: Vec<Written>,
}

/// The latest turn as the send's wait reads it: its identity, its start,
/// and its end's files and time where it has an end.
type LatestTurn = (
    String,
    chrono::DateTime<chrono::Utc>,
    Option<serde_json::Value>,
    Option<chrono::DateTime<chrono::Utc>>,
);

/// **What a send waits for** ([`Store::claude_tests_awaited`]), and when
/// the wait ends at the latest.
#[derive(Debug, Clone, PartialEq)]
pub enum Awaited {
    /// The latest turn has no end yet.
    Unended {
        until: chrono::DateTime<chrono::Utc>,
    },
    /// The latest turn's draft pairs await their tests.
    Tests {
        awaited: usize,
        until: chrono::DateTime<chrono::Utc>,
    },
}

/// The most of a turn's files its end keeps.
pub const END_FILES: usize = 512;
/// **The most of their text the end's files take**: the store holds 256
/// KiB of it as `jsonb` writes it, which spaces each member and each
/// entry, so the first files are kept within this less 16 bytes each.
pub const END_FILES_BYTES: usize = 256 << 10;

/// **The files a turn's end keeps**: the first of them, at most
/// [`END_FILES`], whose JSON with 16 bytes each for `jsonb`'s spacing is
/// within [`END_FILES_BYTES`].
pub fn end_files(files: &[Written]) -> &[Written] {
    let mut used = 2usize;
    let kept = files
        .iter()
        .take(END_FILES)
        .take_while(|file| {
            used += serde_json::to_vec(file).map_or(usize::MAX / 2, |json| json.len()) + 16;
            used <= END_FILES_BYTES
        })
        .count();
    &files[..kept]
}

fn drawn(prefix: &str) -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    format!("{prefix}-{}", crate::store::identity::hex(&bytes))
}

/// A fresh turn's identity, `ct-` and sixteen hex digits.
pub fn draw_turn_id() -> String {
    drawn("ct")
}

/// **The conversation's row lock, the first step of every session's
/// opening** (Spec 2.16): the turn's commit and the lost session's next
/// each take the conversation's row before any session's, so no two wait
/// on each other in a cycle. Answers the latest session's ordinal.
pub(crate) async fn lock_conversation(
    conn: &mut sqlx::PgConnection,
    conversation: &str,
) -> anyhow::Result<i32> {
    sqlx::query("SELECT 1 FROM claude_conversation WHERE conversation_id = $1 FOR UPDATE")
        .bind(conversation)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(MAX(ordinal), 0) FROM claude_session WHERE conversation_id = $1",
    )
    .bind(conversation)
    .fetch_one(&mut *conn)
    .await?)
}

/// **A session opened**: `session`, of `mode`, at the conversation's next
/// ordinal, under its row lock ([`lock_conversation`]). Answers the
/// ordinal.
pub(crate) async fn open_session_in(
    conn: &mut sqlx::PgConnection,
    conversation: &str,
    session: &str,
    mode: Mode,
) -> anyhow::Result<i32> {
    let latest = lock_conversation(&mut *conn, conversation).await?;
    sqlx::query(
        "INSERT INTO claude_session (conversation_id, ordinal, session_id, mode) \
         VALUES ($1, $2, $3::uuid, $4)",
    )
    .bind(conversation)
    .bind(latest + 1)
    .bind(session)
    .bind(mode.word())
    .execute(&mut *conn)
    .await?;
    Ok(latest + 1)
}

/// **A fresh session's UUID**, from the operating system's random source,
/// in its hyphenated lowercase form, the one weaver-claude takes.
pub(crate) fn draw_session() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

/// **An event as the store holds it**: every NUL in its strings and its
/// keys replaced by U+FFFD, since PostgreSQL's `jsonb` holds none, as
/// the alerts' reasons are (`store::alerts`).
fn without_nul(value: &serde_json::Value) -> std::borrow::Cow<'_, serde_json::Value> {
    use serde_json::Value;
    fn clean(value: &Value) -> Value {
        match value {
            Value::String(s) => Value::String(s.replace('\0', "\u{fffd}")),
            Value::Array(items) => Value::Array(items.iter().map(clean).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.replace('\0', "\u{fffd}"), clean(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    fn holds(value: &Value) -> bool {
        match value {
            Value::String(s) => s.contains('\0'),
            Value::Array(items) => items.iter().any(holds),
            Value::Object(map) => map.iter().any(|(k, v)| k.contains('\0') || holds(v)),
            _ => false,
        }
    }
    if holds(value) {
        std::borrow::Cow::Owned(clean(value))
    } else {
        std::borrow::Cow::Borrowed(value)
    }
}

/// **A text as the store holds it**, its NULs replaced by U+FFFD.
fn text_without_nul(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\0') {
        std::borrow::Cow::Owned(text.replace('\0', "\u{fffd}"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// The most of an event's text as `jsonb` writes it that the store holds
/// (migration `0052`); a longer one is held as [`TOO_LARGE`] naming its
/// size.
pub const EVENT_STORED: i64 = 512 << 10;
/// **The kind of an event held in another's place**, whose text as
/// `jsonb` writes it passed [`EVENT_STORED`]: a number weaver-claude
/// measured short may be written long (`1e100` as a hundred and one
/// digits).
pub const TOO_LARGE: &str = "weaver_too_large";

/// The event's `type` as its kind, or empty where it names none of at most
/// 64 bytes.
fn kind_of(event: &serde_json::Value) -> &str {
    match event.get("type").and_then(|t| t.as_str()) {
        Some(kind) if kind.len() <= 64 => kind,
        _ => "",
    }
}

impl Store {
    /// **The agent's conversation and its latest session**, the
    /// conversation opened at its first use with no session: its first is
    /// opened by the commit of the first turn that runs in it
    /// ([`TurnRow::opens`]), so a first send refused opens none. Two first
    /// uses at once open one: the second waits on the agent's unique row and
    /// reads the first's. `None` where the agent is not in the register.
    pub async fn claude_conversation(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Option<Conversation>> {
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM agent WHERE agent_id = $1)")
                .bind(agent.as_str())
                .fetch_one(&self.pool)
                .await?;
        if !known {
            return Ok(None);
        }
        sqlx::query(
            "INSERT INTO claude_conversation (conversation_id, agent_id) VALUES ($1, $2) \
             ON CONFLICT (agent_id) DO NOTHING",
        )
        .bind(drawn("cv"))
        .bind(agent.as_str())
        .execute(&self.pool)
        .await?;
        self.latest_session(agent).await
    }

    /// The agent's conversation and its latest session, as it stands.
    async fn latest_session(&self, agent: &AgentId) -> anyhow::Result<Option<Conversation>> {
        let row = sqlx::query(
            "SELECT c.conversation_id, s.ordinal, s.session_id::text AS session, s.mode, \
             EXISTS (SELECT 1 FROM claude_turn t \
              WHERE t.conversation_id = s.conversation_id AND t.session_ordinal = s.ordinal) \
              AS continues \
             FROM claude_conversation c LEFT JOIN LATERAL \
               (SELECT * FROM claude_session \
                 WHERE claude_session.conversation_id = c.conversation_id \
                 ORDER BY ordinal DESC LIMIT 1) s ON true \
             WHERE c.agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Conversation {
            conversation_id: row.get("conversation_id"),
            ordinal: row.get::<Option<i32>, _>("ordinal").unwrap_or(0),
            session: row.get("session"),
            continues: row.get("continues"),
            mode: row
                .get::<Option<String>, _>("mode")
                .and_then(|word| Mode::of(&word)),
        }))
    }

    /// **A session Claude Code lost** (weaver-claude answered
    /// `session_lost`): the next session, of the lost send's `mode`, opened
    /// after `ordinal` where it is still the latest, so two turns that both
    /// met the loss open one, under the one order every opening takes
    /// ([`open_session_in`]). The conversation and its turns stand. A
    /// send in another mode opens its session with its first turn instead
    /// ([`TurnRow::opens`]).
    pub async fn claude_session_lost(
        &self,
        agent: &AgentId,
        conversation: &str,
        ordinal: i32,
        mode: Mode,
    ) -> anyhow::Result<Option<Conversation>> {
        let mut tx = self.pool.begin().await?;
        let latest = lock_conversation(&mut tx, conversation).await?;
        if latest == ordinal {
            open_session_in(&mut tx, conversation, &draw_session(), mode).await?;
        }
        tx.commit().await?;
        self.latest_session(agent).await
    }

    /// **A turn, in the send's commit** (`store::claude`): its sequence the
    /// conversation's next, drawn under the conversation's row lock; the
    /// follow's first record, the server its principal; then the turn.
    /// Answers the follow's first record.
    pub(crate) async fn claude_turn_in(
        conn: &mut sqlx::PgConnection,
        turn: &TurnRow,
        ask_id: &str,
        run: &str,
        person: &str,
    ) -> anyhow::Result<String> {
        lock_conversation(&mut *conn, &turn.conversation_id).await?;
        // **The session this turn opens** (Spec 2.16), at the
        // conversation's next ordinal under its lock, so two sends that drew
        // one ordinal each record the session they ran in.
        let ordinal = match &turn.opens {
            Some(session) => {
                open_session_in(&mut *conn, &turn.conversation_id, session, turn.mode).await?
            }
            None => turn.ordinal,
        };
        let follow = Store::audit_first_in(
            &mut *conn,
            Principal::Server,
            Target::Turn(&turn.turn_id),
            FOLLOW_ACTION,
        )
        .await?;
        sqlx::query(
            "INSERT INTO claude_turn (turn_id, conversation_id, sequence, session_ordinal, \
             ask_id, run_id, person_id, chip, follow_record, app_prompt_sha256, mode, \
             shared_memory_sha256, agent_memory_sha256, source_commits, provenance_unreadable, \
             page) \
             SELECT $1, $2, COALESCE(MAX(sequence), 0) + 1, $3, $4, $5, $6, $7, $8, $9, $10, \
             $11, $12, $13, $14, $15 \
             FROM claude_turn WHERE conversation_id = $2",
        )
        .bind(&turn.turn_id)
        .bind(&turn.conversation_id)
        .bind(ordinal)
        .bind(ask_id)
        .bind(run)
        .bind(person)
        .bind(&turn.chip)
        .bind(&follow)
        .bind(&turn.app_prompt_sha256)
        .bind(turn.mode.word())
        // **Memory and source copies are development's** (migration
        // `0055`): app mode loads no memory and reads no copy, so an app
        // turn records none of them whatever its provenance named.
        .bind(
            turn.provenance
                .as_ref()
                .filter(|p| p.mode == Mode::Development)
                .and_then(|p| p.shared_memory_sha256.as_deref()),
        )
        .bind(
            turn.provenance
                .as_ref()
                .filter(|p| p.mode == Mode::Development)
                .and_then(|p| p.agent_memory_sha256.as_deref()),
        )
        .bind(
            turn.provenance
                .as_ref()
                .filter(|p| p.mode == Mode::Development)
                .map(|p| serde_json::to_value(&p.sources))
                .transpose()?,
        )
        .bind(turn.provenance_unreadable)
        .bind(turn.page.word())
        .execute(&mut *conn)
        .await?;
        Ok(follow)
    }

    /// **A turn's events, as the follow read them**, the first under
    /// weaver-claude's count `since`: one transaction, each event landing
    /// once however often it is read.
    pub async fn claude_events(
        &self,
        turn: &str,
        since: u64,
        events: &[serde_json::Value],
    ) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        for (at, event) in events.iter().enumerate() {
            let sequence = i64::try_from(since + at as u64)?;
            let event = without_nul(event);
            // **An event too long as the store writes it** is held as a
            // stand-in naming its kind and size, so the follow moves past
            // it rather than meeting the store's bound at every read.
            sqlx::query(
                "INSERT INTO claude_event (turn_id, sequence, kind, body) \
                 SELECT $1, $2, $3, CASE WHEN octet_length(b::text) <= $5 THEN b \
                   ELSE jsonb_build_object('type', $6::text, 'kind', $3::text, \
                                           'bytes', octet_length(b::text)) END \
                 FROM (SELECT $4::jsonb AS b) AS e \
                 ON CONFLICT (turn_id, sequence) DO NOTHING",
            )
            .bind(turn)
            .bind(sequence)
            .bind(kind_of(&event))
            .bind(event.as_ref())
            .bind(EVENT_STORED)
            .bind(TOO_LARGE)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// **A turn's end and the follow's outcome, together**: `ok` where the
    /// run's end was read, `failed` where the run was lost. A turn already
    /// ended is left as it is, and nothing more is written. Answers whether
    /// this call ended it.
    pub async fn claude_turn_end(
        &self,
        open: &OpenTurn,
        end: TurnEnd,
        dropped: u64,
        files: &[Written],
    ) -> anyhow::Result<bool> {
        self.claude_turn_end_proposed(
            open,
            end,
            dropped,
            files,
            &crate::store::loop_proposal::Outcome::None,
        )
        .await
    }

    /// **A turn's end with the diagram its run proposed** (Spec 2.16 and
    /// 6.3, migration `0061`): as [`Store::claude_turn_end`], the proposal,
    /// where the run wrote one of its shape, kept in the end's own
    /// transaction, so a turn ends with its proposal or without either.
    pub async fn claude_turn_end_proposed(
        &self,
        open: &OpenTurn,
        end: TurnEnd,
        dropped: u64,
        files: &[Written],
        proposed: &crate::store::loop_proposal::Outcome,
    ) -> anyhow::Result<bool> {
        self.claude_turn_end_read(open, end, dropped, files, proposed, None)
            .await
    }

    /// **A turn's end with what its run wrote for the board and the
    /// prepared state** (Spec 2.16, 6.3 and 6.4, migrations `0061` and
    /// `0069`): as [`Store::claude_turn_end_proposed`], and Claude Code's
    /// state file read back taken in the end's own transaction, each item
    /// landed over its head or held over another, and what became of the
    /// file kept, so a turn ends with all of it or none.
    pub async fn claude_turn_end_read(
        &self,
        open: &OpenTurn,
        end: TurnEnd,
        dropped: u64,
        files: &[Written],
        proposed: &crate::store::loop_proposal::Outcome,
        state: Option<&crate::store::state_proposal::ReadBack>,
    ) -> anyhow::Result<bool> {
        let files = serde_json::to_value(end_files(files))?;
        let mut tx = self.pool.begin().await?;
        let events: i64 =
            sqlx::query_scalar("SELECT count(*) FROM claude_event WHERE turn_id = $1")
                .bind(&open.turn_id)
                .fetch_one(&mut *tx)
                .await?;
        let ended = sqlx::query(
            "INSERT INTO claude_turn_end (turn_id, state, events, dropped, files) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (turn_id) DO NOTHING",
        )
        .bind(&open.turn_id)
        .bind(end.word())
        .bind(events)
        .bind(i64::try_from(dropped).unwrap_or(i64::MAX))
        .bind(files)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if !ended {
            tx.rollback().await?;
            return Ok(false);
        }
        crate::store::loop_proposal::keep_in(&mut tx, &open.agent, &open.turn_id, proposed).await?;
        if let Some(state) = state {
            crate::store::state_proposal::keep_in(&mut tx, &open.agent, &open.turn_id, state)
                .await?;
        }
        if end == TurnEnd::Lost {
            Store::audit_failed_in(&mut tx, &open.follow_record).await?;
            tx.commit().await?;
        } else {
            commit_with_outcome(tx, "claude-code follow", self, &open.follow_record).await?;
        }
        Ok(true)
    }

    /// **Every turn with no end**, oldest first, for the follows a server's
    /// start takes up.
    pub async fn claude_open_turns(&self) -> anyhow::Result<Vec<OpenTurn>> {
        let rows = sqlx::query(
            "SELECT t.turn_id, c.agent_id::text AS agent, t.run_id, \
             t.follow_record::text AS follow_record, \
             (SELECT count(*) FROM claude_event e WHERE e.turn_id = t.turn_id) AS events \
             FROM claude_turn t \
             JOIN claude_conversation c ON c.conversation_id = t.conversation_id \
             WHERE NOT EXISTS (SELECT 1 FROM claude_turn_end x WHERE x.turn_id = t.turn_id) \
             ORDER BY t.started_at, t.turn_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| OpenTurn {
                turn_id: row.get("turn_id"),
                agent: row.get("agent"),
                run_id: row.get("run_id"),
                follow_record: row.get("follow_record"),
                events: u64::try_from(row.get::<i64, _>("events")).unwrap_or(0),
            })
            .collect())
    }

    /// **The agent's conversation, for a person holding a live grant on
    /// it**, any role: `None` for a person holding none, a disabled person,
    /// or an agent not in the register, the same answer for each, so
    /// nothing says a conversation exists. `Some(None)` where the person
    /// may read and no turn has opened one.
    pub async fn claude_transcript(
        &self,
        person: &str,
        agent: &AgentId,
    ) -> anyhow::Result<Option<Option<Transcript>>> {
        if self.roles_on(person, agent).await?.is_empty() {
            return Ok(None);
        }
        let Some(conversation): Option<String> = sqlx::query_scalar(
            "SELECT conversation_id FROM claude_conversation WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(Some(None));
        };
        let sessions = sqlx::query(
            "SELECT ordinal, opened_at FROM claude_session WHERE conversation_id = $1 \
             ORDER BY ordinal",
        )
        .bind(&conversation)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| (row.get("ordinal"), row.get("opened_at")))
        .collect();
        let (turns, earlier) = self.turn_views(&conversation, None).await?;
        Ok(Some(Some(Transcript {
            conversation_id: conversation,
            sessions,
            turns,
            earlier,
        })))
    }
}

impl Store {
    /// **The turns of a conversation**, the latest [`TRANSCRIPT_TURNS`]
    /// oldest first, or the one `turn` names, each with its events; and
    /// whether turns before the first carried were left out.
    async fn turn_views(
        &self,
        conversation: &str,
        turn: Option<&str>,
    ) -> anyhow::Result<(Vec<TurnView>, bool)> {
        let rows = sqlx::query(
            "SELECT t.turn_id, t.sequence, t.session_ordinal, t.mode, t.app_prompt_sha256, \
             t.shared_memory_sha256, t.agent_memory_sha256, t.source_commits, \
             t.provenance_unreadable, p.name AS writer, \
             a.message, \
             t.chip, t.run_id, t.started_at, x.state, x.events, x.dropped, x.ended_at, x.files, \
             (k.proposal_id IS NOT NULL) AS proposal_kept, w.outcome AS proposal_outcome, \
             w.said AS proposal_said, t.page, s.outcome AS state_outcome, s.said AS state_said \
             FROM claude_turn t \
             JOIN person p ON p.person_id = t.person_id \
             JOIN claude_ask a ON a.ask_id = t.ask_id \
             LEFT JOIN claude_turn_end x ON x.turn_id = t.turn_id \
             LEFT JOIN loop_proposal k ON k.turn_id = t.turn_id \
             LEFT JOIN loop_proposal_said w ON w.turn_id = t.turn_id \
             LEFT JOIN state_proposal_said s ON s.turn_id = t.turn_id \
             WHERE t.conversation_id = $1 AND ($2::text IS NULL OR t.turn_id = $2) \
             ORDER BY t.sequence DESC LIMIT $3",
        )
        .bind(conversation)
        .bind(turn)
        .bind(TRANSCRIPT_TURNS + 1)
        .fetch_all(&self.pool)
        .await?;
        let earlier = rows.len() as i64 > TRANSCRIPT_TURNS;
        let mut turns: Vec<TurnView> = Vec::with_capacity(rows.len());
        for row in rows.into_iter().take(TRANSCRIPT_TURNS as usize) {
            let end = match row.get::<Option<String>, _>("state") {
                Some(state) => Some(Ended {
                    state,
                    events: row.get("events"),
                    dropped: row.get("dropped"),
                    at: row.get("ended_at"),
                    files: serde_json::from_value(row.get("files"))?,
                }),
                None => None,
            };
            let said: Option<String> = row.get("proposal_said");
            let proposal = match row.get::<Option<String>, _>("proposal_outcome").as_deref() {
                Some("refused") => said.map(ProposalSaid::Refused),
                _ if row.get::<bool, _>("proposal_kept") => Some(ProposalSaid::Kept(said)),
                _ => None,
            };
            turns.push(TurnView {
                turn_id: row.get("turn_id"),
                sequence: row.get("sequence"),
                ordinal: row.get("session_ordinal"),
                mode: row
                    .get::<Option<String>, _>("mode")
                    .and_then(|word| Mode::of(&word))
                    .unwrap_or_default(),
                app_prompt_sha256: row.get("app_prompt_sha256"),
                shared_memory_sha256: row.get("shared_memory_sha256"),
                agent_memory_sha256: row.get("agent_memory_sha256"),
                source_commits: row
                    .get::<Option<serde_json::Value>, _>("source_commits")
                    .and_then(|v| serde_json::from_value(v).ok()),
                provenance_unreadable: row.get("provenance_unreadable"),
                writer: row.get("writer"),
                message: row.get::<Option<String>, _>("message").unwrap_or_default(),
                chip: row.get("chip"),
                run_id: row.get("run_id"),
                started_at: row.get("started_at"),
                end,
                events: Vec::new(),
                tests: Vec::new(),
                proposal,
                page: row
                    .get::<Option<String>, _>("page")
                    .and_then(|word| TurnPage::of(&word))
                    .unwrap_or_default(),
                state: row
                    .get::<Option<String>, _>("state_outcome")
                    .zip(row.get::<Option<String>, _>("state_said")),
            });
        }
        turns.reverse();
        let ids: Vec<String> = turns.iter().map(|t| t.turn_id.clone()).collect();
        let events = sqlx::query(
            "SELECT turn_id, sequence, kind, body FROM claude_event \
             WHERE turn_id = ANY($1) ORDER BY turn_id, sequence",
        )
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        for row in events {
            let turn: String = row.get("turn_id");
            if let Some(view) = turns.iter_mut().find(|t| t.turn_id == turn) {
                view.events
                    .push((row.get("sequence"), row.get("kind"), row.get("body")));
            }
        }
        for (turn, test) in self.tests_of(&ids).await? {
            if let Some(view) = turns.iter_mut().find(|t| t.turn_id == turn) {
                view.tests.push(test);
            }
        }
        Ok((turns, earlier))
    }

    /// **One turn of the agent's conversation**, as a grant holder reads it
    /// while it runs: `None` where the person holds no grant on the agent
    /// or the turn is not of its conversation, alike.
    pub async fn claude_turn_view(
        &self,
        person: &str,
        agent: &AgentId,
        turn: &str,
    ) -> anyhow::Result<Option<TurnView>> {
        if self.roles_on(person, agent).await?.is_empty() {
            return Ok(None);
        }
        let Some(conversation): Option<String> = sqlx::query_scalar(
            "SELECT conversation_id FROM claude_conversation WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        Ok(self
            .turn_views(&conversation, Some(turn))
            .await?
            .0
            .into_iter()
            .next())
    }

    /// The turn a send was, by the send's ask, where it was one.
    pub async fn claude_turn_of_ask(&self, ask_id: &str) -> anyhow::Result<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE ask_id = $1")
                .bind(ask_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
}

impl Store {
    /// The tests after the turns `ids` names, each with its turn, by draft.
    async fn tests_of(&self, ids: &[String]) -> anyhow::Result<Vec<(String, TestRow)>> {
        let rows = sqlx::query(
            "SELECT turn_id, draft, state, exit, millis, output, output_bytes, said \
             FROM claude_turn_test WHERE turn_id = ANY($1) ORDER BY turn_id, draft",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.get("turn_id"),
                    TestRow {
                        draft: row.get("draft"),
                        state: row.get("state"),
                        exit: row.get("exit"),
                        millis: row.get("millis"),
                        output: row.get("output"),
                        output_bytes: row.get("output_bytes"),
                        said: row.get("said"),
                    },
                )
            })
            .collect())
    }

    /// **The first record of the test after a turn**, committed before the
    /// test is asked: the server its principal, the turn its target.
    pub async fn claude_test_first(&self, turn: &str) -> anyhow::Result<String> {
        self.audit_first(Principal::Server, Target::Turn(turn), TEST_ACTION)
            .await
    }

    /// **The test after a turn, written with its outcome**: `ok` where the
    /// runner answered the test, `failed` where it refused or was not
    /// reached. Answers whether this write landed it; a second write of the
    /// same draft lands nothing.
    pub async fn claude_test_end(
        &self,
        turn: &str,
        first: &str,
        test: &TestRow,
    ) -> anyhow::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let landed = sqlx::query(
            "INSERT INTO claude_turn_test (turn_id, draft, record, state, exit, millis, output, \
             output_bytes, said) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (turn_id, draft) DO NOTHING",
        )
        .bind(turn)
        .bind(&test.draft)
        .bind(first)
        .bind(&test.state)
        .bind(test.exit)
        .bind(test.millis.max(0))
        .bind(tail(&text_without_nul(&test.output), TEST_OUTPUT_KEPT))
        .bind(test.output_bytes.max(0))
        .bind(crate::surfaces::claude_conversation::cut(
            &text_without_nul(&test.said),
            4000,
        ))
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if !landed {
            tx.rollback().await?;
            // **A result written again after it landed** (a commit whose
            // answer was lost) finds its outcome standing: none is written
            // twice, and the write again ends.
            let answered: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM audit WHERE answers = $1)")
                    .bind(first)
                    .fetch_one(&self.pool)
                    .await?;
            if !answered {
                Store::audit_outcome(self, first, false).await?;
            }
            return Ok(false);
        }
        if matches!(test.state.as_str(), "passed" | "failed" | "cut") {
            commit_with_outcome(tx, TEST_ACTION, self, first).await?;
        } else {
            Store::audit_failed_in(&mut tx, first).await?;
            tx.commit().await?;
        }
        Ok(true)
    }

    /// **The mode of the turn before `turn`, where `turn` begins a session
    /// after the conversation's first** (a turn before migration `0054`
    /// read as app); none where it continues one or is the first turn.
    /// Its mode beside the turn's says whether Claude Code lost its session
    /// or the mode was switched.
    pub async fn claude_turn_begins_session(&self, turn: &str) -> anyhow::Result<Option<Mode>> {
        let before: Option<Option<String>> = sqlx::query_scalar(
            "SELECT (SELECT COALESCE(b.mode, 'app') FROM claude_turn b \
                     WHERE b.conversation_id = t.conversation_id AND b.sequence < t.sequence \
                     ORDER BY b.sequence DESC LIMIT 1) \
             FROM claude_turn t WHERE t.turn_id = $1 AND t.sequence > 1 \
               AND NOT EXISTS (SELECT 1 FROM claude_turn p \
                 WHERE p.conversation_id = t.conversation_id \
                   AND p.session_ordinal = t.session_ordinal AND p.sequence < t.sequence)",
        )
        .bind(turn)
        .fetch_optional(&self.pool)
        .await?;
        Ok(before
            .flatten()
            .map(|word| Mode::of(&word).unwrap_or_default()))
    }

    /// **What the next turn waits for**: the latest turn's end, while it
    /// has none, within the run's bound and `within` of its start (its run
    /// in flight, or ended and its end not yet written); then its draft
    /// pairs with no test written ([`crate::claude::follow::scheduled`]),
    /// while its end is within `within` of now. `None` where nothing is
    /// awaited.
    pub async fn claude_tests_awaited(
        &self,
        conversation: &str,
        within: chrono::Duration,
    ) -> anyhow::Result<Option<Awaited>> {
        let latest: Option<LatestTurn> = sqlx::query_as(
            "SELECT t.turn_id, t.started_at, x.files, x.ended_at FROM claude_turn t \
             LEFT JOIN claude_turn_end x ON x.turn_id = t.turn_id \
             WHERE t.conversation_id = $1 ORDER BY t.sequence DESC LIMIT 1",
        )
        .bind(conversation)
        .fetch_optional(&self.pool)
        .await?;
        let Some((turn, started, files, at)) = latest else {
            return Ok(None);
        };
        let (Some(files), Some(at)) = (files, at) else {
            let until =
                started + chrono::Duration::from_std(crate::claude::run::RUN_BOUND)? + within;
            return Ok((until > chrono::Utc::now()).then_some(Awaited::Unended { until }));
        };
        if at <= chrono::Utc::now() - within {
            return Ok(None);
        }
        let files: Vec<Written> = serde_json::from_value(files)?;
        let tested: i64 =
            sqlx::query_scalar("SELECT count(*) FROM claude_turn_test WHERE turn_id = $1")
                .bind(&turn)
                .fetch_one(&self.pool)
                .await?;
        let awaited = crate::claude::follow::scheduled(&files)
            .len()
            .saturating_sub(usize::try_from(tested).unwrap_or(usize::MAX));
        Ok((awaited > 0).then_some(Awaited::Tests {
            awaited,
            until: at + within,
        }))
    }

    /// **The tests after the conversation's latest turn**, which the next
    /// turn carries in its context.
    pub async fn claude_last_tests(&self, conversation: &str) -> anyhow::Result<Vec<TestRow>> {
        let Some(turn): Option<String> = sqlx::query_scalar(
            "SELECT turn_id FROM claude_turn WHERE conversation_id = $1 \
             ORDER BY sequence DESC LIMIT 1",
        )
        .bind(conversation)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(Vec::new());
        };
        Ok(self
            .tests_of(&[turn])
            .await?
            .into_iter()
            .map(|(_, test)| test)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::TurnPage;

    /// **A turn's page link leads where its outcome is drawn** (Spec 6.3,
    /// 6.5, act (e), R0): a turn asked from the Loop page links the board,
    /// which draws the diagram it proposed and holds the panel, and one
    /// asked from the Prepare state page links the database. Neither is
    /// repointed to the data cycle while its view stands.
    ///
    /// Perturbation (measured 2026-12-24): lead the Loop page's turns to
    /// the data cycle, and the link is not the board's address.
    #[test]
    fn a_turns_page_link_leads_where_its_outcome_is_drawn() {
        let agent = "ag-0000000000000001";
        assert_eq!(
            TurnPage::Loop.href(agent),
            "/agents/ag-0000000000000001/loop?board=open",
            "a Loop page turn's link opens the board"
        );
        assert_eq!(
            TurnPage::Prepare.href(agent),
            "/agents/ag-0000000000000001/loop?database=open",
            "a Prepare state turn's link opens the database"
        );
    }
}
