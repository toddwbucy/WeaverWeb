//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **An agent's prepared state** (`src/store/state.rs`, migration `0068`;
//! Spec 6.4): an entry declared, revised and retired as versions, at most
//! 32 live and one live per key; a person's draft landing over the head it
//! was made over and answering a moved head; Claude Code's write landing
//! over the head and held otherwise, a held change confirmed over the head
//! the person saw or discarded; the grant carrying `seed` re-checked inside
//! each write; a seed's record holding digests and sizes alone; and every
//! table append-only. The person tests run on the verbs' rig (an admin, the
//! agent `karl`, `bea` holding `operator`); Claude Code's on the
//! conversation's rig, over a turn a fake `weaver-claude` ran. No name is a
//! real one.

use axum::http::StatusCode;

use crate::claude_code_tests::say;
use crate::claude_conversation_tests::{Turns, ended, rigged};
use crate::host;
use crate::state_value::{ENTRIES_MOST, Shape, written};
use crate::store::audit::Target;
use crate::store::state::{
    self, CONFIRM, DECLARE, DISCARD, DRAFT, FromClaude, PersonSource, RETIRE, REVISE, Revision,
    Source, Wrote,
};
use crate::store::test_rows::session_of;
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// `person` declares `key` on `agent`, with its first record; the entry's
/// identity and the outcome.
pub(crate) async fn declare(
    s: &Store,
    person: &str,
    agent: &AgentId,
    key: &str,
    shape: Shape,
) -> (String, Wrote) {
    let entry_id = s.mint_key("se").await.unwrap();
    let first = s
        .state_first(person, Target::StateEntry(&entry_id), DECLARE)
        .await
        .unwrap();
    let wrote = s
        .declare_state_entry(
            session_of(s, person).await,
            person,
            agent,
            &entry_id,
            key,
            &format!("What {key} holds."),
            shape,
            &first,
        )
        .await
        .unwrap();
    failed_unless_done(s, &first, &wrote).await;
    (entry_id, wrote)
}

/// The `failed` outcome a caller writes where the write did not land.
async fn failed_unless_done(s: &Store, first: &str, wrote: &Wrote) {
    if !matches!(wrote, Wrote::Done(_)) {
        s.audit_outcome(first, false).await.unwrap();
    }
}

pub(crate) async fn revise(
    s: &Store,
    person: &str,
    agent: &AgentId,
    entry_id: &str,
    read: i64,
    change: Revision<'_>,
) -> Wrote {
    let action = match change {
        Revision::Revise { .. } => REVISE,
        Revision::Retire => RETIRE,
    };
    let first = s
        .state_first(person, Target::StateEntry(entry_id), action)
        .await
        .unwrap();
    let wrote = s
        .revise_state_entry(
            session_of(s, person).await,
            person,
            agent,
            entry_id,
            read,
            change,
            &first,
        )
        .await
        .unwrap();
    failed_unless_done(s, &first, &wrote).await;
    wrote
}

/// `person` saves `text` as `entry_id`'s value over the draft version
/// `read`, with its first record; the first record and the outcome.
pub(crate) async fn save(
    s: &Store,
    person: &str,
    agent: &AgentId,
    entry_id: &str,
    read: i64,
    text: &str,
    source: PersonSource,
) -> (String, Wrote) {
    let draft_id = s.mint_key("sd").await.unwrap();
    let first = s
        .state_first(person, Target::StateDraft(&draft_id), DRAFT)
        .await
        .unwrap();
    let wrote = s
        .save_state_draft(
            session_of(s, person).await,
            person,
            agent,
            entry_id,
            &draft_id,
            &written(text).unwrap(),
            source,
            read,
            &first,
        )
        .await
        .unwrap();
    failed_unless_done(s, &first, &wrote).await;
    (first, wrote)
}

