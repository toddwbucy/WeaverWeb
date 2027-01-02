//! An admin's writes to persons (`src/surfaces/admin.rs`,
//! `src/store/admin.rs`; Spec 2.13): the page and every write refused
//! without a live admin grant, each write end to end with its audit pair,
//! each refusal, the authority re-checked inside the write's transaction,
//! two admins disabling each other at once, and a disable revoking the
//! outstanding token. Each test runs on a database of its own, since the
//! last-admin rule is store-wide. No name, token or digest is a real one.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use serde_json::json;
use tower::ServiceExt;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

use crate::host;
use crate::passkeys_tests::{ORIGIN, app, authenticator, passkeys, person_with_token, send};
use crate::sign_in_tests::{bearer, enrolled, rows, sign_in};
use crate::store::Store;
use crate::store::admin::{INSIDE_HOLD, Refusal};
use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
use crate::store::identity;
use crate::store::read::tests::{fresh_store, wait_behind};
use crate::surfaces::admin::READ_HOLD;

/// A request under a session's cookie, a form's body or none.
pub(crate) async fn send_as(
    app: &axum::Router,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"));
    let body = match form {
        Some(form) => {
            request = request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(form)
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

/// A form's body, its values encoded.
pub(crate) fn form(fields: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish()
}

/// A person enrolled with `key` and signed in: their identity and the
/// session's bearer.
pub(crate) async fn signed_in(
    app: &axum::Router,
    s: &Store,
    key: &mut WebauthnAuthenticator<SoftPasskey>,
    name: &str,
) -> (String, String) {
    let (person, _) = enrolled(app, s, key, name).await;
    let (status, headers, answer) = sign_in(app, key, name).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    (person, bearer(&headers))
}

/// A person signed in and holding the admin grant, the host's.
pub(crate) async fn admin(
    app: &axum::Router,
    s: &Store,
    key: &mut WebauthnAuthenticator<SoftPasskey>,
    name: &str,
) -> (String, String) {
    let (person, session) = signed_in(app, s, key, name).await;
    let granted = host::grant_add(s, &person, "admin", None, None).await;
    assert!(granted.ok, "{}", granted.value);
    (person, session)
}

pub(crate) async fn version(s: &Store, person: &str) -> String {
    let version: i64 = sqlx::query_scalar("SELECT version FROM person WHERE person_id = $1")
        .bind(person)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    version.to_string()
}

pub(crate) async fn enabled(s: &Store, person: &str) -> bool {
    sqlx::query_scalar("SELECT enabled FROM person WHERE person_id = $1")
        .bind(person)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The admin's audit records of `action` on `target`: the first records,
/// the `ok` outcomes, and the `failed` ones, each by `session`.
async fn audited(s: &Store, admin: &str, target: &str, action: &str) -> (i64, i64, i64) {
    let count = |clause: &'static str| {
        let query = format!(
            "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
             AND method = 'session' AND target_kind = 'person' AND target_id = $2 \
             AND action = $3 AND {clause}"
        );
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                .bind(admin)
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

/// The token a shown-once answer carries.
pub(crate) fn token_in(page: &str) -> String {
    let at = page.find("<code>").unwrap() + "<code>".len();
    page[at..at + 64].to_owned()
}

/// A hold's two signals, registered under `key` in `holds`.
pub(crate) fn hold(
    holds: &std::sync::Mutex<Vec<crate::store::admin::AdminHold>>,
    key: &str,
) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
    let (read, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    holds
        .lock()
        .unwrap()
        .push((key.to_owned(), read.clone(), release.clone()));
    (read, release)
}

/// **A session whose person holds no live admin grant is refused at the
/// page and at every write**, each write's refusal one audit record
/// carrying it and nothing written; a request with no session is asked to
/// sign in.
#[tokio::test]
async fn a_session_without_the_admin_grant_is_refused_at_the_page_and_every_write() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, _) = signed_in(&app, s, &mut authenticator(), "ada").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    // Bea held the admin grant and the host revoked it: a grant that is not
    // live authorizes nothing.
    let granted = host::grant_add(s, &bea, "admin", None, None).await;
    assert!(granted.ok);
    let bootstrap = host::grant_add(s, &ada, "admin", None, None).await;
    assert!(bootstrap.ok);
    let removed = host::grant_remove(s, &bea, "admin", None, None).await;
    assert!(removed.ok, "{}", removed.value);

    let (status, _, page) = send_as(&app, "GET", "/admin/persons", None, &session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(!page.contains("ada"), "the page names nobody: {page}");
    let v = version(s, &ada).await;
    let writes = [
        ("/admin/persons/enroll", form(&[("name", "cara")])),
        ("/admin/persons/token", form(&[("person", &ada)])),
        (
            "/admin/persons/disable",
            form(&[("person", &ada), ("version", &v)]),
        ),
        (
            "/admin/persons/enable",
            form(&[("person", &ada), ("version", &v)]),
        ),
        (
            "/admin/persons/rename",
            form(&[("person", &ada), ("version", &v), ("name", "abe")]),
        ),
    ];
    for (uri, body) in &writes {
        let (status, _, answer) = send_as(&app, "POST", uri, Some(body.clone()), &session).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
    }
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE refusal = 'not an admin'"
        )
        .await,
        5,
        "each write's refusal is one record"
    );
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action LIKE 'person %' AND refusal IS NULL"
        )
        .await,
        0,
        "no write began"
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM person").await,
        2,
        "nobody enrolled"
    );
    assert!(enabled(s, &ada).await);

    let (status, _, _) = send(&app, "GET", "/admin/persons", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send_as(
        &app,
        "POST",
        "/admin/persons/enroll",
        Some(form(&[("name", "cara")])),
        "no-such-session",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// **The page lists every person**, enabled or not, whether they hold a
/// passkey and whether a token is outstanding, and offers no write on the
/// admin's own row; the navigation reaches it for an admin alone.
#[tokio::test]
async fn the_page_lists_every_person_and_no_write_on_ones_own_row() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, observer) = signed_in(&app, s, &mut authenticator(), "dot").await;
    let (cara, _) = person_with_token(s, "cara").await;
    let v = version(s, &cara).await;
    let (status, _, _) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", &cara), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (_, eve_token) = person_with_token(s, "eve").await;
    assert!(!eve_token.is_empty());

    let (status, headers, page) = send_as(&app, "GET", "/admin/persons", None, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    assert_eq!(
        headers[header::CONTENT_SECURITY_POLICY],
        "script-src 'self'"
    );
    for name in ["ada", "cara", "dot", "eve"] {
        assert!(
            page.contains(&format!("<td>{name}")),
            "{name} listed: {page}"
        );
    }
    assert!(page.contains("disabled"), "cara disabled: {page}");
    assert!(page.contains("outstanding"), "eve's token: {page}");
    assert!(page.contains("held"), "a passkey held: {page}");
    assert_eq!(
        page.matches(&format!("name=\"person\" value=\"{ada}\""))
            .count(),
        0,
        "no write on one's own row"
    );
    assert!(
        page.contains("href=\"/admin/persons\""),
        "the navigation reaches it"
    );
    let (_, _, passkeys_page) = send_as(&app, "GET", "/passkeys", None, &session).await;
    crate::surfaces::assert_framed(&passkeys_page);
    assert!(passkeys_page.contains("href=\"/admin/persons\""));
    let (_, _, theirs) = send_as(&app, "GET", "/passkeys", None, &observer).await;
    assert!(
        !theirs.contains("href=\"/admin/persons\""),
        "hidden from a non-admin"
    );
}

/// **Each write lands with its audit pair**: an enrollment and its token
/// shown once under `no-store` and held only as a digest, a token issued
/// superseding the first, a rename, a disable and an enable, each a first
/// record before and an `ok` outcome after, the admin by `session` as the
/// principal; no audit record holds the token.
#[tokio::test]
async fn each_write_lands_with_its_audit_pair() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;

    let (status, headers, shown) = send_as(
        &app,
        "POST",
        "/admin/persons/enroll",
        Some(form(&[("name", " bea ")])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(headers.get(header::LOCATION).is_none(), "never in a URL");
    let first_token = token_in(&shown);
    let bea = s.person("bea").await.unwrap().unwrap().person_id;
    assert_eq!(audited(s, &ada, &bea, "person enroll").await, (1, 1, 0));
    let author: Option<String> =
        sqlx::query_scalar("SELECT author FROM person WHERE person_id = $1")
            .bind(&bea)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        author.as_deref(),
        Some(ada.as_str()),
        "the admin authors the row"
    );
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM enrollment_token WHERE person_id = $1 AND token_digest = $2 \
         AND ended_at IS NULL",
    )
    .bind(&bea)
    .bind(identity::digest(&first_token))
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(held, 1, "the token held as its digest");

    let (status, headers, shown) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &bea)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    crate::surfaces::assert_framed(&shown);
    let second_token = token_in(&shown);
    assert_ne!(first_token, second_token);
    assert_eq!(audited(s, &ada, &bea, "person token").await, (1, 1, 0));
    let superseded: Option<String> =
        sqlx::query_scalar("SELECT ended FROM enrollment_token WHERE token_digest = $1")
            .bind(identity::digest(&first_token))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(superseded.as_deref(), Some("superseded"));

    let v = version(s, &bea).await;
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/rename",
        Some(form(&[("person", &bea), ("version", &v), ("name", "bee")])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(s.person(&bea).await.unwrap().unwrap().name, "bee");
    assert_eq!(audited(s, &ada, &bea, "person rename").await, (1, 1, 0));

    let v = version(s, &bea).await;
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(!enabled(s, &bea).await);
    assert_eq!(audited(s, &ada, &bea, "person disable").await, (1, 1, 0));

    let v = version(s, &bea).await;
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/enable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(enabled(s, &bea).await);
    assert_eq!(audited(s, &ada, &bea, "person enable").await, (1, 1, 0));

    for token in [&first_token, &second_token] {
        let holding: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit a WHERE strpos(row_to_json(a)::text, $1) > 0 \
             OR strpos(row_to_json(a)::text, $2) > 0",
        )
        .bind(token)
        .bind(identity::digest(token))
        .fetch_one(&s.pool)
        .await
        .unwrap();
        assert_eq!(holding, 0, "no record holds a token or its digest");
    }
}

