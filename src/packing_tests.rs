//! **A pack made, stopped at each step and gone on with** (Spec 7.13), over a
//! store of the test's own and run files in a temporary trace store. No test
//! reaches an agent: [`Agent`] answers for its admin.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use futures::future::BoxFuture;
use tokio::sync::watch;

use crate::alerting::Alerts;
use crate::link::admin_service::sha256_hex;
use crate::link::catch::{pack_file, run_file};
use crate::pack_job::Job;
use crate::packing::*;
use crate::run_bytes::RunBytes;
use crate::store::AgentId;
use crate::store::audit::{Principal, Target};
use crate::store::catch::{Commit, RunRow};
use crate::store::pack::{NewPack, NotBegun, PackRow, PackState, RunKey, draw_pack_id};
use crate::store::read::tests::{Fresh, fresh_store};

const FEED: &str = "tf-00000000000000a1";
/// What no reason of a pack may hold.
const SECRET: &str = "SECRET-TEXT";

/// An agent's admin that answers `kept`, and what it was asked: the digest,
/// with "off" before it where the mark goes, and the pack.
pub(crate) struct Agent {
    pub(crate) kept: Kept,
    pub(crate) asked: Arc<Mutex<Vec<(String, String)>>>,
}

impl Agent {
    pub(crate) fn that(kept: Kept) -> Agent {
        let asked = Arc::default();
        Agent { kept, asked }
    }
}

impl Keeper for Agent {
    fn keep<'a>(&'a self, _: &'a AgentId, digest: &'a str, pack: &'a str) -> BoxFuture<'a, Kept> {
        let asked = (digest.to_owned(), pack.to_owned());
        self.asked.lock().unwrap().push(asked);
        Box::pin(async { self.kept.clone() })
    }

    fn let_go<'a>(&'a self, _: &'a AgentId, digest: &'a str, pack: &'a str) -> BoxFuture<'a, bool> {
        let asked = (format!("off {digest}"), pack.to_owned());
        self.asked.lock().unwrap().push(asked);
        Box::pin(async { self.kept == Kept::Stands })
    }
}

/// Lines numbered from `from`, each naming the one before it, the first
/// `prev`. Answers their bytes and the last one's hash.
pub(crate) fn chain(from: u64, prev: &str, count: u64) -> (Vec<u8>, String) {
    let (mut bytes, mut prev) = (Vec::new(), prev.to_owned());
    for n in from..from + count {
        let line =
            format!("{{\"n\":{n},\"prev\":\"{prev}\",\"event\":{{\"said\":\"{SECRET} {n}\"}}}}");
        prev = sha256_hex(line.as_bytes());
        bytes.extend(line.into_bytes());
        bytes.push(b'\n');
    }
    (bytes, prev)
}

pub(crate) const FULL: Pace = Pace {
    pause: Duration::ZERO,
    stop_after: None,
};

/// **Runs of a feed packed for another module's test**: a seal made in the
/// first of them, and the pack made to its end. Answers its number.
pub(crate) async fn pack_runs(
    store: &crate::store::Store,
    dir: &std::path::Path,
    agent: &AgentId,
    runs: &[RunKey],
) -> String {
    let seal = sha256_hex(runs[0].0.as_bytes());
    sqlx::query(
        "INSERT INTO trace.save_point (agent_id, digest, made_feed, made_run, made_line, \
         made_name, made_at) VALUES ($1, $2, $3, $4, $4 + 1, 'evening', now())",
    )
    .bind(agent.as_str())
    .bind(&seal)
    .bind(&runs[0].0)
    .bind(runs[0].1 as i64)
    .execute(&store.pool)
    .await
    .unwrap();
    let target = Target::Agent(agent.as_str());
    let record = store.audit_first(Principal::Server, target, "trace_pack");
    let record = record.await.unwrap();
    let pack_id = draw_pack_id();
    let new = NewPack {
        pack_id: &pack_id,
        agent,
        seal: &seal,
        before: None,
        runs,
        record: &record,
        set_record: None,
    };
    assert!(store.begin_pack(&new).await.unwrap().is_ok());
    let (keeper, going) = (Agent::that(Kept::Stands), watch::channel(false).0);
    let made = go_on(store, dir, &pack_id, &keeper, FULL, &going.subscribe()).await;
    assert_eq!(made.unwrap(), Some(Made::Sealed));
    pack_id
}

struct Rig {
    fresh: Fresh,
    agent: AgentId,
    dir: tempfile::TempDir,
    /// Runs 2 to 6 and 7 to 9 of one feed, the second without its `end`.
    files: [Vec<u8>; 2],
    seal: String,
    going: watch::Sender<bool>,
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let store = &fresh.store;
    let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    let registered = store.register_agent("box-a", "karl", Some("lab"), &a, &b, &c);
    let (agent, _) = registered.await.unwrap();
    let dir = crate::test_dir::tempdir().unwrap();
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, closed_at) \
         VALUES ($1, $2, '00000000000000a1', 1, now())",
    )
    .bind(FEED)
    .bind(agent.as_str())
    .execute(&store.pool)
    .await
    .unwrap();
    let first = sha256_hex(b"line 1");
    let (one, end) = chain(2, &first, 5);
    let (two, _) = chain(7, &end, 3);
    let runs = [(2, 6, &first, &one, Some(&end)), (7, 9, &end, &two, None)];
    for (run_n, last, prev, bytes, end) in runs {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, \
             end_reason, end_hash, file_bytes, facts_read) \
             VALUES ($1, $2, $3, $4, $5, true, $6, $7, $8, true)",
        )
        .bind(FEED)
        .bind(run_n)
        .bind(format!("run-{run_n}"))
        .bind(prev)
        .bind(last)
        .bind(end.map(|_| "closed"))
        .bind(end)
        .bind(bytes.len() as i64)
        .execute(&store.pool)
        .await
        .unwrap();
        let path = run_file(dir.path(), agent.as_str(), FEED, run_n as u64);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let seal = "5e".repeat(32);
    sqlx::query(
        "INSERT INTO trace.save_point (agent_id, digest, made_feed, made_run, made_line, \
         made_name, made_at, covers_run, covers_turn) \
         VALUES ($1, $2, $3, 2, 6, 'evening', now(), 'run-2', 4)",
    )
    .bind(agent.as_str())
    .bind(&seal)
    .bind(FEED)
    .execute(&store.pool)
    .await
    .unwrap();
    Some(Rig {
        agent,
        dir,
        files: [one, two],
        seal,
        going: watch::channel(false).0,
        fresh,
    })
}

impl Rig {
    async fn begin(&self, runs: &[RunKey]) -> (String, Result<u32, NotBegun>) {
        let store = &self.fresh.store;
        let target = Target::Agent(self.agent.as_str());
        let record = store.audit_first(Principal::Server, target, "trace_pack");
        let record = record.await.unwrap();
        let pack_id = draw_pack_id();
        let new = NewPack {
            pack_id: &pack_id,
            agent: &self.agent,
            seal: &self.seal,
            before: None,
            runs,
            record: &record,
            set_record: None,
        };
        let begun = store.begin_pack(&new).await.unwrap();
        (pack_id, begun)
    }

    async fn both(&self) -> String {
        let (pack_id, begun) = self.begin(&[key(2), key(7)]).await;
        assert!(begun.is_ok(), "{begun:?}");
        pack_id
    }