/// Each first record of `action` with its outcome, oldest first: target
/// kind, target and outcome.
async fn records_of(s: &Store, action: &str) -> Vec<(String, Option<String>, String)> {
    sqlx::query_as(
        "SELECT a.target_kind, a.target_id, o.outcome FROM audit a \
         JOIN audit o ON o.answers = a.audit_id \
         WHERE a.action = $1 AND a.answers IS NULL ORDER BY a.at, a.audit_id",
    )
    .bind(action)
    .fetch_all(&s.pool)
    .await
    .unwrap()
}

fn keys(entries: &[state::Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.key.as_str()).collect()
}

/// **An entry is declared, revised and retired as versions** (Spec 6.4):
/// a declared entry is version 1 and live; a second live entry of its key
/// is refused; a revision over an older version is stale and one changing
/// nothing is refused, each with its `failed` outcome; a revision is the
/// next version with the same key; a retired entry leaves the live list
/// and takes no further revision; its key is then free for a new entry.
/// The live list is in the order first declared, a revision moving
/// nothing. Each landed write's first record names its entry under the
/// kind `state_entry`.
///
/// Perturbations (measured 2026-12-10): drop the key's check, and the
/// second `verbs` is declared; drop the version's check, and the revision
/// over version 1 is answered unchanged, not stale; read the list by newest version's time, and the revised
/// entry moves to the end.
#[tokio::test]
async fn an_entry_is_declared_revised_and_retired_as_versions() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (verbs, wrote) = declare(&s, &o.bea, &karl, "verbs", Shape::List).await;
    assert_eq!(wrote, Wrote::Done(1));
    let (notes, wrote) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    assert_eq!(wrote, Wrote::Done(1));
    assert_eq!(
        declare(&s, &o.bea, &karl, "verbs", Shape::Text).await.1,
        Wrote::KeyTaken
    );
    let revised = Revision::Revise {
        sentence: "The verbs the agent may run.",
        shape: Shape::AnyJson,
    };
    assert_eq!(
        revise(&s, &o.bea, &karl, &verbs, 1, revised).await,
        Wrote::Done(2)
    );
    assert_eq!(
        revise(&s, &o.bea, &karl, &verbs, 1, revised).await,
        Wrote::Stale(2)
    );
    assert_eq!(
        revise(&s, &o.bea, &karl, &verbs, 2, revised).await,
        Wrote::Unchanged
    );
    let live = s.state_entries(&karl).await.unwrap();
    assert_eq!(keys(&live), ["verbs", "notes"]);
    assert_eq!(live[0].version, 2);
    assert_eq!(live[0].sentence, "The verbs the agent may run.");
    assert_eq!(live[0].shape, Shape::AnyJson);
    assert_eq!(live[0].person_id, o.bea);
    assert_eq!(
        revise(&s, &o.bea, &karl, &notes, 1, Revision::Retire).await,
        Wrote::Done(2)
    );
    assert_eq!(keys(&s.state_entries(&karl).await.unwrap()), ["verbs"]);
    assert_eq!(
        revise(&s, &o.bea, &karl, &notes, 2, Revision::Retire).await,
        Wrote::Unknown
    );
    let (again, wrote) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    assert_eq!(wrote, Wrote::Done(1));
    assert_ne!(again, notes);
    assert_eq!(
        keys(&s.state_entries(&karl).await.unwrap()),
        ["verbs", "notes"]
    );
    let declared = records_of(&s, DECLARE).await;
    let outcomes: Vec<&str> = declared.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(outcomes, ["ok", "ok", "failed", "ok"], "{declared:?}");
    assert!(declared.iter().all(|r| r.0 == "state_entry"
        && r.1.as_deref().is_some_and(|id| id.starts_with("se-"))));
    let revisions: Vec<String> = records_of(&s, REVISE)
        .await
        .into_iter()
        .map(|r| r.2)
        .collect();
    assert_eq!(revisions, ["ok", "failed", "failed"]);
    let retired: Vec<String> = records_of(&s, RETIRE)
        .await
        .into_iter()
        .map(|r| r.2)
        .collect();
    assert_eq!(retired, ["ok", "failed"]);
}

