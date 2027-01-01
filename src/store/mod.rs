//! The store: the Postgres pool, the migrations, and the reads of
//! `weaver-web-Spec` section 4 over the tables of its section 2.
//!
//! **All six of that section's reads are served here** as of 2026-09-11.
//! The fifth landed with The Record and the sixth with the plan's schema, which
//! is where section 4 said that one was owed. The Experiments list's read
//! is the one still owed, at the act that builds it.
//!
//! This module is the first in the crate written to the standing Spec
//! rather than to the charter it replaced, which is why it is the first
//! whose files carry conformance headers. The register at
//! `docs/project/inventory-weaver-web-code.md` records the rest of the crate
//! as written to the retired text.

pub mod access;
pub mod admin;
pub mod alerts;
pub mod app_prompt;
pub mod audit;
#[cfg(test)]
mod audit_tests;
pub mod base_identity;
pub mod catch;
pub mod claude;
pub mod claude_conversation;
pub mod claude_mode;
pub(crate) mod commit;
pub mod cycle;
pub mod declarations;
pub mod draft_write;
pub mod experiment;
pub mod faces;
pub mod grants;
pub mod held_answer;
pub mod hooks;
pub mod hugging_face;
pub mod identity;
#[cfg(test)]
mod identity_tests;
pub mod keeping;
pub mod key;
pub mod loop_assembly;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod loop_assembly_tests;
pub mod loop_diagram;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod loop_diagram_tests;
pub mod loop_install;
pub mod loop_object;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod loop_object_tests;
pub mod loop_place;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod loop_place_tests;
pub mod loop_proposal;
pub mod loop_request;
pub mod loop_sketch;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod loop_sketch_tests;
pub mod loop_text;
#[cfg(all(test, feature = "passkeys"))]
mod loop_text_tests;
pub mod mark_ahead;
pub mod model_check;
pub mod model_pull;
pub mod pack;
pub mod plan;
pub mod program_messages;
pub mod programs;
pub mod prompt_record;
pub mod read;
pub mod replay_ask;
pub mod retention;
pub mod schema;
pub mod schema_move;
#[cfg(all(test, feature = "passkeys"))]
mod schema_tests;
pub mod setup;
pub mod setup_ask;
pub mod state;
pub mod state_proposal;
pub mod state_row;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod state_tests;
pub mod system_prompt;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod system_prompt_tests;
#[cfg(test)]
pub(crate) mod test_reads;
#[cfg(all(test, feature = "passkeys"))]
pub(crate) mod test_rows;
pub mod trace_setting;
pub mod transfer;
pub mod tuple;

pub use experiment::{Arm, Experiment, ExperimentState, Registered, StagedExperiment, Sweep};
pub use key::{AgentId, ArmId, PlanId, PositionKey, RunId, TurnId};
// **`plan::Arm` is not re-exported and `experiment::Arm` is**, and the path
// is the point rather than a collision worked around. They are one thing at
// two resolutions: the arm as the plan composes it, and the arm as the
// frozen sweep fans it, one row per value with the run it produced. A front
// door that exported both bare would flatten the resolution out of the
// name, so the plan's stays qualified and reads `plan::Arm` where it is
// used.
pub use plan::{Disposition, Entry, Plan, Registration};
pub use read::{Alternatives, Chip, Cursor, PositionPoint, RunPage, RunTuple};

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

#[derive(Clone)]
pub struct Store {
    pub pool: PgPool,
    /// The tuples whose latest answered check has no row, shared by every
    /// clone (Spec 6.2, step 3).
    unkept_checks: model_check::Unkept,
}

impl Store {
    /// Connect and bring the schema to the migrations' head. `sqlx` checksums
    /// each applied version against its source, so a database that ran a
    /// migration this tree no longer carries refuses here rather than
    /// running against a schema it was not written for, per the ruling at
    /// PR #499 that the schema is replaced rather than migrated.
    pub async fn connect(database_url: &str) -> anyhow::Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(database_url)
            .await?;
        may_make_the_trace_schema(&mut *pool.acquire().await?).await?;
        sqlx::migrate!("./migrations").run(&pool).await?;

        Ok(Self::of(pool))
    }

    /// A store over a pool whose schema already stands.
    pub(crate) fn of(pool: PgPool) -> Self {
        Self {
            pool,
            unkept_checks: Default::default(),
        }
    }

    /// **A transaction of the store, the one way to begin one** (#162).
    /// Inside a bounded step its waits for a lock end when the step does, so
    /// a step that is cut gives its connection back at its bound, whoever
    /// still holds the lock.
    pub async fn begin(&self) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        if let Some(limit) = crate::deadline::lock_limit() {
            // **A `SET`, never a `SELECT`**: the store takes no snapshot for
            // it, so the act may still choose its isolation level. The limit
            // is digits and `ms`, this crate's own.
            let set = format!("SET LOCAL lock_timeout = '{limit}'");
            sqlx::query(sqlx::AssertSqlSafe(set))
                .execute(&mut *tx)
                .await?;
        }
        Ok(tx)
    }
}

/// **The right to make the trace's schema, asked before any migration** (Spec
/// 7.13): migration `0089` makes the schema `trace`, which needs `CREATE` on
/// the database. A role without it is refused here, so that nothing is half
/// moved. Where the schema stands, nothing is asked.
async fn may_make_the_trace_schema(conn: &mut sqlx::PgConnection) -> anyhow::Result<()> {
    let (refused, database, role): (bool, String, String) = sqlx::query_as(
        "SELECT to_regnamespace('trace') IS NULL \
         AND NOT has_database_privilege(current_database(), 'CREATE'), \
         current_database()::text, current_user::text",
    )
    .fetch_one(conn)
    .await?;
    if refused {
        // Always quoted, as an SQL identifier is.
        let quoted = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
        let (database, role) = (quoted(&database), quoted(&role));
        anyhow::bail!(
            "the database role {role} may not make a schema in the database {database}, and this \
             version keeps the trace in a schema of its own. Nothing was changed. As the \
             database's owner or superuser run: GRANT CREATE ON DATABASE {database} TO {role};"
        );
    }
    Ok(())
}