    async fn go_on(&self, pack_id: &str, keeper: &Agent, pace: Pace) -> Option<Made> {
        let (store, dir) = (&self.fresh.store, self.dir.path());
        go_on(store, dir, pack_id, keeper, pace, &self.going.subscribe())
            .await
            .unwrap()
    }

    /// A pack of both runs, sealed.
    async fn sealed(&self) -> PackRow {
        let pack_id = self.both().await;
        let made = self.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
        assert_eq!(made, Some(Made::Sealed));
        self.row(&pack_id).await
    }

    async fn row(&self, pack_id: &str) -> PackRow {
        self.fresh.store.pack(pack_id).await.unwrap().unwrap()
    }

    async fn run(&self, run_n: u64) -> RunRow {
        let run = self.fresh.store.run_on(&self.agent, FEED, run_n).await;
        run.unwrap().unwrap().0
    }

    fn loose(&self, run_n: u64) -> PathBuf {
        run_file(self.dir.path(), self.agent.as_str(), FEED, run_n)
    }

    fn pack(&self, pack_id: &str) -> PathBuf {
        pack_file(self.dir.path(), self.agent.as_str(), pack_id)
    }

    /// What the folder of the packs holds.
    fn packs(&self) -> Vec<String> {
        let folder = self.dir.path().join(self.agent.as_str()).join("packs");
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
        names.collect()
    }

    /// Both runs whole, as every reader of a run's bytes reads them.
    async fn read(&self) -> [Vec<u8>; 2] {
        let mut read = [Vec::new(), Vec::new()];
        for (n, into) in [2, 7].into_iter().zip(&mut read) {
            let row = self.run(n).await;
            let bytes = RunBytes::of(self.dir.path(), self.agent.as_str(), &row);
            let mut open = bytes.open().unwrap();
            std::io::Read::read_to_end(&mut open, into).unwrap();
            assert_eq!(open.len().unwrap(), into.len() as u64);
        }
        read
    }

    /// How the audit ends the making of the pack.
    async fn outcome(&self, pack_id: &str) -> Option<String> {
        let row = self.row(pack_id).await;
        sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
            .bind(row.record)
            .fetch_optional(&self.fresh.store.pool)
            .await
            .unwrap()
    }

    async fn look(&self, row: &PackRow) -> Found {
        let (store, dir) = (&self.fresh.store, self.dir.path());
        look(store, dir, row, false, FULL, &self.going.subscribe())
            .await
            .unwrap()
    }

    async fn free(&self, row: &PackRow) -> bool {
        let (store, dir) = (&self.fresh.store, self.dir.path());
        let freed = free(store, dir, row, FULL, &self.going.subscribe()).await;
        match freed.unwrap() {
            Freed::Gone => true,
            Freed::NotSealed => false,
            Freed::NotRemoved { why, .. } => panic!("a loose file was not removed: {why}"),
        }
    }
}

fn key(run_n: u64) -> RunKey {
    (FEED.to_owned(), run_n)
}

/// **A stop after any step loses no line and is gone on with** (the table of
/// Spec 7.13): until the seal every reader reads the loose files, and after it
/// the pack, the same bytes at every moment.
///
/// Perturbation: in `write`, take no notice of the renamed file, and it is
/// written again after a stop at step 5; or in `seal_pack`, name no run's row,
/// and the pack is sealed with nothing in it.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_stop_after_any_step_is_gone_on_with() {
    for step in [2, 3, 4, 5] {
        let Some(rig) = rig().await else { return };
        let keeper = Agent::that(Kept::Stands);
        let pack_id = rig.both().await;
        let stop = Pace {
            stop_after: Some(step),
            ..FULL
        };
        let made = rig.go_on(&pack_id, &keeper, stop).await;
        assert_eq!(made, Some(Made::Stopped), "step {step}");
        assert_eq!(rig.row(&pack_id).await.state, PackState::Making);
        assert_eq!(rig.read().await, rig.files, "step {step}");
        assert_eq!(rig.run(2).await.packed, None, "step {step}");
        assert_eq!(rig.outcome(&pack_id).await, None);
        let file = || std::fs::metadata(rig.pack(&pack_id)).map(|file| file.ino());
        let renamed = file().ok();
        assert_eq!(renamed.is_some(), step == 5);

        let made = rig.go_on(&pack_id, &keeper, FULL).await;
        assert_eq!(made, Some(Made::Sealed), "step {step}");
        assert_eq!(rig.packs(), [format!("{pack_id}.tar")], "step {step}");
        assert_eq!(rig.read().await, rig.files, "step {step}");
        assert!(renamed.is_none_or(|renamed| file().unwrap() == renamed));
        for n in [2, 7] {
            let packed = rig.run(n).await.packed.expect("packed");
            assert_eq!(packed.pack_id, pack_id);
        }
        assert_eq!(rig.outcome(&pack_id).await.as_deref(), Some("ok"));
        // The mark is asked for under the one number each time.
        let asked = keeper.asked.lock().unwrap().clone();
        assert_eq!(asked, vec![(rig.seal.clone(), pack_id.clone()); 2]);
        // What is sealed is not made again.
        assert_eq!(rig.go_on(&pack_id, &keeper, FULL).await, None);
    }
}

/// **After the seal the pack is read, and no loose file is needed**: whole, by
/// a range and by a line. Its row names the file as it is.
///
/// Perturbation: in `RunBytes::of`, take a packed run for a loose one, and
/// nothing is read once its file is gone; or in `InPack::open`, look at no
/// more than the run's name, and another pack answers for it.
///
/// conforms: web-a-packed-run-is-read-from-its-pack
#[tokio::test]
async fn a_sealed_pack_is_read_with_no_loose_file() {
    let Some(rig) = rig().await else { return };
    let row = rig.sealed().await;
    let whole = std::fs::read(rig.pack(&row.pack_id)).unwrap();
    let file = (whole.len() as u64, sha256_hex(&whole));
    assert_eq!(
        (row.count, row.state, row.file),
        (1, PackState::Sealed, Some(file))
    );
    std::fs::remove_file(rig.loose(2)).unwrap();
    std::fs::remove_file(rig.loose(7)).unwrap();
    assert_eq!(rig.read().await, rig.files);

    let run = rig.run(7).await;
    let bytes = RunBytes::of(rig.dir.path(), rig.agent.as_str(), &run);
    let text = String::from_utf8(rig.files[1].clone()).unwrap();
    let last = text.lines().last().unwrap();
    let line = bytes.line(9).await.unwrap().unwrap();
    assert_eq!(String::from_utf8(line).unwrap(), last);
    assert_eq!(bytes.line(10).await.unwrap(), None);
    let packed = run.packed.clone().unwrap();
    assert_eq!(packed.last_hash, sha256_hex(last.as_bytes()));
    let mut part = vec![0; 30];
    bytes.open().unwrap().read_exact_at(40, &mut part).unwrap();
    assert_eq!(part, rig.files[1][40..70]);

    // Another pack at its place, or another run in it, is no answer.
    let row_says = |change: fn(&mut crate::store::catch::Packed)| {
        let mut other = run.clone();
        change(other.packed.as_mut().unwrap());
        let path = rig.pack(&other.packed.as_ref().unwrap().pack_id);
        if !path.exists() {
            std::fs::write(path, &whole).unwrap();
        }
        let of = RunBytes::of(rig.dir.path(), rig.agent.as_str(), &other);
        of.open().map(|_| ()).map_err(|e| e.kind())
    };
    let another = Err(std::io::ErrorKind::InvalidData);
    assert_eq!(row_says(|_| {}), Ok(()));
    assert_eq!(row_says(|p| p.sha256 = "0".repeat(64)), another);
    assert_eq!(
        row_says(|p| p.pack_id = "tp-00000000000000ff".into()),
        another
    );

    std::fs::remove_file(rig.pack(&row.pack_id)).unwrap();
    let missing = bytes.open().map(|_| ()).unwrap_err();
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
}

