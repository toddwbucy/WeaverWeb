//! conforms: web-a-cut-write-holds-nothing-past-its-bound
//!
//! **A write that is cut at its bound, and the server's stop** (#162, Spec
//! 2.13): a write dropped while it waits for a lock gives its connection
//! back at its bound, though the lock is still held; and the server's stop
//! waits for a write whose request has gone. Each lock is held from a
//! session beside the pool. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use sqlx::{Connection, PgConnection};

use crate::admin_tests::{admin, form, send_as, version};
use crate::agents_tests::{Rig, rig};
use crate::link::frames::FromClient;
use crate::link::listener::{Act, VerbError};
use crate::passkeys_tests::{authenticator, person_with_token};
use crate::store::identity::IDENTITY_LOCK_KEY;
use crate::store::{AgentId, Store};
use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
use crate::verbs_tests::{Operated, bea_asker, operated_with};

/// What a test waits for a thing that is due at once.
const SOON: Duration = Duration::from_secs(5);

/// A session of its own, beside the store's pool.
async fn beside(s: &Store) -> PgConnection {
    PgConnection::connect_with(&s.pool.connect_options())
        .await
        .unwrap()
}

/// **The identity exclusion held by another session** until it is dropped
/// by [`let_go`], as a long write holds it.
async fn exclusion_held(s: &Store) -> PgConnection {
    let mut held = beside(s).await;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(IDENTITY_LOCK_KEY)
        .execute(&mut held)
        .await
        .unwrap();
    held
}

async fn let_go(held: PgConnection) {
    held.close().await.unwrap();
}

/// How many sessions of this database wait for an advisory lock.
async fn waiting(seen: &mut PgConnection) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks l JOIN pg_database d ON d.oid = l.database \
         WHERE d.datname = current_database() AND l.locktype = 'advisory' AND NOT l.granted",
    )
    .fetch_one(seen)
    .await
    .unwrap()
}

