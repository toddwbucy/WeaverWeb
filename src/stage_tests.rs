//! conforms: web-the-install-is-staged-unprivileged-from-named-parameters
//! conforms: web-a-staged-backfill-is-bounded-as-admin-con-bounds-it
//!
//! The staging tool (Spec 8.1) against invented parameters in a temporary
//! directory: every location, account and box fact here is made up, and
//! nothing is placed anywhere but under the test's own directory.

use crate::link::admin_con::{
    AdminConConfig, DEFAULT_BACKFILL_BYTES, MAX_BACKFILL_BYTES, STOP_GRACE, VERB_BOUND,
};
use crate::link::authority::Authority;
use crate::link::client::Trust;
use crate::link::frames::Plane;
use crate::link::gate_con::GateConConfig;
use crate::link::key_config;
use crate::stage::{self, MANIFEST_HEADER};
use std::cell::RefCell;
use std::collections::HashMap;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn euid() -> u32 {
    // SAFETY: geteuid takes nothing and cannot fail.
    unsafe { libc::geteuid() }
}

/// A connector config shaped as `register` writes one (`verbs::client_config`):
/// the flat link members, then the box facts as commented placeholders. Its
/// certificate is a real one, minted by the rig's authority, since the
/// staging tool checks it is over the key handed over beside it.
fn handover(agent: &str, plane: &str, certificate: &str) -> String {
    let mut t = toml::Table::new();
    t.insert("server".into(), "server.invalid:1".into());
    t.insert("server_name".into(), "weaver-web".into());
    t.insert("agent".into(), agent.into());
    t.insert("agent_id".into(), "ag-0123456789abcdef".into());
    t.insert("plane".into(), plane.into());
    t.insert(
        "server_certificate".into(),
        "invented, not a certificate".into(),
    );
    t.insert("certificate".into(), certificate.into());
    format!(
        "# Written by `weaver-web register` on 2026-11-11. This connector's key is a file of its\n# own, handed over beside this config.\n{}\n# The box's facts, added on the box by the install:\n# key_file = \"<this connector's key file, absolute>\"\n# gate_socket = \"<the agent's gate socket>\"\n",
        toml::to_string(&t).unwrap()
    )
}

fn private_file(path: &Path, text: &str) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

fn program(path: &Path) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(path)
        .unwrap();
    f.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
}

/// The temporary directory: three stand-in programs, `register`'s handover
/// for two agents on one box (each plane's config and key), and a
/// parameter file naming them.
struct Rig {
    dir: tempfile::TempDir,
    authority: Authority,
    /// Each (agent, plane)'s certificate and key, as minted.
    minted: RefCell<HashMap<(String, String), (String, String)>>,
}

impl Rig {
    fn new() -> Self {
        let dir = crate::test_dir::tempdir().unwrap();
        let authority = Authority::init(&dir.path().join("authority"), "weaver-web", &[]).unwrap();
        let rig = Rig {
            dir,
            authority,
            minted: RefCell::new(HashMap::new()),
        };
        std::fs::create_dir(rig.p("bin")).unwrap();
        for p in ["weaver-web", "gate-con", "admin-con"] {
            program(&rig.p(&format!("bin/{p}")));
        }
        for agent in ["a1", "a2"] {
            let d = rig.p(&format!("handover/box1/{agent}"));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(&d)
                .unwrap();
            for plane in ["gate", "admin"] {
                rig.lay(agent, plane, agent, plane);
            }
        }
        rig
    }

    /// The credential minted for `agent` on `plane`, minted at first ask.
    fn credential(&self, agent: &str, plane: &str) -> (String, String) {
        self.minted
            .borrow_mut()
            .entry((agent.to_owned(), plane.to_owned()))
            .or_insert_with(|| {
                let p = if plane == "gate" {
                    Plane::Gate
                } else {
                    Plane::Admin
                };
                let c = self.authority.mint_client(agent, p).unwrap();
                (c.certificate_pem, c.key_pem)
            })
            .clone()
    }

    /// The handover config for `agent` on `plane`, as `register` wrote it.
    fn handover(&self, agent: &str, plane: &str) -> String {
        handover(agent, plane, &self.credential(agent, plane).0)
    }

