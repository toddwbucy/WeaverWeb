//! conforms: web-the-install-is-staged-unprivileged-from-named-parameters
//!
//! The staging tool (Spec 8.1) against invented parameters in a temporary
//! directory: every location and account here is made up, and nothing is
//! placed anywhere but under the test's own directory.

use crate::stage::{self, MANIFEST_HEADER};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

fn euid() -> u32 {
    // SAFETY: geteuid takes nothing and cannot fail.
    unsafe { libc::geteuid() }
}

/// The temporary directory: a stand-in server program and a parameter file
/// naming it.
struct Rig {
    dir: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        let dir = crate::test_dir::tempdir().unwrap();
        let rig = Rig { dir };
        std::fs::create_dir(rig.p("bin")).unwrap();
        crate::test_dir::script(&rig.p("bin/weaver-web"), "exit 0\n");
        rig
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn s(&self, rel: &str) -> String {
        self.p(rel).display().to_string()
    }

    fn out(&self) -> PathBuf {
        self.p("staged")
    }

    fn locations(&self) -> String {
        format!(
            "[locations]\nbinaries = \"{}\"\nunits = \"{}\"\nconfig_root = \"{}\"\n",
            self.s("bin"),
            self.s("units"),
            self.s("config")
        )
    }

    fn server(&self) -> String {
        format!(
            "\n[server]\naccount = \"web-acct\"\nbinary = \"{}\"\ndatabase = \"weaver_db\"\n",
            self.s("bin/weaver-web")
        )
    }

    /// The whole parameter file.
    fn params(&self) -> String {
        format!("{}{}", self.locations(), self.server())
    }

    fn stage(&self, params: &str) -> anyhow::Result<stage::Staged> {
        stage::stage(params, &self.out(), euid())
    }

    /// The staged copy of a destination.
    fn staged(&self, destination: &str) -> PathBuf {
        self.out()
            .join("files")
            .join(destination.trim_start_matches('/'))
    }

    fn read_staged(&self, destination: &str) -> String {
        std::fs::read_to_string(self.staged(destination)).unwrap()
    }
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

#[test]
fn a_render_stages_the_servers_units_with_the_properties_spec_8_1_names() {
    let rig = Rig::new();
    let staged = rig.stage(&rig.params()).expect("stages");
    assert_eq!(staged.lines, 7, "2 directories and 5 files");
    let (bin, cfg, units) = (rig.s("bin"), rig.s("config"), rig.s("units"));
    let server = rig.read_staged(&format!("{units}/{}", stage::SERVER_UNIT));
    for line in [
        "User=web-acct",
        "UMask=0077",
        "Wants=network-online.target",
        "After=network-online.target",
        "Restart=on-failure",
        "RestartSec=5",
        "WantedBy=multi-user.target",
    ] {
        assert!(has_line(&server, line), "{line} missing from:\n{server}");
    }
    assert!(
        !server.lines().any(|l| l.starts_with("Group=")),
        "no Group=: {server}"
    );
    assert!(
        server
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .all(|l| !l.contains('@')),
        "a placeholder left in:\n{server}"
    );
    assert!(has_line(
        &server,
        &format!("ExecStart={bin}/weaver-web --config {cfg}/config.toml serve")
    ));
}

/// **The path a unit line names**: `prefix`'s one line, `strip` taken off
/// its front, or `None` where no line or more than one starts with it.
fn read_at<'a>(unit: &'a str, prefix: &str, strip: &str) -> Option<&'a str> {
    let mut lines = unit.lines().filter(|l| l.starts_with(prefix));
    let line = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    line.strip_prefix(strip)
}

#[test]
fn the_units_pass_the_service_managers_verifier() {
    match std::process::Command::new("systemd-analyze")
        .arg("--version")
        .output()
    {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipped: systemd-analyze is not installed, so the units were not verified");
            return;
        }
        Err(e) => panic!("systemd-analyze did not run: {e}"),
        Ok(_) => {}
    }
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let units = rig.s("units");
    let check = crate::test_dir::tempdir().unwrap();
    let mut files = Vec::new();
    for unit in [
        stage::SERVER_UNIT,
        stage::AUTHORITY_INIT_UNIT,
        stage::DUMP_UNIT,
        stage::DUMP_TIMER,
    ] {
        let to = check.path().join(unit);
        std::fs::copy(rig.staged(&format!("{units}/{unit}")), &to).unwrap();
        files.push(to);
    }
    // The verifier loads the machine's own units too and says what is wrong
    // with those, so it is shown ours alone, beside empty ones for the
    // targets every unit depends on, which an older verifier must find.
    for target in ["sysinit", "basic", "shutdown"] {
        std::fs::write(
            check.path().join(format!("{target}.target")),
            "[Unit]\nDescription=Stands in for the machine's own\nDefaultDependencies=no\n",
        )
        .unwrap();
    }
    let out = std::process::Command::new("systemd-analyze")
        .env("SYSTEMD_UNIT_PATH", check.path())
        .arg("verify")
        .arg("--man=no")
        .args(&files)
        .output()
        .unwrap();
    // The verifier warns and still exits 0 on an unknown key or a value it
    // cannot parse (measured 2026-11-11), so its error stream must be empty.
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stderr.trim().is_empty(),
        "status {:?}, stderr:\n{stderr}",
        out.status
    );
}

