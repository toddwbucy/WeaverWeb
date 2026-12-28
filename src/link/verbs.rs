//! The register verbs (Spec section 8), subcommands of the `weaver-web`
//! binary the operator runs on the server: `authority init` and `rotate`,
//! `register`, `revoke` and `rotate`. Each answers one JSON object on
//! stdout with the exit status agreeing, the shape `weaver-admin` uses, so
//! the install script and the operator read one convention.
//!
//! **A verb reaches a running server's live connection through the store.**
//! The verb is the operator's own process and the listener is the server's;
//! the revoking transaction takes the row's lock, which admission and
//! teardown also take, and raises a notification the listener hears and
//! closes on. A second channel between the two processes would be a second
//! thing to configure and secure for one message the store already carries.
//! See the module header of `link`.
//!
//! **Every verb that mints or replaces the authority holds the authority
//! lock across its store transaction and its file switch**, a session-level
//! advisory lock on the store (`AUTHORITY_LOCK_KEY`), so a registration
//! cannot mint under an authority a concurrent rotation is retiring. A verb
//! that mints checks, inside the lock, that the authority it loaded is the
//! one on disk before it commits a fingerprint.
//!
//! **No verb writes into a repository's tree.** The client configs go to
//! the path the operator names, and the authority to the directory the
//! server's config names.
//!
//! **Every verb that acts is audited as the host's** (Spec 2.13), through
//! the store's one writer: a first record written before the verb acts,
//! naming the host's `--author` claim, its target and the verb, and an
//! outcome record naming it once the verb has answered. **A verb whose first
//! record cannot be written does not act**, and answers why. Each verb's act
//! sits in a function of its own between `first_record` and `with_outcome`,
//! so every answer after the first record passes through the outcome.

use crate::config::ServerConfig;
use crate::link::authority::{Authority, ClientCredential, fingerprint};
use crate::link::frames::Plane;
use crate::link::register::{Agent, AuthorityLock, CredentialState};
use crate::store::Store;
use crate::store::audit::{Principal, Target};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A verb's answer: the object, and whether the exit status is success.
pub struct Answer {
    pub value: Value,
    pub ok: bool,
}

pub(crate) fn refused(verb: &str, error: impl std::fmt::Display) -> Answer {
    Answer {
        value: json!({ "verb": verb, "ok": false, "error": error.to_string() }),
        ok: false,
    }
}

/// **The first record, written before the verb acts**, or the verb's
/// refusal where it cannot be written: a verb never acts unaudited.
///
/// **A host's `--author` claim of a person's identity is refused here**,
/// before any record is written, for every host command (the register
/// verbs and the identity commands alike all pass through): an author in
/// the whole `pe-` shape resolves as that person (Spec 3.2), and an
/// identity is never a claim, so a stored `pe-` author can only have come
/// from a person's session. A claim merely starting `pe-` stays a claim.
pub(crate) async fn first_record(
    store: &Store,
    verb: &str,
    author: Option<&str>,
    target: Target<'_>,
) -> Result<String, Answer> {
    if let Some(author) = author
        && crate::store::identity::is_person_id(author)
    {
        return Err(refused(
            verb,
            format!(
                "--author {author} has the shape of a person's identity, and an identity is never a claim: a person's identity is written as an author by their session alone"
            ),
        ));
    }
    store
        .audit_first(Principal::Host { author }, target, verb)
        .await
        .map_err(|e| {
            refused(
                verb,
                format!(
                    "the audit's first record could not be written, so nothing was done: {e:#}"
                ),
            )
        })
}

/// **The outcome record, naming the first**, once the verb has answered:
/// `ok` or `failed`, as the answer is. The answer names the first record.
/// An outcome that cannot be written leaves the first record standing
/// without its second, which is how the audit shows an act whose outcome
/// never came, and the answer says so; the act stands as it answered.
pub(crate) async fn with_outcome(store: &Store, first: String, mut answer: Answer) -> Answer {
    if let Err(e) = store.audit_outcome(&first, answer.ok).await {
        answer.value["audit_outcome"] =
            Value::String(format!("the outcome record could not be written: {e:#}"));
    }
    answer.value["audit"] = Value::String(first);
    answer
}

/// **The outcome of an act whose `ok` outcome committed with it**
/// (`store::commit`): the host's identity commands and `revoke`, each one
/// store transaction. Only an act that did not land has its `failed`
/// outcome written here, after it.
pub(crate) async fn with_landed_outcome(
    store: &Store,
    first: String,
    mut answer: Answer,
    unknown: bool,
) -> Answer {
    // **An unknown outcome is left unwritten**, so a later read of the
    // audit can still settle the act (`store::commit`).
    if !answer.ok
        && !unknown
        && let Err(e) = store.audit_outcome(&first, false).await
    {
        answer.value["audit_outcome"] =
            Value::String(format!("the outcome record could not be written: {e:#}"));
    }
    answer.value["audit"] = Value::String(first);
    answer
}

/// `authority init`: create the server's authority once, audited as the
/// host's: the store is reached first, and a store that cannot be reached
/// or cannot take the first record refuses before anything is written.
pub async fn authority_init(
    store: &Store,
    cfg: &ServerConfig,
    sans: &[String],
    author: Option<&str>,
) -> Answer {
    let first = match first_record(store, "authority init", author, Target::Authority).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = match Authority::init(&cfg.authority_dir, &cfg.server_name, sans) {
        Ok(authority) => Answer {
            value: json!({
                "verb": "authority init",
                "ok": true,
                "fingerprint": authority.fingerprint(),
                "server_name": cfg.server_name,
            }),
            ok: true,
        },
        Err(e) => refused("authority init", format!("{e:#}")),
    };
    with_outcome(store, first, answer).await
}

/// **`authority seal-key`**: the Hugging Face token's seal key written
/// beside an authority made before `authority init` wrote one (Spec 2.15),
/// audited as the host's like `authority init`. It refuses where no
/// authority stands and where a key stands already, since a token sealed
/// under it would no longer open. A running server reads the key where it
/// uses it, so no restart is needed. **It writes under the authority
/// lock**, taken before its first record as `authority rotate` takes it and
/// held until the key is synced: a rotation reads the key that stands into
/// the set it stages and switches that set in under the lock, so a key
/// written beside the live set in between would be retired with it, and a
/// token sealed under it would no longer open.
pub async fn authority_seal_key(store: &Store, cfg: &ServerConfig, author: Option<&str>) -> Answer {
    const VERB: &str = "authority seal-key";
    let lock = match store.authority_lock().await {
        Ok(lock) => lock,
        Err(e) => {
            return refused(
                VERB,
                format!("the authority lock could not be taken: {e:#}"),
            );
        }
    };
    let first = match first_record(store, VERB, author, Target::Authority).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = match crate::hugging_face::seal::write_beside(&cfg.authority_dir) {
        Ok(()) => Answer {
            value: json!({ "verb": VERB, "ok": true }),
            ok: true,
        },
        Err(e) => refused(VERB, format!("{e:#}")),
    };
    drop(lock);
    with_outcome(store, first, answer).await
}