/// **Every other way out leaves the runs loose and says why**, and holds
/// nothing of a line. The count goes to the next pack.
///
/// Perturbation: in `write`, follow no line's hash, and a damaged run is
/// sealed; in `end`, look at no line's number, and one that ends early is; or
/// in `not_made`, leave the files, and a part file stays.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_pack_that_cannot_be_made_says_why_and_leaves_the_runs() {
    let Some(rig) = rig().await else { return };
    let pack_id = rig.both().await;
    // The agent is away: nothing is decided.
    let made = rig.go_on(&pack_id, &Agent::that(Kept::Away), FULL).await;
    assert_eq!(made, Some(Made::Waits));
    assert_eq!(rig.row(&pack_id).await.state, PackState::Making);
    let refused = Agent::that(Kept::Refused("no such save point".to_owned()));
    let made = rig.go_on(&pack_id, &refused, FULL).await;
    assert_eq!(made, Some(Made::NotMade("no such save point".to_owned())));

    // A byte of line 3 changed, a line more, a line less, and a file gone.
    let good = rig.files[0].clone();
    let at = good.iter().position(|b| *b == b'3').unwrap();
    let mut changed = good.clone();
    let word = at + 100;
    changed[word] ^= 1;
    let shorter = good[..good.len() - 1].to_vec();
    let faults = [Some(changed), Some(shorter), None];
    for fault in faults {
        match &fault {
            Some(bytes) => std::fs::write(rig.loose(2), bytes).unwrap(),
            None => std::fs::remove_file(rig.loose(2)).unwrap(),
        }
        let pack_id = rig.both().await;
        let made = rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
        let Some(Made::NotMade(why)) = made else {
            panic!("{made:?}");
        };
        assert!(!why.contains("SECRET"), "{why}");
        let row = rig.row(&pack_id).await;
        assert_eq!((row.count, row.state), (1, PackState::NotMade), "{why}");
        assert_eq!(row.why.as_ref(), Some(&why));
        assert_eq!(rig.outcome(&pack_id).await.as_deref(), Some("failed"));
        assert_eq!(rig.packs(), Vec::<String>::new(), "{why}");
        assert_eq!(rig.run(2).await.packed, None);
        std::fs::write(rig.loose(2), &good).unwrap();
    }
    // The file ends at another line than the row says, which is all that
    // tells it where a run has no end line.
    let row_ends = async |by: i64| {
        let set = "UPDATE trace.run SET last_n = last_n + $1 WHERE run_n = 2";
        let pool = &rig.fresh.store.pool;
        sqlx::query(set).bind(by).execute(pool).await.unwrap();
    };
    row_ends(1).await;
    let pack_id = rig.both().await;
    let made = rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
    assert!(matches!(made, Some(Made::NotMade(_))), "{made:?}");
    row_ends(-1).await;
    assert_eq!(rig.sealed().await.count, 1);
}

/// **A pack that is not made costs no line**: its file at its place goes only
/// where each run's own file is found the same beside it.
///
/// Perturbation: in `not_made`, take every file for one that is not needed,
/// and the only copy of a run is removed; or take every one for needed, and
/// the file stays though the runs have theirs.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_pack_that_is_not_made_costs_no_line() {
    let Some(rig) = rig().await else { return };
    let renamed = Pace {
        stop_after: Some(5),
        ..FULL
    };
    let refused = || Agent::that(Kept::Refused("no such save point".to_owned()));
    let pack_id = rig.both().await;
    rig.go_on(&pack_id, &Agent::that(Kept::Stands), renamed)
        .await;
    let made = rig.go_on(&pack_id, &refused(), FULL).await;
    assert_eq!(made, Some(Made::NotMade("no such save point".to_owned())));
    assert_eq!(rig.packs(), Vec::<String>::new());

    let mut changed = rig.files[0].clone();
    changed[100] ^= 1;
    let mut kept = Vec::new();
    for fault in [None, Some(changed)] {
        for keeper in [refused(), Agent::that(Kept::Stands)] {
            let pack_id = rig.both().await;
            rig.go_on(&pack_id, &Agent::that(Kept::Stands), renamed)
                .await;
            match &fault {
                Some(bytes) => std::fs::write(rig.loose(2), bytes).unwrap(),
                None => std::fs::remove_file(rig.loose(2)).unwrap(),
            }
            let made = rig.go_on(&pack_id, &keeper, FULL).await;
            let Some(Made::NotMade(why)) = made else {
                panic!("{made:?}");
            };
            assert!(why.contains("Its file is kept"), "{why}");
            assert_eq!(rig.row(&pack_id).await.why, Some(why));
            kept.push(format!("{pack_id}.tar"));
            std::fs::write(rig.loose(2), &rig.files[0]).unwrap();
        }
    }
    let mut packs = rig.packs();
    packs.sort();
    kept.sort();
    assert_eq!(packs, kept);
}

/// **One hand at an agent's packs at a time**: while another holds their
/// folder, a pack waits, a look finds what it knew, and no loose file goes.
///
/// Perturbation: in `Files::lock`, take the folder without its lock, and the
/// pack is made beside the other.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn one_hand_is_at_an_agents_packs_at_a_time() {
    let Some(rig) = rig().await else { return };
    let (first, begun) = rig.begin(&[key(2)]).await;
    assert!(begun.is_ok(), "{begun:?}");
    let keeper = Agent::that(Kept::Stands);
    assert_eq!(rig.go_on(&first, &keeper, FULL).await, Some(Made::Sealed));
    let (second, begun) = rig.begin(&[key(7)]).await;
    assert!(begun.is_ok(), "{begun:?}");
    let first = rig.row(&first).await;
    let folder = rig.pack(&second).parent().unwrap().to_owned();
    let other = std::fs::File::open(folder).unwrap();
    other.try_lock().unwrap();
    assert_eq!(rig.go_on(&second, &keeper, FULL).await, Some(Made::Waits));
    let whole = std::fs::read(rig.pack(&first.pack_id)).unwrap();
    std::fs::write(rig.pack(&first.pack_id), "another").unwrap();
    assert_eq!(rig.look(&first).await, Found::AsBefore);
    std::fs::write(rig.pack(&first.pack_id), whole).unwrap();
    assert!(!rig.free(&first).await);
    assert!(rig.loose(2).exists());
    assert_eq!(rig.row(&first.pack_id).await, first);
    drop(other);
    assert_eq!(rig.go_on(&second, &keeper, FULL).await, Some(Made::Sealed));
    assert!(rig.free(&first).await);
    assert!(!rig.loose(2).exists());
}

