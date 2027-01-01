//! An admin's writes to roles and grants (`src/surfaces/grants.rs`,
//! `src/store/grants.rs`; Spec 2.13): the page and every write refused
//! without a live admin grant, each write end to end with its audit pair,
//! stale versions, the self-change rules before any record and under the
//! exclusion, the last-admin rule, the authority re-checked inside the
//! write's transaction, malformed identities, and the shared-conversation
//! note. Each test runs on a database of its own. No name is a real one.

use std::time::Duration;

use axum::http::StatusCode;

use crate::admin_tests::{admin, form, hold, send_as, signed_in};
use crate::host;
use crate::passkeys_tests::{app, authenticator, passkeys, person_with_token};
use crate::sign_in_tests::rows;
use crate::store::Store;
use crate::store::admin::{INSIDE_HOLD, Refusal};
use crate::store::read::tests::fresh_store;
use crate::surfaces::admin::READ_HOLD;

/// An agent in the register, its fingerprints derived from its name.
pub(crate) async fn agent(s: &Store, name: &str) -> String {
    let fp =
        |plane: &str| crate::link::authority::fingerprint(format!("{plane}-{name}").as_bytes());
    let (id, _) = s
        .register_agent(
            "box",
            name,
            Some("lab"),
            &fp("gate"),
            &fp("admin"),
            &fp("authority"),
        )
        .await
        .unwrap();
    id.as_str().to_owned()
}

/// The host's grant, its identity.
pub(crate) async fn host_grant(s: &Store, person: &str, role: &str, agent: Option<&str>) -> String {
    let granted = host::grant_add(s, person, role, agent, None).await;
    assert!(granted.ok, "{}", granted.value);
    granted.value["grant"].as_str().unwrap().to_owned()
}

async fn grant_version(s: &Store, grant: &str) -> String {
    let version: i64 = sqlx::query_scalar("SELECT version FROM role_grant WHERE grant_id = $1")
        .bind(grant)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    version.to_string()
}

async fn role_version(s: &Store, role: &str) -> String {
    s.role(role).await.unwrap().unwrap().version.to_string()
}

/// The grants page as the admin's next view draws it.
async fn grants_page(app: &axum::Router, session: &str) -> String {
    let (status, _, page) = send_as(app, "GET", "/admin/grants", None, session).await;
    assert_eq!(status, StatusCode::OK, "the grants page is served");
    page
}

/// The `<tr>` of `page` holding `needle`.
fn row_holding(page: &str, needle: &str) -> String {
    let at = page
        .find(needle)
        .unwrap_or_else(|| panic!("the page holds {needle}"));
    let start = page[..at].rfind("<tr>").unwrap();
    let end = at + page[at..].find("</tr>").unwrap();
    page[start..end].to_owned()
}

async fn live(s: &Store, grant: &str) -> bool {
    sqlx::query_scalar("SELECT revoked_at IS NULL FROM role_grant WHERE grant_id = $1")
        .bind(grant)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The admin's audit records of `action` on `target`: the first records,
/// the `ok` outcomes and the `failed` ones, each by `session`.
pub(crate) async fn audited(
    s: &Store,
    admin: &str,
    kind: &str,
    target: &str,
    action: &str,
) -> (i64, i64, i64) {
    let count = |clause: &'static str| {
        let query = format!(
            "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
             AND method = 'session' AND target_kind = $2 AND target_id = $3 \
             AND action = $4 AND {clause}"
        );
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                .bind(admin)
                .bind(kind)
                .bind(target)
                .bind(action)
                .fetch_one(&s.pool)
                .await
                .unwrap()
        }
    };
    (
        count("answers IS NULL AND refusal IS NULL").await,
        count("outcome = 'ok'").await,
        count("outcome = 'failed'").await,
    )
}

async fn post(app: &axum::Router, uri: &str, body: String, session: &str) -> (StatusCode, String) {
    let (status, _, answer) = send_as(app, "POST", uri, Some(body), session).await;
    (status, answer)
}

