//! conforms: web-the-install-is-staged-unprivileged-from-named-parameters
//!
//! **The install's staging tool** (Spec 8.1): it reads a parameter file the
//! operator keeps outside the repository, renders the server's units from
//! the templates under `install/units/` (the server's, its authority's
//! one-time init, its store's daily dump and that dump's timer), and writes
//! them with a manifest into a directory the operator names. The connectors'
//! programs, units and folders are WeaverAgent's, installed with the agent,
//! and nothing of them is staged here. It runs as the operator's own user,
//! refuses to run as root, and applies nothing: placing the staged files is
//! the operator's (Spec 8.1, section 10).
//!
//! **No location, account or database has a default here**: each is a
//! parameter, so none is written into the repository. Every check runs, and
//! every file is rendered in memory, before anything is written; a failure
//! after the writes begin removes everything the tool wrote, so `<out>` is
//! left as it was found.

use anyhow::{Context, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The server's unit, a plain unit.
pub const SERVER_UNIT: &str = "weaver-web.service";
/// **The authority's init** (Spec 8 and 8.1): a oneshot the operator starts
/// by hand once, running `authority init` as the server's account under the
/// server's `StateDirectory=` line. The server's own unit never mints.
pub const AUTHORITY_INIT_UNIT: &str = "weaver-web-authority-init.service";

/// **The store's daily dump** (Spec 8.5): a plain service run as the
/// server's own account, and the timer that starts it once a day.
pub const DUMP_UNIT: &str = "weaver-web-dump.service";
pub const DUMP_TIMER: &str = "weaver-web-dump.timer";
/// **How many dumps the dump keeps**: the one a run wrote, which that run
/// never removes, and the newest others of the form the unit writes; older
/// ones are removed at each run. The prune reads the others alone, so the
/// template's `tail -n +7` is this, which a test holds.
pub const DUMPS_KEPT: usize = 7;
/// **The dump's bound on its whole run**, in seconds, the template's
/// `TimeoutStartSec=` (Spec 8.1): a oneshot has no start timeout by
/// default, so without it a run that hangs stays `activating` and the
/// timer starts no other. An hour is far past a dump of the store's
/// records, and under the day between two runs.
pub const DUMP_START_TIMEOUT_SECS: u64 = 3600;
/// **How long pg_dump waits for a table's lock**, in milliseconds, the
/// template's `--lock-wait-timeout=` (Spec 8.1): past it pg_dump fails with
/// its own error in the journal, well inside the run's bound, where a lock
/// held over a table is what kept it.
pub const DUMP_LOCK_WAIT_MS: u64 = 60_000;

const SERVER_TEMPLATE: &str = include_str!("../install/units/weaver-web.service.in");
const AUTHORITY_INIT_TEMPLATE: &str =
    include_str!("../install/units/weaver-web-authority-init.service.in");
const DUMP_TEMPLATE: &str = include_str!("../install/units/weaver-web-dump.service.in");
const DUMP_TIMER_TEMPLATE: &str = include_str!("../install/units/weaver-web-dump.timer.in");
/// **Claude Code's two units** (Spec 2.16 and 8.4): `weaver-claude`'s and
/// `weaver-wire-test`'s, plain units on the console's machine.
pub const CLAUDE_UNIT: &str = "weaver-claude.service";
pub const WIRE_TEST_UNIT: &str = "weaver-wire-test.service";

pub(crate) const CLAUDE_TEMPLATE: &str = include_str!("../install/units/weaver-claude.service.in");
pub(crate) const WIRE_TEST_TEMPLATE: &str =
    include_str!("../install/units/weaver-wire-test.service.in");

/// **The parameters `weaver-claude`'s unit names**, each with no default:
/// its account and group, the drafts group it shares with the runner's
/// account, the programs' folder, its config, the drafts folder, its state
/// folder and its socket's folder, the state hidden
/// under an empty tmpfs, the server's paths made inaccessible (its config,
/// authority, model cache and operations log), the project's source copies
/// made read-only, the API's published addresses and the resolver, and its
/// three bounds.
pub const CLAUDE_PARAMETERS: &[&str] = &[
    "CLAUDE_ACCOUNT",
    "CLAUDE_GROUP",
    "DRAFTS_GROUP",
    "BINARIES",
    "CLAUDE_CONFIG",
    "DRAFTS",
    "CLAUDE_STATE",
    "CLAUDE_SOCKET_DIR",
    "HIDDEN_STATE",
    "SERVER_PRIVATE",
    "SOURCE_COPIES",
    "API_ADDRESSES",
    "CLAUDE_MEMORY_MAX",
    "CLAUDE_TASKS_MAX",
    "CLAUDE_CPU_QUOTA",
];

/// **The parameters `weaver-wire-test`'s unit names**, each with no
/// default: its account and group, the drafts group it reads the drafts
/// through, the programs' folder, its config, its
/// scratch folder and its socket's folder, the drafts folder it reads, the
/// state hidden, the server's paths made inaccessible, and its three
/// bounds, set tighter than `weaver-claude`'s.
pub const WIRE_TEST_PARAMETERS: &[&str] = &[
    "TEST_ACCOUNT",
    "TEST_GROUP",
    "DRAFTS_GROUP",
    "BINARIES",
    "TEST_CONFIG",
    "SCRATCH",
    "TEST_SOCKET_DIR",
    "DRAFTS",
    "HIDDEN_STATE",
    "SERVER_PRIVATE",
    "TEST_MEMORY_MAX",
    "TEST_TASKS_MAX",
    "TEST_CPU_QUOTA",
];

/// The rendered `weaver-claude` unit, `values` naming every one of
/// [`CLAUDE_PARAMETERS`].
pub fn claude_unit(values: &[(&str, &str)]) -> anyhow::Result<String> {
    render(CLAUDE_TEMPLATE, values)
}

/// The rendered `weaver-wire-test` unit, `values` naming every one of
/// [`WIRE_TEST_PARAMETERS`].
pub fn wire_test_unit(values: &[(&str, &str)]) -> anyhow::Result<String> {
    render(WIRE_TEST_TEMPLATE, values)
}

/// The manifest's file name under `<out>`, and its header line.
pub const MANIFEST: &str = "manifest.tsv";
pub const MANIFEST_HEADER: &str = "kind\tsource\tdestination\towner\tgroup\tmode\tsha256";

/// **The parameter file** (Spec 8.1). Unknown members are refused, so a
/// misspelled member is a refusal and never a default.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Params {
    pub locations: Locations,
    pub server: Option<Server>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locations {
    /// Where the programs are placed.
    pub binaries: String,
    /// Where the unit files and their drop-ins are placed.
    pub units: String,
    /// The directory holding the server's `config.toml`.
    pub config_root: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub account: String,
    /// The built `weaver-web` to place.
    pub binary: String,
    /// **The server's database, by name**, which the daily dump reads as
    /// the server's account (Spec 8.1): held to [`database_ok`], so it is
    /// written into the dump's command as it stands.
    pub database: String,
}

/// What a successful staging wrote.
#[derive(Debug)]
pub struct Staged {
    pub manifest: PathBuf,
    /// The manifest's lines past its header.
    pub lines: usize,
}

/// **Root never stages** (Spec 8.1): the staged tree is the operator's own,
/// and the tool needs no privilege.
/// A function of the effective uid it is handed, so a test reaches it.
pub fn refuse_root(euid: u32) -> anyhow::Result<()> {
    if euid == 0 {
        bail!(
            "weaver-web-stage runs as the operator's own user and never as root: it applies nothing, and the staged directory is the operator's"
        );
    }
    Ok(())
}

/// **A path the units can carry as written** (Spec 8.1):
/// absolute, with no empty, `.` or `..` component and no trailing
/// separator, and only printable ASCII outside the characters the unit
/// syntax would read (whitespace, quotes, the backslash,
/// `%`, `$`, `;` and `:`).
pub fn path_ok(member: &str, p: &str) -> anyhow::Result<PathBuf> {
    if !p.starts_with('/') {
        bail!("{member} {p:?} is not an absolute path");
    }
    if p.len() > 1 && p.ends_with('/') {
        bail!("{member} {p:?} ends with a separator");
    }
    if p == "/" {
        bail!("{member} is the root directory, which no location may be");
    }
    if let Some(c) = p
        .chars()
        .find(|c| !c.is_ascii_graphic() || "\"'\\%$;:".contains(*c))
    {
        bail!("{member} {p:?} carries {c:?}, which a unit would read");
    }
    if p[1..]
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        bail!("{member} {p:?} has an empty, . or .. component");
    }
    Ok(PathBuf::from(p))
}

