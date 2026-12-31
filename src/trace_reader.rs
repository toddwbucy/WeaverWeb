//! **The reader of old traces** (Spec 7.13: "Old traces are read once"). A
//! finished run whose row is unread has its file read line by line, and what
//! its lines say takes the place of what the row said. So has one of which
//! nobody knows whether each line follows the one before it.
//!
//! One task for the server, at its start and once an hour, one file at a
//! time, at low speed: a pause after each step of lines and after each run,
//! so it does not take the disk from the catch. It holds one line in memory and reads through
//! [`RunBytes`], never past the row's `file_bytes`. A file that is missing,
//! short or not readable leaves its run unread for the next pass. It raises
//! no alert, and nothing of a line enters a log line (Spec 6.6).

use std::io::{self, BufRead, BufReader, Read, Take};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::watch;

use crate::packing::Seen;
use crate::run_bytes::{RunBytes, RunReader};
use crate::store::Store;
use crate::store::catch::UnreadRun;
use crate::trace_facts::{Point, RunFacts};

/// How fast the reader reads, and how often it looks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// The bytes of one step, which ends at the line that passes them.
    pub(crate) step: u64,
    /// The pause after each step, and after each run.
    pub(crate) pause: Duration,
    /// How long between passes.
    pub(crate) every: Duration,
    /// Where a test learns that a pause within a run has begun.
    #[cfg(test)]
    pub(crate) paused: Option<&'static tokio::sync::Semaphore>,
}

/// The server's pace: at most 1 MiB each 100 ms, once an hour.
pub(crate) const PACE: Pace = Pace {
    step: 1 << 20,
    pause: Duration::from_millis(100),
    every: Duration::from_secs(3600),
    #[cfg(test)]
    paused: None,
};

/// **The server's task**: a pass at the start and one each hour, until the
/// server stops.
pub(crate) async fn run(
    store: Store,
    dir: PathBuf,
    pace: Pace,
    mut stopping: watch::Receiver<bool>,
) {
    loop {
        pass(&store, &dir, pace, &mut stopping).await;
        if stopped_within(pace.every, &mut stopping).await {
            return;
        }
    }
}

/// Wait `time`, or answer `true` as soon as the server stops. A stop that was
/// already seen counts, so no later wait sleeps past it.
async fn stopped_within(time: Duration, stopping: &mut watch::Receiver<bool>) -> bool {
    tokio::time::timeout(time, stopping.wait_for(|stop| *stop))
        .await
        .is_ok()
}

/// **One pass** over the runs to read, oldest first. A stop ends it, and the
/// run in hand stays unread.
pub(crate) async fn pass(
    store: &Store,
    dir: &std::path::Path,
    pace: Pace,
    stopping: &mut watch::Receiver<bool>,
) {
    let runs = match store.unread_runs().await {
        Ok(runs) => runs,
        Err(e) => {
            tracing::warn!("the traces to read could not be listed: {e:#}");
            return;
        }
    };
    for run in runs {
        if *stopping.borrow() {
            return;
        }
        let bytes = RunBytes::loose(dir, &run.agent_id, &run.feed_id, run.run_n);
        let (facts, points, follows) = match read(bytes, &run, pace, stopping).await {
            Ok(Some(read)) => read,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(
                    "run {} of feed {} stays unread: its file was not read ({:?})",
                    run.run_n,
                    run.feed_id,
                    e.kind()
                );
                continue;
            }
        };
        if let Err(e) = store.keep_read(&run, &facts, &points, follows).await {
            // The error's code alone: its text is not known to be free of
            // what was written.
            let code = e
                .downcast_ref::<sqlx::Error>()
                .and_then(|e| e.as_database_error())
                .and_then(|e| e.code().map(|c| c.into_owned()));
            tracing::warn!(
                "run {} of feed {} stays unread: the store did not take it ({code:?})",
                run.run_n,
                run.feed_id
            );
        }
        // Many short runs one after another are as much reading as a long one.
        if stopped_within(pace.pause, stopping).await {
            return;
        }
    }
}

/// One run being read.
struct Scan {
    reader: BufReader<Take<RunReader>>,
    /// The bytes of the row's length not yet read.
    left: u64,
    line: Vec<u8>,
    run_n: u64,
    last_n: u64,
    facts: RunFacts,
    points: Vec<Point>,
    seen: Seen,
}

impl Scan {
    fn open(bytes: &RunBytes, run: &UnreadRun) -> io::Result<Scan> {
        Ok(Scan {
            reader: BufReader::new(bytes.open()?.take(run.file_bytes)),
            left: run.file_bytes,
            line: Vec::new(),
            run_n: run.run_n,
            last_n: run.last_n,
            facts: RunFacts::default(),
            points: Vec::new(),
            seen: Seen::before(run.run_n, &run.first_prev, run.holes.clone()),
        })
    }

    /// Read lines until `step` bytes are passed; `true` where the row's
    /// length is read. A file that ends before it is short.
    fn step(&mut self, step: u64) -> io::Result<bool> {
        let mut passed = 0;
        while self.left > 0 {
            if passed >= step {
                return Ok(false);
            }
            self.line.clear();
            let read = self.reader.read_until(b'\n', &mut self.line)? as u64;
            if read == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            passed += read;
            self.left = self.left.saturating_sub(read);
            self.seen.take(&self.line);
            self.take();
        }
        Ok(true)
    }

    /// The line in hand, where it is an event of this run's.
    fn take(&mut self) {
        let Ok(line) = serde_json::from_slice::<Value>(&self.line) else {
            return;
        };
        let (Some(n), Some(event)) = (line.get("n").and_then(Value::as_u64), line.get("event"))
        else {
            return;
        };
        if n <= self.run_n || n > self.last_n {
            return;
        }
        let Some(point) = self.facts.line(n, event) else {
            return;
        };
        // One making and one hearing of a digest: the first of each.
        let held = |p: &Point| p.digest == point.digest && p.made.is_some() == point.made.is_some();
        if !self.points.iter().any(held) {
            self.points.push(point);
        }
    }
}

/// The run's whole file, a step at a time on a blocking thread, and whether its
/// lines follow each other; none where the server stops first.
async fn read(
    bytes: RunBytes,
    run: &UnreadRun,
    pace: Pace,
    stopping: &mut watch::Receiver<bool>,
) -> io::Result<Option<(RunFacts, Vec<Point>, bool)>> {
    // A run none of whose lines were kept has no file to open.
    if run.file_bytes == 0 {
        return Ok(Some((RunFacts::default(), Vec::new(), true)));
    }
    let (last_n, last_hash) = (run.last_n, run.last_hash.clone());
    let run = run.clone();
    let mut scan = blocking(move || Scan::open(&bytes, &run)).await?;
    loop {
        let step = pace.step;
        let (next, done) = blocking(move || {
            let done = scan.step(step)?;
            Ok((scan, done))
        })
        .await?;
        scan = next;
        if done {
            let follows = scan.seen.end(last_n, last_hash.as_ref()).is_ok();
            return Ok(Some((scan.facts, scan.points, follows)));
        }
        #[cfg(test)]
        if let Some(paused) = pace.paused {
            paused.add_permits(1);
        }
        if stopped_within(pace.pause, stopping).await {
            return Ok(None);
        }
    }
}

/// `work` on a blocking thread. The join's own error is dropped: it could
/// carry a panic's message, and that message could carry a line's text.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| io::Error::other("the read did not finish"))?
}
