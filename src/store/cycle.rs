//! **What the data cycle reads of the install** (Spec 6.5, act b; 7.9's
//! records of the move): the agent's latest answered Install state, the
//! version laid it was judged against, each table's rows sent, and the
//! values of the rows sent of the named tables. Weaver Web holds no copy of
//! the agent's state: a count is what these records say.

use sqlx::Row;

use crate::store::{AgentId, Store};

/// **The latest answered install.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub first_record: String,
    /// The version laid the install's rows were judged against.
    pub laid_version_id: String,
    /// Each table sent, by name, with its rows sent, in the order sent.
    pub tables: Vec<(String, i32)>,
}

impl Store {
    /// **The agent's latest answered install**, or none where no install of
    /// its was answered.
    pub async fn cycle_installed(&self, agent: &AgentId) -> anyhow::Result<Option<Installed>> {
        let Some(row) = sqlx::query(
            "SELECT i.first_record, i.laid_version_id FROM state_install i \
             JOIN state_install_answer a USING (first_record) \
             WHERE i.agent_id = $1 ORDER BY a.answered_at DESC, i.asked_at DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let first_record: String = row.get("first_record");
        let tables = sqlx::query(
            "SELECT key, table_rows FROM state_install_entry \
             WHERE first_record = $1 AND table_rows IS NOT NULL ORDER BY ordinal",
        )
        .bind(&first_record)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.get("key"), r.get("table_rows")))
        .collect();
        Ok(Some(Installed {
            first_record,
            laid_version_id: row.get("laid_version_id"),
            tables,
        }))
    }

    /// **The routes the agent's last install of them sent**, in the order
    /// sent: an answered Install state or an answered install of the tables
    /// alone, whichever came last. None where no record holds one.
    pub async fn routes_installed(&self, agent: &AgentId) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "WITH sent AS ( \
               SELECT i.first_record, i.asked_at, a.answered_at, s.place, s.row_id, s.row_version \
               FROM state_install i JOIN state_install_answer a USING (first_record) \
               JOIN state_install_row s USING (first_record) \
               WHERE i.agent_id = $1 AND s.table_name = $2 \
               UNION ALL \
               SELECT i.first_record, i.asked_at, a.answered_at, s.place, s.row_id, s.row_version \
               FROM tables_install i JOIN tables_install_answer a USING (first_record) \
               JOIN tables_install_row s USING (first_record) \
               WHERE i.agent_id = $1 AND s.table_name = $2) \
             SELECT r.value FROM sent JOIN state_row r \
             ON r.row_id = sent.row_id AND r.version = sent.row_version \
             WHERE r.value IS NOT NULL AND sent.first_record = (SELECT first_record FROM sent \
               ORDER BY answered_at DESC, asked_at DESC LIMIT 1) ORDER BY sent.place",
        )
        .bind(agent.as_str())
        .bind(crate::schema_file::fixed::ROUTES)
        .fetch_all(&self.pool)
        .await?)
    }

    /// **The values of the rows an install sent of `tables`**, as the row
    /// versions sent hold them, each with its table, in each table's order
    /// sent. A version that removes its row holds no value and is left out.
    pub async fn cycle_rows_sent(
        &self,
        first_record: &str,
        tables: &[&str],
    ) -> anyhow::Result<Vec<(String, String)>> {
        let rows = sqlx::query(
            "SELECT s.table_name, r.value FROM state_install_row s \
             JOIN state_row r ON r.row_id = s.row_id AND r.version = s.row_version \
             WHERE s.first_record = $1 AND s.table_name = ANY($2) AND r.value IS NOT NULL \
             ORDER BY s.table_name, s.place",
        )
        .bind(first_record)
        .bind(tables)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.get("table_name"), r.get("value")))
            .collect())
    }
}