/// **At most 32 live entries an agent declares** (WeaverAgent's planned
/// seed bound, the Planner's word of 2026-12-10): the 33rd is refused, and
/// a retired entry frees its place.
///
/// Perturbation (measured 2026-12-10): count every version rather than the
/// live entries, and the first retire-then-declare is refused.
#[tokio::test]
async fn at_most_32_entries_are_live() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let mut first = String::new();
    for n in 0..ENTRIES_MOST {
        let (id, wrote) = declare(&s, &o.bea, &karl, &format!("k{n}"), Shape::Text).await;
        assert_eq!(wrote, Wrote::Done(1), "k{n}");
        if n == 0 {
            first = id;
        }
    }
    assert_eq!(
        declare(&s, &o.bea, &karl, "one more", Shape::Text).await.1,
        Wrote::Full
    );
    assert_eq!(
        revise(&s, &o.bea, &karl, &first, 1, Revision::Retire).await,
        Wrote::Done(2)
    );
    assert_eq!(
        declare(&s, &o.bea, &karl, "one more", Shape::Text).await.1,
        Wrote::Done(1)
    );
    assert_eq!(s.state_entries(&karl).await.unwrap().len(), ENTRIES_MOST);
}

/// **A person's draft lands over the head it was made over** (Spec 6.4):
/// the value kept in the board's spelling with its digest and length, each
/// save the next version with its source and its first record; a save over
/// a moved head answers the head now and writes nothing; a value the same
/// as the head's is refused; a value not of the entry's shape is refused;
/// a retired entry takes no draft. Each refusal has its `failed` outcome,
/// and no record carries a value.
///
/// Perturbations (measured 2026-12-10): drop the head's check, and the save
/// over version 1 lands as version 3; drop the shape's check, and the
/// number lands on the text entry.
#[tokio::test]
async fn a_draft_lands_over_its_head_and_a_moved_head_answers_it() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (verbs, _) = declare(&s, &o.bea, &karl, "verbs", Shape::List).await;
    let (first, wrote) = save(
        &s,
        &o.bea,
        &karl,
        &verbs,
        0,
        "[ \"halt\" ]",
        PersonSource::Typed,
    )
    .await;
    assert_eq!(wrote, Wrote::Done(1));
    let (_, wrote) = save(
        &s,
        &o.bea,
        &karl,
        &verbs,
        1,
        "[\"halt\",\"start\"]",
        PersonSource::File,
    )
    .await;
    assert_eq!(wrote, Wrote::Done(2));
    let head = s.state_draft_head(&verbs).await.unwrap().unwrap();
    assert_eq!(head.version, 2);
    assert_eq!(head.value, "[\"halt\",\"start\"]");
    assert_eq!(
        head.sha256,
        written("[\"halt\",\"start\"]").unwrap().sha256()
    );
    assert_eq!(head.bytes as usize, head.value.len());
    assert_eq!(head.source, Source::File);
    assert_eq!(head.turn_id, None);
    assert_eq!(head.person_id, o.bea);
    let one = s.state_draft_version(&verbs, 1).await.unwrap().unwrap();
    assert_eq!(
        (one.value.as_str(), one.source),
        ("[\"halt\"]", Source::Typed)
    );
    assert_eq!(
        save(
            &s,
            &o.bea,
            &karl,
            &verbs,
            1,
            "[\"stop\"]",
            PersonSource::Typed
        )
        .await
        .1,
        Wrote::Stale(2)
    );
    assert_eq!(
        save(
            &s,
            &o.bea,
            &karl,
            &verbs,
            2,
            "[ \"halt\", \"start\" ]",
            PersonSource::Typed
        )
        .await
        .1,
        Wrote::Unchanged
    );
    assert_eq!(
        save(&s, &o.bea, &karl, &verbs, 2, "7", PersonSource::Typed)
            .await
            .1,
        Wrote::Misfit
    );
    assert_eq!(
        revise(&s, &o.bea, &karl, &verbs, 1, Revision::Retire).await,
        Wrote::Done(2)
    );
    assert_eq!(
        save(
            &s,
            &o.bea,
            &karl,
            &verbs,
            2,
            "[\"stop\"]",
            PersonSource::Typed
        )
        .await
        .1,
        Wrote::Unknown
    );
    let drafts = records_of(&s, DRAFT).await;
    let outcomes: Vec<&str> = drafts.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(
        outcomes,
        ["ok", "ok", "failed", "failed", "failed", "failed"],
        "{drafts:?}"
    );
    assert!(drafts.iter().all(|r| r.0 == "state_draft"
        && r.1.as_deref().is_some_and(|id| id.starts_with("sd-"))));
    let named: String =
        sqlx::query_scalar("SELECT first_record FROM state_draft WHERE version = 1")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(named, first);
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE row_to_json(audit)::text LIKE '%halt%'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(leaked, 0, "a value entered a record");
}

