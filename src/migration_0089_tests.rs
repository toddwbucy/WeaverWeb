//! **Migration `0089` runs over a store that holds a trace's catalog** (Spec
//! 7.13): a database migrated to `0088` alone, with rows in all four tables,
//! then the rest. Every row is equal member by member, every guard still
//! refuses, and the server's reads still work.

use serde_json::Value;

use crate::store::read::tests::{fresh_store, fresh_store_to};
use crate::store::{AgentId, Store};

const TABLES: [(&str, &str); 4] = [
    ("trace_feed", "trace.feed"),
    ("trace_run", "trace.run"),
    ("trace_break", "trace.break"),
    ("trace_setting", "trace.setting"),
];

async fn rows(pool: &sqlx::PgPool, table: &str) -> Vec<Value> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT to_jsonb(t) FROM {table} t ORDER BY t::text"
    )))
    .fetch_all(pool)
    .await
    .unwrap()
}

/// **No row is changed by the move, and no guard falls silent.**
///
/// Perturbation: leave the `CREATE OR REPLACE FUNCTION trace_drop_stands` out
/// of migration `0089`. The dropped run's change then goes through.
#[tokio::test]
async fn migration_0089_moves_the_trace_and_keeps_its_guards() {
    let Some(fresh) = fresh_store_to(Some(88)).await else {
        return;
    };
    let store = &fresh.store;
    let pool = &store.pool;
    let agent = "ag-0000000000000001";
    for statement in [
        "INSERT INTO agent (agent_id, name, box, gate_fingerprint, admin_fingerprint, \
         gate_authority, admin_authority) VALUES ('ag-0000000000000001', 'karl', 'b', \
         repeat('a', 64), repeat('b', 64), repeat('c', 64), repeat('c', 64))",
        "INSERT INTO person (person_id, name, name_key) \
         VALUES ('pe-0000000000000001', 'ada', 'ada')",
        "INSERT INTO trace_feed (feed_id, agent_id, instance, place, last_n, last_hash, closed_at) \
         VALUES ('tf-00000000000000a1', 'ag-0000000000000001', '00000000000000a1', 1, 9, \
         repeat('a', 64), now())",
        "INSERT INTO trace_feed (feed_id, agent_id, instance, place, joined) \
         VALUES ('tf-00000000000000a2', 'ag-0000000000000001', '00000000000000a2', 2, 'joined')",
        "UPDATE trace_feed SET own_dropped_n = 9, own_dropped_hash = repeat('a', 64), \
         own_dropped_body = 'end' WHERE place = 1",
        "INSERT INTO trace_run (feed_id, run_n, first_prev, last_n, end_reason, end_hash, \
         file_bytes, state_lost) VALUES ('tf-00000000000000a1', 2, repeat('b', 64), 8, \
         'closed', repeat('c', 64), 40, 3)",
        "UPDATE trace_run SET dropped_by = 'pe-0000000000000001', dropped_at = now(), \
         dropped_record = 'au-00000000000000d1'",
        "INSERT INTO trace_break (feed_id, n, kind, said) \
         VALUES ('tf-00000000000000a1', 5, 'gap', 'dropped')",
        "INSERT INTO trace_setting (agent_id, on_full, version, set_by, set_at, set_record) \
         VALUES ('ag-0000000000000001', 'hold', 1, 'pe-0000000000000001', now(), \
         'au-00000000000000d2')",
    ] {
        sqlx::query(statement).execute(pool).await.unwrap();
    }
    let mut before = Vec::new();
    for (old, _) in TABLES {
        before.push(rows(pool, old).await);
        assert!(!before.last().unwrap().is_empty(), "{old}");
    }
    sqlx::migrate!("./migrations").run(pool).await.unwrap();
    for ((_, new), before) in TABLES.iter().zip(&before) {
        let after = rows(pool, new).await;
        assert_eq!(after.len(), before.len(), "{new}");
        for (was, is) in before.iter().zip(&after) {
            for (member, value) in was.as_object().unwrap() {
                assert_eq!(&is[member], value, "{new}.{member}");
            }
        }
    }
    let unread: bool = sqlx::query_scalar("SELECT NOT facts_read FROM trace.run")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(unread, "an old row is unread");

    for (statement, refusal) in [
        ("UPDATE trace.run SET last_n = 7", "never undone or changed"),
        (
            "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n, closed, dropped_by, \
             dropped_at, dropped_record) VALUES ('tf-00000000000000a1', 9, repeat('0', 64), 9, \
             true, 'pe-0000000000000001', now(), 'au-00000000000000d3')",
            "written dropped only by its drop",
        ),
        (
            "UPDATE trace.feed SET own_dropped_hash = repeat('0', 64) WHERE place = 1",
            "own drop is never undone",
        ),
        (
            "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, \
             joined, closed_at, own_dropped_n, own_dropped_hash, own_dropped_body) VALUES \
             ('tf-00000000000000a3', 'ag-0000000000000001', '00000000000000a3', 3, 1, \
             repeat('a', 64), 'j', now(), 1, repeat('a', 64), 'end')",
            "written with its own file dropped",
        ),
        ("DELETE FROM trace.feed", "keeps its rows"),
        ("DELETE FROM trace.run", "keeps its rows"),
        ("DELETE FROM trace.setting", "keeps its rows"),
        ("UPDATE trace.break SET said = 'x'", "keeps its rows"),
        ("TRUNCATE trace.break", "keeps its rows"),
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(pool)
            .await
            .expect_err(statement)
            .to_string();
        assert!(refused.contains(refusal), "{statement}: {refused}");
    }

    let id: AgentId = agent.parse().unwrap();
    assert_eq!(store.latest_feeds().await.unwrap().len(), 1);
    let runs = store.runs_of_feed("tf-00000000000000a1").await.unwrap();
    assert_eq!((runs.len(), runs[0].state_lost), (1, Some(3)));
    assert!(runs[0].dropped.is_some());
    let breaks = store.breaks_of_feed("tf-00000000000000a1").await.unwrap();
    assert_eq!(breaks.len(), 1);
    assert!(store.trace_setting(&id).await.unwrap().is_some());
}

