//! conforms: web-the-loop-page-seeds-reads-and-restores-by-name
//!
//! **The system prompt box and restore by name on the Loop page** (Spec
//! 6.3, 7.5; the prompt box, child 3): the box reads back its four answers
//! and the save points' list, Install prompt seeds the text written and a
//! refusal keeps it in the box, a prompt the rule refuses is never asked,
//! Restore names a loadable save point, and every verb is offered or
//! disabled with its first reason, against the real listener and a fake
//! admin-con at the frame level. No test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{
    FromClient, KeptPrompt, Principal, ToClient, UnkeptPrompt, UnknownPrompt, VerbOutcome,
    WireBytes, capability,
};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::surfaces::prompt_box::{
    BEFORE_FOUR, BESIDE_THE_BOX, CUT, HOLDS_CONTROL, KEPT, NEXT_LOAD, NONE_INSTALLED,
    NOT_THE_PROMPT_FORM, NOT_THE_RESTORE_FORM, PAST_BOUND, READ_PENDING, SEED_ACTION,
    TOO_LARGE_TO_CARRY, parse_prompt, parse_restore, why,
};
use crate::verbs_tests::{Operated, operated_saying, operated_saying_with};

/// The lines of a version 4 ceiling these pages ask, beside `show`.
const CEILING: [&str; 5] = ["show", "seed", "read-prompt", "list-save-points", "restore"];

/// The newest save point of the listing, of the transcript's shape.
const LATEST: &str = "0003-20261204T231500Z.save-point";
/// The older, loadable one.
const OLDER: &str = "0001-20261201T100000Z.save-point";

/// The prompt the fake agent holds.
const HELD: &str = "You are careful.\nAnswer briefly.";

/// The listing: an older loadable line, and the latest, named, holding
/// `prompt`, not loadable for its reason; older lines cut.
fn listing(prompt: Option<&str>) -> serde_json::Value {
    json!({
        "kind": "save_points",
        "lines": [
            {"name": OLDER, "sha256": "a".repeat(64), "ordinal": 1,
             "taken": "2026-12-01T10:00:00Z", "how": "published", "prompt": null,
             "loadable": true},
            {"name": LATEST, "sha256": "b".repeat(64), "ordinal": 3,
             "taken": "2026-12-04T23:15:00Z", "how": "named", "prompt": prompt,
             "loadable": "its file does not digest to its line"}
        ],
        "cut": true
    })
}

/// **The listing after `OLDER` is named** (contract section 8.12): the
/// root program makes it the latest under the next ordinal, marked as
/// named, so it is the last line, the one the next load restores.
fn listing_after_restore() -> serde_json::Value {
    let mut after = listing(None);
    after["lines"].as_array_mut().unwrap().push(json!(
        {"name": OLDER, "sha256": "a".repeat(64), "ordinal": 4,
         "taken": "2026-12-05T06:00:00Z", "how": "named", "prompt": null,
         "loadable": true}
    ));
    after
}

fn outcome(verb: &str, exit: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: "karl".into(),
        exit_code: Some(exit),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
    }
}

