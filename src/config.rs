//! TOML configuration, one file per process (Spec section 8). Box
//! facts live in the box's config, and a connector's config is written
//! by the server's register verb at registration and carried to the box
//! by a person; nothing of it enters a repository.
//! The connectors' configs are read by `link::client` and
//! `link::gate_con`, which hold their own trust rule.
//! The server's config names where its authority stands and the one
//! tunable of the link, the silence bound.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The server's config, default `/etc/weaver-web/config.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub listen: String,
    /// Where the server listens for the connector's dial. Loopback by
    /// default, so any exposure is the operator's explicit widening
    /// (Spec section 8).
    #[serde(default = "default_link_listen")]
    pub link_listen: String,
    pub database: String,
    /// The directory holding the server's authority and its own
    /// certificate (Spec section 8): created once by `authority init`,
    /// loaded before the listener starts, and never minted at start.
    /// [`DEFAULT_AUTHORITY_DIR`] where unset (the operator's ruling of
    /// 2026-12-22); another path may be named.
    #[serde(default = "default_authority_dir")]
    pub authority_dir: PathBuf,
    /// **The silence bound is the link's one tunable** (Spec section 8):
    /// a connection silent this long is closed, and each connector is
    /// told its send cadence, the bound divided by four, in the answer to
    /// its hello. Sixty seconds is the Spec's election; at least four
    /// seconds and at most four days (four times `CADENCE_MAX_SECS`), so
    /// the cadence is one a connector accepts.
    #[serde(default = "default_silence_bound_secs")]
    pub silence_bound_secs: u64,
    /// The address the client configs carry as the server's, where it
    /// differs from `link_listen` (a bind on every interface, say, or a
    /// forwarded port). Defaults to `link_listen`.
    #[serde(default)]
    pub link_address: Option<String>,
    /// **The data door** (Spec 8): where the server listens for gate-con,
    /// apart from the management door, `link_listen`, which admin-con and an
    /// appliance's enrollment dial. Optional: where it is absent or equal to
    /// `link_listen`, one door serves both planes, and says so.
    #[serde(default)]
    pub gate_listen: Option<String>,
    /// The address gate-con's config carries as the server's, where it
    /// differs from `gate_listen`, as `link_address` is to `link_listen`.
    /// Refused at load without `gate_listen`.
    #[serde(default)]
    pub gate_address: Option<String>,
    /// The name the server's certificate carries and a connector verifies
    /// it under, independent of the address it dials, so a server that
    /// moves keeps its identity. Pinned in each client config at
    /// registration.
    #[serde(default = "default_server_name")]
    pub server_name: String,
    /// **How long an enrollment token lives**, in hours (design section 7):
    /// 24 by default, long enough to hand a printed token to its person and
    /// short enough that a lost one dies; refused at load at 0 or past
    /// seven days, which bounds a configuration mistake.
    #[serde(default = "default_enrollment_token_hours")]
    pub enrollment_token_hours: u32,
    /// **How many model pulls download at once** (Spec 2.15; the
    /// operator's ruling of 2026-11-29): 3 by default, refused at load
    /// outside 1 to 8, since the queue holds eight.
    #[serde(default = "default_model_pulls_at_once")]
    pub model_pulls_at_once: usize,
    /// **The listener's name on the web** (design section 3): the origin a
    /// browser serializes for it, `https://` and the host, or exactly
    /// `http://localhost` for a plain listener. Optional until the passkey
    /// pull request; checked at start where given.
    #[serde(default)]
    pub origin: Option<String>,
    /// The browser listener's certificate chain and key, PEM, read at start
    /// as the authority is; with both, the listener serves TLS only.
    #[serde(default)]
    pub tls_certificate: Option<PathBuf>,
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
    /// **The relying party's identity** (design section 3): the domain a
    /// passkey is scoped to, the origin's host or a domain it is under.
    /// Configured with `origin` or not at all; checked at start.
    #[serde(default)]
    pub rp_id: Option<String>,
    /// **A session ends this long after its last use** (design section 6),
    /// in seconds: an hour by default, and never under
    /// [`SESSION_IDLE_FLOOR_SECS`].
    #[serde(default = "default_session_idle_secs")]
    pub session_idle_secs: u64,
    /// **A session ends this long after it opened, used or not** (design
    /// section 6), in seconds: twelve hours by default, and never past
    /// [`SESSION_ABSOLUTE_MAX_SECS`].
    #[serde(default = "default_session_absolute_secs")]
    pub session_absolute_secs: u64,
    /// **The operations log's path** (Spec 2.14): where the server appends
    /// one line per failure it raises as an alert. **No default here**: the
    /// install names it, and `serve` refuses to start without it or where
    /// it cannot be opened for appending. The host's commands do not write
    /// it.
    #[serde(default)]
    pub operations_log: Option<PathBuf>,
    /// **The model cache** (Spec 2.15): the directory the console keeps the
    /// models it pulls from Hugging Face in, in Hugging Face's own layout.
    /// [`DEFAULT_MODEL_CACHE`] where unset (the operator's ruling of
    /// 2026-12-22); another path may be named, and there is no "off".
    /// `serve` refuses to start where it is not an absolute path to a
    /// directory the server can create a file in ([`ServerConfig::storage`]).
    #[serde(default = "default_model_cache")]
    pub model_cache: PathBuf,
    /// **The trace store** (Spec 7.11): the directory the catch keeps the
    /// trace's files in, a folder per agent and in it one per feed, on the
    /// storage attached to the server's machine. [`DEFAULT_TRACE_STORE`]
    /// where unset (the operator's ruling of 2026-12-22); another path may
    /// be named, and there is no "off". `serve` refuses to start where it is
    /// not an absolute path to a directory the server can create a file in
    /// ([`ServerConfig::storage`]).
    #[serde(default = "default_trace_store")]
    pub trace_store: PathBuf,
    /// **The marks** (Spec 7.14): the directory that holds one file for
    /// each agent, the marks that people put on its turns.
    /// [`DEFAULT_MARKS_DIR`] where unset. The server makes it when it is
    /// first needed; `serve` refuses to start only where it is not an
    /// absolute path.
    #[serde(default = "default_marks_dir")]
    pub marks_dir: PathBuf,
    /// **The map of HeroBench** (Spec 6.9): the game's own file of its
    /// tiles, `maps.json` in its data folder. With it a game's page can draw
    /// the whole map; unset, it draws what the agent was told alone. `serve`
    /// refuses to start where it is no such file.
    #[serde(default)]
    pub herobench_map: Option<PathBuf>,
    /// **The catch's bound on an agent's lines not yet acknowledged**
    /// (Spec 7.11), 64 MiB where unset; at least 1 MiB and at most the
    /// total's.
    #[serde(default = "default_trace_catch_agent_bytes")]
    pub trace_catch_agent_bytes: u64,
    /// **The catch's bound across all agents** (Spec 7.11), 1 GiB where
    /// unset.
    #[serde(default = "default_trace_catch_total_bytes")]
    pub trace_catch_total_bytes: u64,
    /// **The ways a person may sign in** (Spec 2.13, the operator's ruling
    /// of 2026-11-10): `passkey`, `token`, or both. `["passkey"]` where the
    /// config names none, so a server configured as before behaves as
    /// before; refused at load where it is empty or names a method twice.
    /// The sign-in token is the pre-release stage's posture, which release
    /// tightens.
    #[serde(default = "default_sign_in")]
    pub sign_in: Vec<SignInMethod>,
    /// **No sign-in, for development** (the operator's ruling of
    /// 2026-11-21). Named, every browser request is served as this person,
    /// through a standing session the server opens for them by the sign-in
    /// token's own path (`surfaces::gate::Standing`), so the grant checks,
    /// the authors and the audit stand as they are and only the asking for
    /// a credential is gone. A config naming an empty name, or naming one
    /// while `sign_in` does not name `token`, is refused at load. The person
    /// must stand and be enabled (`person bootstrap`), or the server refuses
    /// to start (`surfaces::gate::Standing::ready`). Each opening of the
    /// standing session ends the person's live enrollment token and any
    /// sign-in token the host printed for them, as every sign-in token's
    /// issue does. Unset, the default, sign-in is required as before.
    /// **Anyone who reaches the listener is that person**, so the listener's
    /// exposure is the box's to hold. Sign-in procedures are taken up closer
    /// to release, and what becomes of this member is ruled then (the
    /// operator's ruling of 2026-11-24).
    #[serde(default)]
    pub no_sign_in_as: Option<String>,
    /// **Claude Code's column beside the console** (Spec 2.16): off by
    /// default. While off, the column's pages answer 404 and no run is
    /// asked. On, `claude_socket` and `wire_test_socket` name the two
    /// services' sockets, absolute; the install names them, and no path
    /// enters the repository.
    #[serde(default)]
    pub claude_code: bool,
    /// **Install state on the Move pane** (Spec 7.9): off by default,
    /// on the Planner's word of 2026-12-15 that it stays switched off on the
    /// page until the operator says. While off, the Move pane says so and
    /// its route answers 403 with no record; Lay schema stands either way.
    #[serde(default)]
    pub install_state: bool,
    /// `weaver-claude`'s socket. **With `wire_test_socket` it mounts the
    /// drafts paths whatever the switch** (the operator's ruling 2 of
    /// 2026-12-12): a person reads, writes and tests a draft with no AI.
    #[serde(default)]
    pub claude_socket: Option<PathBuf>,
    /// `weaver-wire-test`'s socket, named with `claude_socket` or not at
    /// all.
    #[serde(default)]
    pub wire_test_socket: Option<PathBuf>,
    /// **The hooks' door** (Spec 2.17): the one socket an outside coding
    /// session asks Weaver Web through, absolute, in a folder of the
    /// server's own account. Unset, no door stands. Set, `hooks_drafts`,
    /// `hooks_people` and both drafts sockets are named too, or the start
    /// is refused. The install names it, and no path enters the repository.
    #[serde(default)]
    pub hooks_socket: Option<PathBuf>,
    /// **The drafts folder, as a path the server never opens** (Spec 2.17):
    /// the folder whose `ag-` folders pair a session's working folder to
    /// its agent. Absolute.
    #[serde(default)]
    pub hooks_drafts: Option<PathBuf>,
    /// **Who the door admits** (Spec 2.17): each uid mapped to one person
    /// by their `pe-` identity, the operator's account first. Never root's
    /// or the server's uid, no uid or person named twice.
    #[serde(default)]
    pub hooks_people: Vec<crate::hooks::HooksPerson>,
}

