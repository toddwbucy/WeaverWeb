//! conforms: web-a-replays-stream-is-the-programs-and-stays-in-memory
//!
//! **What a replay is fed** (Spec 7.15): a recorded run up to one of its turns,
//! as the analysis program writes it (`preload --diagnostic --through`), whole
//! and with its digest, since the ask names both before a part of it crosses
//! the link (`weaver-link-Spec` section 5).
//!
//! It holds everything that was said, so it stands in memory alone and enters
//! no disk, no log and no audit record: those name the run, the turn, the bytes
//! and the digest. No rule of the stream is this server's: what it holds is
//! the program's. Whether its turn can be replayed is the plan's to say, since a
//! turn in which the model was asked nothing is left out of a stream and not
//! refused.
//!
//! **Playing on takes a second stream after it** (the operator contract's
//! section 8.21.1): what the run landed over the save point that it opened on,
//! up to the same turn (`preload --over-save-point`), so that the agent stands
//! as it stood then. The program names the save point and the message that is
//! changed, and this server repeats both.

use std::path::Path;

use serde::Deserialize;

use crate::analysis::{Failed, Program};
use crate::conversations::{self, Conversation};
use crate::link::admin_service::sha256_hex;
use crate::store::{AgentId, Store};

/// **One part of a stream on the link**, before its base64: every part but the
/// last is this long.
pub const PART: usize = 1024 * 1024;

/// **The name that no stream has**, as long as every name that is drawn: a plan
/// is asked under it, and a name's length counts in a stream's size.
pub const NOBODYS: &str = "replay-0000000000000000";

/// **The run a replay is made from**, as the ask's `source` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub session: String,
    pub run: String,
    /// The last turn that is fed, by its number.
    pub through: u64,
}

/// **A stream, whole.**
#[derive(Clone, PartialEq, Eq)]
pub struct Stream {
    pub source: Source,
    /// The second trace's own session, which the stream stands under.
    pub session: String,
    /// The conversation's stream and, behind it, the state's where it plays on.
    text: String,
    pub sha256: String,
    /// What playing on names, or none where the replay ends at its turn.
    pub on: Option<On>,
}

/// **What playing on adds to a stream.**
#[derive(Clone, PartialEq, Eq)]
pub struct On {
    /// The save point that the run opened on, by its digest.
    save_point: String,
    /// The turn whose message is a new one.
    at: u64,
    /// The digest of the message that stood there, none where no person wrote
    /// one.
    from_sha256: Option<String>,
    /// The state's stream, the last bytes of the whole.
    bytes: u64,
    sha256: String,
}

impl On {
    #[cfg(test)]
    pub(crate) fn of_message(sha256: Option<String>) -> On {
        On {
            save_point: String::new(),
            at: 2,
            from_sha256: sha256,
            bytes: 0,
            sha256: String::new(),
        }
    }

    /// The digest of the message that stands at the turn, where one does.
    pub fn from_sha256(&self) -> Option<&str> {
        self.from_sha256.as_deref()
    }
}

/// **The agent uses no tools in a talk that plays on**, on the operator's word
/// of 2026-12-30, which is expected to change: the ask's word, and what a page
/// says of it, stand here and nowhere else.
pub const TOOLS: &str = "off";
pub const TOOLS_SAID: &str = "Tools are off in it, so the agent can use none.";

/// Its size and never its words, so that no log line can hold them.
impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (source, bytes) = (&self.source, self.text.len());
        write!(f, "a stream of {bytes} bytes of {source:?}")
    }
}

impl Stream {
    pub fn bytes(&self) -> u64 {
        self.text.len() as u64
    }

    /// **The ask's `go_on`** (`weaver-link-Spec` section 5.7): null for a replay
    /// alone.
    pub fn go_on(&self) -> serde_json::Value {
        let Some(on) = &self.on else {
            return serde_json::Value::Null;
        };
        serde_json::json!({
            "tools": TOOLS,
            "change": {"at": on.at, "what": "message", "from_sha256": on.from_sha256},
            "state": {"save_point": on.save_point, "bytes": on.bytes, "sha256": on.sha256},
        })
    }

