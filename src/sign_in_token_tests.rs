//! **Sign-in by token** (Spec 2.8 and 2.13, the operator's ruling of
//! 2026-11-10): the host's `person sign-in-token`, the token's redemption at
//! `POST /sign-in/token`, the session it opens, what a server configured as
//! before keeps, the store's checks, and `GET /`. Each test runs on a
//! database of its own.

use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{admin, form, send_as, token_in, version};
use crate::config::{ServerConfig, SignInMethod};
use crate::host;
use crate::passkeys_tests::{ORIGIN, authenticator, passkeys, send as send_json};
use crate::sign_in_tests::{bearer, rows};
use crate::store::Store;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity;
use crate::store::read::tests::fresh_store;
use crate::surfaces::gate::{self, Ended};

const BOTH: &[SignInMethod] = &[SignInMethod::Passkey, SignInMethod::Token];
const PASSKEY: &[SignInMethod] = &[SignInMethod::Passkey];

/// The one answer every token that cannot sign in gets.
const NO_TOKEN: &str = "no sign-in by token is open for that name and token";

pub(crate) fn policy() -> gate::Policy {
    gate::Policy {
        origin: Some(ORIGIN.to_owned()),
        idle: Duration::from_secs(3600),
        absolute: Duration::from_secs(12 * 3600),
        write_bound: Duration::from_secs(60),
        standing: None,
        steps: Default::default(),
    }
}

/// The surfaces as the server mounts them, under the script policy and the
/// `Origin` check, with `sign_in` as the config would give it.
fn app(s: &Store, sign_in: &[SignInMethod]) -> axum::Router {
    let policy = policy();
    let passkeys = Some(passkeys());
    gate::guard(
        crate::surfaces::routes(policy.clone())
            .merge(crate::surfaces::script_policy(
                crate::surfaces::enroll::routes(policy.clone(), passkeys.clone()),
            ))
            .merge(crate::surfaces::script_policy(
                crate::surfaces::sign_in::routes(policy.clone(), passkeys, sign_in),
            ))
            .merge(crate::surfaces::script_policy(
                crate::surfaces::admin::routes(policy.clone(), 24),
            ))
            .with_state(s.clone()),
        policy,
    )
}

pub(crate) fn cfg(sign_in: &[SignInMethod]) -> ServerConfig {
    ServerConfig {
        listen: "127.0.0.1:0".into(),
        link_listen: "127.0.0.1:0".into(),
        database: String::new(),
        authority_dir: std::path::PathBuf::new(),
        silence_bound_secs: 60,
        link_address: None,
        gate_listen: None,
        gate_address: None,
        server_name: "weaver-web".into(),
        enrollment_token_hours: 24,
        model_pulls_at_once: 3,
        origin: None,
        tls_certificate: None,
        tls_key: None,
        rp_id: None,
        session_idle_secs: 3600,
        session_absolute_secs: 43200,
        operations_log: None,
        // What a config naming neither reads: absolute, and never opened here.
        model_cache: crate::config::DEFAULT_MODEL_CACHE.into(),
        marks_dir: crate::config::DEFAULT_MARKS_DIR.into(),
        herobench_map: None,
        trace_store: crate::config::DEFAULT_TRACE_STORE.into(),
        trace_catch_agent_bytes: crate::link::catch::AGENT_BYTES,
        trace_catch_total_bytes: crate::link::catch::TOTAL_BYTES,
        no_sign_in_as: None,
        claude_code: false,
        install_state: false,
        claude_socket: None,
        wire_test_socket: None,
        hooks_socket: None,
        hooks_drafts: None,
        hooks_people: Vec::new(),
        sign_in: sign_in.to_vec(),
    }
}