/// **A session whose person holds no live admin grant is refused at the
/// page and at every write**, each write's refusal one record carrying it,
/// nothing written.
#[tokio::test]
async fn a_session_without_the_admin_grant_is_refused_at_the_page_and_every_write() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, _) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let k = agent(s, "karl").await;
    let held = host_grant(s, &ada, "observer", Some(&k)).await;

    let (status, _, page) = send_as(&app, "GET", "/admin/grants", None, &session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    let v = grant_version(s, &held).await;
    let r = role_version(s, "operator").await;
    for (uri, body) in [
        (
            "/admin/grants/grant",
            form(&[("person", &ada), ("role", "operator"), ("agent", &k)]),
        ),
        (
            "/admin/grants/revoke",
            form(&[("grant", &held), ("version", &v)]),
        ),
        (
            "/admin/roles/set",
            form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
        ),
    ] {
        let (status, answer) = post(&app, uri, body, &session).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
    }
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE refusal = 'not an admin'"
        )
        .await,
        3
    );
    assert!(live(s, &held).await);
    assert_eq!(
        rows(s, "SELECT count(*) FROM role_grant WHERE role = 'operator'").await,
        0
    );
    assert_eq!(
        s.role("operator")
            .await
            .unwrap()
            .unwrap()
            .version
            .to_string(),
        r
    );
}

/// **The page lists every live grant, every role and the register's
/// agents**, offers no write on the admin's own grants or a role they hold,
/// and the navigation reaches it.
#[tokio::test]
async fn the_page_lists_grants_roles_and_agents() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let own = host_grant(s, &ada, "observer", Some(&k)).await;
    let theirs = host_grant(s, &bea, "operator", Some(&k)).await;

    let (status, _, page) = send_as(&app, "GET", "/admin/grants", None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    assert!(page.contains("box/karl") && page.contains(&k), "{page}");
    assert!(
        page.contains(&format!("value=\"{theirs}\"")),
        "bea's grant revocable"
    );
    assert!(
        !page.contains(&format!("value=\"{own}\"")),
        "no write on one's own grant"
    );
    assert!(
        page.contains("you hold this role"),
        "observer, held, not editable"
    );
    assert!(
        page.contains("name=\"role\" value=\"operator\""),
        "operator editable: {page}"
    );
    assert!(
        !page.contains("name=\"role\" value=\"admin\""),
        "admin fixed"
    );
    assert!(
        page.contains("href=\"/admin/grants\""),
        "the navigation reaches it"
    );
}

