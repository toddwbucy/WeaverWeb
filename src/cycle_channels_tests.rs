//! conforms: web-a-channels-conversation-is-shown-from-the-trace-and-set-by-person
//!
//! **A channel's conversation on the Loop lane** (Spec 6.5, act d): one row
//! per position the agent's stored `routes` rows hold, its conversation as
//! the window's latest serving run records it, a kept setting the record
//! does not show yet and an emptying; the set and the set-again asked of a
//! fake admin-con at the frame level through the real listener. No test
//! reaches an agent.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::cycle::{Recorded, channels};
use crate::host;
use crate::link::frames::{FromClient, ToClient, VerbFault, VerbOutcome, capability};
use crate::link::listener::AskPoint;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::prepare_rows_tests::nodes_named;
use crate::store::AgentId;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::surfaces::cycle_channels::{
    AGAIN_NOT_THE_FORM, ASKED_PENDING, CANNOT_TELL, CHANNELS_NOTE, FORM_REFUSED, LOCK_HELD,
    NO_CONVERSATION, NO_ROUTES, NO_RUN, NOT_A_CHANNEL, NOT_ASKED_YET, NOT_THE_FORM,
    NOTHING_TO_SET_AGAIN, ON_ITS_WAY, ONE_NOT_ASKED, ONE_UNANSWERED, SET_AGAIN, SET_NOT_KNOWN,
    SET_ONE, SETS_ANSWERED, SETS_NOT_ASKED, STILL_ASKED, rows, set_said,
};

/// The heading as the page draws it.
fn heading(what: &str) -> String {
    format!("<h1>{what}</h1>")
}
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying, operated_saying_with};

const CEILING: [&str; 2] = ["show", "set-conversation"];

async fn rig() -> Option<Operated> {
    operated_saying(&CEILING, &[capability::CONVERSATION]).await
}

/// The next frame admin-con receives, past any acknowledgement.
async fn next_frame(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// No frame but acknowledgements reaches admin-con within its bound.
async fn nothing_asked(c: &mut Connector) {
    while let Some(frame) = c.recv().await {
        assert!(
            matches!(frame, ToClient::Ack { .. }),
            "a frame left the server: {frame:?}"
        );
    }
}

/// The audit's rows naming the agent.
async fn audited(o: &Operated) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE target_id = $1")
        .bind(&o.karl)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

/// The agent's stored `routes` rows, one per position.
async fn routes(o: &Operated, positions: &[u64]) {
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let version = nodes_named(s, &o.bea, &karl, "Routed").await;
    for p in positions {
        let value = format!(
            r#"{{"position":{p},"caller_kind":"uid","caller":{},"loop":"main"}}"#,
            1000 + p
        );
        sqlx::query(
            "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
             removed, version_id, source, person_id, first_record) \
             VALUES ($1, 1, $2, 'routes', $3, $4, encode(sha256(convert_to($4, 'UTF8')), 'hex'), \
             octet_length($4), false, $5, 'typed', $6, $7)",
        )
        .bind(s.mint_key("sr").await.unwrap())
        .bind(&o.karl)
        .bind(p.to_string())
        .bind(&value)
        .bind(&version)
        .bind(&o.bea)
        .bind(s.mint_key("au").await.unwrap())
        .execute(&s.pool)
        .await
        .unwrap();
    }
}

fn event(
    seq: u64,
    run: &str,
    turn: Option<u64>,
    kind: &str,
    payload: serde_json::Value,
) -> TraceEvent {
    let mut raw = serde_json::json!({ "run": run, "sequence": seq, "kind": kind,
        "wall_ms": 900 + seq, "payload": payload });
    if let Some(t) = turn {
        raw["turn"] = t.into();
    }
    TraceEvent {
        seq,
        mark: None,
        run: Some(run.into()),
        turn: turn.map(|t| t.to_string()),
        kind: Some(kind.into()),
        raw,
        replayed: false,
    }
}

fn load(seq: u64, run: &str) -> TraceEvent {
    event(seq, run, None, "load", serde_json::json!({ "loops": [] }))
}

fn set(seq: u64, run: &str, channel: u64, conversation: Option<&str>) -> TraceEvent {
    event(
        seq,
        run,
        None,
        "conversation.set",
        serde_json::json!({ "channel": channel, "conversation": conversation, "uid": 0 }),
    )
}

/// A `turn.started` of `route`; `conversation` absent where `None`.
fn started(
    seq: u64,
    run: &str,
    turn: u64,
    route: u64,
    conversation: Option<Option<&str>>,
) -> TraceEvent {
    let mut payload = serde_json::json!({ "source": { "route": route } });
    if let Some(c) = conversation {
        payload["conversation"] = serde_json::json!(c);
    }
    event(seq, run, Some(turn), "turn.started", payload)
}

fn ingest(o: &Operated, events: Vec<TraceEvent>) {
    for e in events {
        o.rig.listener.windows().ingest(&o.karl, e);
    }
}

async fn column(o: &Operated, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/cycle?open=channels", o.karl),
        None,
        session,
    )
    .await;
    (status, decoded(&page))
}

