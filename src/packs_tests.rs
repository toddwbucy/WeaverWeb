//! **A person deletes a pack** (Spec 7.13): what the page lists, what a person
//! is told first, the four steps with a stop after each, and a pack whose file
//! is missing. No name is a real one.

use std::collections::HashMap;

use axum::http::StatusCode;
use tokio::sync::watch;

use crate::admin_tests::{form, send_as, signed_in};
use crate::alerting::Alerts;
use crate::host;
use crate::link::catch::{pack_file, run_file};
use crate::packing::{Asked, Found, Kept, at_start, look, remove_files, unmark};
use crate::packing_tests::{Agent, FULL, chain, pack_runs};
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::audit::{Principal, Target};
use crate::store::catch::Looked;
use crate::store::pack::{Deleting, PackRow, PackState};
use crate::trace_settings_tests::catch_on;
use crate::verbs_tests::{Operated, operated};

const FEED: &str = "tf-00000000000000d1";

/// A sealed pack that says "deleted" with all that such a row holds.
const DELETED_AT_ONCE: &str = "state = 'deleted', deleting_at = now(), deleted_at = now(), \
     deleted_by = (SELECT person_id FROM person LIMIT 1), deleted_record = 'au-00000000000000d1'";
/// One that is being deleted, as if nobody had asked.
const TAKEN_BACK: &str =
    "state = 'sealed', deleting_at = NULL, deleted_by = NULL, deleted_record = NULL";

struct Packed {
    o: Operated,
    agent: AgentId,
    pack_id: String,
}

/// karl's closed feed: its own line 1, and runs on lines 2 to 6 and 7 to 9,
/// the second with no `end`, both in one pack, their loose files still there.
async fn packed() -> Option<Packed> {
    packed_on(true).await
}

/// The same, or a feed that is open and holds a run on lines 10 and 11, whose
/// file a lost answer left cut to nothing.
async fn packed_on(closed: bool) -> Option<Packed> {
    let o = operated(&["show"]).await?;
    let pool = &o.rig.store().pool;
    let (own, first) = chain(1, &"0".repeat(64), 1);
    let (one, end) = chain(2, &first, 5);
    let (two, last) = chain(7, &end, 3);
    let (three, open) = chain(10, &last, 2);
    let (last_n, last_hash) = if closed { (9, &last) } else { (11, &open) };
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, \
         last_body, feed_bytes, closed_at) VALUES ($1, $2, '00000000000000d1', 1, $4, $3, \
         'event', $5, CASE WHEN $6 THEN now() END)",
    )
    .bind(FEED)
    .bind(&o.karl)
    .bind(last_hash)
    .bind(last_n)
    .bind(own.len() as i64)
    .bind(closed)
    .execute(pool)
    .await
    .unwrap();
    let folder = o.rig.trace_store().join(&o.karl).join(FEED);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("feed.ndjson"), &own).unwrap();
    let runs = [
        (2, 5, &first, &one, Some(&end)),
        (7, 3, &end, &two, None::<&String>),
        (10, 2, &last, &three, None),
    ];
    for (n, lines, prev, bytes, end) in runs.into_iter().take(if closed { 2 } else { 3 }) {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, \
             end_reason, end_hash, file_bytes, facts_read) \
             VALUES ($1, $2, 'talk-' || $2, $3, $2 + $4 - 1, $2 < 10, $5, $6, $7, true)",
        )
        .bind(FEED)
        .bind(n as i64)
        .bind(prev)
        .bind(lines as i64)
        .bind(end.map(|_| "closed"))
        .bind(end)
        .bind(bytes.len() as i64)
        .execute(pool)
        .await
        .unwrap();
        let held = if n < 10 { &bytes[..] } else { &[] };
        std::fs::write(run_file(&o.rig.trace_store(), &o.karl, FEED, n), held).unwrap();
    }
    let agent: AgentId = o.karl.parse().unwrap();
    let runs = [(FEED.to_owned(), 2), (FEED.to_owned(), 7)];
    let pack_id = pack_runs(o.rig.store(), &o.rig.trace_store(), &agent, &runs).await;
    Some(Packed { o, agent, pack_id })
}