/// **A sign-in method the server's config may admit** (Spec 2.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignInMethod {
    /// A passkey's assertion, the method a config naming none admits.
    Passkey,
    /// A sign-in token the host issued (the operator's ruling of
    /// 2026-11-10): a pre-release posture.
    Token,
}

fn default_sign_in() -> Vec<SignInMethod> {
    vec![SignInMethod::Passkey]
}

/// **Where Weaver Web keeps its data** (Spec 8.5, the operator's ruling of
/// 2026-12-22): everything worth backing up stands under one directory,
/// which the operator mounts a drive at or keeps on the root disk, and
/// backs up. These are product defaults, each a setting another path may
/// replace; the install's unit lays each directory (`StateDirectory=`).
pub const DATA_ROOT: &str = "/var/lib/weaver";
/// The trace store's default: the only copy of every agent's trace.
pub const DEFAULT_TRACE_STORE: &str = "/var/lib/weaver/trace";
/// The authority's default, inside Weaver Web's own state.
pub const DEFAULT_AUTHORITY_DIR: &str = "/var/lib/weaver/state/authority";
/// The marks' default, inside Weaver Web's own state: the only copy.
pub const DEFAULT_MARKS_DIR: &str = "/var/lib/weaver/state/marks";
/// The model cache's default, beside the state and not in it: a model can
/// be pulled again by its pinned commit.
pub const DEFAULT_MODEL_CACHE: &str = "/var/lib/weaver/models";
/// **Where the install's daily dump of the store lands** (Spec 8.1): the
/// dump unit writes it, and the server never reads it.
pub const DUMP_DIR: &str = "/var/lib/weaver/state/database";