/// **A run's numbers are followed too**: a hole that the catch kept as a break
/// is packed, and a number that no break tells of is a damaged line. Its last
/// line is held against the line after it, where it has no `end`.
///
/// Perturbation: in `end_line`, follow a line of the next number alone, and a
/// damaged number is sealed; take one too low, and it is sealed beside a hole;
/// look at no hole, and the skipped run is refused;
/// or in `to_pack`, name no hash after the run, and a damaged last line is
/// sealed.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_runs_numbers_and_its_last_line_are_followed() {
    let Some(rig) = rig().await else { return };
    let store = &rig.fresh.store;
    let stands = Agent::that(Kept::Stands);
    let not_made = async |what: &str| {
        let pack_id = rig.both().await;
        let made = rig.go_on(&pack_id, &stands, FULL).await;
        assert!(matches!(made, Some(Made::NotMade(_))), "{what}: {made:?}");
    };
    let text = String::from_utf8(rig.files[0].clone()).unwrap();
    for number in ["7", "1", "x"] {
        let damaged = text.replacen("{\"n\":3,", &format!("{{\"n\":{number},"), 1);
        std::fs::write(rig.loose(2), damaged).unwrap();
        not_made(number).await;
    }
    std::fs::write(rig.loose(2), &rig.files[0]).unwrap();

    // Run 7 has no `end`: the feed knows the hash of its last line.
    let last = async |hash: &str| {
        let set = "UPDATE trace.feed SET last_n = 9, last_hash = $1, last_body = 'event'";
        let set = sqlx::query(set).bind(hash.to_owned());
        set.execute(&store.pool).await.unwrap();
    };
    last(&"0".repeat(64)).await;
    not_made("the last line").await;
    let two = String::from_utf8(rig.files[1].clone()).unwrap();
    last(&sha256_hex(two.lines().last().unwrap().as_bytes())).await;

    // Line 8 of run 7 was skipped, which the catch kept.
    let lines: Vec<&str> = two.split_inclusive('\n').collect();
    let holed = [lines[0], lines[2]].concat();
    std::fs::write(rig.loose(7), &holed).unwrap();
    sqlx::query("UPDATE trace.run SET file_bytes = $1 WHERE run_n = 7")
        .bind(holed.len() as i64)
        .execute(&store.pool)
        .await
        .unwrap();
    not_made("a hole that no break names").await;
    breaks(&rig, 8, "skipped").await;

    // Beside a hole a number too low is a damaged line too.
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let holed = [&lines[..2], &lines[3..]].concat().concat();
    std::fs::write(rig.loose(2), holed.replacen("{\"n\":5,", "{\"n\":3,", 1)).unwrap();
    sqlx::query("UPDATE trace.run SET file_bytes = $1 WHERE run_n = 2")
        .bind(holed.len() as i64)
        .execute(&store.pool)
        .await
        .unwrap();
    breaks(&rig, 4, "skipped").await;
    not_made("a number too low").await;
    std::fs::write(rig.loose(2), &holed).unwrap();
    assert_eq!(rig.sealed().await.state, PackState::Sealed);
}

/// A break that the catch kept on line `n`.
async fn breaks(rig: &Rig, n: i64, kind: &str) {
    sqlx::query("INSERT INTO trace.break (feed_id, n, kind, said) VALUES ($1, $2, $3, 'said')")
        .bind(FEED)
        .bind(n)
        .bind(kind)
        .execute(&rig.fresh.store.pool)
        .await
        .unwrap();
}

/// **No run is begun that may still grow, or whose chain is broken** (rules 1
/// and 3 of Spec 7.13).
///
/// Perturbation: in `begin_pack`, leave out `FINISHED`, and the open run is
/// begun; or the breaks, and the broken one is.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn an_open_run_and_a_broken_one_are_not_begun() {
    let Some(rig) = rig().await else { return };
    let pool = &rig.fresh.store.pool;
    let sent = async |statement: &'static str| {
        sqlx::query(statement).execute(pool).await.unwrap();
    };
    sent("UPDATE trace.feed SET closed_at = NULL").await;
    sent("UPDATE trace.run SET closed = false WHERE run_n = 7").await;
    let (_, begun) = rig.begin(&[key(2), key(7)]).await;
    assert_eq!(begun, Err(NotBegun::Run(key(7))));
    sent("UPDATE trace.run SET closed = true WHERE run_n = 7").await;
    for (n, kind) in [(3, "chain"), (4, "twice"), (5, "lost")] {
        breaks(&rig, n, kind).await;
        let (_, begun) = rig.begin(&[key(2), key(7)]).await;
        assert_eq!(begun, Err(NotBegun::Run(key(2))), "{kind}");
        sent("ALTER TABLE trace.break DISABLE TRIGGER USER").await;
        sent("DELETE FROM trace.break").await;
    }
    breaks(&rig, 5, "gap").await;
    rig.both().await;
}

/// **A run whose breaks were counted together is read before it is packed**
/// (rule 3 of Spec 7.13): only its file says whether a hole of it is named by no
/// break. One that has such a hole is not begun, and one that has none is. A
/// run that the count does not reach is not looked at, and a run that has
/// changed since is looked at again.
///
/// Perturbations: in `FOLLOWS`, take every run for one that follows, or look at
/// no last line of the count, and run 7 is read for a count that ends before it.
/// In `Scan::step`, follow no line; in `unread_runs`, name no hole. In
/// `LAST_HASH`, look at no count, and run 2 is blamed for the line after it. In
/// `begin_pack`, ask nothing of it. In `commit_catch`, or where a feed is set
/// back, keep what was found of another file.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[tokio::test]
async fn a_run_whose_breaks_were_counted_is_read_before_it_is_packed() {
    let Some(rig) = rig().await else { return };
    let store = &rig.fresh.store;
    let counted = async |last: u64| {
        let said = format!(
            "breaks not kept each by itself: 9, from line 4 to line {last}: 1024 breaks of this agent already waited for the trace store"
        );
        sqlx::query("INSERT INTO trace.break (feed_id, n, kind, said) VALUES ($1, 4, 'gap', $2)")
            .bind(FEED)
            .bind(said)
            .execute(&store.pool)
            .await
            .unwrap();
    };
    let to_read = async || {
        let runs = store.unread_runs().await.unwrap();
        runs.iter().map(|run| run.run_n).collect::<Vec<_>>()
    };
    let follows = async || {
        let runs = store.runs_to_pack(&rig.agent).await.unwrap();
        runs.iter().map(|run| run.follows).collect::<Vec<_>>()
    };
    let pass = async || {
        let (_stop, mut stopping) = watch::channel(false);
        let pace = crate::trace_reader::Pace {
            step: 64,
            pause: Duration::from_millis(1),
            every: Duration::from_secs(3600),
            paused: None,
        };
        crate::trace_reader::pass(store, rig.dir.path(), pace, &mut stopping).await;
    };
    // Line 8 of run 7 never came, and no break of its own says so.
    let two = String::from_utf8(rig.files[1].clone()).unwrap();
    let lines: Vec<&str> = two.split_inclusive('\n').collect();
    let holed = [lines[0], lines[2]].concat();
    std::fs::write(rig.loose(7), &holed).unwrap();
    sqlx::query("UPDATE trace.run SET file_bytes = $1 WHERE run_n = 7")
        .bind(holed.len() as i64)
        .execute(&store.pool)
        .await
        .unwrap();
    let first = rig.run(7).await.first_prev;
    assert_eq!(to_read().await, Vec::<u64>::new());

    // A count that reaches run 7's first line may hide that it does not follow
    // run 2, which is no fault of run 2's.
    let set = async |of: &'static str| {
        sqlx::query(of).execute(&store.pool).await.unwrap();
    };
    counted(7).await;
    set("UPDATE trace.run SET end_hash = NULL, end_reason = NULL WHERE run_n = 2").await;
    set("UPDATE trace.run SET first_prev = repeat('9', 64) WHERE run_n = 7").await;
    pass().await;
    assert_eq!(follows().await, [Some(true), Some(false)]);
    set("ALTER TABLE trace.break DISABLE TRIGGER USER").await;
    set("DELETE FROM trace.break").await;
    set("ALTER TABLE trace.break ENABLE TRIGGER USER").await;
    set("UPDATE trace.run SET follows = NULL").await;
    sqlx::query("UPDATE trace.run SET first_prev = $1 WHERE run_n = 7")
        .bind(&first)
        .execute(&store.pool)
        .await
        .unwrap();

    counted(6).await;
    assert_eq!(to_read().await, [2]);
    assert_eq!(follows().await, [None, Some(true)]);
    let (_, begun) = rig.begin(&[key(2)]).await;
    assert_eq!(begun, Err(NotBegun::Run(key(2))));
    pass().await;
    assert_eq!(follows().await, [Some(true), Some(true)]);

    counted(8).await;
    assert_eq!(to_read().await, [7]);
    pass().await;
    assert_eq!(to_read().await, Vec::<u64>::new());
    assert_eq!(follows().await, [Some(true), Some(false)]);
    let (_, begun) = rig.begin(&[key(2), key(7)]).await;
    assert_eq!(begun, Err(NotBegun::Run(key(7))));

    // What was found was found of one file alone.
    let grown = async |back: bool| {
        let mut run = rig.run(7).await;
        run.file_bytes += 1;
        if back {
            let runs = [run];
            store.rewind_feed(FEED, None, 1, &runs).await.unwrap();
        } else {
            let commit = Commit {
                runs: vec![run],
                ..Commit::default()
            };
            store.commit_catch(FEED, &commit).await.unwrap();
        }
        let seen = follows().await;
        sqlx::query("UPDATE trace.run SET file_bytes = $1, follows = NULL WHERE run_n = 7")
            .bind(holed.len() as i64)
            .execute(&store.pool)
            .await
            .unwrap();
        pass().await;
        assert_eq!(follows().await, [Some(true), Some(false)]);
        seen
    };
    assert_eq!(grown(false).await, [Some(true), None]);
    assert_eq!(grown(true).await, [Some(true), None]);

    // The same hole, named by a break of its own.
    breaks(&rig, 8, "skipped").await;
    sqlx::query("UPDATE trace.run SET follows = NULL")
        .execute(&store.pool)
        .await
        .unwrap();
    pass().await;
    assert_eq!(follows().await, [Some(true), Some(true)]);
    assert_eq!(rig.sealed().await.state, PackState::Sealed);
}

