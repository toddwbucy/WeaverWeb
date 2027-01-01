//! conforms: web-a-bounded-write-is-never-sent-once-its-deadline-has-come
//!
//! **A store write the server bounds is never polled once its deadline has
//! come** (Spec 7.2). tokio's `timeout` and `timeout_at` poll the wrapped
//! future first and read their deadline after it, at every poll and at the
//! timer's own wake among them. A write still waiting when its deadline
//! comes, on the pool for a connection, on a lock or on an earlier
//! statement's answer, is then polled once more at the wake. If its next
//! step is the statement that commits, that statement goes out in that
//! poll, and it commits whether or not its answer is waited for, while the
//! caller takes its timeout branch and reports the write as not made.
//!
//! [`before`] reads the deadline, kept as an instant, at every poll and
//! before the write, as the admission's landing does since #81
//! (`link::listener::bounded_at`, which also reads the connection's close
//! signal). What it leaves open is a statement that goes out before the
//! deadline and is answered after it: it commits while the bound reads as
//! passed, a window of one statement's flight that section 10 holds open.

use std::future::Future;
use std::task::Poll;

use tokio::time::Instant;

/// **The deadline came before the write answered**: the write was dropped
/// where it stood, and no part of it was polled at or past the deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passed;

/// **`write`, bounded by `deadline`, which is read before the write is
/// polled**: at the first poll, so a deadline already past never polls it,
/// and at every poll after, the timer's wake among them, so a write still
/// waiting when the deadline comes is dropped there and not polled again.
/// The timer is polled even where the clock answers first, so a poll that
/// finds the deadline still ahead leaves its wake registered.
pub(crate) async fn before<T>(
    write: impl Future<Output = T>,
    deadline: Instant,
) -> Result<T, Passed> {
    let mut write = std::pin::pin!(write);
    let mut timer = std::pin::pin!(tokio::time::sleep_until(deadline));
    std::future::poll_fn(|cx| {
        if Instant::now() >= deadline || timer.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(Passed));
        }
        write.as_mut().poll(cx).map(Ok)
    })
    .await
}

/// The step that [`until_commit`] bounds, as what runs inside it reads it.
struct Step {
    /// Whether its COMMIT has gone out, set by [`commit_sent`] in the poll
    /// that sends it.
    sent: std::cell::Cell<bool>,
    ends: Instant,
}

tokio::task_local! {
    static STEP: Step;
}

/// What a wait at the store is given past the deadline of the write that
/// waits, so that the deadline is always met first and the write is answered
/// by it, never by the store's own error.
const PAST_THE_DEADLINE: std::time::Duration = std::time::Duration::from_millis(100);

/// **How long the store may wait for a lock for a write that ends at
/// `end`** (#162), as `lock_timeout` takes it. A write dropped at its
/// deadline leaves its statement at the store, and its connection is not
/// given back before that statement answers: with no limit, a retry each
/// time a write was cut took one more connection until none was left.
pub(crate) fn lock_limit_by(end: Instant) -> String {
    let left = end.saturating_duration_since(Instant::now()) + PAST_THE_DEADLINE;
    format!("{}ms", left.as_millis().min(i32::MAX as u128))
}

/// **The limit of the step around this point**, none outside one and none
/// once its COMMIT was sent, since the step then runs to its end.
pub(crate) fn lock_limit() -> Option<String> {
    STEP.try_with(|step| (!step.sent.get()).then(|| lock_limit_by(step.ends)))
        .ok()
        .flatten()
}

/// **The COMMIT of the step [`until_commit`] bounds is going out**, called
/// by `store::commit::commit_with_outcome` just before it sends an act's
/// COMMIT, in the poll that sends it, and by each other commit a bounded step
/// sends. A no-op outside such a step.
///
/// The mark precedes the COMMIT's write, never follows it, so the step is
/// never cut once the COMMIT may have reached the store. sqlx 0.9.0 writes
/// and flushes the COMMIT in the first poll of `tx.commit()`: the act's
/// last statement has answered, so the connection's write buffer is empty
/// and no ReadyForQuery is pending. That poll is the one that sets the mark,
/// entered before the deadline. The write waits only where the socket's
/// write yields, which after a completed round trip comes from tokio's
/// cooperative budget and delays the COMMIT one turn of the scheduler, a
/// residual inside section 10's statement flight (Spec 2.13).
pub(crate) fn commit_sent() {
    let _ = STEP.try_with(|step| step.sent.set(true));
}

