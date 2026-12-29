//! conforms: web-the-install-is-staged-unprivileged-from-named-parameters
//! conforms: web-a-staged-backfill-is-bounded-as-admin-con-bounds-it
//!
//! **The install's staging tool** (Spec 8.1): it reads a parameter file the
//! operator keeps outside the repository, renders the units from the
//! templates under `install/units/` (the server's with its authority's
//! one-time init, its store's daily dump and that dump's timer, and the
//! connectors'), composes each agent's two connector
//! configs from `register`'s handover files and the box facts, beside each
//! connector's key file in a folder of its plane's group, and writes
//! them with a manifest into a directory the operator names. **An appliance
//! image stages the connectors' half alone**: `[connectors]` with no
//! handover and no agent places the two programs and renders their
//! templates, and nothing of an agent. It runs as the
//! operator's own user, refuses to run as root, and applies nothing: placing
//! the staged files is the operator's (Spec 8.1, section 10).
//!
//! **No location, account, group or socket has a default here**: each is a
//! parameter, so none is written into the repository. Every check runs, and
//! every file is rendered in memory, before anything is written; a refusal
//! after the writes begin (a staged connector config its own loader
//! refuses) removes everything the tool wrote, so `<out>` is left as it was
//! found.

use anyhow::{Context, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use weaver_connectors::link::admin_con::{AdminConConfig, MAX_BACKFILL_BYTES, STOP_GRACE};
use weaver_connectors::link::client::Trust;
use weaver_connectors::link::gate_con::GateConConfig;

/// The server's unit, a plain unit.
pub const SERVER_UNIT: &str = "weaver-web.service";
/// gate-con's unit, a template instanced by the agent's name.
pub const GATE_UNIT: &str = "weaver-web-gate-con@.service";
/// admin-con's unit, a template instanced by the agent's name.
pub const ADMIN_UNIT: &str = "weaver-web-admin-con@.service";
/// **gate-con's path unit** (Spec 8.1 and 8.2), instanced as its service is:
/// it starts gate-con's service when the loop's install lays its config,
/// since admin starts no connector.
pub const GATE_PATH_UNIT: &str = "weaver-web-gate-con@.path";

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
const GATE_TEMPLATE: &str = include_str!("../install/units/weaver-web-gate-con@.service.in");
const ADMIN_TEMPLATE: &str = include_str!("../install/units/weaver-web-admin-con@.service.in");
const GATE_PATH_TEMPLATE: &str = include_str!("../install/units/weaver-web-gate-con@.path.in");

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

/// **The margin admin-con's stop timeout stands above its grace** (Spec
/// 8.1), so the service manager's timeout never cuts the grace short.
pub const STOP_MARGIN_SECS: u64 = 60;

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
    pub connectors: Option<Connectors>,
    #[serde(default, rename = "agent")]
    pub agents: Vec<Agent>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locations {
    /// Where the programs are placed.
    pub binaries: String,
    /// Where the unit files and their drop-ins are placed.
    pub units: String,
    /// The directory holding the server's `config.toml` and admin-con's
    /// `connectors/<agent>/admin/` beneath it; gate-con's config stands in
    /// the agent's own gate part, beneath `agents_root`.
    pub config_root: String,
    /// **The folder holding each agent's own folder of settings on the
    /// agent's box** (Spec 8.1): gate-con's config and key stand in its
    /// `<agent>/gate/` part, which the agent's deploy lays and the loop's
    /// install fills (WeaverAgent's weaver-admin-Spec section 4, which
    /// names it). No default, as every location here.
    pub agents_root: String,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connectors {
    pub gate_account: String,
    pub admin_account: String,
    /// **The group each connector runs as and reads its config and key
    /// through** (the brief of 2026-11-27, child 6): its unit's `Group=`,
    /// and the group of its folder, config and key.
    pub gate_group: String,
    pub admin_group: String,
    /// admin-con's `PATH`: absolute directories joined by `:`.
    pub admin_path: String,
    pub gate_con_binary: String,
    pub admin_con_binary: String,
    /// The directory `register` wrote into (its `--out`), given with an
    /// agent and only then: an appliance image stages no agent and takes
    /// no handover.
    pub handover: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    #[serde(rename = "box")]
    pub r#box: String,
    pub name: String,
    pub gate_socket: String,
    pub admin_socket: String,
    pub stop_grace_secs: Option<u64>,
    pub verb_bound_secs: Option<u64>,
    /// admin-con's `backfill_bytes`, its default where absent, refused above
    /// [`MAX_BACKFILL_BYTES`] as admin-con refuses it, and zero admitted as
    /// admin-con admits it.
    pub backfill_bytes: Option<u64>,
}

/// What a successful staging wrote.
#[derive(Debug)]
pub struct Staged {
    pub manifest: PathBuf,
    /// The manifest's lines past its header.
    pub lines: usize,
}

/// **Root never stages** (Spec 8.1): the staged tree is the operator's own,
/// and nothing in this repository runs privileged but admin-con's invoker.
/// A function of the effective uid it is handed, so a test reaches it.
pub fn refuse_root(euid: u32) -> anyhow::Result<()> {
    if euid == 0 {
        bail!(
            "weaver-web-stage runs as the operator's own user and never as root: it applies nothing, and the staged directory is the operator's"
        );
    }
    Ok(())
}

/// **A path the units and the configs can carry as written** (Spec 8.1):
/// absolute, with no empty, `.` or `..` component and no trailing
/// separator, and only printable ASCII outside the characters the unit
/// syntax or a `PATH` list would read (whitespace, quotes, the backslash,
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
        bail!("{member} {p:?} carries {c:?}, which a unit or a PATH list would read");
    }
    if p[1..]
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        bail!("{member} {p:?} has an empty, . or .. component");
    }
    Ok(PathBuf::from(p))
}

