//! conforms: web-the-state-is-seeded-at-version-6
//!
//! **Seed on the Prepare state page** (Spec 6.4, 7.7): offered only where
//! every condition holds, each refusal its first failing condition; refused
//! before any record where no seed can be made or it is not the one the
//! page showed; and sent as the system prompt's latest saved version and
//! every live entry's head through the held ask, its record and its answer's
//! save point kept, no value in a record. Against the real listener and a
//! fake admin-con at the frame level. No test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::send_as;
use crate::agents_tests::Connector;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{FromClient, Principal, ToClient, VerbOutcome, capability};
use crate::link::listener::{Act, VerbError};
use crate::page_words::decoded;
use crate::state_value::Shape;
use crate::store::AgentId;
use crate::store::state::PersonSource;
use crate::store::state_tests::{declare, save};
use crate::surfaces::prepare::{SEED_STALE, carried, parse_seed, seed_why};
use crate::verbs_tests::{Operated, operated_saying, send_hx};

/// The contract's example frame.
const EXAMPLE: &str = weaver_link::examples::EXAMPLE_FRAME;
/// The save point the fake admin names.
const SAVED: &str = "0004-20261211T140000Z.save-point";

/// An operator's admin-con stating `seed`, its ceiling `show` and `seed`,
/// the agent at rest.
async fn rigged() -> Option<Operated> {
    let o = operated_saying(&["show", "seed"], &[capability::SEED]).await?;
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    Some(o)
}

