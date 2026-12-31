//! conforms: web-the-analysis-program-is-started-within-its-bounds
//!
//! **The analysis program** (Spec 7.14; `weaver-analysis-web-contract`
//! sections 2.8 and 7): `weaver-analysis`, a program of the WeaverAnalysis
//! repository that stands beside this server's own. It holds every rule
//! about a conversation, a mark and a plan, and this server holds none of
//! them: it starts the program once for each ask, reads what it answers, and
//! draws it.
//!
//! **What a start is.** The path is fixed, and nothing that a request
//! carries names it. The arguments are a list, never a line that a shell
//! reads. The environment is empty, the working directory is the root, and
//! the program is ended where it passes [`WITHIN`] or answers more than
//! [`MOST`]. A person's own words go to its standard input and never into
//! an argument, which other accounts of the machine could read.
//!
//! **A run's trace is handed over as a pipe** ([`Record`]): its bytes up to
//! the last that the catch committed, read through [`crate::run_bytes`], so
//! the program meets no line half written and no page learns where a run
//! lies.
//!
//! **Every string of an answer is data**: a person typed it, or the model
//! wrote it. None of it enters a log line of this server's.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::pipe;
use tokio::process::{Child, Command};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::deadline;
use crate::run_bytes::{RunBytes, RunReader};

/// The program's file, beside this server's own.
pub const PROGRAM: &str = "weaver-analysis";
/// **How long one ask may take**, from the program's start.
pub const WITHIN: Duration = Duration::from_secs(30);
/// **How long an ask waits for a place** before its program is started.
pub const WAITS: Duration = Duration::from_secs(10);
/// **The most one answer may hold.**
pub const MOST: usize = 64 * 1024 * 1024;
/// What is read of the program's standard error; the rest is read and let go.
const MOST_SAID: usize = 64 * 1024;
/// **The programs that run at once**, each with its place until its answer
/// is read. An answer that a page holds after that is the page's to bound.
const AT_ONCE: usize = 2;
/// How long a pipe's writer waits before it looks again whether the program
/// has opened it.
const LOOKS: Duration = Duration::from_millis(2);

/// **Where the program stands and what it is held to.** Cheap to clone: the
/// clones share one count of the programs that run.
#[derive(Debug, Clone)]
pub struct Program {
    path: PathBuf,
    within: Duration,
    waits: Duration,
    most: usize,
    places: Arc<Semaphore>,
}

/// **One run's trace, as the program is given it**: its bytes, and how many
/// of them the catch committed, by its row.
pub(crate) struct Record {
    pub(crate) bytes: RunBytes,
    pub(crate) committed: u64,
}

impl Record {
    /// Held open, so that a drop meanwhile takes nothing from it. One that
    /// holds less than its row says is refused.
    fn open(&self) -> io::Result<Handed> {
        let run = self.bytes.open()?;
        if run.len()? < self.committed {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Handed {
            run,
            committed: self.committed,
        })
    }
}

/// A [`Record`] held open.
struct Handed {
    run: RunReader,
    committed: u64,
}

/// **The pipes of one ask**, by name in a folder of its own that no other
/// account can enter. Dropped, the folder goes.
struct Pipes {
    folder: PathBuf,
    paths: Vec<PathBuf>,
}

impl Pipes {
    fn make(count: usize) -> io::Result<Pipes> {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
        let name = format!("weaver-web-{:016x}", u64::from_be_bytes(bytes));
        let folder = std::env::temp_dir().join(name);
        // A name that stands already, a link among them, is an error.
        std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        let mut pipes = Pipes {
            folder,
            paths: Vec::with_capacity(count),
        };
        for n in 0..count {
            let path = pipes.folder.join(format!("run-{n}"));
            let mode = rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR;
            rustix::fs::mkfifoat(rustix::fs::CWD, &path, mode)?;
            pipes.paths.push(path);
        }
        Ok(pipes)
    }
}

impl Drop for Pipes {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.folder) {
            tracing::warn!("the pipes of an ask were not removed: {}", e.kind());
        }
    }
}

