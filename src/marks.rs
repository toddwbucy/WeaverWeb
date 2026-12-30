//! conforms: web-the-marks-file-has-one-writer-and-only-grows
//!
//! **The marks of each agent's conversation** (Spec 7.14;
//! `weaver-analysis-web-contract` section 2.8, "Keeping the marks file"): one
//! file for each agent, which this server alone writes. It adds the line
//! that the analysis program gave, letter for letter, and never one of its
//! own, and it reads no fact out of the file: every fact about a mark comes
//! from the program.
//!
//! **A line is synced before its newline is written, and that before the page
//! says that it is kept.** A last line without its newline was therefore
//! never said to be kept: its server died, or its disk failed. That part is
//! removed before the next line and before the program reads, since the
//! program would refuse the whole file for it.
//!
//! The file lies apart from the trace store and from the database: a trace
//! that is dropped leaves the marks, and a mark is no row.

use std::collections::HashMap;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::store::AgentId;

/// **The most that one line may hold**: three texts of the contract's bound
/// and its other members, each letter written as six at the worst.
pub const MOST_LINE: usize = 512 * 1024;

/// **The marks files of every agent, in one folder.** Cheap to clone; the
/// clones share who may write each file.
#[derive(Debug, Clone)]
pub struct Marks {
    folder: PathBuf,
    files: Arc<Mutex<HashMap<AgentId, Arc<RwLock<Known>>>>>,
    going: Arc<Mutex<Vec<(AgentId, String)>>>,
}

/// **A run whose trace is on its way out**, until this is dropped
/// ([`Marks::goes`]).
#[derive(Debug)]
pub struct Going {
    all: Arc<Mutex<Vec<(AgentId, String)>>>,
    run: (AgentId, String),
}

impl Drop for Going {
    fn drop(&mut self) {
        let mut all = self.all.lock().expect("the runs that go");
        // One of them alone: another drop of the run may have been asked.
        if let Some(at) = all.iter().position(|run| *run == self.run) {
            all.swap_remove(at);
        }
    }
}

/// **What this server knows of an agent's file** beside its bytes.
#[derive(Debug, Default)]
pub(crate) struct Known {
    /// Whether the file's name and its folder's are on the disk, by this
    /// server's own sync. Not before its first use: one that died, or a sync
    /// that failed, may have left a name that a crash takes away with its
    /// marks.
    named: bool,
    /// **Where the file ends after a line that failed and could not be cut
    /// off again.** What lies past it was said not to be kept, so it is cut
    /// before anybody reads or adds.
    pub(crate) ends: Option<u64>,
}

/// **An agent's file while the program reads it**: no line is added until it
/// is dropped, so the program never meets a line half written.
#[derive(Debug)]
pub struct Reading {
    path: PathBuf,
    _held: OwnedRwLockReadGuard<Known>,
}

impl Reading {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Marks {
    /// The files under `folder`, which is made where it is first needed: the
    /// folder it lies in is the server's own.
    pub fn at(folder: PathBuf) -> Marks {
        Marks {
            folder,
            files: Arc::default(),
            going: Arc::default(),
        }
    }

    /// **`run` takes no mark until the answer is dropped**, since its trace is
    /// being dropped. Who then counts its marks counts them all: a press asks
    /// [`Marks::is_going`] with the agent's file held, and one that held it
    /// before is waited for.
    pub fn goes(&self, agent: &AgentId, run: &str) -> Going {
        let run = (agent.clone(), run.to_owned());
        let mut all = self.going.lock().expect("the runs that go");
        all.push(run.clone());
        Going {
            all: Arc::clone(&self.going),
            run,
        }
    }

    pub fn is_going(&self, agent: &AgentId, run: &str) -> bool {
        let all = self.going.lock().expect("the runs that go");
        all.iter().any(|(of, one)| of == agent && one == run)
    }