/// The next frame admin-con receives, past any acknowledgement.
async fn next(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// The frame `ask` sends admin-con, past any acknowledgement: waited for
/// as long as the ask stands, which the server bounds.
async fn sent_by<T: std::fmt::Debug>(
    c: &mut Connector,
    ask: &mut tokio::task::JoinHandle<T>,
) -> ToClient {
    let frame = async {
        loop {
            match c.read().await {
                Some(ToClient::Ack { .. }) => {}
                Some(frame) => return frame,
                None => panic!("no frame reached admin-con"),
            }
        }
    };
    tokio::select! {
        biased;
        frame = frame => frame,
        ended = ask => panic!("the ask ended with no frame to admin-con: {ended:?}"),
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

fn seeded(id: u64, answer: serde_json::Value) -> FromClient {
    FromClient::Verb {
        id,
        outcome: Some(VerbOutcome {
            verb: "seed".into(),
            agent: "karl".into(),
            exit_code: Some(if answer["kind"] == "state_seeded" {
                0
            } else {
                1
            }),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        }),
        error: None,
    }
}

/// The example's answer, as admin writes it.
fn example_answer() -> serde_json::Value {
    json!({
        "kind": "state_seeded",
        "sha256": "9c5ab41ee45930a8ce4973daee1d72bc0164db48b195d20a0f21a934ba7974c1",
        "bytes": 28,
        "save_point": SAVED,
        "entries": [
            {"key": "approved-verbs", "sha256": "746893adf5324bf6abc137ac11afd8754753ba0dfc8b111e5b4a32fe9b5a9af3", "bytes": 25},
            {"key": "rules", "sha256": "1cceca80d0174a47cc75897521e5eeb23c6290ba52c71e4cd1de6ac89df50f67", "bytes": 25},
        ],
    })
}

/// The page as bea reads it.
async fn page(o: &Operated) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop?database=open", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The Seed button disabled with `why`, as the page draws it.
fn disabled(why: &str) -> String {
    format!(
        "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"state-seed-why\">Seed</button><span class=\"why\" id=\"state-seed-why\">{why}</span>"
    )
}

/// The seed's rows: the request's, its entries' and its answer's.
async fn seed_rows(
    o: &Operated,
) -> (
    Vec<(i64, String, i32, i32)>,
    Vec<(i32, String, i64, String, String, i32)>,
    Vec<String>,
) {
    let pool = &o.rig.store().pool;
    let seeds = sqlx::query_as(
        "SELECT prompt_version, prompt_sha256, prompt_bytes, entries FROM state_seed \
         ORDER BY asked_at",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let entries = sqlx::query_as(
        "SELECT ordinal, entry_id, draft_version, key, sha256, bytes FROM state_seed_entry \
         ORDER BY ordinal",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let answers = sqlx::query_scalar("SELECT save_point FROM state_seed_answer")
        .fetch_all(pool)
        .await
        .unwrap();
    (seeds, entries, answers)
}

/// **Seed's offer is its first failing condition** (Spec 6.4, 7.5): the
/// grant carrying `seed`, admin-con connected, its service at version 6,
/// the ceiling carrying `seed`, the load state read, the agent unloaded,
/// and not in transition; each reason fits beside the button.
///
/// Perturbation (measured 2026-12-11): offer Seed on a connection that did
/// not state `seed`, and the version 5 row is offered.
#[test]
fn seeds_offer_is_its_first_failing_condition() {
    let all: BTreeSet<String> = ["show", "seed"].map(str::to_owned).into();
    let ceiling = ["show".to_owned(), "seed".to_owned()];
    let none = BTreeSet::new();
    for (granted, takes, moves, ceiling, state, moving, want) in [
        (
            &none,
            Some(true),
            Some(false),
            &ceiling[..],
            Some("unloaded"),
            false,
            Some(seed_why::SEED_NOT_GRANTED),
        ),
        (
            &all,
            None,
            Some(false),
            &ceiling[..],
            Some("unloaded"),
            false,
            Some(seed_why::NOT_CONNECTED),
        ),
        (
            &all,
            Some(false),
            Some(false),
            &ceiling[..],
            Some("unloaded"),
            false,
            Some(seed_why::BEFORE_SIX),
        ),
        (
            &all,
            Some(true),
            Some(false),
            &ceiling[..1],
            Some("unloaded"),
            false,
            Some(seed_why::SEED_NOT_CEILING),
        ),
        (
            &all,
            Some(true),
            Some(false),
            &ceiling[..],
            None,
            false,
            Some(seed_why::NOT_READ),
        ),
        (
            &all,
            Some(true),
            Some(false),
            &ceiling[..],
            Some("idle"),
            false,
            Some(seed_why::NOT_UNLOADED),
        ),
        (
            &all,
            Some(true),
            Some(false),
            &ceiling[..],
            Some("unloaded"),
            true,
            Some(seed_why::IN_TRANSITION),
        ),
        (
            &all,
            Some(true),
            Some(false),
            &ceiling[..],
            Some("unloaded"),
            false,
            None,
        ),
        (
            &all,
            Some(true),
            Some(true),
            &ceiling[..],
            Some("unloaded"),
            false,
            Some(seed_why::LAY_FIRST),
        ),
        // One that carries a seed no more is no older one.
        (
            &all,
            Some(false),
            Some(true),
            &ceiling[..1],
            Some("unloaded"),
            false,
            Some(seed_why::LAY_FIRST),
        ),
    ] {
        assert_eq!(carried(granted, takes, moves, ceiling, state, moving), want);
    }
    for why in [
        seed_why::LAY_FIRST,
        seed_why::BEFORE_SIX,
        seed_why::NO_PROMPT,
        seed_why::NO_VALUE,
        seed_why::MISFIT,
        seed_why::HELD,
        seed_why::PAST_BOUND,
        seed_why::REFUSED,
    ] {
        assert!(why.len() <= crate::surfaces::prompt_box::WHY_MOST, "{why}");
    }
}

/// **The seed form is decoded strictly**: the prompt's version and the
/// frame's digest, once each, of their shapes.
#[test]
fn the_seed_form_is_decoded_strictly() {
    let frame = "a".repeat(64);
    assert_eq!(
        parse_seed(format!("prompt=3&frame={frame}").as_bytes()),
        Ok((3, frame.clone()))
    );
    for form in [
        String::new(),
        format!("prompt=0&frame={frame}"),
        "prompt=1&frame=abc".to_owned(),
        format!("prompt=1&frame={frame}&frame={frame}"),
        format!("prompt=1&frame={frame}&key=x"),
        format!("frame={frame}"),
    ] {
        assert!(parse_seed(form.as_bytes()).is_err(), "{form}");
    }
}

/// **Seed sends the prompt and every head, and keeps the answer's save
/// point** (Spec 6.4, 7.7): with no prompt saved, and with an entry
/// valueless, Seed is disabled with that reason and a post is refused
/// 422 before any frame; with the prompt and both entries valued, the page
/// names the seed's version, count and length against the bound and offers
/// Seed over the frame's digest; a post of another digest is refused 409
/// as stale; the seed then reaches admin-con as one `seed_state` of the
/// person, its bytes the contract's example exactly; admin's `state_seeded`
/// is said in the pane, and the seed's record keeps the prompt's version,
/// digest and length, each entry with its versions, key, digest and length
/// in the order first declared, and the save point; no value enters the
/// audit. admin's refusal naming `entries` is said in Weaver Web's
/// sentence, its record kept with no save point; an answer naming the
/// entries in another order is refused as malformed, its save point not
/// kept.
///
/// Perturbations (measured 2026-12-11): drop the digest's comparison in
/// `seed`, and the stale post is asked of admin-con, answering 502 when
/// no answer comes; compare the answer's entries as a set at the door, and
/// the swapped answer is taken. Measured 2026-12-18: give the connection's
/// `record_outcome` no save point, and the answer's row is missing.
#[tokio::test]
async fn seed_sends_the_prompt_and_every_head_and_keeps_the_save_point() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let uri = format!("/agents/{}/prepare/seed", o.karl);
    let frame_sha = sha256_hex(EXAMPLE.as_bytes());
    let form = format!("prompt=1&frame={frame_sha}");

    let said = page(&o).await;
    assert!(said.contains(&disabled(seed_why::NO_PROMPT)), "{said}");
    let (status, _, said) =
        send_as(&o.rig.app, "POST", &uri, Some(form.clone()), &o.bea_session).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, seed_why::NO_PROMPT)
    );

    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "You are a careful assistant.")
        .await;
    let (verbs, _) = declare(&s, &bea, &karl, "approved-verbs", Shape::Object).await;
    let (rules, _) = declare(&s, &bea, &karl, "rules", Shape::Text).await;
    save(
        &s,
        &bea,
        &karl,
        &verbs,
        0,
        r#"{ "verbs": ["add", "check"] }"#,
        PersonSource::Typed,
    )
    .await;
    let said = page(&o).await;
    assert!(said.contains(&disabled(seed_why::NO_VALUE)), "{said}");
    let (status, _, said) =
        send_as(&o.rig.app, "POST", &uri, Some(form.clone()), &o.bea_session).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, seed_why::NO_VALUE)
    );
    nothing_asked(&mut o.admin_con).await;

    save(
        &s,
        &bea,
        &karl,
        &rules,
        0,
        "\"Answer in one sentence.\"",
        PersonSource::File,
    )
    .await;
    let said = page(&o).await;
    assert!(
        said.contains(
            "The seed: the system prompt's version 1 and 2 entries, 162 of 262,144 bytes."
        ),
        "{said}"
    );
    assert!(
        said.contains("<input type=\"hidden\" name=\"prompt\" value=\"1\">"),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "<input type=\"hidden\" name=\"frame\" value=\"{frame_sha}\">"
        )),
        "{said}"
    );
    assert!(
        said.contains("<button type=\"submit\" class=\"verb\">Seed</button>"),
        "{said}"
    );

    let stale = format!("prompt=1&frame={}", "b".repeat(64));
    let (status, _, said) = send_as(&o.rig.app, "POST", &uri, Some(stale), &o.bea_session).await;
    assert_eq!((status, said.as_str()), (StatusCode::CONFLICT, SEED_STALE));
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &uri,
        Some("prompt=2&frame=".to_owned() + &frame_sha),
        &o.bea_session,
    )
    .await;
    assert_eq!((status, said.as_str()), (StatusCode::CONFLICT, SEED_STALE));
    nothing_asked(&mut o.admin_con).await;

    let (app, session, posted, at) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        form.clone(),
        uri.clone(),
    );
    let mut answered =
        tokio::spawn(async move { send_as(&app, "POST", &at, Some(posted), &session).await });
    let id = match sent_by(&mut o.admin_con, &mut answered).await {
        ToClient::SeedState {
            id,
            principal,
            sha256,
            bytes,
        } => {
            assert_eq!(bytes.decode().unwrap(), EXAMPLE.as_bytes());
            assert_eq!(sha256, frame_sha);
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == bea),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the seed, got {other:?}"),
    };
    o.admin_con.send(seeded(id, example_answer())).await;
    let (status, _, said) = answered.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let said = decoded(&said);
    assert!(
        said.contains(&format!(
            "Seeded: the system prompt's version 1 and 2 entries, save point {SAVED}."
        )),
        "{said}"
    );
    let (seeds, entries, answers) = seed_rows(&o).await;
    assert_eq!(
        seeds,
        [(
            1,
            "9c5ab41ee45930a8ce4973daee1d72bc0164db48b195d20a0f21a934ba7974c1".to_owned(),
            28,
            2
        )]
    );
    assert_eq!(
        entries,
        [
            (
                0,
                verbs.clone(),
                1,
                "approved-verbs".to_owned(),
                "746893adf5324bf6abc137ac11afd8754753ba0dfc8b111e5b4a32fe9b5a9af3".to_owned(),
                25
            ),
            (
                1,
                rules.clone(),
                1,
                "rules".to_owned(),
                "1cceca80d0174a47cc75897521e5eeb23c6290ba52c71e4cd1de6ac89df50f67".to_owned(),
                25
            ),
        ]
    );
    assert_eq!(answers, [SAVED.to_owned()]);
    let audit: Vec<String> = sqlx::query_scalar("SELECT row_to_json(a)::text FROM audit a")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    assert!(
        audit
            .iter()
            .all(|row| !row.contains("careful") && !row.contains("one sentence")),
        "no prompt or value in the audit"
    );

    let (app, session, posted, at) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        form.clone(),
        uri.clone(),
    );
    let mut answered =
        tokio::spawn(async move { send_as(&app, "POST", &at, Some(posted), &session).await });
    let id = match sent_by(&mut o.admin_con, &mut answered).await {
        ToClient::SeedState { id, .. } => id,
        other => panic!("expected the seed, got {other:?}"),
    };
    o.admin_con
        .send(seeded(
            id,
            json!({"kind": "prompt_refused", "cause": "entries"}),
        ))
        .await;
    let (status, _, said) = answered.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        decoded(&said).contains(crate::surfaces::prepare::ENTRIES_REFUSED),
        "{said}"
    );
    let (seeds, _, answers) = seed_rows(&o).await;
    assert_eq!((seeds.len(), answers.len()), (2, 1));

    // **An answer naming other entries than the seed sent is outside the
    // contract's shape**: the entries in another order are refused as
    // malformed, and no save point is kept.
    let (app, session, posted, at) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        form.clone(),
        uri.clone(),
    );
    let mut answered =
        tokio::spawn(async move { send_as(&app, "POST", &at, Some(posted), &session).await });
    let id = match sent_by(&mut o.admin_con, &mut answered).await {
        ToClient::SeedState { id, .. } => id,
        other => panic!("expected the seed, got {other:?}"),
    };
    let mut swapped = example_answer();
    swapped["entries"].as_array_mut().unwrap().reverse();
    o.admin_con.send(seeded(id, swapped)).await;
    assert!(
        matches!(
            next(&mut o.admin_con).await,
            ToClient::Refusal {
                reason: crate::link::frames::Refusal::Malformed
            }
        ),
        "the answer is refused as malformed"
    );
    let _ = answered.await.unwrap();
    let (seeds, _, answers) = seed_rows(&o).await;
    assert_eq!((seeds.len(), answers.len()), (3, 1));
}