/// A person, enabled and holding nothing.
pub(crate) async fn person(s: &Store, name: &str) -> String {
    sqlx::query_scalar("INSERT INTO person (name, name_key) VALUES ($1, $2) RETURNING person_id")
        .bind(name)
        .bind(identity::name_key(name))
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The host's sign-in token for `person`, its value as printed.
async fn token_for(s: &Store, person: &str) -> String {
    let answer = host::sign_in_token(s, &cfg(BOTH), person, None, Some("lab")).await;
    assert!(answer.ok, "{}", answer.value);
    answer.value["token"].as_str().unwrap().to_owned()
}

/// A request from the server's own origin, a form's body and a cookie where
/// given.
async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<String>,
    session: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN);
    if let Some(session) = session {
        request = request.header(header::COOKIE, format!("__Host-weaver_session={session}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(body)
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

/// The token form's post.
async fn post_token(
    app: &axum::Router,
    name: &str,
    token: &str,
) -> (StatusCode, HeaderMap, String) {
    send(
        app,
        "POST",
        "/sign-in/token",
        Some(form(&[("name", name), ("token", token)])),
        None,
    )
    .await
}

fn location(headers: &HeaderMap) -> &str {
    headers.get(header::LOCATION).unwrap().to_str().unwrap()
}

/// **A server configured as before issues no sign-in token and serves no
/// route for one** (Spec 2.13): the host's command refuses before any
/// record, the token's post is no route, and the sign-in page carries no
/// token pane; with `token` named, the page carries it.
#[tokio::test]
async fn a_server_configured_as_before_has_no_sign_in_token() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;

    let answer = host::sign_in_token(s, &cfg(PASSKEY), &ada, None, Some("lab")).await;
    assert!(!answer.ok, "{}", answer.value);
    let error = answer.value["error"].as_str().unwrap();
    assert!(
        error.contains("does not admit the sign-in token"),
        "{error}"
    );
    assert_eq!(rows(s, "SELECT count(*) FROM sign_in_token").await, 0);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'person sign-in-token'"
        )
        .await,
        0,
        "refused before any record"
    );

    let before = app(s, PASSKEY);
    let (status, _, _) = post_token(&before, "ada", &"0".repeat(64)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no route for the token");
    let (status, _, page) = send(&before, "GET", "/sign-in", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !page.contains("/sign-in/token") && !page.contains("sign-in token"),
        "{page}"
    );
    assert!(
        page.contains("Give your name, then answer your passkey.</p>"),
        "{page}"
    );

    let (status, _, page) = send(&app(s, BOTH), "GET", "/sign-in", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(r#"action="/sign-in/token""#), "{page}");
    assert!(
        page.contains(r#"id="sign-in""#),
        "the passkey's pane stands beside it: {page}"
    );
    crate::surfaces::assert_framed(&page);

    let (status, _, page) = send(
        &app(s, &[SignInMethod::Token]),
        "GET",
        "/sign-in",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(r#"action="/sign-in/token""#), "{page}");
    assert!(
        !page.contains(r#"id="sign-in""#) && !page.contains("passkeys.js"),
        "no passkey's pane where the config admits the token alone: {page}"
    );
}

/// **The host issues a sign-in token for an enabled person**, ten minutes by
/// default and never past an hour, kept as its digest, the person's one live
/// token, audited as the host's; a disabled or unknown person is refused.
#[tokio::test]
async fn the_host_issues_a_short_lived_token_kept_as_its_digest() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;

    let answer = host::sign_in_token(s, &cfg(BOTH), "ada", None, Some("lab")).await;
    assert!(answer.ok, "{}", answer.value);
    assert_eq!(answer.value["person"], ada.as_str());
    let first = answer.value["token"].as_str().unwrap().to_owned();
    assert_eq!(first.len(), 64);
    let lived: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM expires_at - issued_at)::float8 FROM sign_in_token \
         WHERE token_digest = $1",
    )
    .bind(identity::digest(&first))
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert!(
        (599.0..=601.0).contains(&lived),
        "ten minutes by default: {lived}"
    );
    assert_eq!(
        rows(
            s,
            &format!("SELECT count(*) FROM sign_in_token WHERE token_digest = '{first}'")
        )
        .await,
        0,
        "the token is not stored in the clear"
    );
    let audited: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE answers IS NULL), count(*) FILTER (WHERE outcome = 'ok') \
         FROM audit WHERE principal = 'host' AND action = 'person sign-in-token' \
         AND target_kind = 'person' AND target_id = $1",
    )
    .bind(&ada)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(audited, (1, 1));

    let second = host::sign_in_token(s, &cfg(BOTH), &ada, Some(60), Some("lab")).await;
    assert!(second.ok, "an hour is the longest: {}", second.value);
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM sign_in_token WHERE token_digest = $1")
            .bind(identity::digest(&first))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("superseded"));
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM sign_in_token WHERE ended_at IS NULL"
        )
        .await,
        1
    );

    let records = rows(s, "SELECT count(*) FROM audit").await;
    for minutes in [0, 61] {
        let answer = host::sign_in_token(s, &cfg(BOTH), &ada, Some(minutes), Some("lab")).await;
        assert!(!answer.ok, "{minutes}: {}", answer.value);
    }
    let answer = host::sign_in_token(s, &cfg(BOTH), "nobody", None, Some("lab")).await;
    assert!(!answer.ok, "{}", answer.value);
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        records,
        "refused before any record"
    );

    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&ada)
        .execute(&s.pool)
        .await
        .unwrap();
    let answer = host::sign_in_token(s, &cfg(BOTH), &ada, None, Some("lab")).await;
    assert!(!answer.ok, "{}", answer.value);
    assert!(answer.value["error"].as_str().unwrap().contains("disabled"));
}

