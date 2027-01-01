//! conforms: web-a-stop-while-a-pack-is-made-loses-no-line
//!
//! **How a pack is made** (Spec 7.13, "The order of the writes"): its row, the
//! mark at the agent, the file beside its place, the file read back against
//! every loose one, its rename, and the one transaction that seals it. A stop
//! after any step leaves what the next [`go_on`] finishes or takes back, and
//! the loose files stand until seven days after the seal ([`free`]).
//!
//! Which runs a pack holds, and when it begins, is [`crate::pack_ahead`]'s. What
//! begins one, goes on with it and looks after those that stand is the server's
//! own work ([`crate::pack_job`]). [`Keeper`] is the ask of admin
//! ([`crate::link::keeping`]).
//!
//! What is read here is a trace's text, which enters no log line, no error and
//! no reason (Spec 6.6).

use std::fs::TryLockError;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::alerting::{Alerts, Failure};
use crate::link::catch::{pack_file, remove_dropped};
use crate::pack::{self, About, Before, Break, Dropped, Feed, Head, Missing, Pack, RunName, Seal};
use crate::pack::{Manifest, Source};
use crate::run_bytes::{RunBytes, loose_digest, removable, remove_loose};
use crate::store::alerts::{AlertKind, Raise};
use crate::store::catch::{BreakRow, Looked, RunRow};
use crate::store::pack::{Deleting, FILE_KEPT, PackRow, PackState, PackedAs, ToPack};
use crate::store::{AgentId, Store};

/// How fast a pack is written and read back.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// The pause after each MiB.
    pub pause: Duration,
    /// Where a test stops the making: after this step.
    #[cfg(test)]
    pub stop_after: Option<u8>,
}

/// The server's own pace, that of the reading of old traces.
pub(crate) const PACE: Pace = Pace {
    pause: Duration::from_millis(100),
    #[cfg(test)]
    stop_after: None,
};

/// What the agent's admin answers to a pack's mark on its seal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    Stands,
    /// It holds no such save point, or refuses: the reason.
    Refused(String),
    /// Nobody answered. The pack waits.
    Away,
}

/// **The ask that keeps a save point at the agent for a pack** (step 2). Asked
/// twice under one pack's number, it answers the same.
pub trait Keeper: Send + Sync {
    fn keep<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, Kept>;

    /// **Whether the agent can be asked for such a mark now**: it is connected,
    /// and its admin takes the ask.
    fn able(&self, _agent: &AgentId) -> bool {
        true
    }

    /// **The agent is asked for its list of save points**, which the store then
    /// holds. Answers whether it came.
    fn list<'a>(&'a self, _agent: &'a AgentId) -> BoxFuture<'a, bool> {
        Box::pin(async { false })
    }

    /// **The mark of a pack that was deleted is taken off** (step 4 of a
    /// deletion). Answers whether it is off, as it is where none stood.
    fn let_go<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, bool>;
}

/// What became of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    Sealed,
    /// Its row says why, and its runs stay loose.
    NotMade(String),
    /// The agent is away, or another try is at its packs: its row stays, and
    /// it is gone on with later.
    Waits,
    /// The server stops: its row stays, and the next start goes on.
    Stopped,
}

/// The error of a [`pack::Step`] that ends the work because the server stops.
#[derive(Debug)]
struct Stops;

impl std::fmt::Display for Stops {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the server stops")
    }
}
impl std::error::Error for Stops {}

fn is_stop(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<Stops>())
}

/// Waits after each MiB, and ends the work where the server stops.
fn step(pace: Pace, stopping: watch::Receiver<bool>) -> impl FnMut(u64) -> io::Result<()> {
    let mut since = 0;
    move |bytes| {
        if *stopping.borrow() {
            return Err(io::Error::other(Stops));
        }
        since += bytes;
        if since >= 1 << 20 {
            since = 0;
            std::thread::sleep(pace.pause);
        }
        Ok(())
    }
}

/// **A loose run read whole, its lines followed** as they pass: each carries
/// the next number and names the SHA-256 of the one before it. Numbers are
/// missing only where a break that the catch kept says so.
struct Followed<R> {
    from: R,
    seen: Arc<Mutex<Seen>>,
}

pub(crate) struct Seen {
    /// The number and the hash of the last whole line.
    last: (u64, String),
    line: Sha256,
    /// What begins the line in hand, as much as holds its number and `prev`.
    head: Vec<u8>,
    begun: bool,
    /// The first line of each hole that a `skipped` or `gone` break names.
    holes: Vec<u64>,
    /// The first line that does not follow the one before it.
    broken: Option<u64>,
}

/// More than `{"n":<20 digits>,"prev":"<64 hex digits>"` takes.
const HEAD: usize = 128;

impl Seen {
    /// Before the run's first line: the line before it, by the run's row.
    /// `holes` are the first lines of those that a break names.
    pub(crate) fn before(first: u64, prev: &str, holes: Vec<u64>) -> Seen {
        Seen {
            last: (first.saturating_sub(1), prev.to_owned()),
            line: Sha256::new(),
            head: Vec::new(),
            begun: false,
            holes,
            broken: None,
        }
    }