/// **A second try at a pack takes nothing from the one that sealed it**: it
/// began while the pack was being made, and ends after the seal.
///
/// Perturbation: in `go_on`, go on with the pack as it was before the ask, and
/// the late refusal is an error; and in `pack_not_made`, remove the files
/// before the row is looked at, and the sealed pack's file is gone too.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_second_try_leaves_a_sealed_pack_alone() {
    let Some(rig) = rig().await else { return };
    let pack_id = rig.both().await;
    struct Late<'a>(&'a Rig, &'a str);
    impl Keeper for Late<'_> {
        fn keep<'a>(&'a self, _: &'a AgentId, _: &'a str, _: &'a str) -> BoxFuture<'a, Kept> {
            Box::pin(async {
                let first = self.0.go_on(self.1, &Agent::that(Kept::Stands), FULL).await;
                assert_eq!(first, Some(Made::Sealed));
                Kept::Refused("late".to_owned())
            })
        }

        fn let_go<'a>(&'a self, _: &'a AgentId, _: &'a str, _: &'a str) -> BoxFuture<'a, bool> {
            Box::pin(async { false })
        }
    }
    let (store, dir) = (&rig.fresh.store, rig.dir.path());
    let late = Late(&rig, &pack_id);
    let made = go_on(store, dir, &pack_id, &late, FULL, &rig.going.subscribe()).await;
    assert_eq!(made.unwrap(), Some(Made::Sealed));
    assert_eq!(rig.packs(), [format!("{pack_id}.tar")]);
    assert_eq!(rig.row(&pack_id).await.state, PackState::Sealed);
    assert_eq!(rig.outcome(&pack_id).await.as_deref(), Some("ok"));
}

/// **One pack of an agent at a time, and none of a run that is packed.**
///
/// Perturbation: in `begin_pack`, look at no run's own pack, and a packed run
/// is begun again.
#[tokio::test]
async fn a_run_is_in_one_pack() {
    let Some(rig) = rig().await else { return };
    let (first, begun) = rig.begin(&[key(2)]).await;
    assert_eq!(begun, Ok(1));
    let (_, begun) = rig.begin(&[key(7)]).await;
    assert_eq!(begun, Err(NotBegun::Another));
    let made = rig.go_on(&first, &Agent::that(Kept::Stands), FULL).await;
    assert_eq!(made, Some(Made::Sealed));
    let (_, begun) = rig.begin(&[key(7), key(2)]).await;
    assert_eq!(begun, Err(NotBegun::Run(key(2))));
    let (_, begun) = rig.begin(&[key(7)]).await;
    assert_eq!(begun, Ok(2));
}

/// **The loose files go only for a pack that is whole**, and each only at the
/// length that was packed.
///
/// Perturbation: in `free`, read no SHA-256, and a changed pack costs the
/// loose files; or remove a file of another length.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn the_loose_files_go_for_a_whole_pack_alone() {
    let Some(rig) = rig().await else { return };
    let row = rig.sealed().await;
    let pack = rig.pack(&row.pack_id);
    let whole = std::fs::read(&pack).unwrap();
    let mut changed = whole.clone();
    changed[600] ^= 1;
    std::fs::write(&pack, changed).unwrap();
    assert!(!rig.free(&row).await);
    assert_eq!(rig.row(&row.pack_id).await.state, PackState::Missing);
    assert!(rig.loose(2).exists() && rig.loose(7).exists());

    std::fs::write(&pack, whole).unwrap();
    let row = rig.row(&row.pack_id).await;
    assert_eq!(rig.look(&row).await, Found::Back);
    let mut longer = rig.files[1].clone();
    longer.push(b'\n');
    std::fs::write(rig.loose(7), longer).unwrap();
    let row = rig.row(&row.pack_id).await;
    assert!(rig.free(&row).await);
    assert!(!rig.loose(2).exists() && rig.loose(7).exists());
    assert!(rig.row(&row.pack_id).await.loose_gone_at.is_some());
    assert_eq!(rig.read().await, rig.files);
}

