//! **The host's identity commands** (`src/host.rs`), each against a
//! database of its own, since the last-admin rule is store-wide and would
//! read another test's admins. No test name, token or digest is a real
//! person's.

use crate::config::ServerConfig;
use crate::host;
use crate::link::verbs::Answer;
use crate::store::Store;
use crate::store::audit::FAIL_FIRST_RECORD;
use crate::store::identity::digest;
use crate::store::read::tests::fresh_store;
use serde_json::Value;
use std::sync::Arc;

fn cfg() -> ServerConfig {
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
        sign_in: vec![crate::config::SignInMethod::Passkey],
    }
}

const LAB: Option<&str> = Some("lab");

fn ok(answer: &Answer) -> &Value {
    assert!(answer.ok, "{}", answer.value);
    &answer.value
}

fn refused<'a>(answer: &'a Answer, why: &str) -> &'a str {
    assert!(!answer.ok, "{}", answer.value);
    let error = answer.value["error"].as_str().unwrap();
    assert!(error.contains(why), "{error}");
    error
}

/// The first record an answer names, as (target kind, target id, action),
/// with the outcome naming it.
async fn audited(s: &Store, answer: &Value) -> ((String, Option<String>, String), String) {
    let first = answer["audit"]
        .as_str()
        .expect("the answer names its record");
    let record: (String, Option<String>, String) = sqlx::query_as(
        "SELECT target_kind, target_id, action FROM audit \
         WHERE audit_id = $1 AND principal = 'host' AND claimed_author = 'lab' AND answers IS NULL",
    )
    .bind(first)
    .fetch_one(&s.pool)
    .await
    .expect("the first record stands, the host's");
    let outcome: String = sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
        .bind(first)
        .fetch_one(&s.pool)
        .await
        .expect("an outcome names it");
    (record, outcome)
}

fn on(kind: &str, id: &str, action: &str) -> ((String, Option<String>, String), String) {
    ((kind.into(), Some(id.into()), action.into()), "ok".into())
}

/// An agent row of the register to grant a role on.
async fn agent(s: &Store) -> String {
    let mut conn = s.pool.acquire().await.unwrap();
    let id = Store::mint_agent_id_on(&mut conn).await.unwrap();
    let fp = |seed: &[u8]| crate::link::authority::fingerprint(seed);
    Store::register_agent_on(
        &mut conn,
        &id,
        "box",
        "karl",
        LAB,
        &fp(b"gate"),
        &fp(b"admin"),
        &fp(b"authority"),
        None,
    )
    .await
    .unwrap();
    id.as_str().to_owned()
}

async fn count(s: &Store, sql: &'static str, bind: &str) -> i64 {
    sqlx::query_scalar(sql)
        .bind(bind)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **Every host identity command is audited as the host's**: bootstrap,
/// token, reset and end-sessions on the person, grant add and remove on the grant, role
/// set on the role, each with its first record and an outcome naming it.
#[tokio::test]
async fn every_host_identity_command_is_audited() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let ada = ok(&a)["person"].as_str().unwrap().to_owned();
    assert_eq!(
        audited(s, &a.value).await,
        on("person", &ada, "person bootstrap")
    );
    let b = host::bootstrap(s, &cfg(), "bea", None, LAB).await;
    ok(&b);

    let t = host::token(s, &cfg(), "ada", None, LAB).await;
    assert_eq!(audited(s, ok(&t)).await, on("person", &ada, "person token"));
    let r = host::reset(s, &cfg(), &ada, None, LAB).await;
    assert_eq!(audited(s, ok(&r)).await, on("person", &ada, "person reset"));

    let e = host::end_sessions(s, "ada", LAB).await;
    assert_eq!(
        audited(s, ok(&e)).await,
        on("person", &ada, "person end-sessions")
    );

    let agent = agent(s).await;
    let g = host::grant_add(s, "ada", "observer", Some(&agent), LAB).await;
    let grant = ok(&g)["grant"].as_str().unwrap().to_owned();
    assert_eq!(audited(s, &g.value).await, on("grant", &grant, "grant add"));
    let admin_grant = a.value["grant"].as_str().unwrap();
    let rm = host::grant_remove(s, "ada", "admin", None, LAB).await;
    assert_eq!(
        audited(s, ok(&rm)).await,
        on("grant", admin_grant, "grant remove")
    );

    let role = host::role_set(s, "operator", &["show".into(), "turn".into()], LAB).await;
    assert_eq!(
        audited(s, ok(&role)).await,
        on("role", "operator", "role set")
    );
}