    pub(crate) fn take(&mut self, bytes: &[u8]) {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            let (text, whole) = match part.strip_suffix(b"\n") {
                Some(text) => (text, true),
                None => (part, false),
            };
            self.line.update(text);
            let room = HEAD - self.head.len();
            self.head.extend_from_slice(&text[..text.len().min(room)]);
            self.begun = true;
            if whole {
                self.end_line();
            }
        }
    }

    fn end_line(&mut self) {
        let hash = format!("{:x}", std::mem::take(&mut self.line).finalize());
        let next = self.last.0 + 1;
        let (n, prev) = head_of(&self.head).unwrap_or((0, None));
        let follows = match n > next {
            // What a hole's last line was, no line tells.
            true => self.holes.contains(&next),
            false => n == next && prev.as_ref() == Some(&self.last.1),
        };
        if !follows {
            self.broken.get_or_insert(next);
        }
        self.last = (n, hash);
        self.head.clear();
        self.begun = false;
    }

    /// Whether the run ends as the catalog names it, `hash` its last line's
    /// where the catalog knows it, or why not.
    pub(crate) fn end(&mut self, last_n: u64, hash: Option<&String>) -> Result<(), String> {
        if self.begun {
            self.end_line();
        }
        if let Some(n) = self.broken {
            return Err(format!("line {n} does not follow the line before it"));
        }
        if self.last.0 != last_n || hash.is_some_and(|hash| *hash != self.last.1) {
            return Err("its last line is not the one that was kept".to_owned());
        }
        Ok(())
    }
}

/// A line's number and the hash it names, from its beginning.
fn head_of(head: &[u8]) -> Option<(u64, Option<String>)> {
    let text = String::from_utf8_lossy(head);
    let (n, rest) = text.strip_prefix("{\"n\":")?.split_once(',')?;
    let prev = rest.strip_prefix("\"prev\":\"").and_then(|r| r.get(..64));
    Some((n.parse().ok()?, prev.map(str::to_owned)))
}

impl<R: Read> Read for Followed<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let n = self.from.read(into)?;
        self.seen.lock().expect("seen").take(&into[..n]);
        Ok(n)
    }
}

/// The manifest's words of a pack, by the catalog.
fn head(of: &ToPack) -> anyhow::Result<Head> {
    let name = |r: &crate::store::pack::PackRun| RunName {
        feed: r.run.feed_id.clone(),
        run_n: r.run.run_n,
    };
    let no_name = || anyhow::anyhow!("the seal's making is not in the list of save points");
    let made = |r: &crate::store::pack::PackRun| r.run.facts.last_save_point.is_some();
    let breaks = of.runs.iter().flat_map(|r| {
        r.breaks.iter().map(|b| Break {
            feed: r.run.feed_id.clone(),
            run_n: r.run.run_n,
            line: b.n,
            kind: b.kind.to_owned(),
            said: b.said.clone(),
        })
    });
    let dropped = of.dropped.iter().filter_map(|r| {
        let drop = r.dropped.as_ref()?;
        Some(Dropped {
            feed: r.feed_id.clone(),
            run_n: r.run_n,
            by: drop.by.clone(),
            at: drop.at.to_rfc3339(),
        })
    });
    Ok(Head {
        pack: of.row.pack_id.clone(),
        count: u64::from(of.row.count),
        agent: of.row.agent_id.clone(),
        made_at: of.row.began_at.to_rfc3339(),
        made_by: concat!("weaver-web ", env!("CARGO_PKG_VERSION")).to_owned(),
        seal: Seal {
            sha256: of.row.seal.clone(),
            name: of.seal_name.clone().ok_or_else(no_name)?,
            run: of.covers.0.clone(),
            turn: of.covers.1,
        },
        before: of.before_seal.clone().map(|sha256| Before {
            pack: of.row.before.clone(),
            sha256,
        }),
        feeds: of
            .feeds
            .iter()
            .map(|(feed, instance, place)| Feed {
                feed: feed.clone(),
                instance: Some(instance.clone()),
                place: *place,
            })
            .collect(),
        missing: Missing {
            dropped: dropped.collect(),
            without_save_point: of.runs.iter().filter(|r| !made(r)).map(name).collect(),
            breaks: breaks.collect(),
        },
    })
}

fn about(r: &crate::store::pack::PackRun) -> About {
    let ended = match (r.run.facts.unload, &r.reset) {
        (Some(_), _) => "unload".to_owned(),
        (None, Some(reason)) => reason.clone(),
        (None, None) => "not_said".to_owned(),
    };
    About {
        feed: r.run.feed_id.clone(),
        run_n: r.run.run_n,
        trace_run: r.run.run_id.clone(),
        first_line: r.run.run_n,
        last_line: r.run.last_n,
        ended,
        started_from: r.run.facts.from_save_point.clone(),
        save_points: r.save_points.clone(),
    }
}