fn default_trace_store() -> PathBuf {
    PathBuf::from(DEFAULT_TRACE_STORE)
}

fn default_authority_dir() -> PathBuf {
    PathBuf::from(DEFAULT_AUTHORITY_DIR)
}

fn default_marks_dir() -> PathBuf {
    PathBuf::from(DEFAULT_MARKS_DIR)
}

fn default_model_cache() -> PathBuf {
    PathBuf::from(DEFAULT_MODEL_CACHE)
}

fn default_link_listen() -> String {
    "127.0.0.1:8081".into()
}

fn default_silence_bound_secs() -> u64 {
    60
}

fn default_server_name() -> String {
    "weaver-web".into()
}

impl ServerConfig {
    /// The address a client config carries for the server.
    pub fn link_address(&self) -> &str {
        self.link_address.as_deref().unwrap_or(&self.link_listen)
    }

    /// The data door to bind apart from the management door, or `None`
    /// where one door serves both planes (Spec 8).
    pub fn data_door(&self) -> Option<&str> {
        self.gate_listen
            .as_deref()
            .filter(|gate| *gate != self.link_listen)
    }

    /// The address gate-con's config carries for the server (Spec 8):
    /// `gate_address`, else `gate_listen`, else the management door's.
    pub fn gate_address(&self) -> &str {
        match self.data_door() {
            Some(gate) => self.gate_address.as_deref().unwrap_or(gate),
            None => self.link_address(),
        }
    }