impl Packed {
    async fn row(&self) -> PackRow {
        let row = self.o.rig.store().pack(&self.pack_id).await;
        row.unwrap().unwrap()
    }

    /// Which of the pack, the two loose runs and the feed's own file stand.
    fn files(&self) -> [bool; 4] {
        let (dir, agent) = (self.o.rig.trace_store(), &self.o.karl);
        let run = |n| run_file(&dir, agent, FEED, n);
        [
            pack_file(&dir, agent, &self.pack_id),
            run(2),
            run(7),
            run(2).with_file_name("feed.ndjson"),
        ]
        .map(|path| path.exists())
    }

    async fn page(&self, session: &str) -> String {
        let uri = format!("/agents/{}/trace/store", self.o.karl);
        let (status, _, page) = send_as(&self.o.rig.app, "GET", &uri, None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        crate::surfaces::assert_framed(&page);
        page
    }

    async fn delete(&self, session: &str, fields: &[(&str, &str)]) -> (StatusCode, String) {
        let uri = format!("/agents/{}/trace/pack", self.o.karl);
        let body = Some(form(fields));
        let (status, _, page) = send_as(&self.o.rig.app, "POST", &uri, body, session).await;
        (status, page)
    }

    /// Each record of a deletion: a refusal's reason, an outcome.
    async fn records(&self) -> Vec<(Option<String>, Option<String>)> {
        sqlx::query_as(
            "SELECT refusal, outcome FROM audit WHERE action = 'trace_pack_delete' \
             AND target_id = $1 ORDER BY at, audit_id",
        )
        .bind(&self.o.karl)
        .fetch_all(&self.o.rig.store().pool)
        .await
        .unwrap()
    }

    /// The catalog refuses this change of the pack's row, by its trigger.
    async fn refused(&self, why: &str, set: &str) {
        let change = format!("UPDATE trace.pack SET {set}");
        let sent = sqlx::query(sqlx::AssertSqlSafe(change));
        let sent = sent.execute(&self.o.rig.store().pool).await;
        let said = sent.expect_err(set).to_string();
        assert!(said.contains(why), "{set}: {said}");
    }

    /// Step 1 alone, as bea's, who was told nothing of a missing file or of
    /// another conversation.
    async fn first_step(&self) -> (Deleting, String) {
        self.first_step_told(false, None).await
    }

    async fn first_step_told(&self, missing: bool, told: Option<Looked>) -> (Deleting, String) {
        let (o, store) = (&self.o, self.o.rig.store());
        let session: i64 =
            sqlx::query_scalar("SELECT max(session_id) FROM session WHERE person_id = $1")
                .bind(&o.bea)
                .fetch_one(&store.pool)
                .await
                .unwrap();
        let target = Target::Agent(&o.karl);
        let first = store.audit_first(Principal::Server, target, "trace_pack_delete");
        let first = first.await.unwrap();
        let asked = Asked {
            session_id: session,
            person: o.bea.clone(),
            agent: self.agent.clone(),
            pack_id: self.pack_id.clone(),
            missing,
            told,
            first,
        };
        let begun = store.delete_pack(&asked).await.unwrap();
        (begun, asked.first)
    }

    /// The start's check of the packs, and the alerts that stand after it.
    async fn start(&self) -> Vec<(String, String)> {
        let store = self.o.rig.store();
        let (alerts, _tasks) = Alerts::start(store.clone(), None);
        let going = watch::channel(false).0;
        let dir = self.o.rig.trace_store();
        at_start(store, &dir, &alerts, FULL, &going.subscribe()).await;
        // The worker writes them in their order.
        let until = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
        let missing = self.row().await.state == PackState::Missing;
        loop {
            let found: Vec<(String, String)> =
                sqlx::query_as("SELECT kind, subject FROM alert WHERE agent_id = $1")
                    .bind(&self.o.karl)
                    .fetch_all(&store.pool)
                    .await
                    .unwrap();
            if !missing || !found.is_empty() {
                return found;
            }
            assert!(tokio::time::Instant::now() < until, "no alert came");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
}

/// The value of the field `name` on `page`.
fn field<'a>(page: &'a str, name: &str) -> &'a str {
    let at = format!("name=\"{name}\" value=\"");
    let (_, rest) = page.split_once(&at).unwrap_or_else(|| panic!("{page}"));
    rest.split_once('"').unwrap().0
}

/// **A deletion waits while the trace store's folder is away** (Spec 7.13): no
/// file that is not found then counts as removed. The page says so, the row
/// stays "being deleted", and the next start with the folder there takes every
/// file away.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_deletion_waits_while_the_folder_is_away() {
    let Some(p) = packed().await else { return };
    catch_on(&p.o, &p.o.rig.trace_store()).await;
    let folder = p.o.rig.trace_store().join(&p.o.karl);
    let away = p.o.rig.trace_store().join("away");
    std::fs::rename(&folder, &away).unwrap();
    let this = [("pack", p.pack_id.as_str())];
    let (_, asked) = p.delete(&p.o.bea_session, &this).await;
    let told = [this[0], ("told", field(&asked, "told"))];
    let (status, said) = p.delete(&p.o.bea_session, &told).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(said.contains("did not come to its end"), "{said}");
    p.start().await;
    assert_eq!(p.row().await.state, PackState::Deleting);
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains("being deleted, asked by bea"), "{page}");

    std::fs::rename(&away, &folder).unwrap();
    assert_eq!(p.files(), [true; 4]);
    p.start().await;
    assert_eq!(p.row().await.state, PackState::Deleted);
    assert_eq!(p.files(), [false; 4]);
}

