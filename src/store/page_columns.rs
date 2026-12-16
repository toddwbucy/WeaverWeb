//! conforms: web-a-columns-place-and-width-are-kept-per-person
//!
//! **The agent page's columns, kept per person** (Spec 6.3, act 3a;
//! migration `0074`, and `0075` for act 3b's Details column): each change a person makes is one row, and the latest
//! row of a person and page is the layout drawn. A row is never changed.
//! What a layout may hold is the surface's (`surfaces::agent_columns`);
//! the store keeps what it is given and its CHECKs refuse anything else.

use sqlx::Row;

use crate::store::Store;

/// The one page whose columns are kept here today.
pub const AGENT_PAGE: &str = "agent";

/// **A layout as stored**: the order of the columns, named and
/// comma-joined (three in a row kept before `0075`, four since), each side
/// column's width in pixels where it has one,
/// whether each is folded, and the side columns in the order last opened,
/// the most recent last, named and comma-joined (empty where none was).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLayout {
    pub arrangement: String,
    pub tables_width: Option<i32>,
    pub chat_width: Option<i32>,
    pub details_width: Option<i32>,
    pub tables_folded: bool,
    pub chat_folded: bool,
    pub details_folded: bool,
    pub opened: String,
}

const LATEST: &str = "SELECT arrangement, tables_width, chat_width, details_width, \
     tables_folded, chat_folded, details_folded, opened FROM agent_page_columns WHERE person_id = $1 AND page = $2 \
     ORDER BY layout_seq DESC LIMIT 1";

fn layout_of(r: &sqlx::postgres::PgRow) -> anyhow::Result<StoredLayout> {
    Ok(StoredLayout {
        arrangement: r.try_get("arrangement")?,
        tables_width: r.try_get("tables_width")?,
        chat_width: r.try_get("chat_width")?,
        details_width: r.try_get("details_width")?,
        tables_folded: r.try_get("tables_folded")?,
        chat_folded: r.try_get("chat_folded")?,
        details_folded: r.try_get("details_folded")?,
        opened: r.try_get("opened")?,
    })
}

impl Store {
    /// **A person's layout of a page**, its latest row, or none where the
    /// person has kept none.
    pub async fn page_columns(
        &self,
        person: &str,
        page: &str,
    ) -> anyhow::Result<Option<StoredLayout>> {
        sqlx::query(LATEST)
            .bind(person)
            .bind(page)
            .fetch_optional(&self.pool)
            .await?
            .as_ref()
            .map(layout_of)
            .transpose()
    }

    /// **A person's change to a page's columns**, read and written as one
    /// (the Planner's review of #454): under a lock of the person's and the
    /// page's own, held to the commit, the latest row is read, `change`
    /// answers the row to keep from it or none, and that row is inserted.
    /// Two changes at once are taken one after the other, so neither is
    /// lost. The row kept, or none where `change` kept none.
    pub async fn change_page_columns<F>(
        &self,
        person: &str,
        page: &str,
        change: F,
    ) -> anyhow::Result<Option<StoredLayout>>
    where
        F: FnOnce(Option<StoredLayout>) -> Option<StoredLayout>,
    {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('agent_page_columns ' || $1 || ' ' || $2, 0))",
        )
        .bind(person)
        .bind(page)
        .execute(&mut *tx)
        .await?;
        let latest = sqlx::query(LATEST)
            .bind(person)
            .bind(page)
            .fetch_optional(&mut *tx)
            .await?
            .as_ref()
            .map(layout_of)
            .transpose()?;
        let Some(next) = change(latest) else {
            tx.rollback().await?;
            return Ok(None);
        };
        sqlx::query(
            "INSERT INTO agent_page_columns (person_id, page, arrangement, tables_width, \
             chat_width, details_width, tables_folded, chat_folded, details_folded, opened) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(person)
        .bind(page)
        .bind(&next.arrangement)
        .bind(next.tables_width)
        .bind(next.chat_width)
        .bind(next.details_width)
        .bind(next.tables_folded)
        .bind(next.chat_folded)
        .bind(next.details_folded)
        .bind(&next.opened)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(next))
    }
}
