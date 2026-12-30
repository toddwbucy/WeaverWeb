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
    text: String,
    pub sha256: String,
}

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

/// **The stream of `conversation` up to `turn`**, under a session name that no
/// other stream had ([`drawn`]).
/// The runs that hold its standing instructions, by the program's word, are
/// handed over with it.
pub async fn make(
    program: &Program,
    store: &Store,
    dir: &Path,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    session: String,
) -> Result<Stream, Failed> {
    let broke = |how: &str| {
        tracing::error!("a replay's stream was not made: {how}");
        Failed::Broke(how.to_owned())
    };
    let number = turn.strip_prefix("t-").and_then(|n| n.parse::<u64>().ok());
    let through = number.ok_or_else(|| broke("its turn has no number"))?;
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
    let text = made.await?.into_text();
    if text.is_empty() {
        return Err(broke("the program wrote nothing"));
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
    })
}