/// **`--out` as the tool takes it** (Spec 8.1): a relative path against the
/// working directory, then its `.` components and repeated or trailing
/// separators dropped, the lexical normalization `Path::components` gives.
/// A `..` is kept, so `path_ok` refuses it as in any path, and no symlink is
/// resolved.
pub fn out_path(cwd: &Path, out: &Path) -> PathBuf {
    let joined = if out.is_absolute() {
        out.to_path_buf()
    } else {
        cwd.join(out)
    };
    // The working directory is absolute, and `Path::components` drops every
    // `.` past an absolute path's root.
    joined.components().collect()
}

/// **A portable user name** (Spec 8.1): a lowercase letter or `_`, then
/// lowercase letters, digits, `_` or `-`, at most 32 in all.
pub fn account_ok(member: &str, a: &str) -> anyhow::Result<()> {
    let mut bytes = a.bytes();
    let first_ok = matches!(bytes.next(), Some(b'a'..=b'z' | b'_'));
    let rest_ok = bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
    if !first_ok || !rest_ok || a.len() > 32 {
        bail!(
            "{member} {a:?} is not a portable user name: a lowercase letter or _, then lowercase letters, digits, _ or -, at most 32"
        );
    }
    Ok(())
}

/// **A database name the dump's command can carry as written** (Spec 8.1):
/// a lowercase letter or `_`, then lowercase letters, digits, `_` or `-`,
/// at most 63, PostgreSQL's longest name. pg_dump then reads it as a name
/// and never as a connection string or an option, and the unit's command
/// line quotes nothing around it. An uppercase letter is refused with its
/// reason: PostgreSQL folds a name written without quotes to lowercase and
/// pg_dump reads its argument as written, so a mixed-case name is one
/// database quoted and another unquoted, and the stage takes only a name
/// that reads the same either way.
pub fn database_ok(member: &str, d: &str) -> anyhow::Result<()> {
    let mut bytes = d.bytes();
    let first_ok = matches!(bytes.next(), Some(b'a'..=b'z' | b'_'));
    let rest_ok = bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
    if !first_ok || !rest_ok || d.len() > 63 {
        // **A mixed-case name is told why** (Spec 8.1; measured 2026-12-24
        // on PostgreSQL 18: a database made under an unquoted mixed-case
        // name is stored in lowercase, and pg_dump given the name as typed
        // finds no such database).
        let why = if d.bytes().any(|b| b.is_ascii_uppercase()) {
            "it holds an uppercase letter, and PostgreSQL folds a name written without quotes to lowercase while pg_dump reads its argument as written, so the stage takes only a name that reads the same either way (name the database as `psql -l` lists it): "
        } else {
            ""
        };
        bail!(
            "{member} {d:?} is not a database name the dump carries: {why}a lowercase letter or _, then lowercase letters, digits, _ or -, at most 63"
        );
    }
    Ok(())
}

