//! **The drafts folder** (Spec 2.16): the one place Claude Code writes, and
//! the one place `read` reads. A path is taken only in its own shape,
//! relative and of plain components, and walked from the folder's own
//! descriptor one component at a time without following a link
//! (`link::dir_at`), so a link on the way or at the end is refused and no
//! path is resolved again after its check.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use super::asks::{Refusal, Written};
use crate::link::dir_at::{Dir, Make, NotADirectory, Standing};

/// The most entries a listing walks, and the deepest it goes.
pub const LISTING_ENTRIES: usize = 4096;
pub const LISTING_DEPTH: usize = 16;
/// The largest file a listing hashes; a larger one is reported with its
/// size and no digest.
pub const HASH_BOUND: u64 = 64 << 20;

/// The folder at `root`, opened by its own descriptor without following a
/// link.
fn root_dir(root: &Path) -> Result<Dir, Refusal> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)
        .map_err(|e| {
            Refusal::new(
                "unreadable",
                format!("the drafts folder could not be opened: {e}"),
            )
        })?;
    Dir::of(&file).map_err(|e| {
        Refusal::new(
            "unreadable",
            format!("the drafts folder could not be held: {e}"),
        )
    })
}

/// **A path in its shape**: relative, of plain components, at least one,
/// no NUL. Its folders and its last name.
fn shaped(rel: &str) -> Result<(&Path, &str), Refusal> {
    let outside = || {
        Refusal::new(
            "outside",
            "a draft's path is relative to the drafts folder and stays inside it",
        )
    };
    if rel.is_empty() || rel.contains('\0') || rel.len() > 4096 {
        return Err(outside());
    }
    let path = Path::new(rel);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(outside)?;
    let folders = path.parent().unwrap_or(Path::new(""));
    Ok((folders, name))
}

