//! **The beginning of a pack** (Spec 7.13): the save point that is marked ahead
//! of it, the one that is old enough already, and the marks that no pack comes
//! of. The agent's admin is a fake that holds a list of save points. No name is
//! a real one.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use futures::future::BoxFuture;
use serde_json::json;
use tokio::sync::watch;

use crate::alerting::{AlertTasks, Alerts};
use crate::link::admin_service::sha256_hex;
use crate::link::catch::run_file;
use crate::link::keeping::Said;
use crate::link::prompt_box::SavePoints;
use crate::pack_ahead::Ahead;
use crate::pack_job::Job;
use crate::packing::{Keeper, Kept, Pace};
use crate::packing_tests::chain;
use crate::store::mark_ahead::AheadRow;
use crate::store::pack::PackState;
use crate::store::read::tests::{Fresh, fresh_store};
use crate::store::{AgentId, Store};

const FEED: &str = "tf-00000000000000a1";
const FULL: Pace = Pace {
    pause: Duration::ZERO,
    stop_after: None,
};

#[derive(Default)]
struct Box {
    holds: Vec<String>,
    marks: BTreeSet<(String, String)>,
    asked: Vec<String>,
    /// It answers nothing.
    away: bool,
    full: bool,
    /// It is not connected.
    gone: bool,
    /// It gives no list.
    no_list: bool,
    /// It gives its list, and answers no other ask.
    silent: bool,
    /// Its list leaves older ones out.
    cut: bool,
    /// A person turns the days off while it is asked for its list.
    turned_off: bool,
}

/// An agent's admin with its list of save points and the marks on them.
#[derive(Clone)]
struct Admin(Store, Arc<Mutex<Box>>);

impl Admin {
    fn is<T>(&self, of: impl FnOnce(&mut Box) -> T) -> T {
        of(&mut self.1.lock().unwrap())
    }

    /// What it was asked since the last look.
    fn asked(&self) -> Vec<String> {
        self.is(|it| std::mem::take(&mut it.asked))
    }

    fn marks(&self) -> Vec<String> {
        self.is(|it| it.marks.iter().map(|(of, _)| of[..2].to_owned()).collect())
    }
}

impl Keeper for Admin {
    fn keep<'a>(&'a self, _: &'a AgentId, digest: &'a str, pack: &'a str) -> BoxFuture<'a, Kept> {
        let kept = self.is(|it| {
            it.asked.push(format!("keep {}", &digest[..2]));
            if it.away || it.silent {
                return Kept::Away;
            }
            if it.full || !it.holds.iter().any(|held| held == digest) {
                return Kept::Refused("the agent said no".to_owned());
            }
            it.marks.insert((digest.to_owned(), pack.to_owned()));
            Kept::Stands
        });
        std::boxed::Box::pin(async { kept })
    }

    fn able(&self, _: &AgentId) -> bool {
        self.is(|it| !it.gone)
    }

    fn list<'a>(&'a self, agent: &'a AgentId) -> BoxFuture<'a, bool> {
        std::boxed::Box::pin(async {
            let lines = self.is(|it| {
                it.asked.push("list".to_owned());
                let line = |(i, digest): (usize, &String)| {
                    json!({
                        "name": format!("{:04}.save-point", i + 1), "sha256": digest,
                        "ordinal": i + 1, "taken": "2026-12-01T10:00:00Z", "how": "published",
                        "prompt": null, "loadable": true, "marks": [],
                    })
                };
                (!it.away && !it.no_list)
                    .then(|| it.holds.iter().enumerate().map(line).collect::<Vec<_>>())
            });
            let Some(lines) = lines else { return false };
            if self.is(|it| it.turned_off) {
                let off = "UPDATE trace.retention SET days = NULL";
                sqlx::query(off).execute(&self.0.pool).await.unwrap();
            }
            let mut listed = json!({"kind": "save_points", "keep": 10, "lines": lines});
            if self.is(|it| it.cut) {
                listed["cut"] = json!(1);
            }
            let said = Said::Listed(SavePoints::of(&listed).unwrap());
            self.0.points_said(agent, &said).await.unwrap();
            true
        })
    }

