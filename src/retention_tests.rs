//! **Which runs the next pack holds, and who sets the days** (Spec 7.13):
//! the choice over runs made up here, and the page over a store of the test's
//! own. No name is a real one.

use axum::http::StatusCode;
use chrono::{DateTime, TimeDelta, Utc};

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::link::catch::run_file;
use crate::passkeys_tests::authenticator;
use crate::retention::{Choice, Run, Why, choose, on_its_line};
use crate::store::AgentId;
use crate::store::audit::{Principal, Target};
use crate::store::catch::{Packed, RunDrop, RunRow};
use crate::store::pack::{NewPack, draw_pack_id};
use crate::store::retention::change;
use crate::store::trace_setting::Changed;
use crate::surfaces::retention::named;
use crate::trace_facts::{Replay, ReplayKind, Reset, RunFacts};
use crate::verbs_tests::{Operated, operated, operated_saying, readmitted_admin};

const FEED: &str = "tf-00000000000000c1";

fn now() -> DateTime<Utc> {
    "2026-12-31T12:00:00Z".parse().unwrap()
}

fn ago(days: i64) -> DateTime<Utc> {
    now() - TimeDelta::days(days)
}

/// A finished run that started from `from`, made `makes`, and was unloaded
/// `ended` days ago.
fn run(n: u64, from: Option<&str>, makes: Option<&str>, ended: i64) -> Run {
    let row = RunRow {
        feed_id: FEED.to_owned(),
        run_n: n * 10,
        buffer: None,
        on_full: None,
        started: Some(ago(ended + 1).to_rfc3339()),
        run_id: Some(format!("run-{n}")),
        first_prev: "0".repeat(64),
        last_n: n * 10 + 9,
        end_reason: Some("unloaded".to_owned()),
        end_hash: Some("0".repeat(64)),
        closed: true,
        file_bytes: 100,
        state_lost: None,
        facts: RunFacts {
            load_line: Some(n * 10 + 1),
            from_save_point: from.map(str::to_owned),
            last_save_point: makes.map(|made| (made.to_owned(), n * 10 + 7)),
            unload: Some((n * 10 + 8, ago(ended))),
            ..RunFacts::default()
        },
        dropped: None,
        packed: None,
    };
    Run {
        row,
        place: 1,
        finished: true,
        read: true,
        made: makes.map(str::to_owned).into_iter().collect(),
        broken: false,
        follows: Some(true),
        held: Some(100),
    }
}

/// The same, ended with no `unload`.
fn cut(mut run: Run) -> Run {
    run.row.facts.unload = None;
    run
}

/// The same, its `load` saying that `of` did not end cleanly.
fn after_crash(mut run: Run, of: u64) -> Run {
    run.row.facts.reset = Some(Reset {
        run: format!("run-{of}"),
        reason: "no-clean-unload".to_owned(),
    });
    run
}

fn packed(mut run: Run) -> Run {
    run.row.packed = Some(Packed {
        pack_id: "tp-0000000000000001".to_owned(),
        sha256: "0".repeat(64),
        last_hash: "0".repeat(64),
    });
    run
}

fn dropped(mut run: Run) -> Run {
    run.row.dropped = Some(RunDrop {
        by: "pe-0000000000000001".to_owned(),
        at: now(),
        name: None,
        last_hash: None,
    });
    run
}

/// The next pack's runs by their numbers here, its seal and the pack before.
fn next(choice: &Choice) -> Option<(Vec<u64>, &str, Option<&str>)> {
    let next = choice.next.as_ref()?;
    let runs = next.runs.iter().map(|(_, n)| n / 10).collect();
    Some((runs, &next.seal, next.before.as_deref()))
}

fn left(choice: &Choice) -> Vec<(&str, Why)> {
    let left = choice.left.iter();
    left.map(|(name, why)| (name.as_str(), why.clone()))
        .collect()
}

const TP: Option<&str> = Some("tp-0000000000000001");

/// **A pack goes from seal to seal on one branch** (Spec 7.13): the runs that
/// made no save point go along in their place, a run that is not old enough
/// ends it, and the next pack begins after the seal and names the pack before
/// it.
///
/// Perturbations, each in `src/retention.rs`: in `Tree::before`, pass over a
/// packed run. The second pack then names none before it. In `bars`, take no
/// run for young: the first pack then ends at run 6.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[test]
fn a_pack_goes_from_seal_to_seal() {
    let mut runs = vec![
        run(1, None, Some("s1"), 60),
        run(2, Some("s1"), None, 50),
        cut(run(3, Some("s1"), None, 45)),
        run(4, Some("s1"), Some("s4"), 40),
        run(5, Some("s4"), Some("s5"), 30),
        run(6, Some("s5"), Some("s6"), 29),
        run(7, Some("s6"), None, 0),
    ];
    runs[6].finished = false;
    let first = choose(&runs, 30, now());
    assert_eq!(next(&first), Some((vec![1, 2, 3, 4, 5], "s5", None)));
    assert_eq!((left(&first), first.young, first.open), (vec![], 1, 1));
    let held = first.next.unwrap();
    assert_eq!((held.bytes, held.ends), (500, ago(30)));
    let mut runs: Vec<Run> = runs.into_iter().enumerate().map(pack_first_five).collect();
    assert_eq!(next(&choose(&runs, 30, now())), None);
    assert_eq!(
        next(&choose(&runs, 1, now())),
        Some((vec![6], "s6", TP)),
        "run 7 has not ended"
    );
    runs[6].finished = true;
    let ended = choose(&runs, 1, now() + TimeDelta::days(2));
    assert_eq!(left(&ended), [("run-7", Why::NoSeal)]);
}