/// **Each write lands with its audit pair**: a grant, a role's verbs, and
/// a revocation, each a first record and an `ok` outcome with the admin by
/// `session` as the principal; a grant's scope and a held grant refused.
#[tokio::test]
async fn each_write_lands_with_its_audit_pair() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;

    let (status, answer) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "observer"), ("agent", &k)]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let (granted, _) = s
        .live_grant(&bea, "observer", Some(&k))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        audited(s, &ada, "grant", &granted, "grant add").await,
        (1, 1, 0)
    );
    let author: Option<String> =
        sqlx::query_scalar("SELECT author FROM role_grant WHERE grant_id = $1")
            .bind(&granted)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(author.as_deref(), Some(ada.as_str()));

    let (status, _) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "observer"), ("agent", &k)]),
        &session,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "one live grant per person, role and agent"
    );
    let (status, _) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "observer"), ("agent", "")]),
        &session,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a per-agent role names its agent"
    );
    let (status, _) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "admin"), ("agent", &k)]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "admin names no agent");
    let (status, answer) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "admin"), ("agent", "")]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(s.is_admin(&bea).await.unwrap());

    let r = role_version(s, "operator").await;
    let (status, answer) = post(
        &app,
        "/admin/roles/set",
        form(&[
            ("role", "operator"),
            ("version", &r),
            ("verbs", "show"),
            ("verbs", "turn"),
            ("verbs", "show"),
        ]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(
        s.role("operator").await.unwrap().unwrap().verbs,
        vec!["show".to_owned(), "turn".to_owned()]
    );
    assert_eq!(
        audited(s, &ada, "role", "operator", "role set").await,
        (1, 1, 0)
    );

    let v = grant_version(s, &granted).await;
    let (status, answer) = post(
        &app,
        "/admin/grants/revoke",
        form(&[("grant", &granted), ("version", &v)]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(!live(s, &granted).await);
    assert_eq!(
        audited(s, &ada, "grant", &granted, "grant remove").await,
        (1, 1, 0)
    );
}

/// **A stale version is refused**: two edits of one role from one page,
/// the first held after the surface's read while the second lands, and two
/// revocations of one grant likewise; and a revocation carrying a version
/// the grant no longer has.
#[tokio::test]
async fn a_stale_version_is_refused() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, ada_session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, cara_session) = admin(&app, s, &mut authenticator(), "cara").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;

    let r = role_version(s, "operator").await;
    let (read, release) = hold(&READ_HOLD, &ada);
    let first = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            ada_session.clone(),
            form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
        );
        async move { post(&app, "/admin/roles/set", body, &session).await }
    });
    read.notified().await;
    let (status, answer) = post(
        &app,
        "/admin/roles/set",
        form(&[("role", "operator"), ("version", &r), ("verbs", "turn")]),
        &cara_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    release.notify_one();
    let (status, answer) = first.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(
        s.role("operator").await.unwrap().unwrap().verbs,
        vec!["turn".to_owned()]
    );
    assert_eq!(
        audited(s, &ada, "role", "operator", "role set").await,
        (1, 0, 1)
    );

    let granted = host_grant(s, &bea, "observer", Some(&k)).await;
    let v = grant_version(s, &granted).await;
    let (status, _) = post(
        &app,
        "/admin/grants/revoke",
        form(&[("grant", &granted), ("version", "99")]),
        &ada_session,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a version the grant does not have"
    );
    assert!(live(s, &granted).await);
    let (read, release) = hold(&READ_HOLD, &ada);
    let first = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            ada_session.clone(),
            form(&[("grant", &granted), ("version", &v)]),
        );
        async move { post(&app, "/admin/grants/revoke", body, &session).await }
    });
    read.notified().await;
    let (status, _) = post(
        &app,
        "/admin/grants/revoke",
        form(&[("grant", &granted), ("version", &v)]),
        &cara_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    release.notify_one();
    let (status, answer) = first.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
}

/// **The self-change rules, refused before any record**: a grant to
/// oneself, a revocation of one's own grant (an agent's role and the admin
/// grant), and an edit of a role one holds.
#[tokio::test]
async fn the_self_change_rules_are_refused_before_any_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, _) = admin(&app, s, &mut authenticator(), "cara").await;
    let k = agent(s, "karl").await;
    let own = host_grant(s, &ada, "observer", Some(&k)).await;
    let (own_admin, _) = s.live_grant(&ada, "admin", None).await.unwrap().unwrap();
    let before = rows(s, "SELECT count(*) FROM audit").await;

    let (status, answer) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &ada), ("role", "operator"), ("agent", &k)]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "self-grant: {answer}");
    for grant in [&own, &own_admin] {
        let v = grant_version(s, grant).await;
        let (status, answer) = post(
            &app,
            "/admin/grants/revoke",
            form(&[("grant", grant), ("version", &v)]),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "self-revoke: {answer}");
    }
    let r = role_version(s, "observer").await;
    let (status, answer) = post(
        &app,
        "/admin/roles/set",
        form(&[
            ("role", "observer"),
            ("version", &r),
            ("verbs", "show"),
            ("verbs", "stop"),
        ]),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a role one holds: {answer}");

    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before,
        "before any record"
    );
    assert!(live(s, &own).await && live(s, &own_admin).await);
    assert!(
        s.live_grant(&ada, "operator", Some(&k))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        s.role("observer").await.unwrap().unwrap().verbs,
        vec![
            "show".to_owned(),
            "read-loop".to_owned(),
            "read-prompt".to_owned(),
            "list-save-points".to_owned()
        ]
    );
}