/// **The file of a pack that was not made is said for as long as it stands**
/// (Spec 7.13), with the room that it takes, where no pack is listed too. Where
/// it cannot be looked at, or the trace store's folder is away, the page names it
/// and says so.
///
/// Perturbations: in `surfaces::packs::files_kept`, leave out each file whose
/// look fails; take one for gone whose folder is away.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_kept_file_of_a_pack_not_made_is_said() {
    let Some(p) = packed().await else { return };
    let why = "a run changed. Its file is kept, since not every run was found the same beside it";
    let row = sqlx::query(
        "INSERT INTO trace.pack \
         (pack_id, agent_id, count, state, seal, record, began_at, why, not_made_at) \
         SELECT $3, agent_id, count + 1, 'not_made', seal, record, began_at, $2, now() \
         FROM trace.pack WHERE pack_id = $1",
    );
    let other = "tp-00000000000000aa";
    let row = row.bind(&p.pack_id).bind(why).bind(other);
    row.execute(&p.o.rig.store().pool).await.unwrap();
    let said = format!("its file {other}.tar still takes 11 B. Why it was not made: {why}");
    assert!(!p.page(&p.o.bea_session).await.contains(other));
    let file = pack_file(&p.o.rig.trace_store(), &p.o.karl, other);
    std::fs::write(&file, "eleven byte").unwrap();
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains(&said), "{page}");

    // The packs' folder is away, or the whole trace store's, and comes back.
    let unchecked =
        format!("whether its file {other}.tar still stands, and what it takes, could not");
    for folder in [file.parent().unwrap(), &p.o.rig.trace_store()] {
        let away = folder.with_extension("away");
        std::fs::rename(folder, &away).unwrap();
        let page = p.page(&p.o.bea_session).await;
        std::fs::rename(&away, folder).unwrap();
        assert!(page.contains(&unchecked) && page.contains(why), "{page}");
    }
    assert!(p.page(&p.o.bea_session).await.contains(&said));

    // Something that is no folder stands in the folder's place.
    let folder = file.parent().unwrap();
    std::fs::rename(folder, folder.with_extension("away")).unwrap();
    std::fs::write(folder, "").unwrap();
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains(&unchecked) && page.contains(why), "{page}");
}