/// Wait until exactly `n` sessions wait for an advisory lock.
async fn until_waiting(seen: &mut PgConnection, n: i64, what: &str) {
    let by = tokio::time::Instant::now() + SOON;
    loop {
        let now = waiting(seen).await;
        if now == n {
            return;
        }
        assert!(
            tokio::time::Instant::now() < by,
            "{what}: {now} sessions wait for a lock, not {n}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn lent(s: &Store) -> usize {
    s.pool.size() as usize - s.pool.num_idle()
}

/// The one connection that the rig's listener keeps for its notifications.
const THE_LISTENERS: usize = 1;

/// Wait until no connection of the pool is lent but the listener's.
async fn until_given_back(s: &Store, what: &str) {
    let by = tokio::time::Instant::now() + SOON;
    while lent(s) > THE_LISTENERS {
        assert!(
            tokio::time::Instant::now() < by,
            "{what}: {} connections are still lent beside the listener's",
            lent(s) - THE_LISTENERS
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// bea as the page names them in a rename to `name`, and the form.
async fn rename_of(rig: &Rig, name: &str) -> (String, String) {
    let s = rig.store();
    let (bea, _) = person_with_token(s, "bea").await;
    let v = version(s, &bea).await;
    let body = form(&[("person", &bea), ("version", &v), ("name", name)]);
    (bea, body)
}

async fn name_of(s: &Store, person: &str) -> String {
    sqlx::query_scalar("SELECT name FROM person WHERE person_id = $1")
        .bind(person)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **An admin's write cut while it waits for the exclusion gives its
/// connection back at its bound** (#162): another session holds the
/// exclusion, and a rename is tried three times, each answered 503 at its
/// bound. Every connection is back in the pool though the exclusion is
/// still held, so no number of tries empties it. Once it is let go the
/// rename lands.
///
/// Perturbation: begin a bounded step's transaction with no limit on its
/// waits for a lock, and three connections stay lent.
#[tokio::test]
async fn a_cut_admin_write_gives_its_connection_back_at_its_bound() {
    let Some(rig) = rig().await else { return };
    let s = rig.store().clone();
    let (_, session) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (bea, rename) = rename_of(&rig, "beatrix").await;
    let held = exclusion_held(&s).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(Duration::from_millis(400))));
    for _ in 0..3 {
        let (status, _, page) = send_as(
            &rig.app,
            "POST",
            "/admin/persons/rename",
            Some(rename.clone()),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
        assert!(page.contains("the write was not made"), "{page}");
    }
    until_given_back(&s, "after three cut writes").await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    let_go(held).await;
    assert_eq!(name_of(&s, &bea).await, "bea", "no cut write landed");
    let path = "/admin/persons/rename";
    let (status, _, page) = send_as(&rig.app, "POST", path, Some(rename), &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    assert_eq!(name_of(&s, &bea).await, "beatrix");
}

/// **A register cut while it waits for the authority lock leaves no session
/// waiting for it** (#162): the lock is taken on a connection of its own,
/// which the pool no longer counts, so what is left would be a session at
/// the store that waits on.
///
/// Perturbation: take the authority lock with no limit on the wait, and the
/// session goes on waiting.
#[tokio::test]
async fn a_cut_register_leaves_no_session_waiting_for_the_authority() {
    let Some(rig) = rig().await else { return };
    let s = rig.store().clone();
    let (_, session) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let mut seen = beside(&s).await;
    let held = s.authority_lock().await.unwrap();
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(Duration::from_millis(400))));
    let body = form(&[("box", "box-a"), ("name", "karl")]);
    let path = "/admin/agents/register";
    let (status, _, page) = send_as(&rig.app, "POST", path, Some(body), &session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
    until_waiting(&mut seen, 0, "after the cut register").await;
    drop(held);
}

/// **A person's ask cut while it waits for its hold gives its connection
/// back at its bound** (#162, Spec 2.14): three asks wait for the exclusion
/// that another session holds, each answers the stalled store, and every
/// connection is back though the exclusion is still held.
///
/// Perturbation: take the ask's hold with no limit on the wait, and three
/// connections stay lent.
#[tokio::test]
async fn a_cut_ask_gives_its_connection_back_at_its_bound() {
    let Some(o) = operated_with(&["show", "load"], Duration::from_secs(4)).await else {
        return;
    };
    let asker = bea_asker(&o).await;
    let id: AgentId = o.karl.parse().unwrap();
    let Operated { rig, admin_con, .. } = o;
    // admin-con keeps its link alive while the asks wait.
    let beating = tokio::spawn(async move {
        let mut admin_con = admin_con;
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            admin_con.send(FromClient::Heartbeat).await;
        }
    });
    let s = rig.store().clone();
    let mut seen = beside(&s).await;
    let held = exclusion_held(&s).await;
    let asks: Vec<_> = (0..3)
        .map(|_| {
            let (listener, asker, id) = (rig.listener.clone(), asker.clone(), id.clone());
            let admission = listener.admit_ask(&asker.person_id).expect("a place");
            tokio::spawn(async move {
                listener
                    .ask_as_person(admission, &asker, &id, Act::Verb("load".into()))
                    .await
            })
        })
        .collect();
    until_waiting(&mut seen, 3, "the three asks").await;
    for ask in asks {
        let answer = tokio::time::timeout(SOON * 2, ask)
            .await
            .expect("the bound");
        let Err(why) = answer.unwrap() else {
            panic!("an ask was enqueued without its hold");
        };
        assert!(matches!(why, VerbError::Stalled), "{why:?}");
    }
    until_waiting(&mut seen, 0, "after three cut asks").await;
    until_given_back(&s, "after three cut asks").await;
    beating.abort();
    let_go(held).await;
}

/// A register placed, and its request dropped while the write waits for the
/// exclusion, which goes on in its own task: the session that holds the
/// exclusion.
async fn a_write_without_its_request(rig: &Rig, seen: &mut PgConnection) -> PgConnection {
    let s = rig.store().clone();
    let (_, session) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let held = exclusion_held(&s).await;
    let app = rig.app.clone();
    let asked = tokio::spawn(async move {
        let body = form(&[("box", "box-a"), ("name", "karl")]);
        send_as(&app, "POST", "/admin/agents/register", Some(body), &session).await
    });
    until_waiting(seen, 1, "the register").await;
    asked.abort();
    assert!(asked.await.unwrap_err().is_cancelled());
    held
}

async fn registered(s: &Store) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM agent WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The stop of a server of the rig's pages, its signal given at once.
fn stopping(
    rig: &Rig,
    tcp: tokio::net::TcpListener,
    bound: Duration,
) -> tokio::task::JoinHandle<std::io::Result<usize>> {
    tokio::spawn(crate::listen::serve_until_stopped(
        tcp,
        rig.app.clone(),
        async {},
        rig.listener.windows().clone(),
        rig.steps.clone(),
        bound,
    ))
}

/// **The server's stop waits for a write whose request has gone** (#162): a
/// register waits for the exclusion, its request dropped, as the stop's
/// signal comes. The stop is not over while the write is under way; the
/// exclusion let go, the write lands and the stop ends after it.
///
/// Perturbation: let the stop wait for its connections alone, and it ends
/// with the write under way.
#[tokio::test]
async fn the_stop_waits_for_a_write_whose_request_has_gone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store().clone();
    let mut seen = beside(&s).await;
    let held = a_write_without_its_request(&rig, &mut seen).await;
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut stop = stopping(&rig, tcp, Duration::from_secs(60));
    let early = tokio::time::timeout(Duration::from_secs(1), &mut stop).await;
    assert!(early.is_err(), "the stop ended with the write under way");
    assert_eq!(registered(&s).await, 0);
    let_go(held).await;
    let stopped = tokio::time::timeout(SOON, stop).await.expect("the stop");
    assert_eq!(stopped.unwrap().unwrap(), 0, "no connection was abandoned");
    assert_eq!(registered(&s).await, 1, "the write landed first");
}

/// **The stop's bound holds for a write too** (#162, #476): the exclusion is
/// never let go, and the stop ends at its bound and not before.
///
/// Perturbation: wait for the writes with no bound, and the stop goes on.
#[tokio::test]
async fn the_stop_leaves_a_write_at_its_bound() {
    let Some(rig) = rig().await else { return };
    let mut seen = beside(rig.store()).await;
    let held = a_write_without_its_request(&rig, &mut seen).await;
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = tokio::time::Instant::now();
    let bound = Duration::from_secs(1);
    let stopped = tokio::time::timeout(SOON, stopping(&rig, tcp, bound)).await;
    stopped.expect("the stop's bound").unwrap().unwrap();
    assert!(at.elapsed() >= bound, "the stop ended before its bound");
    assert_eq!(rig.steps.under_way(), 1);
    let_go(held).await;
}

/// **A bounded step may still choose how its transaction reads** (#162): the
/// limit on its waits is set before the act's first statement, and the act's
/// own first is the isolation level, which the store refuses once a query has
/// taken a snapshot. The setup's describe is such an act.
///
/// Perturbation: set the limit by a query, and the store refuses the level.
#[tokio::test]
async fn a_bounded_step_may_still_choose_its_isolation_level() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let read = crate::deadline::until_commit(
        async {
            let mut tx = s.begin().await.unwrap();
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
                .execute(&mut *tx)
                .await?;
            sqlx::query_as::<_, (String, String)>(
                "SELECT current_setting('transaction_isolation'), current_setting('lock_timeout')",
            )
            .fetch_one(&mut *tx)
            .await
        },
        tokio::time::Instant::now() + SOON,
    )
    .await
    .expect("the step ended in time");
    let (level, limit) = read.expect("the level is taken");
    assert_eq!(level, "repeatable read");
    assert_ne!(limit, "0", "the limit stands too");
}

/// **Every transaction begins through `Store::begin`** (#162), which gives
/// the waits of a bounded step their end: no other file of the server's own
/// code begins one on the pool.
#[test]
fn no_transaction_begins_on_the_pool_itself() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut folders, mut read, mut found) = (vec![root.clone()], 0, Vec::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let tests = name.ends_with("tests.rs") || name.starts_with("test_");
            if tests || !name.ends_with(".rs") || path == root.join("store/mod.rs") {
                continue;
            }
            read += 1;
            let text: String = std::fs::read_to_string(&path).unwrap();
            let text: String = text.split_whitespace().collect();
            if text.contains("pool.begin(") {
                found.push(path);
            }
        }
    }
    assert!(read > 100, "only {read} files were read");
    assert!(found.is_empty(), "begun on the pool: {found:?}");
}