/// **A role's edit is checked against its editor's grants under the
/// exclusion**: the host grants the role to the editing admin between the
/// surface's read and the edit, and the edit is refused inside the
/// transaction, audited as failed.
#[tokio::test]
async fn a_role_granted_to_its_editor_mid_edit_refuses_the_edit() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let k = agent(s, "karl").await;
    let r = role_version(s, "operator").await;

    let (read, release) = hold(&READ_HOLD, &ada);
    let edit = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            session.clone(),
            form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
        );
        async move { post(&app, "/admin/roles/set", body, &session).await }
    });
    read.notified().await;
    host_grant(s, &ada, "operator", Some(&k)).await;
    release.notify_one();
    let (status, answer) = edit.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.contains("a role they hold"), "{answer}");
    assert_eq!(
        audited(s, &ada, "role", "operator", "role set").await,
        (1, 0, 1)
    );
    assert_eq!(
        s.role("operator")
            .await
            .unwrap()
            .unwrap()
            .version
            .to_string(),
        r
    );
}

/// **The last enabled admin's grant is never revoked**: the store's count
/// answers before its own-grant rule. Through the surface the write cannot
/// be formed, the revoker being an enabled admin who is not the grantee, so
/// this asks the store directly with the admin's own grant.
#[tokio::test]
async fn the_last_enabled_admins_grant_is_never_revoked() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let session_id: i64 =
        sqlx::query_scalar("SELECT session_id FROM session WHERE bearer_digest = $1")
            .bind(crate::surfaces::gate::digest(&session))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    let (grant, version) = s.live_grant(&ada, "admin", None).await.unwrap().unwrap();
    assert_eq!(
        s.admin_revoke(
            &ada,
            session_id,
            &crate::admin_tests::first(s, &ada, "grant remove").await,
            &grant,
            version
        )
        .await
        .unwrap(),
        Err(Refusal::LastAdmin)
    );
    assert!(live(s, &grant).await);
}

/// **Two admins revoking each other's admin grant at once leave one**: the
/// exclusion serializes the two, and the second re-checks its authority
/// after the first commits, finding its own grant revoked.
#[tokio::test]
async fn two_admins_revoking_each_other_leave_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, ada_session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, bea_session) = admin(&app, s, &mut authenticator(), "bea").await;
    let (ada_grant, va) = s.live_grant(&ada, "admin", None).await.unwrap().unwrap();
    let (bea_grant, vb) = s.live_grant(&bea, "admin", None).await.unwrap().unwrap();

    let (inside, release) = hold(&INSIDE_HOLD, &ada);
    let first = tokio::spawn({
        let (app, body) = (
            app.clone(),
            form(&[("grant", &bea_grant), ("version", &vb.to_string())]),
        );
        async move { post(&app, "/admin/grants/revoke", body, &ada_session).await }
    });
    inside.notified().await;
    let second = tokio::spawn({
        let (app, body) = (
            app.clone(),
            form(&[("grant", &ada_grant), ("version", &va.to_string())]),
        );
        async move { post(&app, "/admin/grants/revoke", body, &bea_session).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    release.notify_one();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(first.0, StatusCode::SEE_OTHER, "{}", first.1);
    assert_eq!(second.0, StatusCode::FORBIDDEN, "{}", second.1);
    assert!(live(s, &ada_grant).await, "one admin remains");
    assert!(!live(s, &bea_grant).await);
}

/// **The authority is re-checked inside the write's transaction**: an
/// admin whose grant the host revokes between the surface's read and the
/// write is refused as its authority gone, audited as failed.
#[tokio::test]
async fn a_write_whose_admin_grant_was_revoked_is_refused() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    admin(&app, s, &mut authenticator(), "cara").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;

    let (read, release) = hold(&READ_HOLD, &ada);
    let write = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            session.clone(),
            form(&[("person", &bea), ("role", "observer"), ("agent", &k)]),
        );
        async move { post(&app, "/admin/grants/grant", body, &session).await }
    });
    read.notified().await;
    let removed = host::grant_remove(s, &ada, "admin", None, None).await;
    assert!(removed.ok, "{}", removed.value);
    release.notify_one();
    let (status, answer) = write.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.contains("no longer stands"), "{answer}");
    assert!(
        s.live_grant(&bea, "observer", Some(&k))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'grant add' AND outcome = 'failed'"
        )
        .await,
        1
    );
}