    /// **The storage the server writes, as its start checks it** (Spec 2.15
    /// and 7.11): the model cache and the trace store, each named by the
    /// config or its default, each an absolute path to a directory the
    /// server can create a file in, or an error naming the setting and the
    /// path that stops the start, both settings where both fail, so one
    /// start says all it refuses. Nothing here reads, counts or asks about a
    /// backup (Spec 8.5).
    pub fn storage(
        &self,
    ) -> anyhow::Result<(
        crate::hugging_face::cache::Cache,
        crate::link::catch::Config,
    )> {
        // The marks' folder is made at its first use, so its place alone is
        // judged here.
        anyhow::ensure!(
            self.marks_dir.is_absolute(),
            "marks_dir is not an absolute path: {}",
            self.marks_dir.display()
        );
        let cache = crate::hugging_face::cache::Cache::configured(&self.model_cache);
        let trace = crate::link::catch::Config::configured(
            &self.trace_store,
            self.trace_catch_agent_bytes,
            self.trace_catch_total_bytes,
        );
        match (cache, trace) {
            (Ok(cache), Ok(trace)) => Ok((cache, trace)),
            (Err(e), Ok(_)) | (Ok(_), Err(e)) => Err(e),
            (Err(cache), Err(trace)) => Err(anyhow::anyhow!("{cache:#}; and {trace:#}")),
        }
    }

    /// Whether the config admits `method` for sign-in.
    pub fn signs_in_by(&self, method: SignInMethod) -> bool {
        self.sign_in.contains(&method)
    }

    /// **Claude Code's two sockets, where the switch is on** (Spec 2.16):
    /// `None` while `claude_code` is off, whatever else is named; on, both
    /// sockets, each named and absolute, or the start is refused.
    pub fn claude_code_sockets(&self) -> anyhow::Result<Option<(PathBuf, PathBuf)>> {
        if !self.claude_code {
            return Ok(None);
        }
        self.drafts_sockets()
    }

    /// **The drafts' two sockets** (Spec 2.16; the operator's ruling 2 of
    /// 2026-12-12): with the switch off, both where both are named and
    /// absolute, since a person reads, writes and tests a draft with Claude
    /// Code's column off, and otherwise none, a config that started before
    /// starting as it did; with the switch on, both, each named and
    /// absolute, or the start is refused.
    pub fn drafts_sockets(&self) -> anyhow::Result<Option<(PathBuf, PathBuf)>> {
        if !self.claude_code {
            return Ok(match (&self.claude_socket, &self.wire_test_socket) {
                (Some(c), Some(w)) if c.is_absolute() && w.is_absolute() => {
                    Some((c.clone(), w.clone()))
                }
                _ => None,
            });
        }
        let why = "claude_code is on";
        let mut sockets = Vec::with_capacity(2);
        for (name, socket) in [
            ("claude_socket", &self.claude_socket),
            ("wire_test_socket", &self.wire_test_socket),
        ] {
            match socket {
                Some(path) if path.is_absolute() => sockets.push(path.clone()),
                Some(_) => anyhow::bail!("{why} and {name} is not an absolute path"),
                None => anyhow::bail!("{why} and the config names no {name}"),
            }
        }
        let wire_test = sockets.pop().expect("two sockets");
        let claude = sockets.pop().expect("two sockets");
        Ok(Some((claude, wire_test)))
    }
}

fn default_enrollment_token_hours() -> u32 {
    24
}

fn default_trace_catch_agent_bytes() -> u64 {
    crate::link::catch::AGENT_BYTES
}

fn default_trace_catch_total_bytes() -> u64 {
    crate::link::catch::TOTAL_BYTES
}

fn default_model_pulls_at_once() -> usize {
    crate::hugging_face::pull::PULLS_AT_ONCE
}

/// **The shortest idle limit a session may have**: its last use is written
/// at most once a minute, so idle expiry is honoured to within a minute, and
/// a limit of a minute or less would end a session in active use. Five
/// minutes is several times that grain, with margin.
pub const SESSION_IDLE_FLOOR_SECS: u64 = 300;

/// **The longest absolute limit a session may have**: seven days. An
/// absolute limit longer than a week stops being one, and the bound keeps
/// every limit an interval the database can represent, so no configured
/// value breaks every authenticated request at its first use. The idle
/// limit is never past the absolute one, so it is bounded too.
pub const SESSION_ABSOLUTE_MAX_SECS: u64 = 7 * 24 * 60 * 60;

fn default_session_idle_secs() -> u64 {
    60 * 60
}

fn default_session_absolute_secs() -> u64 {
    12 * 60 * 60
}

fn load_toml<T: serde::de::DeserializeOwned>(path: &Path) -> anyhow::Result<T> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("reading config {}: {e}", path.display()))?;
    Ok(toml::from_str(&raw)?)
}