/// **A token signs its person in once** (Spec 2.8): the name in any case,
/// the browser sent to `/agents` with the cookie, Ada holding no admin
/// grant, the session naming its
/// method and no passkey, the opening audited by `sign-in token` on the
/// person with its outcome, the token ended `redeemed`; the same token again
/// gets the one answer and no record.
#[tokio::test]
async fn a_token_signs_its_person_in_once() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "Ada").await;
    let token = token_for(s, &ada).await;

    let (status, headers, body) = post_token(&app, " ADA ", &token).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(location(&headers), "/agents");
    let session = bearer(&headers);
    let row: (String, Option<String>, String) = sqlx::query_as(
        "SELECT person_id, passkey_id, method FROM session WHERE bearer_digest = $1",
    )
    .bind(gate::digest(&session))
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(row, (ada.clone(), None, "sign-in token".to_owned()));
    let audited: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE answers IS NULL), count(*) FILTER (WHERE outcome = 'ok') \
         FROM audit WHERE principal = 'person' AND person_id = $1 AND method = 'sign-in token' \
         AND target_kind = 'person' AND target_id = $1 AND action = 'session open'",
    )
    .bind(&ada)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(audited, (1, 1));
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM sign_in_token WHERE token_digest = $1")
            .bind(identity::digest(&token))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("redeemed"));

    for _ in 0..2 {
        let served = gate::at_use(s, &policy(), &session).await.unwrap().unwrap();
        assert_eq!(
            (served.person_id.as_str(), served.passkey_id),
            (ada.as_str(), None)
        );
    }
    let (status, _, page) = send(&app, "GET", "/record", None, Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Ada"), "{page}");

    let (status, _, body) = post_token(&app, "ada", &token).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body.contains(NO_TOKEN), "{body}");
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 1);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'session open'"
        )
        .await,
        2,
        "the second post wrote no record"
    );
}

/// **One answer refuses every token that cannot sign in**, unaudited:
/// another person's name, a value of no token's shape, a token no one was
/// issued, an expired token and a disabled person's.
#[tokio::test]
async fn a_token_that_cannot_sign_in_gets_one_answer_and_no_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    person(s, "bea").await;
    let token = token_for(s, &ada).await;

    let mut answers = Vec::new();
    for (name, value) in [
        ("bea", token.as_str()),
        ("ada", "not a token"),
        ("ada", &"ab".repeat(32)),
    ] {
        answers.push(post_token(&app, name, value).await);
    }
    sqlx::query(
        "UPDATE sign_in_token SET issued_at = now() - interval '20 minutes', \
         expires_at = now() - interval '10 minutes' WHERE person_id = $1",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    answers.push(post_token(&app, "ada", &token).await);
    let fresh_token = token_for(s, &ada).await;
    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&ada)
        .execute(&s.pool)
        .await
        .unwrap();
    answers.push(post_token(&app, "ada", &fresh_token).await);

    for (status, headers, body) in &answers {
        assert_eq!(*status, StatusCode::FORBIDDEN, "{body}");
        assert!(headers.get(header::SET_COOKIE).is_none());
        assert!(body.contains(NO_TOKEN), "{body}");
    }
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 0);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'session open'"
        )
        .await,
        0
    );
}

/// **Of two redemptions of one token at once, one opens a session**: the
/// opening's conditional update matches a token still live.
#[tokio::test]
async fn two_redemptions_at_once_open_one_session() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    let token = token_for(s, &ada).await;

    let (one, two) = tokio::join!(
        post_token(&app, "ada", &token),
        post_token(&app, "ada", &token)
    );
    let mut statuses = [one.0, two.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::SEE_OTHER, StatusCode::FORBIDDEN]);
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 1);
}

/// **A session a token opened has no passkey to lose** (Spec 2.8): a
/// passkey of its person's removed leaves it serving, it stands for a write,
/// and its person's disable ends it.
#[tokio::test]
async fn a_token_session_serves_and_ends_as_a_session_does() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    sqlx::query(
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('c-ada', $1, '{}')",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    let token = token_for(s, &ada).await;
    let (status, headers, body) = post_token(&app, "ada", &token).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let session = bearer(&headers);

    let served = gate::at_use(s, &policy(), &session).await.unwrap().unwrap();
    sqlx::query("DELETE FROM passkey WHERE person_id = $1")
        .bind(&ada)
        .execute(&s.pool)
        .await
        .unwrap();
    assert!(
        gate::at_use(s, &policy(), &session).await.unwrap().is_ok(),
        "a passkey's removal leaves a token's session standing"
    );
    let mut tx = s.identity_transaction().await.unwrap();
    assert!(
        identity::session_stands(&mut tx, served.session_id, &ada)
            .await
            .unwrap(),
        "a token's session stands for a write"
    );
    tx.rollback().await.unwrap();

    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&ada)
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        gate::at_use(s, &policy(), &session).await.unwrap(),
        Err(Some(Ended::PersonDisabled))
    );
}