    /// Lay at `<at_agent>`'s `<at_plane>-con.toml` and `.key` the config
    /// and key minted for `agent` on `plane`, replacing what stood.
    fn lay(&self, at_agent: &str, at_plane: &str, agent: &str, plane: &str) {
        let d = self.p(&format!("handover/box1/{at_agent}"));
        let (_, key) = self.credential(agent, plane);
        for (file, text) in [
            (
                d.join(format!("{at_plane}-con.toml")),
                self.handover(agent, plane),
            ),
            (d.join(format!("{at_plane}-con.key")), key),
        ] {
            let _ = std::fs::remove_file(&file);
            private_file(&file, &text);
        }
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
            "[locations]\nbinaries = \"{}\"\nunits = \"{}\"\nconfig_root = \"{}\"\nagents_root = \"{}\"\n",
            self.s("bin"),
            self.s("units"),
            self.s("config"),
            self.s("agents")
        )
    }

    fn server(&self) -> String {
        format!(
            "\n[server]\naccount = \"web-acct\"\nbinary = \"{}\"\ndatabase = \"weaver_db\"\n",
            self.s("bin/weaver-web")
        )
    }

    fn connectors(&self) -> String {
        format!(
            "\n[connectors]\ngate_account = \"gate-acct\"\nadmin_account = \"admin-acct\"\ngate_group = \"gate-grp\"\nadmin_group = \"admin-grp\"\nadmin_path = \"{}\"\ngate_con_binary = \"{}\"\nadmin_con_binary = \"{}\"\nhandover = \"{}\"\n",
            self.admin_path(),
            self.s("bin/gate-con"),
            self.s("bin/admin-con"),
            self.s("handover")
        )
    }

    /// `[connectors]` as an appliance image stages it: no handover.
    fn connectors_image(&self) -> String {
        self.connectors()
            .replace(&format!("handover = \"{}\"\n", self.s("handover")), "")
    }

    fn admin_path(&self) -> String {
        format!("{}:{}", self.s("path1"), self.s("path2"))
    }

    fn agent(&self, name: &str, extra: &str) -> String {
        format!(
            "\n[[agent]]\nbox = \"box1\"\nname = \"{name}\"\ngate_socket = \"{}\"\nadmin_socket = \"{}\"\n{extra}",
            self.s(&format!("box/{name}/gate.sock")),
            self.s("box/admin.sock"),
        )
    }

    /// The whole parameter file: the server, the connectors, agent a1 on
    /// the defaults and a2 with its own grace and verb bound.
    fn params(&self) -> String {
        format!(
            "{}{}{}{}{}",
            self.locations(),
            self.server(),
            self.connectors(),
            self.agent("a1", ""),
            self.agent("a2", "stop_grace_secs = 1500\nverb_bound_secs = 1200\n"),
        )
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
fn a_render_stages_every_unit_and_config_with_the_properties_spec_8_1_names() {
    let rig = Rig::new();
    let staged = rig.stage(&rig.params()).expect("stages");
    assert_eq!(staged.lines, 30, "10 directories and 20 files");
    let (bin, cfg, units) = (rig.s("bin"), rig.s("config"), rig.s("units"));
    let agents = rig.s("agents");

    let server = rig.read_staged(&format!("{units}/weaver-web.service"));
    let gate = rig.read_staged(&format!("{units}/weaver-web-gate-con@.service"));
    let admin = rig.read_staged(&format!("{units}/weaver-web-admin-con@.service"));
    for (unit, account, group) in [
        (&server, "web-acct", None),
        (&gate, "gate-acct", Some("gate-grp")),
        (&admin, "admin-acct", Some("admin-grp")),
    ] {
        for line in [
            &format!("User={account}"),
            "UMask=0077",
            "Wants=network-online.target",
            "After=network-online.target",
            "Restart=on-failure",
            "RestartSec=5",
            "WantedBy=multi-user.target",
        ] {
            assert!(has_line(unit, line), "{line} missing from:\n{unit}");
        }
        // **A connector runs as the group its config and key are read
        // through** (the brief of 2026-11-27, child 6); the server sets none.
        let groups: Vec<&str> = unit.lines().filter(|l| l.starts_with("Group=")).collect();
        match group {
            Some(g) => assert_eq!(groups, [format!("Group={g}").as_str()], "{unit}"),
            None => assert!(groups.is_empty(), "no Group=: {unit}"),
        }
        assert!(
            unit.lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .all(|l| !l.contains('@')),
            "a placeholder left in:\n{unit}"
        );
    }
    assert!(has_line(
        &server,
        &format!("ExecStart={bin}/weaver-web --config {cfg}/config.toml serve")
    ));
    assert!(has_line(
        &gate,
        &format!("ExecStart={bin}/gate-con --config {agents}/%i/gate/gate-con.toml")
    ));
    assert!(has_line(
        &admin,
        &format!("ExecStart={bin}/admin-con --config {cfg}/connectors/%i/admin/admin-con.toml")
    ));
    assert!(has_line(&admin, "KillMode=mixed"));
    assert!(has_line(&admin, "TimeoutStopSec=1140"));
    assert!(has_line(
        &admin,
        &format!("Environment=PATH={}", rig.admin_path())
    ));
    assert!(
        !has_line(&gate, "KillMode=mixed"),
        "gate-con keeps the default kill mode"
    );

    let a1 = rig.read_staged(&format!(
        "{units}/weaver-web-admin-con@a1.service.d/stop-timeout.conf"
    ));
    let a2 = rig.read_staged(&format!(
        "{units}/weaver-web-admin-con@a2.service.d/stop-timeout.conf"
    ));
    assert!(has_line(&a1, "[Service]") && has_line(&a1, "TimeoutStopSec=1140"));
    assert!(has_line(&a2, "[Service]") && has_line(&a2, "TimeoutStopSec=1560"));
}

/// **The path a gate-con unit reads its config at**: `prefix`'s one line,
/// `strip` taken off its front, or `None` where no line or more than one
/// starts with it.
fn read_at<'a>(unit: &'a str, prefix: &str, strip: &str) -> Option<&'a str> {
    let mut lines = unit.lines().filter(|l| l.starts_with(prefix));
    let line = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    line.strip_prefix(strip)
}