/// **One record written into its pipe**, from when the program opens it. A
/// program that ends without reading it all says why in its answer. A record
/// that fails on its way sets `cut` **before the pipe closes**, so an answer
/// about a part of a record is never taken for one about the whole.
async fn feed(path: PathBuf, mut record: Handed, cut: Arc<AtomicBool>) {
    let lost = |what: &str, e: io::Error, cut: &AtomicBool| {
        tracing::error!("a run's trace was not handed to the analysis program: {what}: {e}");
        cut.store(true, Ordering::SeqCst);
    };
    let to = loop {
        match pipe::OpenOptions::new().open_sender(&path) {
            Ok(to) => break to,
            Err(e) if e.raw_os_error() == Some(libc::ENXIO) => tokio::time::sleep(LOOKS).await,
            Err(e) => return lost("its pipe was not opened", e, &cut),
        }
    };
    let to = match to.into_blocking_fd() {
        Ok(to) => to,
        Err(e) => return lost("its pipe was not opened", e, &cut),
    };
    let written = tokio::task::spawn_blocking(move || {
        let mut to = std::fs::File::from(to);
        match io::copy(&mut (&mut record.run).take(record.committed), &mut to) {
            Ok(n) if n == record.committed => {}
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
            Ok(_) => lost("it ended early", io::ErrorKind::UnexpectedEof.into(), &cut),
            Err(e) => lost("it was not read", e, &cut),
        }
    });
    // A panic there closes the pipe early and is this ask's end.
    if let Err(e) = written.await {
        std::panic::resume_unwind(e.into_panic());
    }
}

/// **An ask that was answered**: its text as it came, since a line for the
/// marks file is kept letter for letter. Each line is JSON.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    text: String,
    /// The program refuses a mark or a plan in it, which the line itself
    /// says, and the rest of the answer holds.
    pub refuses: bool,
    /// What it said beside its answer.
    said: String,
}

/// Its size and never its words, so that no log line can hold them.
impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "an answer of {} bytes, refuses {}",
            self.text.len(),
            self.refuses
        )
    }
}

impl Answer {
    /// The whole of it, letter for letter.
    pub(crate) fn into_text(self) -> String {
        self.text
    }

    /// **What the program told of its answer beside it**: the first line of its
    /// standard error that reads as a `T`.
    pub(crate) fn report<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        let mut lines = self.said.lines();
        lines.find_map(|line| serde_json::from_str(line).ok())
    }

    /// Each line, in its order, without its newline.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.text.lines().filter(|line| !line.is_empty())
    }

    /// **The lines whose `line` is `kind`**, each read as a `T`; every other
    /// is passed over, as the contract says of a line that a page does not
    /// know. One that lacks a member that `T` needs is a program's failure.
    pub fn of<T: serde::de::DeserializeOwned>(&self, kind: &str) -> Result<Vec<T>, Failed> {
        self.lines()
            .filter(|line| self::kind(line).as_deref() == Some(kind))
            .map(|line| {
                serde_json::from_str(line).map_err(|_| {
                    let how = format!("a line `{kind}` of its answer lacks a member");
                    tracing::error!("the analysis program failed: {how}");
                    Failed::Broke(how)
                })
            })
            .collect()
    }

    /// **Every line that says what it is**, each read as a `T`, which knows
    /// the kinds that it does not name.
    pub(crate) fn each<T: serde::de::DeserializeOwned>(&self) -> Result<Vec<T>, Failed> {
        self.lines()
            .filter(|line| self::kind(line).is_some())
            .map(|line| {
                serde_json::from_str(line).map_err(|_| {
                    let how = "a line of its answer lacks a member".to_owned();
                    tracing::error!("the analysis program failed: {how}");
                    Failed::Broke(how)
                })
            })
            .collect()
    }
}

/// What a line says that it is, by its `line`.
fn kind(line: &str) -> Option<Cow<'_, str>> {
    #[derive(Deserialize)]
    struct Kind<'a> {
        #[serde(borrow)]
        line: Option<Cow<'a, str>>,
    }
    serde_json::from_str::<Kind>(line).ok()?.line
}

/// **An ask with no answer to use.**
#[derive(Clone, PartialEq, Eq)]
pub enum Failed {
    /// No program stands at the path.
    NotHere,
    /// The trace of a run that the ask names could not be read, or read whole.
    Unread,
    /// The agent's marks file could not be read. Nothing was started.
    NoMarks,
    /// Every place was taken for as long as an ask waits. Nothing was
    /// started.
    Busy,
    /// The program refuses the ask: its fixed word, which an older program
    /// does not give, and its sentence, which is data.
    Refused { reason: Option<String>, why: String },
    /// It ran past the time or the size it is held to, and was ended.
    PastBounds,
    /// It failed: nothing of what it wrote is used. The cause is this
    /// server's own word and holds nothing of an answer.
    Broke(String),
}