/// **Step one: a malformed identity or role name, or a verb outside the
/// vocabulary, is refused before any record**, from an admin and from a
/// session holding no admin grant alike, as the ask's fault.
#[tokio::test]
async fn a_malformed_ask_is_refused_before_any_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, other) = signed_in(&app, s, &mut authenticator(), "dot").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let r = role_version(s, "operator").await;
    let before = rows(s, "SELECT count(*) FROM audit").await;
    let cases = [
        (
            "/admin/grants/grant",
            form(&[("person", "bea"), ("role", "observer"), ("agent", &k)]),
        ),
        (
            "/admin/grants/grant",
            form(&[("person", "pe-0123"), ("role", "observer"), ("agent", &k)]),
        ),
        (
            "/admin/grants/grant",
            form(&[
                ("person", &bea),
                ("role", "observer"),
                ("agent", "box/karl"),
            ]),
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "observer"), ("agent", "ag-0123")]),
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "Observer!"), ("agent", &k)]),
        ),
        (
            "/admin/grants/revoke",
            form(&[("grant", "gr-0123"), ("version", "1")]),
        ),
        (
            "/admin/grants/revoke",
            form(&[("grant", "pe-0123456789abcdef"), ("version", "1")]),
        ),
        (
            "/admin/roles/set",
            form(&[("role", "an operator"), ("version", &r), ("verbs", "show")]),
        ),
        (
            "/admin/roles/set",
            form(&[("role", "operator"), ("version", &r), ("verbs", "fly")]),
        ),
    ];
    // Each ask's records are counted before its status, so a guard dropped
    // fails where the records land.
    for (uri, body) in cases {
        for (who, asking) in [("an admin", &session), ("a non-admin", &other)] {
            let (status, answer) = post(&app, uri, body.clone(), asking).await;
            assert_eq!(
                rows(s, "SELECT count(*) FROM audit").await,
                before,
                "{uri} {body} from {who}: no record"
            );
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{uri} {body} from {who}: {answer}"
            );
        }
    }
}