/// **gate-con starts when the loop's install lays its config, and never
/// before, reading it at the box's layout** (Spec 8.1 and 8.2;
/// WeaverAgent's weaver-admin-Spec section 4): the path unit's
/// `PathExists=`, the service's `ConditionPathExists=` and its `--config`
/// each read the one rendered path, the agent's own gate part beneath
/// `agents_root`, `<agents_root>/%i/gate/gate-con.toml`, so the path unit
/// starts the service on the file it reads and a start with no config is
/// skipped and not failed; and the path unit starts that service.
///
/// Perturbations: point the path unit's `PathExists=`, the service's
/// `ConditionPathExists=` or its `--config` at another file, and the three
/// differ; drop `ConditionPathExists=`, and it is not found.
#[test]
fn gate_cons_path_unit_starts_its_service_when_its_config_appears() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let units = rig.s("units");
    let config = format!("{}/%i/gate/gate-con.toml", rig.s("agents"));
    let gate = rig.read_staged(&format!("{units}/{}", stage::GATE_UNIT));
    let path = rig.read_staged(&format!("{units}/{}", stage::GATE_PATH_UNIT));
    let read = [
        (
            "the path unit's PathExists=",
            read_at(&path, "PathExists=", "PathExists="),
        ),
        (
            "the service's ConditionPathExists=",
            read_at(&gate, "ConditionPathExists=", "ConditionPathExists="),
        ),
        (
            "the service's --config",
            read_at(
                &gate,
                "ExecStart=",
                &format!("ExecStart={}/gate-con --config ", rig.s("bin")),
            ),
        ),
    ];
    for (what, at) in read {
        assert_eq!(
            at,
            Some(config.as_str()),
            "{what} reads gate-con's config elsewhere:\n{gate}\n{path}"
        );
    }
    for line in [
        "[Path]",
        "Unit=weaver-web-gate-con@%i.service",
        "WantedBy=multi-user.target",
    ] {
        assert!(has_line(&path, line), "{line} missing from:\n{path}");
    }
    assert!(
        path.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .all(|l| !l.contains('@') || l.starts_with("Unit=weaver-web-gate-con@")),
        "a placeholder left in:\n{path}"
    );
}

/// **A unit's instance is the agent's name as written** (Spec 8.1): staged
/// for an agent named with a `-`, the one character of the register's
/// names a service manager would escape, every path the connectors' three
/// templates read through `%i`, read as the manager reads a unit enabled by
/// that name, is a file the stage lays; no template reads `%I`, which would
/// unescape the `-` into a `/`; and the stage names admin-con's drop-in by
/// the same name.
///
/// Perturbation (measured 2026-12-12): read admin-con's config through
/// `%I`, and the template is named.
#[test]
fn the_units_read_a_dashed_agents_paths_by_its_name_as_written() {
    let rig = Rig::new();
    let name = "my-agent";
    std::fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(rig.p(&format!("handover/box1/{name}")))
        .unwrap();
    for plane in ["gate", "admin"] {
        rig.lay(name, plane, name, plane);
    }
    let params = format!(
        "{}{}{}{}",
        rig.locations(),
        rig.server(),
        rig.connectors(),
        rig.agent(name, "")
    );
    rig.stage(&params).expect("stages");
    let units = rig.s("units");
    let mut read = 0;
    for unit in [stage::ADMIN_UNIT, stage::GATE_UNIT, stage::GATE_PATH_UNIT] {
        let text = rig.read_staged(&format!("{units}/{unit}"));
        assert!(!text.contains("%I"), "{unit} reads %I:\n{text}");
        for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for word in line
                .split([' ', '='])
                .filter(|w| w.starts_with('/') && w.contains("%i"))
            {
                let path = word.replace("%i", name);
                assert!(
                    rig.staged(&path).is_file(),
                    "{unit}: {line} reads {path}, which the stage does not lay"
                );
                read += 1;
            }
        }
    }
    assert_eq!(read, 4, "admin-con's --config and gate-con's three reads");
    assert!(
        rig.staged(&format!(
            "{units}/weaver-web-admin-con@{name}.service.d/stop-timeout.conf"
        ))
        .is_file(),
        "the drop-in is named by the name as written"
    );
}