    /// **The session that the new run stands under**: the source's own where it
    /// plays on, by which the agent's state is found, and else the stream's.
    pub fn stands_under(&self) -> &str {
        match self.on {
            Some(_) => &self.source.session,
            None => &self.session,
        }
    }

    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn of_text(text: String) -> Stream {
        Stream {
            source: Source {
                session: "garden".to_owned(),
                run: "r".to_owned(),
                through: 1,
            },
            session: NOBODYS.to_owned(),
            sha256: sha256_hex(text.as_bytes()),
            text,
            on: None,
        }
    }

    /// The parts in their order, the first numbered 1.
    pub fn parts(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.text.as_bytes().chunks(PART)
    }
}

/// **A name for one stream**, drawn anew each time: a name that an agent may
/// have seen is not used again.
pub fn drawn() -> Result<String, Failed> {
    let mut drawn = [0; 8];
    getrandom::fill(&mut drawn).map_err(|e| {
        tracing::error!("a replay's stream was not made: no name was drawn: {e}");
        Failed::Broke("no name was drawn".to_owned())
    })?;
    Ok(format!("replay-{:016x}", u64::from_be_bytes(drawn)))
}

/// What `chat` says of the run, in its line `run`.
#[derive(Deserialize)]
struct Run {
    session: String,
    #[serde(default)]
    runs_not_held: Vec<String>,
}

/// What a stream is made of: `conversation` up to `turn`, under a session name
/// that no other stream had ([`drawn`]), and the state's stream behind it where
/// it `plays_on`.
pub struct Of<'a> {
    pub conversation: &'a Conversation,
    pub turn: &'a str,
    pub session: String,
    pub plays_on: bool,
}

/// **The stream of a conversation up to one of its turns.**
/// The runs that hold its standing instructions, by the program's word, are
/// handed over with it.
pub async fn make(
    program: &Program,
    store: &Store,
    dir: &Path,
    id: &AgentId,
    of: Of<'_>,
) -> Result<Stream, Failed> {
    let Of {
        conversation,
        turn,
        session,
        plays_on,
    } = of;
    let broke = |how: &str| {
        tracing::error!("a replay's stream was not made: {how}");
        Failed::Broke(how.to_owned())
    };
    let through = number(turn)?;
    let run = conversation.run.as_str();
    let options = ["--run", run, "--turn", turn, "--brief"];
    let records = vec![conversation.record(dir, id)];
    let told = program.ask_of(&["chat"], records, &options, None).await?;
    let told = told.of::<Run>("run")?.into_iter().next();
    let told = told.ok_or_else(|| broke("the program names no session of its run"))?;

    let beside = conversations::called(store, id, &told.runs_not_held).await;
    let beside = beside.map_err(|e| {
        tracing::error!("the earlier conversations of a replay could not be read: {e:#}");
        Failed::Unread
    })?;
    let records = beside.iter().chain([conversation]);
    let records = records.map(|c| c.record(dir, id)).collect();
    let cut = format!("{run}:{through}");
    // `-` is the program's word for its standard output.
    let options = ["-", "--diagnostic", "--through", &cut, "--as", &session];
    let made = program.ask_of(&["preload"], records, &options, None);
    let mut text = made.await?.into_text();
    if text.is_empty() {
        return Err(broke("the program wrote nothing"));
    }
    let mut on = None;
    if plays_on {
        let (state, of) = over(program, store, dir, id, conversation, &cut).await?;
        if text.len() + state.len() > crate::analysis::MOST {
            return Err(Failed::PastBounds);
        }
        text.push_str(&state);
        on = Some(of);
    }
    // Up to 64 MiB, so it is read off the server's own threads.
    let hashed = tokio::task::spawn_blocking(move || (sha256_hex(text.as_bytes()), text));
    let hashed = hashed.await.map_err(|_| broke("it was not read"))?;
    Ok(Stream {
        source: Source {
            session: told.session,
            run: run.to_owned(),
            through,
        },
        session,
        sha256: hashed.0,
        text: hashed.1,
        on,
    })
}