/// One line of the manifest: a directory or a file, with its owner, group
/// (`-`, the owner's primary group) and mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub owner: String,
    pub group: String,
    pub mode: &'static str,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
}

impl Entry {
    /// The entry as one tab-separated manifest line, in `MANIFEST_HEADER`'s
    /// order; a directory's source and sum are `-`.
    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            match self.kind {
                Kind::Dir => "dir",
                Kind::File => "file",
            },
            if self.kind == Kind::Dir {
                "-".to_owned()
            } else {
                self.source.display().to_string()
            },
            self.destination.display(),
            self.owner,
            self.group,
            self.mode,
            self.sha256.as_deref().unwrap_or("-"),
        )
    }
}

/// A file the plan places: rendered here, or a built program.
enum Content {
    Staged(Vec<u8>),
    /// A built program and its sum, read once when it was checked.
    Program(PathBuf, String),
}

struct PlannedFile {
    destination: PathBuf,
    mode: &'static str,
    content: Content,
}

/// **Render a template**: every `@NAME@` on a line that is not a comment
/// must be one the caller fills, so a template that grew a parameter the
/// tool does not know never stages half-rendered; then each is replaced.
pub fn render(template: &str, values: &[(&str, &str)]) -> anyhow::Result<String> {
    for line in template.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.split('@');
        parts.next();
        while let Some(name) = parts.next() {
            let is_name =
                !name.is_empty() && name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_');
            if is_name {
                if !values.iter().any(|(n, _)| *n == name) {
                    bail!("the template carries @{name}@, which the tool does not fill");
                }
                parts.next();
            }
        }
    }
    let mut out = template.to_owned();
    for (name, value) in values {
        out = out.replace(&format!("@{name}@"), value);
    }
    Ok(out)
}