/// **A disable revokes the outstanding token in the same write**: the
/// token ends `revoked`, and redeeming it is refused, even once the person
/// is enabled again.
#[tokio::test]
async fn a_disable_revokes_the_outstanding_token() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, token) = person_with_token(s, "bea").await;

    let v = version(s, &bea).await;
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM enrollment_token WHERE token_digest = $1")
            .bind(identity::digest(&token))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("revoked"));

    let v = version(s, &bea).await;
    let (status, _, _) = send_as(
        &app,
        "POST",
        "/admin/persons/enable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (status, _, answer) = send(
        &app,
        "POST",
        "/enroll/options",
        Some(json!({ "token": token })),
    )
    .await;
    assert_ne!(
        status,
        StatusCode::OK,
        "a revoked token redeems nothing: {answer}"
    );
}

/// **A disabled person is issued no token, and an enable revokes one that
/// stands** (Spec 2.13): the page offers them none, an admin's post is
/// refused with nothing issued, and a token of either kind that stands all
/// the same, as an older server may have issued one, ends `revoked` in
/// the enable's write.
///
/// Perturbations (measured 2026-12-31): issue it whether the person is
/// enabled or not, and the post answers 200; revoke at the disable alone,
/// and both tokens stand after the enable.
#[tokio::test]
async fn a_disabled_person_is_issued_no_token_and_an_enable_revokes_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let live = async || -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM enrollment_token WHERE person_id = $1 \
             AND ended_at IS NULL), (SELECT count(*) FROM sign_in_token WHERE person_id = $1 \
             AND ended_at IS NULL)",
        )
        .bind(&bea)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    let offers = "action=\"/admin/persons/token\"";
    let (_, _, page) = send_as(&app, "GET", "/admin/persons", None, &session).await;
    assert!(page.contains(offers), "{page}");

    let v = version(s, &bea).await;
    let asked = form(&[("person", &bea), ("version", &v)]);
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(asked),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let (_, _, page) = send_as(&app, "GET", "/admin/persons", None, &session).await;
    assert!(!page.contains(offers), "{page}");
    let asked = form(&[("person", &bea)]);
    let (status, _, answer) =
        send_as(&app, "POST", "/admin/persons/token", Some(asked), &session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert!(answer.contains("issued no token"), "{answer}");
    assert_eq!(live().await, (0, 0));

    for (table, digest) in [("enrollment_token", "c"), ("sign_in_token", "d")] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO {table} (token_digest, person_id, expires_at) \
             VALUES (repeat('{digest}', 64), $1, now() + interval '30 minutes')"
        )))
        .bind(&bea)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    assert_eq!(live().await, (1, 1));
    let v = version(s, &bea).await;
    let asked = form(&[("person", &bea), ("version", &v)]);
    let (status, _, answer) =
        send_as(&app, "POST", "/admin/persons/enable", Some(asked), &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(enabled(s, &bea).await);
    assert_eq!(live().await, (0, 0), "a token crossed the enable");
}