    fn let_go<'a>(&'a self, _: &'a AgentId, digest: &'a str, pack: &'a str) -> BoxFuture<'a, bool> {
        let off = self.is(|it| {
            it.asked.push(format!("let go {}", &digest[..2]));
            let answers = !it.away && !it.silent;
            if answers {
                it.marks.remove(&(digest.to_owned(), pack.to_owned()));
            }
            answers
        });
        std::boxed::Box::pin(async move { off })
    }
}

struct Rig {
    fresh: Fresh,
    agent: AgentId,
    person: String,
    dir: tempfile::TempDir,
    admin: Admin,
    job: Job,
    now: DateTime<Utc>,
    /// The hash of the last line laid.
    last: Mutex<String>,
    _tasks: AlertTasks,
}

fn digest(of: &str) -> String {
    of.repeat(32)
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let store = fresh.store.clone();
    let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    let registered = store.register_agent("box-a", "karl", Some("lab"), &a, &b, &c);
    let (agent, _) = registered.await.unwrap();
    let person: String = sqlx::query_scalar(
        "INSERT INTO person (name, name_key) VALUES ('ada', 'ada') RETURNING person_id::TEXT",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, closed_at) \
         VALUES ($1, $2, '00000000000000a1', 1, now())",
    )
    .bind(FEED)
    .bind(agent.as_str())
    .execute(&store.pool)
    .await
    .unwrap();
    let dir = crate::test_dir::tempdir().unwrap();
    let admin = Admin(store.clone(), Arc::default());
    let (alerts, tasks) = Alerts::start(store.clone(), None);
    let job = Job {
        store: store.clone(),
        dir: dir.path().to_owned(),
        keeper: std::boxed::Box::new(admin.clone()),
        alerts,
        stopping: watch::channel(false).1,
        silent: Default::default(),
        vain: Default::default(),
        stuck: Default::default(),
    };
    Some(Rig {
        agent,
        person,
        dir,
        admin,
        job,
        now: Utc::now(),
        last: Mutex::new(sha256_hex(b"line 1")),
        _tasks: tasks,
        fresh,
    })
}

impl Rig {
    /// **A run of nine lines from `n`** that started from `from`, ended with a
    /// save point of its own and was unloaded `ago` days before now; the agent
    /// holds that save point.
    async fn run(&self, n: u64, from: Option<&str>, made: &str, ago: i64) {
        let prev = self.last.lock().unwrap().clone();
        let (bytes, end) = chain(n, &prev, 9);
        *self.last.lock().unwrap() = end.clone();
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, \
             end_reason, end_hash, file_bytes, facts_read, load_line, from_save_point, \
             last_save_point, last_save_point_line, unload_line, unload_at) \
             VALUES ($1, $2, 'run-' || $2, $3, $2 + 8, true, 'closed', $4, $5, true, $2 + 1, $6, $7, \
             $2 + 5, $2 + 7, $8)",
        )
        .bind(FEED)
        .bind(n as i64)
        .bind(&prev)
        .bind(&end)
        .bind(bytes.len() as i64)
        .bind(from.map(digest))
        .bind(digest(made))
        .bind(self.now - TimeDelta::days(ago))
        .execute(&self.fresh.store.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO trace.save_point (agent_id, digest, made_feed, made_run, made_line, \
             made_name, made_at) VALUES ($1, $2, $3, $4, $4 + 5, 'evening', $5)",
        )
        .bind(self.agent.as_str())
        .bind(digest(made))
        .bind(FEED)
        .bind(n as i64)
        .bind(self.now - TimeDelta::days(ago))
        .execute(&self.fresh.store.pool)
        .await
        .unwrap();
        let path = run_file(self.dir.path(), self.agent.as_str(), FEED, n);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
        self.admin.is(|it| it.holds.push(digest(made)));
    }

    /// A person sets the days, or turns them off.
    async fn days(&self, days: Option<i32>) {
        sqlx::query(
            "INSERT INTO trace.retention (agent_id, days, version, set_by, set_record) \
             VALUES ($1, $2, 1, $3, 'au-00000000000000a1') ON CONFLICT (agent_id) \
             DO UPDATE SET days = $2",
        )
        .bind(self.agent.as_str())
        .bind(days)
        .bind(&self.person)
        .execute(&self.fresh.store.pool)
        .await
        .unwrap();
    }

    /// One turn of the job, `days` and `hours` from now.
    async fn turn(&self, days: i64, hours: i64) {
        let at = self.now + TimeDelta::days(days) + TimeDelta::hours(hours);
        self.job.turn(at, FULL).await;
    }

    async fn ahead(&self) -> Option<AheadRow> {
        let rows = self.fresh.store.marks_ahead(&self.agent).await.unwrap();
        rows.into_iter().next()
    }

    /// Each pack: its save point, how many runs it holds, and its state.
    async fn packs(&self) -> Vec<(String, usize, PackState)> {
        let store = &self.fresh.store;
        let mut packs = store.packs(&self.agent).await.unwrap();
        packs.sort_by_key(|pack| pack.began_at);
        let mut said = Vec::new();
        for pack in packs {
            let runs = store.runs_of_pack(&pack.pack_id).await.unwrap().len();
            said.push((pack.seal[..2].to_owned(), runs, pack.state));
        }
        said
    }
}