/// `authority rotate`: every credential revoked, then a new authority,
/// since every client config pinned the old certificate. **The store first
/// and the files second, under the authority lock**: a failure at either
/// step leaves a state the operator can read and re-run from, every
/// credential revoked under the old authority or under the new, where the
/// other order could leave the files replaced with every old credential
/// still live, the running server serving them and a restart stranding
/// every connector. The lock keeps a concurrent registration from minting
/// under the authority being retired.
pub async fn authority_rotate(
    store: &Store,
    cfg: &ServerConfig,
    sans: &[String],
    author: Option<&str>,
) -> Answer {
    let mut lock = match store.authority_lock().await {
        Ok(lock) => lock,
        Err(e) => {
            return refused(
                "authority rotate",
                format!("the authority lock could not be taken: {e:#}"),
            );
        }
    };
    // The set the revocation is about to select, captured first, so a lost
    // answer is read back against it: a credential registered in between
    // is another fingerprint and does not confuse the answer, and the
    // reconciliation after the switch catches it anyway.
    let selected = match Store::live_fingerprints_on(lock.connection()).await {
        Ok(selected) => selected,
        Err(e) => {
            return refused(
                "authority rotate",
                format!("the register could not be read: {e:#}"),
            );
        }
    };
    let first = match first_record(store, "authority rotate", author, Target::Authority).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = rotate_the_authority(store, cfg, sans, author, &mut lock, &selected, &first).await;
    with_outcome(store, first, answer).await
}

/// `authority rotate`'s act, under the lock and after its first record.
async fn rotate_the_authority(
    store: &Store,
    cfg: &ServerConfig,
    sans: &[String],
    author: Option<&str>,
    lock: &mut AuthorityLock,
    selected: &[String],
    first: &str,
) -> Answer {
    // **The rotation's first record names each retirement** (Spec 2.17;
    // migration `0086`), so every agent's open requests end `dropped` in
    // the revocation's write.
    let retired = match Store::revoke_every_credential_on(lock.connection(), author, Some(first))
        .await
    {
        Ok(retired) => Some(retired),
        Err(e) => {
            // A commit's outcome is unknown until it is read back: any of
            // the selected credentials left live means the revocation did
            // not land.
            match store.any_live_among(selected).await {
                Ok(false) => None,
                Ok(true) => {
                    return refused(
                        "authority rotate",
                        format!(
                            "the credentials could not be revoked, so the authority was not replaced; nothing changed, re-run when the store answers: {e:#}"
                        ),
                    );
                }
                Err(read) => {
                    return refused(
                        "authority rotate",
                        format!(
                            "{e:#}; and whether the revocation landed could not be read back ({read:#}); nothing of the authority changed, re-run when the store answers"
                        ),
                    );
                }
            }
        }
    };
    // The lock's session is checked right before the switch; the window
    // between this ping and the rename is one round trip and is accepted.
    if let Err(e) = lock.ping().await {
        return refused(
            "authority rotate",
            format!(
                "every credential is revoked but the authority was not replaced: {e:#}; re-run"
            ),
        );
    }
    let authority = match Authority::rotate(&cfg.authority_dir, &cfg.server_name, sans) {
        Ok(authority) => authority,
        Err(e) => {
            return refused(
                "authority rotate",
                format!(
                    "every credential is revoked but the authority could not be replaced and the old one stands; re-run to replace it: {e:#}"
                ),
            );
        }
    };
    // **The reconciliation that makes the lock's loss harmless rather than
    // merely unlikely**: the switch ran after the last ping, so a session
    // lost during it could have let a racing registration verify the old
    // authority and commit a credential it signed. Every credential records
    // its signer, so after the switch, still under the lock, whatever was
    // not signed by the new authority is revoked; the count is zero unless
    // the race happened.
    if let Err(e) = lock.ping().await {
        return refused(
            "authority rotate",
            format!(
                "the authority is replaced ({}) but the lock's session was lost before the reconciliation: {e:#}; re-run, which revokes anything signed by another authority",
                authority.fingerprint()
            ),
        );
    }
    let stranded = match Store::revoke_credentials_not_signed_by_on(
        lock.connection(),
        &authority.fingerprint(),
        author,
        Some(first),
    )
    .await
    {
        Ok(n) => n,
        Err(e) => {
            return refused(
                "authority rotate",
                format!(
                    "the authority is replaced ({}) but the reconciliation did not land: {e:#}; re-run, which revokes anything signed by another authority",
                    authority.fingerprint()
                ),
            );
        }
    };
    Answer {
        value: json!({
            "verb": "authority rotate",
            "ok": true,
            "fingerprint": authority.fingerprint(),
            "agents_retired": retired,
            "stranded_credentials_revoked": stranded,
            "note": "every credential is revoked: re-register each agent, and restart the server so it loads the new authority",
        }),
        ok: true,
    }
}

/// The client config a connector reads, one per plane: its own
/// certificate (its key is a file of its own, which `key_file` names once
/// the install lays it), the server's certificate, the server's link address and
/// the name it is verified under, the agent's name, its row's identity,
/// and the plane.
pub(crate) fn client_config(
    cfg: &ServerConfig,
    authority: &Authority,
    agent_id: &str,
    agent_name: &str,
    plane: Plane,
    credential: &ClientCredential,
) -> String {
    let mut table = toml::Table::new();
    // **Each plane dials its own door** (Spec 8): gate-con the data door's
    // address, admin-con the management door's.
    let server = match plane {
        Plane::Gate => cfg.gate_address(),
        Plane::Admin => cfg.link_address(),
    };
    table.insert("server".into(), server.into());
    // The name the server's certificate was minted for, which is what the
    // connector verifies, and not the config's, which could have moved.
    table.insert(
        "server_name".into(),
        authority.server_name().to_owned().into(),
    );
    table.insert("agent".into(), agent_name.into());
    // **The config names its row by identity** (Spec 8): the name is not
    // unique across boxes, and a re-installed config is held to the row
    // the connector started for by this member, which rotation keeps.
    table.insert("agent_id".into(), agent_id.into());
    table.insert("plane".into(), plane.as_str().into());
    table.insert(
        "server_certificate".into(),
        authority.certificate_pem().to_owned().into(),
    );
    table.insert(
        "certificate".into(),
        credential.certificate_pem.clone().into(),
    );
    format!(
        "# Written by `weaver-web register` on {}. This connector's key is a file of its\n\
         # own, handed over beside this config: keep it on the agent's box and never in a\n\
         # repository.\n{}{}",
        chrono::Utc::now().format("%Y-%m-%d"),
        toml::to_string(&table).expect("a table of strings serializes"),
        box_facts(plane)
    )
}

/// **The box's facts a connector needs, as commented placeholders**: the
/// install fills them on the box, since the server knows none of them and
/// none has a default. The admin plane's bounds are named with their
/// defaults, to be raised where the box's own bounds are.
fn box_facts(plane: Plane) -> &'static str {
    match plane {
        Plane::Gate => {
            "\n# The box's facts, added on the box by the install:\n\
             # key_file = \"<this connector's key file, absolute>\"\n\
             # gate_socket = \"<the agent's gate socket>\"\n"
        }
        Plane::Admin => {
            "\n# The box's facts, added on the box by the install:\n\
             # key_file = \"<this connector's key file, absolute>\"\n\
             # admin_socket = \"<the weaver-admin service's socket, absolute>\"\n\
             # verb_bound_secs = 960    # past the box's load bound\n\
             # stop_grace_secs = 1080   # the load bound, the unload bound and a margin\n"
        }
    }
}

