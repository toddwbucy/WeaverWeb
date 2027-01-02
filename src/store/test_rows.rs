//! Rows the tests write: a person's open session and a saved loop, each
//! through the store as a surface writes them.

use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};

/// The open session of `person`, by its row.
pub(crate) async fn session_of(s: &Store, person: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 AND closed_at IS NULL \
         ORDER BY session_id DESC LIMIT 1",
    )
    .bind(person)
    .fetch_one(&s.pool)
    .await
    .expect("the person's session")
}

/// A save through the store, as the page's own write makes it.
pub(crate) async fn saved(s: &Store, person: &str, agent: &AgentId, read: i32, text: &str) {
    let loop_id = s.mint_key("lp").await.unwrap();
    let first = s.loop_save_first(person, &loop_id, text).await.unwrap();
    let session = session_of(s, person).await;
    let done = s
        .save_loop(session, person, agent, read, &loop_id, text, &first)
        .await
        .unwrap();
    assert!(matches!(done, Saved::Done { .. }), "{done:?}");
}