/// **Each write re-checks the grant carrying `seed`** inside its
/// transaction: an observer, whose role never carries it, and a person
/// whose grant was removed, declare, revise and save nothing.
///
/// Perturbation (measured 2026-12-10): check any grant rather than one
/// carrying `seed`, and the observer's declaring lands.
#[tokio::test]
async fn each_write_rechecks_the_grant_carrying_seed() {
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
        declare(&s, &cay, &karl, "verbs", Shape::List).await.1,
        Wrote::AuthorityGone
    );
    let (verbs, _) = declare(&s, &o.bea, &karl, "verbs", Shape::List).await;
    assert_eq!(
        save(&s, &cay, &karl, &verbs, 0, "[]", PersonSource::Typed)
            .await
            .1,
        Wrote::AuthorityGone
    );
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    assert_eq!(
        revise(&s, &o.bea, &karl, &verbs, 1, Revision::Retire).await,
        Wrote::AuthorityGone
    );
    assert_eq!(
        save(&s, &o.bea, &karl, &verbs, 0, "[]", PersonSource::Typed)
            .await
            .1,
        Wrote::AuthorityGone
    );
    assert_eq!(s.state_draft_head(&verbs).await.unwrap(), None);
    assert_eq!(s.state_entries(&karl).await.unwrap().len(), 1);
}

/// The conversation's rig with one turn ended, `ada` an admin holding
/// `operator` on karl: the store, karl, ada and the turn.
async fn one_turn() -> Option<(crate::claude_code_tests::Rig, AgentId, String, String)> {
    let turns = Turns::new();
    let (rig, karl) = rigged(&turns).await?;
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    let turn_id: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    Some((rig, karl, ada, turn_id))
}