/// A refusal's word and its size, never its sentence, which may quote a
/// person or the model.
impl std::fmt::Debug for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::NotHere => write!(f, "NotHere"),
            Failed::Unread => write!(f, "Unread"),
            Failed::NoMarks => write!(f, "NoMarks"),
            Failed::Busy => write!(f, "Busy"),
            Failed::Refused { reason, why } => {
                write!(f, "Refused({reason:?}, {} bytes)", why.len())
            }
            Failed::PastBounds => write!(f, "PastBounds"),
            Failed::Broke(how) => write!(f, "Broke({how:?})"),
        }
    }
}

/// The program knows no such ask, option or mark (contract section 2.8).
const ASK_NOT_KNOWN: &str = "ask_not_known";
/// A line of the marks file is newer than the program.
const MARKS_LINE_NOT_KNOWN: &str = "marks_line_not_known";

impl Failed {
    /// Whether the program refused by the word `reason`.
    pub fn is(&self, reason: &str) -> bool {
        matches!(self, Failed::Refused { reason: Some(word), .. } if word == reason)
    }

    /// **What a page says of it.** A word of the program's that this page
    /// does not know, or none, shows the program's sentence as it stands.
    pub fn said(&self) -> String {
        match self {
            Failed::NotHere => "The analysis program is not installed beside Weaver Web, so nothing can be read here. The rest of Weaver Web works without it.".to_owned(),
            Failed::Unread => "A trace that this needs could not be read. Weaver Web's own log says why: ask who keeps the server.".to_owned(),
            Failed::NoMarks => "The marks of this agent could not be read. Weaver Web's own log says why: ask who keeps the server.".to_owned(),
            Failed::Busy => "The analysis program is busy with other asks, so nothing was asked. Try again in a moment.".to_owned(),
            Failed::Refused { reason, why } => match reason.as_deref() {
                Some(ASK_NOT_KNOWN) => "The analysis program is older than this page. Install the one that belongs to this version of Weaver Web.".to_owned(),
                Some(MARKS_LINE_NOT_KNOWN) => "The analysis program is older than the marks that are kept here. No mark is lost. Install the one that belongs to this version of Weaver Web.".to_owned(),
                _ => format!("The analysis program refused this: {why}"),
            },
            Failed::PastBounds => "The analysis program took too long or answered too much, and was ended. Ask for less at once.".to_owned(),
            Failed::Broke(_) => "The analysis program failed, and nothing of its answer is used. Weaver Web's own log says how it ended.".to_owned(),
        }
    }
}

impl Program {
    /// The program beside this server's own file.
    pub fn beside() -> io::Result<Program> {
        let own = std::env::current_exe()?;
        let folder = own
            .parent()
            .ok_or_else(|| io::Error::other("this server's own file has no folder"))?;
        Ok(Program::at(folder.join(PROGRAM)))
    }

