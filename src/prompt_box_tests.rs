//! conforms: web-the-loop-page-seeds-reads-and-restores-by-name
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The system prompt box and restore by name on the Prepare state page**
//! (Spec 6.4, 7.5; the prompt box, child 3): the box reads back its four answers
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
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::system_prompt::shipped_default;
use crate::surfaces::prompt_box::{
    BEFORE_FOUR, BESIDE_THE_BOX, CUT, HOLDS_CONTROL, INSTALL_STALE, KEPT, LATEST_INSTALLED,
    NEXT_LOAD, NONE_INSTALLED, NONE_SAVED, NOT_THE_INSTALL_FORM, NOT_THE_PROMPT_FORM,
    NOT_THE_RESTORE_FORM, PAST_BOUND, PROMPT_REPLACES, READ_PENDING, SAVE_STALE, SAVE_UNCHANGED,
    SEED_ACTION, SHIPPED_MARK, TOO_LARGE_TO_CARRY, TYPED_NOT_SAVED, parse_install, parse_restore,
    parse_save, why,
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
        took: None,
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
    let id = prompt_read_asked(o).await;
    answer_from(o, id, answer, list).await;
}

/// The prompt's read reaching admin-con, of the person asking: its id.
async fn prompt_read_asked(o: &mut Operated) -> u64 {
    match next(&mut o.admin_con).await {
        ToClient::ReadPrompt { id, principal } => {
            assert!(
                matches!(&principal, Principal::Person { .. }),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the prompt's read, got {other:?}"),
    }
}

/// **The prompt's read `id` answered**, then the listing.
async fn answer_from(o: &mut Operated, id: u64, answer: Answer, list: serde_json::Value) {
    o.admin_con.send(prompt_frame(id, &answer)).await;
    let id = listing_asked(o).await;
    answer_listing(o, id, list).await;
}

/// The listing's ask reaching admin-con: its id.
async fn listing_asked(o: &mut Operated) -> u64 {
    match next(&mut o.admin_con).await {
        ToClient::Verb { id, verb, .. } if verb == "list-save-points" => id,
        other => panic!("expected the listing, got {other:?}"),
    }
}

/// **The listing `id` answered.**
async fn answer_listing(o: &mut Operated, id: u64, list: serde_json::Value) {
    let answer = FromClient::Verb {
        id,
        outcome: Some(outcome("list-save-points", 0, list)),
        error: None,
    };
    o.admin_con.send(answer).await;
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
        format!("/agents/{}/prepare/{path}", o.karl),
        method.to_owned(),
    );
    tokio::spawn(async move { send_as(&app, &method, &uri, form, &session).await })
}

/// The form's encoding of `text`, every byte outside the unreserved set
/// percent-encoded.
fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// **The form whose action is `action`**, from its tag to its end, or
/// none where the page has no such form.
fn form_html<'p>(page: &'p str, action: &str) -> Option<&'p str> {
    let at = page.find(&format!("<form method=\"post\" action=\"{action}\""))?;
    let end = page[at..].find("</form>")?;
    Some(&page[at..at + end])
}

/// **The fields the form whose action is `action` sends**, as a browser
/// sends them: each hidden field, then the textarea's text, `prompt`
/// standing for that text where given (a person's edit).
fn form_fields(page: &str, action: &str, prompt: Option<&str>) -> Option<String> {
    let form = form_html(page, action)?;
    let mut fields = Vec::new();
    let mut rest = form;
    while let Some(at) = rest.find("<input type=\"hidden\" name=\"") {
        rest = &rest[at + "<input type=\"hidden\" name=\"".len()..];
        let name_end = rest.find('"')?;
        let name = &rest[..name_end];
        let value_at = rest.find("value=\"")? + "value=\"".len();
        let value_end = value_at + rest[value_at..].find('"')?;
        fields.push(format!("{name}={}", encoded(&rest[value_at..value_end])));
    }
    if let Some(at) = form.find("<textarea id=\"prompt-text\" name=\"prompt\"") {
        let open_end = at + form[at..].find(">\n")? + 2;
        let close = open_end + form[open_end..].find("</textarea>")?;
        let text = prompt.unwrap_or(&form[open_end..close]);
        fields.push(format!("prompt={}", encoded(text)));
    }
    Some(fields.join("&"))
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
/// htmx the whole page, and the fragment opens with the page; offer
/// Install prompt with no version saved (measured 2026-12-09), and it is
/// offered.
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
    // **No version is saved**: the box holds the shipped default with its
    // mark, the read says what the agent holds, and Install prompt waits
    // for a save.
    assert!(
        page.contains(&format!("\n{}</textarea>", shipped_default())),
        "{page}"
    );
    assert!(page.contains(SHIPPED_MARK), "{page}");
    assert!(
        page.contains(&format!(
            "{KEPT} sha256 {}, save point {LATEST}.",
            &sha256_hex(HELD.as_bytes())[..12]
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "On the agent: a prompt no saved version holds (sha256 {}).",
            &sha256_hex(HELD.as_bytes())[..12]
        )),
        "{page}"
    );
    assert!(page.contains(BESIDE_THE_BOX), "{page}");
    assert!(page.contains(PROMPT_REPLACES), "{page}");
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Save</button>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "disabled aria-describedby=\"seed-why\">Install prompt</button><span class=\"why\" id=\"seed-why\">{}</span>",
            why::NOT_SAVED
        )),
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

    // **htmx asks for the box alone**, which the Prepare state page lays in
    // its first pane: no page around it.
    let (app, uri, cookie) = (
        o.rig.app.clone(),
        format!("/agents/{}/prepare/prompt", o.karl),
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
    assert!(fragment.contains(SHIPPED_MARK), "{fragment}");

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
            page.contains(&format!(
                "aria-describedby=\"prompt-bound\">\n{}</textarea>",
                shipped_default()
            )),
            "{page}"
        );
        assert!(
            page.contains(crate::surfaces::prompt_box::NO_SAVE_POINTS),
            "{page}"
        );
        assert!(page.contains(why::NONE_LOADABLE), "{page}");
    }
}