/// Claude Code's write of `text` over `base`, in its own transaction.
pub(crate) async fn from_claude(
    s: &Store,
    karl: &AgentId,
    entry_id: &str,
    base: i64,
    text: &str,
    turn_id: &str,
    person: &str,
) -> FromClaude {
    let draft_id = s.mint_key("sd").await.unwrap();
    let held_id = s.mint_key("sh").await.unwrap();
    let mut tx = s.pool.begin().await.unwrap();
    let made = state::from_claude_in(
        &mut tx,
        karl,
        entry_id,
        base,
        &written(text).unwrap(),
        turn_id,
        person,
        &draft_id,
        &held_id,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    made
}

async fn held_act(
    s: &Store,
    person: &str,
    karl: &AgentId,
    held_id: &str,
    confirm: Option<i64>,
) -> (String, Wrote) {
    let action = if confirm.is_some() { CONFIRM } else { DISCARD };
    let first = s
        .state_first(person, Target::StateHeld(held_id), action)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let wrote = match confirm {
        Some(read) => {
            let draft_id = s.mint_key("sd").await.unwrap();
            s.confirm_state_held(session, person, karl, held_id, read, &draft_id, &first)
                .await
                .unwrap()
        }
        None => s
            .discard_state_held(session, person, karl, held_id, &first)
            .await
            .unwrap(),
    };
    failed_unless_done(s, &first, &wrote).await;
    (first, wrote)
}

/// **Claude Code's write lands over the head it read and is held
/// otherwise** (Spec 6.4; the operator's rule of 2026-12-10): made over the
/// head, it is the next version, source `claude`, naming its turn and the
/// turn's person, with no first record of its own; made over a head it did
/// not read, it is held with the head then standing and lands nothing. A
/// person's confirm over a head other than the one standing is stale; over
/// the head standing it lands the held value as the next version, naming
/// the turn and the confirm's record, and the change is no longer open; a
/// change acted on takes no second act. A discard lands nothing. A value
/// not of the entry's shape, and an entry not live, are refused.
///
/// Perturbations (measured 2026-12-10): land a write whatever head it was
/// made over, and the second write is version 2, not held; drop the
/// confirm's head check, and the confirm over version 0 lands.
#[tokio::test]
async fn claude_codes_write_lands_over_its_head_and_is_held_otherwise() {
    let Some((rig, karl, ada, turn_id)) = one_turn().await else {
        return;
    };
    let s = rig.store().clone();
    let (notes, _) = declare(&s, &ada, &karl, "notes", Shape::Text).await;
    assert_eq!(
        from_claude(&s, &karl, &notes, 0, "\"first\"", &turn_id, &ada).await,
        FromClaude::Landed(1)
    );
    let head = s.state_draft_head(&notes).await.unwrap().unwrap();
    assert_eq!(head.source, Source::Claude);
    assert_eq!(head.turn_id.as_deref(), Some(turn_id.as_str()));
    assert_eq!(head.person_id, ada);
    let record: Option<String> =
        sqlx::query_scalar("SELECT first_record FROM state_draft WHERE entry_id = $1")
            .bind(&notes)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(record, None);
    let FromClaude::Held(held) =
        from_claude(&s, &karl, &notes, 0, "\"second\"", &turn_id, &ada).await
    else {
        panic!("a write over a head it did not read was not held");
    };
    assert_eq!(
        s.state_draft_head(&notes).await.unwrap().unwrap().version,
        1
    );
    let open = s.state_held_open(&karl).await.unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].base, open[0].head_then), (0, 1));
    assert_eq!(open[0].value, "\"second\"");
    assert_eq!(
        held_act(&s, &ada, &karl, &held, Some(0)).await.1,
        Wrote::Stale(1)
    );
    let (first, wrote) = held_act(&s, &ada, &karl, &held, Some(1)).await;
    assert_eq!(wrote, Wrote::Done(2));
    let head = s.state_draft_head(&notes).await.unwrap().unwrap();
    assert_eq!(
        (head.value.as_str(), head.source),
        ("\"second\"", Source::Claude)
    );
    let record: Option<String> = sqlx::query_scalar(
        "SELECT first_record FROM state_draft WHERE entry_id = $1 AND version = 2",
    )
    .bind(&notes)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(record.as_deref(), Some(first.as_str()));
    assert!(s.state_held_open(&karl).await.unwrap().is_empty());
    assert_eq!(
        held_act(&s, &ada, &karl, &held, Some(2)).await.1,
        Wrote::Unknown
    );
    let FromClaude::Held(other) =
        from_claude(&s, &karl, &notes, 1, "\"third\"", &turn_id, &ada).await
    else {
        panic!("held");
    };
    assert_eq!(
        held_act(&s, &ada, &karl, &other, None).await.1,
        Wrote::Done(0)
    );
    assert_eq!(
        s.state_draft_head(&notes).await.unwrap().unwrap().version,
        2
    );
    assert!(s.state_held_open(&karl).await.unwrap().is_empty());
    assert_eq!(
        from_claude(&s, &karl, &notes, 2, "3", &turn_id, &ada).await,
        FromClaude::Misfit
    );
    assert_eq!(
        from_claude(&s, &karl, "se-0000000000000000", 0, "\"x\"", &turn_id, &ada).await,
        FromClaude::Unknown
    );
    let confirms: Vec<String> = records_of(&s, CONFIRM)
        .await
        .into_iter()
        .map(|r| r.2)
        .collect();
    assert_eq!(confirms, ["failed", "ok", "failed"]);
    let discards = records_of(&s, DISCARD).await;
    assert_eq!(discards.len(), 1);
    assert_eq!(discards[0].0, "state_held");
    assert!(
        discards[0]
            .1
            .as_deref()
            .is_some_and(|id| id.starts_with("sh-"))
    );
}