/// **A pack is deleted by an `operator` holder, in the admin writes' order, and
/// only once they were told what goes** (Spec 7.13): a form out of its shape 400
/// and an unknown pack 404, no record; no grant as an unknown agent and an
/// observer 403, one refusal record each. Then the pack's file, the loose files
/// and the closed feed's own are gone, the runs are dropped by the same record,
/// and the page says who did it. The agent's mark still stands.
///
/// Perturbations: in `packs::delete`, delete at the first post; or take a word
/// that the person was not shown. In `Store::delete_pack`, ask for no grant
/// again: `first_step` then goes through for a person who lost theirs; or leave
/// the closed feed's own file. In `remove_dropped`, leave the loose files. In
/// `Line::of`, look at no retired agent: the page then says it is asked.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_pack_is_deleted_once_its_person_was_told() {
    let Some(p) = packed().await else { return };
    let (o, store) = (&p.o, p.o.rig.store());
    catch_on(o, &o.rig.trace_store()).await;
    let (_, dan) = signed_in(&o.rig.app, store, &mut authenticator(), "dan").await;
    let (cal, cals) = signed_in(&o.rig.app, store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok);

    let page = p.page(&o.bea_session).await;
    for says in [
        "<h2>Packs</h2>",
        "The files it was made from stay until ",
        "Delete pack 1</button>",
        "in pack 1",
    ] {
        assert!(page.contains(says), "{says}: {page}");
    }
    assert!(!page.contains("/trace/drop"), "{page}");
    let seen = p.page(&cals).await;
    assert!(seen.contains("in pack 1") && !seen.contains("/trace/pack"));

    let this = [("pack", p.pack_id.as_str())];
    for (fields, status) in [
        (&[][..], StatusCode::BAD_REQUEST),
        (&[("pack", "tp-000000000000000G")], StatusCode::BAD_REQUEST),
        (&[("pack", "tp-0000000000000000")], StatusCode::NOT_FOUND),
    ] {
        assert_eq!(p.delete(&o.bea_session, fields).await.0, status);
    }
    assert_eq!(p.delete(&dan, &this).await.0, StatusCode::NOT_FOUND);
    assert_eq!(p.delete(&cals, &this).await.0, StatusCode::FORBIDDEN);
    let refused = |why: &str| (Some(why.to_owned()), None);
    let mut kept = vec![
        refused("no grant on the agent"),
        refused("only a person holding operator on the agent deletes a pack of its traces"),
    ];
    assert_eq!(p.records().await, kept);

    let (status, asked) = p.delete(&o.bea_session, &this).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    crate::surfaces::assert_framed(&asked);
    for says in [
        "Delete pack 1?",
        "It holds 2 runs, from talk-2 to talk-7.",
        "nobody can read these conversations again",
        "Keep it",
    ] {
        assert!(asked.contains(says), "{says}: {asked}");
    }
    let other = [this[0], ("told", "asked-3")];
    let (status, again) = p.delete(&o.bea_session, &other).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        p.records().await,
        kept,
        "nothing is recorded before the answer"
    );
    assert_eq!(p.files(), [true; 4]);

    let told = [this[0], ("told", field(&asked, "told"))];
    let (status, done) = p.delete(&o.bea_session, &told).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");
    assert_eq!(p.files(), [false; 4]);
    kept.extend([(None, None), (None, Some("ok".to_owned()))]);
    assert_eq!(p.records().await, kept);
    let row = p.row().await;
    let deletion = row.deletion.clone().unwrap();
    assert_eq!((row.state, &*deletion.by), (PackState::Deleted, &*o.bea));
    let dropped: Vec<(String, String)> =
        sqlx::query_as("SELECT dropped_by, dropped_record FROM trace.run")
            .fetch_all(&store.pool)
            .await
            .unwrap();
    assert_eq!(dropped, vec![(o.bea.clone(), deletion.record); 2]);
    let page = p.page(&o.bea_session).await;
    for says in [
        "deleted by bea at ",
        "Weaver Web asks it to let go of that, until it answers.",
        "deleted with pack 1 by bea at ",
    ] {
        assert!(page.contains(says), "{says}: {page}");
    }
    assert!(!page.contains("/trace/pack\""), "{page}");
    let (status, _) = p.delete(&o.bea_session, &told).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Nothing is asked of an agent that is retired.
    let states = async |state: &str| {
        let set = "UPDATE agent SET admin_state = $1, gate_state = $1, \
                   admin_state_at = now(), gate_state_at = now()";
        let set = sqlx::query(set).bind(state);
        set.execute(&store.pool).await.unwrap();
    };
    states("revoked").await;
    let retired = p.page(&o.bea_session).await;
    assert!(retired.contains("deleted by bea at "), "{retired}");
    assert!(!retired.contains("asks it to let go"), "{retired}");
    states("live").await;

    // Step 4: the mark at the agent goes once, when the agent says so.
    let (away, there) = (Agent::that(Kept::Away), Agent::that(Kept::Stands));
    assert!(!unmark(store, &away, &p.row().await).await.unwrap());
    assert_eq!(p.row().await.mark_off, None);
    assert!(unmark(store, &there, &p.row().await).await.unwrap());
    assert!(!unmark(store, &there, &p.row().await).await.unwrap());
    let (asked, lets_go) = (
        there.asked.lock().unwrap().clone(),
        format!("off {}", row.seal),
    );
    assert_eq!(asked[0], (lets_go, row.pack_id));
    let page = p.page(&o.bea_session).await;
    assert!(!page.contains("keeps its save point"), "{page}");
}

