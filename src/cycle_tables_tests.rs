//! conforms: web-the-tables-are-installed-restoring-then-clearing
//!
//! **The tables installed alone, from the State lane** (Spec 6.5, act d):
//! the form by the grant, the switch and the load state, drawn with nothing
//! asked; the install asked of a fake admin-con at the frame level through
//! the real listener, the rows Install state gathers, and admin's answers
//! said; the latest tables-form run drawn from the trace. No test reaches
//! an agent.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::frames::{FromClient, ToClient, VerbFault, VerbOutcome, capability};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::prepare_move_tests::{MOVED, approved_route, laid, route_row, row, template};
use crate::store::AgentId;
use crate::surfaces::cycle_tables::{
    ANSWERED, EMPTIED, FORM_REFUSED, INSTALLED, NO_TABLES_GRANT, NOT_ASKED, NOT_CONFIRMED,
    NOT_DOWN, NOT_KNOWN, NOT_THE_FORM, TABLES_PENDING, UNANSWERED, UNLOAD_THERE, WHAT_IT_DOES,
};
use crate::surfaces::prepare_move::{INSTALL_STALE, INSTALL_UNCHECKED, INSTALL_UNKEPT, why};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying};

const CEILING: [&str; 2] = ["show", "install-tables"];

/// An operator's admin-con stating `hold`, the agent at rest, the version
/// `MOVED` staged and laid with its one approved route and a node row; the
/// version's identity.
async fn rig() -> Option<(Operated, String)> {
    rig_on(operated_saying(&CEILING, &[capability::HOLD]).await?).await
}

/// As [`rig`], the listener's silence bound `silence`.
async fn rig_with(silence: std::time::Duration) -> Option<(Operated, String)> {
    rig_on(crate::verbs_tests::operated_saying_with(&CEILING, &[capability::HOLD], silence).await?)
        .await
}