#[test]
fn every_parameter_out_of_shape_is_refused_and_writes_nothing() {
    let rig = Rig::new();
    let full = rig.params();
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "a missing member",
            full.replace(&format!("units = \"{}\"\n", rig.s("units")), ""),
            "missing field `units`",
        ),
        (
            "an unknown member",
            full.replace("[locations]\n", "[locations]\nbin = \"/x\"\n"),
            "unknown field `bin`",
        ),
        (
            "a relative path",
            full.replace(&rig.s("config"), "relative/config"),
            "is not an absolute path",
        ),
        (
            "a .. component",
            full.replace(&rig.s("config"), &format!("{}/x/../config", rig.s(""))),
            "empty, . or .. component",
        ),
        (
            "a trailing separator",
            full.replace(
                &format!("\"{}\"", rig.s("config")),
                &format!("\"{}/\"", rig.s("config")),
            ),
            "ends with a separator",
        ),
        (
            "a character the unit syntax reads",
            full.replace(&rig.s("config"), &format!("{} x", rig.s("config"))),
            "which a unit would read",
        ),
        (
            "a database name out of its grammar",
            full.replace("database = \"weaver_db\"", "database = \"postgres:///x\""),
            "server.database \"postgres:///x\" is not a database name the dump carries",
        ),
        (
            "a database name of mixed case, told why",
            full.replace("database = \"weaver_db\"", "database = \"Weaver_Db\""),
            "server.database \"Weaver_Db\" is not a database name the dump carries: it holds an uppercase letter, and PostgreSQL folds a name written without quotes to lowercase",
        ),
        (
            "a database name read as an option",
            full.replace("database = \"weaver_db\"", "database = \"-x\""),
            "server.database \"-x\" is not a database name",
        ),
        (
            "a missing database",
            full.replace("database = \"weaver_db\"\n", ""),
            "missing field `database`",
        ),
        (
            "an account out of its grammar",
            full.replace("account = \"web-acct\"", "account = \"Web\""),
            "server.account \"Web\" is not a portable user name",
        ),
        (
            "nothing to stage",
            rig.locations(),
            "stages nothing: give [server]",
        ),
        (
            "a program that is a directory",
            full.replace(&rig.s("bin/weaver-web"), &rig.s("bin")),
            "is not a regular file",
        ),
        (
            "a missing program",
            full.replace(&rig.s("bin/weaver-web"), &rig.s("bin/absent")),
            "is missing",
        ),
        (
            "a location that is a program's destination",
            full.replace(
                &format!("units = \"{}\"", rig.s("units")),
                &format!("units = \"{}\"", rig.s("bin/weaver-web")),
            ),
            "is a file's destination and a directory's",
        ),
        (
            "a location under a program's destination",
            full.replace(
                &format!("units = \"{}\"", rig.s("units")),
                &format!("units = \"{}\"", rig.s("bin/weaver-web/units")),
            ),
            "lies under it",
        ),
    ];
    for (case, params, expect) in cases {
        let e = rig.stage(&params).expect_err(case);
        assert!(format!("{e:#}").contains(expect), "{case}: {e:#}");
        assert!(!rig.out().exists(), "{case}: a refusal leaves no directory");
    }

    // A program that is a symlink.
    std::os::unix::fs::symlink(rig.p("bin/weaver-web"), rig.p("web-link")).unwrap();
    let e = rig
        .stage(&full.replace(&rig.s("bin/weaver-web"), &rig.s("web-link")))
        .expect_err("a symlink");
    assert!(
        format!("{e:#}").contains("server.binary") && format!("{e:#}").contains("is a symlink"),
        "{e:#}"
    );
    assert!(!rig.out().exists());

    // An <out> that is not empty, and one open to others: each left as found.
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(rig.out())
        .unwrap();
    std::fs::write(rig.out().join("left"), b"x").unwrap();
    let e = rig.stage(&full).expect_err("not empty");
    assert!(format!("{e:#}").contains("is not empty"), "{e:#}");
    let left: Vec<_> = std::fs::read_dir(rig.out()).unwrap().collect();
    assert_eq!(left.len(), 1, "nothing written beside what stood");
    std::fs::remove_file(rig.out().join("left")).unwrap();
    std::fs::set_permissions(rig.out(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let e = rig.stage(&full).expect_err("open to others");
    assert!(format!("{e:#}").contains("open to others"), "{e:#}");
    assert_eq!(std::fs::read_dir(rig.out()).unwrap().count(), 0);

    // An <out> that is not the operator's own: the tool is handed a uid that
    // is not the directory's owner.
    std::fs::set_permissions(rig.out(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let e = stage::stage(&full, &rig.out(), euid() + 1).expect_err("not the operator's own");
    assert!(
        format!("{e:#}").contains("is not the operator's own directory"),
        "{e:#}"
    );
    assert_eq!(std::fs::read_dir(rig.out()).unwrap().count(), 0);
}

/// **A failure after the writes begin leaves `<out>` as it was found** (Spec
/// 8.1): the units' location here has a component too long for a file
/// system to make, which every check admits and the first staged unit meets,
/// after `<out>` and its `files/` are made. Once with `<out>` absent, once
/// with it standing empty.
///
/// Perturbation: make `clean` remove nothing, and what the run made stands.
#[test]
fn a_failure_after_the_writes_begin_leaves_out_as_found() {
    for stood in [false, true] {
        let rig = Rig::new();
        if stood {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(rig.out())
                .unwrap();
        }
        let long = rig.s(&"u".repeat(300));
        let e = rig
            .stage(&rig.params().replace(&rig.s("units"), &long))
            .expect_err("a name no file system makes");
        assert!(
            format!("{e:#}").contains("cannot be made"),
            "stood {stood}: {e:#}"
        );
        assert_eq!(rig.out().exists(), stood, "stood {stood}");
        if stood {
            assert_eq!(std::fs::read_dir(rig.out()).unwrap().count(), 0);
        }
    }
}

/// **A parameter file written for the connectors is refused by name** (Spec
/// 8.1): the one sentence says which members it gives and what to do, and
/// `<out>` is not made.
fn refused_for(rig: &Rig, params: &str, members: &str) {
    let e = rig.stage(params).expect_err(members);
    assert_eq!(
        format!("{e:#}"),
        format!(
            "the parameter file gives {members}, which the stage no longer takes: the connectors are installed on the agent's appliance from the agent's own release (WeaverAgent), and pairing lays an agent's files; take these members out of the file"
        )
    );
    assert!(
        !rig.out().exists(),
        "{members}: a refusal leaves no directory"
    );
}

const OLD_CONNECTORS: &str = "\n[connectors]\ngate_account = \"gate-acct\"\n";
const OLD_AGENT: &str = "\n[[agent]]\nbox = \"box1\"\nname = \"a1\"\n";

/// `params` with `agents_root` in its `[locations]`.
fn with_agents_root(rig: &Rig) -> String {
    rig.params().replace(
        "[locations]\n",
        &format!("[locations]\nagents_root = \"{}\"\n", rig.s("agents")),
    )
}

#[test]
fn an_old_file_with_connectors_is_refused_and_told_what_to_do() {
    let rig = Rig::new();
    let params = format!("{}{OLD_CONNECTORS}", rig.params());
    refused_for(&rig, &params, "[connectors]");
}

#[test]
fn an_old_file_with_an_agent_is_refused_and_told_what_to_do() {
    let rig = Rig::new();
    let params = format!("{}{OLD_AGENT}", rig.params());
    refused_for(&rig, &params, "[[agent]]");
}

#[test]
fn an_old_file_with_agents_root_is_refused_and_told_what_to_do() {
    let rig = Rig::new();
    refused_for(&rig, &with_agents_root(&rig), "locations.agents_root");
}

#[test]
fn an_old_file_with_all_three_members_names_all_three() {
    let rig = Rig::new();
    let params = format!("{}{OLD_CONNECTORS}{OLD_AGENT}", with_agents_root(&rig));
    refused_for(
        &rig,
        &params,
        "[connectors], [[agent]], locations.agents_root",
    );
}

/// **The manifest is exactly what was staged, parents first** (Spec 8.1):
/// every directory before what stands in it, a program's source the built
/// binary and a unit's its staged copy, each with its owner, mode and sum,
/// and nothing else written under `<out>`. The units' location lies under
/// the programs', so the order of the two directories is a claim.
#[test]
fn the_manifest_names_every_directory_and_file_parents_first() {
    use sha2::{Digest, Sha256};
    let rig = Rig::new();
    let (bin, units) = (rig.s("bin"), rig.s("bin/units"));
    let staged = rig
        .stage(&rig.params().replace(&rig.s("units"), &units))
        .expect("stages");
    let sum = |bytes: &[u8]| -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let program = format!("{bin}/weaver-web");
    let names = [
        stage::SERVER_UNIT,
        stage::AUTHORITY_INIT_UNIT,
        stage::DUMP_UNIT,
        stage::DUMP_TIMER,
    ];
    let mut expected = vec![
        MANIFEST_HEADER.to_owned(),
        format!("dir\t-\t{bin}\troot\t-\t0755\t-"),
        format!("dir\t-\t{units}\troot\t-\t0755\t-"),
        format!(
            "file\t{program}\t{program}\troot\t-\t0755\t{}",
            sum(&std::fs::read(&program).unwrap())
        ),
    ];
    for name in names {
        let destination = format!("{units}/{name}");
        let source = rig.staged(&destination);
        expected.push(format!(
            "file\t{}\t{destination}\troot\t-\t0644\t{}",
            source.display(),
            sum(&std::fs::read(&source).unwrap())
        ));
    }
    assert_eq!(
        std::fs::read_to_string(&staged.manifest).unwrap(),
        expected.join("\n") + "\n"
    );
    let mut written = vec![staged.manifest.clone()];
    written.extend(names.map(|name| rig.staged(&format!("{units}/{name}"))));
    written.sort();
    let found: Vec<PathBuf> = snapshot(&rig.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(found, written, "nothing but the units and the manifest");
}

/// Every staged file under `<out>`, with its bytes, and the manifest's text.
fn snapshot(out: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![out.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_second_run_on_the_same_out_is_refused_and_removes_nothing_of_the_first() {
    // Two runs whose checks of <out> both passed before either wrote: the
    // first stages, then the second comes to write. Once with <out> absent at
    // both checks, once with <out> standing empty.
    for stood in [false, true] {
        let rig = Rig::new();
        if stood {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(rig.out())
                .unwrap();
        }
        let params: stage::Params = toml::from_str(&rig.params()).unwrap();
        rig.stage(&rig.params()).expect("the first run stages");
        let before = snapshot(&rig.out());
        assert!(before.len() > 1, "stood {stood}: the first run's files");
        let e = stage::stage_checked(&params, &rig.out(), stood)
            .expect_err("the second run is refused");
        assert!(
            format!("{e:#}").contains("cannot be made"),
            "stood {stood}: {e:#}"
        );
        assert_eq!(
            snapshot(&rig.out()),
            before,
            "stood {stood}: the first run's staged files and manifest stand, unchanged"
        );
    }
}

#[test]
fn a_relative_out_is_taken_against_the_working_directory_lexically() {
    let cwd = Path::new("/w");
    for (out, expect) in [
        ("./staged", "/w/staged"),
        ("staged/", "/w/staged"),
        ("a/./b//c/", "/w/a/b/c"),
        ("/x/./y/", "/x/y"),
    ] {
        assert_eq!(
            stage::out_path(cwd, Path::new(out)).display().to_string(),
            expect,
            "{out}"
        );
    }
    // A `..` is kept, so the path rule refuses it as in any path.
    let up = stage::out_path(cwd, Path::new("../x"));
    assert_eq!(up.display().to_string(), "/w/../x");
    assert!(stage::path_ok("--out", &up.display().to_string()).is_err());
    // A relative <out> taken so stages.
    let rig = Rig::new();
    let out = stage::out_path(rig.dir.path(), Path::new("./staged/"));
    assert_eq!(out.display().to_string(), rig.out().display().to_string());
    stage::stage(&rig.params(), &out, euid()).expect("stages");
}

#[test]
fn a_template_parameter_the_tool_does_not_fill_is_refused() {
    let e = stage::render(
        "[Service]\nUser=@ACCOUNT@\nExecStart=@BINARIES@/x\n",
        &[("ACCOUNT", "a")],
    )
    .expect_err("BINARIES is not filled");
    assert!(format!("{e:#}").contains("@BINARIES@"), "{e:#}");
    // A comment may name a placeholder, and an @ before a lowercase word is
    // not one.
    let rendered = stage::render(
        "# each @NAME@ is a parameter\nUser=@ACCOUNT@\nDescription=x@host\n",
        &[("ACCOUNT", "a")],
    )
    .expect("renders");
    assert!(has_line(&rendered, "User=a"), "{rendered}");
}

#[test]
fn the_tool_refuses_to_run_as_root() {
    let rig = Rig::new();
    let e = stage::stage(&rig.params(), &rig.out(), 0).expect_err("root");
    assert!(format!("{e:#}").contains("never as root"), "{e:#}");
    assert!(!rig.out().exists());
}

/// **The server's unit lays the directories the config's defaults name, and
/// the store's dump is staged with it** (Spec 8.5; the operator's ruling of
/// 2026-12-22): one `StateDirectory=` naming the trace store, the state,
/// the authority and the dump's folder inside it, and the model cache, each
/// the config's default under `/var/lib`; the dump unit runs as the
/// server's account at its umask, lays its own folder, dumps the
/// parameter's database in pg_dump's custom format into the config's dump
/// folder and keeps [`stage::DUMPS_KEPT`], ordered after
/// `postgresql.service` so the run caught up at boot waits for a local
/// store; its timer starts it once a day and catches up a day missed.
///
/// Perturbation: drop `weaver/models` from the server's `StateDirectory=`,
/// or point the dump's `cd` elsewhere, and the comparison with the config's
/// defaults fails; keep eight dumps in the template (`tail -z -n +8`), and
/// `tail -z -n +7` is not found; drop the dump's `After=postgresql.service`,
/// and its line is missing.
#[test]
fn the_server_unit_lays_the_data_directories_and_the_dump_is_staged() {
    use crate::config::{
        DEFAULT_AUTHORITY_DIR, DEFAULT_MODEL_CACHE, DEFAULT_TRACE_STORE, DUMP_DIR,
    };
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let units = rig.s("units");
    let server = rig.read_staged(&format!("{units}/{}", stage::SERVER_UNIT));
    let dump = rig.read_staged(&format!("{units}/{}", stage::DUMP_UNIT));
    let timer = rig.read_staged(&format!("{units}/{}", stage::DUMP_TIMER));
    let under = |p: &str| {
        p.strip_prefix("/var/lib/")
            .expect("under /var/lib")
            .to_owned()
    };
    let state = Path::new(DEFAULT_AUTHORITY_DIR)
        .parent()
        .unwrap()
        .display()
        .to_string();
    let laid = [
        under(DEFAULT_TRACE_STORE),
        under(&state),
        under(DEFAULT_AUTHORITY_DIR),
        under(DUMP_DIR),
        under(DEFAULT_MODEL_CACHE),
    ];
    assert_eq!(
        read_at(&server, "StateDirectory=", "StateDirectory="),
        Some(laid.join(" ").as_str()),
        "{server}"
    );
    for line in [
        "Type=oneshot",
        "User=web-acct",
        "UMask=0077",
        "After=postgresql.service",
        &format!("StateDirectory={}", under(DUMP_DIR)),
    ] {
        assert!(has_line(&dump, line), "{line} missing from:\n{dump}");
    }
    let script = dump_script(&dump);
    for part in [
        format!("cd {DUMP_DIR} && "),
        format!(
            "pg_dump -Fc --lock-wait-timeout={} --file=\"$name.partial\" weaver_db && ",
            stage::DUMP_LOCK_WAIT_MS
        ),
        // The prune reads the dumps other than this run's own, which it
        // never removes, and keeps the newest six of them.
        format!(
            "! -name \"$name\" -print0 | LC_ALL=C sort -rz | tail -z -n +{} ",
            stage::DUMPS_KEPT
        ),
    ] {
        assert!(script.contains(&part), "{part} missing from:\n{script}");
    }
    assert!(
        dump.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .all(|l| !l.contains('@')),
        "a placeholder left in:\n{dump}"
    );
    for line in [
        "[Timer]",
        "OnCalendar=daily",
        "Persistent=true",
        "WantedBy=timers.target",
    ] {
        assert!(has_line(&timer, line), "{line} missing from:\n{timer}");
    }
}

/// **The dump is bounded in time, twice** (Spec 8.1): a oneshot has no start
/// timeout by default, so a pg_dump waiting on a table's lock would leave
/// the unit `activating`, never the `failed` the guide tells the operator to
/// look for, and the timer could start no other run. The staged unit
/// carries one `TimeoutStartSec=` of [`stage::DUMP_START_TIMEOUT_SECS`], an
/// hour and under the day between two runs, and its pg_dump one
/// `--lock-wait-timeout=` of [`stage::DUMP_LOCK_WAIT_MS`], inside that
/// bound, so a held lock is named by pg_dump's own error first.
///
/// Perturbation: drop `TimeoutStartSec=3600` from the template, and the
/// unit's start timeouts are none; drop `--lock-wait-timeout=60000` from its
/// command, and pg_dump's lock waits are none.
#[test]
fn the_dump_is_bounded_in_time() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let dump = rig.read_staged(&format!("{}/{}", rig.s("units"), stage::DUMP_UNIT));
    let timeouts: Vec<&str> = dump
        .lines()
        .filter(|l| l.starts_with("TimeoutStartSec=") || l.starts_with("TimeoutSec="))
        .collect();
    assert_eq!(
        timeouts,
        [format!("TimeoutStartSec={}", stage::DUMP_START_TIMEOUT_SECS).as_str()],
        "the unit's start timeouts:\n{dump}"
    );
    let script = dump_script(&dump);
    let waits: Vec<&str> = script
        .split_whitespace()
        .filter(|word| word.starts_with("--lock-wait-timeout"))
        .collect();
    assert_eq!(
        waits,
        [format!("--lock-wait-timeout={}", stage::DUMP_LOCK_WAIT_MS).as_str()],
        "pg_dump's lock waits:\n{script}"
    );
    assert!(
        script.contains(&format!(
            " && pg_dump -Fc --lock-wait-timeout={} ",
            stage::DUMP_LOCK_WAIT_MS
        )),
        "the wait is pg_dump's own option:\n{script}"
    );
    let (start, wait) = (stage::DUMP_START_TIMEOUT_SECS, stage::DUMP_LOCK_WAIT_MS);
    assert!(
        wait / 1000 < start && start < 24 * 60 * 60,
        "the lock's wait ends inside the run's bound, and the run's inside a day"
    );
}

/// **The authority is made once, by hand, by a unit of its own, and the
/// server's unit never mints** (Spec 8 and 8.1): the staged init unit is a
/// oneshot run as the server's account at its umask, after
/// `postgresql.service`, running `authority init` against the server's
/// config, under the same `StateDirectory=` line as the server's unit, so
/// the directories stand and are the account's before the mint; it has no
/// `[Install]` section, so nothing starts it at boot. The server's unit
/// carries no `ExecStartPre=` and names no `authority` verb.
///
/// Perturbation: drop `weaver/models` from the init unit's
/// `StateDirectory=`, and it differs from the server's; give the init unit
/// `WantedBy=multi-user.target`, and it is started at boot; add an
/// `ExecStartPre=` running `authority init` to the server's unit, and the
/// server mints at its start.
#[test]
fn the_authority_is_made_once_by_hand_and_the_server_never_mints() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let (bin, cfg, units) = (rig.s("bin"), rig.s("config"), rig.s("units"));
    let server = rig.read_staged(&format!("{units}/{}", stage::SERVER_UNIT));
    let init = rig.read_staged(&format!("{units}/{}", stage::AUTHORITY_INIT_UNIT));
    for line in [
        "[Service]",
        "Type=oneshot",
        "User=web-acct",
        "UMask=0077",
        "After=postgresql.service",
        &format!("ExecStart={bin}/weaver-web --config {cfg}/config.toml authority init"),
    ] {
        assert!(has_line(&init, line), "{line} missing from:\n{init}");
    }
    let laid = read_at(&server, "StateDirectory=", "StateDirectory=").expect("the server's");
    assert_eq!(
        read_at(&init, "StateDirectory=", "StateDirectory="),
        Some(laid),
        "the init lays what the server's unit lays:\n{init}"
    );
    let code = |unit: &str| -> Vec<String> {
        unit.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    let init_code = code(&init);
    assert!(
        !init_code
            .iter()
            .any(|l| l == "[Install]" || l.starts_with("WantedBy=")),
        "started by hand, never at boot:\n{init}"
    );
    assert!(
        init_code.iter().all(|l| !l.contains('@')),
        "a placeholder left in:\n{init}"
    );
    for line in code(&server) {
        assert!(
            !line.starts_with("ExecStartPre=") && !line.contains(" authority "),
            "the server's unit never mints: {line}"
        );
    }
}

/// **Every unit that lays the data's directories keeps them at 0700**
/// (Spec 8.1 and 8.5): each staged unit carrying a `StateDirectory=` line
/// carries `StateDirectoryMode=0700` once, since without it the service
/// manager sets each directory it names to 0755 at every start, over the
/// authority's 0700, and every local account could list the agents under
/// the trace store. The server's, the authority init's and the dump's units
/// are the ones that lay them, and every staged unit file is read, so a
/// later one is held too.
///
/// Perturbation: drop `StateDirectoryMode=0700` from the server's unit, or
/// from the dump's, and that unit is named.
#[test]
fn every_unit_that_lays_the_data_directories_keeps_them_at_0700() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let mut laying = Vec::new();
    for entry in std::fs::read_dir(rig.staged(&rig.s("units"))).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let unit = std::fs::read_to_string(&path).unwrap();
        if !unit.lines().any(|l| l.starts_with("StateDirectory=")) {
            continue;
        }
        let modes: Vec<&str> = unit
            .lines()
            .filter(|l| l.starts_with("StateDirectoryMode="))
            .collect();
        assert_eq!(modes, ["StateDirectoryMode=0700"], "{name}:\n{unit}");
        laying.push(name);
    }
    laying.sort();
    assert_eq!(
        laying,
        [
            stage::AUTHORITY_INIT_UNIT,
            stage::DUMP_UNIT,
            stage::SERVER_UNIT
        ]
    );
}

/// **The dump unit's command as the shell receives it**: the `ExecStart=`
/// line's quoted script, with the service manager's `%%` and `$$` read as
/// `%` and `$`.
fn dump_script(unit: &str) -> String {
    read_at(unit, "ExecStart=", "ExecStart=/bin/sh -c '")
        .and_then(|s| s.strip_suffix('\''))
        .expect("one ExecStart= running a quoted script")
        .replace("%%", "%")
        .replace("$$", "$")
}

/// **A folder to run the staged dump in**, with a stand-in pg_dump of
/// `body` first on a `PATH` holding only it and the system's tools, the
/// stand-in checked to stand before any run, so no run reaches a database.
struct DumpRun {
    _work: tempfile::TempDir,
    folder: PathBuf,
    fake: PathBuf,
    script: String,
}

impl DumpRun {
    fn new(body: &str) -> DumpRun {
        let rig = Rig::new();
        rig.stage(&rig.params()).expect("stages");
        let dump = rig.read_staged(&format!("{}/{}", rig.s("units"), stage::DUMP_UNIT));
        let work = crate::test_dir::tempdir().unwrap();
        let folder = work.path().join("database");
        let fake = work.path().join("bin");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&fake).unwrap();
        let pg_dump = fake.join("pg_dump");
        crate::test_dir::script(&pg_dump, body);
        assert!(pg_dump.is_file(), "the stand-in stands before the run");
        let script = dump_script(&dump).replace(
            &format!("cd {} ", crate::config::DUMP_DIR),
            &format!("cd {} ", folder.display()),
        );
        DumpRun {
            _work: work,
            folder,
            fake,
            script,
        }
    }

    fn run(&self) -> std::process::Output {
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&self.script)
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.fake.display()))
            .output()
            .unwrap()
    }

    /// The folder's names, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The regular files named as a dump, sorted.
    fn dumps(&self) -> Vec<String> {
        self.names()
            .into_iter()
            .filter(|n| n.ends_with(".dump") && self.folder.join(n).is_file())
            .collect()
    }

    /// The regular files named in the form the unit writes,
    /// `weaver-web-<YYYYMMDD>T<HHMMSS>Z.dump`, sorted.
    fn dated(&self) -> Vec<String> {
        self.dumps().into_iter().filter(|n| is_dated(n)).collect()
    }

    /// The one dump of the form that is none of `planted`: this run's own.
    fn written(&self, planted: &[String]) -> String {
        let new: Vec<String> = self
            .dated()
            .into_iter()
            .filter(|n| !planted.contains(n))
            .collect();
        assert_eq!(
            new.len(),
            1,
            "the dump just written stands: {:?}",
            self.names()
        );
        new.into_iter().next().unwrap()
    }

    /// Nine older dumps, each its own bytes; their names, oldest first.
    fn nine_older(&self) -> Vec<String> {
        (1..=9)
            .map(|day| {
                let name = format!("weaver-web-2026010{day}T000000Z.dump");
                std::fs::write(self.folder.join(&name), format!("old {day}")).unwrap();
                name
            })
            .collect()
    }
}

