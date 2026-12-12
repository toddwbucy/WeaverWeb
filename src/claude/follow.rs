//! conforms: web-a-proposal-file-not-of-its-shape-is-kept-as-nothing
//!
//! **The server's follow of a turn** (Spec 2.16, migration `0052`): from
//! the send's commit to the run's end, the server reads the run's events
//! from weaver-claude, every [`FOLLOW_EVERY`] while the run runs and at once
//! while it answers more, and copies each into the store
//! (`store::claude_conversation`), so the transcript outlives
//! weaver-claude's memory of the run. At the run's end it writes the turn's
//! end, with the files the run's last answer listed, and the follow's
//! outcome together.
//!
//! **The follow is one audited act**, the server its principal and the turn
//! its target: its first record commits with the turn, its outcome with the
//! turn's end, `ok` where the run's end was read and `failed` where the run
//! was lost. Its reads are the act's own, each unrecorded, as a page's
//! re-reads of the store are; a person's asks stay one record each.
//!
//! **A run weaver-claude no longer holds is lost**: weaver-claude keeps its
//! runs in memory, so after it restarts it answers `unknown_run`, and the
//! turn ends `lost`. While weaver-claude cannot be reached the follow waits,
//! up to [`FOLLOW_AT_MOST`] between reads, since a service coming back
//! answers either the run or its loss. **A server's start takes up every
//! turn with no end** ([`resume`]), from the count of its events already
//! copied, so a restart of the server loses no event weaver-claude still
//! holds.
//!
//! **The test after a turn** (act of 2026-12-05, child 5d): once the end is
//! written, each draft pair the run wrote ([`pairs`]) is tested by
//! weaver-wire-test in the agent's folder, each test the server's own
//! audited act (`store::claude_conversation::TEST_ACTION`), its result
//! written with the act's outcome. A runner busy with another test is
//! asked again, and one not reached is asked again with the wait doubling,
//! up to [`TEST_TRIES`] asks; then the test is written `unanswered`. A
//! server stopped between a turn's end and its tests runs none of them.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::claude::asks::{Answer, Ask, ConsoleAsk, RunState, TestAsk, TestState, Written};
use crate::claude::client::Client;
use crate::claude::tester;
use crate::store::Store;
use crate::store::claude_conversation::{OpenTurn, TestRow, TurnEnd};

/// How many times a test after a turn is asked before it is written
/// `unanswered`.
pub const TEST_TRIES: u32 = 6;
/// The first wait before a test is asked again, doubling to
/// [`FOLLOW_AT_MOST`]: two seconds, and under test a twentieth of one.
pub const TEST_AGAIN: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(2)
};

/// **The draft pairs tested after a turn, and awaited before the next**:
/// the pairs among the files its end keeps
/// ([`crate::store::claude_conversation::end_files`]), so the tests run and
/// the send's wait count the same set.
pub fn scheduled(files: &[Written]) -> Vec<String> {
    pairs(crate::store::claude_conversation::end_files(files))
}

/// **The draft pairs a run wrote**: each `<name>.py` at the folder's root
/// whose `test_<name>.py` it wrote too, under a name the runner takes.
pub fn pairs(files: &[Written]) -> Vec<String> {
    let paths: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    paths
        .iter()
        .filter_map(|path| path.strip_suffix(".py"))
        .filter(|name| {
            !name.contains('/')
                && tester::is_draft_name(name)
                && paths.contains(format!("test_{name}.py").as_str())
        })
        .map(|name| (*name).to_owned())
        .collect()
}

/// How often a running turn's events are read: a second, and under test a
/// twentieth of one, so a test's turn ends within its bound.
pub const FOLLOW_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(1)
};
/// The longest wait between reads while weaver-claude cannot be reached or
/// the store cannot take a write.
pub const FOLLOW_AT_MOST: Duration = Duration::from_secs(10);

/// **Follow `turn` in a task of its own**, reading every `every`.
pub fn spawn(store: Store, client: Client, turn: OpenTurn, every: Duration) {
    tokio::spawn(follow(store, client, turn, every));
}

