//! Reading an agent (`src/surfaces/reading.rs`, `src/store/access.rs`;
//! design sections 6 and 9; Spec 2.12 and 2.13): the list holds only the
//! agents a person holds a grant on; another agent's page and live view
//! answer exactly as an unknown agent's; the page shows the row's facts;
//! and the live view relays the listener's window and closes within its
//! re-check when the grant, the person or the session ends. Each test runs
//! on a store of its own with a real listener. No name is a real one.

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tokio_stream::StreamExt;
use tower::ServiceExt;

use crate::admin_tests::{admin, send_as, signed_in};
use crate::agents_tests::{Connector, Rig, TEST_RECHECK, rig};
use crate::host;
use crate::link::frames::{FromClient, Position, ToClient};
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::traceview::TraceEvent;
use crate::verbs_tests::answer;

const UNKNOWN: &str = "ag-0123456789abcdef";

/// A rig with an admin's two agents, `box-a/karl` and `box-b/jane`, and a
/// person, bea, signed in and holding the observer role on karl alone.
async fn granted() -> Option<(Rig, String, String, String, String, String)> {
    let rig = rig().await?;
    let s = rig.store();
    let (_, admin_session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (karl, _) = rig.register(&admin_session, "box-a", "karl").await;
    let (jane, _) = rig.register(&admin_session, "box-b", "jane").await;
    let (bea, session) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let granted = host::grant_add(s, &bea, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some((rig, admin_session, karl, jane, bea, session))
}

/// **The list holds the agents the person holds a grant on, and no
/// other**; the page and the live view of an agent without a grant answer
/// exactly as an unknown agent's; a malformed identity is refused first.
#[tokio::test]
async fn a_person_reads_only_the_agents_they_hold_a_grant_on() {
    let Some((rig, admin_session, karl, jane, _, session)) = granted().await else {
        return;
    };
    let (status, _, list) = send_as(&rig.app, "GET", "/agents", None, &session).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    crate::surfaces::assert_framed(&list);
    assert!(list.contains("box-a/karl"), "{list}");
    assert!(!list.contains("jane") && !list.contains(&jane), "{list}");

    let unknown = send_as(
        &rig.app,
        "GET",
        &format!("/agents/{UNKNOWN}"),
        None,
        &session,
    )
    .await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    for uri in [format!("/agents/{jane}"), format!("/agents/{jane}/trace")] {
        let (status, _, body) = send_as(&rig.app, "GET", &uri, None, &session).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body, unknown.2, "{uri}: identical to an unknown agent's");
    }
    let (status, _, _) = send_as(&rig.app, "GET", "/agents/box-b%2Fjane", None, &session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The admin holds no grant on either: the Agents list names both, each
    // opening its row on the register, by a word the register gives alone
    // and its status (neither connector ever connected: offline), and the
    // register page shows the rows without their state.
    let (_, _, list) = send_as(&rig.app, "GET", "/agents", None, &admin_session).await;
    for label in ["box-a/karl", "box-b/jane"] {
        assert!(
            list.contains(&format!(
                "<td><a href=\"/admin/agents\">{label}</a></td>\n      <td>registered <span class=\"status hold\">offline</span></td>"
            )),
            "{list}"
        );
    }
    let (status, _, _) = send_as(
        &rig.app,
        "GET",
        &format!("/agents/{karl}"),
        None,
        &admin_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &admin_session).await;
    assert!(register.contains("box-a/karl"), "{register}");
    assert!(
        !register.contains("Load state") && !register.contains("Trace door"),
        "the register page shows no agent's state"
    );
}

/// **The page shows the register row's facts** to a person holding a
/// grant: presence, the ceiling, the door, the load state with its source
/// and date, the tuple and the constituents, and the person's roles.
#[tokio::test]
async fn the_page_shows_the_rows_facts_and_the_persons_roles() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    sqlx::query(
        "UPDATE agent SET admin_ceiling = ARRAY['show','load'], admin_ceiling_at = now(), \
         trace_door = true, trace_door_at = now(), load_state = 'loaded', \
         state_source = 'show', load_state_at = now(), \
         tuple = '{\"model\": \"m-1\"}'::jsonb, tuple_source = 'show', tuple_at = now(), \
         constituents = ARRAY[4242, 4343], constituents_at = now() WHERE agent_id = $1",
    )
    .bind(&karl)
    .execute(&rig.store().pool)
    .await
    .unwrap();
    let (status, _, page) =
        send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    for fact in [
        "box-a/karl",
        "your roles: observer",
        "show load",
        "open",
        "loaded, by show",
        "m-1",
        "4242 4343",
        "not a record",
    ] {
        assert!(page.contains(fact), "{fact}: {page}");
    }
}

/// **An agent named before the appliance's rule still opens** (Spec 6.2):
/// a row whose name holds a dash or a capital, which the register's own
/// grammar takes and New agent refuses, is listed and its page drawn. No
/// stored name is judged again. **The Register page still takes such a
/// name** and says the appliance's rule beside its field (the Planner's
/// note of 2026-12-27).
///
/// Perturbations (each measured 2026-12-27): judge the row's name by New
/// agent's rule in the page, and the agent answers as an unknown one; drop
/// the rule from the Register page, and it is missing.
#[tokio::test]
async fn an_agent_whose_name_new_agent_refuses_still_opens() {
    let Some((rig, admin_session, _, _, bea, session)) = granted().await else {
        return;
    };
    let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &admin_session).await;
    assert!(
        register.contains("For an agent the appliance&#39;s own script will make, the name is a lowercase letter, then lowercase letters and digits, 2 to 16 characters in all, never gatecon or stack, and never one that begins with admin."),
        "{register}"
    );
    for name in ["my-agent", "TestAgent"] {
        assert!(crate::store::setup::agent_name(name).is_err(), "{name}");
        let (id, _) = rig.register(&admin_session, "box-c", name).await;
        let granted = host::grant_add(rig.store(), &bea, "observer", Some(&id), None).await;
        assert!(granted.ok, "{}", granted.value);
        let (_, _, list) = send_as(&rig.app, "GET", "/agents", None, &session).await;
        assert!(list.contains(&format!("box-c/{name}")), "{list}");
        let (status, _, page) =
            send_as(&rig.app, "GET", &format!("/agents/{id}"), None, &session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(page.contains(&format!("box-c/{name}")), "{page}");
    }
}

/// The stage rail's marks in the page's order, each with whether it is the
/// current one: the numeral and the name of every `.step`, a span or a
/// link.
pub(crate) fn rail(page: &str) -> Vec<(String, bool)> {
    let start = page.find(r#"<nav class="rail""#).expect("a rail");
    let rail = &page[start..start + page[start..].find("</nav>").unwrap()];
    rail.split(r#"class="step"#)
        .skip(1)
        .map(|step| {
            let here = step.starts_with(" here\"");
            let mark = step.split("<b>").nth(1).unwrap();
            let (number, rest) = mark.split_once("</b> ").unwrap();
            let name = rest.split('<').next().unwrap();
            (format!("{number} {name}"), here)
        })
        .collect()
}

/// **The agent page carries the stage rail**: all eight stages in order,
/// each a stage mark with its backing, Run the current one, and what is
/// left at its end; **the rail alone names a stage**, each of the eight
/// once, and no pane carries a mark (the operator's design of 2026-11-29).
/// Perturbation: drop a stage from the table, or swap two, and the order
/// fails; put a mark back on a pane's header, and the page carries nine.
#[tokio::test]
async fn the_agent_page_carries_the_eight_stages_with_run_current() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    let (status, _, page) =
        send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let stages = rail(&page);
    let names: Vec<&str> = stages.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "1 Declare",
            "2 Provision",
            "3 Run",
            "4 Observe",
            "5 Preserve",
            "6 Diagnose",
            "7 Train",
            "8 Retire"
        ],
        "{page}"
    );
    let here: Vec<&str> = stages
        .iter()
        .filter(|(_, here)| *here)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(here, ["3 Run"], "Run alone is current");
    assert!(
        page.contains("aria-label=\"Stages of box-a/karl\""),
        "the rail names the agent"
    );
    assert!(page.contains("3 of 8 \u{b7} Observe next"), "{page}");
    assert_eq!(
        page.matches(r#"<span class="stage">"#).count(),
        8,
        "each stage once, on the rail alone: {page}"
    );
    assert_eq!(
        page.matches(r#"<span class="backing "#).count(),
        8 + 8,
        "a backing badge on each stage and on each of the eight panes, Declare's and the trace store's among them, no decision standing"
    );
}

/// **A verb the person cannot ask is shown disabled with why, never
/// hidden** (the Controls README): every lifecycle verb is on the page,
/// offered as its form or disabled with its note. Perturbation: hide the
/// verbs not offered, and the disabled ones are absent.
#[tokio::test]
async fn a_verb_not_offered_is_disabled_with_why_and_never_absent() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    let (_, _, page) = send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
    // The loop's two lines are asked by frames of their own and are never
    // among the page's verbs (`verbs_tests`, the plain forms' test).
    for verb in crate::store::identity::VOCABULARY.into_iter().filter(|v| {
        *v != "turn"
            && !crate::store::identity::LOOP_LINES.contains(v)
            && !crate::store::identity::PROMPT_LINES.contains(v)
            && !crate::store::identity::CHECK_LINES.contains(v)
            && !crate::store::identity::MOVE_LINES.contains(v)
            && !crate::store::identity::HOLD_LINES.contains(v)
            && !crate::store::identity::FACE_LINES.contains(v)
            && !crate::store::identity::REPLAY_LINES.contains(v)
    }) {
        assert!(
            page.contains(&format!(">{verb}</button>")),
            "{verb} is on the page: {page}"
        );
    }
    // An observer carries `show` alone, and no admin-con is connected here.
    assert!(
        page.contains(
            r#"<button type="button" class="verb" disabled>load</button><span class="note">not in your roles</span>"#
        ),
        "{page}"
    );
    assert!(
        page.contains(
            r#"<button type="button" class="verb" disabled>show</button><span class="note">admin-con not connected</span>"#
        ),
        "{page}"
    );
    assert!(
        !page.contains("name=\"verb\""),
        "no verb is offered as a form: {page}"
    );
}

/// **The agent page names where a save point is chosen** (Spec 2.13,
/// 7.5): at the operator contract's version 4 the declaration's
/// `[restore]` retires, and the run section says the save point is named
/// in the agent's database, under the system prompt, linking it (act 2b;
/// the box left the Loop page on 2026-12-10), where it restated admin's `[restore]`
/// rule. Perturbation: restore the old statement, and its words are found.
#[tokio::test]
async fn the_agent_page_names_the_loop_page_for_a_save_point() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    let (status, _, page) =
        send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(
            "the save point the next load restores is named in <a href=\"/agents/{karl}/loop?database=open#system-prompt\">the agent's database</a>, under the system prompt, and the declaration's <code>[restore]</code> retires."
        )),
        "{page}"
    );
    assert!(
        !page.contains("loads only while the save point it names is the manifest's latest"),
        "{page}"
    );
}