/// The lock of an agent's packs, freed once its last holder is done.
type Lock = Arc<Locked>;

/// **A locked folder, unlocked as it is let go and not only closed**: the lock
/// is the open file's, and a program begun at that moment holds a copy of that
/// file until it runs, so a close alone would leave the lock standing.
struct Locked(std::fs::File);

impl Drop for Locked {
    fn drop(&mut self) {
        if let Err(e) = self.0.unlock() {
            tracing::error!("the lock of a folder of packs could not be freed: {e}");
        }
    }
}

/// The files of a pack: its place, and the name it is written under.
struct Files {
    place: PathBuf,
    part: PathBuf,
}

impl Files {
    fn of(dir: &Path, agent: &str, pack_id: &str) -> Files {
        let place = pack_file(dir, agent, pack_id);
        let part = place.with_extension("tar.part");
        Files { place, part }
    }

    fn folder(&self) -> &Path {
        self.place.parent().unwrap_or(Path::new("."))
    }

    /// **A file that is not there is gone only where the folder that held it
    /// stands**: with the trace store away, every file would seem gone, and come
    /// back with it. An error where the folder is not there.
    fn there(&self) -> io::Result<()> {
        match self.folder().is_dir() {
            true => Ok(()),
            false => Err(io::Error::new(io::ErrorKind::NotFound, AWAY)),
        }
    }

    /// The packs' folder, its name in the agent's own synced each time, since
    /// a stop may have come between the two.
    fn make_folder(&self) -> io::Result<()> {
        match std::fs::create_dir(self.folder()) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        let agent = self.folder().parent().unwrap_or(Path::new("."));
        std::fs::File::open(agent)?.sync_all()
    }