/// **A sealed pack that is not there** has its runs loose again where each of
/// them still has its own file, and is missing where one has not.
///
/// The same where its file is another, which goes.
///
/// Perturbation: in `look`, take a loose file by its length alone, and a
/// changed one stands for what was packed; or in `unpack`, remove nothing, and
/// the other file stays, or refuse a pack that step 7 was done for, and the
/// runs that came back are not read.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_pack_that_is_not_there_gives_its_runs_back() {
    let Some(rig) = rig().await else { return };
    let row = rig.sealed().await;
    assert_eq!(rig.look(&row).await, Found::AsBefore);
    std::fs::remove_file(rig.pack(&row.pack_id)).unwrap();
    let mut changed = rig.files[1].clone();
    changed[100] ^= 1;
    std::fs::write(rig.loose(7), changed).unwrap();
    assert_eq!(rig.look(&row).await, Found::Missing);
    let row = rig.row(&row.pack_id).await;
    assert_eq!(row.state, PackState::Missing);
    std::fs::write(rig.loose(7), &rig.files[1]).unwrap();
    assert_eq!(rig.look(&row).await, Found::LooseAgain);
    assert_eq!(rig.row(&row.pack_id).await.state, PackState::NotMade);
    assert_eq!(rig.run(2).await.packed, None);
    assert_eq!(rig.read().await, rig.files);

    let row = rig.sealed().await;
    assert_eq!(row.count, 1);
    std::fs::write(rig.pack(&row.pack_id), "another").unwrap();
    assert_eq!(rig.look(&row).await, Found::LooseAgain);
    assert_eq!(rig.packs(), Vec::<String>::new());
    assert_eq!(rig.read().await, rig.files);

    // A trace store put back from a copy of before the seal: the loose files
    // that step 7 removed are there again, and the pack is not.
    let row = rig.sealed().await;
    assert!(rig.free(&row).await);
    std::fs::remove_file(rig.pack(&row.pack_id)).unwrap();
    for (n, bytes) in [2, 7].into_iter().zip(&rig.files) {
        std::fs::write(rig.loose(n), bytes).unwrap();
    }
    let row = rig.row(&row.pack_id).await;
    assert_eq!(rig.look(&row).await, Found::LooseAgain);
    assert_eq!(rig.read().await, rig.files);
}

/// **A run none of whose lines were kept is packed too**, with a file or
/// without one: a start that set its feed back leaves such a row.
///
/// Perturbation: in `write`, open the file of every run, and the pack is not
/// made; or in `look`, ask a file of every run, and the pack is missing.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_run_of_no_lines_is_packed() {
    let Some(rig) = rig().await else { return };
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n, closed, file_bytes, \
         facts_read) VALUES ($1, 10, repeat('9', 64), 10, true, 0, true)",
    )
    .bind(FEED)
    .execute(&rig.fresh.store.pool)
    .await
    .unwrap();
    let (pack_id, begun) = rig.begin(&[key(2), key(7), key(10)]).await;
    assert!(begun.is_ok(), "{begun:?}");
    let made = rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
    assert_eq!(made, Some(Made::Sealed));
    let run = rig.run(10).await;
    let bytes = RunBytes::of(rig.dir.path(), rig.agent.as_str(), &run);
    assert_eq!(bytes.open().unwrap().len().unwrap(), 0);
    assert_eq!(run.packed.unwrap().last_hash, "9".repeat(64));
    std::fs::remove_file(rig.pack(&pack_id)).unwrap();
    let row = rig.row(&pack_id).await;
    assert_eq!(rig.look(&row).await, Found::LooseAgain);
}

/// **The catalog itself keeps what is packed**: no line is added to a packed
/// run or taken from it, it is not dropped, and a pack's row is not taken back.
///
/// Perturbation: drop the trigger `run_packed_stands` from migration `0092`,
/// and the first statement goes through.
#[tokio::test]
async fn the_catalog_keeps_what_is_packed() {
    let Some(rig) = rig().await else { return };
    let row = rig.sealed().await;
    for statement in [
        "UPDATE trace.run SET last_n = last_n + 1, file_bytes = file_bytes + 9 WHERE run_n = 7",
        "UPDATE trace.run SET packed_last_hash = repeat('0', 64)",
        "UPDATE trace.run SET pack_id = NULL",
        "UPDATE trace.pack SET sha256 = repeat('0', 64)",
        "UPDATE trace.pack SET state = 'making'",
        "UPDATE trace.pack SET count = 7",
        "UPDATE trace.pack SET state = 'deleting'",
        "UPDATE trace.pack SET state = 'deleted', deleted_at = now()",
        "UPDATE trace.pack SET mark_off_at = now()",
        "UPDATE trace.run SET dropped_last_hash = repeat('0', 64)",
        "DELETE FROM trace.pack_run",
        "DELETE FROM trace.pack",
        "TRUNCATE trace.pack CASCADE",
    ] {
        let sent = sqlx::query(sqlx::AssertSqlSafe(statement));
        let sent = sent.execute(&rig.fresh.store.pool).await;
        assert!(sent.is_err(), "{statement}");
    }
    assert_eq!(rig.row(&row.pack_id).await, row);
}

/// **The runs' files are opened one after the other**, and a stop ends each
/// read of a whole run, also the one that only counts a run's bytes: here the
/// server stops, and nothing is found of a file that is gone or of a pack that
/// does not read.
///
/// Perturbations: open every run's file before the first is read; or count the
/// bytes with no look at the stop.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_stop_is_heard_in_the_first_run() {
    let Some(rig) = rig().await else { return };
    let stands = || Agent::that(Kept::Stands);
    let pack_id = rig.both().await;
    std::fs::remove_file(rig.loose(7)).unwrap();
    rig.going.send_replace(true);
    let made = rig.go_on(&pack_id, &stands(), FULL).await;
    assert_eq!(made, Some(Made::Stopped));
    std::fs::write(rig.loose(7), &rig.files[1]).unwrap();

    rig.going.send_replace(false);
    let renamed = Pace {
        stop_after: Some(5),
        ..FULL
    };
    rig.go_on(&pack_id, &stands(), renamed).await;
    let place = pack_file(rig.dir.path(), rig.agent.as_str(), &pack_id);
    std::fs::write(place, "no pack").unwrap();
    rig.going.send_replace(true);
    let made = rig.go_on(&pack_id, &stands(), FULL).await;
    assert_eq!(made, Some(Made::Stopped));
    assert_eq!(rig.row(&pack_id).await.why, None);
}

/// The server's work behind the packs, its agent's admin answering `kept`.
fn job(rig: &Rig, kept: Kept, alerts: &Alerts) -> Job {
    job_of(rig, Agent::that(kept), alerts)
}

fn job_of(rig: &Rig, agent: Agent, alerts: &Alerts) -> Job {
    Job {
        store: rig.fresh.store.clone(),
        dir: rig.dir.path().to_owned(),
        keeper: Box::new(agent),
        alerts: alerts.clone(),
        stopping: rig.going.subscribe(),
        silent: Default::default(),
        vain: Default::default(),
        stuck: Default::default(),
    }
}

/// The pack was read whole at `at`, or never.
async fn checked(rig: &Rig, pack: &PackRow, at: Option<DateTime<Utc>>) {
    let set = "UPDATE trace.pack SET checked_at = $2 WHERE pack_id = $1";
    let set = sqlx::query(set).bind(&pack.pack_id).bind(at);
    set.execute(&rig.fresh.store.pool).await.unwrap();
}

/// The pack's file with one byte of it another, its length the same. Answers
/// the file as it was.
fn change(rig: &Rig, pack: &PackRow) -> Vec<u8> {
    let place = rig.pack(&pack.pack_id);
    let whole = std::fs::read(&place).unwrap();
    let mut changed = whole.clone();
    changed[600] ^= 1;
    std::fs::write(&place, changed).unwrap();
    whole
}

