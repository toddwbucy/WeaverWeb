//! conforms: web-the-service-socket-bounds-every-line
//!
//! The service's socket from the connector's side (Spec 7.2,
//! `weaver-admin-operator-contract` section 8): the client against the fake
//! service, every opening word at every purpose it can answer, the bounds on
//! every line, and each exchange the fake serves. No test reaches an agent or
//! a privileged program.

use super::admin_service::{self};

/// **The listener's ceiling bound holds every line admin-con can name**:
/// twenty-five at version 14, the sixteen, then `lay-schema` and
/// `install-state` (the contract's section 8.16), then `release-turn`,
/// `refuse-turn`, `install-tables` and `set-conversation` (sections 8.17,
/// 8.18 and 8.19), then `remove-loop` (section 8.9), then `replay` (section
/// 8.21), then `keep-save-points` (section 8.22), so a version 14
/// admin-con's hello is never refused as past its bound. Version 13 names
/// the twenty-four before it, versions 10 and 11 the twenty-three, version 9
/// the twenty-two and version 8 the eighteen (section 8.3).
///
/// Perturbation (measured 2026-12-18): leave the bound at twenty-one, and
/// it fails.
#[test]
fn the_ceiling_bound_holds_every_line_admin_con_names() {
    let lines = admin_service::lines(admin_service::VERSION);
    assert_eq!(admin_service::VERSION, 14);
    assert_eq!(lines.len(), 25);
    assert_eq!(lines[..24], admin_service::lines(13)[..]);
    assert_eq!(
        lines[..23],
        admin_service::lines(11)[..],
        "version 13 adds one line to version 11's"
    );
    assert_eq!(admin_service::lines(11), admin_service::lines(10));
    assert_eq!(&lines[16..18], admin_service::MOVE_LINES);
    assert_eq!(
        &lines[18..],
        [
            "release-turn",
            "refuse-turn",
            "install-tables",
            "set-conversation",
            "remove-loop",
            "replay",
            "keep-save-points"
        ]
    );
    assert_eq!(admin_service::lines(9).len(), 22);
    assert_eq!(admin_service::lines(8).len(), 18);
    assert_eq!(super::listener::CEILING_BOUND, lines.len());
}