/// The rendered server unit.
pub fn server_unit(account: &str, binaries: &str, config_root: &str) -> anyhow::Result<String> {
    render(
        SERVER_TEMPLATE,
        &[
            ("ACCOUNT", account),
            ("BINARIES", binaries),
            ("CONFIG_ROOT", config_root),
        ],
    )
}

/// **The rendered authority init unit** (Spec 8.1): run once by hand as the
/// server's `account`, naming the server's config.
pub fn authority_init_unit(
    account: &str,
    binaries: &str,
    config_root: &str,
) -> anyhow::Result<String> {
    render(
        AUTHORITY_INIT_TEMPLATE,
        &[
            ("ACCOUNT", account),
            ("BINARIES", binaries),
            ("CONFIG_ROOT", config_root),
        ],
    )
}

/// **The rendered dump unit** (Spec 8.1): run as the server's `account`,
/// dumping `database` into the state's `database/` folder.
pub fn dump_unit(account: &str, database: &str) -> anyhow::Result<String> {
    render(
        DUMP_TEMPLATE,
        &[("ACCOUNT", account), ("DATABASE", database)],
    )
}

/// The rendered dump timer, which names no parameter.
pub fn dump_timer() -> anyhow::Result<String> {
    render(DUMP_TIMER_TEMPLATE, &[])
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// **A file the tool reads, opened without following a symlink** (Spec
/// 8.1): open with `O_NOFOLLOW` and `O_NONBLOCK`, then judge that
/// descriptor and read it, so the check and the read are one look at the
/// name and a FIFO never blocks the open.
fn read_regular(what: &str, path: &Path) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ELOOP) => anyhow::anyhow!(
                "{what} {} is a symlink, and the tool reads through none",
                path.display()
            ),
            Some(libc::ENOENT) => anyhow::anyhow!("{what} {} is missing", path.display()),
            _ => anyhow::anyhow!("{what} {} cannot be opened: {e}", path.display()),
        })?;
    let meta = file
        .metadata()
        .with_context(|| format!("{what} {} cannot be read", path.display()))?;
    if !meta.file_type().is_file() {
        bail!("{what} {} is not a regular file", path.display());
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .with_context(|| format!("{what} {} cannot be read", path.display()))?;
    Ok(bytes)
}

/// A built program the parameter file names: a regular file, never a
/// symlink, read for its sum.
fn program(member: &str, p: &str) -> anyhow::Result<(PathBuf, String)> {
    let path = path_ok(member, p)?;
    let bytes = read_regular(member, &path)?;
    Ok((path, sha256_hex(&bytes)))
}

/// **`<out>` is private** (Spec 8.1): absent, or an empty directory of the
/// operator's own at `0700` or tighter. Answers whether it stands already.
fn out_ok(out: &Path, euid: u32) -> anyhow::Result<bool> {
    match std::fs::symlink_metadata(out) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(anyhow::anyhow!("{} cannot be read: {e}", out.display())),
        Ok(meta) => {
            if !meta.file_type().is_dir() {
                bail!("{} stands and is not a directory", out.display());
            }
            if meta.uid() != euid {
                bail!("{} is not the operator's own directory", out.display());
            }
            if meta.permissions().mode() & 0o077 != 0 {
                bail!(
                    "{} is open to others ({:o}); the staged directory must be 0700 or tighter",
                    out.display(),
                    meta.permissions().mode() & 0o777
                );
            }
            if std::fs::read_dir(out)?.next().is_some() {
                bail!("{} is not empty; stage into a new directory", out.display());
            }
            Ok(true)
        }
    }
}