/// **The Live trace pane reads its stream through the trace module**
/// (Spec 2.13): the module is served as JavaScript, under 4 KiB, under the
/// script policy; the agent page carries the pane's list naming the agent's
/// own stream in `data-stream`, and every script on the page is a file of
/// this binary's, the trace module among them, none inline. Perturbation:
/// drop the attribute, and the list is not found.
#[tokio::test]
async fn the_live_trace_pane_reads_its_stream_through_the_module() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    let (status, headers, module) =
        send_as(&rig.app, "GET", "/assets/surfaces/trace.js", None, &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "script-src 'self'"
    );
    assert!(module.len() < 4096, "{} bytes", module.len());
    assert!(module.contains("new EventSource(list.dataset.stream)"));
    // The pane holds what the window holds: the module's cap is the ring's,
    // which the docs state as 10,000.
    assert_eq!(crate::traceview::RING_CAP, 10_000);
    assert!(
        module.contains(&format!("const RING_CAP = {};", crate::traceview::RING_CAP)),
        "the module's cap is the ring's"
    );

    let (status, headers, page) =
        send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        "script-src 'self'"
    );
    assert!(
        page.contains(&format!(
            r#"<ul class="stream" data-stream="/agents/{karl}/trace"></ul>"#
        )),
        "the pane's list names the agent's stream: {page}"
    );
    let scripts: Vec<&str> = page.split("<script").skip(1).collect();
    assert!(
        scripts
            .iter()
            .any(|tag| tag.starts_with(r#" type="module" src="/assets/surfaces/trace.js">"#)),
        "the trace module is loaded: {page}"
    );
    for script in scripts {
        let (tag, rest) = script.split_once('>').unwrap();
        assert!(tag.contains(" src=\"/assets/surfaces/"), "{tag}");
        assert!(rest.starts_with("</script>"), "an inline script: {rest}");
    }
}

/// The live view's stream, opened under `session`.
async fn open(rig: &Rig, agent: &str, session: &str) -> axum::body::BodyDataStream {
    let response = rig
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/agents/{agent}/trace"))
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, format!("__Host-weaver_session={session}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.into_body().into_data_stream()
}

/// Read the stream until `needle` arrives, or answer what was read and
/// whether it ended, within `bound`.
async fn until(
    stream: &mut axum::body::BodyDataStream,
    needle: &str,
    bound: Duration,
) -> (String, bool) {
    let mut read = String::new();
    let deadline = tokio::time::Instant::now() + bound;
    loop {
        match tokio::time::timeout_at(deadline, stream.next()).await {
            Ok(Some(Ok(chunk))) => {
                read.push_str(&String::from_utf8_lossy(&chunk));
                if read.contains(needle) {
                    return (read, false);
                }
            }
            Ok(Some(Err(_))) | Ok(None) => return (read, true),
            Err(_) => return (read, false),
        }
    }
}

fn event(seq: u64, text: &str) -> TraceEvent {
    TraceEvent {
        seq,
        mark: None,
        run: Some("run-1".into()),
        turn: None,
        kind: Some("note".into()),
        raw: serde_json::json!({ "kind": "note", "text": text }),
        replayed: false,
    }
}

/// **The live view relays the window and closes within its re-check when
/// the grant ends**: it says it is the live window, the window's events
/// reach it, and the host's revocation of the person's grant closes it
/// with its reason within the interval, the stream then ending.
#[tokio::test]
async fn the_live_view_relays_the_window_and_closes_when_the_grant_ends() {
    let Some((rig, _, karl, _, bea, session)) = granted().await else {
        return;
    };
    rig.listener
        .windows()
        .ingest(&karl, event(1, "held before"));
    let mut stream = open(&rig, &karl, &session).await;
    let (read, _) = until(&mut stream, "held before", Duration::from_secs(2)).await;
    assert!(
        read.contains("not a record"),
        "the view says what it is: {read}"
    );
    rig.listener
        .windows()
        .ingest(&karl, event(2, "arrived after"));
    let (read, _) = until(&mut stream, "arrived after", Duration::from_secs(2)).await;
    assert!(read.contains("arrived after"), "{read}");

    let removed = host::grant_remove(rig.store(), &bea, "observer", Some(&karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let (read, ended) = until(
        &mut stream,
        "the grant on this agent ended",
        TEST_RECHECK * 5,
    )
    .await;
    assert!(read.contains("event: closed"), "{read}");
    let (_, ended_after) = if ended {
        (String::new(), true)
    } else {
        until(&mut stream, "\u{0}", Duration::from_secs(2)).await
    };
    assert!(ended_after, "the stream ends");
}

/// **Disabling the person, or closing the session, closes the live view**
/// within its re-check: bea's view closes when she is disabled, and
/// cara's when her session is signed out.
#[tokio::test]
async fn the_live_view_closes_when_the_person_or_the_session_ends() {
    let Some((rig, _, karl, _, bea, session)) = granted().await else {
        return;
    };
    let s = rig.store();
    let (cara, cara_session) = signed_in(&rig.app, s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(s, &cara, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let mut beas = open(&rig, &karl, &session).await;
    let mut caras = open(&rig, &karl, &cara_session).await;
    until(&mut beas, "not a record", Duration::from_secs(2)).await;
    until(&mut caras, "not a record", Duration::from_secs(2)).await;

    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&bea)
        .execute(&s.pool)
        .await
        .unwrap();
    let (read, _) = until(&mut beas, "the session ended", TEST_RECHECK * 5).await;
    assert!(
        read.contains("event: closed"),
        "a disabled person's view closes: {read}"
    );

    let (status, _, _) = send_as(&rig.app, "POST", "/sign-out", None, &cara_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (read, _) = until(&mut caras, "the session ended", TEST_RECHECK * 5).await;
    assert!(
        read.contains("event: closed"),
        "a signed-out session's view closes: {read}"
    );
}

/// **A viewer gone ends the view at once**: the stream dropped on a quiet
/// agent, whose session and grant stand, releases its subscription to the
/// window within moments, not at the session's or the grant's end.
#[tokio::test]
async fn a_dropped_view_releases_its_subscription() {
    let Some((rig, _, karl, _, _, session)) = granted().await else {
        return;
    };
    let mut stream = open(&rig, &karl, &session).await;
    until(&mut stream, "not a record", Duration::from_secs(2)).await;
    assert_eq!(rig.listener.windows().watchers(&karl), 1);
    drop(stream);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while rig.listener.windows().watchers(&karl) > 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        rig.listener.windows().watchers(&karl),
        0,
        "the view's task ended with its viewer"
    );
}

/// **Nothing reaches the reader after the cut**: a reader reads the first
/// events and then stops reading, the view's channel filling behind it;
/// the host revokes the grant; the view closes within its re-check
/// (releasing its subscription) though its reader is not reading; and when
/// the reader resumes, it receives the closing line and the end, and none
/// of the events queued before the cut nor any arriving after.
#[tokio::test]
async fn nothing_reaches_the_reader_after_the_cut() {
    let Some((rig, _, karl, _, bea, session)) = granted().await else {
        return;
    };
    let mut stream = open(&rig, &karl, &session).await;
    for seq in 1..=100 {
        rig.listener
            .windows()
            .ingest(&karl, event(seq, &format!("before-{seq}")));
    }
    let (read, _) = until(&mut stream, "before-3\"", Duration::from_secs(2)).await;
    assert!(
        read.contains("before-1"),
        "the reader read the first: {read}"
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    let removed = host::grant_remove(rig.store(), &bea, "observer", Some(&karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    for seq in 101..=110 {
        rig.listener
            .windows()
            .ingest(&karl, event(seq, &format!("after-{seq}")));
    }
    let deadline = tokio::time::Instant::now() + TEST_RECHECK * 8;
    while rig.listener.windows().watchers(&karl) > 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        rig.listener.windows().watchers(&karl),
        0,
        "the view closed within its re-check though its reader was not reading"
    );
    let (resumed, ended) = until(&mut stream, "\u{0}", Duration::from_secs(2)).await;
    assert!(ended, "the stream ends");
    assert!(
        resumed.contains("event: closed") && resumed.contains("the grant on this agent ended"),
        "the closing line, first: {resumed}"
    );
    assert!(
        !resumed.contains("event: trace"),
        "no queued event after the cut: {resumed}"
    );
}

/// karl registered by ada, bea signed in holding `observer` on him, and his
/// admin-con dialed on its real config with its admission's `show`
/// answered and landed, **not yet caught up**: the hello's boundary is
/// offset 0 of generation `g`.
async fn replaying() -> Option<(Rig, String, String, String, Connector)> {
    let rig = rig().await?;
    let s = rig.store().clone();
    let (_, ada_session) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&ada_session, "box-a", "karl").await;
    let config = rig.take_config(&handles, 1, &ada_session).await;
    let (bea, session) = signed_in(&rig.app, &s, &mut authenticator(), "bea").await;
    let granted = host::grant_add(&s, &bea, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let admin_con = admitted_replaying(&config).await;
    Some((rig, karl, session, config, admin_con))
}

/// An admin-con dialed and admitted up to `caught_up`, which is left to the
/// test.
async fn admitted_replaying(config: &str) -> Connector {
    let mut admin_con = Connector::dial_with(config, &["show"]).await;
    assert!(matches!(
        admin_con.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let show = match admin_con.recv().await {
        Some(ToClient::Verb { id, verb, .. }) if verb == "show" => id,
        other => panic!("expected the admission's show, got {other:?}"),
    };
    admin_con
        .send(FromClient::Verb {
            id: show,
            outcome: Some(answer(
                "show",
                serde_json::json!({"kind": "state", "state": "idle"}),
                0,
            )),
            error: None,
        })
        .await;
    assert!(matches!(
        admin_con.recv().await,
        Some(ToClient::Landed { .. })
    ));
    admin_con
}

/// Send one event frame and take its acknowledgement.
async fn relay(admin_con: &mut Connector, position: Position, flagged: bool, event: TraceEvent) {
    admin_con
        .send(FromClient::Event {
            position,
            replayed: flagged,
            event,
        })
        .await;
    match admin_con.recv().await {
        Some(ToClient::Ack { .. }) => {}
        other => panic!("expected an ack, got {other:?}"),
    }
}

fn at(generation: &str, offset: u64) -> Position {
    Position {
        generation: generation.into(),
        offset,
        digest: "d".into(),
    }
}

fn mark(seq: u64, reason: &str) -> TraceEvent {
    TraceEvent {
        seq,
        mark: Some(reason.into()),
        run: None,
        turn: None,
        kind: None,
        raw: serde_json::Value::Null,
        replayed: false,
    }
}

/// Every `data:` line of the stream that is a JSON object: the events as
/// the live view sent them.
fn sent(read: &str) -> Vec<serde_json::Value> {
    read.lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<serde_json::Value>(d).ok())
        .filter(|v| v.is_object())
        .collect()
}

/// The one event the view sent whose text or mark contains `needle`.
fn one<'a>(events: &'a [serde_json::Value], needle: &str) -> &'a serde_json::Value {
    let found: Vec<_> = events
        .iter()
        .filter(|e| {
            e["raw"]["text"]
                .as_str()
                .is_some_and(|t| t.contains(needle))
                || e["mark"].as_str().is_some_and(|m| m.contains(needle))
        })
        .collect();
    assert_eq!(found.len(), 1, "one event for {needle}: {events:?}");
    found[0]
}

/// **A replayed event reaches the live view saying so** (Spec 2.13, 7.2):
/// through the real listener, an event sent before `caught_up` arrives on
/// the SSE stream with `"replayed":true` though admin-con flagged it live,
/// and one sent after with `"replayed":false`. The view carries the
/// listener's verdict, never admin-con's flag.
///
/// Perturbation: set the member from admin-con's flag in `land_event`, and
/// the event the frame placed behind the boundary reads live.
#[tokio::test]
async fn a_replayed_event_reaches_the_live_view_saying_so() {
    let Some((rig, karl, session, _, mut admin_con)) = replaying().await else {
        return;
    };
    let mut stream = open(&rig, &karl, &session).await;
    until(&mut stream, "not a record", Duration::from_secs(2)).await;
    // Flagged live by admin-con, sent before `caught_up`: the replay's.
    relay(
        &mut admin_con,
        at("old", 10),
        false,
        event(1, "sent before caught up"),
    )
    .await;
    admin_con.send(FromClient::CaughtUp).await;
    relay(
        &mut admin_con,
        at("g", 20),
        false,
        event(2, "sent after caught up"),
    )
    .await;
    let (read, _) = until(&mut stream, "sent after caught up", Duration::from_secs(2)).await;
    let events = sent(&read);
    assert_eq!(
        one(&events, "sent before caught up")["replayed"],
        true,
        "{read}"
    );
    assert_eq!(
        one(&events, "sent after caught up")["replayed"],
        false,
        "{read}"
    );
}

/// **A mark behind the boundary is replayed, and the server's own marks
/// are not** (Spec 2.13, 7.2): a backfill's front mark sent before
/// `caught_up` arrives `replayed: true`, as a record there would; the
/// marks the server writes itself, the link's loss and the reconnection,
/// arrive `replayed: false`.
///
/// Perturbation: default marks to `false` in `land_event`, and the
/// backfill's mark reads as live.
#[tokio::test]
async fn a_mark_behind_the_boundary_is_replayed_and_the_servers_marks_are_not() {
    let Some((rig, karl, session, config, mut admin_con)) = replaying().await else {
        return;
    };
    let mut stream = open(&rig, &karl, &session).await;
    until(&mut stream, "not a record", Duration::from_secs(2)).await;
    relay(
        &mut admin_con,
        at("old", 0),
        true,
        mark(1, "backfill starts 10 bytes into the file"),
    )
    .await;
    relay(
        &mut admin_con,
        at("old", 10),
        true,
        event(2, "behind the boundary"),
    )
    .await;
    admin_con.send(FromClient::CaughtUp).await;
    relay(
        &mut admin_con,
        at("g", 20),
        false,
        event(3, "live after it"),
    )
    .await;
    // The stream is read in three parts; the events are taken from all.
    let (mut read, _) = until(&mut stream, "live after it", Duration::from_secs(2)).await;

    drop(admin_con);
    read += &until(
        &mut stream,
        "link to admin-con lost",
        Duration::from_secs(5),
    )
    .await
    .0;
    let _again = admitted_replaying(&config).await;
    read += &until(&mut stream, "admin-con reconnected", Duration::from_secs(5))
        .await
        .0;
    let events = sent(&read);
    assert_eq!(one(&events, "backfill starts")["replayed"], true, "{read}");
    assert_eq!(
        one(&events, "behind the boundary")["replayed"],
        true,
        "{read}"
    );
    assert_eq!(one(&events, "live after it")["replayed"], false, "{read}");
    assert_eq!(
        one(&events, "link to admin-con lost")["replayed"],
        false,
        "{read}"
    );
    assert_eq!(
        one(&events, "admin-con reconnected")["replayed"],
        false,
        "{read}"
    );
}

/// Poll `cond` until it holds, or fail naming `what`, within ten seconds.
async fn eventually(what: &str, cond: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(tokio::time::Instant::now() < until, "never {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// One trace record as a line of the file, built from its JSON.
fn line_of(record: &serde_json::Value) -> String {
    format!("{record}\n")
}

/// The trace's own state on the row: what a lifecycle event writes.
fn row_state(row: &crate::link::register::Agent) -> serde_json::Value {
    serde_json::json!({
        "load_state": row.load_state, "load_state_at": row.load_state_at,
        "state_source": row.state_source, "tuple": row.tuple,
        "tuple_at": row.tuple_at, "tuple_source": row.tuple_source,
        "in_transition_at": row.in_transition_at,
    })
}

/// **A trace kind or content block this repository does not know passes
/// through the relay, the window and the live view, and raises nothing**
/// (Spec 2.13; `toddwbucy/WeaverAgent#136`, issue #40): karl's admin-con,
/// run in-process on its real config against a fake relay serving a
/// temporary trace file, relays a `model.unrecovered_call` record and a
/// `message.assistant` record whose content holds an `unrecovered_call`
/// block, both written after the opening. The window carries both whole
/// and live, the live view sends them whole, the connection is never
/// refused (the server acknowledges through the file's end, admin-con is
/// admitted once), no alert is raised and no operations-log line written,
/// and the row's load state and tuple are unchanged, since neither is a
/// lifecycle event.
///
/// Perturbation: refuse at the listener a kind outside the ones this
/// repository reads, or turn a record holding a content block of a type it
/// does not know into a mark where admin-con parses it, and the window and
/// the view lose the record.
#[tokio::test]
async fn an_unrecovered_call_passes_the_relay_the_window_and_the_live_view() {
    use crate::link::admin_con::{self, AdminConConfig, NoVerbs};
    use crate::link::client::{Backoff, LinkStatus};
    use crate::link::fake_relay::FakeRelay;
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::Arc;

    let Some(rig) = rig().await else { return };
    let s = rig.store().clone();
    let (_, ada_session) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&ada_session, "box-a", "karl").await;
    let config = rig.take_config(&handles, 1, &ada_session).await;
    let (bea, session) = signed_in(&rig.app, &s, &mut authenticator(), "bea").await;
    let granted = host::grant_add(&s, &bea, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let id: crate::store::AgentId = karl.parse().unwrap();

    // The run's file, its relay, and admin-con's config as the install
    // completes it: the three box facts, here a temporary directory's.
    let dir = crate::test_dir::tempdir().unwrap();
    let trace = dir.path().join("trace.ndjson");
    let output = serde_json::json!({
        "kind": "model.output", "run": "run-1", "turn": "turn-1",
        "wall_ms": 1_790_000_000_000i64, "payload": {"tokens": 41}
    });
    std::fs::write(&trace, line_of(&output)).unwrap();
    let mut relay = FakeRelay::new(&trace);
    relay.start();
    // The fake weaver-admin service the trace is opened on.
    let service = crate::link::fake_service::FakeService::start(&[], "idle");
    service.with(|s| s.relay = Some(relay.socket.clone()));
    // Laid as the install lays it: the key a file of its own beside the
    // config, which names it (the brief of 2026-11-27, child 6).
    let mut table: toml::Table = config.parse().unwrap();
    let key = table.remove("key").unwrap();
    let key_file = dir.path().join("admin-con.key");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&key_file)
        .unwrap();
    file.write_all(key.as_str().unwrap().as_bytes()).unwrap();
    drop(file);
    table.insert("key_file".into(), key_file.display().to_string().into());
    let config = toml::to_string(&table).unwrap();
    let path = dir.path().join("admin-con.toml");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    write!(
        file,
        "{config}\nadmin_socket = {}\n",
        toml::Value::String(service.socket.display().to_string()),
    )
    .unwrap();
    drop(file);
    let cfg = AdminConConfig::load_by(&path, &crate::link::client::Trust::invoking()).unwrap();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let (status_tx, mut status) = tokio::sync::watch::channel(LinkStatus::default());
    let backoff = Backoff {
        base: Duration::from_millis(20),
        cap: Duration::from_millis(400),
    };
    let con = tokio::spawn(async move {
        admin_con::run(cfg, Arc::new(NoVerbs), None, backoff, shutdown, &status_tx).await
    });
    tokio::time::timeout(Duration::from_secs(10), status.wait_for(|s| s.admitted))
        .await
        .expect("admin-con is admitted")
        .unwrap();

    let window = || rig.listener.windows().snapshot(&karl).unwrap_or_default();
    let has = |kind: &str| window().iter().any(|e| e.kind.as_deref() == Some(kind));
    // The record written before the opening is the replay's; the two after
    // it are live.
    eventually("the opening's record", || has("model.output")).await;
    let mut stream = open(&rig, &karl, &session).await;
    until(&mut stream, "model.output", Duration::from_secs(2)).await;
    let before = row_state(&s.agent(&id).await.unwrap().unwrap());

    let fragment = "<tool_call>{\"name\": \"search\", \"arguments\": {\"q\": \"wea";
    let unrecovered = serde_json::json!({
        "kind": "model.unrecovered_call", "run": "run-1", "turn": "turn-1",
        "wall_ms": 1_790_000_000_100i64,
        "payload": {
            "fragment": fragment,
            "reason": {"case": "unclosed"},
            "grammar": {"family": "hermes", "open": "<tool_call>", "close": "</tool_call>"}
        }
    });
    let assistant = serde_json::json!({
        "kind": "message.assistant", "run": "run-1", "turn": "turn-1",
        "wall_ms": 1_790_000_000_200i64,
        "payload": {"content": [
            {"type": "text", "text": "Let me look that up."},
            {"type": "unrecovered_call", "fragment": fragment}
        ]}
    });
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&trace)
        .unwrap();
    f.write_all(format!("{}{}", line_of(&unrecovered), line_of(&assistant)).as_bytes())
        .unwrap();
    f.sync_all().unwrap();
    drop(f);
    let end = std::fs::metadata(&trace).unwrap().len();

    eventually("the assistant's message", || has("message.assistant")).await;
    eventually("acknowledged through the end", || {
        rig.listener.acknowledged(&id).map(|p| p.offset) == Some(end)
    })
    .await;
    for record in [&unrecovered, &assistant] {
        let kind = record["kind"].as_str().unwrap();
        let held: Vec<_> = window()
            .into_iter()
            .filter(|e| e.kind.as_deref() == Some(kind))
            .collect();
        assert_eq!(held.len(), 1, "{kind} once in the window");
        assert_eq!(&held[0].raw, record, "{kind} whole in the window");
        assert!(held[0].mark.is_none(), "{kind} is a record, not a mark");
        assert!(!held[0].replayed, "{kind} live");
    }
    let (read, _) = until(&mut stream, "message.assistant", Duration::from_secs(2)).await;
    let events = sent(&read);
    for record in [&unrecovered, &assistant] {
        let kind = record["kind"].as_str().unwrap();
        let found: Vec<_> = events.iter().filter(|e| e["kind"] == kind).collect();
        assert_eq!(found.len(), 1, "{kind} once in the view: {read}");
        assert_eq!(&found[0]["raw"], record, "{kind} whole in the view");
        assert_eq!(found[0]["replayed"], false, "{kind} live in the view");
    }

    // Refused by nothing and raising nothing: one admission, no mark of a
    // reconnection, no alert, no line of the operations log, and the row's
    // trace state as it stood.
    assert_eq!(status.borrow().admissions, 1, "{:?}", status.borrow());
    assert!(
        window().iter().all(|e| e.mark.is_none()),
        "no mark: {:?}",
        window()
    );
    assert!(s.alerts_on(&id, 16).await.unwrap().is_empty());
    assert!(
        rig.operations_log().is_empty(),
        "{:?}",
        rig.operations_log()
    );
    assert_eq!(row_state(&s.agent(&id).await.unwrap().unwrap()), before);

    let _ = stop.send(true);
    tokio::time::timeout(Duration::from_secs(10), con)
        .await
        .expect("admin-con stops")
        .unwrap()
        .unwrap();
}

/// **A row whose gate plane is not enrolled reads admin alone and never
/// present, and raises no turns banner** (Spec 8, 2.14, section 9): with
/// admin-con connected the agent page reads "admin alone" with `ok`, the
/// gate-con mark "not enrolled", the turn form held saying gate-con is
/// created at the loop's install; with admin-con gone, "admin alone,
/// admin-con down" as a fault; the register page says the same in each
/// state; never present, and neither the agent page nor the list carries
/// "turns unavailable". The reader holds `operator`, whose role carries
/// `turn`, so the held turn form is the gate's doing.
///
/// Perturbation: raise the banner for a gate that is not revoked
/// (`unavailable_for`), and the agent page carries "turns unavailable";
/// draw "admin alone" on the register page whatever admin-con's
/// connection, and it fails (each measured 2026-11-25).
#[tokio::test]
async fn an_agent_with_admin_con_alone_reads_admin_alone_and_never_present() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, admin_session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&admin_session, "box-a", "karl").await;
    let admin_config = rig.take_config(&handles, 1, &admin_session).await;
    let (bea, session) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    // `operator` holds `turn`, so the turn form's absence is the gate's
    // doing and not the role's.
    let granted = host::grant_add(s, &bea, "operator", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    sqlx::query(
        "UPDATE agent SET gate_fingerprint = NULL, gate_authority = NULL, gate_state = 'none' \
         WHERE agent_id = $1",
    )
    .bind(&karl)
    .execute(&s.pool)
    .await
    .unwrap();
    let mut admin_con = Connector::dial_with(&admin_config, &[]).await;
    assert!(matches!(
        admin_con.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let read = |uri: String| {
        let (app, session) = (rig.app.clone(), session.clone());
        async move {
            let (status, _, page) = send_as(&app, "GET", &uri, None, &session).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            page
        }
    };
    let page = read(format!("/agents/{karl}")).await;
    assert!(
        page.contains(r#"<span class="status ok">admin alone</span>"#),
        "{page}"
    );
    assert!(
        page.contains("No turn: gate-con is created at the loop's install."),
        "{page}"
    );
    assert!(page.contains("not enrolled"), "{page}");
    assert!(!page.contains("both planes connected"), "{page}");
    assert!(!page.contains("turns unavailable"), "{page}");
    let list = read("/agents".to_owned()).await;
    assert!(list.contains("box-a/karl"), "{list}");
    assert!(!list.contains("turns unavailable"), "{list}");
    let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &admin_session).await;
    assert!(
        register.contains(r#"<span class="status ok">admin alone</span>"#),
        "{register}"
    );

    drop(admin_con);
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while s
        .agent(&karl.parse().unwrap())
        .await
        .unwrap()
        .unwrap()
        .admin
        .connected
    {
        assert!(
            tokio::time::Instant::now() < until,
            "admin-con's drop is seen"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let page = read(format!("/agents/{karl}")).await;
    assert!(
        page.contains(r#"<span class="status fail">admin alone, admin-con down</span>"#),
        "{page}"
    );
    assert!(!page.contains("turns unavailable"), "{page}");
    let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &admin_session).await;
    assert!(
        register.contains(r#"<span class="status fail">admin alone, admin-con down</span>"#),
        "the register page says admin-con is down: {register}"
    );
}