/// **A refused first record leaves the store as it was**: with the record
/// refused, each command answers why and writes nothing: no person, no
/// token, no passkey cleared, no session ended, no grant written or revoked, no verb changed.
#[tokio::test]
async fn a_refused_first_record_leaves_the_identity_rows_as_they_were() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let refuse = || FAIL_FIRST_RECORD.with(|f| f.set(true));
    let unaudited = |answer: &Answer| refused(answer, "first record could not be written").len();

    refuse();
    unaudited(&host::bootstrap(s, &cfg(), "ada", None, LAB).await);
    assert!(s.person("ada").await.unwrap().is_none(), "no person");

    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let ada = ok(&a)["person"].as_str().unwrap().to_owned();
    host::bootstrap(s, &cfg(), "bea", None, LAB).await;
    sqlx::query(
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('cred-1', $1, '{}')",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    let tokens = "SELECT count(*) FROM enrollment_token WHERE person_id = $1";
    let before = count(s, tokens, &ada).await;

    refuse();
    unaudited(&host::reset(s, &cfg(), &ada, None, LAB).await);
    assert_eq!(
        count(s, "SELECT count(*) FROM passkey WHERE person_id = $1", &ada).await,
        1,
        "no passkey cleared"
    );
    assert_eq!(count(s, tokens, &ada).await, before, "no token issued");

    sqlx::query(
        "INSERT INTO session (bearer_digest, person_id, passkey_id, method) \
         VALUES (repeat('a', 64), $1, NULL, 'sign-in token')",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    refuse();
    unaudited(&host::end_sessions(s, &ada, LAB).await);
    let open = "SELECT count(*) FROM session WHERE person_id = $1 AND closed_at IS NULL";
    assert_eq!(count(s, open, &ada).await, 1, "no session ended");

    let bea = s.person("bea").await.unwrap().unwrap().person_id;
    refuse();
    unaudited(&host::token(s, &cfg(), &bea, None, LAB).await);
    assert_eq!(count(s, tokens, &bea).await, 1, "no token issued");

    let agent = agent(s).await;
    refuse();
    unaudited(&host::grant_add(s, &ada, "observer", Some(&agent), LAB).await);
    assert!(
        s.live_grant(&ada, "observer", Some(&agent))
            .await
            .unwrap()
            .is_none(),
        "no grant"
    );

    refuse();
    unaudited(&host::grant_remove(s, &ada, "admin", None, LAB).await);
    assert!(
        s.live_grant(&ada, "admin", None).await.unwrap().is_some(),
        "no grant revoked"
    );

    refuse();
    unaudited(&host::role_set(s, "observer", &["turn".into()], LAB).await);
    assert_eq!(
        s.role("observer").await.unwrap().unwrap().verbs,
        vec!["show", "read-loop", "read-prompt", "list-save-points"],
        "no verb changed"
    );
}

/// **Names differing only by case, width or composition are one name**: a
/// second person under any such variant is refused, by name.
#[tokio::test]
async fn names_differing_by_case_width_or_composition_are_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    ok(&host::bootstrap(s, &cfg(), "Ada", None, LAB).await);
    ok(&host::bootstrap(s, &cfg(), "Ren\u{E9}e", None, LAB).await);
    for variant in [
        "ADA",
        "\u{FF21}\u{FF44}\u{FF41}",
        " ada ",
        "Rene\u{301}e",
        "REN\u{C9}E",
    ] {
        let answer = host::bootstrap(s, &cfg(), variant, None, LAB).await;
        refused(&answer, "canonical form");
    }
    assert_eq!(
        count(s, "SELECT count(*) FROM person WHERE $1 = $1", "").await,
        2,
        "two persons and no variant"
    );
}