#[test]
fn admin_cons_unit_sets_nothing_the_contract_forbids() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let units = rig.s("units");
    for unit in [
        "weaver-web-admin-con@.service",
        "weaver-web-gate-con@.service",
        "weaver-web.service",
    ] {
        let text = rig.read_staged(&format!("{units}/{unit}"));
        assert_eq!(stage::forbidden_in(&text), vec![], "{unit}");
    }
    // The reader itself: one plant of each of Spec 8.1's five groups is
    // found, and a commented one is not.
    let admin = rig.read_staged(&format!("{units}/weaver-web-admin-con@.service"));
    for (plant, clause) in [
        ("NoNewPrivileges=yes", "no new privileges"),
        ("RestrictAddressFamilies=AF_INET", "no new privileges"),
        (
            "CapabilityBoundingSet=CAP_NET_RAW",
            "a capability bounding set narrower than root's",
        ),
        ("SystemCallLog=@privileged", "a system call filter"),
        ("ProtectSystem=strict", "a private or read-only view"),
        ("LimitNOFILE=1024", "a resource limit"),
    ] {
        let planted = admin.replace("[Service]\n", &format!("[Service]\n{plant}\n"));
        let found = stage::forbidden_in(&planted);
        assert_eq!(found.len(), 1, "{plant}: {found:?}");
        assert_eq!(found[0].1, clause, "{plant}");
        let commented = admin.replace("[Service]\n", &format!("[Service]\n# {plant}\n"));
        assert_eq!(stage::forbidden_in(&commented), vec![], "# {plant}");
    }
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
    for (staged, as_named) in [
        ("weaver-web.service", "weaver-web.service"),
        (stage::AUTHORITY_INIT_UNIT, stage::AUTHORITY_INIT_UNIT),
        (stage::DUMP_UNIT, stage::DUMP_UNIT),
        (stage::DUMP_TIMER, stage::DUMP_TIMER),
        (
            "weaver-web-gate-con@.service",
            "weaver-web-gate-con@a1.service",
        ),
        (
            "weaver-web-admin-con@.service",
            "weaver-web-admin-con@a1.service",
        ),
        ("weaver-web-gate-con@.path", "weaver-web-gate-con@a1.path"),
    ] {
        let to = check.path().join(as_named);
        std::fs::copy(rig.staged(&format!("{units}/{staged}")), &to).unwrap();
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
fn a_staged_config_is_the_handover_and_the_box_facts_and_loads() {
    let rig = Rig::new();
    rig.stage(&rig.params()).expect("stages");
    let (cfg, agents) = (rig.s("config"), rig.s("agents"));
    let trust = Trust::invoking();
    for agent in ["a1", "a2"] {
        let gate_path = rig.staged(&format!("{agents}/{agent}/gate/gate-con.toml"));
        let admin_path = rig.staged(&format!("{cfg}/connectors/{agent}/admin/admin-con.toml"));
        let gate_text = std::fs::read_to_string(&gate_path).unwrap();
        let admin_text = std::fs::read_to_string(&admin_path).unwrap();
        assert!(
            gate_text.starts_with(&rig.handover(agent, "gate")),
            "the handover, unchanged"
        );
        assert!(
            admin_text.starts_with(&rig.handover(agent, "admin")),
            "the handover, unchanged"
        );

        let gate = GateConConfig::load_unkeyed(&gate_path, &trust)
            .expect("gate-con loads its staged config");
        assert_eq!(gate.link.agent, agent);
        assert_eq!(gate.gate_socket, rig.p(&format!("box/{agent}/gate.sock")));
        let admin = AdminConConfig::load_unkeyed(&admin_path, &trust)
            .expect("admin-con loads its staged config");
        // **Each key is staged beside its config, where key_file names it**,
        // the handover's key unchanged, the certificate over it.
        // gate-con's in the agent's own gate part, admin-con's beneath the
        // config root (Spec 8.1).
        for (plane, link, folder) in [
            ("gate", &gate.link, format!("{agents}/{agent}/gate")),
            (
                "admin",
                &admin.link,
                format!("{cfg}/connectors/{agent}/admin"),
            ),
        ] {
            let at = format!("{folder}/{plane}-con.key");
            assert_eq!(link.key_file, PathBuf::from(&at));
            let key = rig.read_staged(&at);
            assert_eq!(key, rig.credential(agent, plane).1);
            assert!(key_config::over_key(&link.certificate, &key));
        }
        assert_eq!(admin.link.agent, agent);
        assert_eq!(admin.admin_socket, Some(rig.p("box/admin.sock")));
        let (grace, bound) = if agent == "a2" {
            (Duration::from_secs(1500), Duration::from_secs(1200))
        } else {
            (STOP_GRACE, VERB_BOUND)
        };
        assert_eq!(admin.stop_grace, grace);
        assert_eq!(admin.verb_bound, bound);
    }
}

/// **An agent's `backfill_bytes` is staged into its admin-con config,
/// bounded as admin-con bounds it** (Spec 8.1): absent, the staged config
/// carries none and admin-con takes its default; zero and admin-con's own
/// bound each stage and load as given; one past the bound is refused naming
/// the agent's parameter, before anything is written; and gate-con's config
/// never carries it.
#[test]
fn a_staged_backfill_is_bounded_as_admin_con_bounds_it() {
    let admin_of = |rig: &Rig, agent: &str| {
        rig.staged(&format!(
            "{}/connectors/{agent}/admin/admin-con.toml",
            rig.s("config")
        ))
    };
    let gate_of = |rig: &Rig, agent: &str| {
        rig.staged(&format!("{}/{agent}/gate/gate-con.toml", rig.s("agents")))
    };

    let rig = Rig::new();
    // Absent: no member staged, admin-con's default.
    rig.stage(&rig.params()).expect("stages");
    let text = std::fs::read_to_string(admin_of(&rig, "a1")).unwrap();
    assert!(!text.contains("backfill_bytes"), "{text}");
    let admin = AdminConConfig::load_unkeyed(&admin_of(&rig, "a1"), &Trust::invoking()).unwrap();
    assert_eq!(admin.backfill_bytes, DEFAULT_BACKFILL_BYTES);

    // Zero and the bound: staged and loaded as given.
    for given in [0, MAX_BACKFILL_BYTES] {
        let rig = Rig::new();
        let params = format!(
            "{}{}{}{}",
            rig.locations(),
            rig.connectors(),
            rig.agent("a1", &format!("backfill_bytes = {given}\n")),
            rig.agent("a2", ""),
        );
        rig.stage(&params)
            .unwrap_or_else(|e| panic!("{given} stages: {e:#}"));
        let admin =
            AdminConConfig::load_unkeyed(&admin_of(&rig, "a1"), &Trust::invoking()).unwrap();
        assert_eq!(admin.backfill_bytes, given, "a1 as given");
        let other =
            AdminConConfig::load_unkeyed(&admin_of(&rig, "a2"), &Trust::invoking()).unwrap();
        assert_eq!(other.backfill_bytes, DEFAULT_BACKFILL_BYTES, "a2 untouched");
        let gate = std::fs::read_to_string(gate_of(&rig, "a1")).unwrap();
        assert!(
            !gate.contains("backfill_bytes"),
            "gate-con's config: {gate}"
        );
    }

    // One past the bound: refused naming the parameter, nothing written.
    let rig = Rig::new();
    let params = format!(
        "{}{}{}",
        rig.locations(),
        rig.connectors(),
        rig.agent(
            "a1",
            &format!("backfill_bytes = {}\n", MAX_BACKFILL_BYTES + 1)
        ),
    );
    let e = rig.stage(&params).expect_err("past the bound stages");
    let words = format!("{e:#}");
    assert!(
        words.contains("agent a1's backfill_bytes")
            && words.contains(&MAX_BACKFILL_BYTES.to_string()),
        "{words}"
    );
    assert!(!rig.out().exists(), "a refusal leaves no directory");
}

#[test]
fn a_handover_of_the_other_plane_or_another_agent_is_refused_and_writes_nothing() {
    // a1's two files swapped: its gate file is minted for the admin plane.
    let rig = Rig::new();
    rig.lay("a1", "gate", "a1", "admin");
    rig.lay("a1", "admin", "a1", "gate");
    let e = rig.stage(&rig.params()).expect_err("refused");
    assert!(format!("{e:#}").contains("does not load"), "{e:#}");
    assert!(!rig.out().exists(), "a refusal leaves no directory");

    // a1's gate file names another agent.
    let rig = Rig::new();
    rig.lay("a1", "gate", "zz", "gate");
    let e = rig.stage(&rig.params()).expect_err("refused");
    assert!(format!("{e:#}").contains("names the agent \"zz\""), "{e:#}");
    assert!(!rig.out().exists(), "a refusal leaves no directory");
}

#[test]
fn every_parameter_out_of_shape_is_refused_and_writes_nothing() {
    let rig = Rig::new();
    let full = rig.params();
    let no_agents = format!("{}{}{}", rig.locations(), rig.server(), rig.connectors());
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
            "which a unit or a PATH list would read",
        ),
        (
            "a relative element of admin-con's PATH",
            full.replace(&rig.admin_path(), &format!("{}:relative", rig.s("path1"))),
            "an element of connectors.admin_path",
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
            full.replace("gate_account = \"gate-acct\"", "gate_account = \"Gate\""),
            "is not a portable user name",
        ),
        (
            "a group out of its grammar",
            full.replace("admin_group = \"admin-grp\"", "admin_group = \"Admin\""),
            "connectors.admin_group \"Admin\" is not a portable user name",
        ),
        (
            "a missing group",
            full.replace("gate_group = \"gate-grp\"\n", ""),
            "gate_group",
        ),
        (
            "a missing agents_root",
            full.replace(&format!("agents_root = \"{}\"\n", rig.s("agents")), ""),
            "missing field `agents_root`",
        ),
        (
            "a relative agents_root",
            full.replace(
                &format!("agents_root = \"{}\"", rig.s("agents")),
                "agents_root = \"etc/weaver\"",
            ),
            "locations.agents_root",
        ),
        (
            "a name out of its grammar",
            full.replace("name = \"a2\"", "name = \"a/2\""),
            "is not a box or a name",
        ),
        (
            "a name twice",
            full.replace("name = \"a2\"", "name = \"a1\""),
            "is named twice",
        ),
        (
            "an agent without [connectors]",
            full.replace(&rig.connectors(), ""),
            "[connectors] is missing",
        ),
        (
            "a handover with no agent",
            no_agents.clone(),
            "connectors.handover is given and no [[agent]] is",
        ),
        (
            "an agent with no handover",
            full.replace(&rig.connectors(), &rig.connectors_image()),
            "an [[agent]] is given and connectors.handover is missing",
        ),
        ("nothing to stage", rig.locations(), "stages nothing"),
        (
            "a program that is a directory",
            full.replace(&rig.s("bin/weaver-web"), &rig.s("bin")),
            "is not a regular file",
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
                &format!("config_root = \"{}\"", rig.s("config")),
                &format!("config_root = \"{}\"", rig.s("bin/admin-con/config")),
            ),
            "lies under it",
        ),
        (
            "a missing handover",
            full.replacen("box = \"box1\"", "box = \"box9\"", 1),
            "is missing",
        ),
    ];
    for (case, params, expect) in cases {
        let e = rig.stage(&params).expect_err(case);
        assert!(format!("{e:#}").contains(expect), "{case}: {e:#}");
        assert!(!rig.out().exists(), "{case}: a refusal leaves no directory");
    }

    // A program that is a symlink.
    std::os::unix::fs::symlink(rig.p("bin/gate-con"), rig.p("gate-link")).unwrap();
    let e = rig
        .stage(&full.replace(&rig.s("bin/gate-con"), &rig.s("gate-link")))
        .expect_err("a symlink");
    assert!(
        format!("{e:#}").contains("connectors.gate_con_binary")
            && format!("{e:#}").contains("is a symlink"),
        "{e:#}"
    );
    assert!(!rig.out().exists());

    // A handover file that is a symlink.
    let f = rig.p("handover/box1/a2/gate-con.toml");
    std::fs::rename(&f, rig.p("a2-gate")).unwrap();
    std::os::unix::fs::symlink(rig.p("a2-gate"), &f).unwrap();
    let e = rig.stage(&full).expect_err("a symlinked handover");
    assert!(
        format!("{e:#}").contains("the handover file") && format!("{e:#}").contains("is a symlink"),
        "{e:#}"
    );
    assert!(!rig.out().exists());
    std::fs::remove_file(&f).unwrap();

    // A handover file that is a directory.
    std::fs::create_dir(&f).unwrap();
    let e = rig
        .stage(&full)
        .expect_err("a handover that is a directory");
    assert!(
        format!("{e:#}").contains("the handover file")
            && format!("{e:#}").contains("is not a regular file"),
        "{e:#}"
    );
    assert!(!rig.out().exists());
    std::fs::remove_dir(&f).unwrap();
    std::fs::rename(rig.p("a2-gate"), &f).unwrap();

    // A handover file open to others: refused, naming the mode found.
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    let e = rig.stage(&full).expect_err("a handover open to others");
    assert!(
        format!("{e:#}").contains("the handover file")
            && format!("{e:#}").contains("has mode 0644"),
        "{e:#}"
    );
    assert!(!rig.out().exists());
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();

    // A handover file that is not the operator's own: the tool is handed a
    // uid other than the file's owner, with <out> absent.
    let e = stage::stage(&full, &rig.out(), euid() + 1).expect_err("another's handover");
    assert!(
        format!("{e:#}").contains("the handover file")
            && format!("{e:#}").contains("is owned by uid"),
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

    // An empty private <out> stands and is used, and a refusal empties it again.
    rig.lay("a2", "admin", "a2", "gate");
    let e = rig
        .stage(&full)
        .expect_err("a2's admin file is the gate plane's");
    assert!(format!("{e:#}").contains("does not load"), "{e:#}");
    assert!(rig.out().exists(), "the directory that stood is kept");
    assert_eq!(
        std::fs::read_dir(rig.out()).unwrap().count(),
        0,
        "and emptied"
    );
}