fn pack_first_five((i, run): (usize, Run)) -> Run {
    if i < 5 { packed(run) } else { run }
}

/// **Of two branches each is packed to its own last seal, and none waits for
/// ever** (Spec 7.13): the one with the oldest run comes first, to its newest
/// seal. A save point made twice belongs to the last run that made it.
///
/// Perturbations: in `choose`, take the newest seal of all. The branch that
/// was left then waits behind run 5. In `Tree::of`, take the first run that
/// made a save point for the parent: run 2 of the second case is then left out
/// of its pack.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[test]
fn each_branch_is_packed_to_its_own_seal() {
    let mut runs = vec![
        run(1, None, Some("s1"), 60),
        run(2, Some("s1"), Some("s2"), 50),
        run(3, Some("s1"), Some("s3"), 45),
        run(4, Some("s3"), Some("s4"), 40),
        run(5, Some("s4"), Some("s5"), 35),
    ];
    let first = choose(&runs[..4], 30, now());
    assert_eq!(next(&first), Some((vec![1, 3, 4], "s4", None)));
    assert_eq!(left(&first), [("run-2", Why::Later)]);
    for i in [0, 2, 3] {
        runs[i] = packed(runs[i].clone());
    }
    let second = choose(&runs, 30, now());
    assert_eq!(next(&second), Some((vec![2], "s2", TP)));
    assert_eq!(left(&second), [("run-5", Why::Later)]);

    let twice = [
        run(1, None, Some("s1"), 60),
        run(2, Some("s1"), Some("s1"), 50),
        run(3, Some("s1"), Some("s3"), 45),
    ];
    let one = choose(&twice, 30, now());
    assert_eq!(next(&one), Some((vec![1, 2, 3], "s3", None)));
}

/// **A crashed run goes into one pack with the run whose `load` said so**,
/// the failed loads between them too, and into no other (Spec 7.13): also
/// where a run of another branch started from a save point that the crashed one
/// had made.
///
/// Perturbations: in `Tree::find_homes`, look for no `reset`. Runs 2 and 3 then
/// go with run 5. Take the crashed run alone: run 3 does.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[test]
fn a_crashed_run_goes_with_the_run_that_said_so() {
    let mut runs = vec![
        run(1, None, Some("s1"), 60),
        cut(run(2, Some("s1"), Some("mid"), 50)),
        cut(run(3, Some("mid"), None, 49)),
        after_crash(run(4, Some("s1"), Some("s4"), 20), 2),
        run(5, Some("mid"), Some("s5"), 19),
    ];
    // It began long before it ended.
    runs[3].row.started = Some(ago(48).to_rfc3339());
    assert_eq!(
        next(&choose(&runs, 10, now())),
        Some((vec![1, 5], "s5", None))
    );
    let mut then = runs.clone();
    for i in [0, 4] {
        then[i] = packed(then[i].clone());
    }
    assert_eq!(
        next(&choose(&then, 10, now())),
        Some((vec![2, 3, 4], "s4", TP))
    );
    let waits = choose(&runs, 30, now());
    assert_eq!(next(&waits), Some((vec![1], "s1", None)));
    let young = || Why::Young("run-4".to_owned());
    assert_eq!(left(&waits), [("run-2", young()), ("run-3", young())]);
    runs[3].broken = true;
    let waits = choose(&runs, 10, now());
    assert_eq!(next(&waits), Some((vec![1, 5], "s5", None)));
    let behind = || Why::Waits("run-4".to_owned());
    assert_eq!(
        left(&waits),
        [
            ("run-2", behind()),
            ("run-3", behind()),
            ("run-4", Why::Broken)
        ]
    );
    // The run that said so was dropped: the next of the branch takes them.
    runs[3] = dropped(runs[3].clone());
    assert_eq!(
        next(&choose(&runs, 10, now())),
        Some((vec![1, 2, 3, 5], "s5", None))
    );
}

