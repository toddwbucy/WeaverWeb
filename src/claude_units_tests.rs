//! conforms: web-claude-code-units-carry-every-directive
//!
//! **Claude Code's two units** (`install/units/weaver-claude.service.in`,
//! `install/units/weaver-wire-test.service.in`; Spec 8.4): each template is
//! read for every directive section 8.4's table names, with the value it
//! names, and for the directives the other unit alone sets, so a directive
//! dropped or loosened fails here. Each renders from its parameters alone,
//! leaving none unfilled, and a template naming a parameter the list does
//! not is refused.

use crate::stage::{
    CLAUDE_PARAMETERS, CLAUDE_TEMPLATE, WIRE_TEST_PARAMETERS, WIRE_TEST_TEMPLATE, claude_unit,
    wire_test_unit,
};

/// The template's directives in order, `[Service]` and the rest, comment
/// and blank lines and section headers skipped.
fn directives(template: &str) -> Vec<(String, String)> {
    template
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';'))
        .filter(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn values_of(template: &str, key: &str) -> Vec<String> {
    directives(template)
        .into_iter()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v)
        .collect()
}

/// The directives both units set, each with the one value Spec 8.4 names.
const BOTH: &[(&str, &str)] = &[
    ("DynamicUser", "no"),
    ("SupplementaryGroups", "@DRAFTS_GROUP@"),
    ("ProtectSystem", "strict"),
    ("ProtectHome", "yes"),
    ("PrivateTmp", "yes"),
    ("NoNewPrivileges", "yes"),
    ("CapabilityBoundingSet", ""),
    ("RestrictSUIDSGID", "yes"),
    ("SystemCallArchitectures", "native"),
    ("ProtectKernelTunables", "yes"),
    ("ProtectKernelModules", "yes"),
    ("ProtectKernelLogs", "yes"),
    ("ProtectControlGroups", "yes"),
    ("ProtectProc", "invisible"),
    ("ProcSubset", "pid"),
    ("LockPersonality", "yes"),
    ("MemoryDenyWriteExecute", "no"),
];

/// The directives both units set to an install parameter.
const BOTH_PARAMETERS: &[&str] = &[
    "User",
    "Group",
    "ReadWritePaths",
    "TemporaryFileSystem",
    "InaccessiblePaths",
    "MemoryMax",
    "TasksMax",
    "CPUQuota",
];

fn holds_each(name: &str, template: &str, wanted: &[(&str, &str)]) {
    for (key, value) in wanted {
        let found = values_of(template, key);
        assert!(
            found.iter().any(|v| v == value),
            "{name}: {key}={value} (found {found:?})"
        );
    }
}

/// Whether a word of a directive's value is an install parameter,
/// `@NAME@`, and not one of systemd's groups such as `@system-service`.
fn names_parameter(word: &str) -> bool {
    word.len() > 2
        && word.starts_with('@')
        && word.ends_with('@')
        && word[1..word.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b == b'_')
}

fn holds_parameters(name: &str, template: &str, keys: &[&str]) {
    for key in keys {
        let found = values_of(template, key);
        assert!(
            found
                .iter()
                .any(|v| v.split_whitespace().any(names_parameter)),
            "{name}: {key} names an install parameter (found {found:?})"
        );
    }
}

fn sets_none(name: &str, template: &str, keys: &[&str]) {
    for key in keys {
        assert!(
            values_of(template, key).is_empty(),
            "{name}: {key} is the other unit's alone"
        );
    }
}

/// **`weaver-claude`'s unit**: every directive of both, the drafts group
/// among them, its egress by address alone, its address families, its
/// system call filter, `UMask=0027` so the drafts group reads what Claude
/// Code writes, and the drafts folder and its state folder writable; the
/// project's source copies read-only (the brief of 2026-12-05); no network
/// taken, no namespace allowed; and the address lines exactly one each,
/// the deny of any and the API's addresses, so development mode loosens
/// nothing of the network.
///
/// Perturbations: put `UMask=0077` back, or drop `SupplementaryGroups=`,
/// and it fails; drop `ReadOnlyPaths=@SOURCE_COPIES@` (measured
/// 2026-12-05), and it fails.
#[test]
fn weaver_claudes_unit_carries_every_directive_spec_8_4_names() {
    let t = CLAUDE_TEMPLATE;
    holds_each("weaver-claude", t, BOTH);
    holds_parameters("weaver-claude", t, BOTH_PARAMETERS);
    holds_each(
        "weaver-claude",
        t,
        &[
            ("IPAddressDeny", "any"),
            ("IPAddressAllow", "@API_ADDRESSES@"),
            ("RestrictAddressFamilies", "AF_UNIX AF_INET AF_INET6"),
            ("SystemCallFilter", "@system-service"),
            ("User", "@CLAUDE_ACCOUNT@"),
            // What Claude Code writes in the setgid drafts folder is read by
            // the drafts group, and by no one else.
            ("UMask", "0027"),
        ],
    );
    let writable = values_of(t, "ReadWritePaths").join(" ");
    for folder in ["@DRAFTS@", "@CLAUDE_STATE@"] {
        assert!(
            writable.contains(folder),
            "weaver-claude writes {folder}: {writable}"
        );
    }
    assert_eq!(values_of(t, "ReadOnlyPaths"), ["@SOURCE_COPIES@"]);
    assert_eq!(values_of(t, "IPAddressDeny"), ["any"]);
    assert_eq!(values_of(t, "IPAddressAllow"), ["@API_ADDRESSES@"]);
    sets_none(
        "weaver-claude",
        t,
        &["PrivateNetwork", "RestrictNamespaces"],
    );
}

