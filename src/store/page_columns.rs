//! conforms: web-a-columns-place-and-width-are-kept-per-person
//!
//! **The agent page's columns, kept per person** (Spec 6.3, act 3a;
//! migration `0074`): each change a person makes is one row, and the latest
//! row of a person and page is the layout drawn. A row is never changed.
//! What a layout may hold is the surface's (`surfaces::agent_columns`);
//! the store keeps what it is given and its CHECKs refuse anything else.

use sqlx::Row;

use crate::store::Store;

/// The one page whose columns are kept here today.
pub const AGENT_PAGE: &str = "agent";

/// **A layout as stored**: the order of the three columns, named and
/// comma-joined, each side column's width in pixels where it has one,
/// whether each is folded, and the side columns in the order last opened,
/// the most recent last, named and comma-joined (empty where none was).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLayout {
    pub arrangement: String,
    pub tables_width: Option<i32>,
    pub chat_width: Option<i32>,
    pub tables_folded: bool,
    pub chat_folded: bool,
    pub opened: String,
}

impl Store {
    /// **A person's layout of a page**, its latest row, or none where the
    /// person has kept none.
    pub async fn page_columns(
        &self,
        person: &str,
        page: &str,
    ) -> anyhow::Result<Option<StoredLayout>> {
        let row = sqlx::query(
            "SELECT arrangement, tables_width, chat_width, tables_folded, chat_folded, opened \
             FROM agent_page_columns WHERE person_id = $1 AND page = $2 \
             ORDER BY layout_seq DESC LIMIT 1",
        )
        .bind(person)
        .bind(page)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(StoredLayout {
                arrangement: r.try_get("arrangement")?,
                tables_width: r.try_get("tables_width")?,
                chat_width: r.try_get("chat_width")?,
                tables_folded: r.try_get("tables_folded")?,
                chat_folded: r.try_get("chat_folded")?,
                opened: r.try_get("opened")?,
            })
        })
        .transpose()
    }

    /// **A person's change to a page's columns**, one new row.
    pub async fn keep_page_columns(
        &self,
        person: &str,
        page: &str,
        layout: &StoredLayout,
    ) -> anyhow::Result<()> {
        sqlx::query(
            "INSERT INTO agent_page_columns (person_id, page, arrangement, tables_width, \
             chat_width, tables_folded, chat_folded, opened) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(person)
        .bind(page)
        .bind(&layout.arrangement)
        .bind(layout.tables_width)
        .bind(layout.chat_width)
        .bind(layout.tables_folded)
        .bind(layout.chat_folded)
        .bind(&layout.opened)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
