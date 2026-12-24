//! conforms: web-claude-credential-in-no-answer
//! conforms: web-claude-admits-the-server-alone
//! conforms: web-claude-one-credential-nothing-inherited
//! conforms: web-claude-draft-paths-stay-inside
//! conforms: web-wire-test-held-apart-agent-python
//! conforms: web-wire-test-board-byte-for-byte
//!
//! **`weaver-claude`: Claude Code beside the console** (Spec 2.16 and 8.4;
//! `docs/project/brief-2026-11-30-claude-code-on-the-console.md`). A
//! service of its own, run by its own unit and never by the server, that
//! runs Claude Code on the drafts folder and keeps the one credential
//! Claude Code spends. It listens on a local stream socket whose one client
//! is the server, admitted by the peer's uid at every accept, and answers
//! one JSON line for each JSON line asked.
//!
//! - [`config`]: the service's config, read as a connector reads its own.
//! - [`asks`]: the asks and the answers, the wire's one vocabulary.
//! - [`drafts`]: the drafts folder, read without following a link.
//! - [`credential`]: the one credential, its file, its status and its check.
//! - [`run`]: Claude Code's run, its environment built from nothing.
//! - [`service`]: the socket, the admission and the dispatch.
//! - [`fixtures`]: the board and the fake harness end, pinned by SHA-256.
//! - [`tester`]: `weaver-wire-test`, a draft's test run with no network,
//!   on the same vocabulary and the same admission.
//! - [`client`]: the server's client half, one ask line to a service's
//!   socket and one answer line back.
//!
//! **The credential's value goes nowhere but its file and the child's
//! environment**: no answer, log line or error names it, and its type
//! prints as redacted.

pub mod asks;
pub mod client;
pub mod config;
pub mod credential;
pub mod drafts;
pub mod fixtures;
pub mod follow;
pub mod hooks_folder;
pub mod laying;
pub mod provenance;
pub mod run;
pub mod service;
pub mod tester;
