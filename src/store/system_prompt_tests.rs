//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The system prompt's saved versions** (`src/store/system_prompt.rs`,
//! migration `0064`; Spec 6.3, 7.5): a save lands as the next version with
//! its person, time and digest, an edit is a new version, a stale or
//! unchanged save writes nothing, the session and the grant carrying
//! `seed` are re-checked inside the write, and the table refuses an
//! update, a delete and a truncate. Each test runs on a store of its own
//! with the verbs' rig: an admin, the agent `karl`, and `bea` holding
//! `operator` on it. No name is a real one.

use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::store::loop_object_tests::session_of;
use crate::store::system_prompt::{ACTION, SaveOutcome, shipped_default};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// `person`'s save of `text` over the version `read`, with its first
/// record, its `failed` outcome written where it did not land.
pub(crate) async fn save(
    s: &Store,
    person: &str,
    agent: &AgentId,
    read: i64,
    text: &str,
) -> (String, SaveOutcome) {
    let draft_id = s.mint_key("sp").await.unwrap();
    let first = s.system_prompt_save_first(person, &draft_id).await.unwrap();
    let session = session_of(s, person).await;
    let saved = s
        .save_system_prompt(session, person, agent, &draft_id, text, read, &first)
        .await
        .unwrap();
    if !matches!(saved, SaveOutcome::Done(_)) {
        let _ = s.audit_outcome(&first, false).await;
    }
    (first, saved)
}

/// **The shipped default is the brief's text**, two lines, ASCII, with no
/// line break after the last.
///
/// Perturbation (measured 2026-12-09): keep the file's last line break,
/// and the text ends in one.
#[test]
fn the_shipped_default_is_the_briefs_text() {
    assert_eq!(
        shipped_default(),
        "You are a helpful assistant. Answer each request clearly and briefly.\n\
         If you do not know, say so. Do not invent facts."
    );
}

/// **A save lands as the next version and an edit is a new one** (Spec
/// 6.3): each with its person, its digest and its length, the newest read
/// back; a save over an older version than the newest is stale, and one of
/// the newest's text unchanged, neither written, each with its `failed`
/// outcome; each landed save's first record names its row and has its `ok`
/// outcome.
///
/// Perturbations (measured 2026-12-09): drop the version's check, and the
/// stale save lands as version 3; drop the unchanged check, and the same
/// text lands again.
#[tokio::test]
async fn a_save_lands_as_the_next_version_and_an_edit_is_a_new_one() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert_eq!(s.system_prompt_latest(&karl).await.unwrap(), None);
    let (first, saved) = save(&s, &o.bea, &karl, 0, "Be brief.").await;
    assert_eq!(saved, SaveOutcome::Done(1));
    let (_, saved) = save(&s, &o.bea, &karl, 1, "Be brief.\nBe kind.").await;
    assert_eq!(saved, SaveOutcome::Done(2));
    let latest = s.system_prompt_latest(&karl).await.unwrap().unwrap();
    assert_eq!(latest.version, 2);
    assert_eq!(latest.text, "Be brief.\nBe kind.");
    assert_eq!(latest.sha256, sha256_hex(b"Be brief.\nBe kind."));
    assert_eq!(latest.bytes as usize, "Be brief.\nBe kind.".len());
    assert_eq!(latest.person_id, o.bea);
    assert_eq!(
        s.system_prompt_version_of(&karl, &sha256_hex(b"Be brief."), 2)
            .await
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        s.system_prompt_version_of(&karl, &"0".repeat(64), 2)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        save(&s, &o.bea, &karl, 1, "Be terse.").await.1,
        SaveOutcome::Stale
    );
    assert_eq!(
        save(&s, &o.bea, &karl, 2, "Be brief.\nBe kind.").await.1,
        SaveOutcome::Unchanged
    );
    let versions: Vec<i64> = sqlx::query_scalar(
        "SELECT version FROM system_prompt WHERE agent_id = $1 ORDER BY version",
    )
    .bind(karl.as_str())
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(versions, vec![1, 2]);
    let records: Vec<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT a.target_kind, a.target_id, o.outcome FROM audit a \
         JOIN audit o ON o.answers = a.audit_id \
         WHERE a.action = $1 AND a.answers IS NULL ORDER BY a.at, a.audit_id",
    )
    .bind(ACTION)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let outcomes: Vec<&str> = records.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(outcomes, ["ok", "ok", "failed", "failed"], "{records:?}");
    assert!(
        records
            .iter()
            .all(|r| r.0 == "system_prompt"
                && r.1.as_deref().is_some_and(|id| id.starts_with("sp-")))
    );
    let named: String =
        sqlx::query_scalar("SELECT first_record FROM system_prompt WHERE version = 1")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(named, first);
}

/// **The save re-checks the session and the grant carrying `seed`** inside
/// its transaction: an observer, whose role never carries `seed`, and a
/// person whose grant was removed, write nothing.
///
/// Perturbation (measured 2026-12-09): check any grant rather than one
/// carrying `seed`, and the observer's save lands.
#[tokio::test]
async fn a_save_rechecks_the_grant_carrying_seed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (cay, _) = crate::admin_tests::signed_in(
        &o.rig.app,
        &s,
        &mut crate::passkeys_tests::authenticator(),
        "cay",
    )
    .await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    assert_eq!(
        save(&s, &cay, &karl, 0, "Be brief.").await.1,
        SaveOutcome::AuthorityGone
    );
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    assert_eq!(
        save(&s, &o.bea, &karl, 0, "Be brief.").await.1,
        SaveOutcome::AuthorityGone
    );
    assert_eq!(s.system_prompt_latest(&karl).await.unwrap(), None);
}

/// **The saved versions are append-only** (migration `0064`): an update,
/// a delete and a truncate are each refused by the table's triggers.
///
/// Perturbation (measured 2026-12-09): drop the row trigger, and the
/// update changes the text.
#[tokio::test]
async fn the_saved_versions_are_append_only() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert_eq!(
        save(&s, &o.bea, &karl, 0, "Be brief.").await.1,
        SaveOutcome::Done(1)
    );
    for statement in [
        "UPDATE system_prompt SET text = 'Be loud.', sha256 = encode(sha256('Be loud.'), 'hex'), bytes = 8",
        "DELETE FROM system_prompt",
        "TRUNCATE system_prompt",
    ] {
        let refused = sqlx::query(statement).execute(&s.pool).await.unwrap_err();
        assert!(
            refused.to_string().contains("append-only"),
            "{statement}: {refused}"
        );
    }
    let latest = s.system_prompt_latest(&karl).await.unwrap().unwrap();
    assert_eq!(latest.text, "Be brief.");
}