/// Whether `name` is of the form the dump unit writes:
/// `weaver-web-<YYYYMMDD>T<HHMMSS>Z.dump`, ASCII digits alone.
fn is_dated(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("weaver-web-")
        .and_then(|n| n.strip_suffix(".dump"))
    else {
        return false;
    };
    let b = stamp.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
}

/// A stand-in pg_dump that writes its arguments into its `--file` and
/// exits 0, as a whole dump.
const WHOLE: &str = "for a in \"$@\"; do case \"$a\" in --file=*) f=\"${a#--file=}\";; esac; done\nprintf '%s\\n' \"$*\" > \"$f\"\n";

/// **A dump is renamed into place whole, the newest seven are kept, and a
/// run cut short leaves nothing at the next** (Spec 8.1): the staged
/// command run in a temporary folder holding nine older dumps, a partial
/// one a cut run left, a file of the operator's, and a directory named as a
/// dump with a file in it, with a stand-in pg_dump. After it the folder
/// holds the new dump, written by the stand-in with the custom format, the
/// lock's wait and the parameter's database, the six newest older dumps, no
/// partial file, and the operator's file and the directory untouched.
/// No test reaches a database.
///
/// Perturbation: keep the newest eight (`tail -z -n +8`), and eight dumps
/// remain; drop the `rm` of a partial file, and the cut run's stays; drop
/// `-type f` from the prune's `find`, and the directory is counted among
/// the six others kept, so six dumps remain.
#[test]
fn the_dump_keeps_the_newest_seven_and_leaves_no_partial() {
    let at = DumpRun::new(WHOLE);
    let planted = at.nine_older();
    std::fs::write(
        at.folder.join("weaver-web-20260110T000000Z.dump.partial"),
        b"cut",
    )
    .unwrap();
    std::fs::write(at.folder.join("notes.txt"), b"the operator's").unwrap();
    let named_as_a_dump = at.folder.join("weaver-web-20261231T000000Z.dump");
    std::fs::create_dir(&named_as_a_dump).unwrap();
    std::fs::write(named_as_a_dump.join("inside.txt"), b"kept").unwrap();
    let out = at.run();
    assert!(
        out.status.success(),
        "{:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let names = at.names();
    let dumps = at.dumps();
    assert_eq!(dumps.len(), stage::DUMPS_KEPT, "{names:?}");
    assert_eq!(dumps[0], "weaver-web-20260104T000000Z.dump", "{names:?}");
    assert!(!names.iter().any(|n| n.ends_with(".partial")), "{names:?}");
    assert!(names.contains(&"notes.txt".to_owned()), "{names:?}");
    assert_eq!(
        std::fs::read(named_as_a_dump.join("inside.txt")).unwrap(),
        b"kept",
        "a directory named as a dump is never read as one"
    );
    let new = at.written(&planted);
    let args = std::fs::read_to_string(at.folder.join(&new)).unwrap();
    assert_eq!(
        args.trim_end(),
        format!(
            "-Fc --lock-wait-timeout={} --file={new}.partial weaver_db",
            stage::DUMP_LOCK_WAIT_MS
        ),
        "{names:?}"
    );
}

/// **The prune never removes the dump its run just wrote** (Spec 8.1): the
/// staged command run in a folder already holding seven dumps dated after
/// the run, as a clock since set back leaves them, each sorting above the
/// run's own name. The run succeeds, its own dump stands with the stand-in's
/// bytes, seven dumps of the form stand in all, and of the seven later ones
/// the oldest is the one removed. Before this guard the run wrote its dump,
/// removed it as the eighth by name and exited 0, every day until the
/// clock passed the later names.
///
/// Perturbation: let the prune read this run's own dump with the others
/// (drop `! -name "$name"` from its `find`), and the dump just written is
/// gone, the seven later ones standing.
#[test]
fn the_dump_just_written_is_never_pruned_under_later_names() {
    let at = DumpRun::new(WHOLE);
    let later: Vec<String> = (1..=7)
        .map(|day| format!("weaver-web-9999010{day}T000000Z.dump"))
        .collect();
    for name in &later {
        std::fs::write(at.folder.join(name), format!("later {name}")).unwrap();
    }
    let out = at.run();
    assert!(
        out.status.success(),
        "{:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let names = at.names();
    let new = at.written(&later);
    assert!(
        new.as_str() < later[0].as_str(),
        "the run's own name sorts under every later one: {names:?}"
    );
    assert!(
        std::fs::read_to_string(at.folder.join(&new))
            .unwrap()
            .starts_with("-Fc "),
        "the stand-in's bytes: {names:?}"
    );
    let dated = at.dated();
    assert_eq!(dated.len(), stage::DUMPS_KEPT, "{names:?}");
    assert_eq!(
        dated[1..],
        later[1..],
        "the newest six of the others stand, and the oldest of them is removed: {names:?}"
    );
    for name in &later[1..] {
        assert_eq!(
            std::fs::read_to_string(at.folder.join(name)).unwrap(),
            format!("later {name}"),
            "a later dump untouched"
        );
    }
}

/// **A dump the operator named by hand is never counted and never removed**
/// (Spec 8.1): the prune reads only regular files named in the form the
/// unit writes, `weaver-web-<YYYYMMDD>T<HHMMSS>Z.dump`. The staged command
/// run in a folder holding nine older dumps and five names outside the
/// form: one kept before an upgrade, which sorts above every dated name,
/// one whose name holds a blank, one a digit short, one with a letter in
/// its date, and one with a suffix after `.dump`. After the run each of the
/// five stands with its own bytes, and the dated dumps are seven: the new
/// one and the six newest older ones.
///
/// Perturbation: match any `weaver-web-*.dump` in the prune's `find`, and
/// the dumps named by hand are counted, the oldest of them removed.
#[test]
fn a_dump_named_by_hand_is_never_counted_or_removed() {
    let at = DumpRun::new(WHOLE);
    let planted = at.nine_older();
    let by_hand = [
        "weaver-web-before-upgrade.dump",
        "weaver-web-00 old.dump",
        "weaver-web-2026010T000000Z.dump",
        "weaver-web-2026O101T000000Z.dump",
        "weaver-web-20260101T000000Z.dump.kept",
    ];
    for name in by_hand {
        assert!(!is_dated(name), "{name} is outside the form");
        std::fs::write(at.folder.join(name), format!("by hand: {name}")).unwrap();
    }
    let out = at.run();
    assert!(
        out.status.success(),
        "{:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let names = at.names();
    for name in by_hand {
        assert_eq!(
            std::fs::read_to_string(at.folder.join(name)).ok(),
            Some(format!("by hand: {name}")),
            "a dump named by hand stands, {name}: {names:?}"
        );
    }
    let new = at.written(&planted);
    let mut kept: Vec<String> = planted[3..].to_vec();
    kept.push(new);
    kept.sort();
    assert_eq!(
        at.dated(),
        kept,
        "the new dump and the six newest older ones, none displaced by a name outside the form: {names:?}"
    );
}

/// **A dump that fails leaves no dump and removes none** (Spec 8.1): the
/// staged command run with a stand-in pg_dump that writes a partial file
/// and exits 1, in a folder holding nine older dumps and the partial file
/// of an earlier cut run. The run fails; the earlier partial file is gone
/// and this run's stands, as the unit's comment says, for the next run to
/// remove; no new dump appears; and the nine older dumps stand, each with
/// its own bytes, since the prune never ran.
///
/// Perturbation: run the rename whatever pg_dump answered (`; mv` for
/// `&& mv`), and the failed run's partial file becomes a dump.
#[test]
fn a_dump_that_fails_leaves_no_dump_and_removes_none() {
    let at = DumpRun::new(
        "for a in \"$@\"; do case \"$a\" in --file=*) f=\"${a#--file=}\";; esac; done\nprintf 'half' > \"$f\"\nexit 1\n",
    );
    at.nine_older();
    let earlier = "weaver-web-20260110T000000Z.dump.partial";
    std::fs::write(at.folder.join(earlier), b"cut").unwrap();
    let out = at.run();
    let names = at.names();
    assert_eq!(
        at.dumps(),
        (1..=9)
            .map(|day| format!("weaver-web-2026010{day}T000000Z.dump"))
            .collect::<Vec<_>>(),
        "no new dump, and no older one removed: {names:?}"
    );
    assert!(!names.contains(&earlier.to_owned()), "{names:?}");
    let partials: Vec<&String> = names.iter().filter(|n| n.ends_with(".partial")).collect();
    assert_eq!(
        partials.len(),
        1,
        "this run's partial file stands: {names:?}"
    );
    assert_eq!(
        std::fs::read(at.folder.join(partials[0])).unwrap(),
        b"half",
        "{names:?}"
    );
    for day in 1..=9 {
        assert_eq!(
            std::fs::read_to_string(
                at.folder
                    .join(format!("weaver-web-2026010{day}T000000Z.dump"))
            )
            .unwrap(),
            format!("old {day}"),
            "an older dump untouched"
        );
    }
    assert!(!out.status.success(), "the run fails as pg_dump does");
}