/// **A seed past the frame's bound is refused before it is sent, and
/// said** (the Planner's note of 2026-12-11): five entries each at a
/// value's own bound pass 262,144 bytes together, so the page says why
/// beside a disabled Seed, and a post is refused 422 before any frame or
/// record.
///
/// Perturbation (measured 2026-12-11): drop the frame's bound in
/// `StateSeed::new`, and the page offers no total and says the frame is
/// refused rather than past the bound.
#[tokio::test]
async fn a_seed_past_the_frames_bound_is_refused_before_it_is_sent() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let big = format!("\"{}\"", "a".repeat(crate::state_value::WRITTEN_BOUND - 2));
    for n in 0..5 {
        let (entry, _) = declare(&s, &bea, &karl, &format!("k{n}"), Shape::Text).await;
        save(&s, &bea, &karl, &entry, 0, &big, PersonSource::Typed).await;
    }
    let said = page(&o).await;
    assert!(said.contains(&disabled(seed_why::PAST_BOUND)), "{said}");
    assert!(!said.contains("The seed: "), "{said}");
    let uri = format!("/agents/{}/prepare/seed", o.karl);
    let form = format!("prompt=1&frame={}", "a".repeat(64));
    let (status, _, said) = send_as(&o.rig.app, "POST", &uri, Some(form), &o.bea_session).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, seed_why::PAST_BOUND)
    );
    nothing_asked(&mut o.admin_con).await;
    let (seeds, _, _) = seed_rows(&o).await;
    assert!(seeds.is_empty());
}

