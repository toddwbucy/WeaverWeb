//! conforms: web-a-confirmed-setups-adapter-keeps-no-base-and-0038-runs-over-it
//!
//! **Migration `0038` runs over a store holding confirmed setups** (Spec
//! 6.2; the Planner's note of 2026-11-29 on child 8): a database migrated to
//! `0037` alone, holding a confirmed setup and an open one, each with a
//! decoder and an adapter laid as `0037` held them, then the rest run.

use crate::store::read::tests::fresh_store_to;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A setup laid at `0037`: its two pulls and its decoder's and adapter's
/// rows, picked by `person`.
async fn laid(pool: &sqlx::PgPool, n: u8, person: &str) -> String {
    let setup = format!("st-{n:016x}");
    let pull = |role: u8| format!("mp-{:016x}", u64::from(n) * 16 + u64::from(role));
    sqlx::query("INSERT INTO agent_setup (setup_id, name, begun_by) VALUES ($1, $2, $3)")
        .bind(&setup)
        .bind(format!("agent{n}"))
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
    for (role, repository, choice, scale) in [
        (0u8, "org/model", "model.gguf", None),
        (1, "org/adapter", "adapter.gguf", Some(0.5f64)),
    ] {
        sqlx::query(
            "INSERT INTO model_pull (pull_id, repository, commit_id, asked_by, state) \
             VALUES ($1, $2, $3, $4, 'queued')",
        )
        .bind(pull(role))
        .bind(repository)
        .bind(COMMIT)
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO agent_setup_model \
             (setup_id, role, repository, commit_id, choice, pull_id, scale, header, picked_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, '{}'::jsonb, $8)",
        )
        .bind(&setup)
        .bind(if role == 0 { "decoder" } else { "adapter" })
        .bind(repository)
        .bind(COMMIT)
        .bind(choice)
        .bind(pull(role))
        .bind(scale)
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
    }
    setup
}

/// **`0038` runs over a confirmed setup's adapter and leaves it with no
/// base, and backfills an open setup's** (Spec 6.2): at `0037`, a confirmed
/// setup and an open one, each with a decoder and an adapter; the rest of
/// the migrations run; the open setup's adapter names its decoder as its
/// base, and the confirmed one's names none.
///
/// Perturbation: backfill a confirmed setup's rows too, and 0029's trigger
/// refuses the migration, "a confirmed setup never changes".
#[tokio::test]
async fn migration_0038_runs_over_a_confirmed_setups_adapter_and_leaves_it_no_base() {
    let Some(fresh) = fresh_store_to(Some(37)).await else {
        return;
    };
    let pool = &fresh.store.pool;
    let person = "pe-0000000000000001";
    sqlx::query("INSERT INTO person (person_id, name, name_key) VALUES ($1, 'ada', 'ada')")
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
    let confirmed = laid(pool, 1, person).await;
    let open = laid(pool, 2, person).await;
    sqlx::query("UPDATE agent_setup SET state = 'confirmed' WHERE setup_id = $1")
        .bind(&confirmed)
        .execute(pool)
        .await
        .unwrap();

    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .expect("0038 and the rest run over a confirmed setup");

    let base = |setup: String| async move {
        sqlx::query_as::<_, (Option<String>, Option<String>, Option<String>)>(
            "SELECT base_repository, base_commit, base_choice FROM agent_setup_model \
             WHERE setup_id = $1 AND role = 'adapter'",
        )
        .bind(setup)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(
        base(open).await,
        (
            Some("org/model".to_owned()),
            Some(COMMIT.to_owned()),
            Some("model.gguf".to_owned())
        )
    );
    assert_eq!(base(confirmed).await, (None, None, None));
}