/// **`step`, bounded by `deadline` until its COMMIT is sent** (Spec 2.13):
/// the deadline is read before the step is polled, as [`before`] reads it,
/// while the COMMIT has not gone out, so a step still short of its COMMIT
/// at the deadline is dropped there and its transaction never commits.
/// Once [`commit_sent`] has marked the COMMIT sent, the deadline is read no
/// more and the step runs to its end: the COMMIT's answer, the read-back
/// of a lost one, and what the step does after its commit, so a write that
/// may have landed is never answered as not made. A COMMIT whose answer
/// never comes on a connection that never fails holds the step, the one
/// statement's flight that section 10 holds open.
pub(crate) async fn until_commit<T>(
    step: impl Future<Output = T>,
    deadline: Instant,
) -> Result<T, Passed> {
    let bounded = Step {
        sent: std::cell::Cell::new(false),
        ends: deadline,
    };
    STEP.scope(bounded, async move {
        let mut step = std::pin::pin!(step);
        let mut timer = std::pin::pin!(tokio::time::sleep_until(deadline));
        std::future::poll_fn(|cx| {
            if !STEP.with(|step| step.sent.get())
                && (Instant::now() >= deadline || timer.as_mut().poll(cx).is_ready())
            {
                return Poll::Ready(Err(Passed));
            }
            step.as_mut().poll(cx).map(Ok)
        })
        .await
    })
    .await
}

/// **A test's hold on a bounded write**, at the one place its failure
/// shows: just before the statement that commits it.
///
/// - The site records the deadline it bounds its write by ([`hold::bound`]).
/// - The store function, where the hold is armed for its point and a
///   deadline is recorded, waits until that very instant
///   ([`hold::statement`] or [`hold::prepared`] for a write of one
///   statement, [`hold::commit`] for a transaction's commit), and marks the
///   hold as let go.
/// - The hold is marked reached as that wait begins, after any connection
///   is taken and the statement prepared. Each site test asserts it, since
///   a write that stalled before its hold until the deadline would leave no
///   row in either order, and the run would prove nothing.
///
/// The wait and the caller's timer share one instant, so they fire in one
/// tick of the timer and wake one poll. A bound that polls the write first,
/// as tokio's does, finds the wait over and sends the statement in that
/// poll; [`before`] reads the deadline first and drops the write unsent. No
/// sleep races another, so the verdict holds every run.
///
/// A statement of one write that has never run on its connection is
/// prepared first, a round trip of its own, so [`hold::statement`] takes a
/// connection, and [`hold::prepared`] uses the one the write already holds,
/// and each prepares the statement on it before the wait: what goes
/// out at the wake is then the statement itself, in one poll, as a write
/// whose connection and statement were already in hand would send it.
///
/// The hold is thread-local, as the audit's other test levers are: the
/// tests that arm it run on a current-thread runtime, where the listener's
/// tasks and the alerts' worker and drainer run on the test's own thread.
#[cfg(test)]
pub(crate) mod hold {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use tokio::time::Instant;