/// **A disable revokes the person's sign-in token** (Spec 2.13), so one
/// printed before it opens nothing after an enable.
#[tokio::test]
async fn a_disable_revokes_the_sign_in_token() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let bea = person(s, "bea").await;
    let token = token_for(s, &bea).await;

    for write in ["disable", "enable"] {
        let v = version(s, &bea).await;
        let (status, _, answer) = send_as(
            &app,
            "POST",
            &format!("/admin/persons/{write}"),
            Some(form(&[("person", &bea), ("version", &v)])),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{write}: {answer}");
        if write == "disable" {
            let ended: Option<String> =
                sqlx::query_scalar("SELECT ended FROM sign_in_token WHERE token_digest = $1")
                    .bind(identity::digest(&token))
                    .fetch_one(&s.pool)
                    .await
                    .unwrap();
            assert_eq!(ended.as_deref(), Some("revoked"));
        }
    }
    let (status, _, body) = post_token(&app, "bea", &token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

/// **The store refuses a session or a sign-in token out of shape**, each
/// insert in a transaction of its own and rolled back: a passkey's method
/// naming no passkey, a token's naming one, a method no one knows; a token
/// past an hour, ended without a reason or for one no one knows, or not a
/// digest. A token of exactly an hour lands.
#[tokio::test]
async fn the_store_refuses_a_session_or_token_out_of_shape() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;
    let passkey: String = sqlx::query_scalar(
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('c-ada', $1, '{}') \
         RETURNING passkey_id",
    )
    .bind(&ada)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let digest = identity::digest("a token");

    let session =
        "INSERT INTO session (bearer_digest, person_id, passkey_id, method) VALUES ($1, $2, $3, ";
    for (method, with_passkey, lands) in [
        ("'passkey assertion')", true, true),
        ("'passkey assertion')", false, false),
        ("'sign-in token')", false, true),
        ("'sign-in token')", true, false),
        ("'password')", false, false),
    ] {
        let passkey = with_passkey.then_some(passkey.as_str());
        let statement = format!("{session}{method}");
        assert_eq!(
            landed(s, &statement, &digest, &ada, passkey).await,
            lands,
            "{method} {with_passkey}"
        );
    }
    for (statement, lands) in [
        (
            "INSERT INTO sign_in_token (token_digest, person_id, expires_at) \
             VALUES ($1, $2, now() + interval '1 hour')",
            true,
        ),
        (
            "INSERT INTO sign_in_token (token_digest, person_id, expires_at) \
             VALUES ($1, $2, now() + interval '61 minutes')",
            false,
        ),
        (
            "INSERT INTO sign_in_token (token_digest, person_id, expires_at, ended_at) \
             VALUES ($1, $2, now() + interval '1 minute', now())",
            false,
        ),
        (
            "INSERT INTO sign_in_token (token_digest, person_id, expires_at, ended_at, ended) \
             VALUES ($1, $2, now() + interval '1 minute', now(), 'used')",
            false,
        ),
        (
            "INSERT INTO sign_in_token (token_digest, person_id, expires_at) \
             VALUES (upper($1), $2, now() + interval '1 minute')",
            false,
        ),
    ] {
        assert_eq!(
            landed(s, statement, &digest, &ada, None).await,
            lands,
            "{statement}"
        );
    }
}

/// Whether `statement` lands, binding the digest, the person and, where it
/// takes a third, the passkey; in a transaction of its own, rolled back.
async fn landed(
    s: &Store,
    statement: &str,
    digest: &str,
    person: &str,
    passkey: Option<&str>,
) -> bool {
    let mut tx = s.pool.begin().await.unwrap();
    let mut query = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
        .bind(digest)
        .bind(person);
    if statement.contains("$3") {
        query = query.bind(passkey);
    }
    let landed = query.execute(&mut *tx).await.is_ok();
    tx.rollback().await.ok();
    landed
}

/// **`GET /` sends a browser on** (Spec 2.8; the operator's words of
/// 2026-11-27): to sign-in with no cookie or one naming no session; with a
/// live session to the Agents list, `/agents`, admin or not. **A token's
/// sign-in lands at the same page** (the Planner's ruling of 2026-11-25).
///
/// Perturbations: send an admin's session to `/pair` again, and Ada fails;
/// send every session to The Record, and both fail.
#[tokio::test]
async fn the_root_sends_a_browser_on() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    for session in [None, Some("no-such-session")] {
        let (status, headers, _) = send(&app, "GET", "/", None, session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{session:?}");
        assert_eq!(location(&headers), "/sign-in", "{session:?}");
    }
    let ada = person(s, "ada").await;
    let granted = host::grant_add(s, &ada, "admin", None, None).await;
    assert!(granted.ok, "{}", granted.value);
    let bea = person(s, "bea").await;
    for (name, id, page) in [("bea", &bea, "/agents"), ("ada", &ada, "/agents")] {
        let token = token_for(s, id).await;
        let (status, headers, body) = post_token(&app, name, &token).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{name}: {body}");
        assert_eq!(location(&headers), page, "{name}: the sign-in lands");
        let (status, headers, _) = send(&app, "GET", "/", None, Some(&bearer(&headers))).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{name}");
        assert_eq!(location(&headers), page, "{name}: the root");
    }
}

/// **A person issued a sign-in token takes an enrollment token from the host
/// alone** (Spec 2.13): issuing the sign-in token revokes the enrollment
/// token an admin issued before, and an admin's is refused after, so no
/// admin enrolls their own authenticator onto a person who signs in by
/// token; the host's `person token` still issues one.
#[tokio::test]
async fn a_person_issued_a_sign_in_token_takes_an_enrollment_token_from_the_host_alone() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let bea = person(s, "bea").await;

    let (status, _, shown) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &bea)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let enrollment = token_in(&shown);
    token_for(s, &bea).await;
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM enrollment_token WHERE token_digest = $1")
            .bind(identity::digest(&enrollment))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("revoked"));
    let (status, _, answer) = send_json(
        &app,
        "POST",
        "/enroll/options",
        Some(serde_json::json!({ "token": enrollment })),
    )
    .await;
    assert_ne!(
        status,
        StatusCode::OK,
        "the admin's earlier token enrolls nothing: {answer}"
    );

    let (status, _, answer) = send_as(
        &app,
        "POST",
        "/admin/persons/token",
        Some(form(&[("person", &bea)])),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert!(answer.contains("from the host alone"), "{answer}");
    assert_eq!(
        rows(
            s,
            &format!("SELECT count(*) FROM enrollment_token WHERE person_id = '{bea}' AND ended_at IS NULL")
        )
        .await,
        0
    );

    let host = host::token(s, &cfg(BOTH), &bea, None, Some("lab")).await;
    assert!(host.ok, "the host still issues one: {}", host.value);
}

