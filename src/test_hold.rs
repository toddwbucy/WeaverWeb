//! **A test's hold** (#258's fourth review): a place in the code under test
//! that counts every arrival and, while the test asks it to, keeps an
//! arrival there until the test lets it go. Arrivals and releases are
//! counted, never a stored wake-up that two signals can merge into one, so
//! a test waits for "the third arrival" and lets go "one" or "all", and no
//! fixed sleep decides the order of what it checks.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// The longest a test waits for an arrival before it fails: a bound on a
/// broken test, never what decides a passing one.
pub const CEILING: Duration = Duration::from_secs(10);

#[derive(Default)]
struct State {
    /// The arrivals still to be kept; `u64::MAX` keeps every one.
    keep: u64,
    /// Every arrival, kept or passed.
    arrived: u64,
    /// The kept arrivals, each holding the ticket of its number.
    kept: u64,
    /// The tickets let go.
    released: u64,
}

/// How long a kept arrival waits to be let go before it fails the test:
/// past every test's ceiling, so a test that fails before it lets a kept
/// arrival go still ends, a runtime's end waiting for its blocking threads.
const KEPT_LIMIT: Duration = Duration::from_secs(60);

pub struct Hold {
    /// The hold's name, in every line it fails a test with.
    name: &'static str,
    state: Mutex<State>,
    changed: Condvar,
    notify: tokio::sync::Notify,
}

impl Hold {
    pub fn new(name: &'static str) -> std::sync::Arc<Hold> {
        std::sync::Arc::new(Hold {
            name,
            state: Mutex::default(),
            changed: Condvar::new(),
            notify: tokio::sync::Notify::new(),
        })
    }

    /// Keep the next `n` arrivals.
    pub fn keep(&self, n: u64) {
        self.state.lock().unwrap().keep = n;
    }

    /// Keep every arrival until `open`.
    pub fn keep_all(&self) {
        self.keep(u64::MAX);
    }

    /// Let one kept arrival go, the earliest still kept. A release given
    /// before its arrival is counted, and the arrival it is for passes
    /// when it comes, never kept for good.
    pub fn release_one(&self) {
        let mut state = self.state.lock().unwrap();
        state.released += 1;
        drop(state);
        self.bump();
    }

    /// Let every kept arrival go and keep no later one.
    pub fn open(&self) {
        let mut state = self.state.lock().unwrap();
        state.keep = 0;
        state.released = state.released.max(state.kept);
        drop(state);
        self.bump();
    }

    /// Every arrival so far.
    pub fn arrived(&self) -> u64 {
        self.state.lock().unwrap().arrived
    }

    /// Wait for the `n`th arrival, failing the test past the ceiling.
    pub async fn arrival(&self, n: u64) {
        let reached = tokio::time::timeout(CEILING, self.until(|s| s.arrived >= n)).await;
        assert!(
            reached.is_ok(),
            "the {} hold: arrival {n} did not come within {CEILING:?}",
            self.name
        );
    }

    /// The code under test's side: count the arrival and, where it is to be
    /// kept, wait until the test lets it go, failing the test past
    /// `KEPT_LIMIT` rather than running on as though let go.
    pub async fn pass(&self) {
        let Some(ticket) = self.arrive() else { return };
        let released = tokio::time::timeout(KEPT_LIMIT, self.until(|s| s.released >= ticket)).await;
        assert!(
            released.is_ok(),
            "the {} hold: arrival {ticket} kept past {KEPT_LIMIT:?}, never let go",
            self.name
        );
    }

    /// As [`Hold::pass`], on a blocking thread.
    pub fn pass_blocking(&self) {
        let Some(ticket) = self.arrive() else { return };
        let state = self.state.lock().unwrap();
        let (_state, waited) = self
            .changed
            .wait_timeout_while(state, KEPT_LIMIT, |s| s.released < ticket)
            .unwrap();
        assert!(
            !waited.timed_out(),
            "the {} hold: arrival {ticket} kept past {KEPT_LIMIT:?}, never let go",
            self.name
        );
    }

    fn arrive(&self) -> Option<u64> {
        let mut state = self.state.lock().unwrap();
        state.arrived += 1;
        let ticket = if state.keep > 0 {
            if state.keep != u64::MAX {
                state.keep -= 1;
            }
            state.kept += 1;
            Some(state.kept)
        } else {
            None
        };
        drop(state);
        self.bump();
        ticket
    }

    fn bump(&self) {
        self.changed.notify_all();
        self.notify.notify_waiters();
    }

    /// Wait until `done` holds, registered for a wake-up before each look,
    /// so no change between the look and the wait is missed.
    async fn until(&self, done: impl Fn(&State) -> bool) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if done(&self.state.lock().unwrap()) {
                return;
            }
            notified.await;
        }
    }
}

/// Wait until `done` holds, looking every 10 ms, failing the test with
/// `what` past the ceiling: for a state the code under test reaches on its
/// own, where the ceiling bounds a broken test and never decides a passing
/// one.
// Its users, the setup pull's tests, build with `passkeys` and `enrollment`.
#[cfg_attr(
    not(all(feature = "passkeys", feature = "enrollment")),
    allow(dead_code)
)]
pub async fn eventually(what: &str, done: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + CEILING;
    while !done() {
        assert!(
            tokio::time::Instant::now() < until,
            "{what}: not within {CEILING:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two arrivals are two, never one stored wake-up, and each kept one is
    /// let go by its own release.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn arrivals_and_releases_are_counted() {
        let hold = Hold::new("test");
        hold.keep(2);
        let (a, b) = (hold.clone(), hold.clone());
        let first = tokio::spawn(async move { a.pass().await });
        let second = tokio::task::spawn_blocking(move || b.pass_blocking());
        hold.arrival(2).await;
        hold.pass().await;
        assert_eq!(hold.arrived(), 3, "the third arrival was not kept");
        hold.release_one();
        hold.release_one();
        first.await.unwrap();
        second.await.unwrap();
    }

    /// A release given before its arrival is counted: the arrival it is
    /// for passes when it comes.
    #[tokio::test]
    async fn a_release_given_early_lets_its_arrival_pass() {
        let hold = Hold::new("test");
        hold.keep(1);
        hold.release_one();
        tokio::time::timeout(CEILING, hold.pass())
            .await
            .expect("the early release let its arrival pass");
        assert_eq!(hold.arrived(), 1);
    }
}