    /// The bounded writes a test can hold, one per store function.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub(crate) enum Point {
        /// `Store::audit_unsent`, the `failed` outcome of a first whose
        /// frame never left: its transaction's commit.
        Unsent,
        /// `Store::audit_first_as`, a first record: its transaction's
        /// commit.
        FirstRecord,
        /// `Store::audit_outcome`, a verb's outcome: its one statement.
        Outcome,
        /// `Store::audit_refusal`, a refusal's record: its one statement.
        Refusal,
        /// `Store::alert_contact_restored`: its one statement.
        Restored,
        /// `Store::raise_alert`, the worker's raise: its one statement.
        Raise,
        /// `Claimed::done`, an inbox row applied: the claim's commit.
        Apply,
        /// `Store::inbox_failed`, a row's back-off: its one statement.
        InboxFailed,
        /// `Store::admit`, a hello's admission: its transaction's commit.
        Admit,
        /// `commit_with_outcome`, an admin write's step four: its
        /// transaction's commit.
        AdminWrite,
        /// `commit_with_outcome`, an admin write's step four: just after its
        /// COMMIT answered, held past the deadline, as an answer that comes
        /// late or a step slow after its commit would be.
        AdminWriteAnswered,
    }

    /// How far past its deadline [`answered`] holds a step.
    const PAST: std::time::Duration = std::time::Duration::from_millis(250);

    #[derive(Debug, Default)]
    struct Held {
        deadline: Option<Instant>,
        reached: bool,
        let_go: bool,
    }

    thread_local! {
        static HELD: RefCell<HashMap<Point, Held>> = RefCell::new(HashMap::new());
    }

    /// **The hold armed on this thread for one point**, until it drops.
    /// Armed only by the site tests, which drive the listener as the
    /// person-facing tests do and share their log capture, so with them
    /// it needs the `passkeys` feature.
    #[cfg(feature = "passkeys")]
    #[derive(Debug)]
    pub(crate) struct Armed(Point);

    /// How long [`Armed::settled`] waits for a write let go at its deadline
    /// to commit.
    #[cfg(feature = "passkeys")]
    const SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

    #[cfg(feature = "passkeys")]
    impl Armed {
        /// Whether the held write was let go at its deadline: its wait
        /// ended and the statement that commits it went out in that poll.
        pub(crate) fn let_go(&self) -> bool {
            HELD.with(|h| h.borrow().get(&self.0).is_some_and(|held| held.let_go))
        }

        /// Whether the held write has reached its hold: its connection
        /// taken and its statement prepared, it waits there now, or has
        /// waited.
        pub(crate) fn reached(&self) -> bool {
            HELD.with(|h| h.borrow().get(&self.0).is_some_and(|held| held.reached))
        }

        /// **The store's verdict on the held write**: where the hold was let
        /// go at its deadline, its statement went out and commits a moment
        /// later, so `read` is repeated until `landed` holds or `SETTLE`
        /// passes, and the assertion that follows shows the write; where it
        /// was not, nothing is in flight and the first read is final. A
        /// verdict stands only where the write reached its hold: one that
        /// stalled before it until the deadline lands nothing in either
        /// order, so that run fails here.
        pub(crate) async fn settled<T, F, Fut>(&self, read: F, landed: impl Fn(&T) -> bool) -> T
        where
            F: Fn() -> Fut,
            Fut: std::future::Future<Output = T>,
        {
            let until = Instant::now() + SETTLE;
            loop {
                let now = read().await;
                if !self.let_go() || landed(&now) || Instant::now() >= until {
                    assert!(self.reached(), "the write never reached its hold");
                    return now;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
    }

    #[cfg(feature = "passkeys")]
    impl Drop for Armed {
        fn drop(&mut self) {
            HELD.with(|h| h.borrow_mut().remove(&self.0));
        }
    }

    /// Arm the hold for `point` on this thread.
    #[cfg(feature = "passkeys")]
    pub(crate) fn arm(point: Point) -> Armed {
        HELD.with(|h| h.borrow_mut().insert(point, Held::default()));
        Armed(point)
    }

    /// **The site's half**: the deadline it bounds its write by, recorded
    /// where the hold is armed for the point and none is recorded yet.
    pub(crate) fn bound(point: Point, deadline: Instant) {
        HELD.with(|h| {
            if let Some(held) = h.borrow_mut().get_mut(&point)
                && held.deadline.is_none()
            {
                held.deadline = Some(deadline);
            }
        });
    }

    /// The recorded deadline, taken once, so the hold holds one write.
    fn take(point: Point) -> Option<Instant> {
        HELD.with(|h| {
            let mut held = h.borrow_mut();
            let held = held.get_mut(&point)?;
            held.deadline.take()
        })
    }

    /// The wait itself: the hold is reached as it begins, and let go
    /// where it ends.
    async fn until(point: Point, deadline: Instant) {
        HELD.with(|h| {
            if let Some(held) = h.borrow_mut().get_mut(&point) {
                held.reached = true;
            }
        });
        tokio::time::sleep_until(deadline).await;
        HELD.with(|h| {
            if let Some(held) = h.borrow_mut().get_mut(&point) {
                held.let_go = true;
            }
        });
    }

    /// **The store's half, before a transaction's commit**: where the hold
    /// is armed and bound, wait until the deadline.
    pub(crate) async fn commit(point: Point) {
        if let Some(deadline) = take(point) {
            until(point, deadline).await;
        }
    }

    /// **The store's half, after a transaction's COMMIT answered**: where
    /// the hold is armed and bound, wait until a moment past the deadline,
    /// so the bound's wake comes while the step is held after its commit.
    pub(crate) async fn answered(point: Point) {
        if let Some(deadline) = take(point) {
            until(point, deadline + PAST).await;
        }
    }

    /// **The store's half, for a write of one statement**: where the hold
    /// is armed and bound, a connection taken and `sql` prepared on it,
    /// then the wait; the connection the statement is to run on. `None`
    /// where the hold is not armed and bound, and the write runs as it
    /// always does.
    pub(crate) async fn statement(
        point: Point,
        pool: &sqlx::PgPool,
        sql: &'static str,
    ) -> anyhow::Result<Option<sqlx::pool::PoolConnection<sqlx::Postgres>>> {
        let Some(deadline) = take(point) else {
            return Ok(None);
        };
        let mut conn = pool.acquire().await?;
        prepare(&mut conn, sql).await?;
        until(point, deadline).await;
        Ok(Some(conn))
    }

    /// **The store's half, for a write of one statement on a connection it
    /// already holds**: where the hold is armed and bound, `sql` prepared on
    /// it, then the wait.
    pub(crate) async fn prepared(
        point: Point,
        conn: &mut sqlx::PgConnection,
        sql: &'static str,
    ) -> anyhow::Result<()> {
        if let Some(deadline) = take(point) {
            prepare(conn, sql).await?;
            until(point, deadline).await;
        }
        Ok(())
    }

    async fn prepare(conn: &mut sqlx::PgConnection, sql: &'static str) -> anyhow::Result<()> {
        use sqlx::{Executor, SqlSafeStr};
        conn.prepare(sql.into_sql_str()).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// **A write that waits until its deadline and then sends**, as one
    /// waiting on the pool takes its connection at the timer's wake: the
    /// flag is the statement going out, set in the poll where its wait
    /// ends, and the write then waits on its answer forever.
    fn sent_at(deadline: Instant) -> (Arc<AtomicBool>, impl Future<Output = ()>) {
        let sent = Arc::new(AtomicBool::new(false));
        let flag = sent.clone();
        let write = async move {
            tokio::time::sleep_until(deadline).await;
            flag.store(true, Ordering::Relaxed);
            std::future::pending::<()>().await;
        };
        (sent, write)
    }

    /// **tokio's order, held as a fact**: `timeout_at` polls the write
    /// before it reads its deadline, so a write whose wait ends at the
    /// deadline sends at the timer's wake while the bound answers elapsed.
    /// This is the shape the nine sites had (the sweep of 2026-11-12); the
    /// test fails if a tokio upgrade reorders the poll, which would retire
    /// the helper's reason but not its rule.
    #[tokio::test]
    async fn tokios_timeout_sends_a_write_waiting_at_its_deadline() {
        let deadline = Instant::now() + Duration::from_millis(20);
        let (sent, write) = sent_at(deadline);
        let bounded = tokio::time::timeout_at(deadline, write).await;
        assert!(bounded.is_err(), "the bound elapsed");
        assert!(
            sent.load(Ordering::Relaxed),
            "tokio's timeout polled the write at its deadline, and it sent"
        );
    }

    /// **The same write under [`before`] is never sent**: the timer's wake
    /// is a poll at or past the deadline, the deadline is read first, and
    /// the write is dropped unpolled. No sleep races the deadline: the
    /// write's wait and the bound's timer share one instant.
    ///
    /// Perturbation: poll the write before reading the deadline in
    /// [`before`], and the write sends at the wake.
    #[tokio::test]
    async fn a_write_waiting_at_its_deadline_is_never_sent() {
        let deadline = Instant::now() + Duration::from_millis(20);
        let (sent, write) = sent_at(deadline);
        assert_eq!(before(write, deadline).await, Err(Passed));
        assert!(
            !sent.load(Ordering::Relaxed),
            "the write was polled at its deadline, where its statement went out"
        );
    }

    /// **A write handed a deadline already past is never polled**, at the
    /// deadline itself and at one long gone.
    ///
    /// Perturbation: drop the clock and keep the timer alone, and a
    /// deadline at this very instant, which the timer rounds up to its next
    /// tick, lets the write be polled.
    #[tokio::test]
    async fn a_write_handed_a_deadline_already_past_is_never_polled() {
        let now = Instant::now();
        let gone = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        for deadline in [now, gone] {
            let polled = Arc::new(AtomicBool::new(false));
            let seen = polled.clone();
            let write = std::future::poll_fn(move |_| {
                seen.store(true, Ordering::Relaxed);
                Poll::Ready(())
            });
            assert_eq!(before(write, deadline).await, Err(Passed));
            assert!(!polled.load(Ordering::Relaxed));
        }
    }

    /// The bound takes nothing from a write with time left: it is polled
    /// and its answer is the bound's.
    #[tokio::test]
    async fn a_write_with_time_left_is_polled_and_its_answer_taken() {
        let deadline = Instant::now() + Duration::from_secs(60);
        assert_eq!(before(async { 7 }, deadline).await, Ok(7));
    }

    /// **A step whose COMMIT went out before its deadline runs to its end
    /// past it** under [`until_commit`]: the COMMIT marked sent, its answer
    /// comes after the deadline, and the step's answer is the bound's.
    ///
    /// The clock starts paused, so the first poll marks the COMMIT before
    /// any time passes, however late the thread is scheduled.
    ///
    /// Perturbation: read the deadline whether or not the COMMIT was sent,
    /// and the step is dropped at the deadline after its COMMIT went out.
    #[tokio::test(start_paused = true)]
    async fn a_step_whose_commit_went_out_runs_past_its_deadline() {
        let deadline = Instant::now() + Duration::from_millis(20);
        let step = async move {
            commit_sent();
            tokio::time::sleep_until(deadline + Duration::from_millis(30)).await;
            7
        };
        assert_eq!(until_commit(step, deadline).await, Ok(7));
    }

    /// **A step short of its COMMIT at its deadline is never sent** under
    /// [`until_commit`], as under [`before`]: the step's wait ends at the
    /// deadline, the deadline is read first, and the step is dropped there.
    ///
    /// Perturbation: poll the step before reading the deadline, and its
    /// statement goes out at the wake.
    #[tokio::test]
    async fn a_step_short_of_its_commit_at_its_deadline_is_never_sent() {
        let deadline = Instant::now() + Duration::from_millis(20);
        let (sent, write) = sent_at(deadline);
        assert_eq!(until_commit(write, deadline).await, Err(Passed));
        assert!(!sent.load(Ordering::Relaxed));
    }

    /// **A mark outside a bounded step is no mark**: [`commit_sent`] where
    /// no [`until_commit`] scopes it does nothing, and a step bounded later
    /// starts unmarked.
    #[tokio::test]
    async fn a_mark_outside_a_bounded_step_is_no_mark() {
        commit_sent();
        let deadline = Instant::now() + Duration::from_millis(20);
        let (sent, write) = sent_at(deadline);
        assert_eq!(until_commit(write, deadline).await, Err(Passed));
        assert!(!sent.load(Ordering::Relaxed));
    }

    /// **A bounded step's waits at the store end with it** (#162): the limit
    /// is what the step has left and a little more, so that the deadline is
    /// met first; there is none outside a step, and none once the COMMIT was
    /// sent, since the step then runs to its end.
    ///
    /// Perturbation: give the limit whether or not the COMMIT was sent, and
    /// the last is a limit still.
    #[tokio::test(start_paused = true)]
    async fn the_waits_of_a_step_end_with_it_until_its_commit() {
        assert_eq!(lock_limit(), None);
        let deadline = Instant::now() + Duration::from_secs(2);
        let step = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let before = lock_limit();
            commit_sent();
            (before, lock_limit())
        };
        let said = until_commit(step, deadline).await;
        assert_eq!(said, Ok((Some("1600ms".to_owned()), None)));
        assert_eq!(lock_limit(), None);
    }
}