fn sealed(seal: &str, runs: usize) -> (String, usize, PackState) {
    (seal.to_owned(), runs, PackState::Sealed)
}

/// **A pack ends at the save point that was marked for it ahead** (Spec 7.13):
/// the newest is marked under the number that the pack will bear, the agent is
/// asked for it once, and the pack begins when that one is as old as the days,
/// also where the agent let go of every other one since. An agent that is not
/// connected then is waited for, and its mark with it. The pack names the change
/// of the days that it was made under.
///
/// Perturbations: in `Ahead::find` mark nothing; in `Ahead::wait`
/// begin before the days are over, or under another number; or in `Ahead::may`
/// begin where the agent cannot be asked.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_pack_ends_at_the_save_point_that_was_marked_ahead() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 3).await;
    rig.run(12, Some("a1"), "b2", 1).await;
    rig.turn(0, 0).await;
    assert_eq!(rig.admin.asked(), [""; 0], "no days are set");
    rig.days(Some(30)).await;
    rig.turn(0, 0).await;
    assert_eq!(rig.admin.asked(), ["list", "keep b2"]);
    let marked = rig.ahead().await.unwrap();
    assert!(marked.waits() && marked.stands.is_some());
    assert_eq!(marked.seal, digest("b2"));
    rig.admin
        .is(|it| it.holds.retain(|held| *held == digest("b2")));
    // Its list is read each day that the mark waits. The older one is old
    // enough first, and the agent has it no more.
    for (days, hours, asked) in [(0, 12, &[][..]), (1, 12, &["list"]), (28, 12, &["list"])] {
        rig.turn(days, hours).await;
        assert_eq!(rig.admin.asked(), asked, "{days}");
        assert_eq!(rig.packs().await, []);
    }
    rig.admin.is(|it| it.gone = true);
    rig.turn(29, 1).await;
    assert_eq!(rig.packs().await, []);
    rig.admin.is(|it| it.gone = false);
    rig.turn(29, 1).await;
    assert_eq!(rig.packs().await, [sealed("b2", 2)]);
    let store = &rig.fresh.store;
    let pack = store.pack(&marked.pack_id).await.unwrap().unwrap();
    assert_eq!(pack.state, PackState::Sealed);
    let under: Option<String> =
        sqlx::query_scalar("SELECT set_record::TEXT FROM trace.pack WHERE pack_id = $1")
            .bind(&marked.pack_id)
            .fetch_one(&store.pool)
            .await
            .unwrap();
    assert_eq!(under.as_deref(), Some("au-00000000000000a1"));
    assert_eq!(rig.ahead().await, None, "the mark is the pack's");

    // The next one is marked ahead as soon as there is one.
    rig.run(22, Some("b2"), "c3", -29).await;
    rig.admin.asked();
    rig.turn(29, 2).await;
    assert_eq!(rig.admin.asked(), ["list", "keep c3"]);
    assert_eq!(rig.admin.marks(), ["b2", "c3"]);
}