/// **admin-con's `PATH`**: one or more absolute directories joined by `:`,
/// each held to `path_ok`.
pub fn admin_path_ok(p: &str) -> anyhow::Result<()> {
    if p.is_empty() {
        bail!("connectors.admin_path is empty");
    }
    for part in p.split(':') {
        path_ok("an element of connectors.admin_path", part)?;
    }
    Ok(())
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

/// A file the plan places: rendered or composed here, or a built program.
enum Content {
    Staged(Vec<u8>),
    /// A built program and its sum, read once when it was checked.
    Program(PathBuf, String),
}

struct PlannedFile {
    destination: PathBuf,
    owner: String,
    group: String,
    mode: &'static str,
    content: Content,
    /// The connector config this file is, checked by its loader once staged.
    config: Option<(Plane, String)>,
}

#[derive(Clone, Copy)]
enum Plane {
    Gate,
    Admin,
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

/// The rendered gate-con template, reading gate-con's config at the box's
/// layout: `<agents_root>/<agent>/gate/gate-con.toml` (Spec 8.1).
pub fn gate_unit(
    account: &str,
    group: &str,
    binaries: &str,
    agents_root: &str,
) -> anyhow::Result<String> {
    render(
        GATE_TEMPLATE,
        &[
            ("ACCOUNT", account),
            ("GROUP", group),
            ("BINARIES", binaries),
            ("AGENTS_ROOT", agents_root),
        ],
    )
}

/// The rendered gate-con path unit, watching the config the service reads.
pub fn gate_path_unit(agents_root: &str) -> anyhow::Result<String> {
    render(GATE_PATH_TEMPLATE, &[("AGENTS_ROOT", agents_root)])
}

/// The rendered admin-con template.
pub fn admin_unit(
    account: &str,
    group: &str,
    binaries: &str,
    config_root: &str,
    admin_path: &str,
) -> anyhow::Result<String> {
    render(
        ADMIN_TEMPLATE,
        &[
            ("ACCOUNT", account),
            ("GROUP", group),
            ("BINARIES", binaries),
            ("CONFIG_ROOT", config_root),
            ("ADMIN_PATH", admin_path),
        ],
    )
}

/// **The stop timeout's drop-in for one admin-con instance** (Spec 8.1):
/// the agent's grace plus `STOP_MARGIN_SECS`.
pub fn stop_timeout_drop_in(grace_secs: u64) -> anyhow::Result<String> {
    let timeout = grace_secs
        .checked_add(STOP_MARGIN_SECS)
        .context("stop_grace_secs is too large to carry a stop timeout above it")?;
    Ok(format!(
        "# Written by weaver-web-stage: this agent's stop_grace_secs plus {STOP_MARGIN_SECS} (Spec 8.1).\n[Service]\nTimeoutStopSec={timeout}\n"
    ))
}

/// **The directives admin-con's unit never sets** (Spec 8.1), by the clause
/// of `weaver-admin-operator-contract` section 2 each would break.
pub const FORBIDDEN: &[(&str, &[&str])] = &[
    (
        "no new privileges",
        &[
            "NoNewPrivileges",
            "SystemCallFilter",
            "SystemCallArchitectures",
            "RestrictAddressFamilies",
            "RestrictNamespaces",
            "PrivateDevices",
            "ProtectKernelTunables",
            "ProtectKernelModules",
            "ProtectKernelLogs",
            "ProtectClock",
            "MemoryDenyWriteExecute",
            "RestrictRealtime",
            "RestrictSUIDSGID",
            "DynamicUser",
            "LockPersonality",
        ],
    ),
    (
        "a capability bounding set narrower than root's",
        &["CapabilityBoundingSet", "SecureBits", "PrivateUsers"],
    ),
    ("a system call filter", &["SystemCallLog"]),
    (
        "a private or read-only view",
        &[
            "ProtectSystem",
            "ProtectHome",
            "ProtectControlGroups",
            "ProtectProc",
            "ProcSubset",
            "ReadOnlyPaths",
            "InaccessiblePaths",
            "TemporaryFileSystem",
            "BindReadOnlyPaths",
            "RootDirectory",
            "RootImage",
        ],
    ),
];

/// **Every directive in a unit's text that admin-con's unit must not set**,
/// with the clause it breaks: the list above, and any `Limit` directive (a
/// resource limit passes through to the agent). Comment lines are skipped.
pub fn forbidden_in(unit: &str) -> Vec<(String, &'static str)> {
    let mut found = Vec::new();
    for line in unit.lines() {
        let line = line.trim_start();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.starts_with("Limit") {
            found.push((key.to_owned(), "a resource limit"));
            continue;
        }
        for (clause, keys) in FORBIDDEN {
            if keys.contains(&key) {
                found.push((key.to_owned(), *clause));
            }
        }
    }
    found
}

/// **A connector config as staged** (Spec 8.1): the handover file
/// unchanged, then the box facts from the parameter file, written as TOML
/// so every value is quoted as the format requires.
fn compose(handover: &str, facts: toml::Table) -> String {
    let mut out = handover.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\n# The box's facts, from the parameter file (weaver-web-stage):\n");
    out.push_str(&toml::to_string(&facts).expect("a table of strings and integers serializes"));
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// **A file the tool reads, opened without following a symlink** (Spec
/// 8.1), as the connectors' trust rule reads a config
/// (`client::read_trusted`): open with `O_NOFOLLOW` and `O_NONBLOCK`, then
/// judge that descriptor and read it, so the check and the read are one look
/// at the name and a FIFO never blocks the open.
fn read_regular(what: &str, path: &Path) -> anyhow::Result<Vec<u8>> {
    let (file, _) = open_regular(what, path)?;
    read_all(what, path, file)
}

/// The no-follow open and the regular-file judgement of `read_regular`,
/// answering the descriptor and its metadata, so a caller judges more of the
/// same descriptor before it reads.
fn open_regular(what: &str, path: &Path) -> anyhow::Result<(std::fs::File, std::fs::Metadata)> {
    let file = std::fs::OpenOptions::new()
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
    Ok((file, meta))
}

/// Read the whole of a descriptor `open_regular` gave.
fn read_all(what: &str, path: &Path, mut file: std::fs::File) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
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

/// **A handover file `register` wrote, held to a rule of its own** (Spec
/// 8.1): a regular file, never a
/// symlink, the invoking user's, at `0600` or tighter, judged on the
/// descriptor it is read from. A config names the server the connector will
/// trust and a key file is the connector's key, so the staged copy must not
/// stand for a source anyone else could have written or read. A handover
/// downloaded through a browser arrives under the browser's umask, so the
/// refusal names the mode found and the operator tightens it.
fn handover_file(path: &Path, euid: u32) -> anyhow::Result<String> {
    let what = "the handover file";
    let (file, meta) = open_regular(what, path)?;
    if meta.uid() != euid {
        bail!(
            "{what} {} is owned by uid {}, not the invoking uid {euid}; a file carrying a key is read only from its owner",
            path.display(),
            meta.uid()
        );
    }
    let mode = meta.mode() & 0o7777;
    if mode & !0o600 != 0 {
        bail!(
            "{what} {} has mode {mode:04o}; a file carrying a key is 0600 or tighter, so tighten it (chmod 600) before staging",
            path.display()
        );
    }
    let bytes = read_all(what, path, file)?;
    String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("{what} {} is not UTF-8", path.display()))
}

/// **A connector's key file `register` wrote, beside its config**: held to
/// `handover_file`'s rule, one PKCS #8 ECDSA P-256 PEM block, and the
/// config's certificate over it, checked before anything is written. A
/// refusal never prints the key.
fn handover_key(path: &Path, config: &str, euid: u32) -> anyhow::Result<String> {
    let key = handover_file(path, euid)?;
    if !weaver_connectors::link::key_config::one_key(&key) {
        bail!(
            "the handover key {} is not one PKCS #8 ECDSA P-256 PEM block",
            path.display()
        );
    }
    let certificate = config
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| {
            t.get("certificate")
                .and_then(|c| c.as_str())
                .map(str::to_owned)
        })
        .ok_or_else(|| {
            anyhow::anyhow!(
                "the handover config beside {} carries no certificate",
                path.display()
            )
        })?;
    if !weaver_connectors::link::key_config::over_key(&certificate, &key) {
        bail!(
            "the handover config's certificate is not over the key in {}",
            path.display()
        );
    }
    Ok(key)
}

/// **`<out>` holds keys** (Spec 8.1): absent, or an empty directory of the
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
                    "{} is open to others ({:o}); the staged directory holds keys and must be 0700 or tighter",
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

/// **Stage the install** (Spec 8.1): check, render and compose in memory,
/// then write under `out`, load each staged connector config through its
/// own loader, and write the manifest. A refusal leaves `out` as found.
pub fn stage(params_text: &str, out: &Path, euid: u32) -> anyhow::Result<Staged> {
    refuse_root(euid)?;
    let params: Params = toml::from_str(params_text)
        .map_err(|e| anyhow::anyhow!("the parameter file does not parse: {e}"))?;
    let out = path_ok("--out", &out.display().to_string())?;
    let existed = out_ok(&out, euid)?;
    stage_checked(&params, &out, existed, euid)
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
pub(crate) fn stage_checked(
    params: &Params,
    out: &Path,
    existed: bool,
    euid: u32,
) -> anyhow::Result<Staged> {
    let (dirs, files) = plan(params, euid)?;
    let mut held = Held::Nothing;
    match write(out, existed, &dirs, &files, &mut held) {
        Ok(staged) => Ok(staged),
        Err(e) => {
            clean(out, held);
            Err(e)
        }
    }
}

/// Every check, and every file rendered or composed, before a write.
fn plan(params: &Params, euid: u32) -> anyhow::Result<(Vec<Entry>, Vec<PlannedFile>)> {
    let loc = &params.locations;
    let binaries = path_ok("locations.binaries", &loc.binaries)?;
    let units = path_ok("locations.units", &loc.units)?;
    let config_root = path_ok("locations.config_root", &loc.config_root)?;
    let agents_root = path_ok("locations.agents_root", &loc.agents_root)?;
    if params.server.is_none() && params.connectors.is_none() && params.agents.is_empty() {
        bail!("the parameter file stages nothing: give [server], or [connectors]");
    }
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    // **Each connector's folder**: root's, of the plane's group, 0750, as
    // the connector's trust rule requires of the folder holding its config
    // and key (the brief of 2026-11-27, child 6).
    let mut plane_dirs: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut files: Vec<PlannedFile> = Vec::new();
    let root_file = |destination: PathBuf, mode: &'static str, content: Content| PlannedFile {
        destination,
        owner: "root".to_owned(),
        group: "-".to_owned(),
        mode,
        content,
        config: None,
    };

    if let Some(server) = &params.server {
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
    }

    if params.connectors.is_none() && !params.agents.is_empty() {
        bail!("an [[agent]] is given and [connectors] is missing");
    }
    if let Some(c) = &params.connectors {
        account_ok("connectors.gate_account", &c.gate_account)?;
        account_ok("connectors.admin_account", &c.admin_account)?;
        account_ok("connectors.gate_group", &c.gate_group)?;
        account_ok("connectors.admin_group", &c.admin_group)?;
        admin_path_ok(&c.admin_path)?;
        // **A handover goes with an agent and only then** (Spec 8.1; the
        // operator's rulings of 2026-11-14): an appliance image stages the
        // connectors' half and nothing of an agent, so a handover with no
        // agent is refused and never rides one; the full path, an agent
        // with its handover, is the single-host install's.
        let handover = match (&c.handover, params.agents.is_empty()) {
            (Some(_), true) => bail!(
                "connectors.handover is given and no [[agent]] is: an image stages no agent and takes no handover"
            ),
            (None, false) => bail!("an [[agent]] is given and connectors.handover is missing"),
            (Some(h), false) => path_ok("connectors.handover", h)?,
            // An image: no agent reads it.
            (None, true) => PathBuf::new(),
        };
        let (gate_bin, gate_sum) = program("connectors.gate_con_binary", &c.gate_con_binary)?;
        let (admin_bin, admin_sum) = program("connectors.admin_con_binary", &c.admin_con_binary)?;
        dirs.insert(binaries.clone());
        dirs.insert(units.clone());
        files.push(root_file(
            binaries.join("gate-con"),
            "0755",
            Content::Program(gate_bin, gate_sum),
        ));
        files.push(root_file(
            binaries.join("admin-con"),
            "0755",
            Content::Program(admin_bin, admin_sum),
        ));
        let gate = gate_unit(
            &c.gate_account,
            &c.gate_group,
            &loc.binaries,
            &loc.agents_root,
        )?;
        let admin = admin_unit(
            &c.admin_account,
            &c.admin_group,
            &loc.binaries,
            &loc.config_root,
            &c.admin_path,
        )?;
        files.push(root_file(
            units.join(GATE_UNIT),
            "0644",
            Content::Staged(gate.into_bytes()),
        ));
        files.push(root_file(
            units.join(GATE_PATH_UNIT),
            "0644",
            Content::Staged(gate_path_unit(&loc.agents_root)?.into_bytes()),
        ));
        files.push(root_file(
            units.join(ADMIN_UNIT),
            "0644",
            Content::Staged(admin.into_bytes()),
        ));
        let connectors = config_root.join("connectors");
        dirs.insert(config_root.clone());
        dirs.insert(connectors.clone());

        let mut names = BTreeSet::new();
        for agent in &params.agents {
            crate::link::verbs::well_formed(&agent.r#box, &agent.name)?;
            if !names.insert(agent.name.clone()) {
                bail!("the agent {} is named twice", agent.name);
            }
            let n = &agent.name;
            let member = |m: &str| format!("agent {n}'s {m}");
            for (m, v) in [
                ("gate_socket", &agent.gate_socket),
                ("admin_socket", &agent.admin_socket),
            ] {
                path_ok(&member(m), v)?;
            }
            let from = handover.join(&agent.r#box).join(n);
            let gate_text = handover_file(&from.join("gate-con.toml"), euid)?;
            let gate_key = handover_key(&from.join("gate-con.key"), &gate_text, euid)?;
            let admin_text = handover_file(&from.join("admin-con.toml"), euid)?;
            let admin_key = handover_key(&from.join("admin-con.key"), &admin_text, euid)?;

            let dir = connectors.join(n);
            dirs.insert(dir.clone());
            // **gate-con's config and key go into the agent's own gate part**
            // (Spec 8.1), the folder its units read, which the agent's deploy
            // lays with its group and access list (WeaverAgent's
            // weaver-admin-Spec section 4): the stage lays the two files and
            // no entry for the folder, so nothing here remakes it.
            let gate_dir = agents_root.join(n).join("gate");
            let admin_dir = dir.join("admin");
            plane_dirs.insert(admin_dir.clone(), c.admin_group.clone());
            let gate_key_at = gate_dir.join("gate-con.key");
            let admin_key_at = admin_dir.join("admin-con.key");

            let mut gate_facts = toml::Table::new();
            gate_facts.insert("key_file".into(), gate_key_at.display().to_string().into());
            gate_facts.insert("gate_socket".into(), agent.gate_socket.clone().into());
            let mut admin_facts = toml::Table::new();
            admin_facts.insert("key_file".into(), admin_key_at.display().to_string().into());
            admin_facts.insert("admin_socket".into(), agent.admin_socket.clone().into());
            let grace = agent.stop_grace_secs.unwrap_or(STOP_GRACE.as_secs());
            for (m, v) in [
                ("verb_bound_secs", agent.verb_bound_secs),
                ("stop_grace_secs", agent.stop_grace_secs),
            ] {
                if let Some(v) = v {
                    let v =
                        i64::try_from(v).with_context(|| format!("{} is too large", member(m)))?;
                    admin_facts.insert(m.into(), v.into());
                }
            }
            if let Some(b) = agent.backfill_bytes {
                if b > MAX_BACKFILL_BYTES {
                    bail!(
                        "{} is {b}, over the {MAX_BACKFILL_BYTES} admin-con admits",
                        member("backfill_bytes")
                    );
                }
                let b = i64::try_from(b)
                    .with_context(|| format!("{} is too large", member("backfill_bytes")))?;
                admin_facts.insert("backfill_bytes".into(), b.into());
            }

            // **Root's, of the plane's group, at 0640** (the brief of
            // 2026-11-27, child 6): the connector reads them and writes
            // neither.
            let laid = |destination: PathBuf, group: &str, content: Vec<u8>, config| PlannedFile {
                destination,
                owner: "root".to_owned(),
                group: group.to_owned(),
                mode: "0640",
                content: Content::Staged(content),
                config,
            };
            files.push(laid(
                gate_dir.join("gate-con.toml"),
                &c.gate_group,
                compose(&gate_text, gate_facts).into_bytes(),
                Some((Plane::Gate, n.clone())),
            ));
            files.push(laid(
                gate_key_at,
                &c.gate_group,
                gate_key.into_bytes(),
                None,
            ));
            files.push(laid(
                admin_dir.join("admin-con.toml"),
                &c.admin_group,
                compose(&admin_text, admin_facts).into_bytes(),
                Some((Plane::Admin, n.clone())),
            ));
            files.push(laid(
                admin_key_at,
                &c.admin_group,
                admin_key.into_bytes(),
                None,
            ));
            let drop_in = units.join(format!("weaver-web-admin-con@{n}.service.d"));
            dirs.insert(drop_in.clone());
            files.push(root_file(
                drop_in.join("stop-timeout.conf"),
                "0644",
                Content::Staged(stop_timeout_drop_in(grace)?.into_bytes()),
            ));
        }
    }

    // No file's destination is a directory's, or lies above another
    // destination (Spec 8.1): a program is not copied into the staged tree,
    // so nothing there would collide, and the manifest would list a path as
    // both, which no order applies.
    dirs.extend(plane_dirs.keys().cloned());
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
        .map(|d| {
            let plane = plane_dirs.get(&d);
            Entry {
                kind: Kind::Dir,
                source: PathBuf::new(),
                owner: "root".to_owned(),
                group: plane.cloned().unwrap_or_else(|| "-".to_owned()),
                mode: if plane.is_some() { "0750" } else { "0755" },
                destination: d,
                sha256: None,
            }
        })
        .collect();
    Ok((dirs, files))
}

/// Write the staged tree and the manifest, loading each staged connector
/// config through its own loader before the manifest is written.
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
                if let Some((plane, name)) = &file.config {
                    // The staged copy is the invoking user's, and its key is
                    // laid at `key_file` only when the manifest is applied,
                    // so the config is loaded alone; its key was checked
                    // against its certificate before any write
                    // (`handover_key`).
                    let trust = Trust::invoking();
                    let agent = match plane {
                        Plane::Gate => {
                            GateConConfig::load_unkeyed(&staged, &trust).map(|c| c.link.agent)
                        }
                        Plane::Admin => {
                            AdminConConfig::load_unkeyed(&staged, &trust).map(|c| c.link.agent)
                        }
                    }
                    .with_context(|| {
                        format!(
                            "the staged config for {} does not load as its connector's",
                            file.destination.display()
                        )
                    })?;
                    if &agent != name {
                        bail!(
                            "the handover config staged for {} names the agent {agent:?}, not {name:?}",
                            file.destination.display()
                        );
                    }
                }
                (staged, sha256_hex(bytes))
            }
        };
        entries.push(Entry {
            kind: Kind::File,
            source,
            destination: file.destination.clone(),
            owner: file.owner.clone(),
            group: file.group.clone(),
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
