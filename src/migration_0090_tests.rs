//! **Migration `0090` runs over a store that holds agents** (Spec 2.14): a
//! database migrated to `0089` alone, then the rest. An agent that its
//! service once held is known as granted, though its ceiling is empty now.

use crate::store::AgentId;
use crate::store::read::tests::fresh_store_to;

/// Perturbation (measured 2026-12-30): fill the date from the ceiling
/// alone, and the agent that answered a `show` is taken for one never made.
#[tokio::test]
async fn migration_0090_knows_an_agent_that_was_granted() {
    let Some(fresh) = fresh_store_to(Some(89)).await else {
        return;
    };
    let store = &fresh.store;
    let agents = [
        ("ag-0000000000000001", "a", "NULL, NULL, NULL, NULL", false),
        ("ag-0000000000000002", "b", "'{}', now(), NULL, NULL", false),
        (
            "ag-0000000000000003",
            "c",
            "'{show}', now(), NULL, NULL",
            true,
        ),
        (
            "ag-0000000000000004",
            "d",
            "'{}', now(), 'idle', now()",
            true,
        ),
    ];
    for (id, mark, facts, _) in agents {
        let insert = format!(
            "INSERT INTO agent (agent_id, name, box, gate_fingerprint, admin_fingerprint, \
             gate_authority, admin_authority, admin_ceiling, admin_ceiling_at, load_state, \
             load_state_at) VALUES ('{id}', 'karl-{mark}', 'b', repeat('{mark}', 64), \
             repeat('{mark}', 63) || '0', repeat('c', 64), repeat('c', 64), {facts})"
        );
        let insert = sqlx::query(sqlx::AssertSqlSafe(insert));
        insert.execute(&store.pool).await.unwrap();
    }
    sqlx::migrate!("./migrations")
        .run(&store.pool)
        .await
        .unwrap();
    for (id, _, facts, granted) in agents {
        let id: AgentId = id.parse().unwrap();
        assert_eq!(store.ever_granted(&id).await.unwrap(), granted, "{facts}");
    }
}