/// **A save point that is old enough already is used at once** (Spec 7.13): the
/// newest that still stands on the agent, and nothing is marked ahead first.
/// One that the agent no longer has ends no pack and is not asked for.
///
/// Perturbations: in `Ahead::find` begin at none that is old enough, and the
/// newest is marked for thirty days more; take the choice of the runs with no
/// look at the agent's list, and the pack ends at a save point that is gone.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_save_point_that_is_old_enough_is_used_at_once() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.run(12, Some("a1"), "b2", 45).await;
    rig.run(22, Some("b2"), "c3", 40).await;
    rig.run(32, Some("c3"), "d4", 2).await;
    rig.days(Some(30)).await;
    // The third is gone from the agent, though it would do by its age.
    rig.admin
        .is(|it| it.holds.retain(|held| *held != digest("c3")));
    rig.turn(0, 0).await;
    assert_eq!(rig.packs().await, [sealed("b2", 2)]);
    assert_eq!(rig.ahead().await, None);
    assert_eq!(rig.admin.asked(), ["list", "keep b2"]);
    // What is left is marked ahead at the next turn, and its pack holds the run
    // whose own save point is gone.
    rig.turn(0, 1).await;
    assert_eq!(rig.ahead().await.unwrap().seal, digest("d4"));
    rig.turn(28, 1).await;
    assert_eq!(rig.packs().await, [sealed("b2", 2), sealed("d4", 2)]);

    // An agent that has none of them is asked for its list and for no mark.
    rig.run(42, Some("d4"), "e5", 1).await;
    rig.admin.is(|it| it.holds.clear());
    rig.admin.asked();
    rig.turn(29, 2).await;
    assert_eq!(rig.admin.asked(), ["list"]);
    assert_eq!(rig.ahead().await, None);
}

/// **A mark that no pack comes of is taken off** (Spec 7.13): where the days are
/// turned off, the run of its save point is dropped, or a file that its pack
/// needs is damaged. The agent is asked at each turn until it answers, and a
/// time that is set again marks anew.
///
/// Perturbations: in `Ahead::turn` leave a waiting mark where the days are off;
/// in `Ahead::lift` take an ask in vain for an answer; in `Ahead::wait` lift no
/// mark, or that of a run that is gone alone.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_mark_that_no_pack_comes_of_is_taken_off() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 3).await;
    rig.run(12, Some("a1"), "b2", 1).await;
    rig.days(Some(30)).await;
    rig.turn(0, 0).await;
    let first = rig.ahead().await.unwrap();
    rig.days(None).await;
    rig.admin.asked();
    rig.admin.is(|it| it.away = true);
    for hours in [1, 2] {
        rig.turn(0, hours).await;
        assert_eq!(rig.admin.asked(), ["let go b2"], "{hours}");
        assert!(rig.ahead().await.unwrap().goes(), "{hours}");
    }
    rig.admin.is(|it| it.away = false);
    rig.turn(0, 3).await;
    assert!(rig.ahead().await.unwrap().off);
    assert_eq!(rig.admin.marks(), [""; 0]);
    rig.admin.asked();
    rig.turn(0, 4).await;
    assert_eq!(rig.admin.asked(), [""; 0], "it answered");

    rig.days(Some(30)).await;
    rig.turn(0, 5).await;
    let again = rig.ahead().await.unwrap();
    assert!(again.waits() && again.pack_id != first.pack_id);
    sqlx::query(
        "UPDATE trace.run SET dropped_at = now(), dropped_by = $1, \
         dropped_record = 'au-00000000000000a2' WHERE run_n = 12",
    )
    .bind(&rig.person)
    .execute(&rig.fresh.store.pool)
    .await
    .unwrap();
    rig.turn(0, 6).await;
    assert!(rig.ahead().await.unwrap().off);
    rig.turn(0, 7).await;
    assert_eq!(rig.ahead().await.unwrap().seal, digest("a1"));
    assert_eq!(rig.admin.marks(), ["a1"]);

    // A line that can be packed no more holds no other one up.
    rig.run(22, None, "c3", 0).await;
    let first = run_file(rig.dir.path(), rig.agent.as_str(), FEED, 2);
    std::fs::write(first, b"short").unwrap();
    rig.turn(0, 8).await;
    assert_eq!(rig.admin.marks(), [""; 0]);
    rig.turn(1, 9).await;
    assert_eq!(rig.admin.marks(), ["c3"]);
    assert_eq!(rig.packs().await, []);
}