/// **The host reset revokes a live sign-in token** (Spec 2.13), so none
/// printed before it signs in after, and ends the session a token already
/// opened, which no cleared passkey would end.
#[tokio::test]
async fn the_host_reset_revokes_a_sign_in_token_and_ends_its_session() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    let first = token_for(s, &ada).await;
    let (status, headers, body) = post_token(&app, "ada", &first).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let session = bearer(&headers);
    let second = token_for(s, &ada).await;

    let reset = host::reset(s, &cfg(BOTH), &ada, None, Some("lab")).await;
    assert!(reset.ok, "{}", reset.value);
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM sign_in_token WHERE token_digest = $1")
            .bind(identity::digest(&second))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("reset"));
    let (status, _, body) = post_token(&app, "ada", &second).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(reset.value["sessions_ended"], 1, "{}", reset.value);
    assert_eq!(
        gate::at_use(s, &policy(), &session).await.unwrap(),
        Err(Some(Ended::Closed)),
        "a session a token opened ends at the reset"
    );
}

/// A session of `person` a token opened, by its bearer.
async fn token_session(app: &axum::Router, s: &Store, person: &str, name: &str) -> String {
    let token = token_for(s, person).await;
    let (status, headers, body) = post_token(app, name, &token).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    bearer(&headers)
}

/// A session of `person` a passkey of theirs opened, as the rows it leaves,
/// by its bearer.
async fn passkey_session(s: &Store, person: &str) -> String {
    let bearer = identity::hex(&identity::bearer());
    sqlx::query(
        "WITH k AS (INSERT INTO passkey (credential_id, person_id, credential) \
           VALUES ('c-' || $1, $1, '{}') RETURNING passkey_id) \
         INSERT INTO session (bearer_digest, person_id, passkey_id, method) \
         SELECT $2, $1, passkey_id, 'passkey assertion' FROM k",
    )
    .bind(person)
    .bind(gate::digest(&bearer))
    .execute(&s.pool)
    .await
    .unwrap();
    bearer
}