    pub(crate) fn at(path: PathBuf) -> Program {
        Program {
            path,
            within: WITHIN,
            waits: WAITS,
            most: MOST,
            places: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }

    #[cfg(test)]
    pub(crate) fn held_to(mut self, within: Duration, most: usize) -> Program {
        (self.within, self.most) = (within, most);
        self
    }

    #[cfg(test)]
    pub(crate) fn waiting(mut self, waits: Duration) -> Program {
        self.waits = waits;
        self
    }

    /// Another program under the same count of places.
    #[cfg(test)]
    pub(crate) fn beside_it(&self, path: PathBuf) -> Program {
        Program {
            path,
            ..self.clone()
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// **One ask**: `args` as a list, and `words`, a person's own, on the
    /// standard input, which is empty where there are none. **A failure and
    /// an end past the bounds are a line of the log**, with the ask's name
    /// and the end alone.
    pub async fn ask(&self, args: &[&str], words: Option<&[u8]>) -> Result<Answer, Failed> {
        self.ask_of(args, Vec::new(), &[], words).await
    }

    /// **One ask of `records`**, whose pipes stand between `args` and
    /// `options`, in their order.
    pub(crate) async fn ask_of(
        &self,
        args: &[&str],
        records: Vec<Record>,
        options: &[&str],
        words: Option<&[u8]>,
    ) -> Result<Answer, Failed> {
        let answer = self.answered(args, records, options, words).await;
        let ask = args.first().copied().unwrap_or_default();
        match &answer {
            Err(Failed::Broke(how)) => {
                tracing::error!("the analysis program failed at its ask `{ask}`: {how}");
            }
            Err(Failed::PastBounds) => tracing::warn!(
                "the analysis program was ended at its ask `{ask}`, past {:?} or {} bytes",
                self.within,
                self.most
            ),
            Ok(_)
            | Err(
                Failed::NotHere
                | Failed::Unread
                | Failed::NoMarks
                | Failed::Busy
                | Failed::Refused { .. },
            ) => {}
        }
        answer
    }

    async fn answered(
        &self,
        args: &[&str],
        records: Vec<Record>,
        options: &[&str],
        words: Option<&[u8]>,
    ) -> Result<Answer, Failed> {
        let place = deadline::before(self.places.acquire(), Instant::now() + self.waits);
        let _place = place
            .await
            .map_err(|_| Failed::Busy)?
            .expect("never closed");
        let until = Instant::now() + self.within;
        let ended = deadline::before(self.given(args, records, options, words), until).await;
        let (code, out, said) = ended.map_err(|_| Failed::PastBounds)??;
        // An answer may be large, so it is read off the server's own threads.
        tokio::task::spawn_blocking(move || read(code, out, &said))
            .await
            .map_err(|e| Failed::Broke(format!("its answer was not read: {e}")))?
    }

    /// The program run to its end with `records` handed over.
    async fn given(
        &self,
        args: &[&str],
        records: Vec<Record>,
        options: &[&str],
        words: Option<&[u8]>,
    ) -> Result<Ended, Failed> {
        let mut list: Vec<OsString> = args.iter().map(OsString::from).collect();
        if records.is_empty() {
            list.extend(options.iter().map(OsString::from));
            return self.ended(&list, words).await;
        }
        let opened = tokio::task::spawn_blocking(move || {
            let opened: io::Result<Vec<Handed>> = records.iter().map(Record::open).collect();
            opened
        });
        let opened = opened.await.map_err(|_| Failed::Unread)?.map_err(|e| {
            // The kind alone: an error's text may name the run's path.
            tracing::error!("a run's trace could not be read: {}", e.kind());
            Failed::Unread
        })?;
        let pipes = Pipes::make(opened.len())
            .map_err(|e| Failed::Broke(format!("its pipes were not made: {e}")))?;
        list.extend(pipes.paths.iter().map(OsString::from));
        list.extend(options.iter().map(OsString::from));
        let cut = Arc::new(AtomicBool::new(false));
        let each = pipes.paths.iter().cloned().zip(opened);
        let feeds = each.map(|(path, record)| feed(path, record, cut.clone()));
        let fed = async {
            futures::future::join_all(feeds).await;
            std::future::pending().await
        };
        // **The program's end alone ends the ask**: one that ends without
        // opening a pipe leaves its writer waiting, which is dropped here.
        let ended = tokio::select! {
            ended = self.ended(&list, words) => ended,
            never = fed => never,
        };
        match cut.load(Ordering::SeqCst) {
            true => Err(Failed::Unread),
            false => ended,
        }
    }

    /// The program run to its end: its exit code, its answer and what it
    /// said. **Dropped before the end, it is killed.**
    async fn ended(
        &self,
        args: &[impl AsRef<OsStr>],
        words: Option<&[u8]>,
    ) -> Result<Ended, Failed> {
        let broke = |what: &str, e: io::Error| Failed::Broke(format!("{what}: {e}"));
        let mut child = self
            .start(args, words.is_some())
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => Failed::NotHere,
                _ => broke("it was not started", e),
            })?;
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            return Err(Failed::Broke("its answer cannot be read".to_owned()));
        };
        // All three at once: a program that waits for one of them is never
        // left waiting for another.
        let told = async {
            if let (Some(mut stdin), Some(words)) = (stdin, words) {
                // One that ends without reading them says why in its answer.
                let _ = stdin.write_all(words).await;
                let _ = stdin.shutdown().await;
            }
            Ok(())
        };
        let answered = async {
            let mut out = Vec::new();
            let read = stdout
                .take(self.most as u64 + 1)
                .read_to_end(&mut out)
                .await;
            read.map_err(|e| broke("its answer was not read", e))?;
            match out.len() > self.most {
                true => Err(Failed::PastBounds),
                false => Ok(out),
            }
        };
        let said = async {
            let mut said = Vec::new();
            let mut stderr = stderr;
            let mut kept = (&mut stderr).take(MOST_SAID as u64);
            kept.read_to_end(&mut said)
                .await
                .map_err(|e| broke("what it said was not read", e))?;
            // Read on and let go, so that a full pipe never stops it.
            let rest = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            rest.map_err(|e| broke("what it said was not read", e))?;
            Ok(said)
        };
        let ((), out, said) = tokio::try_join!(told, answered, said)?;
        let status = child
            .wait()
            .await
            .map_err(|e| broke("its end was not read", e))?;
        Ok((status.code(), out, said))
    }