/// **An agent's config directory, `<out>/<box>/<name>/`, held by
/// descriptor.** `--out` is canonicalized and opened, then each of the box
/// and the name directory is opened relative to its parent with
/// `O_NOFOLLOW` (created with `mkdirat` at 0700 where absent), and every
/// later create, rename and unlink is relative to the final directory's
/// descriptor, so a symlink at any component below `--out` refuses at the
/// open and nothing swapped in after the open is followed: there is no
/// check-then-open gap. An ancestor of `--out` above its canonical path is
/// the operator's filesystem and is out of scope. **The box and the name
/// directory must be the invoking user's and writable by nobody else**:
/// a shared `--out` lets another party pre-create the predictable
/// directory writable, and then swap an entry under it between the staging
/// and the publish, so each is checked by its descriptor once opened and
/// refused otherwise, naming what was found. The directories are nested
/// rather than joined into one name, since a joined name is not injective
/// and a collision would overwrite another agent's keys.
pub(super) struct ConfigDir {
    fd: std::os::fd::OwnedFd,
    display: PathBuf,
}

const GATE_CONFIG: &str = "gate-con.toml";
const ADMIN_CONFIG: &str = "admin-con.toml";
// **Each connector's key is a file of its own** (the brief of 2026-11-27,
// child 6), beside its config.
const GATE_KEY: &str = "gate-con.key";
const ADMIN_KEY: &str = "admin-con.key";
/// The four files a pair is, in the order they are staged and published:
/// **each plane's key before its config**, so a failure between two renames
/// never leaves a config standing without the key it names, nor, on a
/// rotation, a new certificate beside the old key.
const ENTRIES: [&str; 4] = [GATE_KEY, GATE_CONFIG, ADMIN_KEY, ADMIN_CONFIG];
const STAGING: &str = ".staging";

fn staging(entry: &str) -> String {
    format!("{entry}{STAGING}")
}

/// The `*at` calls the config directory is used through.
mod at {
    use std::ffi::{CString, OsStr};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;

    fn c(name: impl AsRef<OsStr>) -> io::Result<CString> {
        CString::new(name.as_ref().as_bytes()).map_err(|_| io::Error::other("a path with a NUL"))
    }

    fn parent_fd(parent: Option<&OwnedFd>) -> libc::c_int {
        parent.map_or(libc::AT_FDCWD, |p| p.as_raw_fd())
    }

    /// Open a directory, following no symlink.
    pub fn open_dir(parent: Option<&OwnedFd>, name: impl AsRef<OsStr>) -> io::Result<OwnedFd> {
        let name = c(name)?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: a valid descriptor or AT_FDCWD, a NUL-terminated path, and
        // the result owned below.
        let fd = unsafe { libc::openat(parent_fd(parent), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a descriptor this call just opened and nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// Open a directory under its parent, creating it at 0700 where absent.
    pub fn open_or_create_dir(parent: &OwnedFd, name: &str) -> io::Result<OwnedFd> {
        match open_dir(Some(parent), name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let c_name = c(name)?;
                // SAFETY: a valid descriptor and a NUL-terminated name.
                if unsafe { libc::mkdirat(parent.as_raw_fd(), c_name.as_ptr(), 0o700) } < 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(e);
                    }
                }
                open_dir(Some(parent), name)
            }
            other => other,
        }
    }

