//! **A replay's stream** (Spec 7.15), made by the analysis program itself from
//! a talk that nobody had, laid in the rig's trace store.

use std::time::Duration;

use serde_json::Value;

use crate::analysis::{Failed, Program};
use crate::analysis_tab_tests::{FIRST, SECOND, talked};
use crate::analysis_tests::installed;
use crate::conversations;
use crate::link::admin_service::sha256_hex;
use crate::replay_stream::{NOBODYS, Of, PART, Stream, make};
use crate::store::AgentId;
use crate::verbs_tests::Operated;

async fn made(o: &Operated, program: &Program, run: &str, turn: &str) -> Result<Stream, Failed> {
    let id: AgentId = o.karl.parse().unwrap();
    let store = o.rig.store();
    let found = conversations::called(store, &id, &[run.to_owned()]).await;
    let conversation = found.unwrap().remove(0);
    make(
        program,
        store,
        &o.rig.trace_store(),
        &id,
        Of {
            conversation: &conversation,
            turn,
            session: crate::replay_stream::drawn()?,
            plays_on: false,
        },
    )
    .await
}

fn whole(stream: &Stream) -> Vec<u8> {
    stream.parts().flatten().copied().collect()
}

/// The runs and turns that a stream names, each once, in their order.
fn held(stream: &Stream) -> Vec<(String, Option<String>)> {
    let text = String::from_utf8(whole(stream)).unwrap();
    let lines = text.lines().map(|line| serde_json::from_str(line).unwrap());
    let lines: Vec<Value> = lines.collect();
    assert_eq!(lines[0]["session"], stream.session.as_str());
    assert_eq!(lines.last().unwrap(), &serde_json::json!({}));
    let mut held = Vec::new();
    for event in &lines[1..lines.len() - 1] {
        let of = &event["envelope"];
        assert_eq!(of["session"], stream.session.as_str());
        let turn = of["turn"].as_str().map(str::to_owned);
        held.push((of["run"].as_str().unwrap().to_owned(), turn));
    }
    held.dedup();
    held
}

/// **The stream is the run up to the turn and no further**, under a name of
/// its own, with the earlier run that holds its standing instructions, and its
/// size and digest are of the bytes that cross.
///
/// Perturbation: hand the conversation over alone, and the program refuses it;
/// draw no name, and two streams stand under one; take one turn more; name the
/// digest of other bytes; or write the text where the stream is logged.
///
/// conforms: web-a-replays-stream-is-the-programs-and-stays-in-memory
#[tokio::test]
async fn a_stream_is_made_up_to_its_turn() {
    let Some(program) = installed("a_stream_is_made_up_to_its_turn") else {
        return;
    };
    let Some(o) = talked("a_stream_is_made_up_to_its_turn").await else {
        return;
    };
    let stream = made(&o, &program, SECOND, "t-1").await.unwrap();
    assert_eq!(
        (stream.source.session.as_str(), stream.source.run.as_str()),
        ("garden", SECOND)
    );
    assert_eq!(stream.source.through, 1);
    let bytes = whole(&stream);
    assert_eq!(bytes.len() as u64, stream.bytes());
    assert_eq!(sha256_hex(&bytes), stream.sha256);
    // Its opener, the runs with their turns, and the line that ends it.
    let of_first = (FIRST.to_owned(), None);
    let of_second = |turn: Option<&str>| (SECOND.to_owned(), turn.map(str::to_owned));
    let up_to_one = [of_first, of_second(None), of_second(Some("t-1"))];
    assert_eq!(held(&stream), up_to_one);

    // The model was asked nothing in turn 2, but its loop looked into the
    // tables, and the look is fed. The talk has a fourth.
    let longer = made(&o, &program, SECOND, "t-3").await.unwrap();
    let then = [of_second(Some("t-2")), of_second(Some("t-3"))];
    let up_to_three = [&up_to_one[..], &then].concat();
    assert_eq!(held(&longer), up_to_three);
    let again = made(&o, &program, SECOND, "t-1").await.unwrap();
    assert_ne!(again.session, stream.session);
    assert_eq!(again.session.len(), NOBODYS.len());
    assert!(!format!("{stream:?}").contains("tomatoes"));
}

/// **What cannot be made is the program's refusal or its end**, and never a
/// part of a stream.
///
/// Perturbation: read a number for a turn that has none.
///
/// conforms: web-a-replays-stream-is-the-programs-and-stays-in-memory
#[tokio::test]
async fn a_stream_that_is_not_made_says_why() {
    let Some(program) = installed("a_stream_that_is_not_made") else {
        return;
    };
    let Some(o) = talked("a_stream_that_is_not_made").await else {
        return;
    };
    let failed = made(&o, &program, SECOND, "t-9").await.unwrap_err();
    assert!(matches!(failed, Failed::Refused { .. }), "{failed:?}");
    let failed = made(&o, &program, SECOND, "nine").await.unwrap_err();
    assert!(matches!(failed, Failed::Broke(_)), "{failed:?}");
    let small = program.held_to(Duration::from_secs(30), 2048);
    let failed = made(&o, &small, SECOND, "t-3").await.unwrap_err();
    assert_eq!(failed, Failed::PastBounds);
}

/// Every part but the last is 1 MiB, and all of them are the stream.
///
/// Perturbation: cut parts of another size.
///
/// conforms: web-a-replays-stream-is-the-programs-and-stays-in-memory
#[test]
fn a_stream_is_cut_as_the_link_says() {
    for (bytes, parts) in [(1, 1), (PART, 1), (PART + 1, 2), (3 * PART, 3)] {
        let stream = Stream::of_text("x".repeat(bytes));
        assert_eq!(stream.parts().len(), parts, "{bytes}");
        let (last, full) = (stream.parts().last().unwrap(), stream.parts());
        assert!(full.take(parts - 1).all(|part| part.len() == PART));
        assert_eq!(last.len(), bytes - (parts - 1) * PART);
    }
}