/// **A pack in the making is gone on with, and waits a day for its agent's
/// admin**, no longer: it ends as not made then, its runs are free again, and
/// a mark that a lost answer may have left is taken off once admin answers.
/// The day begins with the first ask in vain, so a pack that a server which was
/// off left behind is not ended at once.
///
/// Perturbations: end it at the first silence, or never; count the day from the
/// pack's first record; begin it anew where another hand was at the packs when it
/// was over; or ask for the mark of a deleted pack alone, and that of one not made
/// stays for ever.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn a_pack_waits_a_day_for_the_agent_and_no_longer() {
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let pack_id = rig.both().await;
    let row = async || rig.row(&pack_id).await;
    let (now, hours) = (Utc::now(), TimeDelta::hours);
    let away = job(&rig, Kept::Away, &alerts);
    for later in [30, 53] {
        away.turn(now + hours(later), FULL).await;
        assert_eq!(row().await.state, PackState::Making, "{later}");
    }
    // The day is over while another hand is at this agent's packs, and it stays
    // over until the pack could end.
    let place = rig.pack(&pack_id);
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    let lock = std::fs::File::open(place.parent().unwrap()).unwrap();
    lock.lock().unwrap();
    away.turn(now + hours(55), FULL).await;
    assert_eq!(row().await.state, PackState::Making);
    lock.unlock().unwrap();
    away.turn(now + hours(55), FULL).await;
    let ended = row().await;
    assert_eq!(ended.state, PackState::NotMade);
    let why = ended.why.unwrap();
    assert!(why.contains("did not say for a day"), "{why}");
    assert_eq!(rig.outcome(&pack_id).await.as_deref(), Some("failed"));

    away.turn(now + hours(56), FULL).await;
    assert_eq!(row().await.mark_off, None);
    let there = job(&rig, Kept::Stands, &alerts);
    there.turn(now + hours(57), FULL).await;
    let off = row().await.mark_off;
    assert!(off.is_some());
    there.turn(now + hours(58), FULL).await;
    assert_eq!(row().await.mark_off, off);
    let again = "UPDATE trace.pack SET why = 'another' WHERE pack_id = $1";
    let again = sqlx::query(again).bind(&pack_id);
    assert!(again.execute(&rig.fresh.store.pool).await.is_err());

    let next = rig.both().await;
    there.turn(now, FULL).await;
    assert_eq!(rig.row(&next).await.state, PackState::Sealed);
    assert_eq!(rig.read().await, rig.files);
}

/// **An agent that lets go of nothing is asked once a turn**, however many of
/// its packs are gone, so its silence holds up no other work.
///
/// Perturbation: ask it for each.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn an_agent_that_does_not_answer_is_asked_once_a_turn() {
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let mut gone = Vec::new();
    for _ in 0..2 {
        let pack_id = rig.both().await;
        let full = Agent::that(Kept::Refused("no place".to_owned()));
        let made = rig.go_on(&pack_id, &full, FULL).await;
        assert!(matches!(made, Some(Made::NotMade(_))), "{made:?}");
        gone.push((format!("off {}", rig.seal), pack_id));
    }
    for (kept, asks) in [(Kept::Away, &gone[..1]), (Kept::Stands, &gone[..])] {
        let agent = Agent::that(kept);
        let asked = agent.asked.clone();
        job_of(&rig, agent, &alerts).turn(Utc::now(), FULL).await;
        assert_eq!(*asked.lock().unwrap(), asks);
    }
}

/// **The loose files go seven days after the seal, of a sealed pack that is
/// whole.**
///
/// Perturbations: take no account of the seven days; or remove by a `missing`
/// row too.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn the_loose_files_go_after_seven_days() {
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let there = job(&rig, Kept::Stands, &alerts);
    let sealed = rig.sealed().await;
    let row = async || rig.row(&sealed.pack_id).await;
    let at = sealed.sealed_at.unwrap();
    let (hours, week) = (TimeDelta::hours, TimeDelta::days(7));
    let loose = || [2, 7].map(|n| rig.loose(n).exists());

    there.turn(at + week - hours(1), FULL).await;
    assert_eq!((loose(), row().await.loose_gone_at), ([true; 2], None));

    // A row that says missing removes nothing, whatever its file is. That turn
    // finds the file whole, and an hour later step 7 is done.
    let store = &rig.fresh.store;
    store.pack_is_there(&sealed.pack_id, false).await.unwrap();
    there.turn(at + week, FULL).await;
    let back = row().await;
    assert_eq!((loose(), back.loose_gone_at), ([true; 2], None));
    assert_eq!(back.state, PackState::Sealed);
    checked(&rig, &sealed, Some(at + week)).await;
    there.turn(at + week + hours(1), FULL).await;
    assert_eq!(loose(), [false; 2]);
    assert!(row().await.loose_gone_at.is_some());
    assert_eq!(rig.read().await, rig.files);
}

/// **One whole pack is read each hour, the one that was read longest ago**, and
/// one that cannot be read, or whose step 7 cannot be done, holds up no other.
/// A pack that was changed at its length is found, said once, and taken back
/// when its file is right again.
///
/// Perturbations: read by the length alone; read at every turn; read the first
/// row each time; note a reading where another hand held the packs; let a fault
/// of step 7 end the turn's work at that pack, or leave the look after it to
/// the hour's; wait for a time that a clock set back left to come, or let it hide
/// a reading of this hour; or tell nobody.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn one_whole_pack_is_read_each_hour() {
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let there = job(&rig, Kept::Stands, &alerts);
    let mut packs = Vec::new();
    for n in [2, 7] {
        let (pack_id, begun) = rig.begin(&[key(n)]).await;
        assert!(begun.is_ok(), "{begun:?}");
        let made = rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
        assert_eq!(made, Some(Made::Sealed));
        packs.push(rig.row(&pack_id).await);
    }
    let [first, second] = &packs[..] else {
        panic!("{packs:?}")
    };
    let (day, hours) = (TimeDelta::days(1), TimeDelta::hours);
    let at = second.sealed_at.unwrap() + day;
    let read = async |pack: &PackRow| rig.row(&pack.pack_id).await.checked_at;

    // Another hand is at this agent's packs, so nothing was read.
    let place = rig.pack(&first.pack_id);
    let lock = std::fs::File::open(place.parent().unwrap()).unwrap();
    lock.lock().unwrap();
    there.turn(at, FULL).await;
    assert_eq!((read(first).await, read(second).await), (None, None));
    lock.unlock().unwrap();
    there.turn(at, FULL).await;
    assert!(read(first).await.is_some());
    assert_eq!(read(second).await, None);

    // The clock was set back after that reading, and the work goes on.
    checked(&rig, first, Some(at + day)).await;
    there.turn(at, FULL).await;
    assert!(read(second).await.is_some());

    // That time hides no reading of this hour.
    checked(&rig, first, Some(at + day)).await;
    let just = at - TimeDelta::minutes(5);
    checked(&rig, second, Some(just)).await;
    there.turn(at, FULL).await;
    let said = read(second).await.unwrap() - just;
    assert!(said.abs() < TimeDelta::seconds(1), "{said}");

    // The hour holds for both, and then the other one has its turn.
    checked(&rig, first, Some(at)).await;
    checked(&rig, second, None).await;
    let whole = change(&rig, second);
    there
        .turn(at + hours(1) - TimeDelta::minutes(1), FULL)
        .await;
    assert_eq!(rig.row(&second.pack_id).await.state, PackState::Sealed);
    let gone = [2, 7].map(|n| std::fs::rename(rig.loose(n), rig.loose(n).with_extension("away")));
    assert!(gone.iter().all(Result::is_ok));
    there.turn(at + hours(1), FULL).await;
    assert_eq!(rig.row(&second.pack_id).await.state, PackState::Missing);
    assert_eq!(rig.row(&first.pack_id).await.state, PackState::Sealed);
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let raised = "SELECT kind, subject FROM alert";
        let raised: Vec<(String, String)> = sqlx::query_as(raised)
            .fetch_all(&rig.fresh.store.pool)
            .await
            .unwrap();
        if raised == [("pack_missing".to_owned(), second.pack_id.clone())] {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "{raised:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    std::fs::write(rig.pack(&second.pack_id), whole).unwrap();
    checked(&rig, second, Some(at - hours(1))).await;
    there.turn(at + hours(1), FULL).await;
    assert_eq!(rig.row(&second.pack_id).await.state, PackState::Sealed);

    // A step 7 that cannot be done reads no pack, so the hour's one reading
    // stays the one that was noted (#682).
    for n in [2, 7] {
        std::fs::rename(rig.loose(n).with_extension("away"), rig.loose(n)).unwrap();
    }
    let runs = rig.loose(2).parent().unwrap().to_owned();
    let mode = |mode| std::fs::set_permissions(&runs, PermissionsExt::from_mode(mode)).unwrap();
    let late = at + TimeDelta::days(8);
    let moment = late - hours(2);
    checked(&rig, first, Some(moment)).await;
    checked(&rig, second, Some(late)).await;
    mode(0o500);
    there.turn(late, FULL).await;
    mode(0o700);
    assert!(rig.loose(2).exists());
    let after = read(first).await;
    let moved = after.unwrap() - moment;
    assert!(moved.abs() < TimeDelta::seconds(1), "{after:?}");
    assert_eq!(rig.read().await, rig.files);
}