/// **The host issues a disabled person nothing** (Spec 2.13): `person token`,
/// `person sign-in-token` and `person reset` each refuse, and the reset
/// clears no passkey and issues no token.
///
/// Perturbation (measured 2026-12-31): reset without reading whether the
/// person is enabled, and it answers a token.
#[tokio::test]
async fn a_disabled_person_is_issued_nothing_by_the_host() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let ada = ok(&a)["person"].as_str().unwrap().to_owned();
    for sql in [
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('cred-1', $1, '{}')",
        "UPDATE enrollment_token SET ended_at = now(), ended = 'revoked' WHERE person_id = $1",
        "UPDATE person SET enabled = false, version = version + 1 WHERE person_id = $1",
    ] {
        sqlx::query(sql).bind(&ada).execute(&s.pool).await.unwrap();
    }
    let mut by_token = cfg();
    by_token.sign_in = vec![crate::config::SignInMethod::Token];
    for answer in [
        host::token(s, &cfg(), &ada, None, LAB).await,
        host::sign_in_token(s, &by_token, &ada, None, LAB).await,
        host::reset(s, &cfg(), &ada, None, LAB).await,
    ] {
        refused(&answer, "a disabled person is issued nothing");
    }
    let (passkeys, tokens): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM passkey WHERE person_id = $1), \
         (SELECT count(*) FROM enrollment_token WHERE person_id = $1 AND ended_at IS NULL)",
    )
    .bind(&ada)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!((passkeys, tokens), (1, 0));
}

/// **A token is never issued for a person holding a passkey**, until the
/// host reset clears them; and never for longer than seven days.
#[tokio::test]
async fn a_token_is_issued_only_for_a_person_holding_no_passkey_and_at_most_seven_days() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let ada = ok(&a)["person"].as_str().unwrap().to_owned();
    sqlx::query(
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('cred-1', $1, '{}')",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    refused(
        &host::token(s, &cfg(), &ada, None, LAB).await,
        "holds a passkey",
    );
    let r = host::reset(s, &cfg(), &ada, None, LAB).await;
    assert_eq!(ok(&r)["passkeys_cleared"], 1);
    ok(&host::token(s, &cfg(), &ada, None, LAB).await);

    refused(
        &host::token(s, &cfg(), &ada, Some(169), LAB).await,
        "seven days",
    );
    let mut tx = s.pool.begin().await.unwrap();
    let past = sqlx::query(
        "INSERT INTO enrollment_token (token_digest, person_id, expires_at) \
         VALUES (repeat('b', 64), $1, now() + interval '8 days')",
    )
    .bind(&ada)
    .execute(&mut *tx)
    .await;
    tx.rollback().await.unwrap();
    assert!(
        past.unwrap_err()
            .to_string()
            .contains("enrollment_token_lives_at_most_seven_days"),
        "the store refuses a token past seven days"
    );
}

/// **A token is kept only as its digest**, printed once in the answer: its
/// digest stands in the token table, and its value in no column of that
/// table or of the audit. A newer token ends the person's earlier one.
#[tokio::test]
async fn a_token_is_kept_only_as_its_digest() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let token = ok(&a)["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 64, "32 bytes, in hex");
    assert_eq!(
        count(
            s,
            "SELECT count(*) FROM enrollment_token WHERE token_digest = $1",
            &digest(&token)
        )
        .await,
        1
    );
    for table in [
        "SELECT count(*) FROM enrollment_token t WHERE to_jsonb(t)::text LIKE '%' || $1 || '%'",
        "SELECT count(*) FROM audit a WHERE to_jsonb(a)::text LIKE '%' || $1 || '%'",
    ] {
        assert_eq!(
            count(s, table, &token).await,
            0,
            "the value is stored nowhere"
        );
    }
    let person = a.value["person"].as_str().unwrap();
    ok(&host::token(s, &cfg(), person, None, LAB).await);
    assert_eq!(
        count(
            s,
            "SELECT count(*) FROM enrollment_token WHERE person_id = $1 AND ended_at IS NULL",
            person
        )
        .await,
        1,
        "one live token, the newest"
    );
}

