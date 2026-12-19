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
use crate::link::frames::{FromClient, ToClient, VerbOutcome, capability};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::prepare_rows_tests::nodes_named;
use crate::store::AgentId;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::surfaces::cycle_channels::{
    AGAIN_NOT_THE_FORM, CANNOT_TELL, CHANNELS_NOTE, FORM_REFUSED, INSTALL_NOT_CONCLUDED,
    NO_CONVERSATION, NO_ROUTES, NO_RUN, NOT_A_CHANNEL, NOT_THE_FORM, NOTHING_TO_SET_AGAIN, rows,
};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying};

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
/// window as having none, and the channel says "no conversation".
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
    assert!(page.contains(INSTALL_NOT_CONCLUDED), "{page}");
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
        page.contains(&format!("Channel 4: not kept: {INSTALL_NOT_CONCLUDED}")),
        "{page}"
    );
    assert!(page.contains("Channel 5: kept y"), "{page}");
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
/// and the observer's column offers it. Take a field the set's form does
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
}