#[test]
fn the_manifest_names_every_directory_and_file_parents_first() {
    use sha2::{Digest, Sha256};
    let rig = Rig::new();
    let staged = rig.stage(&rig.params()).expect("stages");
    let text = std::fs::read_to_string(&staged.manifest).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(MANIFEST_HEADER));
    let (bin, cfg, units) = (rig.s("bin"), rig.s("config"), rig.s("units"));
    let agents = rig.s("agents");
    let locations = [bin.clone(), units.clone(), cfg.clone()];
    // **The agent's own gate part is the agent deploy's** (Spec 8.1): the
    // stage lays gate-con's two files into it and names no entry for it.
    let gate_parts = [format!("{agents}/a1/gate"), format!("{agents}/a2/gate")];
    let mut dirs: Vec<String> = Vec::new();
    let mut files = 0;
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 7, "{line}");
        let (kind, source, dest, owner, group, mode, sum) =
            (f[0], f[1], f[2], f[3], f[4], f[5], f[6]);
        let parent = Path::new(dest).parent().unwrap().display().to_string();
        // **Each connector's folder, config and key are root's, of its
        // plane's group** (the brief of 2026-11-27, child 6).
        let plane_group = if parent.ends_with("/gate") || dest.ends_with("/gate") {
            "gate-grp"
        } else if parent.ends_with("/admin") || dest.ends_with("/admin") {
            "admin-grp"
        } else {
            "-"
        };
        match kind {
            "dir" => {
                let plane = dest.ends_with("/gate") || dest.ends_with("/admin");
                assert_eq!(
                    (source, owner, group, mode, sum),
                    (
                        "-",
                        "root",
                        if plane { plane_group } else { "-" },
                        if plane { "0750" } else { "0755" },
                        "-"
                    ),
                    "{line}"
                );
                assert!(
                    locations.contains(&dest.to_owned()) || dirs.contains(&parent),
                    "{dest} before its parent"
                );
                dirs.push(dest.to_owned());
            }
            "file" => {
                files += 1;
                assert!(
                    dirs.contains(&parent) || gate_parts.contains(&parent),
                    "{dest} before its directory"
                );
                let bytes = std::fs::read(source).unwrap();
                let hex: String = Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                assert_eq!(sum, hex, "{line}");
                let expect = if dest.ends_with("-con.toml") || dest.ends_with("-con.key") {
                    ("root", plane_group, "0640")
                } else if parent == bin {
                    ("root", "-", "0755")
                } else {
                    ("root", "-", "0644")
                };
                assert_ne!(
                    (
                        dest.ends_with("-con.toml") || dest.ends_with("-con.key"),
                        plane_group
                    ),
                    (true, "-"),
                    "{line}"
                );
                assert_eq!((owner, group, mode), expect, "{line}");
                if parent == bin {
                    assert_eq!(
                        Path::new(source).parent().unwrap(),
                        rig.p("bin"),
                        "a program's source is the built binary"
                    );
                } else {
                    assert!(
                        source.starts_with(&rig.out().join("files").display().to_string()),
                        "{line}"
                    );
                }
            }
            other => panic!("kind {other}"),
        }
    }
    assert_eq!(dirs.len(), 10);
    assert_eq!(files, 20);
    for d in [
        format!("{cfg}/connectors"),
        format!("{cfg}/connectors/a1"),
        format!("{cfg}/connectors/a2/admin"),
        format!("{units}/weaver-web-admin-con@a2.service.d"),
    ] {
        assert!(dirs.contains(&d), "{d}");
    }
    // Nothing of gate-con beneath the config root, and no folder of the
    // agent's own made here.
    assert!(
        !dirs
            .iter()
            .any(|d| d.starts_with(&agents) || d.ends_with("/gate")),
        "{dirs:?}"
    );
    for gate_part in &gate_parts {
        for file in ["gate-con.toml", "gate-con.key"] {
            let line = format!("\t{gate_part}/{file}\troot\tgate-grp\t0640\t");
            assert!(text.contains(&line), "{line} missing:\n{text}");
        }
    }
}