/// **Take up every turn with no end**, each in a task of its own: a
/// server's start. Answers how many were taken up.
pub async fn resume(store: &Store, client: &Client, every: Duration) -> anyhow::Result<usize> {
    let open = store.claude_open_turns().await?;
    let count = open.len();
    for turn in open {
        spawn(store.clone(), client.clone(), turn, every);
    }
    Ok(count)
}

fn end_of(state: RunState) -> Option<TurnEnd> {
    match state {
        RunState::Running => None,
        RunState::Done => Some(TurnEnd::Done),
        RunState::Failed => Some(TurnEnd::Failed),
        RunState::Cut => Some(TurnEnd::Cut),
        RunState::Stopped => Some(TurnEnd::Stopped),
    }
}

/// **The follow itself**, to the turn's end.
pub async fn follow(store: Store, client: Client, turn: OpenTurn, every: Duration) {
    let mut since = turn.events;
    let mut wait = every;
    loop {
        let ask = ConsoleAsk::Claude(Ask::Run {
            run: turn.run_id.clone(),
            since,
        });
        let (end, dropped, more, files) = match client.ask(&ask).await {
            Ok(Answer::Run {
                state,
                events,
                events_next,
                events_dropped,
                files,
                ..
            }) => {
                if !events.is_empty() {
                    if let Err(e) = store.claude_events(&turn.turn_id, since, &events).await {
                        tracing::error!(
                            "the events of {} from {since} were not copied, read again: {e:#}",
                            turn.turn_id
                        );
                        wait = (wait * 2).min(FOLLOW_AT_MOST);
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    since = events_next.max(since);
                }
                (end_of(state), events_dropped, !events.is_empty(), files)
            }
            Ok(Answer::Refused { word, .. }) if word == "unknown_run" => {
                (Some(TurnEnd::Lost), 0, false, Vec::new())
            }
            Ok(other) => {
                tracing::error!(
                    "weaver-claude answered the run of {} with another kind of answer: {other:?}",
                    turn.turn_id
                );
                wait = (wait * 2).min(FOLLOW_AT_MOST);
                tokio::time::sleep(wait).await;
                continue;
            }
            Err(unanswered) => {
                tracing::warn!(
                    "the run of {} was not read, read again: {unanswered}",
                    turn.turn_id
                );
                wait = (wait * 2).min(FOLLOW_AT_MOST);
                tokio::time::sleep(wait).await;
                continue;
            }
        };
        wait = every;
        match end {
            // **The end is written once every event is read**: an ended
            // run that answered events is read again at once.
            // A failed write is written again with the end read, never read
            // again: weaver-claude may let the ended run go meanwhile.
            Some(end) if !more => {
                // **A person's saves made while the run ran are not the
                // turn's** (the Planner's round on #440, 2026-12-12): taken
                // out before the end is written, so the turn's files, the
                // tests after it and the next send's wait never credit the
                // turn with a person's bytes.
                // The store read alone is retried, never the run, which
                // weaver-claude may let go once ended (the self-check of
                // 2026-12-12).
                let files = loop {
                    match store
                        .draft_writes_since_run(&turn.agent, &turn.run_id)
                        .await
                    {
                        Ok(by_hand) => {
                            break crate::store::draft_write::by_hand_removed(files, &by_hand);
                        }
                        Err(e) => {
                            tracing::error!(
                                "the saves during {} were not read, read again: {e:#}",
                                turn.turn_id
                            );
                            tokio::time::sleep(FOLLOW_AT_MOST).await;
                        }
                    }
                };
                let (proposed, state) = if end == TurnEnd::Lost {
                    (crate::store::loop_proposal::Outcome::None, None)
                } else {
                    (
                        proposal_of(&client, &turn, &files).await,
                        state_of(&client, &turn, &files).await,
                    )
                };
                loop {
                    match store
                        .claude_turn_end_read(
                            &turn,
                            end,
                            dropped,
                            &files,
                            &proposed,
                            state.as_ref(),
                        )
                        .await
                    {
                        Ok(landed) => {
                            if landed {
                                for draft in scheduled(&files) {
                                    test_after(&store, &client, &turn, &draft).await;
                                }
                            }
                            return;
                        }
                        Err(e) => {
                            tracing::error!(
                                "the end of {} was not written, written again: {e:#}",
                                turn.turn_id
                            );
                            tokio::time::sleep(FOLLOW_AT_MOST).await;
                        }
                    }
                }
            }
            Some(_) => {}
            None if more => {}
            None => tokio::time::sleep(every).await,
        }
    }
}

/// **Why a file the run listed was not read as it listed it.**
#[derive(Debug)]
enum Unread {
    /// The service answered its bytes not in base64.
    NotBase64,
    /// The service did not answer the read with the file.
    NotRead(String),
    /// The bytes read are not of the size and digest the run listed.
    Otherwise,
}

/// **A file the run's files list at the agent's folder's root, read once**
/// as the follow's own read: none where the run did not list it; its bytes
/// only where they are of the size and digest the run listed (CodeRabbit
/// on #370), so a file changed after the run ended is never taken.
async fn read_listed(
    client: &Client,
    turn: &OpenTurn,
    files: &[Written],
    path: &str,
) -> Option<Result<Vec<u8>, Unread>> {
    use base64::Engine as _;
    let listed = files.iter().find(|f| f.path == path)?;
    let ask = ConsoleAsk::Claude(Ask::Read {
        path: path.to_owned(),
        agent: Some(turn.agent.clone()),
    });
    let bytes = match client.ask(&ask).await {
        Ok(Answer::File { bytes, .. }) => {
            match base64::engine::general_purpose::STANDARD.decode(bytes.as_bytes()) {
                Ok(bytes) => bytes,
                Err(_) => return Some(Err(Unread::NotBase64)),
            }
        }
        Ok(Answer::Refused { word, .. }) => return Some(Err(Unread::NotRead(word))),
        other => return Some(Err(Unread::NotRead(format!("{other:?}")))),
    };
    let digest = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(&bytes))
    };
    let same = bytes.len() as u64 == listed.size
        && listed
            .sha256
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&digest));
    Some(if same {
        Ok(bytes)
    } else {
        Err(Unread::Otherwise)
    })
}