    /// **One hand at an agent's packs at a time**: the folder's lock, held by
    /// whoever writes or removes a file in it, the thread that does so among
    /// them. None where another holds it.
    fn lock(&self) -> io::Result<Option<Lock>> {
        let folder = std::fs::File::open(self.folder())?;
        match folder.try_lock() {
            Ok(()) => Ok(Some(Arc::new(Locked(folder)))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn sync(&self) -> io::Result<()> {
        std::fs::File::open(self.folder())?.sync_all()
    }

    /// The file the pack is written under goes, and with `place` its own too.
    fn remove_all(&self, place: bool) -> io::Result<()> {
        Files::remove(&self.part)?;
        if place {
            Files::remove(&self.place)?;
        }
        match self.sync() {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn remove(path: &Path) -> io::Result<()> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Why a pack cannot be made as it was begun, or the work's own end.
enum Not {
    /// The pack is not made, for this reason.
    For(String),
    Stopped,
}

impl From<io::Error> for Not {
    fn from(e: io::Error) -> Not {
        match is_stop(&e) {
            true => Not::Stopped,
            false => Not::For(format!("its files could not be written or read: {e}")),
        }
    }
}

/// A loose run's bytes, never past those that its row names.
fn loose_of(dir: &Path, agent: &str, r: &RunRow) -> io::Result<Box<dyn Read + Send>> {
    // A run none of whose lines were kept may have no file.
    if r.file_bytes == 0 {
        return Ok(Box::new(io::empty()));
    }
    let reader = RunBytes::loose(dir, agent, &r.feed_id, r.run_n).open()?;
    Ok(Box::new(reader.take(r.file_bytes)))
}

/// **A run's bytes from a file that is opened at the first read**: a pack may
/// hold more runs than one process may have files open, and they are read one
/// after the other.
struct AtFirst<F>(Result<Box<dyn Read + Send>, Option<F>>);

impl<F: FnOnce() -> io::Result<Box<dyn Read + Send>>> Read for AtFirst<F> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if let Err(open) = &mut self.0 {
            let open = open.take().ok_or(io::ErrorKind::NotFound)?;
            self.0 = Ok(open()?);
        }
        match &mut self.0 {
            Ok(from) => from.read(into),
            Err(_) => Ok(0),
        }
    }
}

/// How many bytes `from` gives, `step` told of each piece, so that a stop ends
/// the read of a large run.
fn length_of(from: &mut dyn Read, step: pack::Step) -> io::Result<u64> {
    let (mut piece, mut length) = (vec![0; 1 << 20], 0);
    loop {
        match from.read(&mut piece) {
            Ok(0) => return Ok(length),
            Ok(n) => {
                length += n as u64;
                step(n as u64)?;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// **Whether a pack's file is needed though the pack is not made**: it stands
/// at its place, and a run of it has no whole file of its own beside it. Where
/// that cannot be told, it is.
fn is_needed(of: &ToPack, dir: &Path, step: pack::Step) -> io::Result<bool> {
    let agent = of.row.agent_id.as_str();
    let place = Files::of(dir, agent, &of.row.pack_id).place;
    if !place.try_exists()? {
        return Ok(false);
    }
    let packed = Pack::open(&place).ok();
    for r in of.runs.iter().filter(|r| r.run.file_bytes > 0) {
        let mut own = loose_of(dir, agent, &r.run)?;
        let held = packed.as_ref();
        let held = held.and_then(|p| p.run(&r.run.feed_id, r.run.run_n).ok()?);
        let same = match held {
            Some(mut held) => pack::compare(&mut held, &mut own, &mut *step),
            // The file holds nothing of this run that could be read.
            None => match length_of(&mut own, &mut *step)? == r.run.file_bytes {
                true => Ok(()),
                false => return Ok(true),
            },
        };
        match same {
            Err(e) if is_stop(&e) => return Err(e),
            Err(_) => return Ok(true),
            Ok(()) => {}
        }
    }
    Ok(false)
}

/// **Steps 3 to 5**, on a blocking thread: the part file written, read back
/// against every loose file, and renamed to its place. Where the renamed file
/// stands already it is compared again. Answers what step 6 writes: the file's
/// SHA-256 and length, and each run as the pack holds it.
fn write(
    of: &ToPack,
    dir: &Path,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
) -> Result<(String, u64, Vec<PackedAs>), Not> {
    let agent = of.row.agent_id.as_str();
    let files = Files::of(dir, agent, &of.row.pack_id);
    let loose = |r: &RunRow| loose_of(dir, agent, r);
    let mut step = step(pace, stopping.clone());
    let standing = files.place.try_exists()?;
    if !standing {
        Files::remove(&files.part)?;
        let head = head(of).map_err(|e| Not::For(e.to_string()))?;
        let mut sources = Vec::new();
        let mut seen = Vec::new();
        for r in &of.runs {
            let hole = |b: &&BreakRow| matches!(b.kind, "skipped" | "gone");
            let holes = r.breaks.iter().filter(hole).map(|b| b.n).collect();
            let follow = Seen::before(r.run.run_n, &r.run.first_prev, holes);
            let follow = Arc::new(Mutex::new(follow));
            seen.push(follow.clone());
            let (dir, agent, run) = (dir.to_owned(), agent.to_owned(), r.run.clone());
            sources.push(Source {
                about: about(r),
                length: r.run.file_bytes,
                bytes: Box::new(Followed {
                    from: AtFirst(Err(Some(move || loose_of(&dir, &agent, &run)))),
                    seen: follow,
                }),
            });
        }
        pack::write(&files.part, head, sources, &mut step)?;
        for (r, seen) in of.runs.iter().zip(&seen) {
            if r.run.file_bytes == 0 {
                continue;
            }
            let mut seen = seen.lock().expect("seen");
            let hash = r.run.end_hash.as_ref().or(r.after.as_ref());
            let ended = seen.end(r.run.last_n, hash);
            ended.map_err(|why| Not::For(format!("run {}: {why}", r.run.run_n)))?;
        }
        after(pace, 3)?;
    }
    let read = if standing { &files.place } else { &files.part };
    let packed = Pack::open(read)?;
    let runs = held(packed.manifest(), of)?;
    let mut as_packed = Vec::new();
    for (r, held) in of.runs.iter().zip(runs) {
        let run = packed.run(&r.run.feed_id, r.run.run_n)?;
        let mut run = run.ok_or_else(|| Not::For("the pack lacks a run".to_owned()))?;
        pack::compare(&mut run, &mut loose(&r.run)?, &mut step)?;
        let last = run.line(r.run.last_n)?;
        as_packed.push(PackedAs {
            feed_id: r.run.feed_id.clone(),
            run_n: r.run.run_n,
            length: run.len(),
            sha256: held.sha256.clone(),
            // A last line that carries no number is known by its end alone.
            last_hash: match (last, &r.run.end_hash) {
                (Some(line), _) => format!("{:x}", Sha256::digest(&line)),
                (None, Some(end)) => end.clone(),
                // No line of it was kept: the last one is the line before it.
                (None, None) if run.is_empty() => r.run.first_prev.clone(),
                (None, None) => {
                    let why = format!("run {}: its last line carries no number", r.run.run_n);
                    return Err(Not::For(why));
                }
            },
        });
    }
    after(pace, 4)?;
    if !standing {
        std::fs::rename(&files.part, &files.place)?;
    }
    files.sync()?;
    after(pace, 5)?;
    let (sha256, bytes) = pack::digest(&files.place, &mut step)?;
    Ok((sha256, bytes, as_packed))
}

/// The pack's runs as its manifest holds them, the ones it was begun for.
fn held<'a>(manifest: &'a Manifest, of: &ToPack) -> Result<&'a [pack::Run], Not> {
    let same = |(run, r): (&pack::Run, &crate::store::pack::PackRun)| {
        run.about.feed == r.run.feed_id && run.about.run_n == r.run.run_n
    };
    let runs = &manifest.runs;
    let whole = manifest.head.pack == of.row.pack_id && runs.len() == of.runs.len();
    match whole && runs.iter().zip(&of.runs).all(same) {
        true => Ok(runs),
        false => Err(Not::For("the file is another pack's".to_owned())),
    }
}

/// Where a test ends the making after step `n`.
fn after(pace: Pace, n: u8) -> Result<(), Not> {
    #[cfg(test)]
    if pace.stop_after == Some(n) {
        return Err(Not::Stopped);
    }
    let _ = (pace, n);
    Ok(())
}

/// **A pack that was begun, made to its end** (Spec 7.13, steps 2 to 6), from
/// wherever an earlier try left it. None where no such pack is being made. It
/// waits too where another try is at this agent's packs.
pub async fn go_on(
    store: &Store,
    dir: &Path,
    pack_id: &str,
    keeper: &dyn Keeper,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
) -> anyhow::Result<Option<Made>> {
    let Some(row) = store.pack(pack_id).await? else {
        return Ok(None);
    };
    if row.state != PackState::Making {
        return Ok(None);
    }
    let agent: AgentId = row
        .agent_id
        .parse()
        .map_err(|_| anyhow::anyhow!("pack {pack_id} names no agent"))?;
    let kept = keeper.keep(&agent, &row.seal, pack_id).await;
    if kept == Kept::Away {
        return Ok(Some(Made::Waits));
    }
    // **The lock first, then what the pack is to hold**, so nothing that
    // another try did before it is missed.
    let files = Files::of(dir, &row.agent_id, pack_id);
    files.make_folder()?;
    let Some(lock) = files.lock()? else {
        return Ok(Some(Made::Waits));
    };
    let Some(of) = store.to_pack(pack_id).await? else {
        let now = store.pack(pack_id).await?;
        return Ok(now.and_then(|row| match row.state {
            PackState::Sealed => Some(Made::Sealed),
            _ => row.why.map(Made::NotMade),
        }));
    };
    let written = match (kept, after(pace, 2)) {
        (Kept::Refused(why), _) => Err(Not::For(why)),
        (_, Err(not)) => Err(not),
        (_, Ok(())) => {
            let (of, dir, stopping) = (of.clone(), dir.to_owned(), stopping.clone());
            let lock = lock.clone();
            // The thread's own error is dropped: it could carry a line.
            tokio::task::spawn_blocking(move || {
                let _held = lock;
                write(&of, &dir, pace, &stopping)
            })
            .await
            .map_err(|_| anyhow::anyhow!("the making of pack {pack_id} did not finish"))?
        }
    };
    let why = match written {
        Err(Not::Stopped) => return Ok(Some(Made::Stopped)),
        Err(Not::For(why)) => why,
        Ok((sha256, bytes, runs)) => {
            if store.seal_pack(pack_id, bytes, &sha256, &runs).await? {
                return Ok(Some(Made::Sealed));
            }
            "a run of it changed or was dropped while it was made".to_owned()
        }
    };
    not_made(store, dir, of, why, pace, stopping, &lock)
        .await
        .map(Some)
}

/// **Every other way out**: the row says why and the files go, but for one at
/// its place that holds what no loose file does ([`is_needed`]). The row says
/// that too. The lock is the caller's, held until the files are gone.
async fn not_made(
    store: &Store,
    dir: &Path,
    of: ToPack,
    why: String,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
    lock: &Lock,
) -> anyhow::Result<Made> {
    let pack_id = of.row.pack_id.clone();
    let files = Files::of(dir, &of.row.agent_id, &pack_id);
    let (dir, stopping, held) = (dir.to_owned(), stopping.clone(), lock.clone());
    let needed = tokio::task::spawn_blocking(move || {
        let _held = held;
        is_needed(&of, &dir, &mut step(pace, stopping))
    });
    let needed = match needed.await {
        Ok(Err(e)) if is_stop(&e) => return Ok(Made::Stopped),
        Ok(Ok(needed)) => needed,
        _ => true,
    };
    // The page finds a kept file by this word, so a long reason is cut and not it.
    let kept = match needed {
        true => format!(". {FILE_KEPT}, since not every run was found the same beside it"),
        false => String::new(),
    };
    let why: String = why.chars().take(1024 - kept.len()).collect();
    let why = why + &kept;
    let remove = || files.remove_all(!needed);
    anyhow::ensure!(
        store.pack_not_made(&pack_id, &why, remove).await?,
        "pack {pack_id} was being made and is not"
    );
    Ok(Made::NotMade(why))
}

/// How long the loose files stay after the seal: as many days as daily dumps
/// are kept (Spec 7.13).
pub const LOOSE_STAY: chrono::TimeDelta = chrono::TimeDelta::days(7);

/// What a look at a sealed pack found, for the server's log and its alerts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Its file is there by its length, or nothing could be read now: another
    /// is at this agent's packs, or the server stops.
    AsBefore,
    /// It was read whole and is the one that was sealed.
    Whole,
    /// Its file was missing and is there again.
    Back,
    /// Its file is not there or is another, and so are its runs.
    Missing,
    /// Its file is not there or is another, and its runs are read from their
    /// loose files.
    LooseAgain,
}

/// **Whether the file is the pack that was sealed**, by all its bytes. One that
/// is not there is not, and neither is one that the drive does not give back.
fn is_sealed(place: &Path, sealed: &(String, u64), step: pack::Step) -> io::Result<bool> {
    match digest_of(place, step) {
        Ok(found) => Ok(found.as_ref() == Some(sealed)),
        Err(e) if is_stop(&e) => Err(e),
        Err(e) => {
            tracing::error!("a pack could not be read: {e}");
            Ok(false)
        }
    }
}

/// The SHA-256 and the length of a file, none where it is not there.
fn digest_of(path: &Path, step: pack::Step) -> io::Result<Option<(String, u64)>> {
    match pack::digest(path, step) {
        Ok(found) => Ok(Some(found)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The lock of the packs' folder where there is one, or `Err` where another
/// holds it.
fn lock_there(files: &Files) -> io::Result<Result<Option<Lock>, ()>> {
    match files.lock() {
        Ok(Some(lock)) => Ok(Ok(Some(lock))),
        Ok(None) => Ok(Err(())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Ok(None)),
        Err(e) => Err(e),
    }
}

/// **A look at one pack** (Spec 7.13): is its file there, at its length? Only
/// where it is not, or was missing, or `whole` is asked, is anything read whole.
pub async fn look(
    store: &Store,
    dir: &Path,
    row: &crate::store::pack::PackRow,
    whole: bool,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
) -> anyhow::Result<Found> {
    let (Some((bytes, sha256)), PackState::Sealed | PackState::Missing) = (&row.file, row.state)
    else {
        return Ok(Found::AsBefore);
    };
    let files = Files::of(dir, &row.agent_id, &row.pack_id);
    let Ok(lock) = lock_there(&files)? else {
        return Ok(Found::AsBefore);
    };
    let place = files.place.clone();
    let length = match std::fs::metadata(&place) {
        Ok(file) => Some(file.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if !whole && length == Some(*bytes) && row.state == PackState::Sealed {
        return Ok(Found::AsBefore);
    }
    let runs = store.packed_as(&row.pack_id).await?;
    let (dir, agent) = (dir.to_owned(), row.agent_id.clone());
    let (whole, stopping) = ((sha256.clone(), *bytes), stopping.clone());
    let held = lock.clone();
    let read = tokio::task::spawn_blocking(move || -> io::Result<(bool, bool)> {
        let _held = held;
        let mut step = step(pace, stopping);
        if length == Some(whole.1) && is_sealed(&place, &whole, &mut step)? {
            return Ok((true, false));
        }
        for run in runs.iter().filter(|run| run.length > 0) {
            let is = loose_digest(&dir, &agent, (&run.feed_id, run.run_n), &mut step)?;
            if is.as_ref() != Some(&(run.sha256.clone(), run.length)) {
                return Ok((false, false));
            }
        }
        Ok((false, !runs.is_empty()))
    });
    let (there, loose) = match read
        .await
        .map_err(|_| anyhow::anyhow!("a look did not finish"))?
    {
        Err(e) if is_stop(&e) => return Ok(Found::AsBefore),
        read => read?,
    };
    if there {
        let news = store.pack_is_there(&row.pack_id, true).await?;
        return Ok(if news { Found::Back } else { Found::Whole });
    }
    let why = "its file was gone or was another, and its runs' own files were there";
    let remove = || files.remove_all(true);
    if loose && store.unpack(&row.pack_id, why, remove).await? {
        return Ok(Found::LooseAgain);
    }
    // A person may have deleted it since `row` was read: it is not missing then.
    if !store.pack_is_there(&row.pack_id, false).await? {
        let now = store.pack(&row.pack_id).await?;
        if now.is_none_or(|now| now.state != PackState::Missing) {
            return Ok(Found::AsBefore);
        }
    }
    Ok(Found::Missing)
}

/// **What step 7 came to.**
#[derive(Debug)]
pub enum Freed {
    /// The loose files are gone.
    Gone,
    /// Nothing was removed: the pack is not the one that was sealed, or
    /// another is at this agent's packs.
    NotSealed,
    /// A loose file can not be removed, which was known before the pack was
    /// read, or was not, and the pack was then read whole and is the one that
    /// was sealed (`read`). What was removed before stays so, the rest stands.
    NotRemoved { read: bool, why: io::Error },
}

/// **Step 7** (Spec 7.13): the pack's whole SHA-256 is checked, then the loose
/// files of its runs are removed, each only where it is as long as the packed
/// copy.
pub async fn free(
    store: &Store,
    dir: &Path,
    row: &crate::store::pack::PackRow,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
) -> anyhow::Result<Freed> {
    let Some((bytes, sha256)) = row.file.clone() else {
        return Ok(Freed::NotSealed);
    };
    let files = Files::of(dir, &row.agent_id, &row.pack_id);
    let Ok(lock) = lock_there(&files)? else {
        return Ok(Freed::NotSealed);
    };
    let runs = store.packed_as(&row.pack_id).await?;
    let (place, held) = (files.place, lock.clone());
    let (dir, agent, stopping) = (dir.to_owned(), row.agent_id.clone(), stopping.clone());
    let done = tokio::task::spawn_blocking(move || -> io::Result<Freed> {
        let _held = held;
        let mut step = step(pace, stopping);
        for run in &runs {
            if let Err(why) = removable(&dir, &agent, (&run.feed_id, run.run_n), run.length) {
                return Ok(Freed::NotRemoved { read: false, why });
            }
        }
        if !is_sealed(&place, &(sha256, bytes), &mut step)? {
            return Ok(Freed::NotSealed);
        }
        for run in &runs {
            let of = (run.feed_id.as_str(), run.run_n);
            if let Err(why) = remove_loose(&dir, &agent, of, run.length) {
                return Ok(Freed::NotRemoved { read: true, why });
            }
        }
        Ok(Freed::Gone)
    });
    let done = done
        .await
        .map_err(|_| anyhow::anyhow!("a removal did not finish"))?;
    match done {
        Err(e) if is_stop(&e) => Ok(Freed::NotSealed),
        Err(e) => Err(e.into()),
        Ok(freed) => {
            match freed {
                Freed::NotSealed => {
                    store.pack_is_there(&row.pack_id, false).await?;
                }
                Freed::Gone => store.loose_files_gone(&row.pack_id).await?,
                Freed::NotRemoved { .. } => {}
            }
            Ok(freed)
        }
    }
}

/// A person's deletion of a pack, the audit's first record of it written.
pub struct Asked {
    pub session_id: i64,
    pub person: String,
    pub agent: AgentId,
    pub pack_id: String,
    /// Whether the person was told that its file is missing.
    pub missing: bool,
    /// The conversations that they were told of, where any was looked at.
    pub told: Option<Looked>,
    pub first: String,
}

/// **A person deletes a pack** (Spec 7.13, steps 1 to 3). Answers what became
/// of step 1, and why its files could not go, where they could not: the next
/// start goes on with that. A deletion that did not begin has a failed outcome,
/// and one of which that is not known has none.
pub async fn delete(
    store: &Store,
    dir: &Path,
    asked: &Asked,
) -> anyhow::Result<(Deleting, Option<String>)> {
    let (pack_id, first) = (&asked.pack_id, &asked.first);
    let mut begun = store.delete_pack(asked).await;
    let unknown = crate::store::commit::outcome_unknown(&begun);
    if unknown && let Ok(Some(row)) = store.pack(pack_id).await {
        let ours = |row: PackRow| row.deletion.is_some_and(|d| d.record == *first);
        if ours(row) {
            begun = Ok(Deleting::Begun);
        }
    }
    if !matches!(begun, Ok(Deleting::Begun)) {
        if !unknown && let Err(e) = store.audit_outcome(first, false).await {
            tracing::error!("the outcome of a pack's deletion could not be written: {e:#}");
        }
        return begun.map(|begun| (begun, None));
    }
    let left = finish_deleting(store, dir, pack_id).await.err();
    if let Some(e) = &left {
        tracing::error!("pack {pack_id} is deleted, and the next start goes on with it: {e:#}");
    }
    Ok((Deleting::Begun, left.map(|e| format!("{e:#}"))))
}

/// **Steps 2 and 3 of a deletion**, by the pack's row alone, so a start goes on
/// where a stop left it: the files go, and then the row says "deleted". It
/// holds no lock of the packs' folder, which a pack in the making may hold for
/// long: whoever else writes or removes a file of this pack asks its row first,
/// and that says "deleting".
async fn finish_deleting(store: &Store, dir: &Path, pack_id: &str) -> anyhow::Result<bool> {
    remove_files(store, dir, pack_id).await?;
    store.pack_deleted(pack_id).await
}

/// Step 2: the pack's file, what stands loose of its runs, and a closed feed's
/// own file where it went with them, only where the packs' folder stands
/// ([`Files::there`]).
pub(crate) async fn remove_files(store: &Store, dir: &Path, pack_id: &str) -> anyhow::Result<()> {
    let Some(of) = store.to_remove(pack_id).await? else {
        return Ok(());
    };
    let dir = dir.to_owned();
    let gone = tokio::task::spawn_blocking(move || {
        let files = Files::of(&dir, &of.agent_id, &of.pack_id);
        files.there()?;
        files.remove_all(true)?;
        remove_dropped(&dir, &of.agent_id, &of.runs, &of.feeds)
    });
    gone.await
        .map_err(|_| anyhow::anyhow!("a removal did not finish"))??;
    Ok(())
}

/// **The length of a pack's file**, none where it is gone. An error where that
/// cannot be said, and so where the packs' folder is not there.
pub(crate) fn stands(dir: &Path, agent: &str, pack_id: &str) -> io::Result<Option<u64>> {
    let files = Files::of(dir, agent, pack_id);
    match std::fs::metadata(&files.place) {
        Ok(file) => Ok(Some(file.len())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => files.there().map(|()| None),
        Err(e) => Err(e),
    }
}

/// The packs' folder is not there.
pub(crate) const AWAY: &str = "the folder that holds this agent's packs is not there now, so its files may still stand where the trace store is";

/// **Step 4 of a deletion**: the agent lets go of the save point that the pack
/// ended at. So it does for a pack that was not made, whose mark may stand where
/// the answer to it was lost. Answers whether it did now.
pub async fn unmark(store: &Store, keeper: &dyn Keeper, row: &PackRow) -> anyhow::Result<bool> {
    if !matches!(row.state, PackState::Deleted | PackState::NotMade) {
        return Ok(false);
    }
    let agent: AgentId = row
        .agent_id
        .parse()
        .map_err(|_| anyhow::anyhow!("pack {} names no agent", row.pack_id))?;
    Ok(keeper.let_go(&agent, &row.seal, &row.pack_id).await
        && store.pack_mark_off(&row.pack_id).await?)
}

/// **The start's check of every pack** (Spec 7.13): a deletion that a stop cut
/// off is gone on with, and each sealed pack's file is looked at. One that is
/// not there, with its runs' own files gone too, raises `pack_missing`. A fault
/// at one pack is a line of the log, and the others are looked at.
pub(crate) async fn at_start(
    store: &Store,
    dir: &Path,
    alerts: &Alerts,
    pace: Pace,
    stopping: &watch::Receiver<bool>,
) {
    let rows = match store.packs_standing().await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("the packs could not be looked at: {e:#}");
            return;
        }
    };
    for row in rows {
        if *stopping.borrow() {
            return;
        }
        let name = format!("{}: pack {} ({})", row.agent_id, row.count, row.pack_id);
        if row.state == PackState::Deleting {
            match finish_deleting(store, dir, &row.pack_id).await {
                Ok(_) => tracing::info!("{name}: the deletion that a stop cut off is done"),
                Err(e) => tracing::error!("{name}: its deletion could not be gone on with: {e:#}"),
            }
            continue;
        }
        say(
            alerts,
            &row,
            look(store, dir, &row, false, pace, stopping).await,
        );
    }
}

/// What a look at a pack found, for the log and as an alert.
pub(crate) fn say(alerts: &Alerts, row: &PackRow, found: anyhow::Result<Found>) {
    let name = format!("{}: pack {} ({})", row.agent_id, row.count, row.pack_id);
    match found {
        Ok(Found::AsBefore | Found::Whole) => {}
        Ok(Found::Back) => tracing::info!("{name}: its file is there again"),
        Ok(Found::LooseAgain) => tracing::warn!(
            "{name}: its file was gone or was another, and its runs are read from their own files"
        ),
        Ok(Found::Missing) => {
            tracing::error!("{name}: its file is not there, is another or cannot be read");
            missing(alerts, row);
        }
        Err(e) => tracing::error!("{name}: it could not be looked at: {e:#}"),
    }
}

/// **`pack_missing`** (Spec 2.14). It has no options: a person puts the file
/// back.
fn missing(alerts: &Alerts, row: &PackRow) {
    let Ok(agent) = row.agent_id.parse() else {
        return;
    };
    alerts.raise(Failure {
        raise: Raise {
            agent,
            kind: AlertKind::PackMissing,
            subject: row.pack_id.clone(),
            summary: format!("Pack {} of old traces is missing", row.count),
            detail: format!(
                "The file of pack {} is not in the trace store, is another file or cannot be read. The conversations in it cannot be read. Put {}.tar back into this agent's folder of packs, and start Weaver Web again. Nothing was deleted.",
                row.count, row.pack_id
            ),
            first: None,
            options: Vec::new(),
            run: None,
            source: "server",
            once: false,
        },
        plane: "admin",
        principal: "server".to_owned(),
        outcome: "failed",
        reason: serde_json::json!({ "pack": row.pack_id }),
        once_granted: false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A lock let go is free, whoever still has the open file**, as a
    /// program begun beside it has for a moment.
    ///
    /// Perturbation: let the lock go by a close alone, and the next hand is
    /// told that another is at the packs.
    #[test]
    fn a_lock_let_go_is_free_while_a_copy_of_its_file_is_open() {
        let dir = crate::test_dir::tempdir().unwrap();
        let files = Files::of(dir.path(), "ag-1", "pk-1");
        std::fs::create_dir_all(files.folder()).unwrap();
        let lock = files.lock().unwrap().expect("the first hand");
        let _copy = lock.0.try_clone().unwrap();
        assert!(files.lock().unwrap().is_none(), "two hands at once");
        drop(lock);
        assert!(files.lock().unwrap().is_some(), "the lock stood");
    }
}