/// **Each refusal, nothing written**: a taken name in case and width
/// variants at enrollment and at rename, an identity-shaped name, a token
/// for a person holding a passkey, a stale version, and an admin's write to
/// their own row, which is refused before any record.
#[tokio::test]
async fn each_refusal_writes_nothing() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let post = |uri: &'static str, body: String| {
        let (app, session) = (app.clone(), session.clone());
        async move { send_as(&app, "POST", uri, Some(body), &session).await }
    };

    for taken in ["ADA", "\u{FF41}\u{FF44}\u{FF41}", " Bea "] {
        let (status, _, answer) = post("/admin/persons/enroll", form(&[("name", taken)])).await;
        assert_eq!(status, StatusCode::CONFLICT, "{taken}: {answer}");
    }
    assert_eq!(rows(s, "SELECT count(*) FROM person").await, 2);
    let v = version(s, &bea).await;
    for taken in ["ADA", "\u{FF41}\u{FF44}\u{FF41}"] {
        let (status, _, answer) = post(
            "/admin/persons/rename",
            form(&[("person", &bea), ("version", &v), ("name", taken)]),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{taken}: {answer}");
    }
    let shaped = "pe-0123456789abcdef";
    let (status, _, _) = post("/admin/persons/enroll", form(&[("name", shaped)])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = post(
        "/admin/persons/rename",
        form(&[("person", &bea), ("version", &v), ("name", shaped)]),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Renaming a person to their own name in another case is no conflict.
    let (status, _, answer) = post(
        "/admin/persons/rename",
        form(&[("person", &bea), ("version", &v), ("name", "Bea")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let (status, _, _) = post(
        "/admin/persons/rename",
        form(&[("person", &bea), ("version", &v), ("name", "bee")]),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "a stale version");
    assert_eq!(s.person(&bea).await.unwrap().unwrap().name, "Bea");

    let (status, _, answer) = post("/admin/persons/token", form(&[("person", &bea)])).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM enrollment_token WHERE ended_at IS NULL"
        )
        .await,
        0,
        "no token for a passkey holder"
    );

    let before = rows(s, "SELECT count(*) FROM audit").await;
    let v = version(s, &ada).await;
    for (uri, body) in [
        (
            "/admin/persons/disable",
            form(&[("person", &ada), ("version", &v)]),
        ),
        (
            "/admin/persons/enable",
            form(&[("person", &ada), ("version", &v)]),
        ),
        (
            "/admin/persons/rename",
            form(&[("person", &ada), ("version", &v), ("name", "abe")]),
        ),
        ("/admin/persons/token", form(&[("person", &ada)])),
    ] {
        let (status, _, answer) = post(uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
    }
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before,
        "before any record"
    );
    assert!(enabled(s, &ada).await);
    assert_eq!(s.person(&ada).await.unwrap().unwrap().name, "ada");
}

/// **The last enabled admin is never disabled**: the store refuses it.
/// Through the surface the write cannot be formed, since the admin asking
/// is enabled and holds the grant, and an admin's own row is refused before
/// the store; the store's rule stands beneath both, so this asks the store
/// directly with the admin's own row.
#[tokio::test]
async fn the_last_enabled_admin_is_never_disabled() {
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
    let v: i64 = version(s, &ada).await.parse().unwrap();
    assert_eq!(
        s.admin_disable(
            &ada,
            session_id,
            &first(s, &ada, "person disable").await,
            &ada,
            v
        )
        .await
        .unwrap(),
        Err(Refusal::LastAdmin)
    );
    assert!(enabled(s, &ada).await);
}

/// **The authority is re-checked inside the write's transaction**: an
/// admin whose grant the host revokes between the surface's read and the
/// write is refused as its authority gone, audited as failed, and nothing
/// lands.
#[tokio::test]
async fn a_write_whose_admin_grant_was_revoked_is_refused() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = admin(&app, s, &mut authenticator(), "bea").await;
    let (cara, _) = person_with_token(s, "cara").await;
    let v = version(s, &cara).await;

    let (read, release) = hold(&READ_HOLD, &ada);
    let disable = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            session.clone(),
            form(&[("person", &cara), ("version", &v)]),
        );
        async move { send_as(&app, "POST", "/admin/persons/disable", Some(body), &session).await }
    });
    read.notified().await;
    let removed = host::grant_remove(s, &ada, "admin", None, None).await;
    assert!(removed.ok, "{}", removed.value);
    release.notify_one();
    let (status, _, answer) = disable.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.contains("no longer stands"), "{answer}");
    assert!(enabled(s, &cara).await, "nothing landed");
    assert_eq!(audited(s, &ada, &cara, "person disable").await, (1, 0, 1));
    assert!(s.is_admin(&bea).await.unwrap());
}