/// **A save on a rig whose admin-con reads the box**: the save posted with
/// `version`, the box's two reads answered after it, the reads `answer`.
async fn saved_reading(
    o: &mut Operated,
    session: &str,
    text: &str,
    version: i64,
    answer: Answer,
) -> (StatusCode, String) {
    let page = asked(
        o,
        "POST",
        "prompt/save",
        Some(format!("prompt={}&base={version}", encoded(text))),
        session,
    );
    answer_reads(o, answer, listing(None)).await;
    let (status, _, page) = page.await.unwrap();
    (status, decoded(&page))
}

/// The count of first records of a save of the system prompt.
async fn saves(o: &Operated) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = $1 AND answers IS NULL AND refusal IS NULL",
    )
    .bind(crate::store::system_prompt::ACTION)
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **Install prompt sends the latest saved version, and the box says what
/// the agent holds** (Spec 6.3, 7.5; the operator's word of 2026-12-08):
/// with nothing saved Install prompt is not offered and a post of it is
/// refused before any ask; a save offers it, its own form naming the
/// version and carrying the button, and that form's fields are sent; the
/// frame
/// carries that version's bytes as saved, a browser's line breaks kept, and
/// its record names the digest and the length; the box then says the agent
/// holds that version and that the latest is installed; a later save says
/// the latest differs; an install naming an older version than the latest
/// is refused stale before any ask; admin's `prompt_refused` naming `frame`
/// is the Planner's sentence, and the box keeps the saved text.
///
/// Perturbations (measured 2026-12-09): drop the check of the version the
/// form read, and the stale install is asked; say the agent's holding by
/// its digest alone, and "saved version 1" is not found; count a refused
/// seed as installed from here, and the refused install is what was last
/// installed; drop Install prompt's version field from its form (#394,
/// round 1), and the form names no version. Say admin's `prompt_refused`
/// naming `frame` in admin's words, and the Planner's sentence is not
/// found.
#[tokio::test]
async fn install_prompt_sends_the_latest_saved_version() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let path = format!("/agents/{}/prepare/prompt", o.karl);
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &path,
        Some("version=1".into()),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert_eq!(said, NONE_SAVED);
    nothing_asked(&mut o.admin_con).await;

    let written = "Be careful.\r\nSay \"why\".";
    let (status, page) = saved_reading(&mut o, &session, written, 0, Answer::None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let short = |text: &str| sha256_hex(text.as_bytes())[..12].to_owned();
    assert!(
        page.contains(&format!(
            "Saved: version 1, sha256 {}, {} bytes.",
            short(written),
            written.len()
        )),
        "{page}"
    );
    assert!(page.contains(&format!("\n{written}</textarea>")), "{page}");
    assert!(
        page.contains(&format!(
            "Saved version 1, sha256 {}, {} bytes, by bea at ",
            short(written),
            written.len()
        )),
        "{page}"
    );
    assert!(
        page.contains("On the agent: no prompt. The latest saved version, 1, differs from it."),
        "{page}"
    );
    // **Install prompt's own form names the version and carries the
    // button** (#394, round 1), and its own fields are what is sent.
    let install = form_html(&page, &path).expect("Install prompt's form");
    assert!(
        install.contains("<input type=\"hidden\" name=\"version\" value=\"1\">"),
        "{install}"
    );
    assert!(
        install.contains("<button type=\"submit\" class=\"verb\">Install prompt</button>"),
        "{install}"
    );
    let fields = form_fields(&page, &path, None).unwrap();
    assert_eq!(fields, "version=1");

    let page = asked(&o, "POST", "prompt", Some(fields), &session);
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
            "Installed: version 1, sha256 {}, {} bytes, save point {LATEST}.",
            short(written),
            written.len()
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "On the agent: saved version 1. {LATEST_INSTALLED}"
        )),
        "{page}"
    );
    let rows = o.rig.store().prompt_installs(&karl).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].sha256, sha256_hex(written.as_bytes()));
    assert_eq!(rows[0].bytes as usize, written.len());
    assert_eq!(
        o.rig
            .store()
            .system_prompt_last_installed(&karl)
            .await
            .unwrap(),
        Some(sha256_hex(written.as_bytes()))
    );

    let later = "a careful agent";
    let (status, page) = saved_reading(&mut o, &session, later, 1, Answer::Kept(written)).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(
            "On the agent: saved version 1. The latest saved version, 2, differs from it."
        ),
        "{page}"
    );
    let fields = form_fields(&page, &path, None).unwrap();
    assert_eq!(fields, "version=2");
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &path,
        Some("version=1".into()),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert_eq!(said, INSTALL_STALE);
    nothing_asked(&mut o.admin_con).await;

    let page = asked(&o, "POST", "prompt", Some(fields), &session);
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallPrompt { id, bytes, .. } => {
            assert_eq!(bytes.decode().unwrap(), later.as_bytes());
            id
        }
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
    assert!(page.contains(&format!("\n{later}</textarea>")), "{page}");
    assert_eq!(
        o.rig
            .store()
            .system_prompt_last_installed(&karl)
            .await
            .unwrap(),
        Some(sha256_hex(written.as_bytes())),
        "a refused install is not what was last installed"
    );

    for form in [
        "",
        "version=0",
        "version=a",
        "version=1&version=2",
        "prompt=x",
    ] {
        let (status, _, said) =
            send_as(&o.rig.app, "POST", &path, Some(form.into()), &session).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{form}");
        assert_eq!(said, NOT_THE_INSTALL_FORM);
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **Save checks the text before any record and keeps a refused text in
/// the box** (Spec 6.3): a prompt holding a control character, or past the
/// bound as the agent carries it, is drawn back as typed with its sentence
/// and no record; a save over an older version than the newest is stale
/// and one of the newest's text unchanged, each keeping the typed text with
/// its line; a form of another shape is refused.
///
/// Perturbations (measured 2026-12-09): let the text past its check, and
/// the control character leaves a first record; keep no typed text on a
/// stale save, and the box holds the saved text.
#[tokio::test]
async fn save_checks_the_text_and_keeps_a_refused_one() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    for (text, words) in [
        ("a\u{1}b".to_owned(), HOLDS_CONTROL),
        ("a".repeat(32_769), PAST_BOUND),
        ("\"".repeat(16_385), PAST_BOUND),
    ] {
        let (status, page) = saved_reading(&mut o, &session, &text, 0, Answer::None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{words}");
        assert!(page.contains(words), "{words}: {page}");
        assert!(page.contains(TYPED_NOT_SAVED), "{page}");
    }
    assert_eq!(saves(&o).await, 0, "no record of a prompt never saved");
    let (status, _) = saved_reading(&mut o, &session, "Be brief.", 0, Answer::None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = saved_reading(&mut o, &session, "Be terse.", 0, Answer::None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains(SAVE_STALE), "{page}");
    assert!(page.contains("\nBe terse.</textarea>"), "{page}");
    assert!(page.contains(TYPED_NOT_SAVED), "{page}");
    let (status, page) = saved_reading(&mut o, &session, "Be brief.", 1, Answer::None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains(SAVE_UNCHANGED), "{page}");
    for form in [
        "prompt=a",
        "version=0",
        "prompt=a&base=0&x=1",
        "prompt=a&prompt=b&base=0",
        "prompt=a&base=-1",
        "prompt=a&base=1x",
    ] {
        let (status, _, said) = send_as(
            &o.rig.app,
            "POST",
            &format!("/agents/{}/prepare/prompt/save", o.karl),
            Some(form.into()),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{form}");
        assert_eq!(said, NOT_THE_PROMPT_FORM);
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **The box takes text on an agent whose admin is older** (Spec 6.3; the
/// operator's word of 2026-12-08): on a connection that did not state
/// `prompt` the box opens holding the shipped default with its mark, Save
/// offered, Install prompt disabled with the version's reason and the
/// round-1 line; a save lands as version 1 and an edit as version 2, with
/// nothing asked of admin-con; the box then says nothing was installed from
/// here and the latest differs; an observer's box is read only with Save
/// disabled for `seed`, and a post of it is refused with one record.
///
/// Perturbations (measured 2026-12-09): offer Save by the connection's
/// version as Install prompt is, and the older agent's box is read only;
/// drop the surface's check for `seed`, and the observer's post is refused
/// by the store's recheck rather than with its own line.
#[tokio::test]
async fn save_takes_text_on_an_agent_whose_admin_is_older() {
    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let s = older.rig.store().clone();
    let karl: AgentId = older.karl.parse().unwrap();
    let path = format!("/agents/{}/prepare/prompt", older.karl);
    let session = older.bea_session.clone();
    let (status, _, page) = send_as(&older.rig.app, "GET", &path, None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "aria-describedby=\"prompt-bound\">\n{}</textarea>",
            shipped_default()
        )),
        "{page}"
    );
    assert!(page.contains(SHIPPED_MARK), "{page}");
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Save</button>"),
        "{page}"
    );
    assert!(page.contains(BEFORE_FOUR), "{page}");
    assert!(
        page.contains(&format!(
            "disabled aria-describedby=\"seed-why\">Install prompt</button><span class=\"why\" id=\"seed-why\">{}</span>",
            why::BEFORE_FOUR
        )),
        "{page}"
    );

    let (status, _, page) = send_as(
        &older.rig.app,
        "POST",
        &format!("{path}/save"),
        Some(format!("prompt={}&base=0", encoded("Be brief."))),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains("Saved: version 1, sha256 "), "{page}");
    assert!(page.contains("\nBe brief.</textarea>"), "{page}");
    assert!(
        page.contains(&format!(
            "{} The latest saved version, 1, differs from it.",
            crate::surfaces::prompt_box::NEVER_FROM_HERE
        )),
        "{page}"
    );
    assert!(!page.contains(SHIPPED_MARK), "{page}");
    let (status, _, page) = send_as(
        &older.rig.app,
        "POST",
        &format!("{path}/save"),
        Some(format!(
            "prompt={}&base=1",
            encoded("Be brief.\r\nBe kind.")
        )),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        decoded(&page).contains("Saved: version 2, sha256 "),
        "{page}"
    );
    let latest = s.system_prompt_latest(&karl).await.unwrap().unwrap();
    assert_eq!(
        (latest.version, latest.text.as_str()),
        (2, "Be brief.\r\nBe kind.")
    );
    assert_eq!(saves(&older).await, 2);
    nothing_asked(&mut older.admin_con).await;

    let (cay, cay_session) = signed_in(&older.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&older.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, page) = send_as(&older.rig.app, "GET", &path, None, &cay_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains("aria-describedby=\"prompt-bound\" readonly>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "disabled aria-describedby=\"save-why\">Save</button><span class=\"why\" id=\"save-why\">{}</span>",
            why::SEED_NOT_GRANTED
        )),
        "{page}"
    );
    let refusals = || {
        let pool = s.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM audit WHERE action = $1 AND refusal IS NOT NULL",
            )
            .bind(crate::store::system_prompt::ACTION)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let (status, _, said) = send_as(
        &older.rig.app,
        "POST",
        &format!("{path}/save"),
        Some("prompt=x&base=2".into()),
        &cay_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(said, why::SEED_NOT_GRANTED);
    assert_eq!(refusals().await, 1);
    assert_eq!(
        s.system_prompt_latest(&karl)
            .await
            .unwrap()
            .unwrap()
            .version,
        2
    );
    nothing_asked(&mut older.admin_con).await;
}

/// A post as the box's htmx makes it, `session`'s.
async fn htmx_post(
    app: &axum::Router,
    uri: &str,
    body: String,
    session: &str,
) -> (StatusCode, String) {
    use tower::ServiceExt;
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header(axum::http::header::ORIGIN, crate::passkeys_tests::ORIGIN)
        .header(
            axum::http::header::COOKIE,
            format!("__Host-weaver_session={session}"),
        )
        .header(
            axum::http::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .header("hx-request", "true")
        .body(axum::body::Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, decoded(std::str::from_utf8(&bytes).unwrap()))
}

/// **A save that may have landed is not said to be refused** (Spec 2.13;
/// issue #527): the box says that it is not confirmed, and keeps the text.
///
/// Perturbation: in `prompt_box::in_place`, read the status alone, and the
/// box says "Refused".
#[tokio::test]
async fn a_save_whose_outcome_is_not_known_is_not_confirmed() {
    use crate::store::commit::{FAIL_THE_READ_BACK, lose_the_commits_answer};
    use crate::surfaces::prompt_box::{NOT_CONFIRMED_SAID, REFUSED_SAID};
    let Some(older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let kind = crate::store::system_prompt::ACTION;
    lose_the_commits_answer(kind);
    FAIL_THE_READ_BACK.with(|f| f.set(Some(kind)));
    let uri = format!("/agents/{}/prepare/prompt/save", older.karl);
    let body = "prompt=Be+brief.&base=0".to_owned();
    let (status, page) = htmx_post(&older.rig.app, &uri, body, &older.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let said = format!("{NOT_CONFIRMED_SAID} (503 {})", crate::fault::UNKNOWN);
    assert!(page.contains(&said), "{page}");
    assert!(!page.contains(REFUSED_SAID), "{page}");
    assert!(page.contains("Be brief."), "{page}");
}

/// **Each write answers in the box where htmx posted it** (Spec 6.4; the
/// operator's walk of 2026-12-10, which found Save leading to a page of its
/// own): Save, Install prompt and Restore each post through htmx into
/// `#prompt-box`, which holds the box on the Prepare state page and on its
/// own page alike; a save lands and the box comes back at 200, a fragment with its
/// outcome above it; a save the store refuses unchanged, 422 to a plain
/// post, comes back at 200 with its line and the text as typed; an
/// observer's save, refused by its words alone, comes back as the box with
/// the refusal above it and the text kept as typed, while the same plain
/// post still answers 403 with the words.
///
/// Perturbations (measured 2026-12-10): answer htmx at the write's own
/// status, and the unchanged save comes back 422, which the page's htmx
/// does not swap; answer a bare refusal by its words alone, and the
/// observer's typed text is lost; drop Save's `hx-post`, and its form is
/// not the box's.
#[tokio::test]
async fn each_write_answers_in_the_box_where_htmx_posted_it() {
    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let s = older.rig.store().clone();
    let path = format!("/agents/{}/prepare/prompt", older.karl);
    let session = older.bea_session.clone();
    for (action, form) in [
        (format!("{path}/save"), "the box's Save"),
        (path.clone(), "the box's Install prompt"),
        (
            format!("/agents/{}/prepare/restore", older.karl),
            "the box's Restore",
        ),
    ] {
        assert!(
            include_str!("surfaces/templates/prompt_box.html").contains(&format!(
                "action=\"{}\" hx-post=\"{}\" hx-target=\"#prompt-box\" hx-swap=\"innerHTML\">",
                action.replace(&older.karl, "{{ b.agent_id }}"),
                action.replace(&older.karl, "{{ b.agent_id }}"),
            )),
            "{form}"
        );
    }
    let (status, _, page) = send_as(&older.rig.app, "GET", &path, None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("<div class=\"body\" id=\"prompt-box\">"),
        "the box's own page holds it where its forms post: {page}"
    );

    let (status, box_) = htmx_post(
        &older.rig.app,
        &format!("{path}/save"),
        "prompt=Be+brief.&base=0".into(),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{box_}");
    assert!(!box_.contains("<html"), "the box alone: {box_}");
    assert!(box_.contains("Saved: version 1, sha256 "), "{box_}");
    assert!(box_.contains("hx-target=\"#prompt-box\""), "{box_}");

    let (status, box_) = htmx_post(
        &older.rig.app,
        &format!("{path}/save"),
        "prompt=Be+brief.&base=1".into(),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{box_}");
    assert!(box_.contains(SAVE_UNCHANGED), "{box_}");
    assert!(box_.contains("\nBe brief.</textarea>"), "{box_}");

    let (cay, cay_session) = signed_in(&older.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&older.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, box_) = htmx_post(
        &older.rig.app,
        &format!("{path}/save"),
        "prompt=Keep+this.&base=1".into(),
        &cay_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{box_}");
    assert!(!box_.contains("<html"), "the box alone: {box_}");
    assert!(
        box_.contains(&format!("Refused (403): {}", why::SEED_NOT_GRANTED)),
        "{box_}"
    );
    assert!(
        box_.contains("\nKeep this.</textarea>"),
        "kept as typed: {box_}"
    );
    let (status, _, said) = send_as(
        &older.rig.app,
        "POST",
        &format!("{path}/save"),
        Some("prompt=Keep+this.&base=1".into()),
        &cay_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(said, why::SEED_NOT_GRANTED);
    nothing_asked(&mut older.admin_con).await;
}

/// **A refused save keeps its base until the box is read again** (Spec
/// 6.3; #394, round 1): bea's box reads version 1; version 2 is saved
/// from another read of the box; the Save of the edit from version 1 is
/// refused stale, and the box keeps the text with base 1, so a second Save of the redrawn form's own
/// fields is refused stale again and writes no version, and a text the
/// rule refuses keeps base 1 as well. A fresh read of the
/// box holds version 2 with base 2, and an edit of it lands as version 3.
///
/// Perturbations (measured 2026-12-09): draw the latest version as Save's
/// base on a refused save, or put Install prompt's version in Save's
/// field, and the redrawn form carries base 2, whose second Save would land
/// the stale edit; keep another base than the one sent with a text the rule
/// refuses, and its redrawn base is not 1.
#[tokio::test]
async fn a_refused_save_keeps_its_base_until_the_box_is_read_again() {
    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let s = older.rig.store().clone();
    let karl: AgentId = older.karl.parse().unwrap();
    let path = format!("/agents/{}/prepare/prompt", older.karl);
    let save = format!("{path}/save");
    let bea = older.bea_session.clone();
    let post = |session: &str, form: String| {
        let (app, session, save) = (older.rig.app.clone(), session.to_owned(), save.clone());
        async move {
            let (status, _, page) = send_as(&app, "POST", &save, Some(form), &session).await;
            (status, decoded(&page))
        }
    };
    let (status, page) = post(&bea, format!("prompt={}&base=0", encoded("Be brief."))).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let read = |session: &str| {
        let (app, session, path) = (older.rig.app.clone(), session.to_owned(), path.clone());
        async move {
            let (status, _, page) = send_as(&app, "GET", &path, None, &session).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            decoded(&page)
        }
    };
    let beas_box = read(&bea).await;
    let edit = form_fields(&beas_box, &save, Some("Be terse.")).unwrap();
    assert_eq!(edit, format!("base=1&prompt={}", encoded("Be terse.")));

    let other = form_fields(&read(&bea).await, &save, Some("Be kind.")).unwrap();
    let (status, page) = post(&bea, other).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("Saved: version 2, sha256 "), "{page}");

    let (status, page) = post(&bea, edit).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains(SAVE_STALE), "{page}");
    assert!(page.contains("\nBe terse.</textarea>"), "{page}");
    let again = form_fields(&page, &save, None).unwrap();
    assert_eq!(again, format!("base=1&prompt={}", encoded("Be terse.")));
    let (status, page) = post(&bea, again).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("\nBe terse.</textarea>"), "{page}");
    let latest = s.system_prompt_latest(&karl).await.unwrap().unwrap();
    assert_eq!((latest.version, latest.text.as_str()), (2, "Be kind."));
    // **A text the rule refuses keeps its base too.**
    let unfit = form_fields(&page, &save, Some("Be\u{1}terse.")).unwrap();
    let (status, page) = post(&bea, unfit).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
    assert!(page.contains(HOLDS_CONTROL), "{page}");
    let kept = form_fields(&page, &save, None).unwrap();
    assert!(kept.starts_with("base=1&"), "{kept}");

    let fresh = read(&bea).await;
    assert!(fresh.contains("\nBe kind.</textarea>"), "{fresh}");
    let edit = form_fields(&fresh, &save, Some("Be kind and terse.")).unwrap();
    assert_eq!(
        edit,
        format!("base=2&prompt={}", encoded("Be kind and terse."))
    );
    let (status, page) = post(&bea, edit).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("Saved: version 3, sha256 "), "{page}");
    nothing_asked(&mut older.admin_con).await;
}

/// **The digest the agent holds is matched up to the latest version
/// read** (Spec 6.3; #394, round 1): a version saved after the box read its
/// latest is never named beside it, so a digest only that newer version
/// holds is "a prompt no saved version holds", and the latest read is said
/// to differ from it.
///
/// Perturbation (measured 2026-12-09): match the digest against every
/// saved version, and the box names version 2 beside a latest of 1.
#[tokio::test]
async fn the_held_digest_is_matched_up_to_the_latest_read() {
    use crate::link::prompt_box::PromptBack;
    use crate::surfaces::prompt_box::{OnAgent, Read, installed_said, saves_at};
    let Some(older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    let s = older.rig.store().clone();
    let karl: AgentId = older.karl.parse().unwrap();
    let save = format!("/agents/{}/prepare/prompt/save", older.karl);
    for (text, base) in [("Be brief.", 0), ("Be kind.", 1)] {
        let (status, _, page) = send_as(
            &older.rig.app,
            "POST",
            &save,
            Some(format!("prompt={}&base={base}", encoded(text))),
            &older.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
    }
    let two = s.system_prompt_latest(&karl).await.unwrap().unwrap();
    assert_eq!(two.version, 2);
    let mut one = two.clone();
    one.version = 1;
    one.text = "Be brief.".to_owned();
    one.sha256 = sha256_hex(b"Be brief.");
    let held = Read::Got(PromptBack::Kept {
        sha256: sha256_hex(b"Be kind."),
        save_point: LATEST.into(),
        text: "Be kind.".into(),
    });
    let saves = saves_at(&s, &karl, &held, Some(one)).await.unwrap();
    assert_eq!(
        saves.on_agent,
        OnAgent::Read(Some((sha256_hex(b"Be kind."), None)))
    );
    assert_eq!(
        installed_said(saves.latest.as_ref(), &saves.on_agent),
        format!(
            "On the agent: a prompt no saved version holds (sha256 {}). The latest saved version, 1, differs from it.",
            &sha256_hex(b"Be kind.")[..12]
        )
    );
    let saves = saves_at(&s, &karl, &held, Some(two)).await.unwrap();
    assert_eq!(
        saves.on_agent,
        OnAgent::Read(Some((sha256_hex(b"Be kind."), Some(2))))
    );
}

/// **A refused save answers its refusal though its redraw is slow** (Spec
/// 6.3, 2.13; #394, rounds 1 and 2): with the write's bound short, the
/// box's read reached admin-con and its answer held past the deadline the
/// save's step four placed, a stale save still answers 409 and a save of
/// the latest's text 422, each with the typed text, since the box is read
/// again only once the bounded step has returned.
///
/// Perturbation (measured 2026-12-09): read the box again inside a bounded
/// step, and the stale save answers 503, the write not made.
#[tokio::test]
async fn a_refused_save_answers_its_refusal_though_its_redraw_is_slow() {
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: std::time::Duration = std::time::Duration::from_millis(400);
    let Some(mut o) = rigged().await else {
        return;
    };
    let session = o.bea_session.clone();
    let (status, page) = saved_reading(&mut o, &session, "Be brief.", 0, Answer::None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    for (text, base, refused, words) in [
        ("Be terse.", 0, StatusCode::CONFLICT, SAVE_STALE),
        (
            "Be brief.",
            1,
            StatusCode::UNPROCESSABLE_ENTITY,
            SAVE_UNCHANGED,
        ),
    ] {
        let watched = crate::surfaces::admin::watch();
        let page = asked(
            &o,
            "POST",
            "prompt/save",
            Some(format!("prompt={}&base={base}", encoded(text))),
            &session,
        );
        let id = prompt_read_asked(&mut o).await;
        let deadline = watched
            .deadline
            .get()
            .expect("the save's step four was placed");
        // **Held past the deadline**, a margin beyond it for a step four
        // placed after the save's.
        tokio::time::sleep_until(deadline + BOUND / 2).await;
        answer_from(&mut o, id, Answer::None, listing(None)).await;
        let (status, _, page) = page.await.unwrap();
        let page = decoded(&page);
        assert_eq!(status, refused, "{page}");
        assert!(page.contains(words), "{page}");
        assert!(page.contains(&format!("\n{text}</textarea>")), "{page}");
        assert!(page.contains(TYPED_NOT_SAVED), "{page}");
    }
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
}

/// **A save answers though the box is not read again in time** (Spec 6.3;
/// #394, round 2): with the saved-version read stalled past the redraw's
/// bound, a stale save answers 409 and a landed one 200 within the bound,
/// each with its outcome and the box's line, the stale one with its text as
/// typed, and nothing else of the box.
///
/// Perturbation (measured 2026-12-09): bound no store part of the redraw,
/// and the stale save waits out the stall and draws the box.
#[tokio::test]
async fn a_save_answers_though_the_box_is_not_read_again_in_time() {
    use crate::surfaces::prompt_box::{
        REDRAW_BOUND_FOR_TEST, SAVES_STALL_FOR_TEST, TYPED_BELOW, UNREAD,
    };
    const BOUND: std::time::Duration = std::time::Duration::from_millis(300);
    const STALL: std::time::Duration = std::time::Duration::from_secs(5);
    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let save = format!("/agents/{}/prepare/prompt/save", older.karl);
    let (status, _, page) = send_as(
        &older.rig.app,
        "POST",
        &save,
        Some(format!("prompt={}&base=0", encoded("Be brief."))),
        &older.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    REDRAW_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    SAVES_STALL_FOR_TEST.with(|s| s.set(Some(STALL)));
    for (text, base, settled, words) in [
        ("Be terse.", 0, StatusCode::CONFLICT, SAVE_STALE),
        ("Be kind.", 1, StatusCode::OK, "Saved: version 2, sha256 "),
    ] {
        let asked_at = tokio::time::Instant::now();
        let (status, _, page) = send_as(
            &older.rig.app,
            "POST",
            &save,
            Some(format!("prompt={}&base={base}", encoded(text))),
            &older.bea_session,
        )
        .await;
        let took = asked_at.elapsed();
        let page = decoded(&page);
        assert_eq!(status, settled, "{page}");
        assert!(took < STALL / 2, "answered within the bound: {took:?}");
        assert!(page.contains(words), "{page}");
        assert!(page.contains(UNREAD), "{page}");
        assert!(!page.contains("<form"), "nothing else of the box: {page}");
        let typed = format!("{TYPED_BELOW}</p>");
        if settled == StatusCode::OK {
            assert!(!page.contains(&typed), "{page}");
        } else {
            assert!(page.contains(&typed), "{page}");
            assert!(page.contains(&format!("\n{text}</textarea>")), "{page}");
        }
    }
    REDRAW_BOUND_FOR_TEST.with(|b| b.set(None));
    SAVES_STALL_FOR_TEST.with(|s| s.set(None));
    nothing_asked(&mut older.admin_con).await;
}

/// **A write's redraw shows no saved text to a person who may no longer
/// read the agent** (Spec 6.3; #398): the grant is taken away once the
/// redraw has asked the agent and before it is answered. A save that landed
/// answers 200 with its outcome and no saved text and no editor; a stale
/// save answers 409 with its outcome and its own text read only, never the
/// saved one.
///
/// Perturbation: in `prompt_box::redrawn`, load the saved text without
/// asking `readable`, and the box holds it in its editor.
#[tokio::test]
async fn a_grant_ended_before_the_redraw_shows_no_saved_text() {
    use crate::surfaces::prompt_box::NO_LONGER_READ;
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let session = o.bea_session.clone();
    for (text, base, settled, words) in [
        ("Be brief.", 0, StatusCode::OK, "Saved: version 1, sha256 "),
        ("Be terse.", 0, StatusCode::CONFLICT, SAVE_STALE),
    ] {
        let page = asked(
            &o,
            "POST",
            "prompt/save",
            Some(format!("prompt={}&base={base}", encoded(text))),
            &session,
        );
        let read = prompt_read_asked(&mut o).await;
        let ToClient::Verb { id: list, .. } = next(&mut o.admin_con).await else {
            panic!("expected the listing");
        };
        let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
        assert!(removed.ok, "{}", removed.value);
        o.admin_con.send(prompt_frame(read, &Answer::None)).await;
        o.admin_con
            .send(FromClient::Verb {
                id: list,
                outcome: Some(outcome("list-save-points", 0, listing(None))),
                error: None,
            })
            .await;
        let (status, _, page) = page.await.unwrap();
        let page = decoded(&page);
        assert_eq!(status, settled, "{page}");
        assert!(page.contains(words), "{page}");
        assert!(page.contains(NO_LONGER_READ), "{page}");
        assert!(!page.contains("<form"), "no editor: {page}");
        assert!(!page.contains(LATEST), "nothing else of the box: {page}");
        if settled == StatusCode::OK {
            assert!(!page.contains("<textarea"), "{page}");
            assert!(!page.contains("Be brief."), "{page}");
        } else {
            assert!(page.contains("\nBe terse.</textarea>"), "{page}");
            assert!(!page.contains("Be brief."), "{page}");
        }
        let again = host::grant_add(&s, &o.bea, "operator", Some(&o.karl), None).await;
        assert!(again.ok, "{}", again.value);
    }
}

/// **A read of the box asks for its reader again after the agent's reads**,
/// which take as long as the agent does: one whose grant ended meanwhile
/// meets the unknown agent and no saved text, whether the listing was asked
/// before the grant ended or not. In the second case the listing's own check
/// refuses it, and nothing of it reaches the agent.
///
/// Perturbation: in `prompt_box::box_read`, load the saved text without
/// asking `readable` again, and the box is drawn.
#[tokio::test]
async fn a_grant_ended_during_a_read_shows_no_saved_text() {
    use crate::surfaces::prompt_box::LIST_HELD_FOR_TEST;
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let session = o.bea_session.clone();
    let (status, page) = saved_reading(&mut o, &session, "Be brief.", 0, Answer::None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for listing_first in [true, false] {
        let (let_go, held) = tokio::sync::oneshot::channel();
        if !listing_first {
            LIST_HELD_FOR_TEST.with(|h| h.set(Some(held)));
        }
        let page = asked(&o, "GET", "prompt", None, &session);
        let read = prompt_read_asked(&mut o).await;
        let list = match listing_first {
            true => Some(listing_asked(&mut o).await),
            false => None,
        };
        let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
        assert!(removed.ok, "{}", removed.value);
        let _ = let_go.send(());
        o.admin_con.send(prompt_frame(read, &Answer::None)).await;
        if let Some(id) = list {
            answer_listing(&mut o, id, listing(None)).await;
        }
        let (status, _, page) = page.await.unwrap();
        assert_eq!(status, StatusCode::NOT_FOUND, "{page}");
        assert!(!page.contains("Be brief."), "{page}");
        nothing_asked(&mut o.admin_con).await;
        let again = host::grant_add(&s, &o.bea, "operator", Some(&o.karl), None).await;
        assert!(again.ok, "{}", again.value);
    }
}

/// **An answer in the box keeps its outcome though the box is not read**
/// (CodeRabbit on #411): a save that landed, its box's saved-version read
/// then failing, comes back through htmx at 200 as the box's answer, its
/// outcome with the failure's sentence and never as a refusal, with no
/// text kept as unsaved; an observer's save, refused by its words alone,
/// with the box's read stalled past the redraw's bound, answers within the
/// bound with its refusal and its text as typed.
///
/// Perturbations (measured 2026-12-10): answer the failed read by words
/// alone, and the landed save comes back "Refused (200): Saved: version
/// 1"; leave the box read beside a refusal unbounded, and the observer's
/// answer waits out the stall.
#[tokio::test]
async fn an_answer_in_the_box_keeps_its_outcome_though_the_box_is_not_read() {
    use crate::surfaces::prompt_box::{
        NOT_READ_AGAIN, REDRAW_BOUND_FOR_TEST, SAVES_FAIL_FOR_TEST, SAVES_STALL_FOR_TEST,
        TYPED_BELOW,
    };
    const BOUND: std::time::Duration = std::time::Duration::from_millis(300);
    const STALL: std::time::Duration = std::time::Duration::from_secs(5);
    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let s = older.rig.store().clone();
    let save = format!("/agents/{}/prepare/prompt/save", older.karl);
    SAVES_FAIL_FOR_TEST.with(|f| f.set(true));
    let (status, box_) = htmx_post(
        &older.rig.app,
        &save,
        "prompt=Be+brief.&base=0".into(),
        &older.bea_session,
    )
    .await;
    SAVES_FAIL_FOR_TEST.with(|f| f.set(false));
    assert_eq!(status, StatusCode::OK, "{box_}");
    assert!(box_.contains("Saved: version 1, sha256 "), "{box_}");
    assert!(box_.contains(NOT_READ_AGAIN), "{box_}");
    assert!(!box_.contains("Refused"), "never a refusal: {box_}");
    assert!(
        !box_.contains(TYPED_BELOW),
        "nothing kept as unsaved: {box_}"
    );
    assert_eq!(saves(&older).await, 1);

    let (cay, cay_session) = signed_in(&older.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&older.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    REDRAW_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    SAVES_STALL_FOR_TEST.with(|s| s.set(Some(STALL)));
    let asked_at = tokio::time::Instant::now();
    let (status, box_) = htmx_post(
        &older.rig.app,
        &save,
        "prompt=Keep+this.&base=1".into(),
        &cay_session,
    )
    .await;
    let took = asked_at.elapsed();
    REDRAW_BOUND_FOR_TEST.with(|b| b.set(None));
    SAVES_STALL_FOR_TEST.with(|s| s.set(None));
    assert_eq!(status, StatusCode::OK, "{box_}");
    assert!(took < STALL / 2, "answered within the bound: {took:?}");
    assert!(
        box_.contains(&format!("Refused (403): {}", why::SEED_NOT_GRANTED)),
        "{box_}"
    );
    assert!(
        box_.contains("\nKeep this.</textarea>"),
        "kept as typed: {box_}"
    );
    nothing_asked(&mut older.admin_con).await;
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
            &format!("/agents/{}/prepare/restore", o.karl),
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
/// 7.5): an observer reads the box and the list, Save, Install prompt and
/// Restore disabled for the grant and the box read only; an agent not
/// unloaded disables Install prompt and Restore for its operator while the
/// box still reads back; a connection that did not state `prompt` draws the
/// version line in place of the box's answer and the list, both verbs
/// disabled and nothing asked, while the box still takes text (the
/// operator's word of 2026-12-08).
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
    assert!(
        page.contains(&format!("\n{}</textarea>", shipped_default())),
        "{page}"
    );
    assert!(
        page.contains("aria-describedby=\"prompt-bound\" readonly>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "disabled aria-describedby=\"save-why\">Save</button><span class=\"why\" id=\"save-why\">{}</span>",
            why::SEED_NOT_GRANTED
        )),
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
    assert!(page.contains(KEPT), "{page}");
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Save</button>"),
        "{page}"
    );

    let Some(mut older) = operated_saying(&CEILING, &[]).await else {
        return;
    };
    set_state(&older, "unloaded").await;
    let (status, _, page) = send_as(
        &older.rig.app,
        "GET",
        &format!("/agents/{}/prepare/prompt", older.karl),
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
    assert!(!page.contains(" readonly>"), "the box takes text: {page}");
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
///
/// Perturbation: keep a `%` not before two hex digits as it stands, in
/// `strict`, and `a%QZb` is saved.
#[test]
fn the_forms_are_decoded_strictly() {
    let text = |body: &[u8]| parse_save(body).map(|(text, _)| text);
    assert!(text(b"prompt=a%FFb&base=0").is_err());
    assert!(text(b"prompt=%C3&base=0").is_err());
    assert!(parse_restore(b"save_point=a%FFb").is_err());
    assert_eq!(text(b"prompt=%EF%BF%BD&base=0").unwrap(), "\u{fffd}");
    assert_eq!(text(b"prompt=a+b%0D%0Ac&base=0").unwrap(), "a b\r\nc");
    assert_eq!(text(b"prompt=100%25+%25QZ&base=0").unwrap(), "100% %QZ");
    // **A `%` not before two hex digits refuses the form** (#427), at the
    // end of a member too.
    for body in [
        &b"prompt=a%QZb&base=0"[..],
        b"prompt=a%4&base=0",
        b"prompt=a%&base=0",
        b"prompt=a%4G&base=0",
        b"prom%pt=a&base=0",
    ] {
        assert_eq!(parse_save(body), Err(NOT_THE_PROMPT_FORM), "{body:?}");
    }
    assert_eq!(text(b"base=3&prompt=caf%C3%A9").unwrap(), "caf\u{e9}");
    assert_eq!(parse_save(b"prompt=&base=7").unwrap(), (String::new(), 7));
    assert!(text(b"prompt=a&prompt=b&base=0").is_err());
    assert!(text(b"prom%FFpt=a&base=0").is_err());
    assert!(text(b"prompt=a&base=%31").is_ok());
    assert!(text(b"prompt=a&base=1.0").is_err());
    assert!(text(b"prompt=a&base=9999999999999999999").is_err());
    assert_eq!(parse_install(b"version=12"), Ok(12));
    for body in [
        &b"version=0"[..],
        b"version=",
        b"version=+1",
        b"version=1&x=y",
    ] {
        assert_eq!(parse_install(body), Err(NOT_THE_INSTALL_FORM));
    }
}

/// **The text is checked before any record** (Spec 6.3, 7.5): a person
/// with no grant on the agent who saves text the rule refuses meets the
/// unknown agent and leaves no record; the same person's text of the
/// rule's shape is refused as the no-grant refusal, one record; their
/// Install prompt is refused so too, one record of its own.
///
/// Perturbation (measured 2026-12-05, again 2026-12-09 at the save): let
/// the text past its check, and the empty prompt leaves a refusal record.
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
                "SELECT count(*) FROM audit WHERE (action = $1 AND target_id = $2) \
                 OR action = $3",
            )
            .bind(SEED_ACTION)
            .bind(karl_id)
            .bind(crate::store::system_prompt::ACTION)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let path = format!("/agents/{}/prepare/prompt/save", o.karl);
    for refused in ["prompt=&base=0", "prompt=a%01b&base=0"] {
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
        Some("prompt=fine&base=0".into()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        refusals().await,
        1,
        "the no-grant refusal of text of its shape"
    );
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/prepare/prompt", o.karl),
        Some("version=1".into()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refusals().await, 2, "Install prompt's no-grant refusal");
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
    assert!(
        page.contains(&format!(
            "{KEPT} sha256 {}",
            &sha256_hex(HELD.as_bytes())[..12]
        )),
        "{page}"
    );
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
    assert!(
        page.contains(&format!(
            "{KEPT} sha256 {}",
            &sha256_hex(HELD.as_bytes())[..12]
        )),
        "{page}"
    );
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

/// **The grant of `seed` is judged before the saved version** (Spec 6.3;
/// #489): an observer, whose roles on the agent do not carry the line,
/// posting Install prompt with nothing saved and with a stale version is
/// refused 403 with one refusal record each, the answer saying the grant's
/// lack and nothing of what is saved; nothing is asked.
///
/// Perturbation (measured 2026-12-20): judge the grant on `show`, a line
/// the observer holds, and the post with nothing saved is answered 422.
#[tokio::test]
async fn the_grant_of_seed_is_judged_before_the_saved_version() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let path = format!("/agents/{}/prepare/prompt", o.karl);
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let refusals = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE target_id = $1 AND action = $2 \
             AND refusal = 'the roles held on the agent do not carry the verb'",
        )
        .bind(&o.karl)
        .bind(crate::surfaces::prompt_box::SEED_ACTION)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    for saved in [false, true] {
        if saved {
            crate::store::system_prompt_tests::save(&s, &o.bea, &karl, 0, "p").await;
            crate::store::system_prompt_tests::save(&s, &o.bea, &karl, 1, "q").await;
        }
        let before = refusals().await;
        let (status, _, said) = send_as(
            &o.rig.app,
            "POST",
            &path,
            Some("version=1".into()),
            &cay_session,
        )
        .await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::FORBIDDEN, why::SEED_NOT_GRANTED),
            "saved {saved}"
        );
        assert_eq!(refusals().await, before + 1, "saved {saved}");
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **Issue #397**: with the agent not read back, the box names the version
/// the install sent, not a later one holding the same text.
#[tokio::test]
async fn audit_397_the_box_names_the_version_that_was_installed() {
    let Some(mut o) = rigged().await else {
        return;
    };
    const SENT: &str = "the first text";
    const OTHER: &str = "the second text";
    let session = o.bea_session.clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let path = format!("/agents/{}/prepare/prompt", o.karl);

    let (status, page) = saved_reading(&mut o, &session, SENT, 0, Answer::None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = asked(&o, "POST", "prompt", Some("version=1".into()), &session);
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallPrompt { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome(
                "seed",
                0,
                json!({"kind": "prompt_seeded", "sha256": sha256_hex(SENT.as_bytes()),
                       "bytes": SENT.len(), "save_point": LATEST}),
            )),
            error: None,
        })
        .await;
    answer_reads(&mut o, Answer::Kept(SENT), listing(None)).await;
    let (status, _, page) = page.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    // The control: the install landed.
    let rows = o.rig.store().prompt_installs(&karl).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");

    let (status, page) = saved_reading(&mut o, &session, OTHER, 1, Answer::Kept(SENT)).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    // Version 3 holds version 1's text, and the read does not say what the
    // agent holds.
    let (status, page) = saved_reading(&mut o, &session, SENT, 2, Answer::Unknown).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("Saved: version 3, "), "{path}: {page}");
    assert!(
        page.contains("Last installed from here: saved version 1; the agent is not read back."),
        "version 1 was the one sent: {page}"
    );
}