impl ServerConfig {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let cfg: Self = load_toml(path)?;
        // `gate_address` names where gate-con dials the data door, so it
        // means nothing without one (Spec 8).
        if cfg.gate_address.is_some() && cfg.data_door().is_none() {
            anyhow::bail!(
                "gate_address is configured and gate_listen names no data door apart from link_listen"
            );
        }
        // The cadence is the bound divided by four (Spec 8), so a bound under
        // four seconds has no cadence and is refused here rather than at the
        // first hello.
        if cfg.silence_bound_secs < 4 {
            anyhow::bail!(
                "silence_bound_secs is {}, under the 4 the cadence rule admits",
                cfg.silence_bound_secs
            );
        }
        // And a bound whose cadence a connector would refuse is refused
        // here, from the one constant both ends hold.
        let max = 4 * crate::link::frames::CADENCE_MAX_SECS;
        if cfg.silence_bound_secs > max {
            anyhow::bail!(
                "silence_bound_secs is {}, over the {max} (four days) whose cadence a connector accepts",
                cfg.silence_bound_secs
            );
        }
        let most = crate::store::identity::TOKEN_LIFETIME_MAX_HOURS;
        if cfg.enrollment_token_hours == 0 || cfg.enrollment_token_hours > most {
            anyhow::bail!(
                "enrollment_token_hours is {}, outside 1 to {most} (seven days)",
                cfg.enrollment_token_hours
            );
        }
        if cfg.trace_catch_agent_bytes < 1024 * 1024
            || cfg.trace_catch_agent_bytes > cfg.trace_catch_total_bytes
        {
            anyhow::bail!(
                "trace_catch_agent_bytes is {}, outside 1048576 (1 MiB) to trace_catch_total_bytes ({})",
                cfg.trace_catch_agent_bytes,
                cfg.trace_catch_total_bytes
            );
        }
        let most = crate::hugging_face::pull::MAX_PULLS_AT_ONCE;
        if cfg.model_pulls_at_once == 0 || cfg.model_pulls_at_once > most {
            anyhow::bail!(
                "model_pulls_at_once is {}, outside 1 to {most}",
                cfg.model_pulls_at_once
            );
        }
        // The last use is written at most once a minute, so an idle limit
        // near that grain would end a session in active use; and an idle
        // limit past the absolute one could never be reached.
        if cfg.session_idle_secs < SESSION_IDLE_FLOOR_SECS {
            anyhow::bail!(
                "session_idle_secs is {}, under {SESSION_IDLE_FLOOR_SECS}: a session's last use is written at most once a minute, so idle expiry is honoured to within a minute and its limit must be several times that",
                cfg.session_idle_secs
            );
        }
        if cfg.session_absolute_secs > SESSION_ABSOLUTE_MAX_SECS {
            anyhow::bail!(
                "session_absolute_secs is {}, over {SESSION_ABSOLUTE_MAX_SECS} (seven days): an absolute limit longer than a week stops being one",
                cfg.session_absolute_secs
            );
        }
        // A list naming no method would serve no sign-in at all, and one
        // naming a method twice is a mistake the reader of the file should
        // see rather than one the server quietly folds.
        if cfg.sign_in.is_empty() {
            anyhow::bail!("sign_in names no method; name passkey, token or both");
        }
        for (at, method) in cfg.sign_in.iter().enumerate() {
            if cfg.sign_in[..at].contains(method) {
                anyhow::bail!("sign_in names {method:?} twice");
            }
        }
        // The standing session is opened by the sign-in token's own path, so
        // a config naming a standing person names the token too.
        if let Some(name) = cfg.no_sign_in_as.as_deref() {
            if name.trim().is_empty() {
                anyhow::bail!(
                    "no_sign_in_as is empty; name the person every request is served as, or leave it out"
                );
            }
            if !cfg.signs_in_by(SignInMethod::Token) {
                anyhow::bail!(
                    "no_sign_in_as is named but sign_in does not name token: the standing session is opened by the sign-in token's path"
                );
            }
        }
        if cfg.session_idle_secs > cfg.session_absolute_secs {
            anyhow::bail!(
                "session_idle_secs is {} and session_absolute_secs {}: the idle limit is no longer than the absolute",
                cfg.session_idle_secs,
                cfg.session_absolute_secs
            );
        }
        // Claude Code's switch on names both sockets, each absolute.
        cfg.drafts_sockets()?;
        // **The hooks' door names everything it stands on** (Spec 2.17).
        crate::hooks::checked_config(&cfg)?;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The data door is optional and its address needs it** (Spec 8): no
    /// `gate_listen` is one door, and gate-con dials the management door's
    /// address; a `gate_listen` equal to `link_listen` is one door too; a
    /// data door apart gives gate-con `gate_address`, else `gate_listen`;
    /// and `gate_address` without a data door is refused at load.
    #[test]
    fn the_data_door_is_optional_and_its_address_needs_it() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let load = |extra: &str| {
            std::fs::write(
                &path,
                format!(
                    "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\nlink_listen = \"0.0.0.0:8081\"\nlink_address = \"10.0.0.1:8081\"\n{extra}"
                ),
            )
            .unwrap();
            ServerConfig::load(&path)
        };
        let one = load("").unwrap();
        assert_eq!(
            (one.data_door(), one.gate_address()),
            (None, "10.0.0.1:8081")
        );
        let same = load("gate_listen = \"0.0.0.0:8081\"\n").unwrap();
        assert_eq!(same.data_door(), None);
        let two = load("gate_listen = \"0.0.0.0:8082\"\n").unwrap();
        assert_eq!(
            (two.data_door(), two.gate_address()),
            (Some("0.0.0.0:8082"), "0.0.0.0:8082")
        );
        let named =
            load("gate_listen = \"0.0.0.0:8082\"\ngate_address = \"10.0.1.1:8082\"\n").unwrap();
        assert_eq!(named.gate_address(), "10.0.1.1:8082");
        let why = load("gate_address = \"10.0.1.1:8082\"\n")
            .unwrap_err()
            .to_string();
        assert!(why.contains("gate_address"), "{why}");
    }

    /// **The server refuses a silence bound whose cadence a connector would
    /// refuse**, so the two ends agree from one constant.
    #[test]
    fn a_silence_bound_past_four_days_is_refused() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let write = |bound: u64| {
            std::fs::write(
                &path,
                format!(
                    "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\nsilence_bound_secs = {bound}\n"
                ),
            )
            .unwrap();
        };
        let max = 4 * crate::link::frames::CADENCE_MAX_SECS;
        write(max);
        assert_eq!(ServerConfig::load(&path).unwrap().silence_bound_secs, max);
        write(max + 1);
        let why = ServerConfig::load(&path).unwrap_err().to_string();
        assert!(why.contains("four days"), "{why}");
        write(3);
        assert!(ServerConfig::load(&path).is_err());
    }

    /// **An enrollment token's configured lifetime is at most seven days**,
    /// refused at load past it or at zero; 24 hours where unset.
    #[test]
    fn a_token_lifetime_past_seven_days_is_refused() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        assert_eq!(
            ServerConfig::load(&path).unwrap().enrollment_token_hours,
            24
        );
        for (hours, ok) in [(168, true), (169, false), (0, false)] {
            std::fs::write(&path, format!("{base}enrollment_token_hours = {hours}\n")).unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{hours}: {:?}", loaded.err());
        }
    }

    /// **The catch's bounds are 64 MiB an agent and 1 GiB in all by
    /// default** (Spec 7.11), an agent's refused under 1 MiB or past the
    /// total's.
    #[test]
    fn the_catchs_bounds_default_and_an_agents_is_held_under_the_total() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        let cfg = ServerConfig::load(&path).unwrap();
        assert_eq!(
            (cfg.trace_catch_agent_bytes, cfg.trace_catch_total_bytes),
            (64 * 1024 * 1024, 1024 * 1024 * 1024)
        );
        for (agent, total, ok) in [
            (1048576, 1048576, true),
            (1048575, 1073741824, false),
            (2097152, 1048576, false),
        ] {
            std::fs::write(
                &path,
                format!(
                    "{base}trace_catch_agent_bytes = {agent}\ntrace_catch_total_bytes = {total}\n"
                ),
            )
            .unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{agent} {total}: {:?}", loaded.err());
        }
    }

    /// **The storage defaults under `/var/lib/weaver`** (Spec 7.11, 2.15
    /// and 8; the operator's ruling of 2026-12-22): a config naming none of
    /// the four settings resolves each to its default, the trace store at
    /// `/var/lib/weaver/trace`, the authority at
    /// `/var/lib/weaver/state/authority`, the marks at
    /// `/var/lib/weaver/state/marks` (Spec 7.14) and the model cache at
    /// `/var/lib/weaver/models`; a config naming one keeps the path it
    /// names, so another place can still be chosen. Read through the
    /// config's own seam, so nothing under `/var/lib` is touched.
    ///
    /// Perturbation: point `default_trace_store`, `default_authority_dir`
    /// or `default_model_cache` elsewhere, and the default's comparison
    /// fails naming it.
    #[test]
    fn the_storage_settings_default_under_var_lib_weaver() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        std::fs::write(
            &path,
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\n",
        )
        .unwrap();
        let cfg = ServerConfig::load(&path).unwrap();
        assert_eq!(
            cfg.trace_store,
            Path::new("/var/lib/weaver/trace"),
            "trace_store"
        );
        assert_eq!(
            cfg.authority_dir,
            Path::new("/var/lib/weaver/state/authority"),
            "authority_dir"
        );
        assert_eq!(
            cfg.model_cache,
            Path::new("/var/lib/weaver/models"),
            "model_cache"
        );
        assert_eq!(
            cfg.marks_dir,
            Path::new("/var/lib/weaver/state/marks"),
            "marks_dir"
        );
        for (setting, at) in [
            (cfg.marks_dir.as_path(), DEFAULT_MARKS_DIR),
            (cfg.trace_store.as_path(), DEFAULT_TRACE_STORE),
            (cfg.authority_dir.as_path(), DEFAULT_AUTHORITY_DIR),
            (cfg.model_cache.as_path(), DEFAULT_MODEL_CACHE),
        ] {
            assert!(setting.starts_with(DATA_ROOT), "{at}");
        }
        std::fs::write(
            &path,
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\ntrace_store = \"/t\"\nauthority_dir = \"/a\"\nmodel_cache = \"/m\"\n",
        )
        .unwrap();
        let named = ServerConfig::load(&path).unwrap();
        assert_eq!(
            (
                named.trace_store.as_path(),
                named.authority_dir.as_path(),
                named.model_cache.as_path()
            ),
            (Path::new("/t"), Path::new("/a"), Path::new("/m"))
        );
    }

    /// **A store the server cannot write refuses the start, the path named**
    /// (Spec 2.15 and 7.11): `storage`, the start's check, takes a model
    /// cache and a trace store that are directories it can create a file
    /// in, and refuses one that is missing, relative or shut, naming the
    /// setting and its path, so a machine that never laid them is refused
    /// and never served quietly. **Unset is the default and is checked the
    /// same way**: where this machine has no `/var/lib/weaver`, a config
    /// naming no trace store, or no model cache, is refused naming the
    /// default's path. The check of the default reads that path's metadata
    /// and writes nothing, since a probe is made only in a directory that
    /// stands.
    ///
    /// **Both are named where both fail.**
    ///
    /// Perturbation: drop the trace store's check from `storage`, and the
    /// missing trace store is taken; drop the cache's, and the missing cache
    /// is; answer the cache's refusal alone where both fail, and the trace
    /// store goes unnamed.
    #[test]
    fn the_start_refuses_a_store_it_cannot_write_naming_it() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let (trace, models) = (dir.path().join("trace"), dir.path().join("models"));
        std::fs::create_dir(&trace).unwrap();
        std::fs::create_dir(&models).unwrap();
        let load = |members: &str| {
            std::fs::write(
                &path,
                format!(
                    "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n{members}"
                ),
            )
            .unwrap();
            ServerConfig::load(&path).unwrap()
        };
        let both = |t: &Path, m: &Path| {
            load(&format!(
                "trace_store = \"{}\"\nmodel_cache = \"{}\"\n",
                t.display(),
                m.display()
            ))
        };
        let (cache, catch) = both(&trace, &models).storage().unwrap();
        assert_eq!(
            (cache.root(), catch.dir.as_path()),
            (models.as_path(), trace.as_path())
        );
        let mut relative = both(&trace, &models);
        relative.marks_dir = PathBuf::from("marks");
        let why = format!("{:#}", relative.storage().unwrap_err());
        assert!(why.contains("marks_dir"), "{why}");
        let missing = dir.path().join("never-laid");
        for (cfg, setting) in [
            (both(&missing, &models), "trace_store"),
            (both(&trace, &missing), "model_cache"),
            (both(Path::new("relative"), &models), "trace_store"),
        ] {
            let why = format!("{:#}", cfg.storage().unwrap_err());
            assert!(why.contains(setting), "{setting}: {why}");
        }
        let why = format!("{:#}", both(&missing, &models).storage().unwrap_err());
        assert!(why.contains(&missing.display().to_string()), "{why}");
        let also = dir.path().join("never-laid-either");
        let why = format!("{:#}", both(&missing, &also).storage().unwrap_err());
        for named in [
            "trace_store".to_owned(),
            "model_cache".to_owned(),
            missing.display().to_string(),
            also.display().to_string(),
        ] {
            assert!(why.contains(&named), "{named}: {why}");
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&trace, std::fs::Permissions::from_mode(0o500)).unwrap();
        let shut = both(&trace, &models).storage();
        std::fs::set_permissions(&trace, std::fs::Permissions::from_mode(0o700)).unwrap();
        if unsafe { libc::geteuid() } != 0 {
            let why = format!("{:#}", shut.unwrap_err());
            assert!(why.contains("cannot create a file in trace_store"), "{why}");
        } else {
            eprintln!("skipped: root may write in a folder that is shut");
        }
        if !Path::new(DATA_ROOT).exists() {
            let only_models = load(&format!("model_cache = \"{}\"\n", models.display()));
            let why = format!("{:#}", only_models.storage().unwrap_err());
            assert!(why.contains(DEFAULT_TRACE_STORE), "{why}");
            let only_trace = load(&format!("trace_store = \"{}\"\n", trace.display()));
            let why = format!("{:#}", only_trace.storage().unwrap_err());
            assert!(why.contains(DEFAULT_MODEL_CACHE), "{why}");
        } else {
            eprintln!("skipped: {DATA_ROOT} stands here, so no default is missing");
        }
    }

    /// **Three model pulls download at once by default**, refused at load
    /// at zero or past eight.
    #[test]
    fn model_pulls_at_once_is_three_and_bounded_one_to_eight() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        assert_eq!(ServerConfig::load(&path).unwrap().model_pulls_at_once, 3);
        for (n, ok) in [(1, true), (8, true), (9, false), (0, false)] {
            std::fs::write(&path, format!("{base}model_pulls_at_once = {n}\n")).unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{n}: {:?}", loaded.err());
        }
    }

    /// **A session's limits are an hour idle and twelve hours open by
    /// default**; an idle limit under five minutes is refused, since the
    /// last use is written at most once a minute, and so is one past the
    /// absolute limit; an absolute limit past seven days is refused, the
    /// largest integer a config can hold among them.
    #[test]
    fn a_sessions_limits_default_and_refuse_what_cannot_hold() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        let loaded = ServerConfig::load(&path).unwrap();
        assert_eq!(
            (loaded.session_idle_secs, loaded.session_absolute_secs),
            (3600, 43200)
        );
        for (idle, absolute, ok) in [
            (300, 300, true),
            (299, 43200, false),
            (30, 43200, false),
            (0, 43200, false),
            (300, 0, false),
            (301, 300, false),
            (300, 604800, true),
            (300, 604801, false),
            (300, i64::MAX as u64, false),
        ] {
            std::fs::write(
                &path,
                format!("{base}session_idle_secs = {idle}\nsession_absolute_secs = {absolute}\n"),
            )
            .unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{idle}/{absolute}: {:?}", loaded.err());
        }
    }

    /// **Sign-in is by passkey where the config names no method**, and the
    /// sign-in token only where it names `token` (Spec 2.13); a list naming
    /// no method or one twice is refused at load, as is a method the server
    /// does not know.
    #[test]
    fn sign_in_is_by_passkey_unless_the_config_names_the_token() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        let loaded = ServerConfig::load(&path).unwrap();
        assert_eq!(loaded.sign_in, vec![SignInMethod::Passkey]);
        assert!(loaded.signs_in_by(SignInMethod::Passkey));
        assert!(!loaded.signs_in_by(SignInMethod::Token));
        for (list, ok) in [
            (r#"["passkey"]"#, true),
            (r#"["passkey", "token"]"#, true),
            (r#"["token"]"#, true),
            (r#"[]"#, false),
            (r#"["passkey", "passkey"]"#, false),
            (r#"["token", "passkey", "token"]"#, false),
            (r#"["password"]"#, false),
        ] {
            std::fs::write(&path, format!("{base}sign_in = {list}\n")).unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{list}: {:?}", loaded.err());
        }
        std::fs::write(&path, format!("{base}sign_in = [\"passkey\", \"token\"]\n")).unwrap();
        assert!(
            ServerConfig::load(&path)
                .unwrap()
                .signs_in_by(SignInMethod::Token)
        );
    }

    /// **No sign-in is named with the token's method or not at all** (the
    /// operator's ruling of 2026-11-21): unset by default, loaded where
    /// `sign_in` names `token`, and refused where it does not or where the
    /// name is empty.
    #[test]
    fn no_sign_in_names_a_person_and_needs_the_token() {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let base =
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n";
        std::fs::write(&path, base).unwrap();
        assert_eq!(ServerConfig::load(&path).unwrap().no_sign_in_as, None);
        for (rest, ok) in [
            ("sign_in = [\"token\"]\nno_sign_in_as = \"admin\"\n", true),
            (
                "sign_in = [\"passkey\", \"token\"]\nno_sign_in_as = \"admin\"\n",
                true,
            ),
            ("no_sign_in_as = \"admin\"\n", false),
            (
                "sign_in = [\"passkey\"]\nno_sign_in_as = \"admin\"\n",
                false,
            ),
            ("sign_in = [\"token\"]\nno_sign_in_as = \" \"\n", false),
        ] {
            std::fs::write(&path, format!("{base}{rest}")).unwrap();
            let loaded = ServerConfig::load(&path);
            assert_eq!(loaded.is_ok(), ok, "{rest}: {:?}", loaded.err());
        }
    }
}