/// **Two admins disabling each other at once leave one**: the identity
/// exclusion serializes the two writes, and the second re-checks its
/// authority after the first commits, finding its own person disabled.
#[tokio::test]
async fn two_admins_disabling_each_other_leave_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, ada_session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, bea_session) = admin(&app, s, &mut authenticator(), "bea").await;
    let (va, vb) = (version(s, &ada).await, version(s, &bea).await);

    let (inside, release) = hold(&INSIDE_HOLD, &ada);
    let first = tokio::spawn({
        let (app, body) = (app.clone(), form(&[("person", &bea), ("version", &vb)]));
        async move {
            send_as(
                &app,
                "POST",
                "/admin/persons/disable",
                Some(body),
                &ada_session,
            )
            .await
        }
    });
    inside.notified().await;
    let second = tokio::spawn({
        let (app, body) = (app.clone(), form(&[("person", &ada), ("version", &va)]));
        async move {
            send_as(
                &app,
                "POST",
                "/admin/persons/disable",
                Some(body),
                &bea_session,
            )
            .await
        }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    release.notify_one();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(first.0, StatusCode::SEE_OTHER, "{}", first.2);
    assert_eq!(second.0, StatusCode::FORBIDDEN, "{}", second.2);
    assert!(enabled(s, &ada).await, "one admin remains");
    assert!(!enabled(s, &bea).await);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM person p WHERE p.enabled AND EXISTS (SELECT 1 FROM role_grant g \
             WHERE g.person_id = p.person_id AND g.role = 'admin' AND g.revoked_at IS NULL)"
        )
        .await,
        1
    );
}

/// **A submitted identity is parsed into its exact shape before any
/// record**: a malformed person at each admin write, from an admin and from
/// a session holding no grant, and a malformed passkey at the removal, are
/// refused as the ask's fault with no audit row written, where the audit's
/// target check would have made each the server's failure; a well-shaped
/// person naming nobody is not found, the store resolving it at step three.
#[tokio::test]
async fn a_malformed_identity_is_refused_before_any_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, other) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let before = rows(s, "SELECT count(*) FROM audit").await;
    for person in [
        "bea",
        "pe-0123456789ABCDEF",
        "pe-0123",
        "pe-0123456789abcdef0",
        "",
    ] {
        for (uri, body) in [
            ("/admin/persons/token", form(&[("person", person)])),
            (
                "/admin/persons/disable",
                form(&[("person", person), ("version", "1")]),
            ),
            (
                "/admin/persons/enable",
                form(&[("person", person), ("version", "1")]),
            ),
            (
                "/admin/persons/rename",
                form(&[("person", person), ("version", "1"), ("name", "cara")]),
            ),
        ] {
            for asking in [&session, &other] {
                let (status, _, answer) =
                    send_as(&app, "POST", uri, Some(body.clone()), asking).await;
                assert_eq!(
                    status,
                    StatusCode::BAD_REQUEST,
                    "{uri} {person:?}: {answer}"
                );
            }
        }
    }
    for passkey in ["pk-0123", "pe-0123456789abcdef", "label"] {
        let (status, _, answer) = send_as(
            &app,
            "POST",
            "/passkeys/remove",
            Some(form(&[("passkey", passkey)])),
            &session,
        )
        .await;
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before,
            "{passkey}: a malformed passkey lands no audit row"
        );
        assert_eq!(status, StatusCode::BAD_REQUEST, "{passkey}: {answer}");
    }
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before,
        "no record of a malformed ask"
    );

    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", "pe-0123456789abcdef"), ("version", "1")])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
}

/// **A person write whose commit's answer is lost reads back its outcome**
/// (Spec 2.13): for each of the five, the answer of the commit is lost
/// after PostgreSQL applied it, and the write reads back its own `ok` outcome, which committed with it, answers
/// its success, and records its outcome `ok`.
#[tokio::test]
async fn a_person_write_whose_commits_answer_is_lost_reads_back_its_outcome() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;

    lose_the_commits_answer("person enroll");
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/enroll",
        Some(form(&[("name", "cara")])),
        &session,
    )
    .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::OK, "{page}");
    let cara = s.person("cara").await.unwrap().unwrap().person_id;

    lose_the_commits_answer("person token");
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &cara)])),
        &session,
    )
    .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::OK, "{page}");

    for (kind, uri, extra) in [
        ("person disable", "/admin/persons/disable", None),
        ("person enable", "/admin/persons/enable", None),
        ("person rename", "/admin/persons/rename", Some("bee")),
    ] {
        let v = version(s, &bea).await;
        let mut fields = vec![("person", bea.as_str()), ("version", v.as_str())];
        if let Some(name) = extra {
            fields.push(("name", name));
        }
        lose_the_commits_answer(kind);
        let (status, _, answer) = send_as(&app, "POST", uri, Some(form(&fields)), &session).await;
        assert!(the_answer_was_lost(), "{kind}");
        assert_eq!(status, StatusCode::SEE_OTHER, "{kind}: {answer}");
    }
    assert!(enabled(s, &bea).await);
    assert_eq!(s.person(&bea).await.unwrap().unwrap().name, "bee");
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE person_id = $1 AND action LIKE 'person %' \
             AND outcome = 'ok'"
        )
        .bind(&ada)
        .fetch_one(&s.pool)
        .await
        .unwrap(),
        5,
        "each write's outcome ok"
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// A first audit record of the admin's, by session, for a write asked of
/// the store directly.
pub(crate) async fn first(s: &Store, admin: &str, action: &str) -> String {
    s.audit_first(
        crate::store::audit::Principal::Person {
            person_id: admin,
            method: crate::store::audit::PersonMethod::Session,
        },
        crate::store::audit::Target::Authority,
        action,
    )
    .await
    .unwrap()
}