/// **A run that made no save point goes along with the runs around it** (Spec
/// 7.13), a replay among them: with the next seal that comes from the save
/// point it started from, and one whose start no run here made with the next of
/// any. Where a replay and the agent's own next load both say that a run
/// crashed, it goes with the agent's own.
///
/// Perturbations: in `Tree::next_seal`, take the next seal of any. Run 3 then
/// goes with run 4. Take none for a start that no run here made: run 1 of the
/// second case then stays for ever. In `find_homes`, take the first run that
/// said so: runs 3 and 4 of the last case then go with run 6.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[test]
fn a_run_without_a_save_point_goes_with_the_runs_around_it() {
    let runs = [
        run(1, None, Some("s1"), 60),
        run(2, Some("s1"), Some("s2"), 55),
        run(3, Some("s1"), None, 50),
        run(4, None, Some("new"), 45),
        run(5, Some("s2"), Some("s5"), 40),
    ];
    let first = choose(&runs, 30, now());
    assert_eq!(next(&first), Some((vec![1, 2, 3, 5], "s5", None)));
    assert_eq!(left(&first), [("run-4", Why::Later)]);

    let unknown = [
        run(1, Some("never seen"), None, 60),
        run(2, None, Some("s2"), 50),
    ];
    assert_eq!(
        next(&choose(&unknown, 30, now())),
        Some((vec![1, 2], "s2", None))
    );

    // The replay is of the other branch, and stands before the agent's own load.
    let mut replay = after_crash(run(4, Some("z"), None, 48), 3);
    replay.row.facts.replay = Some(Replay {
        kind: ReplayKind::Replay,
        source: None,
    });
    let both = [
        run(1, None, Some("s1"), 60),
        run(2, None, Some("z"), 55),
        cut(run(3, Some("s1"), None, 50)),
        replay,
        after_crash(run(5, Some("s1"), Some("s5"), 45), 3),
        run(6, Some("z"), Some("s6"), 40),
    ];
    let own = choose(&both, 30, now());
    assert_eq!(next(&own), Some((vec![1, 3, 4, 5], "s5", None)));
}

/// **An agent that began anew has left the save point behind**, also while the
/// run that it began has made none. One that went on from it has not.
///
/// Perturbation: in `on_its_line` leave out a run that was loaded with no save
/// point: the page then says nothing of the line that was left.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[test]
fn an_agent_that_began_anew_has_left_its_line() {
    let after = |next: Run| on_its_line(&[run(1, None, Some("s1"), 60), next], "s1");
    assert!(!after(run(2, None, None, 50)));
    assert!(after(run(2, Some("s1"), None, 50)));
    // What it began from is not read yet, so nothing is said.
    let mut unread = run(2, None, None, 50);
    unread.row.facts.load_line = None;
    assert!(after(unread));
}

/// **A run that a rule refuses stops its branch there, and says why** (Spec
/// 7.13): a broken one, a file of another length, one whose breaks were counted
/// together and that has a hole or was not looked at, one whose end nothing says,
/// and one that was not read yet, behind which nothing is known. A dropped
/// run stops nothing and seals nothing.
///
/// Perturbations: in `bars`, set no run as the one that others stand behind.
/// Run 3 is then packed over the unread one. In `Tree::sealer`, take a dropped
/// run too: a pack then ends at it. In `Tree::of`, look at no run that led to
/// the seal: run 4 is then packed past the broken run it came from. In `seals`,
/// ask for no order of the save point and the `unload`: a pack then ends at the
/// late one. In `bars`, ask a file of a run of no bytes: run 2 then stops.
///
/// conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
#[test]
fn a_run_that_cannot_be_packed_stops_its_branch() {
    let whole = || {
        vec![
            run(1, None, Some("s1"), 60),
            run(2, Some("s1"), Some("s2"), 50),
            run(3, Some("s2"), Some("s3"), 40),
        ]
    };
    let stopped = |change: fn(&mut Run), why: Why, after: Why| {
        let mut runs = whole();
        change(&mut runs[1]);
        let choice = choose(&runs, 30, now());
        assert_eq!(next(&choice), Some((vec![1], "s1", None)), "{why:?}");
        assert_eq!(left(&choice), [("run-2", why), ("run-3", after)]);
    };
    let behind = || Why::Waits("run-2".to_owned());
    stopped(|r| r.broken = true, Why::Broken, behind());
    stopped(|r| r.held = Some(99), Why::Length, behind());
    stopped(|r| r.held = None, Why::Length, behind());
    stopped(|r| r.follows = None, Why::Unsure, behind());
    stopped(|r| r.follows = Some(false), Why::Unnamed, behind());
    stopped(|r| r.read = false, Why::NotRead, behind());

    // One of no bytes has no file, and stops nothing.
    let mut runs = whole();
    (runs[1].row.file_bytes, runs[1].held) = (0, None);
    assert!(left(&choose(&runs, 30, now())).is_empty());

    // A crashed run that is refused stops a run that came from it, though it
    // goes into a pack with the run that said so.
    let mut led = vec![
        run(1, None, Some("s1"), 60),
        cut(run(2, Some("s1"), Some("mid"), 55)),
        after_crash(run(3, Some("s1"), Some("s3"), 50), 2),
        run(4, Some("mid"), Some("s4"), 45),
    ];
    led[1].broken = true;
    let choice = choose(&led, 30, now());
    assert_eq!(next(&choice), Some((vec![1], "s1", None)));
    assert_eq!(
        left(&choice),
        [
            ("run-2", Why::Broken),
            ("run-3", behind()),
            ("run-4", behind())
        ]
    );

    // One that has not ended holds back every run after it, of any feed.
    let mut open = whole();
    (open[1].finished, open[2].place) = (false, 2);
    open[2].row.facts.from_save_point = None;
    let choice = choose(&open, 30, now());
    assert_eq!(next(&choice), Some((vec![1], "s1", None)));
    assert_eq!((left(&choice), choice.open), (vec![("run-3", behind())], 1));

    // A save point after the `unload` is no seal.
    let mut late = whole();
    late[2].row.facts.last_save_point = Some(("s3".to_owned(), 39));
    let choice = choose(&late, 30, now());
    assert_eq!(next(&choice), Some((vec![1, 2], "s2", None)));

    // Another branch waits behind an unread run too.
    let mut runs = whole();
    runs[1].read = false;
    runs[2].row.facts.from_save_point = Some("s1".to_owned());
    let choice = choose(&runs, 30, now());
    assert_eq!(next(&choice), Some((vec![1], "s1", None)));

    // The last run ended, and nothing says when.
    let mut runs = whole();
    runs[2] = cut(runs[2].clone());
    let choice = choose(&runs, 30, now());
    assert_eq!(next(&choice), Some((vec![1, 2], "s2", None)));
    assert_eq!(left(&choice), [("run-3", Why::NoEnd)]);

    let mut runs = whole();
    runs[2] = dropped(runs[2].clone());
    assert_eq!(
        next(&choose(&runs, 30, now())),
        Some((vec![1, 2], "s2", None))
    );
    let mut runs = whole();
    runs[1] = dropped(runs[1].clone());
    assert_eq!(
        next(&choose(&runs, 30, now())),
        Some((vec![1, 3], "s3", None))
    );
}

