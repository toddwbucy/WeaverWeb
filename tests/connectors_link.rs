//! conforms: web-the-webauthn-library-links-into-the-server-alone
//!
//! **The server's side of the connectors' measurements** (design section 2).
//! What gate-con and admin-con link, and what their package's graph holds, is
//! read beside them, in WeaverAgent's
//! `crates/weaver-connectors/tests/connectors_link.rs`.
//! Here stand the two that show those measurements can fail: the server's
//! binary links `libcrypto`, so `ldd` is read; and the server's graph holds
//! the parser and SQLite, so the graph is.
//!
//! conforms: web-the-connectors-build-holds-no-x509-parser
//!
//! **And no program turns the packages' stand-ins on**, which the tests of
//! both ends share; the rule of whose files a connector reads has no switch
//! at all; and nothing the server is built from names the connectors' package
//! or links it.

use std::process::Command;

fn ldd(binary: &str) -> Option<String> {
    let output = Command::new("ldd").arg(binary).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// **This build's server links `libcrypto`**, which shows that `ldd` is read.
#[test]
fn the_server_links_libcrypto() {
    let Some(server) = ldd(env!("CARGO_BIN_EXE_weaver-web")) else {
        eprintln!("skipped: no ldd on this host");
        return;
    };
    assert!(
        server.contains("libcrypto"),
        "the server binary links libcrypto, which shows ldd is read: {server}"
    );
}

/// **No program's build turns `stand-ins` on**: the feature stands in no
/// normal dependency of the server or of the agent's two packages. The tests'
/// build turns it on, and the same reading finds it there, so the reading can
/// fail.
///
/// Perturbation: name the feature in the `weaver-link` line of any package's
/// `[dependencies]`, and this names the package.
#[test]
fn no_program_turns_the_stand_ins_on() {
    let features = |package: &str, edges: &str| {
        let output = Command::new(env!("CARGO"))
            .args(["tree", "--locked", "--offline", "-p", package, "-e", edges])
            .args(["--prefix", "none"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("cargo runs");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).contains("feature \"stand-ins\"")
    };
    for package in ["weaver-web", "weaver-link", "weaver-connectors"] {
        assert!(!features(package, "features,normal"), "{package}");
    }
    assert!(features("weaver-web", "features,normal,dev"));
}

/// **A connector reads root's files alone, with no switch** (Spec 8.1): the
/// package this test links is built with its stand-ins on, and the rule its
/// programs read under still names owner 0. Its own test build alone takes
/// the test's account, and that is no feature.
///
/// Perturbation: take the test's own account where the stand-ins are on too,
/// and the owner is this test's.
#[test]
fn the_stand_ins_leave_whose_files_a_connector_reads() {
    assert_eq!(weaver_connectors::link::client::Trust::connector().owner, 0);
}

/// **Only the tests use the connectors' package** (Spec 8): the connectors
/// are WeaverAgent's programs, and the server composes nothing for them. No
/// file of the server names the package outside a test.
///
/// Perturbation: name the package's `link::client` in any file of the
/// server's outside a test, and this names the file.
#[test]
fn no_server_code_uses_the_connectors() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dirs = vec![src.clone()];
    let mut named = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            if path.is_dir() {
                dirs.push(path);
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                // The one name in shared code: the tests' own paths to the
                // package's modules.
                let text = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("#[cfg(test)]\npub use weaver_connectors::", "");
                if text.contains("weaver_connectors") {
                    named.push(path.strip_prefix(&src).unwrap().display().to_string());
                }
            }
        }
    }
    assert_eq!(named, Vec::<String>::new());
}

/// **The server's normal dependency graph holds no connectors** (Spec 8):
/// the tests' build takes the package, and the same reading finds it there,
/// so the reading can fail.
///
/// Perturbation: name `weaver-connectors` under `[dependencies]`, and the
/// normal graph holds it.
#[test]
fn the_server_does_not_link_the_connectors() {
    let holds = |edges: &str| {
        let output = Command::new(env!("CARGO"))
            .args(["tree", "--locked", "--offline", "-p", "weaver-web"])
            .args(["-e", edges, "--prefix", "none"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("cargo runs");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|line| line.starts_with("weaver-connectors "))
    };
    assert!(!holds("normal"));
    assert!(holds("normal,dev"));
}

/// **The default graph holds the parser and SQLite**, so the measurement
/// above reads a graph that could hold them: the `enrollment` feature
/// brings the parser in and the `schema` feature SQLite.
#[test]
fn the_default_build_holds_the_request_parser() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--locked",
            "--offline",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8_lossy(&output.stdout);
    for crate_name in ["x509-parser", "rusqlite", "libsqlite3-sys"] {
        assert!(
            tree.lines()
                .any(|line| line.starts_with(&format!("{crate_name} "))),
            "the default graph holds no {crate_name}: {tree}"
        );
    }
}