/// **A pack that was changed or cannot be read before its loose files went**
/// gives its runs back to them, in the turn that finds it, and none is removed.
///
/// Perturbations: remove them by the seal's age alone; take a file that cannot
/// be read for a fault of the look, and nothing is given back; or leave a pack
/// found changed at its removal to the hour's reading, and it stands as sealed.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn no_loose_file_goes_for_a_pack_that_was_changed() {
    for unread in [false, true] {
        let Some(rig) = rig().await else { return };
        let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
        let sealed = rig.sealed().await;
        let late = sealed.sealed_at.unwrap() + TimeDelta::days(8);
        if unread {
            let shut = PermissionsExt::from_mode(0o000);
            std::fs::set_permissions(rig.pack(&sealed.pack_id), shut).unwrap();
        } else {
            change(&rig, &sealed);
        }
        let there = job(&rig, Kept::Stands, &alerts);
        there.turn(late, FULL).await;
        let row = rig.row(&sealed.pack_id).await;
        assert_eq!(row.state, PackState::NotMade, "{unread}");
        assert!(rig.loose(2).exists() && rig.loose(7).exists());
        assert_eq!(rig.run(2).await.packed, None);
        assert_eq!(rig.read().await, rig.files);
    }

    // The same where the hour's one reading is another pack's.
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let mut packs = Vec::new();
    for n in [2, 7] {
        let (pack_id, begun) = rig.begin(&[key(n)]).await;
        assert!(begun.is_ok(), "{begun:?}");
        rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
        packs.push(rig.row(&pack_id).await);
    }
    let late = packs[1].sealed_at.unwrap() + TimeDelta::days(8);
    checked(&rig, &packs[0], Some(late - TimeDelta::hours(3))).await;
    checked(&rig, &packs[1], Some(late - TimeDelta::hours(2))).await;
    change(&rig, &packs[1]);
    job(&rig, Kept::Stands, &alerts).turn(late, FULL).await;
    let state = async |pack: &PackRow| rig.row(&pack.pack_id).await.state;
    assert_eq!(state(&packs[0]).await, PackState::Sealed);
    assert_eq!(state(&packs[1]).await, PackState::NotMade);
    assert_eq!(
        [rig.loose(2).exists(), rig.loose(7).exists()],
        [false, true]
    );
}

/// **A step 7 that cannot be done is no doubt of the pack** (#682): with two
/// packs whose loose files cannot be removed a turn notes the hour's one
/// reading, no later turn of the hour tries again, and the files go an hour
/// later, once they can.
///
/// Perturbations: look at a pack whose files cannot be removed; read it before
/// that is known; forget when it was tried, and the next turn removes them; or
/// take the turn's start for when it was tried.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn a_removal_that_fails_reads_no_pack_again_and_waits_an_hour() {
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let there = job(&rig, Kept::Stands, &alerts);
    let mut packs = Vec::new();
    for n in [2, 7] {
        let (pack_id, begun) = rig.begin(&[key(n)]).await;
        assert!(begun.is_ok(), "{begun:?}");
        rig.go_on(&pack_id, &Agent::that(Kept::Stands), FULL).await;
        packs.push(rig.row(&pack_id).await);
    }
    let late = packs[1].sealed_at.unwrap() + TimeDelta::days(8);
    let moment = late - TimeDelta::hours(2);
    for pack in &packs {
        checked(&rig, pack, Some(moment)).await;
    }
    let noted = async || {
        let mut noted = 0;
        for pack in &packs {
            let read = rig.row(&pack.pack_id).await.checked_at;
            noted +=
                usize::from(read.is_some_and(|at| (at - moment).abs() > TimeDelta::seconds(1)));
        }
        noted
    };
    let loose = || [rig.loose(2).exists(), rig.loose(7).exists()];
    let runs = rig.loose(2).parent().unwrap().to_owned();
    let mode = |mode| std::fs::set_permissions(&runs, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o500);
    there.turn(late, FULL).await;
    mode(0o700);
    assert_eq!((noted().await, loose()), (1, [true; 2]));
    let tried: Vec<_> = there.stuck.lock().unwrap().values().copied().collect();
    assert!(
        tried.len() == 2 && tried.iter().all(|at| *at > late),
        "{tried:?}"
    );
    there.turn(late + TimeDelta::minutes(5), FULL).await;
    assert_eq!(loose(), [true; 2], "tried again within the hour");
    for pack in &packs {
        checked(&rig, pack, Some(moment)).await;
    }
    there.turn(late + TimeDelta::hours(1), FULL).await;
    assert_eq!(loose(), [true; 2], "tried within an hour of the failure");
    there.turn(late + TimeDelta::hours(2), FULL).await;
    assert_eq!(loose(), [false; 2]);
}

/// **A loose file that stays, of another length than the packed copy, asks for no
/// right to its folder**: where the files of a pack stay so, in a folder that gives
/// none, step 7 is done.
///
/// Perturbation: ask for the right to the folder of every run of the pack.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn a_file_that_stays_asks_for_no_right_to_its_folder() {
    use std::io::Write;
    let Some(rig) = rig().await else { return };
    let (alerts, _tasks) = Alerts::start(rig.fresh.store.clone(), None);
    let sealed = rig.sealed().await;
    for n in [2, 7] {
        let file = std::fs::OpenOptions::new().append(true).open(rig.loose(n));
        file.unwrap().write_all(b"more").unwrap();
    }
    let runs = rig.loose(2).parent().unwrap().to_owned();
    let mode = |mode| std::fs::set_permissions(&runs, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o500);
    let late = sealed.sealed_at.unwrap() + TimeDelta::days(8);
    job(&rig, Kept::Stands, &alerts).turn(late, FULL).await;
    mode(0o700);
    assert!(rig.loose(2).exists() && rig.loose(7).exists());
    let row = rig.row(&sealed.pack_id).await;
    assert!(row.loose_gone_at.is_some(), "{row:?}");
}