/// **The runs that others wait for are named first** (Spec 7.13), so a list
/// that is cut never hides the cause, and it says how many more there are.
///
/// Perturbation: in `named`, keep the order of the runs. The broken one is then
/// not named.
///
/// conforms: web-the-days-before-a-pack-are-an-operators
#[test]
fn the_runs_that_others_wait_for_are_named_first() {
    let mut left = vec![("run-0".to_owned(), Why::Broken)];
    left.extend((1..=120).map(|n| (format!("run-{n}"), Why::Waits("run-0".to_owned()))));
    let (shown, more) = named(&left);
    let names: Vec<&str> = shown.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!((shown.len(), more), (100, 21));
    assert_eq!(names[..3], ["run-0", "run-120", "run-119"]);
}

/// karl's three runs, old enough for thirty days, the last with no save
/// point, and their files in the server's own trace store.
async fn three_runs(o: &Operated) -> AgentId {
    let pool = &o.rig.store().pool;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, last_body, \
         feed_bytes) VALUES ($1, $2, '00000000000000c1', 1, 31, repeat('a', 64), 'event', 0)",
    )
    .bind(FEED)
    .bind(&o.karl)
    .execute(pool)
    .await
    .unwrap();
    for (n, from, made, days) in [
        (2, None, Some("a1"), 60),
        (12, Some("a1"), Some("b2"), 50),
        (22, Some("b2"), None, 40),
    ] {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, end_reason, \
             end_hash, file_bytes, facts_read, load_line, from_save_point, last_save_point, \
             last_save_point_line, unload_line, unload_at) \
             VALUES ($1, $2, 'run-' || $2, repeat('b', 64), $2 + 9, 'unloaded', repeat('c', 64), \
             1048576, true, $2 + 1, repeat($3, 32), repeat($4, 32), \
             CASE WHEN $4 IS NOT NULL THEN $2 + 5 END, \
             $2 + 8, now() - $5 * interval '1 day')",
        )
        .bind(FEED)
        .bind(n as i64)
        .bind(from)
        .bind(made)
        .bind(days as f64)
        .execute(pool)
        .await
        .unwrap();
        let path = run_file(&o.rig.trace_store(), &o.karl, FEED, n);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; 1_048_576]).unwrap();
    }
    o.karl.parse().unwrap()
}

async fn page(o: &Operated, session: &str, query: &str) -> String {
    let uri = format!("/agents/{}/trace/store{query}", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    page
}

async fn set(o: &Operated, session: &str, fields: &[(&str, &str)]) -> (StatusCode, String) {
    let uri = format!("/agents/{}/trace/retention", o.karl);
    let (status, _, body) = send_as(&o.rig.app, "POST", &uri, Some(form(fields)), session).await;
    (status, body)
}

/// Each record of the change of karl's days: a refusal's reason, an outcome.
async fn records(o: &Operated) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT refusal, outcome FROM audit WHERE action = 'trace_retention' AND target_id = $1 \
         ORDER BY at, audit_id",
    )
    .bind(&o.karl)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **The page says what a time would do before it is set** (Spec 7.13): the