/// **One file of the drafts folder**, at most `bound` bytes: refused where
/// the path leaves the folder (`outside`), a link stands on the way or at
/// the end (`a_link`), nothing stands (`not_found`), what stands is not a
/// regular file (`not_regular`), or it is past the bound (`too_large`).
pub fn read(root: &Path, rel: &str, bound: u64) -> Result<Vec<u8>, Refusal> {
    let (folders, name) = shaped(rel)?;
    let root = root_dir(root)?;
    let at = match root.walk(folders, Make::No) {
        Ok(Some(at)) => at,
        Ok(None) => return Err(Refusal::new("not_found", "no file stands at that path")),
        Err(e) if e.downcast_ref::<NotADirectory>().is_some() => {
            return Err(Refusal::new(
                "a_link",
                "a folder on the way is a link or not a folder, and is not followed",
            ));
        }
        Err(e) => {
            return Err(Refusal::new(
                "unreadable",
                format!("the path could not be walked: {e}"),
            ));
        }
    };
    let size = match at.standing(name) {
        Ok(Some(Standing::File(size))) => size,
        Ok(Some(Standing::Link)) => {
            return Err(Refusal::new(
                "a_link",
                "the path names a link, which is not followed",
            ));
        }
        Ok(Some(Standing::Other)) => {
            return Err(Refusal::new(
                "not_regular",
                "the path names something other than a regular file",
            ));
        }
        Ok(None) => return Err(Refusal::new("not_found", "no file stands at that path")),
        Err(e) => {
            return Err(Refusal::new(
                "unreadable",
                format!("the file could not be read: {e}"),
            ));
        }
    };
    if size > bound {
        return Err(Refusal::new(
            "too_large",
            format!("the file is past {bound} bytes"),
        ));
    }
    let file = at
        .open(name, libc::O_RDONLY | libc::O_NONBLOCK, 0)
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ELOOP) => {
                Refusal::new("a_link", "the path names a link, which is not followed")
            }
            _ => Refusal::new("unreadable", format!("the file could not be opened: {e}")),
        })?;
    // **The open's own file is checked again**, since what stood at the
    // name may have been swapped between the look and the open.
    let meta = file
        .metadata()
        .map_err(|e| Refusal::new("unreadable", format!("the file could not be read: {e}")))?;
    if !meta.is_file() {
        return Err(Refusal::new(
            "not_regular",
            "the path names something other than a regular file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(bound + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Refusal::new("unreadable", format!("the file could not be read: {e}")))?;
    if bytes.len() as u64 > bound {
        return Err(Refusal::new(
            "too_large",
            format!("the file is past {bound} bytes"),
        ));
    }
    Ok(bytes)
}

/// **A draft not found in an agent's folder** (the Planner's ruling of
/// 2026-12-05): one folder per agent, no fallback to the root, and the
/// refusal says where older drafts stand and how a pair is written again.
pub const NOT_IN_AGENT_FOLDER: &str = "no such draft stands in the agent's folder. Drafts written before 2026-12-05 stand at the drafts folder's root, and asking Claude Code on the agent's Claude Code page writes the pair again";

/// A refusal of a read in an agent's folder: `not_found` said as
/// [`NOT_IN_AGENT_FOLDER`], any other as it is.
pub fn in_agent_folder(refusal: Refusal, agent: Option<&str>) -> Refusal {
    if agent.is_some() && refusal.word == "not_found" {
        Refusal::new("not_found", NOT_IN_AGENT_FOLDER)
    } else {
        refusal
    }
}

/// **The agent's folder in the drafts folder** (Spec 2.16): the folder
/// named by the agent's `ag-` identity, walked from the drafts folder's own
/// descriptor without following a link, and made, as the umask makes it,
/// where `make` holds and it is missing. `None` where it is missing and not
/// made; refused `malformed` for a name not of an agent's shape and
/// `a_link` where a link or something other than a folder stands there.
pub fn agent_folder(root: &Path, agent: &str, make: bool) -> Result<Option<PathBuf>, Refusal> {
    Ok(agent_dir(root, agent, make)?.map(|(path, _)| path))
}

/// **The agent's folder and the directory it was checked on**, as
/// [`agent_folder`] walks it, so a run is started in the directory the
/// check held and never in another that took its name since.
pub(crate) fn agent_dir(
    root: &Path,
    agent: &str,
    make: bool,
) -> Result<Option<(PathBuf, Dir)>, Refusal> {
    if !crate::store::identity::is_agent_id(agent) {
        return Err(Refusal::new(
            "malformed",
            "an agent is named by its ag- identity",
        ));
    }
    let make = if make { Make::Yes } else { Make::No };
    match root_dir(root)?.walk(Path::new(agent), make) {
        Ok(Some(dir)) => Ok(Some((root.join(agent), dir))),
        Ok(None) => Ok(None),
        Err(e) if e.downcast_ref::<NotADirectory>().is_some() => Err(Refusal::new(
            "a_link",
            "the agent's folder is a link or not a folder, and is not followed",
        )),
        Err(e) => Err(Refusal::new(
            "unreadable",
            format!("the agent's folder could not be walked: {e}"),
        )),
    }
}

/// **A file's fingerprint**: what a write changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Print {
    size: u64,
    inode: u64,
    mtime: i64,
    mtime_nsec: i64,
    ctime: i64,
    ctime_nsec: i64,
}

/// Every regular file of the folder by its relative path.
pub type Listing = BTreeMap<String, Print>;

/// **Whether any of `names` stands at the drafts folder's root**, a link or
/// a folder among them: the first that does.
pub fn planted(root: &Path, names: &[&str]) -> Result<Option<String>, Refusal> {
    planted_in(&root_dir(root)?, names)
}

/// **The reference folder laid** in a run's folder, the folder held where
/// there is one, else the drafts folder: `reference/` made where missing,
/// walked without following a link, and each of its files written again
/// from its constant where it is missing or differs (a temporary file of
/// mode 0444, renamed over it), so a copy changed since is restored before
/// the run and an unchanged one is not touched. Refused `unreadable`
/// where it cannot be laid, so no run starts without it.
pub(crate) fn lay_reference(drafts: &Path, held: Option<&Dir>) -> Result<(), Refusal> {
    use super::fixtures::{REFERENCE, REFERENCE_DIR};
    let failed = |e: &dyn std::fmt::Display| {
        Refusal::new(
            "unreadable",
            format!("the reference folder could not be laid: {e}"),
        )
    };
    let top = match held {
        Some(dir) => dir.try_clone().map_err(|e| failed(&e))?,
        None => root_dir(drafts)?,
    };
    let at = top
        .walk(Path::new(REFERENCE_DIR), Make::Yes)
        .map_err(|e| failed(&e))?
        .ok_or_else(|| failed(&"it was not made"))?;
    for (name, bytes, _) in REFERENCE {
        lay_read_only(&at, name, bytes).map_err(|e| failed(&e))?;
    }
    Ok(())
}

/// **One file laid read-only** in `at`, from `bytes`: a copy that holds
/// them stands, its mode set again to 0444 where it was widened, on the
/// descriptor opened without following a link; otherwise a temporary file
/// of mode 0444, under a staging name drawn for this call alone, renamed
/// over it, so two layings at once never write through each other's and a
/// failure removes only its own. The mode is set on the descriptor, which
/// no umask narrows. Answers whether it wrote.
pub(crate) fn lay_read_only(at: &Dir, name: &str, bytes: &[u8]) -> std::io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let read_only = || std::fs::Permissions::from_mode(0o444);
    if let Ok(file) = at.open(name, libc::O_RDONLY | libc::O_NONBLOCK, 0) {
        let mut found = Vec::new();
        let read = (&file).take(bytes.len() as u64 + 1).read_to_end(&mut found);
        if read.is_ok() && found == bytes {
            let mode = file.metadata()?.permissions().mode();
            if mode & 0o7777 != 0o444 {
                file.set_permissions(read_only())?;
            }
            return Ok(false);
        }
    }
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(std::io::Error::other)?;
    let laying = format!(".{name}.laying.{}", hex(&nonce));
    let mut file = at.open(
        &laying,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        0o400,
    )?;
    let written = std::io::Write::write_all(&mut file, bytes)
        .and_then(|()| file.set_permissions(read_only()));
    drop(file);
    if let Err(e) = written.and_then(|()| at.rename(&laying, name)) {
        let _ = at.unlink(&laying);
        return Err(e);
    }
    Ok(true)
}