/// **A person takes the agent back to an older save point** (Spec 7.13): the
/// mark stays on the line that was left, whose pack is made when its time
/// comes, and the line that the agent is on now gets the next one.
///
/// Perturbation: in `Ahead::wait` lift a mark that is not on the agent's own
/// line, and the line that was left is packed by nobody.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn the_line_that_was_left_is_packed_by_its_own_mark() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 9).await;
    rig.run(12, Some("a1"), "b2", 8).await;
    rig.days(Some(10)).await;
    rig.turn(0, 0).await;
    rig.run(22, Some("a1"), "c3", 0).await;
    let runs = async || {
        let store = &rig.fresh.store;
        crate::pack_ahead::runs(store, rig.dir.path(), &rig.agent)
            .await
            .unwrap()
    };
    let on = |runs: &[_], seal| crate::retention::on_its_line(runs, &digest(seal));
    let (laid, read) = runs().await;
    read.unwrap();
    assert!(!on(&laid, "b2") && on(&laid, "a1") && on(&laid, "c3"));
    let left = rig.ahead().await.unwrap();
    // The older one goes meanwhile, so no pack ends there.
    rig.admin
        .is(|it| it.holds.retain(|held| *held != digest("a1")));
    rig.admin.asked();
    rig.turn(1, 1).await;
    assert_eq!(rig.admin.asked(), ["list"]);
    assert_eq!(rig.ahead().await.unwrap().pack_id, left.pack_id);
    rig.turn(2, 1).await;
    assert_eq!(rig.packs().await, [sealed("b2", 2)]);
    let pack = rig.fresh.store.pack(&left.pack_id).await.unwrap();
    assert_eq!(pack.unwrap().state, PackState::Sealed, "by its own mark");
    rig.turn(2, 2).await;
    assert_eq!(rig.ahead().await.unwrap().seal, digest("c3"));
    rig.turn(10, 1).await;
    assert_eq!(rig.packs().await, [sealed("b2", 2), sealed("c3", 1)]);
}