/// next pack's runs, size and last save point, and each run that stays with
/// its reason; a stored file of another length among them. **Where the agent
/// cannot keep a save point the switch is disabled and says so**, and a time
/// posted all the same is refused before any record. What the page names is
/// what the catalog lets a pack begin with.
///
/// Perturbations: in `retention::change`, leave out the look at the agent. The
/// time is then set, and the page says that traces are packed. In `never`, ask
/// nothing of the register: a retired agent's page then offers the switch.
///
/// conforms: web-the-days-before-a-pack-are-an-operators
#[tokio::test]
async fn the_page_says_what_a_time_would_pack() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let agent = three_runs(&o).await;
    let plain = page(&o, &o.bea_session, "").await;
    assert!(plain.contains("Off. No time is set, so every trace stays as it is."));
    assert!(!plain.contains("the next pack holds"), "{plain}");
    let asked = page(&o, &o.bea_session, "?days=30").await;
    for said in [
        "With 30 days, the next pack holds 2 runs, 2.00 MiB before they are compressed.",
        "<td class=\"mono\">run-22</td><td>No later run of its line",
        "This needs a newer agent, or its admin does not grant it.",
        "<button type=\"submit\" disabled>Pack traces older than 30 days</button>",
    ] {
        assert!(asked.contains(said), "{said}: {asked}");
    }
    let some = page(&o, &o.bea_session, "?days=55").await;
    assert!(
        some.contains("the next pack holds 1 run, 1.00 MiB"),
        "{some}"
    );
    assert!(some.contains("2 runs are not old enough."), "{some}");
    // An agent that keeps no save point for a pack is not said to be asked.
    let more = page(&o, &o.bea_session, "?days=100").await;
    assert!(!more.contains("is asked to keep it"), "{more}");
    sqlx::query(
        "UPDATE agent SET gate_state = 'revoked', admin_state = 'revoked' WHERE agent_id = $1",
    )
    .bind(&o.karl)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let retired = page(&o, &o.bea_session, "?days=30").await;
    assert!(retired.contains("This agent is retired: nothing more is packed."));
    assert!(retired.contains("<button type=\"submit\" disabled>Pack traces older"));
    sqlx::query("UPDATE agent SET gate_state = 'live', admin_state = 'live' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    for wrong in ["0", "x", "1.5", "36501", ""] {
        let page = page(&o, &o.bea_session, &format!("?days={wrong}")).await;
        assert!(page.contains("Write a number of whole days"), "{wrong}");
        assert!(!page.contains("the next pack holds"), "{wrong}");
    }
    let (status, body) = set(&o, &o.bea_session, &[("version", "0"), ("days", "30")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("needs a newer agent"), "{body}");
    assert_eq!(records(&o).await, vec![]);
    assert_eq!(o.rig.store().retention(&agent).await.unwrap(), None);

    // What the page names can be begun.
    let store = o.rig.store();
    let mut runs = store.runs_to_pack(&agent).await.unwrap();
    runs.iter_mut().for_each(|run| run.held = Some(1_048_576));
    let next = choose(&runs, 30, Utc::now()).next.unwrap();
    let record = store.audit_first(Principal::Server, Target::Agent(&o.karl), "trace_pack");
    let (record, pack_id) = (record.await.unwrap(), draw_pack_id());
    let new = NewPack {
        pack_id: &pack_id,
        agent: &agent,
        seal: &next.seal,
        before: None,
        runs: &next.runs,
        record: &record,
        set_record: None,
    };
    assert_eq!(next.seal, "b2".repeat(32));
    assert_eq!(store.begin_pack(&new).await.unwrap(), Ok(1));

    // Breaks from line 5 to line 25, of which one alone was kept by itself.
    sqlx::query(
        "INSERT INTO trace.break (feed_id, n, kind, said) VALUES ($1, 5, 'skipped', \
         'breaks not kept each by itself: 40, from line 5 to line 25: 1024 breaks of this agent \
         already waited for the trace store')",
    )
    .bind(FEED)
    .execute(&store.pool)
    .await
    .unwrap();
    let unsure = page(&o, &o.bea_session, "?days=30").await;
    assert!(unsure.contains("With 30 days, nothing can be packed now."));
    assert!(
        unsure.contains("Some of its lines may be missing"),
        "{unsure}"
    );
    sqlx::query("UPDATE trace.run SET follows = run_n <> 2")
        .execute(&store.pool)
        .await
        .unwrap();
    let never = page(&o, &o.bea_session, "?days=30").await;
    for said in [
        "no note says where. That can be where there were too many gaps to note each one. It can never be packed. Drop the run, or leave it",
        "It waits for run-2, which cannot be packed now.",
    ] {
        assert!(never.contains(said), "{said}: {never}");
    }

    let short = run_file(&o.rig.trace_store(), &o.karl, FEED, 2);
    std::fs::write(short, b"x").unwrap();
    let broken = page(&o, &o.bea_session, "?days=30").await;
    assert!(broken.contains("With 30 days, nothing can be packed now."));
    assert!(broken.contains("does not have the length"), "{broken}");
}