/// **The diagram a run proposed** (Spec 2.16 and 6.3, migrations `0061`
/// and `0067`): where the run's files list the one proposal file at the
/// agent's folder's root, it is read once ([`read_listed`]), and kept only
/// where it is of a proposal's shape (`store::loop_proposal::parse`) and of
/// the size and digest the run's files listed, with each label it left out
/// in words; a file not of the shape, read otherwise than listed, or one
/// the service does not answer, is refused with why, logged, and said on
/// the board, in the turn's box and to Claude Code at its next turn (the
/// operator's walk of 2026-12-10, item 8).
async fn proposal_of(
    client: &Client,
    turn: &OpenTurn,
    files: &[Written],
) -> crate::store::loop_proposal::Outcome {
    use crate::store::loop_object::Refused;
    use crate::store::loop_proposal::{
        CHANGED_AFTER, NOT_READ_BACK, Outcome, PROPOSAL_FILE, parse,
    };
    let Some(read) = read_listed(client, turn, files, PROPOSAL_FILE).await else {
        return Outcome::None;
    };
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(Unread::NotBase64) => {
            tracing::warn!(
                "the proposal of {} was answered not in base64; none is kept",
                turn.turn_id
            );
            return Outcome::Refused(NOT_READ_BACK.to_owned());
        }
        Err(Unread::NotRead(other)) => {
            tracing::warn!(
                "the proposal of {} was not read ({other}); none is kept",
                turn.turn_id
            );
            return Outcome::Refused(NOT_READ_BACK.to_owned());
        }
        Err(Unread::Otherwise) => {
            tracing::warn!(
                "the proposal of {} was read otherwise than its run listed it; none is kept",
                turn.turn_id
            );
            return Outcome::Refused(CHANGED_AFTER.to_owned());
        }
    };
    match parse(&bytes) {
        Ok(fresh) => Outcome::Kept {
            proposed: fresh.proposed,
            said: fresh.dropped,
        },
        Err(Refused(why)) => {
            tracing::warn!(
                "the proposal of {} is not of its shape, so none is kept: {why}",
                turn.turn_id
            );
            Outcome::Refused(why)
        }
    }
}