/// **A stop after any step of a deletion is gone on with at the next start**
/// (the table of Spec 7.13), which reports no loss and raises nothing: after
/// step 1 every file stands and no reader reads one, and after step 2 the row
/// alone is behind. A start's look that read the row before the deletion finds
/// no pack missing, and the catalog itself takes no deletion back.
///
/// Perturbations: in `at_start`, look at no pack that is being deleted: its file
/// stays. In `delete_pack`, leave the runs in their pack: the start then calls
/// them missing. In `remove_files`, take a file that is gone for a fault. In
/// `look`, ask for no row again, and the one that a person deletes is missing.
/// Leave the two states out of migration `0096`'s trigger, and a deletion is
/// undone.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_stop_in_a_deletion_is_gone_on_with() {
    for after in [1, 2] {
        let Some(p) = packed().await else { return };
        let (o, store) = (&p.o, p.o.rig.store());
        let before = p.row().await;
        p.refused("a pack does not go from", DELETED_AT_ONCE).await;
        let (begun, first) = p.first_step().await;
        assert_eq!(begun, Deleting::Begun);
        assert_eq!(p.files(), [true; 4]);
        let runs = store.runs_in_pack(&p.pack_id).await.unwrap();
        for (_, run) in &runs {
            assert!(run.dropped.is_some() && run.packed.is_none(), "{run:?}");
        }
        if after == 2 {
            remove_files(store, &o.rig.trace_store(), &p.pack_id)
                .await
                .unwrap();
            assert_eq!(p.files(), [false; 4]);
        }
        let outcome = async || -> Option<String> {
            sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
                .bind(&first)
                .fetch_optional(&store.pool)
                .await
                .unwrap()
        };
        assert_eq!(p.row().await.state, PackState::Deleting);
        assert_eq!(outcome().await, None);
        let page = p.page(&o.bea_session).await;
        assert!(page.contains("being deleted, asked by bea at "), "{page}");
        // Nobody else touches a pack that is being deleted.
        let going = watch::channel(false).0;
        let (dir, row) = (o.rig.trace_store(), p.row().await);
        look(store, &dir, &row, false, FULL, &going.subscribe())
            .await
            .unwrap();
        let found = look(store, &dir, &before, false, FULL, &going.subscribe()).await;
        assert_eq!(found.unwrap(), Found::AsBefore);
        assert_eq!(p.row().await, row);
        assert_eq!(p.first_step().await.0, Deleting::NotStanding);
        p.refused("never undone", TAKEN_BACK).await;
        p.refused("never undone", "deleting_at = now()").await;

        catch_on(o, &dir).await;
        assert_eq!(p.start().await, [], "after step {after}");
        assert_eq!(p.row().await.state, PackState::Deleted);
        let again = "state = 'deleting', deleted_at = NULL";
        p.refused("a pack does not go from", again).await;
        assert_eq!(p.files(), [false; 4]);
        assert_eq!(outcome().await.as_deref(), Some("ok"));
        let breaks = store.breaks_of_feed(FEED).await.unwrap();
        assert!(breaks.is_empty(), "{breaks:?}");
    }
}