    fn start(&self, args: &[impl AsRef<OsStr>], words: bool) -> io::Result<Child> {
        Command::new(&self.path)
            .args(args)
            .env_clear()
            .current_dir("/")
            .stdin(if words { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    }

    /// **The marks there are, in the order a page shows them.** Asked first
    /// of all: **a program that refuses this ask is too old for a page**,
    /// whatever it says, since one from before the ask gives its usage and no
    /// word.
    pub async fn mark_kinds(&self) -> Result<Vec<MarkKind>, Failed> {
        let answer = self.ask(&["mark-kinds"], None).await;
        let answer = answer.map_err(|failed| match failed {
            Failed::Refused { why, .. } => Failed::Refused {
                reason: Some(ASK_NOT_KNOWN.to_owned()),
                why,
            },
            other => other,
        })?;
        answer.of("mark_kind")
    }
}

/// The program's exit code, its answer and what it said.
type Ended = (Option<i32>, Vec<u8>, Vec<u8>);

/// **What an end means** (contract section 2.8): lines at 0 or 1 are an
/// answer, nothing at 1 is a refusal, and any other end is a failure of
/// which nothing is used. An answer without its last newline was cut, and
/// one at 1 ends with its `total`.
fn read(code: Option<i32>, out: Vec<u8>, said: &[u8]) -> Result<Answer, Failed> {
    let ended = || match code {
        Some(code) => format!("it ended with status {code}"),
        None => "it was ended by a signal".to_owned(),
    };
    match code {
        Some(1) if out.is_empty() => refused(said)
            .ok_or_else(|| Failed::Broke(format!("{} and gave no reason", ended())))
            .and_then(Err),
        Some(code @ (0 | 1)) => {
            if !out.is_empty() && out.last() != Some(&b'\n') {
                return Err(Failed::Broke("its answer was cut".to_owned()));
            }
            let text = String::from_utf8(out)
                .map_err(|_| Failed::Broke("its answer is not UTF-8".to_owned()))?;
            let json = |line: &str| serde_json::from_str::<serde::de::IgnoredAny>(line).is_ok();
            if !text.lines().all(|line| line.is_empty() || json(line)) {
                return Err(Failed::Broke("a line of its answer is not JSON".to_owned()));
            }
            let answer = Answer {
                text,
                refuses: code == 1,
                said: String::from_utf8_lossy(said).into_owned(),
            };
            let last = answer.lines().last();
            if answer.refuses && last.and_then(kind).as_deref() != Some("total") {
                return Err(Failed::Broke(format!("{} before its total", ended())));
            }
            Ok(answer)
        }
        _ => Err(Failed::Broke(ended())),
    }
}

/// The refusal among the lines of what the program said.
fn refused(said: &[u8]) -> Option<Failed> {
    #[derive(Deserialize)]
    struct Line {
        analysis_refusal: String,
        reason: Option<String>,
    }
    said.split(|b| *b == b'\n')
        .find_map(|line| serde_json::from_slice::<Line>(line).ok())
        .map(|line| Failed::Refused {
            reason: line.reason,
            why: line.analysis_refusal,
        })
}

/// **One kind of mark, as the program names it.** This server holds no list
/// of its own.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MarkKind {
    pub mark: String,
    /// What the button says.
    pub words: String,
    /// The marks whose place it takes, its own among them.
    #[serde(default)]
    pub replaces: Vec<String>,
    /// What a person may write with it.
    #[serde(default)]
    pub texts: Vec<MarkText>,
    /// Given up: no button is offered for it, and it is shown where it
    /// stands.
    #[serde(default)]
    pub retired: bool,
}

/// **One text of a mark**: its name in what is sent, and what to call its
/// box.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MarkText {
    pub member: String,
    pub words: String,
}