/// The row of `channel` in a drawn column, or none.
fn row(page: &str, channel: u64) -> Option<String> {
    let start = page.find(&format!("<dt>Channel</dt><dd>{channel}</dd>"))?;
    let end = page[start..].find("</dl>")?;
    Some(page[start..start + end].to_owned())
}

fn on_record(page: &str, channel: u64) -> String {
    let r = row(page, channel).unwrap_or_else(|| panic!("no row of channel {channel}: {page}"));
    let at = r
        .find("<dt>On the record</dt><dd>")
        .expect("the record's line")
        + 26;
    r[at..at + r[at..].find("</dd>").unwrap()].to_owned()
}

/// `session`'s post to the channels' `path`, as its own task.
fn posted(
    o: &Operated,
    session: &str,
    path: &str,
    form: Option<String>,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri) = (
        o.rig.app.clone(),
        session.to_owned(),
        format!("/agents/{}/cycle/channels/{path}", o.karl),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, form, &session).await })
}

fn ran(exit: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: "set-conversation".into(),
        agent: "karl".into(),
        exit_code: Some(exit),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// The next set admin-con receives, answered: kept at `next_load` where
/// `kept`, else refused `invocation_in_flight`. What it named.
async fn answered(o: &mut Operated, kept: bool) -> (u64, Option<String>) {
    let (id, channel, conversation) = match next_frame(&mut o.admin_con).await {
        ToClient::SetConversation {
            id,
            channel,
            conversation,
            ..
        } => (id, channel, conversation),
        other => panic!("expected a set, got {other:?}"),
    };
    let outcome = if kept {
        ran(
            0,
            serde_json::json!({"kind": "conversation_kept", "channel": channel,
                "conversation": conversation, "at": "next_load"}),
        )
    } else {
        ran(1, serde_json::json!({"kind": "invocation_in_flight"}))
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome),
            error: None,
        })
        .await;
    (channel, conversation)
}