/// The admin's write `write` to `person`, landed.
async fn admin_write(app: &axum::Router, s: &Store, write: &str, person: &str, session: &str) {
    let v = version(s, person).await;
    let uri = format!("/admin/persons/{write}");
    let body = form(&[("person", person), ("version", &v)]);
    let (status, _, answer) = send_as(app, "POST", &uri, Some(body), session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{write}: {answer}");
}

/// **A disable ends the person's open sessions in its own write** (Spec
/// 2.8), whichever way each was opened, so neither serves after an enable.
/// The admin's own session stands.
#[tokio::test]
async fn a_session_open_at_a_disable_serves_no_more_after_an_enable() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let bea = person(s, "bea").await;
    let held = [
        token_session(&app, s, &bea, "bea").await,
        passkey_session(s, &bea).await,
    ];
    for bearer in &held {
        assert!(gate::at_use(s, &policy(), bearer).await.unwrap().is_ok());
    }
    let open = "SELECT count(*) FROM session WHERE closed_at IS NULL";
    assert_eq!(rows(s, open).await, 3);

    admin_write(&app, s, "disable", &bea, &session).await;
    assert_eq!(rows(s, open).await, 1, "the disable ended both itself");
    admin_write(&app, s, "enable", &bea, &session).await;
    for bearer in &held {
        assert_eq!(
            gate::at_use(s, &policy(), bearer).await.unwrap(),
            Err(Some(Ended::Closed))
        );
    }
    assert!(gate::at_use(s, &policy(), &session).await.unwrap().is_ok());
}

/// **An enable begins the person with no session**: a row still open from a
/// disable that closed none is ended with it.
#[tokio::test]
async fn an_enable_begins_the_person_with_no_session() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let (_, session) = admin(&app, s, &mut authenticator(), "ada").await;
    let bea = person(s, "bea").await;
    let held = token_session(&app, s, &bea, "bea").await;
    sqlx::query("UPDATE person SET enabled = false, version = version + 1 WHERE person_id = $1")
        .bind(&bea)
        .execute(&s.pool)
        .await
        .unwrap();

    admin_write(&app, s, "enable", &bea, &session).await;
    assert_eq!(
        gate::at_use(s, &policy(), &held).await.unwrap(),
        Err(Some(Ended::Closed))
    );
}

/// **The host ends every open session of one person** (Spec 2.8), whichever
/// way each was opened, and answers how many; another person's stands, and
/// the person signs in again at once, their passkey untouched.
#[tokio::test]
async fn the_host_ends_every_open_session_of_one_person() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    let bea = person(s, "bea").await;
    let held = [
        token_session(&app, s, &ada, "ada").await,
        passkey_session(s, &ada).await,
    ];
    let beas = token_session(&app, s, &bea, "bea").await;

    for (spec, ended) in [("ada", 2), (ada.as_str(), 0)] {
        let answer = host::end_sessions(s, spec, Some("lab")).await;
        assert!(answer.ok, "{}", answer.value);
        assert_eq!(answer.value["sessions_ended"], ended, "{}", answer.value);
    }
    for bearer in &held {
        assert_eq!(
            gate::at_use(s, &policy(), bearer).await.unwrap(),
            Err(Some(Ended::Closed))
        );
    }
    assert!(gate::at_use(s, &policy(), &beas).await.unwrap().is_ok());
    assert_eq!(rows(s, "SELECT count(*) FROM passkey").await, 1);
    let again = token_session(&app, s, &ada, "ada").await;
    assert!(gate::at_use(s, &policy(), &again).await.unwrap().is_ok());

    let nobody = host::end_sessions(s, "cyd", Some("lab")).await;
    assert!(!nobody.ok, "{}", nobody.value);
}

/// **An opening that has begun is waited for and its session ended too**: it
/// holds the person's row until its session lands, so the host's end of that
/// person's sessions waits for it and closes a session younger than its own
/// transaction.
#[tokio::test]
async fn an_opening_that_has_begun_is_ended_with_the_rest() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;
    let mut opening = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM person WHERE person_id = $1 FOR SHARE")
        .bind(&ada)
        .execute(&mut *opening)
        .await
        .unwrap();

    let (store, spec) = (s.clone(), ada.clone());
    let ending =
        tokio::spawn(async move { host::end_sessions(&store, &spec, Some("lab")).await.value });
    let waiting = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                   AND wait_event_type = 'Lock' AND query LIKE '%FOR NO KEY UPDATE%'";
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while rows(s, waiting).await == 0 {
        assert!(
            !ending.is_finished(),
            "the end did not wait for the opening"
        );
        assert!(tokio::time::Instant::now() < deadline, "no wait was seen");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    sqlx::query(
        "INSERT INTO session (bearer_digest, person_id, passkey_id, method, opened_at, last_used_at) \
         VALUES ($1, $2, NULL, 'sign-in token', clock_timestamp(), clock_timestamp())",
    )
    .bind(gate::digest("in flight"))
    .bind(&ada)
    .execute(&mut *opening)
    .await
    .unwrap();
    opening.commit().await.unwrap();

    let answer = ending.await.unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["sessions_ended"], 1, "{answer}");
}