/// **The state drafts a run wrote** (Spec 6.4, migration `0069`): where the
/// run's files list `proposed-state.json` at the agent's folder's root, it
/// is read once ([`read_listed`]) and parsed
/// (`store::state_proposal::parse`); a file not of its shape, read
/// otherwise than listed, or one the service does not answer is refused
/// whole in Weaver Web's sentence, which the turn's end keeps for the page
/// and the next turn's facts. None where the run did not write it.
async fn state_of(
    client: &Client,
    turn: &OpenTurn,
    files: &[Written],
) -> Option<crate::store::state_proposal::ReadBack> {
    use crate::store::state_proposal::{PROPOSED_STATE_FILE, ReadBack, parse};
    let refused = |why: String| {
        tracing::warn!("the state file of {} is refused: {why}", turn.turn_id);
        Some(ReadBack::Refused(why))
    };
    match read_listed(client, turn, files, PROPOSED_STATE_FILE).await? {
        Ok(bytes) => match parse(&bytes) {
            Ok(items) => Some(ReadBack::Items(items)),
            Err(why) => refused(why),
        },
        Err(Unread::NotBase64 | Unread::NotRead(_)) => refused(format!(
            "{PROPOSED_STATE_FILE} could not be read back, so none of it was taken; it is at most 1 MiB."
        )),
        Err(Unread::Otherwise) => refused(format!(
            "{PROPOSED_STATE_FILE} changed after the run listed it, so none of it was taken."
        )),
    }
}

/// **The test of one draft after a turn**, the server's own audited act:
/// its first record, the runner asked, and the result written with the
/// act's outcome.
async fn test_after(store: &Store, client: &Client, turn: &OpenTurn, draft: &str) {
    let first = match store.claude_test_first(&turn.turn_id).await {
        Ok(first) => first,
        Err(e) => {
            tracing::error!(
                "the test of {draft} after {} was not recorded, and is not run: {e:#}",
                turn.turn_id
            );
            return;
        }
    };
    let ask = ConsoleAsk::Test(TestAsk::Test {
        draft: draft.to_owned(),
        agent: Some(turn.agent.clone()),
    });
    let mut wait = TEST_AGAIN;
    let mut row = None;
    let mut why = String::new();
    for _ in 0..TEST_TRIES {
        match client.ask(&ask).await {
            Ok(Answer::Tested {
                state,
                exit,
                millis,
                output,
                output_bytes,
                ..
            }) => {
                row = Some(TestRow {
                    draft: draft.to_owned(),
                    state: match state {
                        TestState::Passed => "passed",
                        TestState::Failed => "failed",
                        TestState::Cut => "cut",
                    }
                    .to_owned(),
                    exit,
                    millis: i64::try_from(millis).unwrap_or(i64::MAX),
                    output,
                    output_bytes: i64::try_from(output_bytes).unwrap_or(i64::MAX),
                    said: String::new(),
                });
                break;
            }
            Ok(Answer::Refused { word, message }) if word == "busy" => {
                why = format!("{word}: {message}");
            }
            Ok(Answer::Refused { word, message }) => {
                row = Some(refused(draft, "refused", format!("{word}: {message}")));
                break;
            }
            Ok(_) => {
                row = Some(refused(
                    draft,
                    "refused",
                    "weaver-wire-test answered with another kind of answer".to_owned(),
                ));
                break;
            }
            Err(unanswered) => why = unanswered.to_string(),
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(FOLLOW_AT_MOST);
    }
    let row = row.unwrap_or_else(|| {
        refused(
            draft,
            "unanswered",
            format!("weaver-wire-test was asked {TEST_TRIES} times and did not test it: {why}"),
        )
    });
    // **A result is written again until the store takes it**, never
    // dropped and never run again: the turn has its end, so no start takes
    // the test up.
    loop {
        match store.claude_test_end(&turn.turn_id, &first, &row).await {
            Ok(_) => return,
            Err(e) => {
                tracing::error!(
                    "the test of {draft} after {} was not written, written again: {e:#}",
                    turn.turn_id
                );
                tokio::time::sleep(FOLLOW_AT_MOST).await;
            }
        }
    }
}

fn refused(draft: &str, state: &str, said: String) -> TestRow {
    TestRow {
        draft: draft.to_owned(),
        state: state.to_owned(),
        exit: None,
        millis: 0,
        output: String::new(),
        output_bytes: 0,
        said,
    }
}