/// `bea` sets `channel` to `conversation` through the form, admin answering
/// as `kept` says; the answer page.
async fn set_by_form(o: &mut Operated, channel: u64, conversation: &str, kept: bool) -> String {
    let asked = posted(
        o,
        &o.bea_session.clone(),
        "set",
        Some(format!("channel={channel}&conversation={conversation}")),
    );
    let (sent, named) = answered(o, kept).await;
    assert_eq!(
        (sent, named.as_deref()),
        (channel, Some(conversation).filter(|c| !c.is_empty()))
    );
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// An emptying act of `line` answered `ok`, as a person's ask leaves it.
async fn emptied(o: &Operated, line: &str) {
    let s = o.rig.store();
    let first = s
        .audit_first(
            Principal::Person {
                person_id: &o.bea,
                method: PersonMethod::Session,
            },
            Target::Agent(&o.karl),
            line,
        )
        .await
        .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
}

/// **The channels are the routes' positions and nothing else** (Spec 6.5,
/// act d; the operator's answer 3 of 2026-12-17): a set the trace records
/// of a channel no `routes` row holds is not drawn; an agent with no routes
/// says it has no channel; drawing the column asks nothing and writes no
/// record; an agent without a grant answers as an unknown one.
///
/// Perturbation (measured 2026-12-18): draw the channels from the trace's
/// sets, and channel 9 is drawn.
#[tokio::test]
async fn the_channels_are_the_routes_positions_and_nothing_else() {
    let Some(mut o) = rig().await else { return };
    let (status, page) = column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(NO_ROUTES), "{page}");
    assert!(!page.contains("/cycle/channels/set\""), "{page}");

    routes(&o, &[0, 4]).await;
    ingest(
        &o,
        vec![
            load(0, "r1"),
            set(1, "r1", 0, Some("a")),
            set(2, "r1", 9, Some("z")),
        ],
    );
    let before = audited(&o).await;
    let (status, page) = column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(CHANNELS_NOTE), "{page}");
    assert_eq!(on_record(&page, 0), "a");
    assert_eq!(on_record(&page, 4), NO_CONVERSATION);
    assert!(row(&page, 9).is_none(), "{page}");
    assert!(!page.contains(NO_ROUTES), "{page}");
    nothing_asked(&mut o.admin_con).await;
    assert_eq!(audited(&o).await, before);

    let (_dan, dan_session) =
        signed_in(&o.rig.app, o.rig.store(), &mut authenticator(), "dan").await;
    let (status, _) = column(&o, &dan_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **A channel's conversation is the serving run's last word of it** (Spec
/// 6.5, act d; the trace Spec's section 3): the run's opening sets, a later
/// change, a turn's `conversation` (`null` clears, an absent member says
/// nothing); a later `Seeding` run, which serves no turn, is passed over.
///
/// Perturbation (measured 2026-12-18): keep each channel's first word, and
/// channel 0 reads `a`.
#[tokio::test]
async fn the_conversation_is_the_serving_runs_last_word() {
    let Some(o) = rig().await else { return };
    routes(&o, &[0, 4, 5]).await;
    ingest(
        &o,
        vec![
            load(0, "r1"),
            set(1, "r1", 0, Some("a")),
            set(2, "r1", 4, Some("b")),
            set(3, "r1", 5, Some("e")),
            set(4, "r1", 0, Some("c")),
            started(5, "r1", 1, 4, Some(None)),
            started(6, "r1", 2, 0, None),
            started(7, "r1", 3, 5, Some(Some("f"))),
        ],
    );
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(
        on_record(&page, 0),
        "c",
        "a later change, a turn naming nothing"
    );
    assert_eq!(on_record(&page, 4), NO_CONVERSATION, "a turn's null");
    assert_eq!(on_record(&page, 5), "f", "a turn's conversation");

    ingest(
        &o,
        vec![
            load(8, "r2"),
            event(
                9,
                "r2",
                None,
                "state.clear",
                serde_json::json!({ "tables": ["routes"] }),
            ),
            event(
                10,
                "r2",
                None,
                "state.write",
                serde_json::json!({ "key": "routes" }),
            ),
        ],
    );
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(on_record(&page, 0), "c", "the Seeding run passed over");
}

/// **What the record cannot tell is said so** (Spec 6.5, act d): with no
/// serving run in the window, that there is none; a channel the run's
/// opening does not name has no conversation; a run whose opening has left
/// the window cannot be told, never "no conversation".
///
/// Perturbation (measured 2026-12-18): read a run with no load in the
/// window as having none, and the channel says "no conversation". Measured
/// 2026-12-19: take only a `turn.started` for a run's sign, and a
/// `conversation.set` alone is said no run; draw a kept setting only beside
/// a record, and it is not said where the record cannot tell; drop
/// `seeding_mark`'s turn test, and the serving run with a turn's write is
/// taken for a `Seeding` run. Read only the serving run, and r2's set
/// after r1's `load` shows r1's `a`; take a set with no `conversation`
/// member for a `null`, and it clears the channel.
#[tokio::test]
async fn what_the_record_cannot_tell_is_said_so() {
    let Some(o) = rig().await else { return };
    routes(&o, &[0, 4]).await;
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(on_record(&page, 0), NO_RUN);

    ingest(&o, vec![load(0, "r1"), set(1, "r1", 0, Some("a"))]);
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(on_record(&page, 4), NO_CONVERSATION);

    let gone = channels(&[started(40, "r0", 7, 0, None)]);
    assert_eq!(gone, Recorded::Gone);
    let drawn = rows(&BTreeSet::from([0, 4]), &gone, &BTreeMap::new(), None);
    assert!(
        drawn.iter().all(|r| r.recorded == CANNOT_TELL),
        "{:?}",
        drawn.iter().map(|r| &r.recorded).collect::<Vec<_>>()
    );
    assert_eq!(channels(&[]), Recorded::NoRun);

    // **A run's tail without its `load`**: a `conversation.set` alone, or a
    // long turn's later records, cannot tell either (the Planner's read of
    // #484); a `Seeding` run's records alone are no serving run.
    assert_eq!(channels(&[set(41, "r0", 0, Some("a"))]), Recorded::Gone);
    assert_eq!(
        channels(&[event(
            42,
            "r0",
            Some(7),
            "message.user",
            serde_json::json!({})
        )]),
        Recorded::Gone
    );
    assert_eq!(
        channels(&[event(
            43,
            "s0",
            None,
            "state.write",
            serde_json::json!({"key": "k"})
        )]),
        Recorded::NoRun
    );

    // **A later run whose `load` has left the window** (CodeRabbit on
    // #484): r2's set after r1's `load`, past a discontinuity, cannot be
    // told; a `Seeding` run's records after it leave r1 read.
    assert_eq!(
        channels(&[
            load(60, "r1"),
            set(61, "r1", 0, Some("a")),
            set(63, "r2", 0, Some("b")),
        ]),
        Recorded::Gone
    );
    match channels(&[
        load(70, "r1"),
        set(71, "r1", 0, Some("a")),
        event(
            72,
            "s1",
            None,
            "state.write",
            serde_json::json!({"key": "k"}),
        ),
    ]) {
        Recorded::Run { run, channels } => {
            assert_eq!(run, "r1");
            assert_eq!(channels.get(&0), Some(&Some("a".to_owned())));
        }
        other => panic!("expected r1, got {other:?}"),
    }

    // **A set with no `conversation` member says nothing**; a `null`
    // clears.
    let absent = event(
        82,
        "r1",
        None,
        "conversation.set",
        serde_json::json!({"channel": 0, "uid": 0}),
    );
    match channels(&[load(80, "r1"), set(81, "r1", 0, Some("a")), absent]) {
        Recorded::Run { channels, .. } => {
            assert_eq!(channels.get(&0), Some(&Some("a".to_owned())));
        }
        other => panic!("expected the run, got {other:?}"),
    }
    match channels(&[
        load(90, "r1"),
        set(91, "r1", 0, Some("a")),
        set(92, "r1", 0, None),
    ]) {
        Recorded::Run { channels, .. } => assert_eq!(channels.get(&0), Some(&None)),
        other => panic!("expected the run, got {other:?}"),
    }

    // **A serving run's turn writes** do not mark it `Seeding`: its
    // opening is read.
    match channels(&[
        load(50, "r1"),
        event(
            51,
            "r1",
            Some(1),
            "state.write",
            serde_json::json!({"key": "k"}),
        ),
        set(52, "r1", 0, Some("a")),
    ]) {
        Recorded::Run { channels, .. } => {
            assert_eq!(channels.get(&0), Some(&Some("a".to_owned())));
        }
        other => panic!("expected the run, got {other:?}"),
    }

    // **A kept setting where the record cannot tell** is said, as one the
    // record cannot confirm.
    let at = chrono::Utc::now();
    let kept = BTreeMap::from([(0, (Some("b".to_owned()), at))]);
    for recorded in [Recorded::Gone, Recorded::NoRun] {
        let drawn = rows(&BTreeSet::from([0]), &recorded, &kept, None);
        let line = drawn[0].kept.clone().unwrap_or_default();
        assert!(line.starts_with("kept b at "), "{line}");
        assert!(line.contains("cannot confirm"), "{line}");
    }
}

/// **A kept setting shows until the record shows it** (Spec 6.5, act d;
/// the contract's section 8.19): a set admin keeps at `next_load` is said
/// beside the run's record, and once a load's opening records it, is not.
///
/// Perturbation (measured 2026-12-18): say the kept setting whatever the
/// record shows, and it stands beside the load that took it.
#[tokio::test]
async fn a_kept_setting_shows_until_the_record_shows_it() {
    let Some(mut o) = rig().await else { return };
    routes(&o, &[0]).await;
    ingest(&o, vec![load(0, "r1"), set(1, "r1", 0, Some("a"))]);
    let page = set_by_form(&mut o, 0, "b", true).await;
    assert!(
        page.contains("Channel 0: kept b: it holds from the next load"),
        "{page}"
    );
    assert!(page.contains(CHANNELS_NOTE), "{page}");
    assert!(page.contains(&heading(SET_ONE)), "{page}");

    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(on_record(&page, 0), "a");
    let r = row(&page, 0).unwrap();
    assert!(r.contains("<dt>Kept</dt><dd>kept b at "), "{r}");

    ingest(&o, vec![load(2, "r2"), set(3, "r2", 0, Some("b"))]);
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(on_record(&page, 0), "b");
    assert!(!row(&page, 0).unwrap().contains("<dt>Kept</dt>"), "{page}");
}

/// **An emptying marks each kept channel and set-again asks its last kept
/// conversation** (Spec 6.5, act d; the operator's answers Q1 and Q2 of
/// 2026-12-18): after a `restore` answered `ok`, each channel whose last
/// set was kept is said emptied and the button is drawn; pressed, it asks
/// each such channel's last kept conversation, one at a time, never a set
/// admin refused, a refusal of one not stopping the next and said in the
/// contract's words; the channel set again is no longer emptied.
///
/// Perturbation (measured 2026-12-18): read the last set whether or not it
/// was kept, and channel 5's last kept conversation is said to be the
/// refused `x`.
/// Measured 2026-12-20: head every answer as set again, and this page,
/// whose channel 4 was not kept, is headed so (#486's review).
#[tokio::test]
async fn an_emptying_is_said_and_set_again_asks_each_last_kept() {
    let Some(mut o) = rig().await else { return };
    routes(&o, &[0, 4, 5]).await;
    ingest(&o, vec![load(0, "r1")]);
    set_by_form(&mut o, 0, "a", true).await;
    set_by_form(&mut o, 0, "b", true).await;
    set_by_form(&mut o, 4, "c", true).await;
    set_by_form(&mut o, 5, "y", true).await;
    let page = set_by_form(&mut o, 5, "x", false).await;
    assert!(page.contains(LOCK_HELD), "{page}");
    let (_, page) = column(&o, &o.bea_session).await;
    assert!(!page.contains("/cycle/channels/set-again"), "{page}");

    emptied(&o, "restore").await;
    let (_, page) = column(&o, &o.bea_session).await;
    for (channel, last) in [(0, "b"), (4, "c"), (5, "y")] {
        let r = row(&page, channel).unwrap();
        assert!(r.contains("emptied by restore at "), "{r}");
        assert!(
            r.contains(&format!("its last kept conversation was {last}")),
            "{r}"
        );
    }
    assert!(page.contains("/cycle/channels/set-again"), "{page}");

    let asked = posted(&o, &o.bea_session.clone(), "set-again", None);
    assert_eq!(answered(&mut o, true).await, (0, Some("b".into())));
    assert_eq!(answered(&mut o, false).await, (4, Some("c".into())));
    assert_eq!(answered(&mut o, true).await, (5, Some("y".into())));
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("Channel 0: kept b"), "{page}");
    assert!(
        page.contains(&format!("Channel 4: not kept: {LOCK_HELD}")),
        "{page}"
    );
    assert!(page.contains("Channel 5: kept y"), "{page}");
    // **A set not kept is never headed as set** (#486's review).
    assert!(page.contains(&heading(SETS_ANSWERED)), "{page}");
    assert!(!page.contains(&heading(SET_AGAIN)), "{page}");
    nothing_asked(&mut o.admin_con).await;

    let (_, page) = column(&o, &o.bea_session).await;
    assert!(!row(&page, 0).unwrap().contains("emptied"), "{page}");
    assert!(
        row(&page, 4).unwrap().contains("emptied by restore"),
        "{page}"
    );
}

/// **The set is drawn by its grant and a bad one asks nothing** (Spec 6.5,
/// act d): the observer's column offers no set and no set-again, and its
/// post is refused with its one record and nothing sent; a channel no
/// route holds, a conversation out of the grammar and a form of another
/// shape (a field the form does not carry, a body on set-again) are 400,
/// drawn on the framed page with the way back, with no frame and no
/// record, from a person with no grant too; and set-again with nothing
/// emptied is the same.
///
/// Perturbation (measured 2026-12-18): draw the set whatever the grants,
/// and the observer's column offers it. Measured 2026-12-19: judge the
/// channel whatever the grants, and the observer's set of channel 7 is 400
/// with no record. Take a field the set's form does
/// not carry, or a body on set-again, and the set is asked or set-again
/// says nothing was emptied (measured 2026-12-19).
#[tokio::test]
async fn the_set_is_drawn_by_its_grant_and_a_bad_one_asks_nothing() {
    let Some(mut o) = rig().await else { return };
    routes(&o, &[0]).await;
    let s = o.rig.store().clone();
    let (_, page) = column(&o, &o.bea_session).await;
    assert!(page.contains("/cycle/channels/set\""), "{page}");

    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, page) = column(&o, &cat_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(row(&page, 0).is_some(), "{page}");
    assert!(!page.contains("/cycle/channels/set"), "{page}");

    let (_dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let before = audited(&o).await;
    let bea = o.bea_session.clone();
    for (who, path, form, expected) in [
        (&bea, "set", "channel=7&conversation=a", NOT_A_CHANNEL),
        (&bea, "set", "channel=0&conversation=a%20b", NOT_THE_FORM),
        (&bea, "set", "channel=zero&conversation=a", NOT_THE_FORM),
        (&bea, "set", "conversation=a", NOT_THE_FORM),
        (
            &bea,
            "set",
            "channel=0&conversation=a&extra=1",
            NOT_THE_FORM,
        ),
        (&bea, "set-again", "x=1", AGAIN_NOT_THE_FORM),
        (&bea, "set-again", "", NOTHING_TO_SET_AGAIN),
        // **A person with no grant meets the same 400** and writes no
        // record: the form is judged before the grant is looked at.
        (
            &dan_session,
            "set",
            "channel=0&conversation=a%20b",
            NOT_THE_FORM,
        ),
        (&dan_session, "set-again", "x=1", AGAIN_NOT_THE_FORM),
    ] {
        let sent = (!form.is_empty()).then(|| form.to_owned());
        let (status, _, body) = posted(&o, who, path, sent).await.unwrap();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {form}: {body}");
        crate::surfaces::assert_framed(&body);
        let body = decoded(&body);
        assert!(body.contains(FORM_REFUSED), "{path} {form}: {body}");
        assert!(body.contains(expected), "{path} {form}: {body}");
        assert!(body.contains("?open=channels"), "{path} {form}: {body}");
    }
    assert_eq!(audited(&o).await, before);
    nothing_asked(&mut o.admin_con).await;

    let (status, _, _) = posted(
        &o,
        &cat_session,
        "set",
        Some("channel=0&conversation=a".into()),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(audited(&o).await, before + 1);
    nothing_asked(&mut o.admin_con).await;

    // **A channel no route holds is judged only where the person may
    // set**: the observer's set of channel 7 is refused by the grant, with
    // its one record, as channel 0's is.
    let (status, _, _) = posted(
        &o,
        &cat_session,
        "set",
        Some("channel=7&conversation=a".into()),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(audited(&o).await, before + 2);
    nothing_asked(&mut o.admin_con).await;
}

/// The next set admin-con receives, answered `outcome`, or `error` where
/// none. What it named.
async fn replied(
    o: &mut Operated,
    outcome: Option<VerbOutcome>,
    error: Option<VerbFault>,
) -> (u64, Option<String>) {
    let (id, channel, conversation) = match next_frame(&mut o.admin_con).await {
        ToClient::SetConversation {
            id,
            channel,
            conversation,
            ..
        } => (id, channel, conversation),
        other => panic!("expected a set, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb { id, outcome, error })
        .await;
    (channel, conversation)
}

/// A kept set of `channel` to `conversation`, as an `ok` answer leaves it,
/// written straight into the store.
async fn kept_set(o: &Operated, channel: u64, conversation: &str) {
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let first = s
        .audit_first(
            Principal::Person {
                person_id: &o.bea,
                method: PersonMethod::Session,
            },
            Target::Agent(&o.karl),
            "set-conversation",
        )
        .await
        .unwrap();
    s.record_conversation_set(&first, &karl, &o.bea, channel, Some(conversation))
        .await
        .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
}

/// **The kept and the emptying are read at one snapshot** (CodeRabbit on
/// #484): an emptying and a later keep that land between the two reads are
/// neither of them read, so set-again never sets an older conversation
/// where a newer was kept after the emptying.
///
/// Perturbation (measured 2026-12-19): read at `READ COMMITTED`, and the
/// emptying is read without the keep after it.
#[tokio::test]
async fn the_kept_and_the_emptying_are_read_at_one_snapshot() {
    let Some(o) = rig().await else { return };
    let karl: AgentId = o.karl.parse().unwrap();
    kept_set(&o, 0, "a").await;
    let (reached_tx, reached) = tokio::sync::oneshot::channel();
    let (go, go_rx) = tokio::sync::oneshot::channel();
    let store = o.rig.store().clone();
    let read = tokio::spawn({
        let karl = karl.clone();
        async move {
            store
                .kept_and_emptying_held(&karl, Some((reached_tx, go_rx)))
                .await
                .unwrap()
        }
    });
    reached.await.unwrap();
    emptied(&o, "install-state").await;
    kept_set(&o, 0, "b").await;
    go.send(()).unwrap();
    let read = read.await.unwrap();
    assert_eq!(read.emptying, None, "{read:?}");
    assert_eq!(read.kept.len(), 1, "{read:?}");
    assert_eq!(
        read.kept[0].0.conversation.as_deref(),
        Some("a"),
        "{read:?}"
    );

    // Read again, both are read.
    let read = o.rig.store().kept_and_emptying(&karl).await.unwrap();
    assert_eq!(
        read.emptying.as_ref().map(|(line, _)| line.as_str()),
        Some("install-state")
    );
    assert_eq!(
        read.kept[0].0.conversation.as_deref(),
        Some("b"),
        "{read:?}"
    );
}

/// **admin's answer to a set, said by its exit** (Spec 6.5, act d; the
/// contract's section 8.19): kept at exit 0, from the channel's next turn
/// or from the next load; refused at exit 1, `invocation_in_flight` with
/// the lock's sentence and any other in admin's words; and at any other
/// exit, or none, not known.
///
/// Perturbation (measured 2026-12-19): say "not kept" at every exit but 0,
/// and exit 2 is said refused.
#[test]
fn a_sets_answer_is_said_by_its_exit() {
    let at = |exit: Option<i32>, answer: serde_json::Value| {
        let mut o = ran(0, answer);
        o.exit_code = exit;
        set_said(&o, Some("a"))
    };
    let kept = |when: &str| serde_json::json!({"kind": "conversation_kept", "at": when});
    assert_eq!(
        at(Some(0), kept("next_turn")),
        "kept a: it holds from the channel's next turn"
    );
    assert_eq!(
        at(Some(0), kept("next_load")),
        "kept a: it holds from the next load"
    );
    let busy = at(Some(1), serde_json::json!({"kind": "invocation_in_flight"}));
    assert!(
        busy.starts_with(&format!(
            "not kept: {LOCK_HELD} (admin's refusal, in its words: "
        )),
        "{busy}"
    );
    let other = at(Some(1), serde_json::json!({"kind": "no_such_channel"}));
    assert!(
        other.starts_with("not kept: admin's refusal, in its words: "),
        "{other}"
    );
    assert!(other.contains("no_such_channel"), "{other}");
    for exit in [Some(2), Some(64), None] {
        let said = at(exit, serde_json::json!({"kind": "conversation_kept"}));
        assert!(said.starts_with(SET_NOT_KNOWN), "{exit:?}: {said}");
        assert!(!said.contains("not kept"), "{exit:?}: {said}");
    }
}

/// **Sent and not confirmed is 502, and a set past the wait is 202**
/// (Spec 6.5, act d, as the loops' asks): a set admin-con answers
/// `unknown` is said sent and not confirmed beside its channel, and the
/// page is 502; a set not answered within the silence bound is 202, the
/// page naming each channel as it stands, and the asks run on past it: the held
/// set answered late is kept and the next channel is asked and kept.
///
/// Perturbation (measured 2026-12-19): answer 200 where every set was
/// unconfirmed, and the page is not 502; name no channel on the pending
/// page, and channel 0 is not named; cancel the sets' task at the silence
/// bound (CodeRabbit on #484), and channel 4 is never asked.
#[tokio::test]
async fn sent_and_not_confirmed_is_502_and_past_the_wait_202() {
    let Some(mut o) = rig().await else { return };
    routes(&o, &[0]).await;
    let asked = posted(
        &o,
        &o.bea_session.clone(),
        "set",
        Some("channel=0&conversation=a".into()),
    );
    replied(
        &mut o,
        None,
        Some(VerbFault {
            kind: VerbFault::UNKNOWN.into(),
            message: "the answer was lost".into(),
        }),
    )
    .await;
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains("Channel 0: sent and not confirmed"), "{page}");
    assert!(page.contains(&heading(ONE_UNANSWERED)), "{page}");

    let Some(mut o) = operated_saying_with(
        &CEILING,
        &[capability::CONVERSATION],
        std::time::Duration::from_secs(4),
    )
    .await
    else {
        return;
    };
    routes(&o, &[0, 4]).await;
    kept_set(&o, 0, "a").await;
    kept_set(&o, 4, "c").await;
    emptied(&o, "restore").await;
    let mut asked = posted(&o, &o.bea_session.clone(), "set-again", None);
    let held = match next_frame(&mut o.admin_con).await {
        ToClient::SetConversation { id, channel, .. } => {
            assert_eq!(channel, 0);
            id
        }
        other => panic!("expected a set, got {other:?}"),
    };
    let (status, _, page) = past_the_wait(&mut o, &mut asked).await;
    let page = decoded(&page);
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    assert!(page.contains(&heading(STILL_ASKED)), "{page}");
    for (channel, line) in [(0, ASKED_PENDING), (4, NOT_ASKED_YET)] {
        assert!(
            page.contains(&format!("Channel {channel}: {line}")),
            "{page}"
        );
    }

    // **The asks run on past the 202** (CodeRabbit on #484): the held set
    // answered late is kept, and the next channel is asked and kept.
    o.admin_con
        .send(FromClient::Verb {
            id: held,
            outcome: Some(ran(
                0,
                serde_json::json!({"kind": "conversation_kept", "channel": 0,
                    "conversation": "a", "at": "next_load"}),
            )),
            error: None,
        })
        .await;
    assert_eq!(answered(&mut o, true).await, (4, Some("c".into())));
    let karl: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let read = o.rig.store().kept_and_emptying(&karl).await.unwrap();
        let (_, emptied_at) = read.emptying.clone().unwrap();
        let after: Vec<u64> = read
            .kept
            .iter()
            .filter(|(_, at)| *at > emptied_at)
            .map(|(k, _)| k.channel)
            .collect();
        if after == [0, 4] {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "kept after the emptying: {after:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// The answer of a post whose wait ends first, admin-con kept alive past
/// the silence bound.
async fn past_the_wait(
    o: &mut Operated,
    asked: &mut tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    loop {
        tokio::select! {
            done = &mut *asked => break done.unwrap(),
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                o.admin_con.send(FromClient::Heartbeat).await;
            }
        }
    }
}

/// An agent of three channels, each emptied with a conversation kept
/// before it, under a short silence bound.
async fn three_emptied() -> Option<Operated> {
    let o = operated_saying_with(
        &CEILING,
        &[capability::CONVERSATION],
        std::time::Duration::from_secs(4),
    )
    .await?;
    routes(&o, &[0, 4, 5]).await;
    for (channel, conversation) in [(0, "a"), (4, "c"), (5, "y")] {
        kept_set(&o, channel, conversation).await;
    }
    emptied(&o, "restore").await;
    Some(o)
}

/// **The page past the wait says each channel as it stands** (Spec 6.5,
/// act d; issue #485): the answered one its line, the one sent and not
/// answered that it is asked, the one not sent that it is not asked yet.
/// The held set answered after the page is out, the third is asked still.
///
/// Perturbation: say every channel asked and unanswered on that page, and
/// channel 0's answer and channel 5's wait are lost.
#[tokio::test]
async fn past_the_wait_each_channel_is_said_as_it_stands() {
    let Some(mut o) = three_emptied().await else {
        return;
    };
    let mut asked = posted(&o, &o.bea_session.clone(), "set-again", None);
    assert_eq!(answered(&mut o, true).await, (0, Some("a".into())));
    let (held, channel) = match next_frame(&mut o.admin_con).await {
        ToClient::SetConversation { id, channel, .. } => (id, channel),
        other => panic!("expected a set, got {other:?}"),
    };
    assert_eq!(channel, 4);
    let (status, _, page) = past_the_wait(&mut o, &mut asked).await;
    let page = decoded(&page);
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    assert!(page.contains(&heading(STILL_ASKED)), "{page}");
    for line in [
        "Channel 0: kept a: it holds from the next load".to_owned(),
        format!("Channel 4: {ASKED_PENDING}"),
        format!("Channel 5: {NOT_ASKED_YET}"),
    ] {
        assert!(page.contains(&line), "{line}: {page}");
    }
    o.admin_con
        .send(FromClient::Verb {
            id: held,
            outcome: Some(ran(
                0,
                serde_json::json!({"kind": "conversation_kept", "channel": 4,
                    "conversation": "c", "at": "next_load"}),
            )),
            error: None,
        })
        .await;
    assert_eq!(answered(&mut o, true).await, (5, Some("y".into())));
}

/// **A channel is asked from its set's enqueue, not from the task's coming
/// to it** (Spec 6.5, act d; issue #485): the second channel's ask held
/// before its enqueue past the wait, the page says that it was not known if it
/// was sent, and the third, not come to, is not asked yet.
///
/// Perturbations: mark a channel asked before its ask is taken to the
/// listener, and channel 4 is said asked with nothing sent for it; do not mark
/// it on its way, and it is said that nothing was sent, which nobody knows.
#[tokio::test]
async fn a_set_not_yet_enqueued_is_not_said_asked() {
    let Some(mut o) = three_emptied().await else {
        return;
    };
    let mut asked = posted(&o, &o.bea_session.clone(), "set-again", None);
    let first = match next_frame(&mut o.admin_con).await {
        ToClient::SetConversation { id, channel, .. } => {
            assert_eq!(channel, 0);
            id
        }
        other => panic!("expected a set, got {other:?}"),
    };
    // The next ask stops short of its enqueue, never released.
    let (reached, _release) = o.rig.listener.pause_ask_at(AskPoint::BeforeHold);
    o.admin_con
        .send(FromClient::Verb {
            id: first,
            outcome: Some(ran(
                0,
                serde_json::json!({"kind": "conversation_kept", "channel": 0,
                    "conversation": "a", "at": "next_load"}),
            )),
            error: None,
        })
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(4), reached.notified())
        .await
        .expect("the second channel's ask was taken to the listener");
    let (status, _, page) = past_the_wait(&mut o, &mut asked).await;
    let page = decoded(&page);
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    for (channel, said) in [(4, ON_ITS_WAY), (5, NOT_ASKED_YET)] {
        assert!(
            page.contains(&format!("Channel {channel}: {said}")),
            "{page}"
        );
    }
}

/// **A refusal of set-again's first channel lists every channel** (Spec
/// 6.5, act d): where the listener refuses a set for a reason but an
/// unknown agent or a server's fault (here the ceiling lacks the line), it
/// is said beside its channel and the next is asked; the page takes the
/// refusal's status.
///
/// Perturbation (measured 2026-12-19): return at the first refusal, as
/// before, and channel 4 is not listed.
/// Measured 2026-12-20: head a single set by set-again's headings, and its
/// refusal says the channels were not set again (#486's review round 2).
#[tokio::test]
async fn a_refusal_of_set_agains_first_channel_lists_them_all() {
    let Some(mut o) = operated_saying(&["show"], &[capability::CONVERSATION]).await else {
        return;
    };
    routes(&o, &[0, 4]).await;
    kept_set(&o, 0, "a").await;
    kept_set(&o, 4, "c").await;
    emptied(&o, "restore").await;
    let (status, _, page) = posted(&o, &o.bea_session.clone(), "set-again", None)
        .await
        .unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(page.contains("Channel 0: not asked: "), "{page}");
    assert!(page.contains("Channel 4: not asked: "), "{page}");
    assert!(page.contains(&heading(SETS_NOT_ASKED)), "{page}");
    // **One channel's set refused is headed as one** (#486's review round
    // 2), never as set-again's.
    let (status, _, page) = posted(
        &o,
        &o.bea_session.clone(),
        "set",
        Some("channel=0&conversation=b".into()),
    )
    .await
    .unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(page.contains(&heading(ONE_NOT_ASKED)), "{page}");
    assert!(!page.contains("set again"), "{page}");
    nothing_asked(&mut o.admin_con).await;
}

/// **Each emptying line empties, only at its `ok`, and set-again skips a
/// channel set after it** (Spec 6.5, act d; the contract's section 8.19):
/// an `install-state` and an `install-tables` answered `ok` each mark the
/// kept channel emptied by their line; a `restore` refused does not; and
/// set-again asks only the channels whose last kept set came before the
/// emptying.
///
/// Perturbations (measured 2026-12-19): drop `install-state` or
/// `install-tables` from `EMPTYING`, and its emptying is not said; drop
/// the emptying read's `ok` filter, and the refused `restore` is said;
/// drop set-again's filter by the emptying's time, and channel 4, set after
/// it, is asked again.
#[tokio::test]
async fn each_emptying_line_empties_at_its_ok_and_set_again_skips_a_later_set() {
    let Some(mut o) = rig().await else { return };
    routes(&o, &[0, 4]).await;
    kept_set(&o, 0, "a").await;
    for line in ["install-state", "install-tables"] {
        emptied(&o, line).await;
        let (_, page) = column(&o, &o.bea_session).await;
        let r = row(&page, 0).unwrap();
        assert!(r.contains(&format!("emptied by {line} at ")), "{line}: {r}");
    }

    // A refused `restore` empties nothing.
    let s = o.rig.store();
    let first = s
        .audit_first(
            Principal::Person {
                person_id: &o.bea,
                method: PersonMethod::Session,
            },
            Target::Agent(&o.karl),
            "restore",
        )
        .await
        .unwrap();
    s.audit_outcome(&first, false).await.unwrap();
    let (_, page) = column(&o, &o.bea_session).await;
    assert!(!page.contains("emptied by restore"), "{page}");
    assert!(
        row(&page, 0).unwrap().contains("emptied by install-tables"),
        "{page}"
    );

    // Channel 4 kept after the emptying is not set again.
    set_by_form(&mut o, 4, "d", true).await;
    let asked = posted(&o, &o.bea_session.clone(), "set-again", None);
    assert_eq!(answered(&mut o, true).await, (0, Some("a".into())));
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.contains("Channel 4:"), "{page}");
    nothing_asked(&mut o.admin_con).await;
}