/// The program's report beside the state's stream.
#[derive(Deserialize)]
struct Report {
    over: Over,
    change: Change,
    bytes: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Over {
    save_point: String,
}

#[derive(Deserialize)]
struct Change {
    at: u64,
    /// Null where no person wrote a message there, and absent where the one
    /// that stands there does not read.
    #[serde(default, deserialize_with = "stands")]
    from_sha256: Option<Option<String>>,
}

fn stands<'de, D: serde::Deserializer<'de>>(of: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(of).map(Some)
}

/// The runs before the conversation that are handed over with it, where the
/// program asks for one: those of a crash behind it.
const BEFORE: i64 = 3;

/// **What playing on from `turn` would name**, without its streams.
pub(crate) async fn plays_over(
    program: &Program,
    store: &Store,
    dir: &Path,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
) -> Result<On, Failed> {
    let cut = format!("{}:{}", conversation.run, number(turn)?);
    let made = over(program, store, dir, id, conversation, &cut).await?;
    Ok(made.1)
}

/// The number of the turn `turn`, by its name.
fn number(turn: &str) -> Result<u64, Failed> {
    let number = turn.strip_prefix("t-").and_then(|n| n.parse().ok());
    number.ok_or_else(|| {
        tracing::error!("a replay's stream was not made: its turn has no number");
        Failed::Broke("its turn has no number".to_owned())
    })
}

/// Why the second asking failed, or the first where the runs before it did not
/// help.
fn the_cause(first: Failed, again: Failed) -> Failed {
    match again.is("run_not_held") {
        true => first,
        false => again,
    }
}

/// **The state's stream up to `cut`**, and what playing on names of it. Asked
/// with the conversation alone, and once more with those before it where the
/// program lacks a run and names none.
async fn over(
    program: &Program,
    store: &Store,
    dir: &Path,
    id: &AgentId,
    conversation: &Conversation,
    cut: &str,
) -> Result<(String, On), Failed> {
    let asked = |before: Vec<Conversation>| {
        let records = before.iter().chain([conversation]);
        let records = records.map(|c| c.record(dir, id)).collect();
        async move {
            let options = ["-", "--through", cut, "--over-save-point"];
            program.ask_of(&["preload"], records, &options, None).await
        }
    };
    let made = match asked(Vec::new()).await {
        Err(first) if first.is("run_not_held") => {
            let before = conversations::before(store, id, conversation, BEFORE).await;
            let before = before.map_err(|e| {
                tracing::error!("the conversations before one could not be read: {e:#}");
                Failed::Unread
            })?;
            match before.is_empty() {
                true => return Err(first),
                // With them another cause may stand, which is then the one to say.
                false => asked(before)
                    .await
                    .map_err(|again| the_cause(first, again))?,
            }
        }
        made => made?,
    };
    let broke = |how: &str| {
        tracing::error!("a play-on's state was not made: {how}");
        Failed::Broke(how.to_owned())
    };
    let told = made.report::<Report>();
    let told = told.ok_or_else(|| broke("the program does not name what it is over"))?;
    let text = made.into_text();
    if text.len() as u64 != told.bytes {
        return Err(broke("its size is not the one that the program names"));
    }
    let from_sha256 = told.change.from_sha256;
    let on = On {
        save_point: told.over.save_point,
        at: told.change.at,
        from_sha256: from_sha256.ok_or_else(|| broke("the message there does not read"))?,
        bytes: told.bytes,
        sha256: told.sha256,
    };
    Ok((text, on))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **What failed with the runs before it is what is said**, but where they
    /// did not help.
    ///
    /// Perturbation: say the first always.
    #[test]
    fn the_second_cause_is_said_where_it_is_another() {
        let refused = |why: &str| Failed::Refused {
            reason: Some("run_not_held".to_owned()),
            why: why.to_owned(),
        };
        let said = the_cause(refused("first"), Failed::PastBounds);
        assert!(matches!(said, Failed::PastBounds));
        let said = the_cause(refused("first"), refused("again"));
        assert!(matches!(said, Failed::Refused { why, .. } if why == "first"));
    }
}