/// **Step two before step three: an unknown reference is not found for an
/// admin, and tells a non-admin nothing.** For an admin, an unknown
/// well-shaped person (at a grant and at each of 5a's person writes), agent
/// or grant, an unknown role, a scope that disagrees with the agent, and
/// the admin role's edit each answer before any record. For a session
/// holding no admin grant, the same ask answers the refusal with exactly
/// one record, its answer identical to the same ask naming a known
/// reference, so a non-admin learns nothing of what exists.
#[tokio::test]
async fn an_unknown_reference_is_not_found_for_an_admin_and_tells_others_nothing() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, other) = signed_in(&app, s, &mut authenticator(), "dot").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let held = host_grant(s, &bea, "observer", Some(&k)).await;
    let (vb, vg) = (
        crate::admin_tests::version(s, &bea).await,
        grant_version(s, &held).await,
    );
    let r = role_version(s, "operator").await;
    let nobody = "pe-0123456789abcdef";
    let nowhere = "ag-0123456789abcdef";
    let no_grant = "gr-0123456789abcdef";
    // (the ask naming an unknown reference, the same ask naming a known
    // one, and what the admin's unknown ask answers)
    let cases = [
        (
            "/admin/grants/grant",
            form(&[("person", nobody), ("role", "operator"), ("agent", &k)]),
            form(&[("person", &bea), ("role", "operator"), ("agent", &k)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "operator"), ("agent", nowhere)]),
            form(&[("person", &bea), ("role", "operator"), ("agent", &k)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "watcher"), ("agent", &k)]),
            form(&[("person", &bea), ("role", "operator"), ("agent", &k)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "operator"), ("agent", "")]),
            form(&[("person", &bea), ("role", "operator"), ("agent", &k)]),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/admin/grants/grant",
            form(&[("person", &bea), ("role", "admin"), ("agent", &k)]),
            form(&[("person", &bea), ("role", "operator"), ("agent", &k)]),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/admin/grants/revoke",
            form(&[("grant", no_grant), ("version", "1")]),
            form(&[("grant", &held), ("version", &vg)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/roles/set",
            form(&[("role", "watcher"), ("version", &r), ("verbs", "show")]),
            form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/roles/set",
            form(&[("role", "admin"), ("version", "1"), ("verbs", "show")]),
            form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
            StatusCode::FORBIDDEN,
        ),
        (
            "/admin/persons/token",
            form(&[("person", nobody)]),
            form(&[("person", &bea)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/persons/disable",
            form(&[("person", nobody), ("version", "1")]),
            form(&[("person", &bea), ("version", &vb)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/persons/enable",
            form(&[("person", nobody), ("version", "1")]),
            form(&[("person", &bea), ("version", &vb)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/persons/rename",
            form(&[("person", nobody), ("version", "1"), ("name", "cara")]),
            form(&[("person", &bea), ("version", &vb), ("name", "cara")]),
            StatusCode::NOT_FOUND,
        ),
    ];
    for (uri, unknown, known, expected) in cases {
        let before = rows(s, "SELECT count(*) FROM audit").await;
        let (status, answer) = post(&app, uri, unknown.clone(), &session).await;
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before,
            "{uri} {unknown} from an admin: no record"
        );
        assert_eq!(status, expected, "{uri} {unknown} from an admin: {answer}");

        let (status, refused_unknown) = post(&app, uri, unknown.clone(), &other).await;
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before + 1,
            "{uri} {unknown} from a non-admin: one record"
        );
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{uri} {unknown}: {refused_unknown}"
        );
        let (status, refused_known) = post(&app, uri, known.clone(), &other).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri} {known}");
        assert_eq!(
            refused_unknown, refused_known,
            "{uri}: a non-admin's answer is the same for a known reference and an unknown one"
        );
    }
}

/// **The page names a shared conversation** beside an agent on which more
/// than one person holds a role carrying `turn`, and not otherwise.
#[tokio::test]
async fn the_page_names_a_shared_conversation() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let (dot, _) = person_with_token(s, "dot").await;
    let k = agent(s, "karl").await;
    let j = agent(s, "jane").await;
    host_grant(s, &bea, "operator", Some(&k)).await;
    host_grant(s, &dot, "observer", Some(&k)).await;
    host_grant(s, &dot, "operator", Some(&j)).await;

    let note = |page: &str, agent: &str| {
        let at = page.find(&format!("<td>{agent}</td>")).unwrap();
        let row_end = at + page[at..].find("</tr>").unwrap();
        page[at..row_end].contains("shared-turn")
    };
    let (_, _, page) = send_as(&app, "GET", "/admin/grants", None, &session).await;
    assert!(!note(&page, &k), "one holder of turn on karl: {page}");
    assert!(!note(&page, &j));

    host_grant(s, &dot, "operator", Some(&k)).await;
    let (_, _, page) = send_as(&app, "GET", "/admin/grants", None, &session).await;
    assert!(note(&page, &k), "two holders of turn on karl: {page}");
    assert!(!note(&page, &j), "one on jane");
}