/// **A confirmed held change's draft names the person who confirmed it**
/// (Spec 6.4; #425), beside its turn and the confirm's record, not the
/// person whose turn it was.
///
/// Perturbation: in `Store::confirm_state_held`, give the draft the turn's
/// person, and the head names ada.
#[tokio::test]
async fn a_confirmed_changes_draft_names_the_person_who_confirmed_it() {
    let Some((rig, karl, ada, turn_id)) = one_turn().await else {
        return;
    };
    let s = rig.store().clone();
    let (bo, _) = rig.admin("bo").await;
    let (notes, _) = declare(&s, &ada, &karl, "notes", Shape::Text).await;
    // Made over a version not the head, so it is held.
    let FromClaude::Held(held) =
        from_claude(&s, &karl, &notes, 1, "\"theirs\"", &turn_id, &ada).await
    else {
        panic!("the write over another head was not held");
    };
    let (first, wrote) = held_act(&s, &bo, &karl, &held, Some(0)).await;
    assert_eq!(wrote, Wrote::Done(1));
    let head = s.state_draft_head(&notes).await.unwrap().unwrap();
    assert_eq!(head.person_id, bo);
    assert_eq!(head.turn_id.as_deref(), Some(turn_id.as_str()));
    let record: Option<String> = sqlx::query_scalar(
        "SELECT first_record FROM state_draft WHERE entry_id = $1 AND version = 1",
    )
    .bind(&notes)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(record, Some(first));
}

/// **A retired entry's held change is offered no more, and a turn's file
/// lands nothing once its person's authority is gone** (Spec 6.4;
/// CodeRabbit on #416): retired, the entry's open change leaves the agent's
/// open list, which the install's held gate and the page read, and its discard is
/// unknown; with the turn's person disabled, a file's item over the head
/// lands no draft and is held nowhere, and the file's row says so.
///
/// Perturbations (measured 2026-12-11): drop the live-entry filter from
/// the open list, and the retired entry's change is still open; drop the
/// turn's authority check, and the item over the head lands as version 2.
#[tokio::test]
async fn a_retired_entrys_held_change_and_a_turn_whose_authority_went_land_nothing() {
    use crate::store::state_proposal::{AUTHORITY_GONE, Item, Outcome, ReadBack, keep_in};
    let Some((rig, karl, ada, turn_id)) = one_turn().await else {
        return;
    };
    let s = rig.store().clone();
    let (notes, _) = declare(&s, &ada, &karl, "notes", Shape::Text).await;
    let (plan, _) = declare(&s, &ada, &karl, "plan", Shape::Text).await;
    assert_eq!(
        from_claude(&s, &karl, &notes, 0, "\"first\"", &turn_id, &ada).await,
        FromClaude::Landed(1)
    );
    let FromClaude::Held(held) =
        from_claude(&s, &karl, &notes, 0, "\"second\"", &turn_id, &ada).await
    else {
        panic!("a write over a head it did not read was not held");
    };
    assert_eq!(s.state_held_open(&karl).await.unwrap().len(), 1);
    assert_eq!(
        revise(&s, &ada, &karl, &notes, 1, Revision::Retire).await,
        Wrote::Done(2)
    );
    assert!(
        s.state_held_open(&karl).await.unwrap().is_empty(),
        "a retired entry's change is open no more"
    );
    assert_eq!(
        held_act(&s, &ada, &karl, &held, None).await.1,
        Wrote::Unknown
    );

    assert_eq!(
        from_claude(&s, &karl, &plan, 0, "\"one\"", &turn_id, &ada).await,
        FromClaude::Landed(1)
    );
    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&ada)
        .execute(&s.pool)
        .await
        .unwrap();
    let mut tx = s.pool.begin().await.unwrap();
    keep_in(
        &mut tx,
        karl.as_str(),
        &turn_id,
        &ReadBack::Items(vec![Item {
            entry: plan.clone(),
            read: 1,
            value: Ok(written("\"two\"").unwrap()),
        }]),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(s.state_draft_head(&plan).await.unwrap().unwrap().version, 1);
    assert!(s.state_held_open(&karl).await.unwrap().is_empty());
    let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
    assert_eq!(
        (said.outcome, said.said.as_str()),
        (Outcome::Refused, AUTHORITY_GONE)
    );
}