/// **Another admin's edit between a lost answer and its read-back changes
/// nothing of the classification**: a disable's commit answer is lost, and
/// before its read-back another admin enables the person again, past the
/// disable's version; the disable still answers its success and its
/// outcome reads `ok`.
#[tokio::test]
async fn a_disable_whose_answer_is_lost_lands_though_another_admin_edits_first() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, ada_session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (_, cara_session) = admin(&app, s, &mut authenticator(), "cara").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let v = version(s, &bea).await;

    lose_the_commits_answer("person disable");
    let (read, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    crate::store::commit::READ_BACK_HOLD.lock().unwrap().push((
        "person disable",
        std::thread::current().id(),
        read.clone(),
        release.clone(),
    ));
    let disable = tokio::spawn({
        let (app, session, body) = (
            app.clone(),
            ada_session.clone(),
            form(&[("person", &bea), ("version", &v)]),
        );
        async move { send_as(&app, "POST", "/admin/persons/disable", Some(body), &session).await }
    });
    read.notified().await;
    assert!(the_answer_was_lost());
    let v = version(s, &bea).await;
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/enable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &cara_session,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "the other admin's edit commits first: {answer}"
    );
    release.notify_one();
    let (status, _, answer) = disable.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(enabled(s, &bea).await, "the later edit stands");
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE person_id = $1 AND action = 'person disable' \
             AND outcome = 'ok'"
        )
        .bind(&ada)
        .fetch_one(&s.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// A COMMIT of `person disable` slowed by `secs` in this test's own
/// database: a deferred constraint trigger on its `ok` outcome sleeps at
/// commit time, while the act's locks are still held.
async fn slow_the_disables_commit(s: &Store, secs: f64) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION slow_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_sleep({secs}); RETURN NULL; END $$"
    )))
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER slow_commit AFTER INSERT ON audit \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW \
         WHEN (NEW.action = 'person disable' AND NEW.outcome = 'ok') \
         EXECUTE FUNCTION slow_commit()",
    )
    .execute(&s.pool)
    .await
    .unwrap();
}

/// **An enrollment, a token or another write whose outcome is not known says
/// so, and what to do** (Spec 2.13; issue #527): the token is shown nowhere,
/// and the way that the words name gives another.
///
/// Perturbation: answer the server's failure for an unknown outcome, and
/// nothing tells the admin that the person may stand.
#[tokio::test]
async fn a_token_whose_outcome_is_not_known_is_said_with_what_to_do() {
    use crate::fault::UNKNOWN;
    use crate::store::commit::FAIL_THE_READ_BACK;
    use crate::surfaces::admin::{ENROLL_UNKNOWN, TOKEN_UNKNOWN};
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let post = |kind: Option<&'static str>, uri: &'static str, body: String| {
        if let Some(kind) = kind {
            lose_the_commits_answer(kind);
            FAIL_THE_READ_BACK.with(|f| f.set(Some(kind)));
        }
        send_as(&app, "POST", uri, Some(body), &session)
    };
    let failed = StatusCode::SERVICE_UNAVAILABLE;

    let ask = form(&[("name", "cara")]);
    let (status, _, said) = post(Some("person enroll"), "/admin/persons/enroll", ask).await;
    assert_eq!((status, said.as_str()), (failed, ENROLL_UNKNOWN));
    let cara = s.person("cara").await.unwrap().unwrap().person_id;

    let ask = form(&[("person", &cara)]);
    let (status, _, said) = post(Some("person token"), "/admin/persons/token", ask.clone()).await;
    assert_eq!((status, said.as_str()), (failed, TOKEN_UNKNOWN));
    let (status, _, page) = post(None, "/admin/persons/token", ask).await;
    assert_eq!(status, StatusCode::OK, "{page}");

    let v = version(s, &cara).await;
    let ask = form(&[("person", &cara), ("version", &v)]);
    let (status, _, said) = post(Some("person disable"), "/admin/persons/disable", ask).await;
    assert_eq!((status, said.as_str()), (failed, UNKNOWN));
}

/// **A lost answer's read-back waits for the original transaction to
/// end** (Spec 2.13): the disable's COMMIT is sent and the server gives up
/// on its answer while the backend is still committing; the read-back takes
/// the act's own lock, waits for the commit to complete, and finds the `ok`
/// outcome, where an immediate read would have found none.
#[tokio::test]
async fn a_lost_answers_read_back_waits_for_its_transaction_to_end() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    slow_the_disables_commit(s, 1.0).await;
    let v = version(s, &bea).await;

    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some(("person disable", Duration::from_millis(200)))));
    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    assert!(
        crate::store::commit::GIVE_UP_ON_COMMIT.with(|g| g.get().is_none()),
        "the answer was given up"
    );
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(!enabled(s, &bea).await);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE person_id = $1 AND action = 'person disable' \
             AND outcome = 'ok'"
        )
        .bind(&ada)
        .fetch_one(&s.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// **Past the read-back's bound, the outcome is unknown and left
/// unwritten**: the commit outlasts the bound, the write says
/// so with no outcome written, and once the commit completes
/// its own `ok` outcome stands, settling the act. The test waits for that
/// outcome, within a bound, and not for a fixed time.
#[tokio::test]
async fn past_the_read_backs_bound_the_outcome_is_left_unwritten() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    slow_the_disables_commit(s, 1.5).await;
    let v = version(s, &bea).await;

    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some(("person disable", Duration::from_millis(100)))));
    crate::store::commit::READ_BACK_BOUND_FOR_TEST
        .with(|b| b.set(Some(Duration::from_millis(200))));
    let (status, _, _) = send_as(
        &app,
        "POST",
        "/admin/persons/disable",
        Some(form(&[("person", &bea), ("version", &v)])),
        &session,
    )
    .await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "said as unknown");
    let outcomes = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT count(*) FILTER (WHERE outcome = 'ok'), \
             count(*) FILTER (WHERE outcome = 'failed') FROM audit \
             WHERE person_id = $1 AND action = 'person disable'",
        )
        .bind(&ada)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    assert_eq!(outcomes().await.1, 0, "no failed outcome written");
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while outcomes().await == (0, 0) {
        assert!(tokio::time::Instant::now() < until, "the commit completes");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        outcomes().await,
        (1, 0),
        "the commit landed and its outcome settles it"
    );
    assert!(!enabled(s, &bea).await);
}

/// How long a dropped request's test waits for the request to reach its
/// hold before it fails, rather than hanging, where the write was answered
/// or stalled before its first record.
const TO_THE_HOLD: Duration = Duration::from_secs(10);