/// **The page says which save point the next pack ends at and when it is made**
/// (Spec 7.13), before the days are set and once its mark is put: whether the
/// agent answered, that a line was left, that another pack comes first, that the
/// agent refused, and that a mark goes where the days are off or its run is
/// dropped. A pack that was not made says why.
///
/// Perturbations: in `retention::ahead_said` say of a mark that has no answer
/// that the agent keeps it, say nothing of one that is to go, call it the next
/// pack's where another comes first, or say a refusal where the days are off; and
/// in `Pane::of` choose among save points that the agent no longer has, or take
/// one that is newer than its list for gone.
///
/// conforms: web-the-seal-of-the-next-pack-is-marked-ahead
#[tokio::test]
async fn the_page_says_which_save_point_is_marked_ahead() {
    let states = [crate::link::frames::capability::KEEP];
    let Some(o) = operated_saying(&["show", "keep-save-points"], &states).await else {
        return;
    };
    let agent = three_runs(&o).await;
    let store = o.rig.store();
    let holds = async |points: &[&str]| {
        let line = |(i, of): (usize, &&str)| {
            serde_json::json!({
                "name": format!("{:04}.save-point", i + 1), "sha256": of.repeat(32),
                "ordinal": i + 1, "taken": "2026-12-01T10:00:00Z", "how": "published",
                "prompt": null, "loadable": true, "marks": [],
            })
        };
        let lines: Vec<_> = points.iter().enumerate().map(line).collect();
        let listed = serde_json::json!({"kind": "save_points", "keep": 10, "lines": lines});
        let listed = crate::link::prompt_box::SavePoints::of(&listed).unwrap();
        let said = crate::link::keeping::Said::Listed(listed);
        store.points_said(&agent, &said).await.unwrap();
    };
    let day = async |days: i64| -> String {
        let at = "SELECT to_char(unload_at + $1 * interval '1 day', 'YYYY-MM-DD') \
                  FROM trace.run WHERE run_n = 12";
        let at = sqlx::query_scalar(at).bind(days as f64);
        at.fetch_one(&store.pool).await.unwrap()
    };
    // The agent lost the second one, so a pack of old runs ends at the first.
    holds(&["a1"]).await;
    let asked = page(&o, &o.bea_session, "?days=30").await;
    for said in [
        "the next pack holds 1 run, 1.00 MiB",
        "<td class=\"mono\">run-12</td><td>The agent no longer has the save point that its pack would end at.",
    ] {
        assert!(asked.contains(said), "{said}: {asked}");
    }
    // The second one is newer than the list, so it is not known to be gone.
    let sql = async |sql: &'static str| {
        sqlx::query(sql).execute(&store.pool).await.unwrap();
    };
    sql("UPDATE trace.kept_points SET listed_at = now() - interval '55 days'").await;
    let asked = page(&o, &o.bea_session, "?days=30").await;
    assert!(asked.contains("the next pack holds 2 runs"), "{asked}");
    holds(&["b2"]).await;
    let asked = page(&o, &o.bea_session, "?days=100").await;
    let newest = format!("a pack can end at is the one of {}", day(0).await);
    let made = format!("the next pack is made on {}", day(100).await);
    for said in ["nothing can be packed now", &newest, &made] {
        assert!(asked.contains(said), "{said}: {asked}");
    }

    let days = async |days: Option<i32>| {
        sqlx::query(
            "INSERT INTO trace.retention (agent_id, days, version, set_by, set_record) \
             SELECT $1, $2, 1, person_id, 'au-00000000000000a1' FROM person LIMIT 1 \
             ON CONFLICT (agent_id) DO UPDATE SET days = $2",
        )
        .bind(&o.karl)
        .bind(days)
        .execute(&store.pool)
        .await
        .unwrap();
    };
    days(Some(100)).await;
    let number = "tp-00000000000000aa";
    let seal = "b2".repeat(32);
    let marked = store.begin_mark_ahead(number, &agent, &seal, Utc::now());
    marked.await.unwrap();
    let ends = format!("The next pack ends at the save point of {}", day(0).await);
    let made = format!("is made on {}", day(100).await);
    let waits = page(&o, &o.bea_session, "").await;
    for said in [&*ends, &made, "and has not answered yet."] {
        assert!(waits.contains(said), "{said}: {waits}");
    }
    assert!(!waits.contains("The agent keeps it until then"), "{waits}");
    // Its time has come already with fewer days, and no day that is over is named.
    let whole = page(&o, &o.bea_session, "?days=30").await;
    let once = "for the next pack, and has not answered yet. The pack is made once it has.";
    assert!(whole.contains(once), "{whole}");
    assert!(!whole.contains(" pack ends at the save point"), "{whole}");
    store.mark_ahead_stands(number).await.unwrap();
    let stands = page(&o, &o.bea_session, "").await;
    assert!(
        stands.contains("The agent keeps it until then."),
        "{stands}"
    );
    // With fewer days an older one that stands is old enough first.
    holds(&["a1", "b2"]).await;
    let fewer = page(&o, &o.bea_session, "?days=55").await;
    let later = format!("A later pack ends at the save point of {}", day(0).await);
    for said in ["the next pack holds 1 run,", &later] {
        assert!(fewer.contains(said), "{said}: {fewer}");
    }
    let whole = page(&o, &o.bea_session, "?days=30").await;
    assert!(!whole.contains(" pack ends at the save point"), "{whole}");
    let due = "for the next pack, whose time has come.";
    assert!(whole.contains(due), "{whole}");
    let left = "The agent did not go on from that save point";
    assert!(!stands.contains(left), "{stands}");
    // It began anew, and that run has made no save point.
    sql("UPDATE trace.run SET from_save_point = NULL WHERE run_n = 22").await;
    let anew = page(&o, &o.bea_session, "").await;
    assert!(anew.contains(left), "{anew}");
    sql("UPDATE trace.run SET from_save_point = repeat('a1', 32) WHERE run_n = 22").await;
    let back = page(&o, &o.bea_session, "").await;
    assert!(back.contains(left), "{back}");

    days(None).await;
    let off = page(&o, &o.bea_session, "").await;
    let goes = "for a pack that is not made now. Weaver Web asks it to let go of that";
    assert!(off.contains(goes), "{off}");
    store.mark_ahead_over(number).await.unwrap();
    store.mark_ahead_off(number).await.unwrap();
    assert!(!page(&o, &o.bea_session, "").await.contains(goes));

    days(Some(100)).await;
    let number = "tp-00000000000000bb";
    let seal = "b2".repeat(32);
    let marked = store.begin_mark_ahead(number, &agent, &seal, Utc::now());
    marked.await.unwrap();
    let why = "the agent holds 100 marks already";
    store
        .mark_ahead_refused(number, why, Utc::now())
        .await
        .unwrap();
    let refused = page(&o, &o.bea_session, "").await;
    let said = format!(
        "No save point is kept for the next pack: {why}. Weaver Web tries again a day after"
    );
    assert!(refused.contains(&said), "{refused}");
    days(None).await;
    let off = page(&o, &o.bea_session, "").await;
    assert!(!off.contains(why) && off.contains(goes), "{off}");
    // A day that is over says nothing of the refusal, and the mark still goes.
    days(Some(100)).await;
    sql(
        "UPDATE trace.mark_ahead SET refused_at = now() - interval '25 hours' WHERE off_at IS NULL",
    )
    .await;
    let over = page(&o, &o.bea_session, "").await;
    assert!(!over.contains(why) && over.contains(goes), "{over}");

    // The run of a mark that waits is dropped, and a pack was not made.
    days(Some(100)).await;
    store.mark_ahead_off(number).await.unwrap();
    let number = "tp-00000000000000cc";
    let seal = "b2".repeat(32);
    let marked = store.begin_mark_ahead(number, &agent, &seal, Utc::now());
    marked.await.unwrap();
    sql(
        "UPDATE trace.run SET dropped_at = now(), dropped_record = 'au-00000000000000a2', \
         dropped_by = (SELECT person_id FROM person LIMIT 1) WHERE run_n = 12",
    )
    .await;
    sql(
        "INSERT INTO trace.pack (pack_id, agent_id, count, state, seal, record, why) \
         SELECT 'tp-00000000000000dd', agent_id, 1, 'not_made', repeat('b2', 32), \
         'au-00000000000000a3', 'its file is damaged' FROM trace.feed",
    )
    .await;
    let dropped = page(&o, &o.bea_session, "").await;
    for said in [goes, "was not made: its file is damaged. Its traces stay"] {
        assert!(dropped.contains(said), "{said}: {dropped}");
    }
    // One that was sealed first, and a trace store that is away.
    sql(
        "INSERT INTO trace.pack (pack_id, agent_id, count, state, seal, record, why, bytes, \
         sha256, sealed_at, began_at) \
         SELECT 'tp-00000000000000ee', agent_id, 1, 'not_made', repeat('b2', 32), \
         'au-00000000000000a4', 'its file was gone', 9, repeat('c3', 32), now(), \
         now() + interval '1 second' FROM trace.feed",
    )
    .await;
    let apart = page(&o, &o.bea_session, "").await;
    let said = "was taken apart again: its file was gone. Its traces stand in files of their own.";
    assert!(
        apart.contains(said) && !apart.contains("was not made"),
        "{apart}"
    );
    // Of runs of no bytes no file is asked for, and the drive's room still is.
    sql("UPDATE trace.run SET file_bytes = 0").await;
    let (store_at, gone) = (
        o.rig.trace_store(),
        o.rig.trace_store().with_extension("gone"),
    );
    std::fs::rename(&store_at, &gone).unwrap();
    let roomless = page(&o, &o.bea_session, "?days=30").await;
    std::fs::rename(&gone, &store_at).unwrap();
    assert!(roomless.contains("cannot be read now"), "{roomless}");
    assert!(!roomless.contains("the next pack holds"), "{roomless}");
    sql("UPDATE trace.run SET file_bytes = 1048576").await;
    let folder = o.rig.trace_store().join(agent.as_str());
    let away = o.rig.trace_store().join("away");
    std::fs::rename(&folder, &away).unwrap();
    let unread = page(&o, &o.bea_session, "").await;
    std::fs::rename(&away, &folder).unwrap();
    assert!(unread.contains("cannot be read now"), "{unread}");
    for lacks in [goes, "nothing can be packed now", "Drop the run"] {
        assert!(!unread.contains(lacks), "{lacks}: {unread}");
    }
}