/// **An appliance image stages the connectors' half and nothing of an
/// agent** (Spec 8.1; the operator's rulings of 2026-11-14): `[connectors]`
/// with no handover and no `[[agent]]` stages the two programs, the two
/// templates rendered with the image's accounts and locations, and the
/// directories, and no config, drop-in, handover or server unit; the
/// manifest is exactly these.
#[test]
fn an_image_stages_the_connectors_programs_and_templates_and_nothing_of_an_agent() {
    use sha2::{Digest, Sha256};
    let rig = Rig::new();
    let staged = rig
        .stage(&format!("{}{}", rig.locations(), rig.connectors_image()))
        .expect("an image stages");
    let (bin, cfg, units) = (rig.s("bin"), rig.s("config"), rig.s("units"));
    let sum = |bytes: &[u8]| -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let program = |name: &str| {
        let path = format!("{bin}/{name}");
        let bytes = std::fs::read(&path).unwrap();
        format!("file\t{path}\t{path}\troot\t-\t0755\t{}", sum(&bytes))
    };
    let unit = |name: &str| {
        let destination = format!("{units}/{name}");
        let source = rig.staged(&destination);
        let bytes = std::fs::read(&source).unwrap();
        format!(
            "file\t{}\t{destination}\troot\t-\t0644\t{}",
            source.display(),
            sum(&bytes)
        )
    };
    let expected = [
        MANIFEST_HEADER.to_owned(),
        format!("dir\t-\t{bin}\troot\t-\t0755\t-"),
        format!("dir\t-\t{cfg}\troot\t-\t0755\t-"),
        format!("dir\t-\t{units}\troot\t-\t0755\t-"),
        format!("dir\t-\t{cfg}/connectors\troot\t-\t0755\t-"),
        program("gate-con"),
        program("admin-con"),
        unit(stage::GATE_UNIT),
        unit(stage::GATE_PATH_UNIT),
        unit(stage::ADMIN_UNIT),
    ]
    .join("\n")
        + "\n";
    assert_eq!(std::fs::read_to_string(&staged.manifest).unwrap(), expected);
    assert_eq!(staged.lines, 9);

    let gate = rig.read_staged(&format!("{units}/{}", stage::GATE_UNIT));
    for line in [
        "User=gate-acct".to_owned(),
        "Group=gate-grp".to_owned(),
        format!(
            "ExecStart={bin}/gate-con --config {}/%i/gate/gate-con.toml",
            rig.s("agents")
        ),
    ] {
        assert!(has_line(&gate, &line), "{line}: {gate}");
    }
    let admin = rig.read_staged(&format!("{units}/{}", stage::ADMIN_UNIT));
    for line in [
        "User=admin-acct".to_owned(),
        "Group=admin-grp".to_owned(),
        format!("Environment=PATH={}", rig.admin_path()),
        "TimeoutStopSec=1140".to_owned(),
        format!("ExecStart={bin}/admin-con --config {cfg}/connectors/%i/admin/admin-con.toml"),
    ] {
        assert!(has_line(&admin, &line), "{line}: {admin}");
    }
    let written: Vec<PathBuf> = snapshot(&rig.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        written,
        {
            let mut w = vec![
                staged.manifest.clone(),
                rig.staged(&format!("{units}/{}", stage::GATE_UNIT)),
                rig.staged(&format!("{units}/{}", stage::GATE_PATH_UNIT)),
                rig.staged(&format!("{units}/{}", stage::ADMIN_UNIT)),
            ];
            w.sort();
            w
        },
        "nothing of an agent and no server unit is staged"
    );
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
        let e = stage::stage_checked(&params, &rig.out(), stood, euid())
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

/// **A handover key that is not its config's is refused, and nothing is
/// written** (the brief of 2026-11-27, child 6): a key missing, a key that
/// is not one PKCS #8 ECDSA P-256 block, and another credential's key, the
/// certificate not over it. No refusal prints the key.
#[test]
fn a_handover_key_that_is_not_its_configs_is_refused_and_writes_nothing() {
    let rig = Rig::new();
    let key = rig.p("handover/box1/a2/gate-con.key");
    std::fs::remove_file(&key).unwrap();
    let e = rig.stage(&rig.params()).expect_err("a missing key");
    assert!(
        format!("{e:#}").contains("the handover file") && format!("{e:#}").contains("is missing"),
        "{e:#}"
    );
    assert!(!rig.out().exists(), "a refusal leaves no directory");

    private_file(&key, "not a key\n");
    let e = rig.stage(&rig.params()).expect_err("not a key");
    assert!(
        format!("{e:#}").contains("is not one PKCS #8 ECDSA P-256 PEM block"),
        "{e:#}"
    );
    assert!(!rig.out().exists(), "a refusal leaves no directory");

    std::fs::remove_file(&key).unwrap();
    let other = rig.credential("a1", "gate").1;
    private_file(&key, &other);
    let e = rig
        .stage(&rig.params())
        .expect_err("another credential's key");
    let words = format!("{e:#}");
    assert!(
        words.contains("certificate is not over the key in") && words.contains("a2/gate-con.key"),
        "{words}"
    );
    assert!(!words.contains("PRIVATE KEY"), "{words}");
    assert!(!rig.out().exists(), "a refusal leaves no directory");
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
    fn new(body: &[u8]) -> DumpRun {
        let rig = Rig::new();
        rig.stage(&rig.params()).expect("stages");
        let dump = rig.read_staged(&format!("{}/{}", rig.s("units"), stage::DUMP_UNIT));
        let work = crate::test_dir::tempdir().unwrap();
        let folder = work.path().join("database");
        let fake = work.path().join("bin");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&fake).unwrap();
        let pg_dump = fake.join("pg_dump");
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o755)
                .open(&pg_dump)
                .unwrap();
            f.write_all(body).unwrap();
        }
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
const WHOLE: &[u8] = b"#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in --file=*) f=\"${a#--file=}\";; esac; done\nprintf '%s\\n' \"$*\" > \"$f\"\n";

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
        b"#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in --file=*) f=\"${a#--file=}\";; esac; done\nprintf 'half' > \"$f\"\nexit 1\n",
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