/// Take from the test's own role the right to make a schema in this database,
/// and answer the database's URL, its name and the role. The database is the
/// test's alone and its owner may take its own right, so no role is made or
/// changed: roles are the cluster's, and tests run side by side. A superuser
/// keeps every right, and these tests ask for a role that is none.
async fn without_the_right(pool: &sqlx::PgPool) -> (String, String, String) {
    let (database, role): (String, String) =
        sqlx::query_as("SELECT current_database()::text, current_user::text")
            .fetch_one(pool)
            .await
            .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "REVOKE CREATE ON DATABASE {database} FROM CURRENT_USER"
    )))
    .execute(pool)
    .await
    .unwrap();
    let url = std::env::var("DATABASE_URL").unwrap();
    let join = if url.contains('?') { '&' } else { '?' };
    (format!("{url}{join}dbname={database}"), database, role)
}

/// **A start whose role may not make a schema is refused before any
/// migration** (Spec 7.13), with the role, the database and the command.
///
/// Perturbation: in `Store::connect`, leave out `may_make_the_trace_schema`.
/// The migrations then run up to `0089`, and the refusal is Postgres's.
#[tokio::test]
async fn a_start_without_the_right_to_make_a_schema_changes_nothing() {
    let Some(fresh) = fresh_store_to(Some(1)).await else {
        return;
    };
    let pool = &fresh.store.pool;
    // An empty database, as a first start meets it.
    for statement in ["DROP SCHEMA public CASCADE", "CREATE SCHEMA public"] {
        sqlx::query(statement).execute(pool).await.unwrap();
    }
    let (url, database, role) = without_the_right(pool).await;
    let refused = Store::connect(&url)
        .await
        .err()
        .expect("refused")
        .to_string();
    assert_eq!(
        refused,
        format!(
            "the database role \"{role}\" may not make a schema in the database \
             \"{database}\", and this version keeps the trace in a schema of its own. Nothing \
             was changed. As the database's owner or superuser run: GRANT CREATE ON DATABASE \
             \"{database}\" TO \"{role}\";"
        )
    );
    let made: (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM information_schema.tables \
         WHERE table_schema NOT IN ('pg_catalog', 'information_schema')), \
         to_regnamespace('trace') IS NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(made, (0, true));
}

/// **The right is asked only for the making**: with the schema standing, a
/// role without it starts.
///
/// Perturbation: in `may_make_the_trace_schema`, leave out the test that the
/// schema is not there, and the start is refused.
#[tokio::test]
async fn a_start_with_the_schema_standing_asks_no_right() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let (url, _, _) = without_the_right(&fresh.store.pool).await;
    Store::connect(&url).await.expect("the start goes on");
}