/// **The most bytes a person writes to one file of a pair** (Spec 2.16):
/// a wire is saved at most 262,144 bytes, and the ask's line, which JSON
/// escapes at worst six bytes a byte, stays within the service's 2 MiB.
pub const WRITE_BOUND: usize = 256 << 10;

/// **Whether `path` is one file of a draft pair** at an agent's folder's
/// root: `<name>.py`, the wire, or `test_<name>.py`, its test, `<name>` a
/// draft's name the runner takes. The draft's name, where it is.
pub fn pair_file(path: &str) -> Option<&str> {
    let stem = path.strip_suffix(".py")?;
    let name = stem.strip_prefix("test_").unwrap_or(stem);
    super::tester::is_draft_name(name).then_some(name)
}

/// **What `expected` names**: a file holding the bytes of that SHA-256, or
/// no file at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    Absent,
    Holding(String),
}

impl Expected {
    /// `absent`, or a SHA-256 in lowercase hex.
    pub fn parse(text: &str) -> Option<Expected> {
        if text == "absent" {
            Some(Expected::Absent)
        } else if super::asks::is_sha256(text) {
            Some(Expected::Holding(text.to_owned()))
        } else {
            None
        }
    }
}

/// **One file of a draft pair written** (Spec 2.16, 6.3) in the agent's
/// folder `at`, never over bytes other than those `expected` names: the
/// text is written to a staging name of its own and flushed first, and
/// the check is made at the rename itself, so no writer between a check
/// and the rename is overwritten unseen (the Planner's round on #440,
/// 2026-12-12). For `absent`, `renameat2` with `RENAME_NOREPLACE`, which
/// refuses where anything stands; for a digest, `RENAME_EXCHANGE`, which
/// swaps the two at once, and the file swapped out is hashed: where it is
/// not the file `expected` names, it is swapped back. Either refusal is
/// `changed`, its message saying what stands now. A link or something
/// other than a regular file at the name is refused first (`a_link`,
/// `not_regular`). The folder is flushed after the rename. Answers the
/// SHA-256 the file held before, none where none stood, and the new one.
/// **No lock**: a writer is never waited for; a write that meets one is
/// refused, and the page draws what stands. A file swapped back that is
/// not the person's own is kept at the staging name and said, never
/// removed; the swap-back failing is `not_restored`, saying where each
/// file stands. One bound remains: a writer already holding the old file
/// open and writing into it in place after the swap writes into the file
/// replaced, which no rename can see.
pub(crate) fn write_pair_file(
    at: &Dir,
    name: &str,
    bytes: &[u8],
    expected: &Expected,
) -> Result<(Option<String>, String), Refusal> {
    let failed = |e: &dyn std::fmt::Display| {
        Refusal::new("failed", format!("the file could not be written: {e}"))
    };
    let early = standing_digest(at, name)?;
    let holds = match (&early, expected) {
        (None, Expected::Absent) => true,
        (Some(now), Expected::Holding(was)) => now == was,
        _ => false,
    };
    if !holds {
        return Err(changed(early.as_deref()));
    }
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| failed(&e))?;
    let staging = format!(".{name}.writing.{}", hex(&nonce));
    let mut file = at
        .open(
            &staging,
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            0o666,
        )
        .map_err(|e| failed(&e))?;
    let staged = std::io::Write::write_all(&mut file, bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = staged {
        let _ = at.unlink(&staging);
        return Err(failed(&e));
    }
    #[cfg(test)]
    BEFORE_RENAME.with(|hook| {
        if let Some(hook) = hook.borrow_mut().as_mut() {
            hook();
        }
    });
    let previous = match expected {
        Expected::Absent => match at.rename_with(&staging, name, libc::RENAME_NOREPLACE) {
            Ok(()) => None,
            Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {
                let _ = at.unlink(&staging);
                return Err(changed(digest_at(at, name).as_deref()));
            }
            Err(e) => {
                let _ = at.unlink(&staging);
                return Err(failed(&e));
            }
        },
        Expected::Holding(was) => match at.rename_with(&staging, name, libc::RENAME_EXCHANGE) {
            Ok(()) => {
                // The staging name now holds what stood at `name`.
                let out = digest_at(at, &staging);
                if out.as_deref() != Some(was.as_str()) {
                    #[cfg(test)]
                    BETWEEN_SWAPS.with(|hook| {
                        if let Some(hook) = hook.borrow_mut().as_mut() {
                            hook();
                        }
                    });
                    if let Err(e) = at.rename_with(&staging, name, libc::RENAME_EXCHANGE) {
                        return Err(Refusal::new(
                            "not_restored",
                            format!(
                                "the file changed since it was shown, and what stood could not be put back ({e}): your text stands at {name}, and the file that stood is kept at {staging}"
                            ),
                        ));
                    }
                    // **Only the person's own bytes are removed**: a third
                    // writer that replaced the name between the two swaps
                    // left its file at the staging name, which is kept and
                    // said (the self-check of 2026-12-12).
                    let mine = hex(&Sha256::digest(bytes));
                    if digest_at(at, &staging).as_deref() == Some(mine.as_str()) {
                        let _ = at.unlink(&staging);
                        return Err(changed(out.as_deref()));
                    }
                    return Err(Refusal::new(
                        "changed",
                        format!(
                            "the file changed since it was shown, twice while it was written: nothing of yours stands, the file that stood is back at {name}, and the later writer's file is kept at {staging}"
                        ),
                    ));
                }
                let _ = at.unlink(&staging);
                Some(was.clone())
            }
            Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {
                let _ = at.unlink(&staging);
                return Err(changed(None));
            }
            Err(e) => {
                let _ = at.unlink(&staging);
                return Err(failed(&e));
            }
        },
    };
    if let Err(e) = at.sync() {
        tracing::warn!(error = %e, "a draft's file was written, but its folder could not be flushed");
    }
    Ok((previous, hex(&Sha256::digest(bytes))))
}