/// **An admin's write whose request is dropped while its first record is
/// held** (`READ_HOLD`, at `first_of`): the request is sent, held, dropped
/// there, and the hold let go. What follows runs only where the write's
/// step four runs apart from its request (Spec 2.13).
pub(crate) async fn dropped_at_the_hold(
    app: &axum::Router,
    admin: &str,
    session: &str,
    uri: &str,
    body: String,
) {
    dropped_and_held(app, admin, session, uri, body)
        .await
        .notify_one();
}

/// **As [`dropped_at_the_hold`], the hold kept**: its release is answered,
/// for the test to let go when it chooses, or never. A request answered
/// before it reaches the hold, or not reaching it within `TO_THE_HOLD`,
/// fails the test naming why, its hold taken out of the list.
pub(crate) async fn dropped_and_held(
    app: &axum::Router,
    admin: &str,
    session: &str,
    uri: &str,
    body: String,
) -> Arc<tokio::sync::Notify> {
    let (read, release) = hold(&READ_HOLD, admin);
    let mut request = tokio::spawn({
        let (app, session, uri) = (app.clone(), session.to_owned(), uri.to_owned());
        async move { send_as(&app, "POST", &uri, Some(body), &session).await }
    });
    let unhold = |release: &Arc<tokio::sync::Notify>| {
        READ_HOLD
            .lock()
            .unwrap()
            .retain(|(_, _, held)| !Arc::ptr_eq(held, release));
    };
    tokio::select! {
        () = read.notified() => {}
        answered = &mut request => {
            unhold(&release);
            let (status, _, page) = answered.expect("the request ran to its answer");
            panic!("{uri} was answered {status} before it reached its first record: {page}");
        }
        () = tokio::time::sleep(TO_THE_HOLD) => {
            request.abort();
            let _ = request.await;
            unhold(&release);
            panic!("{uri} did not reach its first record within {TO_THE_HOLD:?}");
        }
    }
    request.abort();
    let dropped = request
        .await
        .expect_err("the request was held, not answered");
    assert!(
        dropped.is_cancelled(),
        "the request was dropped at the hold"
    );
    release
}

/// **The persons page's row of `person`**, as the admin's next view draws
/// it.
async fn persons_row(app: &axum::Router, session: &str, person: &str) -> String {
    let (status, _, page) = send_as(app, "GET", "/admin/persons", None, session).await;
    assert_eq!(status, StatusCode::OK, "the persons page is served");
    let at = page
        .find(&format!("<td>{person}</td>"))
        .unwrap_or_else(|| panic!("the persons page lists {person}"));
    let start = page[..at].rfind("<tr>").unwrap();
    let end = at + page[at..].find("</tr>").unwrap();
    page[start..end].to_owned()
}

/// A person's tokens that have not ended, by their digests.
async fn unended_tokens(s: &Store, person: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT token_digest FROM enrollment_token WHERE person_id = $1 AND ended_at IS NULL",
    )
    .bind(person)
    .fetch_all(&s.pool)
    .await
    .unwrap()
}