/// **A grant or role write whose commit's answer is lost reads back its
/// outcome** (Spec 2.13): a grant, a role's edit and a revocation each have
/// their commit's answer lost after PostgreSQL applied it, and each reads
/// its `ok` outcome back, answers its success, and records its outcome `ok`.
#[tokio::test]
async fn a_grant_write_whose_commits_answer_is_lost_reads_back_its_outcome() {
    use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;

    lose_the_commits_answer("grant add");
    let (status, answer) = post(
        &app,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "observer"), ("agent", &k)]),
        &session,
    )
    .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let (granted, _) = s
        .live_grant(&bea, "observer", Some(&k))
        .await
        .unwrap()
        .unwrap();

    let r = role_version(s, "operator").await;
    lose_the_commits_answer("role set");
    let (status, answer) = post(
        &app,
        "/admin/roles/set",
        form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
        &session,
    )
    .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");

    let v = grant_version(s, &granted).await;
    lose_the_commits_answer("grant remove");
    let (status, answer) = post(
        &app,
        "/admin/grants/revoke",
        form(&[("grant", &granted), ("version", &v)]),
        &session,
    )
    .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(!live(s, &granted).await);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE person_id = $1 AND outcome = 'ok' \
             AND action IN ('grant add', 'role set', 'grant remove')"
        )
        .bind(&ada)
        .fetch_one(&s.pool)
        .await
        .unwrap(),
        3
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// **Each write to a grant or a role runs from its first record to its
/// outcome in a task the request cannot cancel** (Spec 2.13, #150): each
/// of the three writes' requests is dropped while its first record is
/// held, and the write still lands, its first record answered by its `ok`
/// outcome and the grants page's next view reading the state it left.
///
/// Perturbation: run step four in the request's own future
/// (`admin::step_four` awaiting it in place), and the first write's
/// outcome never comes.
#[tokio::test]
async fn each_write_to_a_grant_or_role_dropped_at_its_first_record_still_lands() {
    use crate::admin_tests::{dropped_at_the_hold, outcome_of};
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;

    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/grants/grant",
        form(&[("person", &bea), ("role", "observer"), ("agent", &k)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "grant add").await, "ok");
    let (granted, _) = s
        .live_grant(&bea, "observer", Some(&k))
        .await
        .unwrap()
        .expect("the grant landed");
    assert_eq!(
        audited(s, &ada, "grant", &granted, "grant add").await,
        (1, 1, 0)
    );
    let row = row_holding(
        &grants_page(&app, &session).await,
        &format!("name=\"grant\" value=\"{granted}\""),
    );
    assert!(row.contains("<td>bea</td>"), "{row}");
    assert!(row.contains("<td>observer</td>"), "{row}");

    let v = grant_version(s, &granted).await;
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/grants/revoke",
        form(&[("grant", &granted), ("version", &v)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "grant remove").await, "ok");
    assert!(!live(s, &granted).await, "the revocation landed");
    let page = grants_page(&app, &session).await;
    assert!(
        !page.contains(&format!("value=\"{granted}\"")),
        "the revoked grant is not listed"
    );

    let r = role_version(s, "operator").await;
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/roles/set",
        form(&[("role", "operator"), ("version", &r), ("verbs", "show")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "role set").await, "ok");
    assert_eq!(
        s.role("operator").await.unwrap().unwrap().verbs,
        vec!["show".to_owned()],
        "the role's edit landed"
    );
    let row = row_holding(
        &grants_page(&app, &session).await,
        "name=\"role\" value=\"operator\"",
    );
    let after = role_version(s, "operator").await;
    assert_ne!(after, r, "the role's version moved");
    assert!(
        row.contains(&format!("name=\"version\" value=\"{after}\"")),
        "{row}"
    );
    assert!(row.contains("value=\"show\" checked"), "{row}");
}