/// What a read of the prompt answers.
enum Answer {
    Kept(&'static str),
    None,
    Unkept,
    Unknown,
}

fn prompt_frame(id: u64, answer: &Answer) -> FromClient {
    let (mut kept, mut none, mut unkept, mut unknown) = (None, false, None, None);
    match answer {
        Answer::Kept(text) => {
            kept = Some(Box::new(KeptPrompt {
                sha256: sha256_hex(text.as_bytes()),
                save_point: LATEST.into(),
                bytes: WireBytes::of(text.as_bytes()),
            }))
        }
        Answer::None => none = true,
        Answer::Unkept => {
            unkept = Some(Box::new(UnkeptPrompt {
                sha256: "c".repeat(64),
                save_point: LATEST.into(),
            }))
        }
        Answer::Unknown => {
            unknown = Some(Box::new(UnknownPrompt {
                save_point: LATEST.into(),
            }))
        }
    }
    FromClient::Prompt {
        id,
        kept,
        none,
        unkept,
        unknown,
        outcome: None,
        error: None,
    }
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

/// **The box's two reads answered**: the prompt's read, then the listing,
/// each of the person asking.
async fn answer_reads(o: &mut Operated, answer: Answer, list: serde_json::Value) {
    match next(&mut o.admin_con).await {
        ToClient::ReadPrompt { id, principal } => {
            assert!(
                matches!(&principal, Principal::Person { .. }),
                "{principal:?}"
            );
            o.admin_con.send(prompt_frame(id, &answer)).await;
        }
        other => panic!("expected the prompt's read, got {other:?}"),
    }
    match next(&mut o.admin_con).await {
        ToClient::Verb { id, verb, .. } if verb == "list-save-points" => {
            o.admin_con
                .send(FromClient::Verb {
                    id,
                    outcome: Some(outcome("list-save-points", 0, list)),
                    error: None,
                })
                .await;
        }
        other => panic!("expected the listing, got {other:?}"),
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

/// An operator's admin-con at version 4, the agent at rest.
async fn rigged() -> Option<Operated> {
    let o = operated_saying(&CEILING, &[capability::PROMPT]).await?;
    set_state(&o, "unloaded").await;
    Some(o)
}

async fn set_state(o: &Operated, state: &str) {
    sqlx::query("UPDATE agent SET load_state = $1 WHERE agent_id = $2")
        .bind(state)
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
}

/// `session`'s request to the box's address, as its own task.
fn asked(
    o: &Operated,
    method: &str,
    path: &str,
    form: Option<String>,
    session: &str,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri, method) = (
        o.rig.app.clone(),
        session.to_owned(),
        format!("/agents/{}/loop/{path}", o.karl),
        method.to_owned(),
    );
    tokio::spawn(async move { send_as(&app, &method, &uri, form, &session).await })
}

/// The form's encoding of `text`, every byte outside the unreserved set
/// percent-encoded.
fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// **The box reads back its four answers and lists the save points**
/// (Spec 6.3, 7.5): the prompt kept is drawn in the box with its digest and
/// save point, none, unkept and unknown each with an empty box and its
/// line; the list draws each save point newest last, the last marked as
/// what the next load restores, a loadable row with its radio and one that
/// is not with its reason in its place, and the cut's line.
///
/// Perturbations: draw a row's radio whatever its reason, and the latest
/// carries a radio; drop the last row's mark, and it is not found; answer
/// htmx the whole page, and the fragment opens with the page.
#[tokio::test]
async fn the_box_reads_back_its_four_answers_and_lists_the_save_points() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    let page = asked(&o, "GET", "prompt", None, &session);
    answer_reads(&mut o, Answer::Kept(HELD), listing(Some(&"d".repeat(64)))).await;
    let (status, headers, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    crate::surfaces::assert_framed(&page);
    let page = decoded(&page);
    assert!(page.contains(&format!("\n{HELD}</textarea>")), "{page}");
    assert!(
        page.contains(&format!(
            "{KEPT} sha256 {}, save point {LATEST}.",
            &sha256_hex(HELD.as_bytes())[..12]
        )),
        "{page}"
    );
    assert!(page.contains(BESIDE_THE_BOX), "{page}");
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Install prompt</button>"),
        "{page}"
    );
    let older = page.find(OLDER).expect("the older row");
    let latest = page
        .find(&format!("{LATEST} <span"))
        .expect("the latest row");
    assert!(older < latest, "newest last: {page}");
    assert!(
        page.contains(&format!(
            "<input type=\"radio\" name=\"save_point\" value=\"{OLDER}\""
        )),
        "{page}"
    );
    assert!(
        !page.contains(&format!("value=\"{LATEST}\"")),
        "no radio for a row not loadable: {page}"
    );
    assert!(
        page.contains("<span class=\"why\">its file does not digest to its line</span>"),
        "{page}"
    );
    assert!(
        page.contains(&format!("{LATEST} <span class=\"pill\">{NEXT_LOAD}</span>")),
        "{page}"
    );
    assert!(page.contains(CUT), "{page}");
    assert!(
        page.contains(&"d".repeat(12)),
        "the prompt's digest: {page}"
    );
    assert!(page.contains("2026-12-04T23:15:00Z"), "{page}");
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Restore this save point</button>"),
        "{page}"
    );

    // **htmx asks for the box alone**, which the Loop page lays in Build's
    // column: no page around it.
    let (app, uri, cookie) = (
        o.rig.app.clone(),
        format!("/agents/{}/loop/prompt", o.karl),
        format!("__Host-weaver_session={session}"),
    );
    let fragment = tokio::spawn(async move {
        use tower::ServiceExt;
        let request = axum::http::Request::builder()
            .uri(uri)
            .header("hx-request", "true")
            .header(axum::http::header::COOKIE, cookie)
            .body(axum::body::Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    });
    answer_reads(&mut o, Answer::Kept(HELD), listing(None)).await;
    let (status, fragment) = fragment.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{fragment}");
    assert!(fragment.trim_start().starts_with("<div>"), "{fragment}");
    assert!(!fragment.contains("<html"), "{fragment}");
    assert!(fragment.contains("Install prompt"), "{fragment}");

    for (answer, words) in [
        (Answer::None, NONE_INSTALLED.to_owned()),
        (
            Answer::Unkept,
            format!(
                "A prompt is installed whose text is not kept: sha256 {}, save point {LATEST}. Installing a new prompt replaces it.",
                "c".repeat(12)
            ),
        ),
        (
            Answer::Unknown,
            format!("The save point {LATEST} does not say which prompt it holds."),
        ),
    ] {
        let page = asked(&o, "GET", "prompt", None, &session);
        answer_reads(&mut o, answer, json!({"kind": "save_points", "lines": []})).await;
        let (status, _, page) = page.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{page}");
        let page = decoded(&page);
        assert!(page.contains(&words), "{words}: {page}");
        assert!(
            page.contains("aria-describedby=\"prompt-bound\">\n</textarea>"),
            "{page}"
        );
        assert!(
            page.contains(crate::surfaces::prompt_box::NO_SAVE_POINTS),
            "{page}"
        );
        assert!(page.contains(why::NONE_LOADABLE), "{page}");
    }
}

/// **Install prompt seeds the text written, and a refusal keeps it in the
/// box** (Spec 7.5): the frame carries the person, the digest and the bytes
/// as written, a browser's line breaks kept; its record names the digest
/// and the length; the page says it installed and reads back. admin's
/// `prompt_refused` naming `frame` is the Planner's sentence and the typed
/// text stays. A prompt holding a control character, or past the bound as
/// the agent carries it, is never asked and no record is written.
///
/// Perturbations: say admin's `prompt_refused` naming `frame` in admin's
/// words, and the Planner's sentence is not found; keep no typed text on a
/// refusal, and the box holds the read's text.
#[tokio::test]
async fn install_prompt_seeds_the_text_written_and_a_refusal_keeps_it() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let written = "Be careful.\r\nSay \"why\".";
    let page = asked(
        &o,
        "POST",
        "prompt",
        Some(format!("prompt={}", encoded(written))),
        &session,
    );
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallPrompt {
            id,
            principal,
            sha256,
            bytes,
        } => {
            assert_eq!(bytes.decode().unwrap(), written.as_bytes());
            assert_eq!(sha256, sha256_hex(written.as_bytes()));
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == o.bea),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome(
                "seed",
                0,
                json!({"kind": "prompt_seeded", "sha256": sha256_hex(written.as_bytes()),
                       "bytes": written.len(), "save_point": LATEST}),
            )),
            error: None,
        })
        .await;
    answer_reads(&mut o, Answer::Kept(written), listing(None)).await;
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "Installed: sha256 {}, {} bytes, save point {LATEST}.",
            &sha256_hex(written.as_bytes())[..12],
            written.len()
        )),
        "{page}"
    );
    assert!(page.contains(&format!("\n{written}</textarea>")), "{page}");
    let rows = o.rig.store().prompt_installs(&karl).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].sha256, sha256_hex(written.as_bytes()));
    assert_eq!(rows[0].bytes as usize, written.len());

    let too_large = "a careful agent";
    let page = asked(
        &o,
        "POST",
        "prompt",
        Some(format!("prompt={}", encoded(too_large))),
        &session,
    );
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallPrompt { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome(
                "seed",
                1,
                json!({"kind": "prompt_refused", "cause": "frame"}),
            )),
            error: None,
        })
        .await;
    answer_reads(&mut o, Answer::Kept(written), listing(None)).await;
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains(TOO_LARGE_TO_CARRY), "{page}");
    assert!(
        page.contains(&format!("\n{too_large}</textarea>")),
        "{page}"
    );

    let (pool, karl_id) = (o.rig.store().pool.clone(), o.karl.clone());
    let seeds = || {
        let (pool, karl_id) = (pool.clone(), karl_id.clone());
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM audit WHERE action = 'seed' AND target_id = $1",
            )
            .bind(karl_id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let before = seeds().await;
    for (text, words) in [
        ("a\u{1}b".to_owned(), HOLDS_CONTROL),
        ("a".repeat(32_769), PAST_BOUND),
        ("\"".repeat(16_385), PAST_BOUND),
    ] {
        let page = asked(
            &o,
            "POST",
            "prompt",
            Some(format!("prompt={}", encoded(&text))),
            &session,
        );
        answer_reads(&mut o, Answer::None, listing(None)).await;
        let (status, _, page) = page.await.unwrap();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
        let page = decoded(&page);
        assert!(page.contains(words), "{words}: {page}");
        nothing_asked(&mut o.admin_con).await;
    }
    assert_eq!(seeds().await, before, "no record of a prompt never asked");

    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/prompt", o.karl),
        Some("prompt=a&prompt=b".into()),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(said, NOT_THE_PROMPT_FORM);
}