/// **The time is an `operator` holder's, in the admin writes' order** (Spec
/// 7.13, 2.13): a form out of its shape 400 with no record; no grant as an
/// unknown agent and an observer 403, one refusal record each; a time moved
/// since it was read 409. Off is taken whatever the agent can do, and the
/// row stays with who set it.
///
/// Perturbations: in `store::retention::change`, write whatever the version
/// is. The second change of version 0 then lands. Make a row for a version that
/// is not 0: the first change of version 1 then lands. In `retention::change`,
/// look at the agent for off too: a time that is set can then not be ended. In
/// `store::retention::change`, do not ask again whether the person operates the
/// agent: a grant that ended since the page's own check then still writes.
///
/// conforms: web-the-days-before-a-pack-are-an-operators
#[tokio::test]
async fn the_days_are_an_operators() {
    let states = [crate::link::frames::capability::KEEP];
    let Some(mut o) = operated_saying(&["show", "keep-save-points"], &states).await else {
        return;
    };
    let agent = three_runs(&o).await;
    let s = o.rig.store();
    for fields in [
        &[("version", "x"), ("days", "30")][..],
        &[("version", "0"), ("days", "0")],
        &[("version", "0"), ("days", "")],
    ] {
        let (status, body) = set(&o, &o.bea_session, fields).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (_, dan) = signed_in(&o.rig.app, s, &mut authenticator(), "dan").await;
    let (cal, cals) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    let granted = host::grant_add(s, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok);
    let thirty = [("version", "0"), ("days", "30")];
    assert_eq!(set(&o, &dan, &thirty).await.0, StatusCode::NOT_FOUND);
    assert_eq!(set(&o, &cals, &thirty).await.0, StatusCode::FORBIDDEN);
    let seen = page(&o, &cals, "?days=30").await;
    assert!(seen.contains("the next pack holds 2 runs"), "{seen}");
    assert!(!seen.contains("/trace/retention"), "{seen}");
    let refused = |why: &str| (Some(why.to_owned()), None);
    let mut kept = vec![
        refused("no grant on the agent"),
        refused("only a person holding operator on the agent sets when its traces are packed"),
    ];
    assert_eq!(records(&o).await, kept);

    let offered = page(&o, &o.bea_session, "?days=30").await;
    let button = "<button type=\"submit\">Pack traces older than 30 days</button>";
    assert!(offered.contains(button), "{offered}");
    // A version that no row ever had was not read here.
    let (status, body) = set(&o, &o.bea_session, &[("version", "1"), ("days", "30")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(s.retention(&agent).await.unwrap().is_none());
    let (status, body) = set(&o, &o.bea_session, &thirty).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = s.retention(&agent).await.unwrap().unwrap();
    assert_eq!((row.days, row.version, &*row.by), (Some(30), 1, "bea"));
    let on = page(&o, &o.bea_session, "").await;
    assert!(on.contains("Traces older than 30 days are packed. Set by bea at "));
    assert!(on.contains("the next pack holds 2 runs"), "{on}");
    let (status, body) = set(&o, &o.bea_session, &[("version", "0"), ("days", "1")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let ended = |how: &str| (None, Some(how.to_owned()));
    for how in ["failed", "ok", "failed"] {
        kept.extend([(None, None), ended(how)]);
    }
    assert_eq!(records(&o).await, kept);

    // The grant is asked for again beside the write.
    let session: i64 =
        sqlx::query_scalar("SELECT max(session_id) FROM session WHERE person_id = $1")
            .bind(&cal)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    let ask = s.audit_first(Principal::Server, Target::Agent(&o.karl), "a try");
    let ask = ask.await.unwrap();
    let gone = change(s, session, &cal, &agent, None, 1, &ask)
        .await
        .unwrap();
    assert!(matches!(gone, Changed::AuthorityGone));

    // A time that is set and cannot act says so.
    o.admin_con.shut().await;
    o.admin_con = readmitted_admin(&o.admin_config, &["show"]).await;
    let idle = page(&o, &o.bea_session, "").await;
    assert!(idle.contains("Set to 30 days by bea at "), "{idle}");
    assert!(!idle.contains("are packed. Set by"), "{idle}");
    let (status, body) = set(&o, &o.bea_session, &[("version", "1")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = s.retention(&agent).await.unwrap().unwrap();
    assert_eq!((row.days, row.version), (None, 2));
    let off = page(&o, &o.bea_session, "").await;
    assert!(off.contains("Off. Every trace stays as it is. Set by bea at "));

    for sql in [
        "DELETE FROM trace.retention",
        "UPDATE trace.retention SET days = 0",
    ] {
        assert!(sqlx::query(sql).execute(&s.pool).await.is_err(), "{sql}");
    }
}