/// **A seed asked of an admin-con that did not state `seed` is refused
/// under the hold** (Spec 7.5, 8): on a connection at version 5 the page
/// says the appliance's admin is older, and a post that
/// reaches the held ask is refused as outside what the connection carries,
/// nothing sent.
///
/// Perturbation (measured 2026-12-11): drop the `seed` capability's check
/// in `connection_check`, and the seed is asked of the version 5
/// connection, answering 502 when no answer comes.
#[tokio::test]
async fn a_seed_goes_only_to_a_connection_that_stated_seed() {
    let Some(mut o) =
        operated_saying(&["show", "seed"], &[capability::PROMPT, capability::CHECK]).await
    else {
        return;
    };
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let said = page(&o).await;
    assert!(said.contains(&disabled(seed_why::BEFORE_SIX)), "{said}");
    let frame = sha256_hex(br#"{"prompt":"p","entries":[]}"#);
    let uri = format!("/agents/{}/prepare/seed", o.karl);
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &uri,
        Some(format!("prompt=1&frame={frame}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    nothing_asked(&mut o.admin_con).await;
}

/// **An agent that takes Install state is sent no seed** (Spec 6.4): from
/// version 8 it refuses one while no schema is laid. The page says what to do
/// in its place and names no seed, a post is refused 409 with no record, and
/// an ask past the page is refused under the hold.
///
/// Perturbations: leave the `move` capability out of Seed's offer; out of the
/// post; or out of `connection_check`.
#[tokio::test]
async fn no_seed_goes_to_an_agent_that_takes_install_state() {
    let lines = ["show", "seed", "lay-schema", "install-state"];
    let states = [capability::PROMPT, capability::SEED, capability::MOVE];
    let Some(mut o) = operated_saying(&lines, &states).await else {
        return;
    };
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let said = page(&o).await;
    assert!(said.contains(&disabled(seed_why::LAY_FIRST)), "{said}");
    assert!(!said.contains("The seed: the system prompt's"), "{said}");
    let frame = sha256_hex(br#"{"prompt":"p","entries":[]}"#);
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/prepare/seed", o.karl),
        Some(format!("prompt=1&frame={frame}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::CONFLICT, seed_why::LAY_FIRST)
    );
    assert!(seed_rows(&o).await.0.is_empty());

    let asker = crate::verbs_tests::bea_asker(&o).await;
    let admission = o.rig.listener.admit_ask(&bea).unwrap();
    let Ok(seed) = crate::link::state_seed::StateSeed::new(1, "p", &[]) else {
        panic!("the seed is refused when it is made");
    };
    let asked = o
        .rig
        .listener
        .ask_under(admission, &asker, &karl, Act::SeedState(seed))
        .await
        .1;
    assert!(
        matches!(asked, Err(VerbError::OutsideCeiling { .. })),
        "the ask was placed"
    );
    nothing_asked(&mut o.admin_con).await;
}

/// **Every answer of Seed is drawn on the page that asked** (Spec 6.4): a
/// browser's htmx swaps no 422 and no 502, so an htmx post is answered with
/// the pane at 200, its outcome above it: a refusal before the ask, a seed
/// that the page did not show, and a seed sent whose answer never came. An
/// agent without a grant is said in words alone, and a post without htmx
/// keeps its status.
#[tokio::test]
async fn each_answer_of_seed_is_drawn_on_the_page() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (app, bea, session) = (o.rig.app.clone(), o.bea.clone(), o.bea_session.clone());
    let uri = format!("/agents/{}/prepare/seed", o.karl);
    let frame = sha256_hex(br#"{"prompt":"p","entries":[]}"#);
    let form = format!("prompt=1&frame={frame}");
    let pane = |said: &str| said.contains("name=\"frame\"") && !said.contains("<html");

    let (status, _, said) = send_hx(&app, "POST", &uri, Some(form.clone()), &session).await;
    let words = format!("Refused (422): {}", seed_why::NO_PROMPT);
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(decoded(&said).contains(&words) && pane(&said), "{said}");

    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let stale = format!("prompt=1&frame={}", "b".repeat(64));
    let (status, _, said) = send_hx(&app, "POST", &uri, Some(stale), &session).await;
    let words = format!("Refused (409): {SEED_STALE}");
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(decoded(&said).contains(&words) && pane(&said), "{said}");

    let other = format!("/agents/ag-{}/prepare/seed", "0".repeat(16));
    let (status, _, said) = send_hx(&app, "POST", &other, Some(form.clone()), &session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(said.contains("Refused (404)") && !pane(&said), "{said}");
    nothing_asked(&mut o.admin_con).await;

    // **Sent, and the connection ends before an answer.**
    let (at, mine) = (uri.clone(), session.clone());
    let (asked, body) = (app.clone(), form.clone());
    let mut answered =
        tokio::spawn(async move { send_hx(&asked, "POST", &at, Some(body), &mine).await });
    match sent_by(&mut o.admin_con, &mut answered).await {
        ToClient::SeedState { .. } => {}
        other => panic!("expected the seed, got {other:?}"),
    }
    drop(o.admin_con);
    let (status, _, said) = answered.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let words = crate::surfaces::prepare::SEED_NOT_CONFIRMED;
    assert!(decoded(&said).contains(words) && pane(&said), "{said}");

    // A post of a page without script keeps its status.
    let none = format!("prompt=1&frame={}", "b".repeat(64));
    let (status, _, said) = send_as(&app, "POST", &uri, Some(none), &session).await;
    assert_eq!((status, said.as_str()), (StatusCode::CONFLICT, SEED_STALE));
}
