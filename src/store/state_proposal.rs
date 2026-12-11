//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **Claude Code's state drafts, read back** (Spec 6.4, Prepare state
//! child 4; migration `0069`). Claude Code writes [`PROPOSED_STATE_FILE`]
//! at the agent's folder's root, a JSON list of items, each an entry's
//! identity (`entry`), the head version its value was made over (`read`, 0
//! for none) and the value (`value`). The follow reads it back at the
//! turn's end, as it reads a proposed diagram; the end's transaction takes
//! each item through `store::state::from_claude_in`, which lands it over
//! the head or holds it over another, and keeps in `state_proposal_said`
//! one row saying what became of the file: refused whole, read with what
//! landed nothing and why, or every item landed or held. Never a value in
//! a sentence.

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::state_value::{ENTRIES_MOST, Written, written};
use crate::store::AgentId;
use crate::store::state::{FromClaude, from_claude_in};

/// The file Claude Code writes at the agent's folder's root.
pub const PROPOSED_STATE_FILE: &str = "proposed-state.json";

/// The bound of `said`, the table's own.
pub const SAID_BOUND: usize = 4096;

/// **One item of the file**: the entry it names, the version its value was
/// made over, and the value checked by the write grammar, or the sentence
/// refusing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub entry: String,
    pub read: i64,
    pub value: Result<Written, &'static str>,
}

/// **What the follow read of the file**: nothing where the run did not
/// write it, the file refused whole with Weaver Web's sentence, or its
/// items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadBack {
    Refused(String),
    Items(Vec<Item>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw<'a> {
    entry: String,
    read: i64,
    #[serde(borrow)]
    value: &'a RawValue,
}

/// Whether `entry` is of an entry's identity's shape, `se-` and 16 hex
/// digits, as the table holds it.
pub(crate) fn is_entry_id(entry: &str) -> bool {
    entry.len() == 19
        && entry.starts_with("se-")
        && entry[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **The file parsed**: a JSON list of at most [`ENTRIES_MOST`] items, each
/// exactly `entry` (an entry's identity), `read` (from 0) and `value`, no
/// entry named twice; anything else refuses the whole file in one sentence,
/// which names where it stopped and never quotes the file. Each item's
/// value is checked by the write grammar alone, so one value refused
/// leaves the others.
pub fn parse(bytes: &[u8]) -> Result<Vec<Item>, String> {
    let shape = format!(
        "{PROPOSED_STATE_FILE} is not a list of at most {ENTRIES_MOST} items, each an entry's identity as \"entry\", the version read as \"read\" and the value as \"value\""
    );
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{shape}: it is not UTF-8."))?;
    let raws: Vec<Raw<'_>> = serde_json::from_str(text).map_err(|e| {
        format!(
            "{shape}: it stops at line {}, column {}.",
            e.line(),
            e.column()
        )
    })?;
    if raws.len() > ENTRIES_MOST {
        return Err(format!("{shape}: it holds {} items.", raws.len()));
    }
    let mut items: Vec<Item> = Vec::with_capacity(raws.len());
    for (n, raw) in raws.iter().enumerate() {
        if !is_entry_id(&raw.entry) || raw.read < 0 {
            return Err(format!(
                "{shape}: item {} names no entry's identity or a version under 0.",
                n + 1
            ));
        }
        if items.iter().any(|i| i.entry == raw.entry) {
            return Err(format!(
                "{shape}: item {} names {} again.",
                n + 1,
                raw.entry
            ));
        }
        items.push(Item {
            entry: raw.entry.clone(),
            read: raw.read,
            value: written(raw.value.get()),
        });
    }
    Ok(items)
}

/// `said` within its bound: cut at a character's boundary, marked so.
fn bounded(said: String) -> String {
    if said.len() <= SAID_BOUND {
        return said;
    }
    let mark = " ...";
    let mut at = SAID_BOUND - mark.len();
    while !said.is_char_boundary(at) {
        at -= 1;
    }
    format!("{}{mark}", &said[..at])
}

/// **A file whose turn's person no longer stands as an admin**, in a
/// sentence: nothing of it lands or is held.
pub const AUTHORITY_GONE: &str = "Nothing of it landed: the person whose turn it was no longer holds the admin grant, or is disabled.";