/// **A grant add dropped and stalled past its bound never lands after its
/// retry** (Spec 2.13): ada's grant of observer on karl to bea is dropped
/// while held before its first record, as a write waiting on the store
/// waits. Ada adds the grant again, the retry lands, and ada removes it,
/// both before the first's deadline as step four recorded it. Step four
/// then reports the first dropped at its deadline, its hold is let go, and
/// it writes nothing: the removal stands, bea holding no live grant and the
/// audit one add's first record, the retry's.
///
/// Perturbation: await step four with no bound, and the first is never
/// reported dropped, so the test fails at that wait. Let go regardless, it
/// grants bea observer again after its removal.
#[tokio::test]
async fn a_dropped_grant_add_never_lands_after_its_retry_and_a_removal() {
    use crate::admin_tests::dropped_and_held;
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_secs(3);
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let ask = form(&[("person", &bea), ("role", "observer"), ("agent", &k)]);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let watched = crate::surfaces::admin::watch();
    let release = dropped_and_held(&app, &ada, &session, "/admin/grants/grant", ask.clone()).await;
    let deadline = watched
        .deadline
        .get()
        .expect("the first's step four was placed");
    let (status, _, page) = send_as(&app, "POST", "/admin/grants/grant", Some(ask), &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the retry lands: {page}");
    let (granted, _) = s
        .live_grant(&bea, "observer", Some(&k))
        .await
        .unwrap()
        .expect("the retry's grant");
    let v = grant_version(s, &granted).await;
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/grants/revoke",
        Some(form(&[("grant", &granted), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the removal lands: {page}");
    assert!(
        tokio::time::Instant::now() < deadline,
        "the retry and the removal came before the first's deadline"
    );

    tokio::time::timeout(Duration::from_secs(10), watched.passed.notified())
        .await
        .expect("the first was dropped at its deadline");
    release.notify_one();
    assert!(
        s.live_grant(&bea, "observer", Some(&k))
            .await
            .unwrap()
            .is_none(),
        "the removal stands"
    );
    let firsts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
         AND action = 'grant add' AND answers IS NULL AND refusal IS NULL",
    )
    .bind(&ada)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(firsts, 1, "one add's first record by ada, the retry's");
    assert_eq!(
        rows(s, "SELECT count(*) FROM role_grant WHERE role = 'observer'").await,
        1
    );
}

/// **A grant add dropped and stalled**, let go inside its bound after its retry and
/// the grant's removal, does not grant the role again (#161).
/// Perturbation: drop the store's look for a revocation since the session's read, and
/// bea holds observer again.
#[tokio::test]
async fn a_stalled_grant_add_never_lands_after_a_later_removal() {
    use crate::admin_tests::{dropped_and_held, pool_settled};
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let ask = form(&[("person", &bea), ("role", "observer"), ("agent", &k)]);

    let release = dropped_and_held(&app, &ada, &session, "/admin/grants/grant", ask.clone()).await;
    let (status, _, page) = send_as(&app, "POST", "/admin/grants/grant", Some(ask), &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the retry lands: {page}");
    let (granted, _) = s
        .live_grant(&bea, "observer", Some(&k))
        .await
        .unwrap()
        .expect("the retry's grant");
    let v = grant_version(s, &granted).await;
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/grants/revoke",
        Some(form(&[("grant", &granted), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the removal lands: {page}");

    release.notify_one();
    // Both adds have ended once each has an outcome or a refusal.
    let ended = async {
        loop {
            let ends: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
                 AND action = 'grant add' AND (outcome IS NOT NULL OR refusal IS NOT NULL)",
            )
            .bind(&ada)
            .fetch_one(&s.pool)
            .await
            .unwrap();
            if ends >= 2 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), ended)
        .await
        .expect("the held add ran to its end");
    pool_settled(s).await;
    let again = s.live_grant(&bea, "observer", Some(&k)).await.unwrap();
    assert!(
        again.is_none(),
        "the earlier add granted observer again after its removal: {:?}",
        again.map(|(id, _)| id)
    );
}

/// **A grant asked while its removal is still being written is not granted again**
/// (#161), though the removal's transaction began first.
///
/// Perturbation: write the removal's time as its transaction's start.
#[tokio::test]
async fn a_grant_asked_before_its_removal_landed_is_refused() {
    use crate::admin_tests::{exclusion_shared, one_behind_the_other};
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let k = agent(s, "karl").await;
    let granted = host_grant(s, &bea, "observer", Some(&k)).await;
    let v = grant_version(s, &granted).await;
    let removal = form(&[("grant", &granted), ("version", &v)]);
    let add = form(&[("person", &bea), ("role", "observer"), ("agent", &k)]);
    let writes = [
        ("/admin/grants/revoke", removal),
        ("/admin/grants/grant", add),
    ];
    let ended = one_behind_the_other((s, &app, &session), exclusion_shared(), writes).await;
    assert_eq!(ended, [StatusCode::SEE_OTHER, StatusCode::CONFLICT]);
    let again = s.live_grant(&bea, "observer", Some(&k)).await.unwrap();
    assert!(again.is_none());
}