    /// Create a file new, following no symlink, at 0600.
    pub fn create_new(dir: &OwnedFd, name: &str) -> io::Result<std::fs::File> {
        let name = c(name)?;
        let flags =
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: a valid descriptor, a NUL-terminated name, and the mode
        // O_CREAT takes.
        let fd =
            unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o600 as libc::c_uint) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a descriptor this call just opened and nothing else owns.
        Ok(std::fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    /// Rename within the directory, replacing an existing entry only where
    /// asked.
    pub fn rename(dir: &OwnedFd, from: &str, to: &str, replace: bool) -> io::Result<()> {
        let (from, to) = (c(from)?, c(to)?);
        // SAFETY: a valid descriptor and two NUL-terminated names.
        let r = if replace {
            unsafe { libc::renameat(dir.as_raw_fd(), from.as_ptr(), dir.as_raw_fd(), to.as_ptr()) }
        } else {
            unsafe {
                libc::renameat2(
                    dir.as_raw_fd(),
                    from.as_ptr(),
                    dir.as_raw_fd(),
                    to.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
        };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn fstat(fd: libc::c_int) -> io::Result<libc::stat> {
        // SAFETY: a valid descriptor and a zeroed stat buffer the call fills.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd, &mut st) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(st)
    }

    fn fstatat_nofollow(dir: &OwnedFd, name: &str) -> io::Result<libc::stat> {
        let name = c(name)?;
        // SAFETY: a valid descriptor, a NUL-terminated name, and a zeroed
        // stat buffer the call fills.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let r = unsafe {
            libc::fstatat(
                dir.as_raw_fd(),
                name.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(st)
    }

    /// The owner and the permission bits of an open descriptor.
    pub fn owner_and_mode(fd: &OwnedFd) -> io::Result<(libc::uid_t, libc::mode_t)> {
        let st = fstat(fd.as_raw_fd())?;
        Ok((st.st_uid, st.st_mode & 0o7777))
    }

    /// The device and inode behind an open descriptor.
    pub fn identity(file: &impl AsRawFd) -> io::Result<(u64, u64)> {
        let st = fstat(file.as_raw_fd())?;
        Ok((st.st_dev, st.st_ino))
    }

    /// An entry of the directory held as it stands, following no symlink and
    /// reading nothing: while the descriptor lives its inode is not reused.
    pub fn hold(dir: &OwnedFd, name: &str) -> io::Result<OwnedFd> {
        let name = c(name)?;
        let flags = libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: a valid descriptor and a NUL-terminated name.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a descriptor this call just opened and nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// The device and inode of an entry in the directory, following no
    /// symlink.
    pub fn identity_at(dir: &OwnedFd, name: &str) -> io::Result<(u64, u64)> {
        let st = fstatat_nofollow(dir, name)?;
        Ok((st.st_dev, st.st_ino))
    }

    /// Whether the entry in the directory is a regular file, following no
    /// symlink; `None` where there is no entry.
    pub fn regular(dir: &OwnedFd, name: &str) -> io::Result<Option<bool>> {
        match fstatat_nofollow(dir, name) {
            Ok(st) => Ok(Some(st.st_mode & libc::S_IFMT == libc::S_IFREG)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Read a file in the directory, following no symlink.
    pub fn read(dir: &OwnedFd, name: &str) -> io::Result<String> {
        let name = c(name)?;
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: a valid descriptor and a NUL-terminated name.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a descriptor this call just opened and nothing else owns.
        let mut file = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        let mut content = String::new();
        std::io::Read::read_to_string(&mut file, &mut content)?;
        Ok(content)
    }

    /// Flush the directory's entries to disk, so the names of files
    /// created or renamed under it survive a power loss.
    pub fn fsync(dir: &OwnedFd) -> io::Result<()> {
        // SAFETY: a valid descriptor.
        if unsafe { libc::fsync(dir.as_raw_fd()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn unlink(dir: &OwnedFd, name: &str) -> io::Result<()> {
        let name = c(name)?;
        // SAFETY: a valid descriptor and a NUL-terminated name.
        if unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), 0) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Whether an entry of any kind stands in the directory.
    pub fn exists(dir: &OwnedFd, name: &str) -> io::Result<bool> {
        match fstatat_nofollow(dir, name) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

// A symlink opened with O_NOFOLLOW answers ELOOP, and one opened with O_DIRECTORY
// besides answers ENOTDIR on Linux; both are refused the same way, and the entry is
// asked (without following) which it was so the answer names the symlink.
fn describe(path: &Path, e: std::io::Error) -> anyhow::Error {
    let is_symlink = || std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    match e.raw_os_error() {
        Some(libc::ELOOP) => anyhow::anyhow!(
            "{} is a symlink, and a config is written under no symlink",
            path.display()
        ),
        Some(libc::ENOTDIR) if is_symlink() => anyhow::anyhow!(
            "{} is a symlink, and a config is written under no symlink",
            path.display()
        ),
        Some(libc::ENOTDIR) => anyhow::anyhow!("{} is not a directory", path.display()),
        _ => anyhow::anyhow!("opening {}: {e}", path.display()),
    }
}

/// The directory behind the descriptor is owned by the invoking user and
/// carries no group or other write bit; otherwise the refusal says what
/// was found.
fn private(fd: &std::os::fd::OwnedFd, path: &Path) -> anyhow::Result<()> {
    let (uid, mode) =
        at::owner_and_mode(fd).map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
    // SAFETY: geteuid takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    if uid != me {
        anyhow::bail!(
            "{} is owned by uid {uid}, not the invoking uid {me}; a config is written under no directory another party owns",
            path.display()
        );
    }
    if mode & 0o022 != 0 {
        anyhow::bail!(
            "{} has mode {mode:04o}, writable by group or others; a config is written under no directory another party could write",
            path.display()
        );
    }
    Ok(())
}

impl ConfigDir {
    pub(super) fn open(out: &Path, r#box: &str, name: &str) -> anyhow::Result<Self> {
        let out = std::fs::canonicalize(out)
            .map_err(|e| anyhow::anyhow!("resolving {}: {e}", out.display()))?;
        let out_fd = at::open_dir(None, out.as_os_str()).map_err(|e| describe(&out, e))?;
        let box_display = out.join(r#box);
        let box_fd =
            at::open_or_create_dir(&out_fd, r#box).map_err(|e| describe(&box_display, e))?;
        private(&box_fd, &box_display)?;
        let display = box_display.join(name);
        let fd = at::open_or_create_dir(&box_fd, name).map_err(|e| describe(&display, e))?;
        private(&fd, &display)?;
        Ok(Self { fd, display })
    }

    /// **The agent's directory as it stands, read and never made**: `None`
    /// where the box's directory or the agent's under it does not exist,
    /// so a verb inspects before its first record without creating
    /// anything. The checks are `open`'s, on what is already there.
    pub(super) fn inspect(out: &Path, r#box: &str, name: &str) -> anyhow::Result<Option<Self>> {
        let out = std::fs::canonicalize(out)
            .map_err(|e| anyhow::anyhow!("resolving {}: {e}", out.display()))?;
        let out_fd = at::open_dir(None, out.as_os_str()).map_err(|e| describe(&out, e))?;
        let existing =
            |parent: &std::os::fd::OwnedFd, entry: &str, display: &Path| match at::open_dir(
                Some(parent),
                entry,
            ) {
                Ok(fd) => Ok(Some(fd)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(describe(display, e)),
            };
        let box_display = out.join(r#box);
        let Some(box_fd) = existing(&out_fd, r#box, &box_display)? else {
            return Ok(None);
        };
        private(&box_fd, &box_display)?;
        let display = box_display.join(name);
        let Some(fd) = existing(&box_fd, name, &display)? else {
            return Ok(None);
        };
        private(&fd, &display)?;
        Ok(Some(Self { fd, display }))
    }

    fn has(&self, entry: &str) -> anyhow::Result<bool> {
        at::exists(&self.fd, entry)
            .map_err(|e| anyhow::anyhow!("reading {}: {e}", self.display.join(entry).display()))
    }

    fn path(&self, entry: &str) -> PathBuf {
        self.display.join(entry)
    }
}

// A test's lever on the staging write: the write after the create fails
// once, on the thread that set it.
#[cfg(test)]
thread_local! {
    pub(super) static FAIL_STAGE_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Write one staged config under the directory's descriptor: **created new,
/// following no symlink**, mode 0600, fully written and synced, answering
/// the file written, still open, so the publish can check it renames that
/// file. An existing entry of any kind at the staging name
/// refuses, since a symlink there would let a privileged register write a
/// minted key where another owner can read it; a staging file a crashed
/// run left behind is moved aside by the operator. A write or sync that
/// fails after the create unlinks the entry, so the partial file does not
/// refuse every retry as an entry that already exists.
fn stage_file(dir: &ConfigDir, entry: &str, content: &str) -> anyhow::Result<std::os::fd::OwnedFd> {
    use std::io::Write;
    let mut file = at::create_new(&dir.fd, entry).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            anyhow::anyhow!(
                "{} already exists and a staging file is never written over an entry; move it aside",
                dir.path(entry).display()
            )
        } else {
            describe(&dir.path(entry), e)
        }
    })?;
    let written = (|| -> std::io::Result<()> {
        #[cfg(test)]
        if FAIL_STAGE_WRITE.with(|f| f.replace(false)) {
            return Err(std::io::Error::other("a test fault made the write fail"));
        }
        file.write_all(content.as_bytes())?;
        file.sync_all()
    })();
    written.map(|()| file.into()).map_err(|e| {
        let _ = at::unlink(&dir.fd, entry);
        anyhow::anyhow!(
            "writing {}: {e}; the partial file is removed",
            dir.path(entry).display()
        )
    })
}

/// The four files of a pair staged under the agent's directory and not
/// yet in place, each connector's config and its key: the authority's
/// staging-then-publish shape reused. The store commits between the staging
/// and the publish, so a store failure discards the staged files and a
/// publish failure says exactly which file stands where. Every step is
/// relative to the directory's descriptor, and **the publish renames the
/// inode it staged**: the entry is read without following immediately
/// before each rename and refused where its device and inode are not the
/// staged file's, a tripwire behind the directory check for an entry
/// swapped in between the staging and the publish. **Each staged file is held
/// open until then**, since a file system may give a removed file's inode
/// number to the next one made, and the swapped entry would pass for it
/// (measured 2026-12-28 on the first run on another file system).
pub(super) struct Staged {
    dir: ConfigDir,
    /// The gate config's staging path and final path, for the answers.
    gate: (PathBuf, PathBuf),
    admin: (PathBuf, PathBuf),
    /// Each staged file, held, in `ENTRIES`' order.
    held: Vec<std::os::fd::OwnedFd>,
}

/// Where a published pair stands: the two configs and the two keys.
#[derive(Debug)]
pub(super) struct Published {
    pub(super) configs: [String; 2],
    pub(super) keys: [String; 2],
}

impl Staged {
    pub(super) fn discard(&self) {
        for entry in ENTRIES {
            let _ = at::unlink(&self.dir.fd, &staging(entry));
        }
    }

    /// The entry at the staging name is still the file staged.
    fn still_staged(&self, staging: &str, held: &std::os::fd::OwnedFd) -> anyhow::Result<()> {
        let unread = |e| anyhow::anyhow!("reading {}: {e}", self.dir.path(staging).display());
        let staged = at::identity(held).map_err(unread)?;
        let found = at::identity_at(&self.dir.fd, staging).map_err(unread)?;
        if found != staged {
            anyhow::bail!(
                "{} is not the file this run staged (device {} inode {} found, device {} inode {} staged); it is not published",
                self.dir.path(staging).display(),
                found.0,
                found.1,
                staged.0,
                staged.1
            );
        }
        Ok(())
    }

    /// Rename the four into place, replacing an existing file only for a
    /// rotation of the agent's own. A failure names what stands published
    /// and what stands staged.
    pub(super) fn publish(self, replace: bool) -> anyhow::Result<Published> {
        let standing = |done: usize| {
            let published: Vec<String> = ENTRIES[..done]
                .iter()
                .map(|e| self.dir.path(e).display().to_string())
                .collect();
            let staged: Vec<String> = ENTRIES[done..]
                .iter()
                .map(|e| self.dir.path(&staging(e)).display().to_string())
                .collect();
            format!(
                "published: [{}]; staged: [{}]",
                published.join(", "),
                staged.join(", ")
            )
        };
        for (i, entry) in ENTRIES.iter().enumerate() {
            let from = staging(entry);
            self.still_staged(&from, &self.held[i])
                .map_err(|e| anyhow::anyhow!("{e}; {}", standing(i)))?;
            at::rename(&self.dir.fd, &from, entry, replace).map_err(|e| {
                anyhow::anyhow!(
                    "{} could not be renamed to {}: {e}; {}",
                    self.dir.path(&from).display(),
                    self.dir.path(entry).display(),
                    standing(i)
                )
            })?;
        }
        at::fsync(&self.dir.fd).map_err(|e| {
            anyhow::anyhow!(
                "{}, but syncing the directory failed: {e}; the names may not survive a power loss until it is synced",
                standing(ENTRIES.len())
            )
        })?;
        Ok(Published {
            configs: [
                self.gate.1.display().to_string(),
                self.admin.1.display().to_string(),
            ],
            keys: [
                self.dir.path(GATE_KEY).display().to_string(),
                self.dir.path(ADMIN_KEY).display().to_string(),
            ],
        })
    }
}

/// The fingerprint of the certificate a staged config carries.
fn staged_fingerprint(content: &str) -> anyhow::Result<String> {
    let table: toml::Table = content.parse()?;
    let pem = table
        .get("certificate")
        .and_then(|c| c.as_str())
        .ok_or_else(|| anyhow::anyhow!("no certificate in the staged config"))?;
    let der = rustls_pemfile::certs(&mut pem.as_bytes())
        .next()
        .ok_or_else(|| anyhow::anyhow!("no certificate in the staged config"))??;
    Ok(fingerprint(der.as_ref()))
}

/// **What a retained staged pair calls for**, decided by reading alone.
pub(super) enum Retained {
    /// No staged entry stands under the agent's directory.
    None,
    /// A staged pair the register carries, live, for the row named: the
    /// commit an earlier run's lost answer hid, to publish now.
    Publish(Box<Agent>, String, String),
    /// A staged pair this run discards before minting its own, and why: part
    /// of a pair from a run that stopped between its creates or partway
    /// through its publish, or a pair whose commit never landed. The discard is a mutation, so it runs after the
    /// verb's first record (`discard_staged`).
    Discard(&'static str),
}

/// **A retained staged pair is consumed by the retry.** A run whose commit's
/// answer was lost and whose read-back failed too leaves its pair staged,
/// and a retry that minted a fresh pair would be refused by the staged
/// entries. So before minting, a staged pair found under the agent's
/// directory is read for the fingerprints its certificates carry and the
/// register is asked whether the row for this box and name carries both,
/// live: where it does, the pair is the one that commit made live and is
/// published; where it does not, the commit never landed and the pair is
/// discarded for a fresh one. Part of a pair is a run that stopped between
/// its creates, which reached no store, or partway through its publish,
/// whose published files a register then refuses to overwrite; it is
/// discarded. A staged file
/// that is not a config refuses, since it is not this server's. **This
/// reads and decides, and changes nothing**: a verb inspects before its
/// first record, and the discard it may decide runs after.
async fn inspect_retained(
    store: &Store,
    dir: Option<&ConfigDir>,
    r#box: &str,
    name: &str,
) -> anyhow::Result<Retained> {
    let Some(dir) = dir else {
        return Ok(Retained::None);
    };
    let gate_staging = staging(GATE_CONFIG);
    let admin_staging = staging(ADMIN_CONFIG);
    let kind = |entry: &str| -> anyhow::Result<bool> {
        match at::regular(&dir.fd, entry)
            .map_err(|e| anyhow::anyhow!("reading {}: {e}", dir.path(entry).display()))?
        {
            Some(true) => Ok(true),
            Some(false) => anyhow::bail!(
                "{} is not a regular file, and a staging entry is never followed; move it aside",
                dir.path(entry).display()
            ),
            None => Ok(false),
        }
    };
    let mut there = [false; 4];
    for (i, entry) in ENTRIES.iter().enumerate() {
        there[i] = kind(&staging(entry))?;
    }
    if there.iter().all(|t| !t) {
        return Ok(Retained::None);
    }
    if !there.iter().all(|t| *t) {
        return Ok(Retained::Discard(
            "part of a staged pair, from a run that stopped between its creates or partway through its publish",
        ));
    }
    let read = |entry: &str| -> anyhow::Result<String> {
        let content = at::read(&dir.fd, entry)
            .map_err(|e| anyhow::anyhow!("reading {}: {e}", dir.path(entry).display()))?;
        staged_fingerprint(&content).map_err(|e| {
            anyhow::anyhow!(
                "{} is not a config this server staged ({e}); move it aside",
                dir.path(entry).display()
            )
        })
    };
    let (gate_fp, admin_fp) = (read(&gate_staging)?, read(&admin_staging)?);
    match store.agent_by_fingerprint(&gate_fp).await? {
        Some((row, _))
            if row.r#box == r#box
                && row.name == name
                && row.gate.fingerprint.as_deref() == Some(gate_fp.as_str())
                && row.admin.fingerprint.as_deref() == Some(admin_fp.as_str())
                && row.gate.state == CredentialState::Live
                && row.admin.state == CredentialState::Live =>
        {
            Ok(Retained::Publish(Box::new(row), gate_fp, admin_fp))
        }
        _ => Ok(Retained::Discard(
            "a staged pair the register does not carry, from a commit that never landed",
        )),
    }
}

/// **The discard `inspect_retained` decided**, after the verb's first
/// record: both staging entries unlinked, so this run stages its own.
fn discard_staged(dir: &ConfigDir, why: &str) {
    tracing::warn!("{why} under {}; discarded", dir.display.display());
    for entry in ENTRIES {
        let _ = at::unlink(&dir.fd, &staging(entry));
    }
}

/// The retained pair under the directory, as a `Staged` to publish.
fn adopt(dir: ConfigDir) -> anyhow::Result<Staged> {
    let mut held = Vec::with_capacity(ENTRIES.len());
    for entry in ENTRIES {
        let entry = staging(entry);
        held.push(
            at::hold(&dir.fd, &entry)
                .map_err(|e| anyhow::anyhow!("reading {}: {e}", dir.path(&entry).display()))?,
        );
    }
    Ok(Staged {
        gate: (dir.path(&staging(GATE_CONFIG)), dir.path(GATE_CONFIG)),
        admin: (dir.path(&staging(ADMIN_CONFIG)), dir.path(ADMIN_CONFIG)),
        held,
        dir,
    })
}

/// Publish a retained pair the register carries, answering as the verb
/// that staged it would have.
async fn publish_retained(
    verb: &str,
    lock: &mut AuthorityLock,
    dir: ConfigDir,
    row: &Agent,
    gate_fp: &str,
    admin_fp: &str,
    replace: bool,
) -> Answer {
    let staged = match adopt(dir) {
        Ok(s) => s,
        Err(e) => return refused(verb, format!("{e:#}")),
    };
    if let Err(e) = lock.ping().await {
        return refused(
            verb,
            format!(
                "{} stands in the register but its configs stand staged at {} and {}: {e:#}; re-run to publish them",
                row.agent_id,
                staged.gate.0.display(),
                staged.admin.0.display()
            ),
        );
    }
    match staged.publish(replace) {
        Ok(published) => Answer {
            value: json!({
                "verb": verb,
                "ok": true,
                "agent": row.agent_id.as_str(),
                "box": row.r#box,
                "name": row.name,
                "gate_fingerprint": gate_fp,
                "admin_fingerprint": admin_fp,
                "configs": published.configs,
                "keys": published.keys,
                "retired": [],
                "note": "a pair staged by an earlier run whose answer was lost stands in the register; published now",
            }),
            ok: true,
        },
        Err(e) => refused(verb, format!("{e:#}")),
    }
}

pub(crate) fn mint_pair(
    name: &str,
    authority: &Authority,
) -> anyhow::Result<(ClientCredential, ClientCredential)> {
    Ok((
        authority.mint_client(name, Plane::Gate)?,
        authority.mint_client(name, Plane::Admin)?,
    ))
}

pub(super) fn stage_pair(
    cfg: &ServerConfig,
    authority: &Authority,
    dir: ConfigDir,
    agent_id: &str,
    name: &str,
    gate: &ClientCredential,
    admin: &ClientCredential,
) -> anyhow::Result<Staged> {
    // In `ENTRIES`' order.
    let contents = [
        gate.key_pem.clone(),
        client_config(cfg, authority, agent_id, name, Plane::Gate, gate),
        admin.key_pem.clone(),
        client_config(cfg, authority, agent_id, name, Plane::Admin, admin),
    ];
    let mut held = Vec::with_capacity(ENTRIES.len());
    for (i, entry) in ENTRIES.iter().enumerate() {
        match stage_file(&dir, &staging(entry), &contents[i]) {
            Ok(file) => held.push(file),
            // A failure staging one leaves no minted key behind in those
            // staged before it.
            Err(e) => {
                for earlier in &ENTRIES[..i] {
                    let _ = at::unlink(&dir.fd, &staging(earlier));
                }
                return Err(e);
            }
        }
    }
    // The files are synced; the directory holding their names is synced
    // too, before the store commits against them, and again after the
    // publish's renames, since a name is the directory's write and a
    // power loss after the commit would otherwise lose it.
    if let Err(e) = at::fsync(&dir.fd) {
        for entry in ENTRIES {
            let _ = at::unlink(&dir.fd, &staging(entry));
        }
        anyhow::bail!("syncing {}: {e}", dir.display.display());
    }
    Ok(Staged {
        gate: (dir.path(&staging(GATE_CONFIG)), dir.path(GATE_CONFIG)),
        admin: (dir.path(&staging(ADMIN_CONFIG)), dir.path(ADMIN_CONFIG)),
        held,
        dir,
    })
}

/// **The config's server name must be the authority's.** The server
/// presents the certificate minted for the authority's persisted name and
/// the connectors verify it under that name, so a config that moved would
/// strand every registration made after it; serving, registering and
/// rotating refuse until the config is changed back or the authority is
/// rotated for the new name.
pub fn name_agrees(cfg: &ServerConfig, authority: &Authority) -> anyhow::Result<()> {
    if cfg.server_name != authority.server_name() {
        anyhow::bail!(
            "the config's server_name is {} but the authority was minted for {}; change the config back, or rotate the authority for the new name",
            cfg.server_name,
            authority.server_name()
        );
    }
    Ok(())
}

/// **A box is well formed by migration 0010's rule**: `^[A-Za-z0-9_.-]+$`
/// and not `.` or `..`. The register's verbs and the pairing's first frame
/// (Spec 8.2) both read a box by it.
pub fn is_box(r#box: &str) -> bool {
    !r#box.is_empty()
        && r#box != "."
        && r#box != ".."
        && r#box
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-')
}

/// **A box and a name are well formed by the schema's rule, checked here
/// before any filesystem access.** The patterns are migration 0010's,
/// stated once beside them as the same rule: a name is `^[A-Za-z0-9_-]+$`,
/// a box is `^[A-Za-z0-9_.-]+$` and not `.` or `..`. Both name a directory
/// under the operator's output path, so anything with a separator, a
/// traversal or an absolute form must never reach a staging write.
pub fn well_formed(r#box: &str, name: &str) -> anyhow::Result<()> {
    let name_ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !name_ok {
        anyhow::bail!("{name:?} is not a box or a name: a name is letters, digits, _ and -");
    }
    if !is_box(r#box) {
        anyhow::bail!(
            "{box:?} is not a box or a name: a box is letters, digits, _, . and -, and not . or ..",
            box = r#box
        );
    }
    Ok(())
}

/// The authority this verb loaded must be the one on disk, checked inside
/// the authority lock before any fingerprint is committed: a rotation that
/// committed between the load and the lock retired what this verb would
/// mint under.
pub(crate) fn authority_still_stands(
    cfg: &ServerConfig,
    authority: &Authority,
) -> anyhow::Result<()> {
    let on_disk = Authority::load(&cfg.authority_dir)?;
    if on_disk.fingerprint() != authority.fingerprint() {
        anyhow::bail!(
            "the authority was rotated since this verb loaded it ({} on disk, {} loaded); re-run",
            &on_disk.fingerprint()[..12],
            &authority.fingerprint()[..12]
        );
    }
    Ok(())
}

/// `register <box> <name> --out <path>`: the row, the two credentials, and
/// the two client configs. A live row for the same box and name is retired
/// in the same transaction. The configs are checked for before the store
/// is touched, since this verb does not overwrite a config.
pub async fn register(
    store: &Store,
    cfg: &ServerConfig,
    authority: &Authority,
    r#box: &str,
    name: &str,
    out: &Path,
    author: Option<&str>,
) -> Answer {
    if let Err(e) = well_formed(r#box, name) {
        return refused("register", e);
    }
    let mut lock = match store.authority_lock().await {
        Ok(lock) => lock,
        Err(e) => {
            return refused(
                "register",
                format!("the authority lock could not be taken: {e:#}"),
            );
        }
    };
    if let Err(e) = name_agrees(cfg, authority).and_then(|_| authority_still_stands(cfg, authority))
    {
        return refused("register", format!("{e:#}"));
    }
    // Checked inside the lock: two registrations of one box and name run
    // one at a time here, so the second sees the first's published configs
    // rather than racing it to the same directory.
    // **Read, and nothing made, before the first record**: the agent's
    // directory as it stands, the configs that would refuse, and what a
    // retained pair calls for. Creating the directory, discarding a stale
    // pair and staging are mutations, and run after it.
    let existing = match ConfigDir::inspect(out, r#box, name) {
        Ok(existing) => existing,
        Err(e) => return refused("register", format!("{e:#}")),
    };
    if let Some(dir) = &existing {
        for entry in ENTRIES {
            match dir.has(entry) {
                Ok(false) => {}
                Ok(true) => {
                    return refused(
                        "register",
                        format!(
                            "{} already exists and register does not overwrite a config or a key; move it aside, or rotate the agent",
                            dir.path(entry).display()
                        ),
                    );
                }
                Err(e) => return refused("register", format!("{e:#}")),
            }
        }
    }
    let discard = match inspect_retained(store, existing.as_ref(), r#box, name).await {
        Ok(Retained::None) => None,
        Ok(Retained::Discard(why)) => Some(why),
        Ok(Retained::Publish(row, gate_fp, admin_fp)) => {
            let dir = existing.expect("a retained pair stands under an existing directory");
            let target = Target::Agent(row.agent_id.as_str());
            let first = match first_record(store, "register", author, target).await {
                Ok(first) => first,
                Err(refusal) => return refusal,
            };
            let answer =
                publish_retained("register", &mut lock, dir, &row, &gate_fp, &admin_fp, false)
                    .await;
            return with_outcome(store, first, answer).await;
        }
        Err(e) => return refused("register", format!("{e:#}")),
    };
    // The certificates name the agent by its registered name; the identity
    // the row takes is minted by the store first, so the configs staged
    // before the commit name it.
    let (gate, admin) = match mint_pair(name, authority) {
        Ok(pair) => pair,
        Err(e) => return refused("register", format!("{e:#}")),
    };
    let minted = match Store::mint_agent_id_on(lock.connection()).await {
        Ok(id) => id,
        Err(e) => return refused("register", format!("{e:#}")),
    };
    let first = match first_record(store, "register", author, Target::Agent(minted.as_str())).await
    {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        if let (Some(why), Some(dir)) = (discard, &existing) {
            discard_staged(dir, why);
        }
        let dir = match ConfigDir::open(out, r#box, name) {
            Ok(dir) => dir,
            Err(e) => return refused("register", format!("{e:#}")),
        };
        // Staged before the store commits, published after: a store failure
        // leaves no config, and the credentials are never live without one.
        let staged = match stage_pair(cfg, authority, dir, minted.as_str(), name, &gate, &admin) {
            Ok(s) => s,
            Err(e) => return refused("register", format!("{e:#}")),
        };
        let (id, retired, note) = match Store::register_agent_on(
            lock.connection(),
            &minted,
            r#box,
            name,
            author,
            &gate.fingerprint,
            &admin.fingerprint,
            &authority.fingerprint(),
            Some(&first),
        )
        .await
        {
            Ok((id, retired)) => (id, retired, None),
            Err(e) => {
                // **A commit's outcome is unknown until it is read back.** The
                // error may have come after PostgreSQL applied the commit and
                // before its answer arrived, in which case the register holds
                // live fingerprints and the staged pair must be published, not
                // discarded. The row is read on a pool connection.
                match store.agent_by_fingerprint(&gate.fingerprint).await {
                    Ok(Some((row, _))) => (
                        row.agent_id,
                        Vec::new(),
                        Some(format!(
                            "the store's answer was lost after the commit ({e:#}); the row was read back and stands"
                        )),
                    ),
                    Ok(None) => {
                        staged.discard();
                        return refused("register", format!("{e:#}"));
                    }
                    Err(read) => {
                        return refused(
                            "register",
                            format!(
                                "{e:#}; and whether the commit landed could not be read back ({read:#}), so the configs stand staged at {} and {} until the store answers; re-run then, and the staged pair is published where the register carries it and discarded where it does not",
                                staged.gate.0.display(),
                                staged.admin.0.display()
                            ),
                        );
                    }
                }
            }
        };
        if let Err(e) = lock.ping().await {
            return refused(
                "register",
                format!(
                    "{id} is registered but its configs stand staged at {} and {}: {e:#}; rotate the agent to publish a pair",
                    staged.gate.0.display(),
                    staged.admin.0.display()
                ),
            );
        }
        match staged.publish(false) {
            Ok(published) => Answer {
                value: json!({
                    "verb": "register",
                    "ok": true,
                    "agent": id.as_str(),
                    "box": r#box,
                    "name": name,
                    "gate_fingerprint": gate.fingerprint,
                    "admin_fingerprint": admin.fingerprint,
                    "configs": published.configs,
                "keys": published.keys,
                    "retired": retired,
                    "note": note,
                }),
                ok: true,
            },
            Err(e) => refused(
                "register",
                format!("{id} is registered but its client configs could not be written: {e:#}"),
            ),
        }
    }
    .await;
    with_outcome(store, first, answer).await
}

/// `revoke <agent> <plane>`: one credential's state, and its live
/// connection closed in this act.
pub async fn revoke(store: &Store, spec: &str, plane: Plane, author: Option<&str>) -> Answer {
    let agent = match store.resolve_agent(spec).await {
        Ok(a) => a,
        Err(e) => return refused("revoke", e),
    };
    // **A plane not enrolled is never revoked** (Spec 2.12), refused before
    // any record as an unknown agent is; the store refuses it again.
    if agent.credential(plane).state == CredentialState::None {
        return refused("revoke", crate::link::register::NotEnrolled);
    }
    let target = Target::Agent(agent.agent_id.as_str());
    let first = match first_record(store, "revoke", author, target).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let revoked = store
        .revoke_credential_recorded(&agent, plane, author, &first)
        .await;
    let unknown = crate::store::commit::outcome_unknown(&revoked);
    let answer = match revoked {
        Ok(fingerprint) => Answer {
            value: json!({
                "verb": "revoke",
                "ok": true,
                "agent": agent.agent_id.as_str(),
                "plane": plane.as_str(),
                "fingerprint": fingerprint,
            }),
            ok: true,
        },
        Err(e) => refused("revoke", format!("{e:#}")),
    };
    with_landed_outcome(store, first, answer, unknown).await
}

/// `rotate <agent> --out <path>`: a fresh pair, the old pair revoked, new
/// client configs written over the agent's own.
pub async fn rotate(
    store: &Store,
    cfg: &ServerConfig,
    authority: &Authority,
    spec: &str,
    out: &Path,
    author: Option<&str>,
) -> Answer {
    let agent = match store.resolve_agent(spec).await {
        Ok(a) => a,
        Err(e) => return refused("rotate", e),
    };
    // **A rotation never enrolls a plane** (Spec 2.12): a row whose gate is
    // not enrolled is refused before any record; the store refuses it again.
    if agent.gate.state == CredentialState::None {
        return refused("rotate", crate::link::register::NotEnrolled);
    }
    if let Err(e) = well_formed(&agent.r#box, &agent.name) {
        return refused("rotate", e);
    }
    let mut lock = match store.authority_lock().await {
        Ok(lock) => lock,
        Err(e) => {
            return refused(
                "rotate",
                format!("the authority lock could not be taken: {e:#}"),
            );
        }
    };
    if let Err(e) = name_agrees(cfg, authority).and_then(|_| authority_still_stands(cfg, authority))
    {
        return refused("rotate", format!("{e:#}"));
    }
    // Read, and nothing made, before the first record, as in `register`.
    let existing = match ConfigDir::inspect(out, &agent.r#box, &agent.name) {
        Ok(existing) => existing,
        Err(e) => return refused("rotate", format!("{e:#}")),
    };
    let discard = match inspect_retained(store, existing.as_ref(), &agent.r#box, &agent.name).await
    {
        Ok(Retained::None) => None,
        Ok(Retained::Discard(why)) => Some(why),
        Ok(Retained::Publish(row, gate_fp, admin_fp)) => {
            let dir = existing.expect("a retained pair stands under an existing directory");
            // **The row whose pair is published**, which may be a
            // replacement of the agent the verb was asked by, as in
            // `register`'s recovery. This revives nothing: the pair is the
            // replacement row's, already committed, so a retired row asked
            // by its identity stays retired, the store's rotation refusing
            // it below.
            let target = Target::Agent(row.agent_id.as_str());
            let first = match first_record(store, "rotate", author, target).await {
                Ok(first) => first,
                Err(refusal) => return refusal,
            };
            let answer =
                publish_retained("rotate", &mut lock, dir, &row, &gate_fp, &admin_fp, true).await;
            return with_outcome(store, first, answer).await;
        }
        Err(e) => return refused("rotate", format!("{e:#}")),
    };
    let target = Target::Agent(agent.agent_id.as_str());
    let first = match first_record(store, "rotate", author, target).await {
        Ok(first) => first,
        Err(refusal) => return refusal,
    };
    let answer = async {
        if let (Some(why), Some(dir)) = (discard, &existing) {
            discard_staged(dir, why);
        }
        let dir = match ConfigDir::open(out, &agent.r#box, &agent.name) {
            Ok(dir) => dir,
            Err(e) => return refused("rotate", format!("{e:#}")),
        };
        let (gate, admin) = match mint_pair(&agent.name, authority) {
            Ok(pair) => pair,
            Err(e) => return refused("rotate", format!("{e:#}")),
        };
        let staged = match stage_pair(
            cfg,
            authority,
            dir,
            agent.agent_id.as_str(),
            &agent.name,
            &gate,
            &admin,
        ) {
            Ok(s) => s,
            Err(e) => return refused("rotate", format!("{e:#}")),
        };
        let (retired, note) = match Store::rotate_credentials_on(
            lock.connection(),
            &agent,
            author,
            &gate.fingerprint,
            &admin.fingerprint,
            &authority.fingerprint(),
        )
        .await
        {
            Ok(r) => (r, None),
            Err(e) if e.is::<crate::link::register::Retired>() => {
                staged.discard();
                return refused(
                    "rotate",
                    format!(
                        "{} is retired: it holds no live credential and is never live again; register the agent again, as a new row",
                        agent.agent_id
                    ),
                );
            }
            Err(e) => {
                // A commit's outcome is unknown until it is read back, as in
                // `register`: the row carrying the new fingerprint means the
                // rotation landed.
                match store.agent_by_fingerprint(&gate.fingerprint).await {
                    Ok(Some(_)) => (
                        [agent.gate.fingerprint.clone(), agent.admin.fingerprint.clone()]
                            .into_iter()
                            .flatten()
                            .collect(),
                        Some(format!(
                            "the store's answer was lost after the commit ({e:#}); the row was read back and stands"
                        )),
                    ),
                    Ok(None) => {
                        staged.discard();
                        return refused("rotate", format!("{e:#}"));
                    }
                    Err(read) => {
                        return refused(
                            "rotate",
                            format!(
                                "{e:#}; and whether the commit landed could not be read back ({read:#}), so the configs stand staged at {} and {} until the store answers; re-run then, and the staged pair is published where the register carries it and discarded where it does not",
                                staged.gate.0.display(),
                                staged.admin.0.display()
                            ),
                        );
                    }
                }
            }
        };
        if let Err(e) = lock.ping().await {
            return refused(
                "rotate",
                format!(
                    "{} is rotated but its configs stand staged at {} and {}: {e:#}; re-run rotate to publish a pair",
                    agent.agent_id,
                    staged.gate.0.display(),
                    staged.admin.0.display()
                ),
            );
        }
        match staged.publish(true) {
            Ok(published) => Answer {
                value: json!({
                    "verb": "rotate",
                    "ok": true,
                    "agent": agent.agent_id.as_str(),
                    "gate_fingerprint": gate.fingerprint,
                    "admin_fingerprint": admin.fingerprint,
                    "configs": published.configs,
                "keys": published.keys,
                    "retired": retired,
                    "note": note,
                }),
                ok: true,
            },
            Err(e) => refused(
                "rotate",
                format!(
                    "{} is rotated but its client configs could not be written: {e:#}",
                    agent.agent_id
                ),
            ),
        }
    }
    .await;
    with_outcome(store, first, answer).await
}

/// `agents`: the register as it stands, presence derived on each row.
pub async fn agents(store: &Store) -> Answer {
    match store.agents().await {
        Ok(rows) => {
            let rows: Vec<Value> = rows
                .iter()
                .map(|a| {
                    let mut v = serde_json::to_value(a).expect("the row serializes");
                    v["present"] = Value::Bool(a.present());
                    v
                })
                .collect();
            Answer {
                value: json!({ "verb": "agents", "ok": true, "agents": rows }),
                ok: true,
            }
        }
        Err(e) => refused("agents", format!("{e:#}")),
    }
}