/// **Stage the install** (Spec 8.1): check and render in memory, then write
/// under `out` with the manifest. A refusal leaves `out` as found.
pub fn stage(params_text: &str, out: &Path, euid: u32) -> anyhow::Result<Staged> {
    refuse_root(euid)?;
    connectors_members_refused(params_text)?;
    let params: Params = toml::from_str(params_text)
        .map_err(|e| anyhow::anyhow!("the parameter file does not parse: {e}"))?;
    let out = path_ok("--out", &out.display().to_string())?;
    let existed = out_ok(&out, euid)?;
    stage_checked(&params, &out, existed)
}

/// **A parameter file written for the connectors is told what to do** (Spec
/// 8.1): it is read as a table first and its three members that the stage no
/// longer takes are looked for, so the reader never sees only `unknown
/// field`. A text that is no table is left to the parameters' own parse.
fn connectors_members_refused(params_text: &str) -> anyhow::Result<()> {
    let Ok(table) = params_text.parse::<toml::Table>() else {
        return Ok(());
    };
    let mut found = Vec::new();
    if table.contains_key("connectors") {
        found.push("[connectors]");
    }
    if table.contains_key("agent") {
        found.push("[[agent]]");
    }
    if table
        .get("locations")
        .and_then(|l| l.get("agents_root"))
        .is_some()
    {
        found.push("locations.agents_root");
    }
    if !found.is_empty() {
        bail!(
            "the parameter file gives {}, which the stage no longer takes: the connectors are installed on the agent's appliance from the agent's own release (WeaverAgent), and pairing lays an agent's files; take these members out of the file",
            found.join(", ")
        );
    }
    Ok(())
}

/// **What this run holds of `<out>`** (Spec 8.1): only what it made by an
/// exclusive make, so a refusal removes only that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// Nothing: `<out>`, or its `files/`, was another run's when this run
    /// came to make it.
    Nothing,
    /// `<out>`, made by this run, and not yet its `files/`.
    Out,
    /// `<out>`'s `files/`, made by this run in an `<out>` that stood.
    Tree,
    /// `<out>` and its `files/`, both made by this run.
    OutAndTree,
}

/// **Everything after `<out>` is checked**: plan, write holding only what
/// this run makes, and on a refusal remove only that. A step of its own so
/// a test can stand in for a second run whose check of `<out>` passed before
/// the first run wrote.
pub(crate) fn stage_checked(params: &Params, out: &Path, existed: bool) -> anyhow::Result<Staged> {
    let (dirs, files) = plan(params)?;
    let mut held = Held::Nothing;
    match write(out, existed, &dirs, &files, &mut held) {
        Ok(staged) => Ok(staged),
        Err(e) => {
            clean(out, held);
            Err(e)
        }
    }
}

/// Every check, and every file rendered, before a write.
fn plan(params: &Params) -> anyhow::Result<(Vec<Entry>, Vec<PlannedFile>)> {
    let loc = &params.locations;
    let binaries = path_ok("locations.binaries", &loc.binaries)?;
    let units = path_ok("locations.units", &loc.units)?;
    path_ok("locations.config_root", &loc.config_root)?;
    let Some(server) = &params.server else {
        bail!("the parameter file stages nothing: give [server]");
    };
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    let mut files: Vec<PlannedFile> = Vec::new();
    let root_file = |destination: PathBuf, mode: &'static str, content: Content| PlannedFile {
        destination,
        mode,
        content,
    };

    account_ok("server.account", &server.account)?;
    database_ok("server.database", &server.database)?;
    let (bin, sum) = program("server.binary", &server.binary)?;
    dirs.insert(binaries.clone());
    dirs.insert(units.clone());
    files.push(root_file(
        binaries.join("weaver-web"),
        "0755",
        Content::Program(bin, sum),
    ));
    let unit = server_unit(&server.account, &loc.binaries, &loc.config_root)?;
    files.push(root_file(
        units.join(SERVER_UNIT),
        "0644",
        Content::Staged(unit.into_bytes()),
    ));
    files.push(root_file(
        units.join(AUTHORITY_INIT_UNIT),
        "0644",
        Content::Staged(
            authority_init_unit(&server.account, &loc.binaries, &loc.config_root)?.into_bytes(),
        ),
    ));
    files.push(root_file(
        units.join(DUMP_UNIT),
        "0644",
        Content::Staged(dump_unit(&server.account, &server.database)?.into_bytes()),
    ));
    files.push(root_file(
        units.join(DUMP_TIMER),
        "0644",
        Content::Staged(dump_timer()?.into_bytes()),
    ));

    // No file's destination is a directory's, or lies above another
    // destination (Spec 8.1): a program is not copied into the staged tree,
    // so nothing there would collide, and the manifest would list a path as
    // both, which no order applies.
    for f in &files {
        let d = &f.destination;
        if dirs.contains(d) {
            bail!(
                "{} is a file's destination and a directory's; the locations overlap",
                d.display()
            );
        }
        if let Some(under) = dirs
            .iter()
            .chain(files.iter().map(|g| &g.destination))
            .find(|other| *other != d && other.starts_with(d))
        {
            bail!(
                "{} is a file's destination and {} lies under it; the locations overlap",
                d.display(),
                under.display()
            );
        }
    }

    // Parents first: shallower directories before deeper ones, every file
    // after every directory.
    let mut dirs: Vec<PathBuf> = dirs.into_iter().collect();
    dirs.sort_by_key(|d| (d.components().count(), d.clone()));
    let dirs = dirs
        .into_iter()
        .map(|d| Entry {
            kind: Kind::Dir,
            source: PathBuf::new(),
            owner: "root".to_owned(),
            group: "-".to_owned(),
            mode: "0755",
            destination: d,
            sha256: None,
        })
        .collect();
    Ok((dirs, files))
}