#[cfg(test)]
thread_local! {
    /// A test's lever: on this thread, run between the staging file's
    /// flush and the rename, as a second writer would.
    pub(crate) static BEFORE_RENAME: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
    /// A test's lever: on this thread, run between a swap whose file was
    /// not the one shown and its swap back, as a third writer would.
    pub(crate) static BETWEEN_SWAPS: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

/// **What stands at `name`**: none, or the SHA-256 of a regular file;
/// refused `a_link` or `not_regular` for anything else, `unreadable` where
/// it cannot be read.
fn standing_digest(at: &Dir, name: &str) -> Result<Option<String>, Refusal> {
    let unread = |e: &dyn std::fmt::Display| {
        Refusal::new(
            "unreadable",
            format!("the file standing there could not be read: {e}"),
        )
    };
    match at.standing(name).map_err(|e| unread(&e))? {
        None => Ok(None),
        Some(Standing::Link) => Err(Refusal::new(
            "a_link",
            "the path names a link, which is not followed",
        )),
        Some(Standing::Other) => Err(Refusal::new(
            "not_regular",
            "the path names something other than a regular file",
        )),
        Some(Standing::File(_)) => {
            let file = at
                .open(name, libc::O_RDONLY | libc::O_NONBLOCK, 0)
                .map_err(|e| unread(&e))?;
            Ok(Some(
                hashed(file).ok_or_else(|| unread(&"it could not be hashed"))?,
            ))
        }
    }
}

/// The SHA-256 of the regular file at `name`, none where none stands or
/// it is anything else or cannot be read.
fn digest_at(at: &Dir, name: &str) -> Option<String> {
    standing_digest(at, name).ok().flatten()
}

/// **`changed`**, saying what stands now: a file of that SHA-256, or
/// none a page can show (no file, or not a regular one).
fn changed(now: Option<&str>) -> Refusal {
    Refusal::new(
        "changed",
        match now {
            Some(now) => {
                format!("the file changed since it was shown: it now holds SHA-256 {now}")
            }
            None => "the file changed since it was shown: no file it can show stands there now"
                .to_owned(),
        },
    )
}

/// The folder in an agent's folder the prepared state is laid in.
pub const STATE_DIR: &str = "state";

/// **The prepared state laid** (Spec 6.4, Prepare state child 4) in the
/// agent's folder `held`: `state/` made where missing, walked without
/// following a link; each of `heads` laid read-only as `<entry>.json`
/// ([`lay_read_only`]); and every file or link in `state/` that is not
/// `<entry>.json` of an entry `live` names removed, a staging name left by
/// a laying cut short among them. A folder in it is left as it stands.
/// The ask's members are checked before (`run::Runner::lay_state`).
/// Answers the files written and removed; refused `unreadable` where the
/// folder cannot be laid.
pub(crate) fn lay_state(
    held: &Dir,
    live: &[String],
    heads: &[super::asks::StateFile],
) -> Result<(u64, u64), Refusal> {
    let failed = |e: &dyn std::fmt::Display| {
        Refusal::new(
            "unreadable",
            format!("the prepared state could not be laid: {e}"),
        )
    };
    let at = held
        .walk(Path::new(STATE_DIR), Make::Yes)
        .map_err(|e| failed(&e))?
        .ok_or_else(|| failed(&"its folder was not made"))?;
    let mut written = 0u64;
    for head in heads {
        if lay_read_only(&at, &format!("{}.json", head.entry), head.text.as_bytes())
            .map_err(|e| failed(&e))?
        {
            written += 1;
        }
    }
    let kept: std::collections::BTreeSet<String> =
        live.iter().map(|entry| format!("{entry}.json")).collect();
    let listed = Held::of(&at).ok_or_else(|| failed(&"its folder could not be listed"))?;
    let mut removed = 0u64;
    for name in listed.try_names().map_err(|e| failed(&e))? {
        let Ok(name) = name.into_string() else {
            continue;
        };
        if kept.contains(&name) {
            continue;
        }
        match at.standing(&name).map_err(|e| failed(&e))? {
            Some(Standing::File(_) | Standing::Link) => {
                at.unlink(&name).map_err(|e| failed(&e))?;
                removed += 1;
            }
            Some(Standing::Other) | None => {}
        }
    }
    Ok((written, removed))
}

/// **A planted file in the folder held**, as [`planted`], read through the
/// descriptor the agent's folder was checked on, so the folder checked is
/// the folder a run starts in, whatever its path names by then.
pub(crate) fn planted_in(at: &Dir, names: &[&str]) -> Result<Option<String>, Refusal> {
    for name in names {
        match at.standing(name) {
            Ok(None) => {}
            Ok(Some(_)) => return Ok(Some((*name).to_owned())),
            Err(e) => {
                return Err(Refusal::new(
                    "unreadable",
                    format!("the drafts folder could not be read: {e}"),
                ));
            }
        }
    }
    Ok(None)
}

/// **The most entries and the deepest folder [`planted_within`] reads**:
/// the listing's bounds (Spec 2.17), past which it refuses rather than
/// answer a folder it did not read whole.
pub(crate) const PLANTED_ENTRIES: usize = 4096;
pub(crate) const PLANTED_DEPTH: usize = 16;

/// **A planted name anywhere in an agent's folder** (Spec 2.16, 2.17; the
/// Planner's round 1 on #507): every entry at every depth, read from
/// descriptors and never following a link, its path relative to `at`
/// answered where its name is one of `names`, whatever kind of entry it
/// is, since Claude Code loads a memory file from any folder it reads in.
/// A folder past [`PLANTED_ENTRIES`] entries or [`PLANTED_DEPTH`] deep is
/// refused `unreadable`, so a check never passes a folder it did not read.
/// With `files_only`, an entry neither a file nor a folder, a link among
/// them, is refused `not_a_file`.
pub(crate) fn planted_within(
    at: &Dir,
    names: &[&str],
    files_only: bool,
) -> Result<Option<String>, Refusal> {
    let unreadable = |why: String| Refusal::new("unreadable", why);
    let top =
        Held::of(at).ok_or_else(|| unreadable("the agent's folder could not be opened".into()))?;
    let mut seen = 0usize;
    // **A queued folder is opened at its turn**, from its parent and its
    // name (CodeRabbit on #507), so the walk holds a descriptor for each
    // folder on its way down and not one for every folder it queued.
    let top = std::rc::Rc::new(top);
    let mut stack: Vec<(std::rc::Rc<Held>, Option<CString>, String, usize)> =
        vec![(top, None, String::new(), 0usize)];
    while let Some((parent, name, prefix, depth)) = stack.pop() {
        let held = match name {
            None => parent,
            Some(name) => std::rc::Rc::new(Held(
                parent
                    .open(&name, libc::O_RDONLY | libc::O_DIRECTORY)
                    .ok_or_else(|| unreadable(format!("{prefix} could not be opened")))?,
            )),
        };
        let past = || {
            unreadable(format!(
                "the agent's folder holds more than {PLANTED_ENTRIES} entries, so it was not checked whole for a planted file"
            ))
        };
        let (listed, more) = held
            .try_names_within(PLANTED_ENTRIES - seen)
            .map_err(|e| unreadable(format!("the agent's folder could not be read: {e}")))?;
        if more {
            return Err(past());
        }
        for name in listed {
            seen += 1;
            if seen > PLANTED_ENTRIES {
                return Err(past());
            }
            let text = name.to_string_lossy();
            let rel = if prefix.is_empty() {
                text.to_string()
            } else {
                format!("{prefix}/{text}")
            };
            if names.contains(&text.as_ref()) {
                return Ok(Some(rel));
            }
            // **An entry that cannot be statted fails the check**
            // (CodeRabbit on #507), since a folder among them would go
            // unread; one removed during the walk is passed over.
            let stat = match held.stat_or(&name) {
                Ok(stat) => stat,
                Err(e) if e.raw_os_error() == Some(libc::ENOENT) => continue,
                Err(e) => return Err(unreadable(format!("{rel} could not be read: {e}"))),
            };
            let kind = stat.st_mode & libc::S_IFMT;
            if files_only && kind != libc::S_IFDIR && kind != libc::S_IFREG {
                return Err(Refusal::new(
                    "not_a_file",
                    format!(
                        "{rel} is a link or another entry that is neither a file nor a folder, and the column never runs beside one"
                    ),
                ));
            }
            if kind == libc::S_IFDIR {
                if depth + 1 >= PLANTED_DEPTH {
                    return Err(unreadable(format!(
                        "the agent's folder is more than {PLANTED_DEPTH} folders deep, so it was not checked whole for a planted file"
                    )));
                }
                stack.push((std::rc::Rc::clone(&held), Some(name), rel, depth + 1));
            }
        }
    }
    Ok(None)
}

/// A folder held by its own descriptor, opened from its parent's with
/// `O_NOFOLLOW`, so the walk never resolves a path again or follows a link.
pub(crate) struct Held(pub(crate) OwnedFd);

impl Held {
    /// The drafts folder itself, which may not be a link.
    fn root(root: &Path) -> Option<Held> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(root)
            .ok()?;
        Some(Held(OwnedFd::from(file)))
    }

    /// The folder a held directory is, opened for reading from its own
    /// descriptor (`.`), never by its path.
    pub(crate) fn of(dir: &Dir) -> Option<Held> {
        // SAFETY: `openat` reads the NUL-terminated name and returns a new
        // descriptor or -1; a non-negative one is owned here alone.
        let fd = unsafe {
            libc::openat(
                dir.raw_fd(),
                c".".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        };
        // SAFETY: `fd` was just returned by `openat` and is owned by nothing
        // else.
        (fd >= 0).then(|| Held(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// `name` opened from this folder: `flags` with `O_NOFOLLOW` and
    /// `O_CLOEXEC`.
    pub(crate) fn open(&self, name: &CStr, flags: libc::c_int) -> Option<OwnedFd> {
        // SAFETY: `openat` reads the NUL-terminated name and returns a new
        // descriptor or -1; a non-negative one is owned here alone.
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        // SAFETY: `fd` was just returned by `openat` and is owned by nothing
        // else.
        (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// `name`'s own status, never a link's target.
    pub(crate) fn stat(&self, name: &CStr) -> Option<libc::stat> {
        self.stat_or(name).ok()
    }

    /// [`Held::stat`], or why not, so a caller tells an entry removed
    /// meanwhile (`ENOENT`) from one it may not read.
    pub(crate) fn stat_or(&self, name: &CStr) -> std::io::Result<libc::stat> {
        let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: `fstatat` writes one `stat` into the buffer it is given
        // and reads the NUL-terminated name.
        let done = unsafe {
            libc::fstatat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if done != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fstatat` returned 0, so it filled the buffer.
        Ok(unsafe { stat.assume_init() })
    }

    /// **The folder's names, `.` and `..` left out, or why they could not be
    /// read**, from a duplicate of its descriptor: a duplicate,
    /// an opening or a read that fails is the error, so a caller that acts
    /// on the whole listing (removing what it does not name) never takes a
    /// failure for an empty folder (CodeRabbit on #416).
    pub(crate) fn try_names(&self) -> std::io::Result<Vec<CString>> {
        self.try_names_within(usize::MAX).map(|(names, _)| names)
    }

    /// **At most `most` names, and whether another stands past them**
    /// (CodeRabbit on #507): the folder read no further than its bound
    /// allows, so a folder of any size costs a walk its allowance and one
    /// entry more.
    pub(crate) fn try_names_within(&self, most: usize) -> std::io::Result<(Vec<CString>, bool)> {
        // SAFETY: `fcntl` duplicates the descriptor or returns -1.
        let dup = unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if dup < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fdopendir` takes ownership of `dup` on success.
        let stream = unsafe { libc::fdopendir(dup) };
        if stream.is_null() {
            let failed = std::io::Error::last_os_error();
            // SAFETY: `fdopendir` failed, so `dup` is still ours to close.
            unsafe { libc::close(dup) };
            return Err(failed);
        }
        let mut names = Vec::new();
        let mut more = false;
        loop {
            // SAFETY: `errno` is this thread's; cleared so a null from
            // `readdir` tells its end from its failure.
            unsafe { *libc::__errno_location() = 0 };
            // SAFETY: `readdir` on a stream `fdopendir` opened; the entry
            // it returns is valid until the next call, and is copied out
            // before it.
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                // SAFETY: read right after the call that set it.
                let errno = unsafe { *libc::__errno_location() };
                if errno != 0 {
                    // SAFETY: the stream is open and closed once.
                    unsafe { libc::closedir(stream) };
                    return Err(std::io::Error::from_raw_os_error(errno));
                }
                break;
            }
            // SAFETY: `d_name` is NUL-terminated within its entry.
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            if name.to_bytes() != b"." && name.to_bytes() != b".." {
                if names.len() >= most {
                    more = true;
                    break;
                }
                names.push(name.to_owned());
            }
        }
        // SAFETY: the stream is open and closed once, closing `dup`.
        unsafe { libc::closedir(stream) };
        Ok((names, more))
    }
}

/// **The folder's regular files**, walked from the folder's own descriptor
/// with `openat` and `O_NOFOLLOW` (Spec 2.16), each by its folder's
/// descriptor, its name and its status, at most [`LISTING_ENTRIES`] entries
/// and [`LISTING_DEPTH`] folders deep, no folder read past what the bound
/// has left. A link is never followed and no path is resolved again. **A
/// queued folder is opened at its turn**, from its parent and its name, so
/// the walk holds a descriptor for each folder on its way down and not one
/// for every folder it queued (#508). What cannot be opened or read is left
/// out and said in the log.
fn walk(top: Option<Held>, mut each: impl FnMut(&Held, &CStr, &str, &libc::stat)) {
    let Some(top) = top else {
        return;
    };
    // An entry removed during the walk is passed over without a word.
    let left_out = |e: std::io::Error| {
        if e.raw_os_error() != Some(libc::ENOENT) {
            tracing::warn!("a drafts listing left out what it could not read: {e}");
        }
    };
    let mut seen = 0usize;
    let mut stack: Vec<(std::rc::Rc<Held>, Option<CString>, String, usize)> =
        vec![(std::rc::Rc::new(top), None, String::new(), 0usize)];
    while let Some((parent, name, prefix, depth)) = stack.pop() {
        let dir = match name {
            None => parent,
            Some(name) => match parent.open(&name, libc::O_RDONLY | libc::O_DIRECTORY) {
                Some(sub) => std::rc::Rc::new(Held(sub)),
                None => {
                    left_out(std::io::Error::last_os_error());
                    continue;
                }
            },
        };
        let (names, more) = match dir.try_names_within(LISTING_ENTRIES - seen) {
            Ok(read) => read,
            Err(e) => {
                left_out(e);
                continue;
            }
        };
        for name in names {
            seen += 1;
            let Ok(text) = name.to_str() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                text.to_owned()
            } else {
                format!("{prefix}/{text}")
            };
            let stat = match dir.stat_or(&name) {
                Ok(stat) => stat,
                Err(e) => {
                    left_out(e);
                    continue;
                }
            };
            match stat.st_mode & libc::S_IFMT {
                libc::S_IFDIR if depth + 1 < LISTING_DEPTH => {
                    stack.push((std::rc::Rc::clone(&dir), Some(name), rel, depth + 1));
                }
                libc::S_IFREG => each(&dir, &name, &rel, &stat),
                _ => {}
            }
        }
        // Past the bound the walk stops, the names read within it listed.
        if more {
            return;
        }
    }
}

fn print_of(stat: &libc::stat) -> Print {
    Print {
        size: u64::try_from(stat.st_size).unwrap_or(0),
        inode: stat.st_ino,
        mtime: stat.st_mtime,
        mtime_nsec: stat.st_mtime_nsec,
        ctime: stat.st_ctime,
        ctime_nsec: stat.st_ctime_nsec,
    }
}

/// **The folder's regular files and their fingerprints** ([`walk`]). What
/// cannot be read is left out: a listing reports what a run wrote and
/// decides nothing.
pub fn listing(root: &Path) -> Listing {
    listing_at(root, None)
}

/// The top a walk starts at: the folder held where there is one, so a run's
/// files are found in the folder it ran in, else the path.
fn top(root: &Path, held: Option<&Dir>) -> Option<Held> {
    match held {
        Some(dir) => Held::of(dir),
        None => Held::root(root),
    }
}

/// [`listing`] of the folder held where there is one.
pub(crate) fn listing_at(root: &Path, held: Option<&Dir>) -> Listing {
    let mut out = Listing::new();
    walk(top(root, held), |_, _, rel, stat| {
        out.insert(rel.to_owned(), print_of(stat));
    });
    out
}

/// **What a run wrote**: each regular file whose fingerprint is new or
/// changed since `before`, with its size and its SHA-256, each opened from
/// its folder's descriptor without following a link; a file past
/// [`HASH_BOUND`] carries no digest.
pub fn written(root: &Path, before: &Listing) -> Vec<Written> {
    written_at(root, None, before)
}

/// [`written`] in the folder held where there is one.
pub(crate) fn written_at(root: &Path, held: Option<&Dir>, before: &Listing) -> Vec<Written> {
    let mut out = Vec::new();
    walk(top(root, held), |dir, name, rel, stat| {
        let print = print_of(stat);
        if before.get(rel) == Some(&print) {
            return;
        }
        let sha256 = if print.size <= HASH_BOUND {
            dir.open(name, libc::O_RDONLY | libc::O_NONBLOCK)
                .and_then(|fd| hashed(std::fs::File::from(fd)))
        } else {
            None
        };
        out.push(Written {
            path: rel.to_owned(),
            size: print.size,
            sha256,
        });
    });
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// An opened file's SHA-256, where it is a regular file within the bound.
pub(crate) fn hashed(mut file: std::fs::File) -> Option<String> {
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut read = 0u64;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        read += n as u64;
        if read > HASH_BOUND {
            return None;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex(&hasher.finalize()))
}

/// Lower-case hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod write_tests {
    use super::*;

    fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    /// The folder's names, sorted.
    fn names(root: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        out.sort();
        out
    }

    /// `write_pair_file` with a second writer run between the staging
    /// file's flush and the rename.
    fn with_writer(
        at: &Dir,
        expected: &Expected,
        writer: impl FnMut() + 'static,
    ) -> Result<(Option<String>, String), Refusal> {
        BEFORE_RENAME.with(|h| *h.borrow_mut() = Some(Box::new(writer)));
        let out = write_pair_file(at, "put_turn.py", b"mine\n", expected);
        BEFORE_RENAME.with(|h| *h.borrow_mut() = None);
        out
    }

    /// **A writer between the check and the rename is never overwritten**:
    /// over a digest, the file the second writer left is swapped back and
    /// the write refused `changed`, naming its bytes; over `absent`, a file
    /// made meanwhile stands. Neither leaves a staging file.
    ///
    /// Perturbation (measured 2026-12-12): rename plainly over the name
    /// after the early check (the order before the round on #440), and
    /// both writes land over the second writer's bytes.
    #[test]
    fn a_writer_between_the_check_and_the_rename_is_never_overwritten() {
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_owned();
        let at = root_dir(&root).unwrap();
        let file = root.join("put_turn.py");

        std::fs::write(&file, b"shown\n").unwrap();
        let theirs = file.clone();
        let refused = with_writer(&at, &Expected::Holding(sha(b"shown\n")), move || {
            std::fs::write(&theirs, b"theirs\n").unwrap()
        })
        .unwrap_err();
        assert_eq!(refused.word, "changed", "{}", refused.message);
        assert!(
            refused.message.contains(&sha(b"theirs\n")),
            "{}",
            refused.message
        );
        assert_eq!(std::fs::read(&file).unwrap(), b"theirs\n");
        assert_eq!(names(&root), ["put_turn.py"]);

        std::fs::remove_file(&file).unwrap();
        let theirs = file.clone();
        let refused = with_writer(&at, &Expected::Absent, move || {
            std::fs::write(&theirs, b"made\n").unwrap()
        })
        .unwrap_err();
        assert_eq!(refused.word, "changed", "{}", refused.message);
        assert_eq!(std::fs::read(&file).unwrap(), b"made\n");
        assert_eq!(names(&root), ["put_turn.py"]);

        // With no second writer, both land.
        let (previous, now) = with_writer(&at, &Expected::Holding(sha(b"made\n")), || {}).unwrap();
        assert_eq!(previous, Some(sha(b"made\n")));
        assert_eq!(now, sha(b"mine\n"));
        assert_eq!(std::fs::read(&file).unwrap(), b"mine\n");
        std::fs::remove_file(&file).unwrap();
        let (previous, _) = with_writer(&at, &Expected::Absent, || {}).unwrap();
        assert_eq!(previous, None);
        assert_eq!(std::fs::read(&file).unwrap(), b"mine\n");
        assert_eq!(names(&root), ["put_turn.py"]);
    }

    /// **A third writer between the two swaps is kept**: the file it put
    /// at the name lands at the staging name at the swap back, and is
    /// kept and named, never removed; the file the second writer left is
    /// back at the name.
    ///
    /// Perturbation (measured 2026-12-12): remove the staging name after
    /// any swap back, and the third writer's file is gone.
    #[test]
    fn a_third_writer_between_the_swaps_is_kept() {
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_owned();
        let at = root_dir(&root).unwrap();
        let file = root.join("put_turn.py");
        std::fs::write(&file, b"shown\n").unwrap();
        let (second, third) = (file.clone(), root.clone());
        BETWEEN_SWAPS.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                std::fs::write(third.join("c.tmp"), b"third\n").unwrap();
                std::fs::rename(third.join("c.tmp"), third.join("put_turn.py")).unwrap();
            }))
        });
        let refused = with_writer(&at, &Expected::Holding(sha(b"shown\n")), move || {
            std::fs::write(&second, b"second\n").unwrap()
        })
        .unwrap_err();
        BETWEEN_SWAPS.with(|h| *h.borrow_mut() = None);
        assert_eq!(refused.word, "changed", "{}", refused.message);
        assert!(
            refused.message.contains("kept at .put_turn.py.writing."),
            "{}",
            refused.message
        );
        assert_eq!(std::fs::read(&file).unwrap(), b"second\n");
        let kept: Vec<String> = names(&root)
            .into_iter()
            .filter(|n| n.starts_with(".put_turn.py.writing."))
            .collect();
        assert_eq!(kept.len(), 1, "{:?}", names(&root));
        assert_eq!(std::fs::read(root.join(&kept[0])).unwrap(), b"third\n");
    }

    /// A link at the name is refused before any staging file is made.
    #[test]
    fn a_link_at_the_name_is_refused_and_left() {
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_owned();
        std::os::unix::fs::symlink("elsewhere.py", root.join("put_turn.py")).unwrap();
        let at = root_dir(&root).unwrap();
        let refused = write_pair_file(&at, "put_turn.py", b"x", &Expected::Absent).unwrap_err();
        assert_eq!(refused.word, "a_link");
        assert_eq!(names(&root), ["put_turn.py"]);
    }
}