/// Every item of a file landed or was held, in a sentence.
pub const ALL_LANDED: &str =
    "Every item landed, or was held for the person where its head had moved.";

/// **The file kept with its turn's end**, in the end's transaction: a file
/// refused whole is one row; each item checked by the grammar is taken
/// through [`from_claude_in`] as the person's whose turn it was, and the
/// row names each item that landed nothing, or says every one landed or
/// was held. Every identity is minted in the transaction. **The turn's own
/// authority is checked again first** (CodeRabbit on #416), under the
/// identity exclusion held shared as a person's write holds it: a turn is
/// its person's admin write, so where that person no longer holds a live
/// admin grant or is disabled, nothing of the file lands or is held, and
/// the row says so.
pub(crate) async fn keep_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &str,
    turn_id: &str,
    read_back: &ReadBack,
) -> anyhow::Result<()> {
    let (outcome, said) = match read_back {
        ReadBack::Refused(why) => ("refused", why.clone()),
        ReadBack::Items(items) => {
            let id: AgentId = agent.parse().map_err(anyhow::Error::msg)?;
            let person: String =
                sqlx::query_scalar("SELECT person_id FROM claude_turn WHERE turn_id = $1")
                    .bind(turn_id)
                    .fetch_one(&mut **tx)
                    .await?;
            sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
                .bind(crate::store::identity::IDENTITY_LOCK_KEY)
                .execute(&mut **tx)
                .await?;
            let stands: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant g JOIN person p \
                 ON p.person_id = g.person_id WHERE g.person_id = $1 AND g.role = 'admin' \
                 AND g.revoked_at IS NULL AND p.enabled)",
            )
            .bind(&person)
            .fetch_one(&mut **tx)
            .await?;
            if !stands {
                return keep_said(tx, agent, turn_id, "refused", AUTHORITY_GONE).await;
            }
            let mut nothing = Vec::new();
            for (n, item) in items.iter().enumerate() {
                let value = match &item.value {
                    Ok(value) => value,
                    Err(why) => {
                        nothing.push(format!(
                            "Item {} ({}) landed nothing: {why}",
                            n + 1,
                            item.entry
                        ));
                        continue;
                    }
                };
                let (draft_id, held_id): (String, String) =
                    sqlx::query_as("SELECT weaver_key('sd'), weaver_key('sh')")
                        .fetch_one(&mut **tx)
                        .await?;
                match from_claude_in(
                    tx,
                    &id,
                    &item.entry,
                    item.read,
                    value,
                    turn_id,
                    &person,
                    &draft_id,
                    &held_id,
                )
                .await?
                {
                    FromClaude::Landed(_) | FromClaude::Held(_) => {}
                    FromClaude::Unknown => nothing.push(format!(
                        "Item {} ({}) landed nothing: no live entry of this agent has that identity.",
                        n + 1,
                        item.entry
                    )),
                    FromClaude::Misfit => nothing.push(format!(
                        "Item {} ({}) landed nothing: its value is not of the entry's declared shape.",
                        n + 1,
                        item.entry
                    )),
                }
            }
            if nothing.is_empty() {
                ("landed", ALL_LANDED.to_owned())
            } else {
                ("read", nothing.join(" "))
            }
        }
    };
    keep_said(tx, agent, turn_id, outcome, &said).await
}

/// The file's one row: its outcome and its sentence, bounded.
async fn keep_said(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &str,
    turn_id: &str,
    outcome: &str,
    said: &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO state_proposal_said (turn_id, agent_id, outcome, said) \
         VALUES ($1, $2, $3, $4) ON CONFLICT (turn_id) DO NOTHING",
    )
    .bind(turn_id)
    .bind(agent)
    .bind(outcome)
    .bind(bounded(said.to_owned()))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// **What became of the agent's last file**: the turn's place in its
/// conversation, the outcome and the sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub turn_sequence: i32,
    pub outcome: Outcome,
    pub said: String,
}

/// A file's outcome, as `state_proposal_said` keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Refused,
    Read,
    Landed,
}