async fn rig_on(o: Operated) -> Option<(Operated, String)> {
    let s = o.rig.store().clone();
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&s.pool)
        .await
        .unwrap();
    let karl: AgentId = o.karl.parse().unwrap();
    let moved = template(&s, &o.bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &o.bea, &karl, &moved, None).await;
    approved_route(&o, &moved).await;
    row(&o, &moved, "node", "1", r#"{"id":1,"label":"a"}"#).await;
    laid(&o, &moved).await;
    Some((o, moved))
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

async fn audited(o: &Operated) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE target_id = $1")
        .bind(&o.karl)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

async fn column(o: &Operated, app: &axum::Router, session: &str, open: &str) -> String {
    let (status, _, page) = send_as(
        app,
        "GET",
        &format!("/agents/{}/cycle?open={open}", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The offered form's version and digest.
fn offered(page: &str) -> (String, String) {
    let value = |name: &str| {
        let at = page
            .find(&format!(r#"name="{name}" value=""#))
            .unwrap_or_else(|| panic!("no {name} offered: {page}"))
            + name.len()
            + 15;
        page[at..at + page[at..].find('"').unwrap()].to_owned()
    };
    (value("laid"), value("digest"))
}

fn disabled_with(why: &str) -> String {
    format!(
        r#"disabled aria-describedby="tables-install-why">Install the tables</button></form><span class="why" id="tables-install-why">{why}</span>"#
    )
}

fn posted(
    o: &Operated,
    app: &axum::Router,
    session: &str,
    form: String,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri) = (
        app.clone(),
        session.to_owned(),
        format!("/agents/{}/cycle/tables/install", o.karl),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, Some(form), &session).await })
}

fn ran(answer: serde_json::Value) -> VerbOutcome {
    let ok = answer["kind"].as_str() == Some("tables_installed");
    VerbOutcome {
        verb: "install-tables".into(),
        agent: "karl".into(),
        exit_code: Some(if ok { 0 } else { 1 }),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// The install, posted from the offered form and answered with `answer`
/// (its digest and length filled in at `tables_installed`); the frame's
/// object and the answer page.
async fn installed(
    o: &mut Operated,
    app: &axum::Router,
    answer: serde_json::Value,
) -> (serde_json::Value, String) {
    let page = column(o, app, &o.bea_session.clone(), "tables").await;
    let (laid, digest) = offered(&page);
    let asked = posted(
        o,
        app,
        &o.bea_session.clone(),
        format!("laid={laid}&digest={digest}"),
    );
    let (id, sha256, sent) = match next_frame(&mut o.admin_con).await {
        ToClient::InstallTables {
            id, sha256, bytes, ..
        } => (id, sha256, bytes.decode().unwrap()),
        other => panic!("expected the tables, got {other:?}"),
    };
    assert_eq!(sha256, digest);
    let mut answer = answer;
    if answer["kind"] == "tables_installed" {
        answer["sha256"] = sha256.into();
        answer["bytes"] = sent.len().into();
    }
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(ran(answer)),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    (serde_json::from_slice(&sent).unwrap(), decoded(&page))
}

/// **The form is drawn where granted and offered where the agent is down**
/// (Spec 6.5, act d): with installs switched off, disabled saying so and
/// the post 403; on, offered with what it sends and what it does, drawn
/// with nothing asked and no record; the agent loaded, disabled with its
/// reason; the observer, no form and the grant's lack said; an agent
/// without a grant answered as an unknown one.
///
/// Perturbation (measured 2026-12-18): offer the form whatever the load
/// state, and the loaded agent's is not disabled.
///
/// **Where the reason says to unload the agent first, a link beside it
/// leads to the agent's own page** (Spec 6.5; the Planner's audit of
/// 2026-12-24), since this page holds no lifecycle verb; a form disabled
/// because installs are switched off carries no such link. Perturbation
/// (measured 2026-12-24): drop the link from `cycle_page.html`, and the
/// loaded agent's page fails "no link to the agent's page beside the
/// reason".
#[tokio::test]
async fn the_install_form_is_drawn_where_granted_and_the_agent_is_down() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let s = o.rig.store().clone();
    let (off, on) = (o.rig.app.clone(), o.rig.with_install_state());

    let page = column(&o, &off, &o.bea_session, "tables").await;
    assert!(page.contains(&disabled_with(why::SWITCHED_OFF)), "{page}");
    assert!(
        !page.contains(UNLOAD_THERE),
        "a reason that names no unload links to none: {page}"
    );
    let (status, _, said) = posted(&o, &off, &o.bea_session, "laid=x&digest=y".into())
        .await
        .unwrap();
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, why::SWITCHED_OFF)
    );

    let before = audited(&o).await;
    let page = column(&o, &on, &o.bea_session, "tables").await;
    assert!(
        page.contains("Install the tables: 1 table and 1 row, "),
        "{page}"
    );
    assert!(page.contains(WHAT_IT_DOES), "{page}");
    nothing_asked(&mut o.admin_con).await;
    assert_eq!(audited(&o).await, before);

    sqlx::query("UPDATE agent SET load_state = 'idle' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&s.pool)
        .await
        .unwrap();
    let page = column(&o, &on, &o.bea_session, "tables").await;
    assert!(page.contains(&disabled_with(NOT_DOWN)), "{page}");
    // **The reason leads to where it can be done** (Spec 6.5): this page
    // holds no lifecycle verb, so "unload it first" is followed by a link
    // to the agent's own page, where Load and Unload stand.
    let there = format!(
        r#"{} <a href="/agents/{}">{UNLOAD_THERE}</a>"#,
        disabled_with(NOT_DOWN),
        o.karl
    );
    assert!(
        page.contains(&there),
        "no link to the agent's page beside the reason: {page}"
    );
    assert!(
        !page.contains(&format!(r#"action="/agents/{}/verb""#, o.karl)),
        "the data cycle page holds a verb form: {page}"
    );

    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = column(&o, &on, &cat_session, "tables").await;
    assert!(!page.contains("/cycle/tables/install"), "{page}");
    assert!(page.contains(NO_TABLES_GRANT), "{page}");

    let (_dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (status, _, _) = send_as(
        &on,
        "GET",
        &format!("/agents/{}/cycle?open=tables", o.karl),
        None,
        &dan_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **The install sends the rows Install state sends, for the nine tables
/// alone** (Spec 6.5, act d; the operator's answer Q3 of 2026-12-18): the
/// frame is `routes` with its approved row as Install state spells it, the
/// node table's row not sent; a form not of its shape is 400 and one not
/// the install the page showed is 409, each drawn on the framed page with
/// the way back, with no frame and no record, the 400 from a person with no
/// grant too; the observer's post is refused with its one record.
///
/// Perturbation (measured 2026-12-18): build the install from no rows, and
/// none can be made: the stale form is answered 422 where 409 is due.
/// Measured 2026-12-19: answer the stale form as plain text, and the page
/// is not framed.
#[tokio::test]
async fn the_install_sends_the_rows_install_state_sends() {
    let Some((mut o, moved)) = rig().await else {
        return;
    };
    let s = o.rig.store().clone();
    let on = o.rig.with_install_state();
    let (_dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let before = audited(&o).await;
    let bea = o.bea_session.clone();
    for (who, form, status, said) in [
        (
            &bea,
            "laid=x&digest=y".to_owned(),
            StatusCode::BAD_REQUEST,
            NOT_THE_FORM,
        ),
        (
            &bea,
            format!("laid={moved}&digest={}&extra=1", "a".repeat(64)),
            StatusCode::BAD_REQUEST,
            NOT_THE_FORM,
        ),
        (
            &dan_session,
            "laid=x&digest=y".to_owned(),
            StatusCode::BAD_REQUEST,
            NOT_THE_FORM,
        ),
        (
            &bea,
            format!("laid={moved}&digest={}", "a".repeat(64)),
            StatusCode::CONFLICT,
            INSTALL_STALE,
        ),
    ] {
        let (got, _, body) = posted(&o, &on, who, form.clone()).await.unwrap();
        assert_eq!(got, status, "{form}: {body}");
        crate::surfaces::assert_framed(&body);
        let body = decoded(&body);
        assert!(body.contains(FORM_REFUSED), "{form}: {body}");
        assert!(body.contains(said), "{form}: {body}");
        assert!(body.contains("?open=tables"), "{form}: {body}");
    }
    assert_eq!(audited(&o).await, before);
    nothing_asked(&mut o.admin_con).await;

    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = column(&o, &on, &o.bea_session, "tables").await;
    let (laid, digest) = offered(&page);
    let before = audited(&o).await;
    let (status, _, _) = posted(
        &o,
        &on,
        &cat_session,
        format!("laid={laid}&digest={digest}"),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(audited(&o).await, before + 1);
    nothing_asked(&mut o.admin_con).await;

    let (frame, _) = installed(
        &mut o,
        &on,
        serde_json::json!({"kind": "tables_installed", "save_point": "d0c0ffee"}),
    )
    .await;
    assert_eq!(
        frame,
        serde_json::json!({"entries": [{"key": "routes",
            "value": [serde_json::from_str::<serde_json::Value>(&route_row(&o)).unwrap()]}]})
    );
}

/// **A published save point is said and the channels said emptied** (Spec
/// 6.5, act d; the contract's sections 8.18 and 8.19): the answer page
/// names the save point, what was kept, that each channel's conversation
/// was emptied, and links the channels' column.
///
/// Perturbation (measured 2026-12-18): drop the emptied sentence from the
/// answer, and the page does not say it.
#[tokio::test]
async fn a_published_save_point_is_shown_and_the_channels_are_said_emptied() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    let (_, page) = installed(
        &mut o,
        &on,
        serde_json::json!({"kind": "tables_installed", "save_point": "d0c0ffee"}),
    )
    .await;
    assert!(
        page.contains("Installed the tables: 1 table and 1 row, save point d0c0ffee. Every other row, entry and event and the prompt are kept."),
        "{page}"
    );
    assert!(page.contains(EMPTIED), "{page}");
    assert!(page.contains(&heading(INSTALLED)), "{page}");
    assert!(
        page.contains(&format!("/agents/{}/cycle?open=channels", o.karl)),
        "{page}"
    );
    assert!(!page.contains(INSTALL_UNKEPT), "{page}");
    assert!(!page.contains(INSTALL_UNCHECKED), "{page}");
}

/// **A save point this server did not keep, or cannot read back, is said**
/// (Spec 6.5, act d, as Install state's): the connection keeps the save
/// point with the `ok` outcome (#472) and the page reads it back; where the
/// row cannot be written the page says it was not kept, and where it was
/// kept but cannot be read, that it could not check, never that it was not
/// kept.
///
/// Perturbation (measured 2026-12-19): read a failed read back as unkept,
/// and the unreadable install's page says it was not kept.
#[tokio::test]
async fn a_save_point_not_kept_or_not_read_back_is_said() {
    // Not kept: the row's insert raises.
    let Some((mut o, _)) = rig().await else {
        return;
    };
    sqlx::raw_sql(
        "CREATE FUNCTION wwt_refuse() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'refused for the test'; END $$; \
         CREATE TRIGGER wwt_refuse BEFORE INSERT ON tables_install_answer \
         FOR EACH ROW EXECUTE FUNCTION wwt_refuse()",
    )
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let on = o.rig.with_install_state();
    let (_, page) = installed(
        &mut o,
        &on,
        serde_json::json!({"kind": "tables_installed", "save_point": "d0c0ffee"}),
    )
    .await;
    assert!(page.contains(INSTALL_UNKEPT), "{page}");
    assert!(!page.contains(INSTALL_UNCHECKED), "{page}");

    // Kept, and not read back: a policy that raises on every row read.
    let Some((mut o, _)) = rig().await else {
        return;
    };
    sqlx::raw_sql(
        "CREATE FUNCTION wwt_unreadable() RETURNS boolean LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'unreadable for the test'; END $$; \
         CREATE POLICY wwt_read ON tables_install_answer FOR SELECT USING (wwt_unreadable()); \
         CREATE POLICY wwt_write ON tables_install_answer FOR INSERT WITH CHECK (true); \
         ALTER TABLE tables_install_answer ENABLE ROW LEVEL SECURITY; \
         ALTER TABLE tables_install_answer FORCE ROW LEVEL SECURITY",
    )
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let on = o.rig.with_install_state();
    let (_, page) = installed(
        &mut o,
        &on,
        serde_json::json!({"kind": "tables_installed", "save_point": "d0c0ffee"}),
    )
    .await;
    assert!(page.contains(INSTALL_UNCHECKED), "{page}");
    assert!(!page.contains(INSTALL_UNKEPT), "{page}");
}

/// **A refusal at the run's leave is said not known** (Spec 6.5, act d;
/// the contract's section 8.18): `save_point_not_taken` and `malformed`
/// are each said not known, never as the rows refused; another refusal is
/// said in its words.
///
/// Perturbation (measured 2026-12-18): say them as any other refusal, and
/// the page does not say not known. Measured 2026-12-20: head every answer
/// as installed, and these pages are headed so.
#[tokio::test]
async fn a_refusal_at_the_leave_is_said_not_known() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    for answer in [
        serde_json::json!({"kind": "save_point_not_taken", "published": false}),
        serde_json::json!({"kind": "malformed"}),
    ] {
        let (_, page) = installed(&mut o, &on, answer.clone()).await;
        assert!(page.contains(NOT_KNOWN), "{answer}: {page}");
        assert!(!page.contains("refused the install"), "{answer}: {page}");
        assert!(!page.contains(EMPTIED), "{answer}: {page}");
        answered_not_installed(&page);
    }
    let (_, page) = installed(&mut o, &on, serde_json::json!({"kind": "no_save_point"})).await;
    assert!(!page.contains(NOT_KNOWN), "{page}");
    assert!(page.contains("no_save_point"), "{page}");
    answered_not_installed(&page);
}

/// The heading as the page draws it.
fn heading(what: &str) -> String {
    format!("<h1>{what}</h1>")
}

/// **A page whose answer did not install the tables never says they
/// installed** (#486's review): its heading says the install was answered.
fn answered_not_installed(page: &str) {
    assert!(page.contains(&heading(ANSWERED)), "{page}");
    assert!(!page.contains(&heading(INSTALLED)), "{page}");
    assert!(!page.contains(&format!("<title>{INSTALLED}")), "{page}");
}

/// **Sent and not confirmed is 502, past the wait 202, and an install that
/// cannot be made now 422** (Spec 6.5, act d; #486's review): the 502 and
/// the 202 are headed as asked with no answer read, never as installed,
/// the 202 with this page's own sentence; the 422 is framed, under
/// "Refused here" and never "admin's answer", with no frame sent.
///
/// Perturbations (each measured 2026-12-20): head every answer as
/// installed, and the 502 is headed so; answer every refusal as the link's
/// busy, past the shared answer mapping's 502, and the page is not 502; give
/// the 202 the box's sentence, and the page tells the person to read a box
/// it has not; draw a refusal before any ask under admin's answer, and the
/// 422 is.
#[tokio::test]
async fn an_unconfirmed_install_is_502_past_the_wait_202_and_one_not_made_now_422() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    let page = column(&o, &on, &o.bea_session.clone(), "tables").await;
    let (laid, digest) = offered(&page);
    let form = format!("laid={laid}&digest={digest}");

    // 502: admin-con answers the ask `unknown`.
    let asked = posted(&o, &on, &o.bea_session.clone(), form.clone());
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallTables { id, .. } => id,
        other => panic!("expected the tables, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: None,
            error: Some(VerbFault {
                kind: VerbFault::UNKNOWN.into(),
                message: "the answer was lost".into(),
            }),
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains(NOT_CONFIRMED), "{page}");
    assert!(page.contains(&heading(UNANSWERED)), "{page}");
    assert!(!page.contains(&heading(INSTALLED)), "{page}");

    // 422: another version staged after the form was drawn, so the
    // install the store holds cannot be made; refused before any ask. A
    // staging is refused once a lay is answered, so it is written as one
    // made while the lay was in flight leaves it (as Install state's test).
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let other = template(&s, &o.bea, &karl, "Other", MOVED).await;
    sqlx::query(
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(&o.karl)
    .bind(&other)
    .bind(&o.bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
    let before = audited(&o).await;
    let (status, _, body) = posted(&o, &on, &o.bea_session.clone(), form).await.unwrap();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    crate::surfaces::assert_framed(&body);
    let body = decoded(&body);
    assert!(body.contains(&heading(FORM_REFUSED)), "{body}");
    assert!(body.contains(why::STAGED_NOT_LAID), "{body}");
    assert!(body.contains("<h2>Refused here</h2>"), "{body}");
    assert!(!body.contains("<h2>admin's answer</h2>"), "{body}");
    assert_eq!(audited(&o).await, before);
    nothing_asked(&mut o.admin_con).await;

    // 202: admin-con kept alive past the silence bound, the page's wait
    // ends first.
    let Some((mut o, _)) = rig_with(std::time::Duration::from_secs(4)).await else {
        return;
    };
    let on = o.rig.with_install_state();
    let page = column(&o, &on, &o.bea_session.clone(), "tables").await;
    let (laid, digest) = offered(&page);
    let mut asked = posted(
        &o,
        &on,
        &o.bea_session.clone(),
        format!("laid={laid}&digest={digest}"),
    );
    match next_frame(&mut o.admin_con).await {
        ToClient::InstallTables { .. } => {}
        other => panic!("expected the tables, got {other:?}"),
    }
    let (status, _, page) = loop {
        tokio::select! {
            done = &mut asked => break done.unwrap(),
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                o.admin_con.send(FromClient::Heartbeat).await;
            }
        }
    };
    let page = decoded(&page);
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    assert!(page.contains(TABLES_PENDING), "{page}");
    assert!(!page.contains("read the box again"), "{page}");
    assert!(page.contains(&heading(UNANSWERED)), "{page}");
}

/// **An install refused before any ask is headed not asked** (Spec 6.5,
/// act d; #486's review round 2): with admin-con away the listener refuses
/// the ask, and the page is 503, headed "not asked" and drawn under
/// "Refused here", never "asked, its answer not read" or under admin's
/// answer.
///
/// Perturbation (measured 2026-12-20): class a refusal before the ask as
/// unanswered, and the page is headed asked with no answer read.
#[tokio::test]
async fn an_install_refused_before_any_ask_is_headed_not_asked() {
    let Some((o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    let page = column(&o, &on, &o.bea_session.clone(), "tables").await;
    let (laid, digest) = offered(&page);
    let id: AgentId = o.karl.parse().unwrap();
    let Operated {
        rig,
        karl,
        admin_con,
        bea_session,
        ..
    } = o;
    drop(admin_con);
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while rig
        .listener
        .connected(&id, crate::link::frames::Plane::Admin)
    {
        assert!(tokio::time::Instant::now() < until, "admin-con never left");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let (status, _, body) = send_as(
        &on,
        "POST",
        &format!("/agents/{karl}/cycle/tables/install"),
        Some(format!("laid={laid}&digest={digest}")),
        &bea_session,
    )
    .await;
    let body = decoded(&body);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains(&heading(NOT_ASKED)), "{body}");
    assert!(!body.contains(&heading(UNANSWERED)), "{body}");
    assert!(body.contains("<h2>Refused here</h2>"), "{body}");
    assert!(!body.contains("<h2>admin's answer</h2>"), "{body}");
    assert!(body.contains("Not asked: "), "{body}");
}

/// **A check's refusal names its table, its row by key and its column**
/// (Spec 6.5, act d; #462's rendering of `tables_refused`).
///
/// Perturbation (measured 2026-12-18): say it without the rows sent, and
/// the row is not named by its key.
#[tokio::test]
async fn a_check_refusal_names_its_table_row_and_column() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    let check = crate::surfaces::tables_refused::CHECKS[0].0;
    let (_, page) = installed(
        &mut o,
        &on,
        serde_json::json!({"kind": "tables_refused", "cause": "check", "table": "routes",
            "row": 0, "check": check, "column": "caller"}),
    )
    .await;
    assert!(
        page.contains("in the table routes, the row whose key is 0 (row 0, counted from 0) fails"),
        "{page}"
    );
    assert!(
        page.contains(&format!("the check {check}, at the column caller")),
        "{page}"
    );
}

fn event(
    seq: u64,
    run: &str,
    turn: Option<&str>,
    kind: &str,
    payload: serde_json::Value,
) -> TraceEvent {
    let raw = serde_json::json!({ "run": run, "sequence": seq, "kind": kind,
        "wall_ms": 900 + seq, "payload": payload });
    TraceEvent {
        seq,
        mark: None,
        run: Some(run.into()),
        turn: turn.map(str::to_owned),
        kind: Some(kind.into()),
        raw,
        replayed: false,
    }
}

/// **The clear and each row laid are drawn from the trace** (Spec 6.5, act
/// d; the trace Spec's section 3): with no clear in the window, that there
/// is none; then the latest tables-form run's `state.clear` with the tables
/// it names and each turnless `state.write` after it, an earlier run's and
/// a turn's write not drawn.
///
/// Perturbation (measured 2026-12-18): draw every write of the run, and the
/// turn's write is drawn.
#[tokio::test]
async fn the_clear_and_each_row_laid_are_drawn_from_the_trace() {
    let Some((o, _)) = rig().await else { return };
    let app = o.rig.app.clone();
    let page = column(&o, &app, &o.bea_session, "clear").await;
    assert!(
        page.contains("The window holds no install of the tables"),
        "{page}"
    );

    let w = o.rig.listener.windows();
    for e in [
        event(0, "s1", None, "load", serde_json::json!({})),
        event(
            1,
            "s1",
            None,
            "state.clear",
            serde_json::json!({"tables": ["routes"]}),
        ),
        event(
            2,
            "s1",
            None,
            "state.write",
            serde_json::json!({"key": "routes", "value": "old"}),
        ),
        event(3, "s2", None, "load", serde_json::json!({})),
        event(
            4,
            "s2",
            None,
            "state.clear",
            serde_json::json!({"tables": ["routes", "triggers"]}),
        ),
        event(
            5,
            "s2",
            None,
            "state.write",
            serde_json::json!({"key": "routes", "value": [{"position": 0}]}),
        ),
        event(
            6,
            "s2",
            None,
            "state.write",
            serde_json::json!({"key": "triggers", "value": []}),
        ),
        event(
            7,
            "s2",
            Some("1"),
            "state.write",
            serde_json::json!({"key": "plan", "value": "a loop's"}),
        ),
    ] {
        w.ingest(&o.karl, e);
    }
    let page = column(&o, &app, &o.bea_session, "clear").await;
    assert!(
        page.contains("The install&#39;s run s2 cleared the tables routes, triggers, then laid:")
            || page
                .contains("The install's run s2 cleared the tables routes, triggers, then laid:"),
        "{page}"
    );
    assert!(page.contains(r#"routes: [{"position":0}]"#), "{page}");
    assert!(page.contains("triggers: []"), "{page}");
    assert!(!page.contains("routes: old"), "{page}");
    assert!(!page.contains("plan: "), "{page}");
}

/// **The grant of `install-tables` is judged before the store's install**
/// (Spec 6.5, act d; CodeRabbit on #486): a person whose roles on the agent
/// do not carry it posting a stale form, or one whose install cannot be made
/// now, is refused 403 with one record each, the page saying the grant's
/// lack and nothing of the form or the tables; nothing is asked.
///
/// Perturbation (measured 2026-12-20): judge the grant on `show`, a line
/// the observer holds, and the observer's stale form is answered 409.
#[tokio::test]
async fn the_grant_of_install_tables_is_judged_before_the_form_and_the_install() {
    let Some((mut o, moved)) = rig().await else {
        return;
    };
    let s = o.rig.store().clone();
    let on = o.rig.with_install_state();
    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let stale = format!("laid={moved}&digest={}", "a".repeat(64));
    let page = column(&o, &on, &o.bea_session.clone(), "tables").await;
    let (laid, digest) = offered(&page);
    let karl: AgentId = o.karl.parse().unwrap();
    let other = template(&s, &o.bea, &karl, "Other", MOVED).await;
    for (form, unmade) in [
        (stale, false),
        (format!("laid={laid}&digest={digest}"), true),
    ] {
        if unmade {
            sqlx::query(
                "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(&o.karl)
            .bind(&other)
            .bind(&o.bea)
            .bind(s.mint_key("au").await.unwrap())
            .execute(&s.pool)
            .await
            .unwrap();
        }
        let before = audited(&o).await;
        let (status, _, body) = posted(&o, &on, &cat_session, form.clone()).await.unwrap();
        assert_eq!(status, StatusCode::FORBIDDEN, "{form}: {body}");
        crate::surfaces::assert_framed(&body);
        let body = decoded(&body);
        assert!(body.contains(&heading(FORM_REFUSED)), "{body}");
        assert!(body.contains(NO_TABLES_GRANT), "{body}");
        assert!(!body.contains(INSTALL_STALE), "{body}");
        assert!(!body.contains(why::STAGED_NOT_LAID), "{body}");
        assert_eq!(audited(&o).await, before + 1, "{form}");
        let (action, refusal): (String, String) = sqlx::query_as(
            "SELECT action, refusal FROM audit WHERE target_id = $1 \
             ORDER BY at DESC, audit_id DESC LIMIT 1",
        )
        .bind(&o.karl)
        .fetch_one(&s.pool)
        .await
        .unwrap();
        assert_eq!(
            (action.as_str(), refusal.as_str()),
            (
                crate::surfaces::cycle_tables::INSTALL_ACTION,
                "the roles held on the agent do not carry the verb"
            )
        );
        nothing_asked(&mut o.admin_con).await;
    }
}

/// **An install's outcome is never lost to the page's chrome** (Spec 6.5,
/// act d; CodeRabbit on #486): where the chrome cannot be read once admin
/// has answered, the page still says the tables installed and their save
/// point, never a fault that would have the person install again.
///
/// Perturbation (measured 2026-12-20): answer a failed chrome read with a
/// fault, and the page is a 500.
#[tokio::test]
async fn an_installs_outcome_is_drawn_though_the_chrome_cannot_be_read() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let on = o.rig.with_install_state();
    let bea = o.bea_session.clone();
    let page = column(&o, &on, &bea, "tables").await;
    let (laid, digest) = offered(&page);
    let asked = posted(&o, &on, &bea, format!("laid={laid}&digest={digest}"));
    let (id, sha256, bytes) = match next_frame(&mut o.admin_con).await {
        ToClient::InstallTables {
            id, sha256, bytes, ..
        } => (id, sha256, bytes.decode().unwrap().len()),
        other => panic!("expected the tables, got {other:?}"),
    };
    // The grants, which the chrome's first read (`is_admin`) scans, now
    // raise on every row read. The ask's own grant check has run.
    sqlx::raw_sql(
        "CREATE FUNCTION wwt_unreadable() RETURNS boolean LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'unreadable for the test'; END $$; \
         CREATE POLICY wwt_read ON role_grant FOR SELECT USING (wwt_unreadable()); \
         ALTER TABLE role_grant ENABLE ROW LEVEL SECURITY; \
         ALTER TABLE role_grant FORCE ROW LEVEL SECURITY",
    )
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(ran(serde_json::json!({"kind": "tables_installed",
                "save_point": "d0c0ffee", "sha256": sha256, "bytes": bytes}))),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&heading(INSTALLED)), "{page}");
    assert!(page.contains("save point d0c0ffee"), "{page}");
}
