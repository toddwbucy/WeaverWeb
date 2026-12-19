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
use crate::link::frames::{FromClient, ToClient, VerbOutcome, capability};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::prepare_move_tests::{MOVED, approved_route, laid, route_row, row, template};
use crate::store::AgentId;
use crate::surfaces::cycle_tables::{
    EMPTIED, FORM_REFUSED, NO_TABLES_GRANT, NOT_DOWN, NOT_KNOWN, NOT_THE_FORM, WHAT_IT_DOES,
};
use crate::surfaces::prepare_move::{INSTALL_STALE, INSTALL_UNCHECKED, INSTALL_UNKEPT, why};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying};

const CEILING: [&str; 2] = ["show", "install-tables"];

/// An operator's admin-con stating `hold`, the agent at rest, the version
/// `MOVED` staged and laid with its one approved route and a node row; the
/// version's identity.
async fn rig() -> Option<(Operated, String)> {
    let o = operated_saying(&CEILING, &[capability::HOLD]).await?;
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
#[tokio::test]
async fn the_install_form_is_drawn_where_granted_and_the_agent_is_down() {
    let Some((mut o, _)) = rig().await else {
        return;
    };
    let s = o.rig.store().clone();
    let (off, on) = (o.rig.app.clone(), o.rig.with_install_state());

    let page = column(&o, &off, &o.bea_session, "tables").await;
    assert!(page.contains(&disabled_with(why::SWITCHED_OFF)), "{page}");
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
/// the page does not say not known.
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
    }
    let (_, page) = installed(&mut o, &on, serde_json::json!({"kind": "no_save_point"})).await;
    assert!(!page.contains(NOT_KNOWN), "{page}");
    assert!(page.contains("no_save_point"), "{page}");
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