/// Write the staged tree and the manifest.
fn write(
    out: &Path,
    existed: bool,
    dirs: &[Entry],
    files: &[PlannedFile],
    held: &mut Held,
) -> anyhow::Result<Staged> {
    // Each make is exclusive, never recursive: where another run made it
    // first, this run holds nothing there and is refused.
    if !existed {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(out)
            .with_context(|| format!("{} cannot be made", out.display()))?;
        *held = Held::Out;
    }
    let tree = out.join("files");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&tree)
        .with_context(|| format!("{} cannot be made", tree.display()))?;
    *held = if existed {
        Held::Tree
    } else {
        Held::OutAndTree
    };
    let mut entries: Vec<Entry> = dirs.to_vec();
    for file in files {
        let (source, sha256) = match &file.content {
            Content::Program(path, sum) => (path.clone(), sum.clone()),
            Content::Staged(bytes) => {
                let rel = file
                    .destination
                    .strip_prefix("/")
                    .expect("every destination is absolute");
                let staged = tree.join(rel);
                let parent = staged.parent().expect("a staged file has a parent");
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .recursive(true)
                    .create(parent)
                    .with_context(|| format!("{} cannot be made", parent.display()))?;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&staged)
                    .with_context(|| format!("{} cannot be written", staged.display()))?;
                f.write_all(bytes)?;
                f.sync_all()?;
                (staged, sha256_hex(bytes))
            }
        };
        entries.push(Entry {
            kind: Kind::File,
            source,
            destination: file.destination.clone(),
            owner: "root".to_owned(),
            group: "-".to_owned(),
            mode: file.mode,
            sha256: Some(sha256),
        });
    }
    let mut text = String::from(MANIFEST_HEADER);
    text.push('\n');
    for e in &entries {
        text.push_str(&e.line());
        text.push('\n');
    }
    let manifest = out.join(MANIFEST);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&manifest)
        .with_context(|| format!("{} cannot be written", manifest.display()))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    Ok(Staged {
        manifest,
        lines: entries.len(),
    })
}

/// **Remove only what this run made** (Spec 8.1), so `<out>` is left as
/// this run found it and nothing of another run's goes with it: `<out>`
/// whole where this run made it and its `files/`; the `files/` and the
/// manifest where `<out>` stood; `<out>` alone, and only while empty, where
/// another run made its `files/` first; nothing where this run made nothing.
fn clean(out: &Path, held: Held) {
    match held {
        Held::Nothing => {}
        Held::Out => {
            let _ = std::fs::remove_dir(out);
        }
        Held::Tree => {
            let _ = std::fs::remove_dir_all(out.join("files"));
            let _ = std::fs::remove_file(out.join(MANIFEST));
        }
        Held::OutAndTree => {
            let _ = std::fs::remove_dir_all(out);
        }
    }
}