/// **The opening checks for itself what the lookup found** (Spec 2.8), since
/// a disable, a rename or the token's end may land between the two: each
/// opens no session and leaves the token as it was.
#[tokio::test]
async fn the_opening_refuses_what_changed_since_the_lookup() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;
    let bea = person(s, "bea").await;
    let digest = identity::digest(&token_for(s, &ada).await);
    let principal = Principal::Person {
        person_id: &ada,
        method: PersonMethod::SignInToken,
    };
    let first = s
        .audit_first(principal, Target::Person(&ada), "session open")
        .await
        .unwrap();
    let refused = async |name: &str, person: &str, why: &str| {
        let opened = gate::open_by_sign_in_token(s, &digest, name, person, &first).await;
        assert_eq!(opened.unwrap(), None, "{why}");
        assert_eq!(rows(s, "SELECT count(*) FROM session").await, 0, "{why}");
        let live = "SELECT count(*) FROM sign_in_token WHERE ended_at IS NULL";
        assert_eq!(rows(s, live).await, 1, "{why}");
    };
    refused("bea", &ada, "the name is no longer the person's").await;
    refused("ada", &bea, "the token is another person's").await;

    let change = async |sql: &'static str| {
        let done = sqlx::query(sql).bind(&ada).execute(&s.pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1);
    };
    change("UPDATE person SET enabled = false WHERE person_id = $1").await;
    refused("ada", &ada, "the person was disabled").await;
    change("UPDATE person SET enabled = true WHERE person_id = $1").await;
    change(
        "UPDATE sign_in_token SET issued_at = now() - interval '20 minutes', \
         expires_at = now() - interval '10 minutes' WHERE person_id = $1",
    )
    .await;
    refused("ada", &ada, "the token expired").await;
    change(
        "UPDATE sign_in_token SET issued_at = now(), \
         expires_at = now() + interval '10 minutes' WHERE person_id = $1",
    )
    .await;
    let opened = gate::open_by_sign_in_token(s, &digest, "ada", &ada, &first).await;
    assert!(
        opened.unwrap().is_some(),
        "and one that still redeems opens"
    );
}

/// **A name no person can hold gets the one answer** on both ways in: one
/// past the bound, however it unfolds, and one holding a NUL, which the
/// store would refuse as a fault. **A body longer than any name needs is
/// refused unread.** A name at the bound signs in.
#[tokio::test]
async fn a_name_no_person_can_hold_gets_the_one_answer() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let longest = "\u{e9}".repeat(identity::NAME_BOUND / 2);
    let ada = person(s, &longest).await;
    let token = token_for(s, &ada).await;
    let past = format!("{longest}x");
    let most = "a".repeat(8 * 1024);
    for (name, by_token, by_passkey) in [
        ("cyd", StatusCode::FORBIDDEN, StatusCode::FORBIDDEN),
        (&past, StatusCode::FORBIDDEN, StatusCode::FORBIDDEN),
        ("a\0da", StatusCode::FORBIDDEN, StatusCode::FORBIDDEN),
        (
            &most,
            StatusCode::PAYLOAD_TOO_LARGE,
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let (status, _, body) = post_token(&app, name, &token).await;
        assert_eq!(status, by_token, "{body}");
        assert_eq!(body.contains(NO_TOKEN), by_token == StatusCode::FORBIDDEN);
        let ask = serde_json::json!({ "name": name });
        let (status, _, body) = send_json(&app, "POST", "/sign-in/options", Some(ask)).await;
        assert_eq!(status, by_passkey, "{body}");
    }
    assert_eq!(identity::asked_name_key(&past), None);
    let (status, _, body) = post_token(&app, &longest, &token).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **A second sign-in is a session of its own**: each serves as its person,
/// and signing out ends the one it names and no other.
#[tokio::test]
async fn a_second_sign_in_is_a_session_of_its_own() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, BOTH);
    let ada = person(s, "ada").await;
    let first = token_session(&app, s, &ada, "ada").await;
    let token = token_for(s, &ada).await;
    let body = form(&[("name", "ada"), ("token", &token)]);
    let (status, headers, page) =
        send(&app, "POST", "/sign-in/token", Some(body), Some(&first)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let second = bearer(&headers);
    assert_ne!(first, second);

    let (status, _, _) = send(&app, "POST", "/sign-out", None, Some(&second)).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(
        gate::at_use(s, &policy(), &second).await.unwrap(),
        Err(Some(Ended::Closed))
    );
    assert!(gate::at_use(s, &policy(), &first).await.unwrap().is_ok());
}