/// **The last enabled admin's grant is never revoked**, by the host either.
#[tokio::test]
async fn the_last_enabled_admins_grant_is_never_revoked() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    ok(&host::bootstrap(s, &cfg(), "ada", None, LAB).await);
    refused(
        &host::grant_remove(s, "ada", "admin", None, LAB).await,
        "last enabled admin",
    );
    let ada = s.person("ada").await.unwrap().unwrap().person_id;
    assert!(s.live_grant(&ada, "admin", None).await.unwrap().is_some());
}

/// **Two removals of the last two admins leave one** (the identity
/// exclusion): the first held between its count and its revocation, the
/// second asked meanwhile; under the exclusion the second waits, counts
/// after the first has committed, and is refused.
#[tokio::test]
async fn two_removals_of_the_last_two_admins_leave_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = fresh.store.clone();
    ok(&host::bootstrap(&s, &cfg(), "ada", None, LAB).await);
    ok(&host::bootstrap(&s, &cfg(), "bea", None, LAB).await);
    let ada = s.person("ada").await.unwrap().unwrap().person_id;
    let (held, _) = s.live_grant(&ada, "admin", None).await.unwrap().unwrap();
    let (locked, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    *host::REMOVE_HOLD.lock().unwrap() = Some((held, locked.clone(), release.clone()));

    let first = tokio::spawn({
        let s = s.clone();
        async move { host::grant_remove(&s, "ada", "admin", None, LAB).await }
    });
    locked.notified().await;
    let second = tokio::spawn({
        let s = s.clone();
        async move { host::grant_remove(&s, "bea", "admin", None, LAB).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    release.notify_one();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(
        [first.ok, second.ok].iter().filter(|done| **done).count(),
        1,
        "one removal lands: {} {}",
        first.value,
        second.value
    );
    assert_eq!(
        count(
            &s,
            "SELECT count(*) FROM role_grant WHERE role = 'admin' AND revoked_at IS NULL AND $1 = $1",
            ""
        )
        .await,
        1,
        "one admin remains"
    );
}

/// **A role's verbs are written within the vocabulary, and never admin's**:
/// the command refuses a verb outside it and the admin role, by name, and
/// the store refuses both on its own.
#[tokio::test]
async fn a_roles_verbs_stay_in_the_vocabulary_and_admins_are_never_written() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    refused(
        &host::role_set(s, "admin", &["show".into()], LAB).await,
        "admin is fixed",
    );
    refused(
        &host::role_set(s, "observer", &["fly".into()], LAB).await,
        "not in the vocabulary",
    );
    let mut tx = s.pool.begin().await.unwrap();
    let outside = sqlx::query("UPDATE role SET verbs = '{fly}' WHERE name = 'observer'")
        .execute(&mut *tx)
        .await;
    tx.rollback().await.unwrap();
    assert!(
        outside
            .unwrap_err()
            .to_string()
            .contains("role_verbs_are_the_vocabulary")
    );
    assert_eq!(
        s.role("observer").await.unwrap().unwrap().verbs,
        vec!["show", "read-loop", "read-prompt", "list-save-points"]
    );
}

/// **`role set` takes the save-point verbs** (WeaverAgent's A3.2), and the
/// store's vocabulary admits them, while a word outside it is still refused
/// by both.
#[tokio::test]
async fn role_set_takes_the_save_point_verbs() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let verbs: Vec<String> = ["show", "save-point", "restore", "force-unload"]
        .map(str::to_owned)
        .to_vec();
    ok(&host::role_set(s, "observer", &verbs, LAB).await);
    assert_eq!(s.role("observer").await.unwrap().unwrap().verbs, verbs);
    refused(
        &host::role_set(s, "observer", &["save_point".into()], LAB).await,
        "not in the vocabulary",
    );
    let mut tx = s.pool.begin().await.unwrap();
    let outside = sqlx::query("UPDATE role SET verbs = '{evict}' WHERE name = 'observer'")
        .execute(&mut *tx)
        .await;
    tx.rollback().await.unwrap();
    assert!(
        outside
            .unwrap_err()
            .to_string()
            .contains("role_verbs_are_the_vocabulary")
    );
}

/// **A per-agent role is granted on an agent, and admin on none**: each the
/// other way is refused before anything is written.
#[tokio::test]
async fn a_grant_names_an_agent_exactly_where_its_role_is_per_agent() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    ok(&host::bootstrap(s, &cfg(), "ada", None, LAB).await);
    let agent = agent(s).await;
    refused(
        &host::grant_add(s, "ada", "observer", None, LAB).await,
        "--agent",
    );
    refused(
        &host::grant_add(s, "ada", "admin", Some(&agent), LAB).await,
        "server-wide",
    );
    ok(&host::grant_add(s, "ada", "observer", Some(&agent), LAB).await);
}