/// **An agent that refuses the mark is asked again a day later** and not at
/// each turn. It is asked once to let go of it, since an ask whose answer was
/// lost may have put it. One that does not answer is asked at each turn, its row
/// standing meanwhile. No pack begins without its mark.
///
/// Perturbations: in `Ahead::turn` take no notice of the refusal, or count its
/// day from the row's beginning; in
/// `Ahead::wait` begin with no mark that stands.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn an_agent_that_refuses_the_mark_is_asked_again_a_day_later() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 3).await;
    rig.days(Some(30)).await;
    rig.admin.is(|it| it.full = true);
    rig.turn(0, 0).await;
    let refused = rig.ahead().await.unwrap();
    assert_eq!(refused.refused.unwrap().0, "the agent said no");
    assert_eq!(rig.admin.asked(), ["list", "keep a1"]);
    rig.turn(0, 1).await;
    assert_eq!(rig.admin.asked(), ["let go a1"]);
    rig.turn(0, 23).await;
    assert_eq!(rig.admin.asked(), [""; 0]);
    rig.admin.is(|it| it.full = false);
    rig.turn(1, 1).await;
    assert_eq!(rig.admin.asked(), ["list", "keep a1"]);
    assert!(rig.ahead().await.unwrap().stands.is_some());

    // Of one that lost its answer: the mark is asked for until it stands.
    rig.days(None).await;
    rig.turn(1, 2).await;
    rig.days(Some(30)).await;
    rig.admin.asked();
    rig.turn(1, 3).await;
    let unsure = "UPDATE trace.mark_ahead SET stands_at = NULL WHERE over_at IS NULL";
    let store = &rig.fresh.store;
    sqlx::query(unsure).execute(&store.pool).await.unwrap();
    rig.admin.is(|it| it.away = true);
    rig.admin.asked();
    for days in [2, 40] {
        rig.turn(days, 0).await;
        assert_eq!(rig.admin.asked(), ["keep a1"], "{days}");
        assert_eq!(rig.packs().await, [], "{days}");
    }
    // It answers at last, and refuses: the day begins now.
    rig.admin.is(|it| (it.away, it.full) = (false, true));
    rig.turn(41, 0).await;
    rig.turn(41, 1).await;
    assert_eq!(rig.admin.asked(), ["keep a1", "let go a1"]);
    rig.turn(41, 23).await;
    assert_eq!(rig.admin.asked(), [""; 0]);
    rig.admin.is(|it| it.full = false);
    rig.turn(42, 1).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
}

/// **No pack begins within a day of the last one, or where the drive has less
/// than twice the room of its runs** (Spec 7.13). Nothing is recorded then, and
/// the save point that it is to end at is marked meanwhile.
///
/// Perturbations: in `Ahead::may` leave out the day, or the room; in
/// `Ahead::find` mark none that is old enough already, or mark one while a
/// pack is being made, and the save point of that pack is marked twice.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_pack_waits_for_its_day_and_for_room() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.days(Some(30)).await;
    let (store, dir) = (&rig.fresh.store, rig.dir.path());
    let bytes = rig.fresh.store.runs_to_pack(&rig.agent).await.unwrap()[0]
        .row
        .file_bytes;
    let vain = Mutex::default();
    let with = |room| Ahead {
        store,
        dir,
        keeper: &rig.admin,
        now: rig.now,
        room,
        vain: &vain,
    };
    with(2 * bytes - 1).turn(&rig.agent).await.unwrap();
    assert_eq!(rig.packs().await, []);
    assert_eq!(rig.admin.marks(), ["a1"]);
    let records = "SELECT count(*) FROM audit WHERE action = 'trace_pack'";
    let records: i64 = sqlx::query_scalar(records)
        .fetch_one(&store.pool)
        .await
        .unwrap();
    assert_eq!(records, 0);
    with(2 * bytes).turn(&rig.agent).await.unwrap();
    assert_eq!(rig.packs().await.len(), 1);
    rig.admin.asked();
    rig.turn(0, 1).await;
    assert_eq!(rig.admin.asked(), ["keep a1"]);
    rig.run(12, Some("a1"), "b2", 40).await;
    assert!(rig.admin.list(&rig.agent).await);
    rig.turn(0, 23).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
    assert_eq!(rig.admin.marks(), ["a1", "b2"]);
    rig.turn(1, 1).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1), sealed("b2", 1)]);
}

/// **The days are read as they stand** (Spec 7.13): where they are made fewer
/// while a mark waits, a pack ends at once at an older save point that stands,
/// and the mark waits on. Where a person turns them off while the agent is
/// asked, no pack begins.
///
/// Perturbations: in `Ahead::old_enough` look at the marked one alone; in
/// `Ahead::begin` go by the days that the turn began with.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_change_of_the_days_counts_at_once() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 20).await;
    rig.run(12, Some("a1"), "b2", 2).await;
    rig.days(Some(100)).await;
    rig.turn(0, 0).await;
    let marked = rig.ahead().await.unwrap();
    assert_eq!(marked.seal, digest("b2"));
    rig.days(Some(10)).await;
    rig.turn(0, 1).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
    let waits = rig.ahead().await.unwrap();
    assert!(waits.waits() && waits.pack_id == marked.pack_id);
    rig.turn(8, 1).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1), sealed("b2", 1)]);

    rig.run(22, Some("b2"), "c3", 0).await;
    rig.admin.is(|it| it.turned_off = true);
    rig.turn(20, 0).await;
    assert_eq!(rig.packs().await.len(), 2);
    assert_eq!(rig.ahead().await, None);
}

