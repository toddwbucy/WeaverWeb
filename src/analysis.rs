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
//! **Every string of an answer is data**: a person typed it, or the model
//! wrote it. None of it enters a log line of this server's.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::deadline;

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

/// **An ask that was answered**: its text as it came, since a line for the
/// marks file is kept letter for letter. Each line is JSON.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    text: String,
    /// The program refuses a mark or a plan in it, which the line itself
    /// says, and the rest of the answer holds.
    pub refuses: bool,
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
    /// **What a page says of it.** A word of the program's that this page
    /// does not know, or none, shows the program's sentence as it stands.
    pub fn said(&self) -> String {
        match self {
            Failed::NotHere => "The analysis program is not installed beside Weaver Web, so nothing can be read here. The rest of Weaver Web works without it.".to_owned(),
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
    pub fn beside() -> std::io::Result<Program> {
        let own = std::env::current_exe()?;
        let folder = own
            .parent()
            .ok_or_else(|| std::io::Error::other("this server's own file has no folder"))?;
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
        let answer = self.answered(args, words).await;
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
            Ok(_) | Err(Failed::NotHere | Failed::Busy | Failed::Refused { .. }) => {}
        }
        answer
    }

    async fn answered(&self, args: &[&str], words: Option<&[u8]>) -> Result<Answer, Failed> {
        let place = deadline::before(self.places.acquire(), Instant::now() + self.waits);
        let _place = place
            .await
            .map_err(|_| Failed::Busy)?
            .expect("never closed");
        let until = Instant::now() + self.within;
        let ended = deadline::before(self.ended(args, words), until).await;
        let (code, out, said) = ended.map_err(|_| Failed::PastBounds)??;
        // An answer may be large, so it is read off the server's own threads.
        tokio::task::spawn_blocking(move || read(code, out, &said))
            .await
            .map_err(|e| Failed::Broke(format!("its answer was not read: {e}")))?
    }

    /// The program run to its end: its exit code, its answer and what it
    /// said. **Dropped before the end, it is killed.**
    async fn ended(
        &self,
        args: &[&str],
        words: Option<&[u8]>,
    ) -> Result<(Option<i32>, Vec<u8>, Vec<u8>), Failed> {
        let broke = |what: &str, e: std::io::Error| Failed::Broke(format!("{what}: {e}"));
        let mut child = self
            .start(args, words.is_some())
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Failed::NotHere,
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

    fn start(&self, args: &[&str], words: bool) -> std::io::Result<Child> {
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