/// A person's identity, by their name.
pub(crate) async fn person_named(s: &Store, name: &str) -> String {
    sqlx::query_scalar("SELECT person_id FROM person WHERE name = $1")
        .bind(name)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **The outcome the admin's write of `action` recorded**, waited for up
/// to ten seconds, since the write runs on past its dropped request.
pub(crate) async fn outcome_of(s: &Store, admin: &str, action: &str) -> String {
    let polled = async {
        loop {
            let outcome: Option<String> = sqlx::query_scalar(
                "SELECT outcome FROM audit WHERE principal = 'person' AND person_id = $1 \
                 AND action = $2 AND outcome IS NOT NULL",
            )
            .bind(admin)
            .bind(action)
            .fetch_optional(&s.pool)
            .await
            .unwrap();
            if let Some(outcome) = outcome {
                return outcome;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    // **The ten seconds bound the whole poll**, a connection's wait and a
    // query's included, so a stalled store fails the test rather than
    // holding it.
    match tokio::time::timeout(Duration::from_secs(10), polled).await {
        Ok(outcome) => outcome,
        Err(_) => {
            panic!("no outcome of {action} within ten seconds: the write went with its request")
        }
    }
}

/// **Each write to a person runs from its first record to its outcome in a
/// task the request cannot cancel** (Spec 2.13, #150): each of the five
/// writes' requests is dropped while its first record is held, and the
/// write still lands, its first record answered by its `ok` outcome and
/// the persons page's next view reading the state it left. The token's
/// write supersedes the enrollment's token, leaving one other outstanding.
///
/// Perturbation: run step four in the request's own future
/// (`admin::step_four` awaiting it in place), and the first write's
/// outcome never comes.
#[tokio::test]
async fn each_write_to_a_person_dropped_at_its_first_record_still_lands() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;

    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/persons/enroll",
        form(&[("name", "bea")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "person enroll").await, "ok");
    let bea: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'bea'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(audited(s, &ada, &bea, "person enroll").await, (1, 1, 0));
    let row = persons_row(&app, &session, &bea).await;
    assert!(row.contains("<td>bea</td>"), "{row}");
    assert!(row.contains("<td>enabled</td>"), "{row}");
    assert!(row.contains("<td>outstanding</td>"), "{row}");

    let enrolled = unended_tokens(s, &bea).await;
    assert_eq!(enrolled.len(), 1, "the enrollment's one token");
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/persons/token",
        form(&[("person", &bea)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "person token").await, "ok");
    assert_eq!(audited(s, &ada, &bea, "person token").await, (1, 1, 0));
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM enrollment_token WHERE token_digest = $1")
            .bind(&enrolled[0])
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        ended.as_deref(),
        Some("superseded"),
        "the enrollment's token"
    );
    let issued = unended_tokens(s, &bea).await;
    assert_eq!(issued.len(), 1, "one token outstanding");
    assert_ne!(issued[0], enrolled[0], "and it is the new one");
    let row = persons_row(&app, &session, &bea).await;
    assert!(row.contains("<td>enabled</td>"), "{row}");
    assert!(row.contains("<td>outstanding</td>"), "{row}");

    let v = version(s, &bea).await;
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/persons/disable",
        form(&[("person", &bea), ("version", &v)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "person disable").await, "ok");
    assert!(!enabled(s, &bea).await, "the disable landed");
    let row = persons_row(&app, &session, &bea).await;
    assert!(row.contains("<td>disabled</td>"), "{row}");
    assert!(row.contains("/admin/persons/enable"), "{row}");

    let v = version(s, &bea).await;
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/persons/enable",
        form(&[("person", &bea), ("version", &v)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "person enable").await, "ok");
    assert!(enabled(s, &bea).await, "the enable landed");
    let row = persons_row(&app, &session, &bea).await;
    assert!(row.contains("<td>enabled</td>"), "{row}");
    assert!(row.contains("/admin/persons/disable"), "{row}");

    let v = version(s, &bea).await;
    dropped_at_the_hold(
        &app,
        &ada,
        &session,
        "/admin/persons/rename",
        form(&[("person", &bea), ("version", &v), ("name", "beatrix")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "person rename").await, "ok");
    let name: String = sqlx::query_scalar("SELECT name FROM person WHERE person_id = $1")
        .bind(&bea)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(name, "beatrix", "the rename landed");
    let row = persons_row(&app, &session, &bea).await;
    assert!(row.contains("<td>beatrix</td>"), "{row}");
    assert!(!row.contains("<td>bea</td>"), "{row}");
}

/// **Every connection the pool lent is back and idle**, and no backend of
/// this database sits in an open transaction, within five seconds: a write
/// dropped where it stood left nothing held.
pub(crate) async fn pool_settled(s: &Store) {
    // The pool is read before each query, since the query's own
    // connection goes back to the pool in a task of its own after it
    // answers.
    let lent = || s.pool.size() as usize - s.pool.num_idle();
    let polled = async {
        loop {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if lent() > 0 {
                continue;
            }
            let open: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                 AND state LIKE 'idle in transaction%'",
            )
            .fetch_one(&s.pool)
            .await
            .unwrap();
            if open == 0 {
                return;
            }
        }
    };
    if tokio::time::timeout(Duration::from_secs(5), polled)
        .await
        .is_err()
    {
        panic!(
            "a connection is still lent ({} of {}) or a transaction is still open",
            lent(),
            s.pool.size()
        );
    }
}

/// A person's name.
pub(crate) async fn name_of(s: &Store, person: &str) -> String {
    sqlx::query_scalar("SELECT name FROM person WHERE person_id = $1")
        .bind(person)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **A step four stalled past its bound never commits** (Spec 2.13): bea's
/// rename is held just before its commit until the very deadline step four
/// was placed under, its first record committed and its `ok` outcome
/// written in the act's transaction. The request is answered 503 at the
/// bound, and the hold was not let go, so the commit was never sent: the
/// name stands, the first record reads with no outcome, as 2.13 allows, and
/// the connection the write held is back in the pool with no transaction
/// left open. A retry then lands.
///
/// Perturbations: await step four with no bound, and the held commit goes
/// out at the deadline, the rename landing. Bound it with tokio's
/// `timeout_at` at the same deadline, and the commit goes out at the
/// deadline's wake, the hold let go and the rename landing.
#[tokio::test]
async fn an_admin_write_stalled_past_its_bound_never_commits() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let v = version(s, &bea).await;
    let rename = form(&[("person", &bea), ("version", &v), ("name", "beatrix")]);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let held = hold::arm(Point::AdminWrite);
    let asked = tokio::time::Instant::now();
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/rename",
        Some(rename.clone()),
        &session,
    )
    .await;
    let took = asked.elapsed();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
    assert!(page.contains("the write was not made"), "{page}");
    assert!(
        took >= BOUND && took < BOUND + Duration::from_millis(750),
        "answered at the bound: {took:?}"
    );
    assert!(
        !held.let_go(),
        "the commit was never sent: the hold was not let go at the deadline"
    );
    let name = held
        .settled(|| name_of(s, &bea), |name| name == "beatrix")
        .await;
    assert_eq!(name, "bea", "the rename never committed");
    drop(held);
    assert_eq!(
        audited(s, &ada, &bea, "person rename").await,
        (1, 0, 0),
        "its first record stands with no outcome"
    );
    pool_settled(s).await;

    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/rename",
        Some(rename),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the retry lands: {page}");
    assert_eq!(name_of(s, &bea).await, "beatrix");
    assert_eq!(audited(s, &ada, &bea, "person rename").await, (2, 1, 0));
}

/// **A step four whose COMMIT went out before its bound runs to its end**
/// (Spec 2.13): bea's rename is held just after its COMMIT answered until a
/// moment past the deadline step four was placed under, as an answer that
/// comes late, or a step slow after its commit, would hold it. The bound's
/// wake finds the COMMIT sent and lets the step run on, so the request is
/// answered 303 past the deadline, the name is changed and the act's
/// outcome stands `ok`.
///
/// Perturbation: bound step four with `deadline::before`, which reads the
/// deadline whether or not the COMMIT went out, and the request is
/// answered 503 "not made" for a rename that landed.
#[tokio::test]
async fn an_admin_write_whose_commit_answers_past_its_bound_is_answered_as_made() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let v = version(s, &bea).await;
    let rename = form(&[("person", &bea), ("version", &v), ("name", "beatrix")]);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let held = hold::arm(Point::AdminWriteAnswered);
    let asked = tokio::time::Instant::now();
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/rename",
        Some(rename),
        &session,
    )
    .await;
    let took = asked.elapsed();
    assert_eq!(status, StatusCode::SEE_OTHER, "answered as made: {page}");
    assert!(took >= BOUND, "answered past the bound: {took:?}");
    assert!(
        held.reached() && held.let_go(),
        "held after its commit until past the deadline"
    );
    drop(held);
    assert_eq!(name_of(s, &bea).await, "beatrix");
    assert_eq!(audited(s, &ada, &bea, "person rename").await, (1, 1, 0));
    pool_settled(s).await;
}