/// **An agent that gives no list is asked for one an hour later** (Spec 7.13),
/// not at each turn, and nothing is marked or begun meanwhile.
///
/// Perturbation: in `Ahead::held` take no notice of the ask in vain.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn an_agent_that_gives_no_list_is_asked_an_hour_later() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.days(Some(30)).await;
    rig.admin.is(|it| it.no_list = true);
    rig.turn(0, 0).await;
    rig.turn(0, 0).await;
    assert_eq!(rig.admin.asked(), ["list"]);
    rig.admin.is(|it| it.no_list = false);
    rig.turn(0, 1).await;
    assert_eq!(rig.admin.asked(), ["list", "keep a1"]);
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
}

/// **A pack that was not made is tried again a day after its end**, however long
/// it waited for the agent before.
///
/// Perturbation: in `last_pack` count from its beginning, and the next one
/// begins at once.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_pack_that_was_not_made_is_tried_again_a_day_after_its_end() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.days(Some(30)).await;
    rig.admin.is(|it| it.silent = true);
    for hours in [0, 25] {
        rig.turn(0, hours).await;
    }
    let ended = |packs: Vec<(String, usize, PackState)>| packs.into_iter().map(|p| p.2);
    let not_made = [PackState::NotMade];
    assert!(ended(rig.packs().await).eq(not_made));
    // The day that it waited is over on the drive's clock too.
    sqlx::raw_sql(
        "ALTER TABLE trace.pack DISABLE TRIGGER USER; \
         UPDATE trace.pack SET began_at = began_at - interval '25 hours'; \
         ALTER TABLE trace.pack ENABLE TRIGGER USER;",
    )
    .execute(&rig.fresh.store.pool)
    .await
    .unwrap();
    rig.admin.is(|it| it.silent = false);
    rig.turn(0, 23).await;
    assert!(ended(rig.packs().await).eq(not_made));
    rig.turn(1, 1).await;
    assert_eq!(rig.packs().await[1..], [sealed("a1", 1)]);
}

/// **A trace store that is away takes no mark off** (Spec 7.13): nothing is told
/// of a run then, and once it is back the pack comes as it was to.
///
/// Perturbation: in `run_bytes::loose_length` take a folder that is away for a
/// file that is gone.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_drive_that_is_away_takes_no_mark_off() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 3).await;
    rig.days(Some(30)).await;
    rig.turn(0, 0).await;
    let (here, away) = (
        rig.dir.path().join(rig.agent.as_str()),
        rig.dir.path().join("away"),
    );
    std::fs::rename(&here, &away).unwrap();
    rig.turn(0, 1).await;
    assert!(rig.ahead().await.unwrap().waits());
    assert_eq!(rig.admin.marks(), ["a1"]);
    std::fs::rename(&away, &here).unwrap();
    rig.turn(28, 0).await;
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
}