    /// The agent's file, whether it stands yet or not.
    pub fn path(&self, agent: &AgentId) -> PathBuf {
        self.folder.join(format!("{}.ndjson", agent.as_str()))
    }

    /// **The agent's file for the program to read**, made empty where the
    /// agent has no mark yet, and whole to its last line. It is looked at
    /// each time. Two may read at once.
    pub async fn read(&self, agent: &AgentId) -> io::Result<Reading> {
        let path = self.path(agent);
        let held = self.of(agent).read_owned().await;
        let look = path.clone();
        let look =
            tokio::task::spawn_blocking(move || (held.ends.is_none() && is_whole(&look), held));
        let held = match look.await.map_err(io::Error::other)? {
            (true, held) => held,
            (false, held) => {
                drop(held);
                let mended = self.held(agent, |path, known| whole(path, known).map(drop));
                mended.await?.downgrade()
            }
        };
        Ok(Reading { path, _held: held })
    }

    /// **The agent's file for one person's act**, which reads what stands
    /// and adds to it: nobody else reads or adds until it is dropped, so what
    /// was read still stands when the line is added.
    pub async fn writing(&self, agent: &AgentId) -> io::Result<Writing> {
        let whole = |path: &Path, known: &mut Known| whole(path, known).map(drop);
        Ok(Writing {
            path: self.path(agent),
            folder: self.folder.clone(),
            held: Some(self.held(agent, whole).await?),
        })
    }

    /// One line added, with nothing read before it.
    #[cfg(test)]
    pub async fn add(&self, agent: &AgentId, line: &str) -> io::Result<()> {
        self.writing(agent).await?.add(line).await
    }

    /// As a line past `end` left the file whose cutting off failed too.
    #[cfg(test)]
    pub async fn left_past(&self, agent: &AgentId, end: u64) {
        self.of(agent).write_owned().await.ends = Some(end);
    }

    fn of(&self, agent: &AgentId) -> Arc<RwLock<Known>> {
        let mut files = self.files.lock().expect("the files");
        files.entry(agent.clone()).or_default().clone()
    }

