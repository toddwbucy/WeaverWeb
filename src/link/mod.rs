//! The link of `weaver-web-Spec` section 8, the server's half: the durable
//! authority, the register verbs, the mutual-TLS listener with its
//! admission, heartbeat, startup reset and epoch, presence, the landing of
//! observations on the register of agents (section 2.12), and the live
//! window. The client half, which gate-con and admin-con run, and the frames
//! that both halves speak are WeaverAgent's (`weaver-connectors`, linked by the
//! tests alone, and `weaver-link`).
//!
//! **The exclusion the Spec names is the store's own row lock.** Section 8
//! serializes admission, teardown and revocation per credential. The
//! register verbs run as the operator's own process and the listener runs
//! in the server's, and the one exclusion two processes share without a
//! second channel is the row they both write: every path takes
//! `SELECT ... FOR UPDATE` on the agent's row, installs or uninstalls the
//! live connection while it holds that lock, and commits. A revocation
//! then either finds the connection installed and closes it, through the
//! notification the revoking transaction raises and the listener hears, or
//! commits first and the admission's locked recheck sees the credential
//! revoked and refuses. The listener's in-process map is mutated only under
//! that lock, which is what makes it agree with the row.

#[cfg(test)]
pub use weaver_connectors::link::{
    admin_con, admin_log, box_commands, box_line, client, entries, fake_feed, fake_relay,
    fake_server, fake_service, feed, feed_door, gate_con, key_config, pair_client, relay,
    service_invoker, setup_pull, transfer_box, verified,
};
pub use weaver_link::link::{
    admin_service, answer_file, dir_at, frames, names, pair_code, replay, tls,
};

pub mod authority;
pub mod catch;
#[cfg(test)]
mod catch_tests;
pub mod checks;
#[cfg(feature = "enrollment")]
pub mod exchange;
pub mod feed_parts;
#[cfg(feature = "enrollment")]
pub mod gate_enrollment;
pub mod held_turn;
pub mod hold;
pub mod keeping;
pub mod listener;
pub mod pairing;
pub mod prompt_box;
pub mod register;
pub mod replay_crossing;
#[cfg(feature = "enrollment")]
pub mod request;
mod rest;
pub mod state_install;
pub mod state_seed;
pub mod transfers;
pub mod verbs;

#[cfg(test)]
mod admin_con_tests;
#[cfg(test)]
mod admin_service_tests;
#[cfg(all(test, feature = "passkeys"))]
mod admission_tests;
#[cfg(test)]
mod client_tests;
#[cfg(all(test, feature = "passkeys"))]
mod deadline_tests;
#[cfg(test)]
mod faces_asks_tests;
#[cfg(test)]
mod feed_agent_tests;
#[cfg(test)]
mod feed_tests;
#[cfg(all(test, feature = "enrollment"))]
mod gate_enrollment_tests;
#[cfg(test)]
mod held_turn_tests;
#[cfg(test)]
mod hold_tests;
#[cfg(test)]
mod loop_asks_tests;
#[cfg(test)]
mod on_the_feed_tests;
#[cfg(test)]
mod pairing_tests;
#[cfg(test)]
mod prompt_asks_tests;
#[cfg(test)]
mod run_end_tests;
#[cfg(test)]
mod server_asks_tests;
#[cfg(test)]
mod service_invoker_tests;
#[cfg(test)]
pub(crate) mod service_transcript_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trace_setting_tests;
#[cfg(test)]
mod verbs_audit_tests;

pub use authority::{Authority, ClientCredential, fingerprint};
pub use frames::{FromClient, Plane, Position, Refusal, ToClient};
pub use listener::{AUTHORITY_LOCK_KEY, LISTENER_LOCK_KEY, Listener};
pub use register::{Agent, Credential, CredentialState, Observation};