impl crate::store::Store {
    /// **What became of the agent's last file** (Spec 6.4): the newest
    /// row of `state_proposal_said`, none where no turn's run wrote
    /// [`PROPOSED_STATE_FILE`]. Read by the page and by the next turn's
    /// facts.
    pub async fn state_proposal_said(&self, agent: &AgentId) -> anyhow::Result<Option<Said>> {
        let row: Option<(i32, String, String)> = sqlx::query_as(
            "SELECT t.sequence, s.outcome, s.said FROM state_proposal_said s \
             JOIN claude_turn t ON t.turn_id = s.turn_id \
             WHERE s.agent_id = $1 ORDER BY s.seq DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(turn_sequence, outcome, said)| Said {
            turn_sequence,
            outcome: match outcome.as_str() {
                "refused" => Outcome::Refused,
                "read" => Outcome::Read,
                _ => Outcome::Landed,
            },
            said,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E1: &str = "se-0123456789abcdef";
    const E2: &str = "se-fedcba9876543210";

    /// **A file of the shape parses, each value checked on its own, and
    /// anything else is refused whole** in a sentence that quotes nothing
    /// of the file: not a list, an unknown member, a member missing, an
    /// identity not an entry's, a version under 0, an entry named twice,
    /// more than 32 items, or bytes not UTF-8.
    ///
    /// Perturbations (measured 2026-12-11): take an entry named twice, and
    /// the file naming E1 twice parses; refuse the file for one value the
    /// grammar refuses, and the file of the shape is refused.
    #[test]
    fn a_file_not_of_its_shape_is_refused_whole_and_each_value_on_its_own() {
        let good = format!(
            r#"[{{"entry":"{E1}","read":2,"value":{{"b":1, "a":[true]}}}},{{"entry":"{E2}","read":0,"value":null}}]"#
        );
        let items = parse(good.as_bytes()).expect("of the shape");
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].entry.as_str(), items[0].read), (E1, 2));
        assert_eq!(
            items[0].value.as_ref().map(|w| w.spelling()),
            Ok("{\"b\":1,\"a\":[true]}"),
            "the members in the order written"
        );
        assert_eq!(items[1].value, Err(crate::state_value::NULL_WHOLE));
        assert_eq!(parse(b"[]"), Ok(Vec::new()));
        let secret = "do-not-quote-me";
        let many: Vec<String> = (0..33)
            .map(|n| format!(r#"{{"entry":"se-{n:016x}","read":0,"value":1}}"#))
            .collect();
        for (bad, ends) in [
            (
                format!(r#"{{"entry":"{E1}"}}"#),
                "it stops at line 1, column 0.",
            ),
            (
                format!(r#"[{{"entry":"{E1}","read":0,"value":1,"note":"{secret}"}}]"#),
                "column",
            ),
            (format!(r#"[{{"entry":"{E1}","value":1}}]"#), "column"),
            (
                format!(r#"[{{"entry":"{secret}","read":0,"value":1}}]"#),
                "item 1 names no entry's identity or a version under 0.",
            ),
            (
                format!(r#"[{{"entry":"{E1}","read":-1,"value":1}}]"#),
                "item 1 names no entry's identity or a version under 0.",
            ),
            (
                format!(
                    r#"[{{"entry":"{E1}","read":0,"value":1}},{{"entry":"{E1}","read":1,"value":2}}]"#
                ),
                "item 2 names se-0123456789abcdef again.",
            ),
            (format!("[{}]", many.join(",")), "it holds 33 items."),
        ] {
            let why = parse(bad.as_bytes()).expect_err(&bad);
            assert!(
                why.starts_with("proposed-state.json is not a list"),
                "{why}"
            );
            assert!(why.contains(ends), "{ends}: {why}");
            assert!(!why.contains(secret), "{why}");
        }
        assert!(parse(b"[\xff]").unwrap_err().ends_with("it is not UTF-8."));
    }

    /// **A sentence past its bound is cut at a character's boundary**, and
    /// marked.
    #[test]
    fn said_is_kept_within_its_bound() {
        let long = "e".repeat(SAID_BOUND - 5) + "\u{e9}\u{e9}\u{e9}";
        let cut = bounded(long);
        assert!(cut.len() <= SAID_BOUND);
        assert!(cut.ends_with(" ..."));
        assert_eq!(bounded("short".into()), "short");
    }
}