/// **An argument is an identity only in an identity's whole shape, and no
/// name takes that shape** (Codex on PR #26): a person named `pe-alice` is
/// found by that name by every command, and a name spelling a whole
/// identity is refused, so no name shadows the person it spells.
#[tokio::test]
async fn a_name_never_shadows_an_identity() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    ok(&host::bootstrap(s, &cfg(), "pe-alice", None, LAB).await);
    ok(&host::token(s, &cfg(), "pe-alice", None, LAB).await);
    ok(&host::reset(s, &cfg(), "pe-alice", None, LAB).await);
    let agent = agent(s).await;
    ok(&host::grant_add(s, "pe-alice", "observer", Some(&agent), LAB).await);
    refused(
        &host::bootstrap(s, &cfg(), "pe-0123456789abcdef", None, LAB).await,
        "identity in shape",
    );
}

/// **A role written since it was read is refused as a stale edit** (Spec
/// 3.2, Codex on PR #26): two writes of `operator` both read version 1, the
/// first held after its read until the second commits; the first is then
/// refused, its outcome failed, and the second's verbs stand.
#[tokio::test]
async fn a_stale_role_write_is_refused() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = fresh.store.clone();
    let (read, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    *host::ROLE_SET_HOLD.lock().unwrap() = Some(("held".into(), read.clone(), release.clone()));
    let first = tokio::spawn({
        let s = s.clone();
        async move { host::role_set(&s, "operator", &["show".into()], Some("held")).await }
    });
    read.notified().await;
    ok(&host::role_set(&s, "operator", &["show".into(), "turn".into()], LAB).await);
    release.notify_one();
    let first = first.await.unwrap();
    refused(&first, "stale edit");
    let outcome: String = sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
        .bind(first.value["audit"].as_str().unwrap())
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(outcome, "failed");
    assert_eq!(
        s.role("operator").await.unwrap().unwrap().verbs,
        vec!["show", "turn"],
        "the second's verbs stand"
    );
}