    /// `act` on the agent's file with nobody else at it, on a thread that may
    /// wait for a disk. **Once begun it runs to its end**, though its caller
    /// is dropped, and the file is held until then.
    async fn held(
        &self,
        agent: &AgentId,
        act: impl FnOnce(&Path, &mut Known) -> io::Result<()> + Send + 'static,
    ) -> io::Result<OwnedRwLockWriteGuard<Known>> {
        let held = self.of(agent).write_owned().await;
        on_disk(held, self.path(agent), self.folder.clone(), act).await
    }
}

/// `act` with the file that `held` holds, on a thread that may wait for a
/// disk, and the holding given back.
async fn on_disk(
    mut held: OwnedRwLockWriteGuard<Known>,
    path: PathBuf,
    folder: PathBuf,
    act: impl FnOnce(&Path, &mut Known) -> io::Result<()> + Send + 'static,
) -> io::Result<OwnedRwLockWriteGuard<Known>> {
    let done = tokio::task::spawn_blocking(move || {
        standing(&folder, held.named)?;
        act(&path, &mut held)?;
        held.named = true;
        Ok(held)
    });
    done.await.map_err(io::Error::other)?
}

/// **An agent's file held by one act** ([`Marks::writing`]).
#[derive(Debug)]
pub struct Writing {
    path: PathBuf,
    folder: PathBuf,
    /// None once a line failed: what stands is then read anew.
    held: Option<OwnedRwLockWriteGuard<Known>>,
}

impl Writing {
    /// The file, whole to its last line, for the program to read.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// **`line` added**, as the program gave it. Answered once it is on the
    /// disk. A line that failed on its way leaves the file as it was, or a
    /// part that the next opening removes.
    pub async fn add(&mut self, line: &str) -> io::Result<()> {
        if line.is_empty() || line.contains('\n') || line.len() > MOST_LINE {
            return Err(io::Error::other("this is not one line of a marks file"));
        }
        let held = self.held.take();
        let held = held.ok_or_else(|| io::Error::other("a line before this one failed"))?;
        let line = line.to_owned();
        let add = move |path: &Path, known: &mut Known| {
            let (mut file, end) = whole(path, known)?;
            let added = written(&mut file, &line, File::sync_all);
            kept(&file, end, known, added)
        };
        self.held = Some(on_disk(held, self.path.clone(), self.folder.clone(), add).await?);
        Ok(())
    }
}

/// **A line, and its newline only once the line is on the disk**, so that a
/// line whose own sync failed is a part line to every later start.
pub(crate) fn written<F: Write>(
    file: &mut F,
    line: &str,
    sync: impl Fn(&F) -> io::Result<()>,
) -> io::Result<()> {
    file.write_all(line.as_bytes())?;
    sync(file)?;
    file.write_all(b"\n")?;
    sync(file)
}

/// **What a line's end on the disk means**: kept where it was synced, and
/// else what reached the file goes, so that a mark that a page says was not
/// kept does not stand there later. Where even that fails, `known` holds the
/// file's end until it is cut.
pub(crate) fn kept(
    file: &File,
    end: u64,
    known: &mut Known,
    added: io::Result<()>,
) -> io::Result<()> {
    if added.is_err() {
        known.ends = Some(end);
        file.set_len(end).and_then(|()| file.sync_all())?;
        known.ends = None;
    }
    added
}

/// The folder made at 0700 where it does not stand, its name synced but
/// where `named` says that it is.
fn standing(folder: &Path, named: bool) -> io::Result<()> {
    let made = match DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e),
    };
    match (made || !named, folder.parent()) {
        (true, Some(above)) => sync(above),
        _ => Ok(()),
    }
}

fn sync(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// Whether the file stands, is no link and ends with a whole line, read
/// alone.
fn is_whole(path: &Path) -> bool {
    let look = || {
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        let held = file.seek(SeekFrom::End(0))?;
        Ok::<_, io::Error>(last_newline(&mut file, held)? == held)
    };
    look().unwrap_or(false)
}

/// **The file open at its end, whole to its last line that was kept**, and
/// that end. A new one is made at 0600, and its name is synced before a line
/// is written but where `known` says that it is. A link is not followed.
fn whole(path: &Path, known: &mut Known) -> io::Result<(File, u64)> {
    let open = |new: bool| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(new)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
    };
    let (mut file, made) = match open(false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => (open(true)?, true),
        opened => (opened?, false),
    };
    if made || !known.named {
        sync(path.parent().unwrap_or(Path::new("/")))?;
    }
    let held = file.seek(SeekFrom::End(0))?;
    let kept = known.ends.map_or(held, |end| end.min(held));
    let end = last_newline(&mut file, kept)?;
    // A cut whose sync failed is made again, though the length is right.
    if end < held || known.ends.is_some() {
        tracing::warn!(
            "{}: {} bytes after its last kept line, of a mark that was never kept, are removed",
            path.display(),
            held - end
        );
        file.set_len(end)?;
        file.sync_all()?;
    }
    known.ends = None;
    file.seek(SeekFrom::Start(end))?;
    Ok((file, end))
}

/// The place after the file's last newline, 0 where it holds none, read from
/// its end.
fn last_newline(file: &mut File, held: u64) -> io::Result<u64> {
    let mut block = [0u8; 8192];
    let mut from = held;
    while from > 0 {
        let size = from.min(block.len() as u64);
        from -= size;
        file.seek(SeekFrom::Start(from))?;
        let part = &mut block[..size as usize];
        file.read_exact(part)?;
        if let Some(at) = part.iter().rposition(|b| *b == b'\n') {
            return Ok(from + at as u64 + 1);
        }
    }
    Ok(0)
}