/// **A token whose COMMIT answers past its bound is shown once**: bea's
/// token is held just after its COMMIT answered until a moment past the
/// bound, the page's chrome read after it. The step runs on, so the page
/// shows the token under `no-store`, the token shown is the one held as a
/// digest, the enrollment's is superseded, and the act's outcome is `ok`.
///
/// Perturbation: bound step four with `deadline::before`, and the request
/// is answered 503 "not made" while the token it issued is live and lost.
#[tokio::test]
async fn a_token_whose_commit_answers_past_its_bound_is_shown_once() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let enrolled = unended_tokens(s, &bea).await;
    assert_eq!(enrolled.len(), 1, "the enrollment's one token");
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let held = hold::arm(Point::AdminWriteAnswered);
    let asked = tokio::time::Instant::now();
    let (status, headers, shown) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &bea)])),
        &session,
    )
    .await;
    let took = asked.elapsed();
    assert_eq!(status, StatusCode::OK, "the token is shown: {shown}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(took >= BOUND, "answered past the bound: {took:?}");
    assert!(
        held.reached() && held.let_go(),
        "held after its commit until past the deadline"
    );
    drop(held);
    let token = token_in(&shown);
    assert_eq!(
        unended_tokens(s, &bea).await,
        vec![identity::digest(&token)],
        "the token shown is the one outstanding"
    );
    assert_eq!(audited(s, &ada, &bea, "person token").await, (1, 1, 0));
}

/// **A token stalled before its COMMIT is not issued, and says so**: bea's
/// token is held just before its COMMIT until the very deadline, the
/// converse of the token shown past its bound. The request is answered 503
/// "not made", the COMMIT was never sent, the enrollment's token stays the
/// one outstanding, and the first record stands with no outcome.
///
/// Perturbation: await step four with no bound, and the held COMMIT goes
/// out, a new token superseding the enrollment's while the admin is told
/// nothing was made.
#[tokio::test]
async fn a_token_stalled_before_its_commit_is_not_issued() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let enrolled = unended_tokens(s, &bea).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let held = hold::arm(Point::AdminWrite);
    let (status, _, page) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &bea)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
    assert!(page.contains("the write was not made"), "{page}");
    assert!(!held.let_go(), "the COMMIT was never sent");
    let tokens = held
        .settled(|| unended_tokens(s, &bea), |t| t != &enrolled)
        .await;
    assert_eq!(
        tokens, enrolled,
        "the enrollment's token stays the one outstanding"
    );
    drop(held);
    assert_eq!(audited(s, &ada, &bea, "person token").await, (1, 0, 0));
    pool_settled(s).await;
}

/// **A token's issue dropped and stalled**, let go inside its bound after its retry,
/// leaves the retry's token standing (#161).
///
/// Perturbation: drop the store's look for a token issued or ended since the session's
/// read, and the retry's token is superseded.
#[tokio::test]
async fn a_stalled_token_never_supersedes_a_later_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (ada, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let uri = "/admin/persons/token";
    let ask = form(&[("person", &bea)]);
    let release = dropped_and_held(&app, &ada, &session, uri, ask.clone()).await;
    let (status, _, page) = send_as(&app, "POST", uri, Some(ask), &session).await;
    assert_eq!(status, StatusCode::OK, "the retry lands: {page}");
    let retried = unended_tokens(s, &bea).await;
    assert_eq!(retried.len(), 1);

    release.notify_one();
    answered(s, &ada, "person token", 2).await;
    assert_eq!(unended_tokens(s, &bea).await, retried);
}

/// The admin's writes of `action` that have an outcome are `count`, within ten seconds.
pub(crate) async fn answered(s: &Store, admin: &str, action: &str, count: i64) {
    let seen = std::cell::Cell::new(0);
    let polled = async {
        loop {
            let ends: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
                 AND action = $2 AND outcome IS NOT NULL",
            )
            .bind(admin)
            .bind(action)
            .fetch_one(&s.pool)
            .await
            .unwrap();
            if ends == count {
                return;
            }
            seen.set(ends);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    // The whole poll is bounded, as `outcome_of`'s is.
    if tokio::time::timeout(Duration::from_secs(10), polled)
        .await
        .is_err()
    {
        panic!("{action}: {} ended", seen.get());
    }
}

/// **Two of an admin's writes, the second asked while the first waits**: `hold` is a
/// statement whose lock the first waits for, so its transaction began before the second
/// was asked and ends after it. Answers how each ended.
pub(crate) async fn one_behind_the_other(
    (s, app, session): (&Store, &axum::Router, &str),
    hold: String,
    writes: [(&str, String); 2],
) -> [StatusCode; 2] {
    let mut ahead = s.pool.begin().await.unwrap();
    let hold = sqlx::query(sqlx::AssertSqlSafe(hold));
    hold.execute(&mut *ahead).await.unwrap();
    let mut asked = Vec::new();
    for (uri, body) in writes {
        let (app, session, uri) = (app.clone(), session.to_owned(), uri.to_owned());
        asked.push(tokio::spawn(async move {
            send_as(&app, "POST", &uri, Some(body), &session).await.0
        }));
        wait_behind(s, &mut ahead, asked.len() as i64).await;
    }
    ahead.rollback().await.unwrap();
    let second = asked.pop().unwrap();
    [asked.pop().unwrap().await.unwrap(), second.await.unwrap()]
}

/// What holds back every write that takes the identity exclusion, and no read under it.
pub(crate) fn exclusion_shared() -> String {
    let key = crate::store::identity::IDENTITY_LOCK_KEY;
    format!("SELECT pg_advisory_xact_lock_shared({key})")
}

/// **A token asked while another is still being issued never supersedes it** (#161),
/// though the earlier one's transaction began first.
///
/// Perturbation: write a token's time as its transaction's start.
#[tokio::test]
async fn a_token_asked_before_another_landed_never_supersedes_it() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, _) = person_with_token(s, "bea").await;
    let token = || ("/admin/persons/token", form(&[("person", &bea)]));
    let ended =
        one_behind_the_other((s, &app, &session), exclusion_shared(), [token(), token()]).await;
    assert_eq!(ended, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(unended_tokens(s, &bea).await.len(), 1);
}