/// **A host's `--author` claim of a person's identity is refused before any
/// record** (Spec 3.2): each identity command, asked with the author
/// `pe-0123456789abcdef`, refuses saying an identity is never a claim, and
/// leaves what it would have changed as it was; the same setups as the
/// refused first record above, so every command reaches the check.
#[tokio::test]
async fn a_host_author_of_an_identitys_shape_is_refused_before_any_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let unaudited = |answer: &Answer| refused(answer, "an identity is never a claim").len();
    unaudited(&host::bootstrap(s, &cfg(), "ada", None, Some("pe-0123456789abcdef")).await);
    assert!(s.person("ada").await.unwrap().is_none(), "no person");

    let a = host::bootstrap(s, &cfg(), "ada", None, LAB).await;
    let ada = ok(&a)["person"].as_str().unwrap().to_owned();
    host::bootstrap(s, &cfg(), "bea", None, LAB).await;
    sqlx::query(
        "INSERT INTO passkey (credential_id, person_id, credential) VALUES ('cred-1', $1, '{}')",
    )
    .bind(&ada)
    .execute(&s.pool)
    .await
    .unwrap();
    let tokens = "SELECT count(*) FROM enrollment_token WHERE person_id = $1";
    let before = count(s, tokens, &ada).await;
    unaudited(&host::reset(s, &cfg(), &ada, None, Some("pe-0123456789abcdef")).await);
    assert_eq!(
        count(s, "SELECT count(*) FROM passkey WHERE person_id = $1", &ada).await,
        1,
        "no passkey cleared"
    );
    assert_eq!(count(s, tokens, &ada).await, before, "no token issued");

    let bea = s.person("bea").await.unwrap().unwrap().person_id;
    unaudited(&host::end_sessions(s, &bea, Some("pe-0123456789abcdef")).await);
    unaudited(&host::token(s, &cfg(), &bea, None, Some("pe-0123456789abcdef")).await);
    assert_eq!(count(s, tokens, &bea).await, 1, "no token issued");

    let agent = agent(s).await;
    unaudited(
        &host::grant_add(
            s,
            &ada,
            "observer",
            Some(&agent),
            Some("pe-0123456789abcdef"),
        )
        .await,
    );
    assert!(
        s.live_grant(&ada, "observer", Some(&agent))
            .await
            .unwrap()
            .is_none(),
        "no grant"
    );
    unaudited(&host::grant_remove(s, &ada, "admin", None, Some("pe-0123456789abcdef")).await);
    assert!(
        s.live_grant(&ada, "admin", None).await.unwrap().is_some(),
        "no grant revoked"
    );
    unaudited(&host::role_set(s, "observer", &["turn".into()], Some("pe-0123456789abcdef")).await);
    assert_eq!(
        s.role("observer").await.unwrap().unwrap().verbs,
        vec!["show", "read-loop", "read-prompt", "list-save-points"],
        "no verb changed"
    );
}

/// **A claim merely starting `pe-` stays a claim**: `--author pe-alice` is
/// not an identity's whole shape, so the command acts, the row carries the
/// claim, and it renders as a claim and never as a person.
#[tokio::test]
async fn a_claim_starting_pe_but_not_an_identity_stays_a_claim() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let answer = host::bootstrap(s, &cfg(), "ada", None, Some("pe-alice")).await;
    let ada = ok(&answer)["person"].as_str().unwrap().to_owned();
    let author: Option<String> =
        sqlx::query_scalar("SELECT author FROM person WHERE person_id = $1")
            .bind(&ada)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(author.as_deref(), Some("pe-alice"));
    assert_eq!(
        s.author(author.as_deref()).await.unwrap(),
        crate::store::identity::Author::Claim("pe-alice".to_owned())
    );
}

/// **A host command whose commit's answer is lost reads back its own
/// outcome** (Spec 2.13): the bootstrap's and a token's commit answers are
/// lost after PostgreSQL applied them, and each answers its success with
/// its outcome `ok`, its `ok` outcome having committed with it.
#[tokio::test]
async fn a_host_command_whose_commits_answer_is_lost_reads_back_its_outcome() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let cfg = cfg();
    crate::store::commit::lose_the_commits_answer("person bootstrap");
    let boot = host::bootstrap(s, &cfg, "ada", None, LAB).await;
    assert!(crate::store::commit::the_answer_was_lost());
    ok(&boot);
    let person = boot.value["person"].as_str().unwrap().to_owned();
    let cleared = host::reset(s, &cfg, &person, None, LAB).await;
    ok(&cleared);
    crate::store::commit::lose_the_commits_answer("person token");
    let token = host::token(s, &cfg, &person, None, LAB).await;
    assert!(crate::store::commit::the_answer_was_lost());
    ok(&token);
    let outcomes: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE outcome = 'ok'), count(*) FILTER (WHERE outcome = 'failed') \
         FROM audit WHERE principal = 'host'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(outcomes, (3, 0), "each outcome ok, none failed");
}