/// **`weaver-wire-test`'s unit**: every directive of both, the drafts
/// group it reads the drafts through among them, `UMask=0077`, no network,
/// `/run` hidden, the four namespaces and `@mount` allowed, `AF_UNIX`
/// alone, and the drafts folder read-only and never writable.
#[test]
fn weaver_wire_tests_unit_carries_every_directive_spec_8_4_names() {
    let t = WIRE_TEST_TEMPLATE;
    holds_each("weaver-wire-test", t, BOTH);
    holds_parameters("weaver-wire-test", t, BOTH_PARAMETERS);
    holds_each(
        "weaver-wire-test",
        t,
        &[
            ("PrivateNetwork", "yes"),
            ("TemporaryFileSystem", "/run"),
            ("RestrictNamespaces", "user net mnt pid"),
            ("RestrictAddressFamilies", "AF_UNIX"),
            ("SystemCallFilter", "@system-service @mount"),
            ("ReadOnlyPaths", "@DRAFTS@"),
            ("User", "@TEST_ACCOUNT@"),
            ("UMask", "0077"),
        ],
    );
    let writable = values_of(t, "ReadWritePaths").join(" ");
    assert!(writable.contains("@SCRATCH@"), "{writable}");
    assert!(
        !writable.contains("@DRAFTS@"),
        "a test never writes the drafts: {writable}"
    );
    sets_none("weaver-wire-test", t, &["IPAddressAllow", "IPAddressDeny"]);
}

/// **Each unit renders from its parameters alone**: every one filled, no
/// `@NAME@` is left, and one left out is refused naming it.
#[test]
fn each_unit_renders_from_its_parameters_and_refuses_one_unfilled() {
    for (name, parameters, render) in [
        (
            "weaver-claude",
            CLAUDE_PARAMETERS,
            claude_unit as fn(&[(&str, &str)]) -> anyhow::Result<String>,
        ),
        ("weaver-wire-test", WIRE_TEST_PARAMETERS, wire_test_unit),
    ] {
        let values: Vec<(&str, &str)> = parameters.iter().map(|p| (*p, "v")).collect();
        let unit = render(&values).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        for p in parameters {
            assert!(!unit.contains(&format!("@{p}@")), "{name}: @{p}@ left");
        }
        // The system call groups are systemd's, never parameters.
        assert!(unit.contains("SystemCallFilter=@system-service"), "{name}");
        let short = &values[1..];
        let why = render(short).unwrap_err().to_string();
        assert!(why.contains(parameters[0]), "{name}: {why}");
    }
}

/// **Development mode never widens the unit** (Spec 8.4): the mode is a
/// member of `weaver-claude`'s own config and no parameter of its unit,
/// so the unit rendered is the same text whatever the config says. The
/// template names no mode and no tool, the parameters hold none, and the
/// render takes the parameters alone.
#[test]
fn weaver_claudes_unit_is_the_same_in_both_modes() {
    for word in [
        "tools",
        "modes",
        "contained",
        "development",
        "Bash",
        "WebSearch",
    ] {
        assert!(
            !CLAUDE_TEMPLATE
                .to_lowercase()
                .contains(&word.to_lowercase()),
            "the template names {word}"
        );
    }
    for p in CLAUDE_PARAMETERS {
        assert!(!p.contains("TOOL") && !p.contains("MODE"), "{p}");
    }
    // The render's one input is the parameters: a function of them alone,
    // which no config reaches.
    let render: fn(&[(&str, &str)]) -> anyhow::Result<String> = claude_unit;
    let values: Vec<(&str, &str)> = CLAUDE_PARAMETERS.iter().map(|p| (*p, "v")).collect();
    let unit = render(&values).unwrap();
    for word in ["contained", "development", "modes"] {
        assert!(!unit.contains(word), "the unit names {word}");
    }
}
