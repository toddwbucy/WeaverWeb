//! conforms: web-the-service-socket-bounds-every-line
//!
//! The service's socket from the connector's side (Spec 7.2,
//! `weaver-admin-operator-contract` section 8): the client against the fake
//! service, every opening word at every purpose it can answer, the bounds on
//! every line, and each exchange the fake serves. No test reaches an agent or
//! a privileged program.

use super::admin_service;

/// **The listener's ceiling bound holds every line admin-con can name**, so an
/// admin-con's hello is never refused as past its bound.
///
/// Perturbation (measured 2026-12-18): leave the bound at twenty-one, and
/// it fails.
#[test]
fn the_ceiling_bound_holds_every_line_admin_con_names() {
    assert_eq!(super::listener::CEILING_BOUND, admin_service::lines().len());
}