/// **No sign-in, for development** (the operator's ruling of 2026-11-21):
/// with a standing person named, a use is served as that person through one
/// standing session, opened by the host's issue and its redemption and
/// audited as each; a session that ended is replaced at the next use; a name
/// no enabled person holds serves no one; and a config naming none has no
/// standing person.
#[tokio::test]
async fn a_standing_person_is_served_with_no_sign_in() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let ada = person(s, "ada").await;
    let mut config = cfg(&[SignInMethod::Token]);
    assert!(gate::Standing::from_config(&config).is_none());
    config.no_sign_in_as = Some("ada".into());
    let standing = gate::Standing::from_config(&config).expect("a standing person is named");
    assert_eq!(standing.name(), "ada");

    let first = standing
        .session(s, &policy(), true)
        .await
        .unwrap()
        .expect("served as ada");
    assert_eq!(first.person_id, ada);
    assert_eq!(first.name, "ada");
    assert_eq!(first.passkey_id, None);
    let again = standing
        .session(s, &policy(), false)
        .await
        .unwrap()
        .expect("served again");
    assert_eq!(again.session_id, first.session_id, "one standing session");
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 1);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM session WHERE method = 'sign-in token' AND passkey_id IS NULL"
        )
        .await,
        1
    );
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM sign_in_token WHERE ended = 'redeemed'"
        )
        .await,
        1,
        "the token the server issued itself is spent"
    );
    assert!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'person sign-in-token'"
        )
        .await
            >= 1,
        "the issue is audited as the host's"
    );
    assert!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'session open'"
        )
        .await
            >= 1,
        "the opening is audited"
    );

    sqlx::query("UPDATE session SET closed_at = now() WHERE session_id = $1")
        .bind(first.session_id)
        .execute(&s.pool)
        .await
        .unwrap();
    let next = standing
        .session(s, &policy(), true)
        .await
        .unwrap()
        .expect("a fresh session where the held one ended");
    assert_ne!(next.session_id, first.session_id);
    assert_eq!(next.person_id, ada);
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 2);

    config.no_sign_in_as = Some("nobody".into());
    let nobody = gate::Standing::from_config(&config).unwrap();
    assert_eq!(nobody.session(s, &policy(), true).await.unwrap(), None);
    assert_eq!(rows(s, "SELECT count(*) FROM session").await, 2);
}

/// **While `no_sign_in_as` stands, the bar and the sign-in page say that sign-in is
/// off**, and no Sign out is offered (#669).
/// Perturbation: drop `guard`'s mark of the standing person, and the bar offers Sign out
/// and neither page says that sign-in is off.
#[tokio::test]
async fn with_sign_in_off_no_sign_out_is_offered() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    person(s, "ada").await;
    let mut config = cfg(&[SignInMethod::Token]);
    config.no_sign_in_as = Some("ada".into());
    let policy = gate::Policy {
        standing: gate::Policy::from_config(&config).standing,
        steps: Default::default(),
        ..policy()
    };
    let app = gate::guard(
        crate::surfaces::routes(policy.clone())
            .merge(crate::surfaces::script_policy(
                crate::surfaces::sign_in::routes(
                    policy.clone(),
                    Some(passkeys()),
                    &[SignInMethod::Token],
                ),
            ))
            .with_state(s.clone()),
        policy,
    );

    let (status, _, page) = send(&app, "GET", "/record", None, None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(r#"<span class="who">ada</span>"#),
        "the standing person is served: {page}"
    );
    let (status, _, sign_in) = send(&app, "GET", "/sign-in", None, None).await;
    assert_eq!(status, StatusCode::OK, "{sign_in}");
    let offered = page.contains(r#"action="/sign-out""#);
    let bar = page.to_lowercase().contains("sign-in is off");
    let said = sign_in.to_lowercase().contains("sign-in is off");
    assert!(
        !offered && bar && said,
        "Sign out offered: {offered}; the bar says sign-in is off: {bar}; the page: {said}"
    );
}