/// **A seed's record holds digests and sizes alone, and every table of
/// the prepared state is append-only** (migration `0068`): the record names
/// the prompt's version, digest and length and each entry in the order
/// sent, its answer the save point; an entry or a key twice in one seed is
/// refused; an update, a delete and a truncate of each table are refused.
///
/// Perturbation (measured 2026-12-10): drop the drafts' row trigger, and
/// their update is taken.
#[tokio::test]
async fn a_seeds_record_holds_digests_alone_and_the_tables_are_append_only() {
    let Some((rig, karl, ada, turn_id)) = one_turn().await else {
        return;
    };
    let s = rig.store().clone();
    let (notes, _) = declare(&s, &ada, &karl, "notes", Shape::Text).await;
    let (verbs, _) = declare(&s, &ada, &karl, "verbs", Shape::List).await;
    save(&s, &ada, &karl, &notes, 0, "\"n\"", PersonSource::Typed).await;
    save(&s, &ada, &karl, &verbs, 0, "[]", PersonSource::Typed).await;
    let FromClaude::Held(held) = from_claude(&s, &karl, &notes, 0, "\"m\"", &turn_id, &ada).await
    else {
        panic!("held");
    };
    held_act(&s, &ada, &karl, &held, None).await;
    let first = s
        .audit_first(
            crate::store::audit::Principal::Person {
                person_id: &ada,
                method: crate::store::audit::PersonMethod::Session,
            },
            Target::Agent(karl.as_str()),
            "seed",
        )
        .await
        .unwrap();
    // **By statement**, since no code writes a seed any more.
    let prompt = crate::link::admin_service::sha256_hex(b"Be brief.");
    sqlx::query(
        "INSERT INTO state_seed (first_record, agent_id, person_id, prompt_version, \
         prompt_sha256, prompt_bytes, entries) VALUES ($1, $2, $3, 1, $4, 9, 2)",
    )
    .bind(&first)
    .bind(karl.as_str())
    .bind(&ada)
    .bind(&prompt)
    .execute(&s.pool)
    .await
    .unwrap();
    let entry = async |ordinal: i32, id: &str, key: &str, text: &str| {
        sqlx::query(
            "INSERT INTO state_seed_entry (first_record, ordinal, entry_id, entry_version, \
             draft_version, key, sha256, bytes) VALUES ($1, $2, $3, 1, 1, $4, $5, $6)",
        )
        .bind(&first)
        .bind(ordinal)
        .bind(id)
        .bind(key)
        .bind(written(text).unwrap().sha256())
        .bind(text.len() as i32)
        .execute(&s.pool)
        .await
    };
    entry(0, &verbs, "verbs", "[]").await.unwrap();
    entry(1, &notes, "notes", "\"n\"").await.unwrap();
    for (id, key) in [(&notes, "again"), (&verbs, "notes")] {
        assert!(
            entry(2, id, key, "\"n\"").await.is_err(),
            "an entry or a key sent twice was recorded"
        );
    }
    sqlx::query("INSERT INTO state_seed_answer (first_record, save_point) VALUES ($1, $2)")
        .bind(&first)
        .bind("seeded-1")
        .execute(&s.pool)
        .await
        .unwrap();
    let sent: Vec<(i32, String, String)> = sqlx::query_as(
        "SELECT ordinal, key, sha256 FROM state_seed_entry WHERE first_record = $1 ORDER BY ordinal",
    )
    .bind(&first)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        sent,
        [
            (0, "verbs".to_owned(), written("[]").unwrap().sha256()),
            (1, "notes".to_owned(), written("\"n\"").unwrap().sha256()),
        ]
    );
    for table in [
        "state_entry",
        "state_draft",
        "state_held",
        "state_held_act",
        "state_seed",
        "state_seed_entry",
        "state_seed_answer",
    ] {
        for statement in [
            format!("UPDATE {table} SET first_record = first_record"),
            format!("DELETE FROM {table}"),
            format!("TRUNCATE {table} CASCADE"),
        ] {
            let statement = if table == "state_held" && statement.starts_with("UPDATE") {
                "UPDATE state_held SET base = base".to_owned()
            } else {
                statement
            };
            let refused = sqlx::query(sqlx::AssertSqlSafe(statement.clone()))
                .execute(&s.pool)
                .await
                .unwrap_err()
                .to_string();
            // **The named table's own trigger** (CodeRabbit on #416): a
            // cascade would also fire a child's, so the refusal must name
            // the operation and this table.
            let op = statement.split_whitespace().next().unwrap();
            assert!(
                refused.contains(&format!("append-only: {op} on {table} is refused")),
                "{statement}: {refused}"
            );
        }
    }
}