/// **Restore names a loadable save point** (Spec 7.5): the frame carries
/// the person and the name picked, the page says the next load restores it
/// and lists the save points again; a form naming no save point of its
/// shape is refused before any ask.
///
/// Perturbation: take any save point at the form, and the empty name is
/// asked rather than refused; mark a row other than the last (measured
/// 2026-12-05), and the save point named is not the one marked.
#[tokio::test]
async fn restore_names_a_loadable_save_point() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    let page = asked(
        &o,
        "POST",
        "restore",
        Some(format!("save_point={}", encoded(OLDER))),
        &session,
    );
    let id = match next(&mut o.admin_con).await {
        ToClient::RestoreNamed {
            id,
            principal,
            save_point,
        } => {
            assert_eq!(save_point, OLDER);
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == o.bea),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the named restore, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome(
                "restore",
                0,
                json!({"kind": "restore_named", "save_point": "a".repeat(64), "name": OLDER}),
            )),
            error: None,
        })
        .await;
    answer_reads(&mut o, Answer::None, listing_after_restore()).await;
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(&format!("Named: the next load restores {OLDER}.")),
        "{page}"
    );
    // **The list read again marks the save point named**, the last line,
    // and the banner and the mark agree.
    let marked = format!("<span class=\"pill\">{NEXT_LOAD}</span>");
    assert_eq!(page.matches(&marked).count(), 1, "{page}");
    let at = page.find(&marked).unwrap();
    let row = &page[page[..at].rfind("<tr>").unwrap()..at];
    assert!(row.contains(OLDER) && !row.contains(LATEST), "{row}");
    let karl: AgentId = o.karl.parse().unwrap();
    let rows = o.rig.store().restores_named(&karl).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].save_point, OLDER);

    for form in ["save_point=", "save_point=a%01b", "name=x"] {
        let (status, _, said) = send_as(
            &o.rig.app,
            "POST",
            &format!("/agents/{}/loop/restore", o.karl),
            Some(form.into()),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{form}");
        assert_eq!(said, NOT_THE_RESTORE_FORM);
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **Each verb is offered or disabled with its first reason** (Spec 6.3,
/// 7.5): an observer reads the box and the list, Install prompt and
/// Restore disabled for the grant and the box read only; an agent not
/// unloaded disables both for its operator while the box still reads back;
/// a connection that did not state `prompt` draws the version line in place
/// of the box's answer and the list, both verbs disabled, and nothing is
/// asked. The Loop page loads the box from its address.
///
/// Perturbations: draw Install prompt offered whatever its reason, and the
/// observer's page carries an enabled button; let Restore ignore the
/// agent's state, and the running agent's page names one reason; say the
/// box's line on the list too, and the older service's page names the
/// prompt twice and the save points never.
#[tokio::test]
async fn each_verb_is_offered_or_disabled_with_its_first_reason() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = asked(&o, "GET", "prompt", None, &cay_session);
    answer_reads(&mut o, Answer::Kept(HELD), listing(None)).await;
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains(&format!("\n{HELD}</textarea>")), "{page}");
    assert!(
        page.contains("aria-describedby=\"prompt-bound\" readonly>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "disabled aria-describedby=\"seed-why\">Install prompt</button><span class=\"why\" id=\"seed-why\">{}</span>",
            why::SEED_NOT_GRANTED
        )),
        "{page}"
    );
    assert!(page.contains(why::RESTORE_NOT_GRANTED), "{page}");
    assert!(!page.contains("class=\"verb\">Install prompt"), "{page}");

    set_state(&o, "idle").await;
    let session = o.bea_session.clone();
    let page = asked(&o, "GET", "prompt", None, &session);
    answer_reads(&mut o, Answer::Kept(HELD), listing(None)).await;
    let (_, _, page) = page.await.unwrap();
    let page = decoded(&page);
    assert_eq!(page.matches(why::NOT_UNLOADED).count(), 2, "{page}");
    assert!(page.contains(&format!("\n{HELD}</textarea>")), "{page}");

    let (status, _, loop_page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{loop_page}");
    assert!(
        loop_page.contains(&format!(
            "id=\"prompt-box\" hx-get=\"/agents/{0}/loop/prompt\" hx-trigger=\"load\" hx-swap=\"innerHTML\"><p class=\"note read\"><a href=\"/agents/{0}/loop/prompt\">{1}</a>",
            o.karl,
            crate::surfaces::loop_grid::PROMPT_LINK
        )),
        "{loop_page}"
    );

    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let (status, _, page) = send_as(
        &older.rig.app,
        "GET",
        &format!("/agents/{}/loop/prompt", older.karl),
        None,
        &older.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    // **In plain words** (the operator's walk of 2026-12-08): the box's
    // line says the appliance's admin service is older and a newer one
    // can take a prompt, the box read only; the list's says so of the save
    // points.
    assert_eq!(page.matches(BEFORE_FOUR).count(), 1, "{page}");
    assert_eq!(
        page.matches(crate::surfaces::prompt_box::BEFORE_FOUR_SAVE_POINTS)
            .count(),
        1,
        "{page}"
    );
    assert!(page.contains(" readonly>"), "the box read only: {page}");
    assert!(!page.contains("operator contract"), "{page}");
    assert_eq!(page.matches(why::BEFORE_FOUR).count(), 2, "{page}");
    nothing_asked(&mut older.admin_con).await;
}

/// **The forms are decoded strictly** (the review of 2026-12-05): bytes
/// that are not UTF-8 are refused, never turned into U+FFFD and installed;
/// a U+FFFD sent as its own bytes is taken, `+` is a space, and a `%` not
/// before two hex digits is kept.
///
/// Perturbation (measured 2026-12-05): decode the bytes lossily, and
/// `a%FFb` is taken.
#[test]
fn the_forms_are_decoded_strictly() {
    assert!(parse_prompt(b"prompt=a%FFb").is_err());
    assert!(parse_prompt(b"prompt=%C3").is_err());
    assert!(parse_restore(b"save_point=a%FFb").is_err());
    assert_eq!(parse_prompt(b"prompt=%EF%BF%BD").unwrap(), "\u{fffd}");
    assert_eq!(parse_prompt(b"prompt=a+b%0D%0Ac").unwrap(), "a b\r\nc");
    assert_eq!(parse_prompt(b"prompt=100%25+%zz%").unwrap(), "100% %zz%");
    assert_eq!(parse_prompt(b"prompt=caf%C3%A9").unwrap(), "caf\u{e9}");
    assert!(parse_prompt(b"prompt=a&prompt=b").is_err());
    assert!(parse_prompt(b"prom%FFpt=a").is_err());
}

/// **The text is checked before any record** (Spec 6.3, 7.5): a person
/// with no grant on the agent who posts text the rule refuses meets the
/// unknown agent and leaves no record; the same person's text of the
/// rule's shape is refused as the no-grant refusal, one record.
///
/// Perturbation (measured 2026-12-05): let the text past its check, and
/// the empty prompt leaves a refusal record.
#[tokio::test]
async fn the_prompts_text_is_checked_before_any_record() {
    let Some(o) = rigged().await else {
        return;
    };
    let (pool, karl_id) = (o.rig.store().pool.clone(), o.karl.clone());
    let refusals = || {
        let (pool, karl_id) = (pool.clone(), karl_id.clone());
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM audit WHERE action = $1 AND target_id = $2",
            )
            .bind(SEED_ACTION)
            .bind(karl_id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let path = format!("/agents/{}/loop/prompt", o.karl);
    for refused in ["prompt=", "prompt=a%01b"] {
        let (status, _, _) = send_as(
            &o.rig.app,
            "POST",
            &path,
            Some(refused.into()),
            &o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    }
    assert_eq!(refusals().await, 0, "no record of text the rule refuses");
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        &path,
        Some("prompt=fine".into()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        refusals().await,
        1,
        "the no-grant refusal of text of its shape"
    );
}

/// **A read that ended is drawn though the other is still waited for**
/// (the review of 2026-12-05): the prompt's read answered and the listing
/// not, the page at its wait draws the prompt's text and says the list
/// pending.
///
/// Perturbation (measured 2026-12-05): drop the prompt's publication,
/// and the box is drawn without its text.
#[tokio::test]
async fn a_read_that_ended_is_drawn_though_the_other_is_waited_for() {
    let Some(mut o) = operated_saying_with(
        &CEILING,
        &[capability::PROMPT],
        std::time::Duration::from_secs(4),
    )
    .await
    else {
        return;
    };
    set_state(&o, "unloaded").await;
    let session = o.bea_session.clone();
    let page = asked(&o, "GET", "prompt", None, &session);
    match next(&mut o.admin_con).await {
        ToClient::ReadPrompt { id, .. } => {
            o.admin_con
                .send(prompt_frame(id, &Answer::Kept(HELD)))
                .await
        }
        other => panic!("expected the prompt's read, got {other:?}"),
    }
    match next(&mut o.admin_con).await {
        ToClient::Verb { verb, .. } if verb == "list-save-points" => {}
        other => panic!("expected the listing, got {other:?}"),
    }
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains(&format!("\n{HELD}</textarea>")), "{page}");
    assert_eq!(page.matches(READ_PENDING).count(), 1, "{page}");
}

/// **The listing's ask never holds a prompt read that ended** (the review
/// of 2026-12-05): the listing's ask stopped before it is placed, the
/// prompt's read answered, the page at its wait draws the prompt's text
/// and says the list pending.
///
/// Perturbation (measured 2026-12-05): wait on the prompt's answer only
/// once the listing's ask is placed, and the box is drawn without its text.
#[tokio::test]
async fn the_listings_ask_never_holds_a_prompt_read_that_ended() {
    use crate::link::listener::AskPoint;
    let Some(mut o) = operated_saying_with(
        &CEILING,
        &[capability::PROMPT],
        std::time::Duration::from_secs(4),
    )
    .await
    else {
        return;
    };
    set_state(&o, "unloaded").await;
    // The prompt's ask takes the first pause, the listing's the second.
    let (prompt_reached, prompt_release) = o.rig.listener.pause_ask_at(AskPoint::BeforeHold);
    let (list_reached, list_release) = o.rig.listener.pause_ask_at(AskPoint::BeforeHold);
    let session = o.bea_session.clone();
    let page = asked(&o, "GET", "prompt", None, &session);
    prompt_reached.notified().await;
    prompt_release.notify_one();
    match next(&mut o.admin_con).await {
        ToClient::ReadPrompt { id, .. } => {
            list_reached.notified().await;
            o.admin_con
                .send(prompt_frame(id, &Answer::Kept(HELD)))
                .await
        }
        other => panic!("expected the prompt's read, got {other:?}"),
    }
    let (status, _, page) = page.await.unwrap();
    list_release.notify_one();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains(&format!("\n{HELD}</textarea>")), "{page}");
    assert_eq!(page.matches(READ_PENDING).count(), 1, "{page}");
}

/// **A read never started keeps its reason** (the review of 2026-12-05):
/// whether the other read ended, its task ended without a word or the wait
/// passed, a read not offered is said as not offered, for its reason; an
/// offered read is drawn as it ended, refused where its task ended without
/// it, and pending past the wait.
///
/// Perturbation (measured 2026-12-05): wait on a read not offered as on
/// one offered, and it is said refused or pending.
#[tokio::test]
async fn a_read_never_started_keeps_its_reason() {
    use crate::link::listener::VerbError;
    use crate::surfaces::prompt_box::{Read, waited};
    let soon = || tokio::time::Instant::now() + std::time::Duration::from_millis(100);
    for ended in [true, false] {
        let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), VerbError>>();
        if ended {
            drop(tx);
        } else {
            std::mem::forget(tx);
        }
        let read = waited(false, Some(why::LIST_NOT_GRANTED), soon(), rx).await;
        assert!(
            matches!(read, Read::NotOffered(why) if why == why::LIST_NOT_GRANTED),
            "ended {ended}"
        );
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), VerbError>>();
    drop(tx);
    assert!(matches!(
        waited(true, None, soon(), rx).await,
        Read::Refused(VerbError::Server(_))
    ));
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), VerbError>>();
    let pending = waited(true, None, soon(), rx).await;
    drop(tx);
    assert!(matches!(pending, Read::Pending));
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), VerbError>>();
    tx.send(Ok(())).unwrap();
    assert!(matches!(
        waited(true, None, soon(), rx).await,
        Read::Got(())
    ));
}