/// **The grant is asked for again beside the write**, and a deletion that does
/// not begin leaves the pack as it was.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_grant_that_ended_deletes_no_pack() {
    let Some(p) = packed().await else { return };
    sqlx::query("UPDATE role_grant SET revoked_at = now() WHERE person_id = $1")
        .bind(&p.o.bea)
        .execute(&p.o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(p.first_step().await.0, Deleting::AuthorityGone);
    assert_eq!(p.row().await.state, PackState::Sealed);
    assert_eq!(p.files(), [true; 4]);
}

/// **A sealed pack whose file is gone, and its runs' own files too, is missing**
/// (Spec 7.13, 2.14): the start raises `pack_missing`, the pages say so of the
/// pack and of its runs, and nothing is deleted. A file put back is whole again
/// at the next start. A missing one can be deleted, which says that it is.
///
/// Perturbations: in `at_start`, raise nothing for one that is missing. In
/// `Store::delete_pack`, take a sealed one alone. In `packs::delete`, leave out
/// of the word that the file is missing: the whole pack is then deleted.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_missing_pack_is_said_and_can_be_deleted() {
    let Some(p) = packed().await else { return };
    let (o, dir) = (&p.o, p.o.rig.trace_store());
    catch_on(o, &dir).await;
    let place = pack_file(&dir, &o.karl, &p.pack_id);
    let whole = std::fs::read(&place).unwrap();
    for gone in [&place, &run_file(&dir, &o.karl, FEED, 2)] {
        std::fs::remove_file(gone).unwrap();
    }
    let alert = ("pack_missing".to_owned(), p.pack_id.clone());
    assert_eq!(p.start().await, std::slice::from_ref(&alert));
    assert_eq!(p.row().await.state, PackState::Missing);
    let page = p.page(&o.bea_session).await;
    for says in [
        "missing since ",
        "is another one or cannot be read. Put it back.",
        "lost with pack 1, missing since ",
    ] {
        assert!(page.contains(says), "{says}: {page}");
    }
    // Told while it was missing, a person is asked anew once it is there.
    let this = ("pack", p.pack_id.as_str());
    let (_, asked) = p.delete(&o.bea_session, &[this]).await;
    assert!(asked.contains("Its file is missing now."), "{asked}");
    let told = ("told", field(&asked, "told"));
    std::fs::write(&place, whole).unwrap();
    p.start().await;
    assert_eq!(p.row().await.state, PackState::Sealed);
    let (status, anew) = p.delete(&o.bea_session, &[this, told]).await;
    assert_eq!(status, StatusCode::OK, "{anew}");
    assert!(!anew.contains("missing"), "{anew}");
    assert_eq!(p.row().await.state, PackState::Sealed);

    std::fs::remove_file(&place).unwrap();
    p.start().await;
    let (status, done) = p.delete(&o.bea_session, &[this, told]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");
    assert_eq!(p.row().await.state, PackState::Deleted);
    assert_eq!(p.files(), [false; 4]);
}