/// **The tables hold their own rules** (migration `0068`): a draft whose
/// digest or length is not its value's, a draft of Claude Code's naming no
/// turn, a person's draft with no first record, a key past 255 bytes and a
/// shape outside the closed set are each refused by PostgreSQL.
///
/// Perturbation (measured 2026-12-10): drop the person's-record check, and
/// the draft with no first record is taken.
#[tokio::test]
async fn the_tables_hold_their_own_rules() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (notes, _) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    let first = s
        .state_first(&o.bea, Target::StateDraft("sd-0000000000000001"), DRAFT)
        .await
        .unwrap();
    let digest = |v: &str| written(v).unwrap().sha256();
    let draft = |sha: String, bytes: i32, source: &'static str, first: Option<String>| {
        let s = s.clone();
        let notes = notes.clone();
        let bea = o.bea.clone();
        async move {
            sqlx::query(
                "INSERT INTO state_draft (draft_id, entry_id, version, value, sha256, bytes, \
                 source, turn_id, person_id, first_record) \
                 VALUES (weaver_key('sd'), $1, 1, '\"n\"', $2, $3, $4, NULL, $5, $6)",
            )
            .bind(&notes)
            .bind(sha)
            .bind(bytes)
            .bind(source)
            .bind(&bea)
            .bind(first)
            .execute(&s.pool)
            .await
        }
    };
    for (refused, why) in [
        (
            draft(digest("\"m\""), 3, "typed", Some(first.clone())).await,
            "digest",
        ),
        (
            draft(digest("\"n\""), 4, "typed", Some(first.clone())).await,
            "length",
        ),
        (draft(digest("\"n\""), 3, "claude", None).await, "no turn"),
        (draft(digest("\"n\""), 3, "typed", None).await, "no record"),
    ] {
        assert!(refused.is_err(), "{why}: taken");
    }
    assert!(
        draft(digest("\"n\""), 3, "typed", Some(first.clone()))
            .await
            .is_ok(),
        "the draft of its rules"
    );
    let entry_first = s
        .state_first(&o.bea, Target::StateEntry("se-0000000000000001"), DECLARE)
        .await
        .unwrap();
    for (key, shape) in [("k".repeat(256), "text"), ("k".to_owned(), "free text")] {
        let refused = sqlx::query(
            "INSERT INTO state_entry (entry_id, agent_id, version, key, sentence, shape, \
             retired, person_id, first_record) \
             VALUES (weaver_key('se'), $1, 1, $2, 'A sentence.', $3, false, $4, $5)",
        )
        .bind(karl.as_str())
        .bind(&key)
        .bind(shape)
        .bind(&o.bea)
        .bind(&entry_first)
        .execute(&s.pool)
        .await;
        assert!(refused.is_err(), "{shape} {}: taken", key.len());
    }
}