/// **A mark on a save point that the agent lost is over** (Spec 7.13). The agent
/// is asked for its list once a day while a mark waits. A whole one that is newer
/// than the mark names the save point no more, and a day later another one is
/// marked. A list that was cut says nothing of it.
///
/// Perturbations: in `Ahead::wait` look at no list, or only at the one that is
/// kept; or in `KeptRow::lost` take a cut list for a whole one.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_mark_on_a_save_point_that_the_agent_lost_is_over() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 3).await;
    rig.days(Some(30)).await;
    rig.turn(0, 0).await;
    assert_eq!(rig.admin.asked(), ["list", "keep a1"]);
    rig.admin.is(|it| {
        it.holds.retain(|held| *held != digest("a1"));
        it.marks.clear();
        it.cut = true;
    });
    rig.turn(0, 1).await;
    assert_eq!(rig.admin.asked(), [""; 0]);
    rig.turn(1, 1).await;
    assert_eq!(rig.admin.asked(), ["list"]);
    assert!(rig.ahead().await.unwrap().waits());
    rig.admin.is(|it| it.cut = false);
    rig.turn(2, 2).await;
    assert_eq!(rig.admin.asked(), ["list"]);
    let lost = rig.ahead().await.unwrap();
    let (why, _) = lost.refused.unwrap();
    assert_eq!(why, "the agent no longer has the save point that it kept");
    rig.run(12, None, "b2", 0).await;
    rig.turn(3, 3).await;
    assert_eq!(rig.admin.marks(), ["b2"]);
}

/// **A feed whose own files are gone holds up no other line of the agent's**: a
/// folder that is missing by itself is no drive that is away, and only where the
/// agent's whole folder is missing is nothing told of its runs.
///
/// Perturbation: in `run_bytes::loose_length` ask for the feed's folder.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[test]
fn a_feed_whose_files_are_gone_is_no_drive_that_is_away() {
    let dir = crate::test_dir::tempdir().unwrap();
    let length = || crate::run_bytes::loose_length(dir.path(), "ag-1", (FEED, 2));
    assert!(length().is_err(), "the agent's folder is not there");
    std::fs::create_dir(dir.path().join("ag-1")).unwrap();
    assert_eq!(length().unwrap(), None, "its feed's folder is not there");
    let path = run_file(dir.path(), "ag-1", FEED, 2);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert_eq!(length().unwrap(), None, "its file is not there");
    std::fs::write(path, b"four").unwrap();
    assert_eq!(length().unwrap(), Some(4));
}

/// **A pack whose beginning was committed and its answer lost is gone on with**
/// and sealed, and its record has the one outcome that the pack had.
///
/// Perturbation: in `Ahead::begin` write a failed outcome at any error. The pack
/// can then be neither sealed nor ended.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn a_pack_whose_beginning_lost_its_answer_is_gone_on_with() {
    use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.days(Some(30)).await;
    lose_the_commits_answer("begin pack");
    rig.turn(0, 0).await;
    assert!(the_answer_was_lost());
    assert_eq!(rig.packs().await, [sealed("a1", 1)]);
    let outcomes = "SELECT array_agg(outcome) FROM audit WHERE answers IN \
                    (SELECT record FROM trace.pack)";
    let outcomes = sqlx::query_scalar::<_, Vec<String>>(outcomes);
    let outcomes = outcomes.fetch_one(&rig.fresh.store.pool).await.unwrap();
    assert_eq!(outcomes, ["ok"]);
}

/// **A retired agent is asked nothing of a pack that is gone**, and the row is
/// done with.
///
/// Perturbation: in `Job::unmarks` ask it all the same.
///
/// conforms: web-the-packs-are-looked-after-behind-the-catch
#[tokio::test]
async fn a_retired_agent_is_asked_for_no_mark() {
    let Some(rig) = rig().await else { return };
    rig.run(2, None, "a1", 50).await;
    rig.days(Some(30)).await;
    rig.admin.is(|it| it.silent = true);
    for hours in [0, 25] {
        rig.turn(0, hours).await;
    }
    let store = &rig.fresh.store;
    let pack = || async { store.packs(&rig.agent).await.unwrap().remove(0) };
    assert_eq!(
        (pack().await.state, pack().await.mark_off),
        (PackState::NotMade, None)
    );
    let retired = "UPDATE agent SET admin_state = 'revoked', admin_state_at = now(), \
                   gate_state = 'revoked', gate_state_at = now()";
    sqlx::query(retired).execute(&store.pool).await.unwrap();
    rig.admin.asked();
    rig.turn(0, 26).await;
    assert_eq!(rig.admin.asked(), [""; 0]);
    assert!(pack().await.mark_off.is_some());
}