/// **A pack goes only as its person was told of it** (Spec 7.13), which the
/// deletion's own transaction looks at again: not where its file turned missing
/// since, nor where a conversation began since, nor where one that had not yet
/// said what it stands under went on. Nothing of it is then deleted. A page
/// whose person was told answers 409 for it, with a `failed` outcome.
///
/// Perturbations: in `Store::delete_pack`, take a pack whichever of the two it
/// is; or look at no later conversation. In `Store::still_as_told`, pass over a
/// conversation that the person was not told of; or over one that grew.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_pack_goes_only_as_its_person_was_told() {
    let Some(p) = packed_on(false).await else {
        return;
    };
    let (o, store) = (&p.o, p.o.rig.store());
    catch_on(o, &o.rig.trace_store()).await;
    // Its own two runs, and the one after them where it was seen, which the
    // start set back to line 10.
    let seen = |ten: Option<u64>| {
        let mut runs = HashMap::from([((1, 2), None), ((1, 7), None)]);
        runs.extend(ten.map(|last_n| ((1, 10), Some(last_n))));
        Some(Looked {
            after: (1, 2),
            runs,
        })
    };
    for (missing, told) in [(true, seen(Some(10))), (false, seen(None))] {
        let begun = p.first_step_told(missing, told).await.0;
        assert_eq!(begun, Deleting::Changed);
    }
    assert_eq!(
        p.first_step_told(false, seen(Some(11))).await.0,
        Deleting::Changed
    );

    // The page's own way: the file turns missing while the deletion waits.
    let this = ("pack", p.pack_id.as_str());
    let (_, asked) = p.delete(&o.bea_session, &[this]).await;
    let told = ("told", field(&asked, "told"));
    let mut busy = store.pool.begin().await.unwrap();
    let missing = "UPDATE trace.pack SET state = 'missing', missing_since = now()";
    let moved = sqlx::query(missing).execute(&mut *busy).await.unwrap();
    assert_eq!(moved.rows_affected(), 1);
    let before = p.records().await.len();
    let fields = [this, told];
    let (answer, ()) = tokio::join!(p.delete(&o.bea_session, &fields), async {
        // Its first record is written before its transaction begins.
        let until = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
        while p.records().await.len() == before {
            assert!(tokio::time::Instant::now() < until, "no first record");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        busy.commit().await.unwrap();
    });
    assert_eq!(answer.0, StatusCode::CONFLICT, "{}", answer.1);
    assert!(answer.1.contains("Nothing was deleted."), "{}", answer.1);
    assert_eq!(
        p.records().await[before..],
        [(None, None), (None, Some("failed".to_owned()))]
    );
    assert_eq!(p.row().await.state, PackState::Missing);
    assert_eq!(
        p.first_step_told(true, seen(Some(10))).await.0,
        Deleting::Begun
    );
}

/// **The last line of a run that went with its pack stays held** (Spec 7.13,
/// 7.11): run 7 has no `end`, and its pack is deleted while the feed goes on. A
/// lost answer left run 10's file cut to nothing. No file holds line 9 any more,
/// and its hash is kept on run 7's row, so the start sets the feed back to it
/// and no further, says no loss, and keeps the open feed's own file.
///
/// Perturbations: in `recover_feed`, take a dropped run's `end` alone as held;
/// or in `Store::delete_pack`, keep no hash of the last line. The feed is then
/// set back to line 6, and asks for lines that were deleted.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_deleted_packs_last_line_is_held_at_the_start() {
    let Some(p) = packed_on(false).await else {
        return;
    };
    let (o, store) = (&p.o, p.o.rig.store());
    let runs = store.runs_in_pack(&p.pack_id).await.unwrap();
    let held = runs[1].1.packed.clone().unwrap().last_hash;
    assert_eq!(p.first_step().await.0, Deleting::Begun);
    assert_eq!(p.start().await, []);
    assert_eq!(p.files(), [false, false, false, true]);
    catch_on(o, &o.rig.trace_store()).await;
    let feeds = store.every_feed().await.unwrap();
    let feed = feeds.iter().find(|feed| feed.feed_id == FEED).unwrap();
    assert_eq!((feed.last_n, feed.last_hash.as_ref()), (9, Some(&held)));
    let breaks = store.breaks_of_feed(FEED).await.unwrap();
    assert!(breaks.is_empty(), "{breaks:?}");
}
