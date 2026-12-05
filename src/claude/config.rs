//! **`weaver-claude`'s config** (Spec 8.4). Every location is the install's
//! and has no default here, since a default would be a box path in the
//! repository. The file is read without following a link, and refused
//! where it is not a regular file, where it is owned by anyone but root or
//! the service's own uid, or where a group or other may write it, since it
//! names the program the service runs.

use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

/// The API's origin, where the key's check asks. The one default: a
/// product constant, not a box fact.
pub const API_BASE: &str = "https://api.anthropic.com/";
/// The model the key's token count names, which counting does not bill:
/// the default, a product constant.
pub const CHECK_MODEL: &str = "claude-opus-5-5";

/// The largest config the service reads.
const CONFIG_BOUND: u64 = 64 << 10;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaudeConfig {
    /// The socket the service listens on, absolute.
    pub socket: PathBuf,
    /// The one uid admitted: the server's service user.
    pub server_uid: u32,
    /// The drafts folder, absolute: the one place Claude Code writes.
    pub drafts: PathBuf,
    /// The service's own state folder, absolute: the credential's file
    /// and Claude Code's own config.
    pub state: PathBuf,
    /// The `claude` program, absolute.
    pub claude: PathBuf,
    /// The child's `PATH`, whole.
    pub path: String,
    /// The API's origin, for the key's check.
    #[serde(default = "api_base")]
    pub api_base: String,
    /// The model the key's token count names.
    #[serde(default = "check_model")]
    pub check_model: String,
    /// **The modes this service admits** (Spec 2.16, 8.4): app alone where
    /// the member is absent, so an install runs app whatever the console's
    /// switch says; `["app", "development"]` admits development too. The
    /// console's switch chooses among them; a send naming a mode not
    /// admitted is refused.
    #[serde(default = "app_only")]
    pub modes: Vec<Mode>,
}

/// **Claude Code's mode** (Spec 2.16, 8.4), chosen on the console's switch
/// and admitted by the config's `modes`. Both run under the same unit and
/// the same walls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The application an operator gets: safe mode, reading, searching and
    /// writing files under the working folder alone, no memory.
    #[default]
    App,
    /// The development deployment: Claude Code's full built-in tools, its
    /// memory, no safe mode, every call allowed but the denials, with the
    /// operating system as the boundary.
    Development,
}

impl Mode {
    /// The mode's word, as the store, the asks and the pages say it.
    pub fn word(self) -> &'static str {
        match self {
            Mode::App => "app",
            Mode::Development => "development",
        }
    }

    /// The mode a word names, or none.
    pub fn of(word: &str) -> Option<Mode> {
        match word {
            "app" => Some(Mode::App),
            "development" => Some(Mode::Development),
            _ => None,
        }
    }
}

fn app_only() -> Vec<Mode> {
    vec![Mode::App]
}

fn api_base() -> String {
    API_BASE.to_owned()
}

fn check_model() -> String {
    CHECK_MODEL.to_owned()
}

/// **A service's config file's text**, read without following a link: a
/// regular file owned by root or `own` that no group or other may write, of
/// at most 64 KiB, since it names the program the service runs.
/// `weaver-claude`'s config and `weaver-wire-test`'s are read alike.
pub(crate) fn read_owned(path: &Path, own: u32) -> anyhow::Result<String> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| anyhow::anyhow!("the config could not be opened: {e}"))?;
    let meta = file.metadata()?;
    anyhow::ensure!(meta.is_file(), "the config is not a regular file");
    anyhow::ensure!(
        meta.uid() == 0 || meta.uid() == own,
        "the config is owned by neither root nor this service, and it names the program run"
    );
    anyhow::ensure!(
        meta.mode() & 0o022 == 0,
        "the config may be written by a group or by others, and it names the program run"
    );
    anyhow::ensure!(meta.len() <= CONFIG_BOUND, "the config is past 64 KiB");
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

impl ClaudeConfig {
    /// Whether the config admits `mode`.
    pub fn admits(&self, mode: Mode) -> bool {
        self.modes.contains(&mode)
    }

    /// **The config at `path`**, read without following a link, a regular
    /// file owned by root or this process's effective uid that no group or
    /// other may write, of at most 64 KiB.
    pub fn load(path: &Path) -> anyhow::Result<ClaudeConfig> {
        // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
        Self::load_owned(path, unsafe { libc::geteuid() })
    }

    /// As [`Self::load`], `own` standing for the service's uid: the seam a
    /// test drives, since no test can make a file another uid owns.
    pub(crate) fn load_owned(path: &Path, own: u32) -> anyhow::Result<ClaudeConfig> {
        let config: ClaudeConfig = toml::from_str(&read_owned(path, own)?)?;
        config.checked()?;
        Ok(config)
    }

    /// Every location absolute, the program a file's path, and the API's
    /// base an origin and nothing more.
    pub fn checked(&self) -> anyhow::Result<()> {
        for (name, path) in [
            ("socket", &self.socket),
            ("drafts", &self.drafts),
            ("state", &self.state),
            ("claude", &self.claude),
        ] {
            anyhow::ensure!(path.is_absolute(), "`{name}` is not an absolute path");
        }
        anyhow::ensure!(!self.path.is_empty(), "`path` is empty");
        anyhow::ensure!(
            !self.check_model.is_empty()
                && self.check_model.len() <= 128
                && self
                    .check_model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)),
            "`check_model` is a model's name: letters, digits, `-`, `.` and `_`"
        );
        self.api_base_url()?;
        anyhow::ensure!(
            self.modes.contains(&Mode::App),
            "`modes` admits app, which a fresh install runs"
        );
        anyhow::ensure!(
            self.modes.len() <= 2 && !(self.modes.len() == 2 && self.modes[0] == self.modes[1]),
            "`modes` names each mode once"
        );
        Ok(())
    }

    /// The API's base as a URL: `https`, a host, no path, query, fragment
    /// or credentials. Under test alone `http` to a loopback address is
    /// taken too, for the fake API; the key never crosses a network in the
    /// clear.
    pub fn api_base_url(&self) -> anyhow::Result<Url> {
        let base = Url::parse(&self.api_base)?;
        let loopback = matches!(
            base.host(),
            Some(url::Host::Ipv4(ip)) if ip.is_loopback()
        ) || matches!(base.host(), Some(url::Host::Ipv6(ip)) if ip.is_loopback());
        let scheme =
            base.scheme() == "https" || (cfg!(test) && base.scheme() == "http" && loopback);
        anyhow::ensure!(scheme, "`api_base` is an https origin");
        anyhow::ensure!(
            base.host_str().is_some()
                && base.path() == "/"
                && base.query().is_none()
                && base.fragment().is_none()
                && base.username().is_empty()
                && base.password().is_none(),
            "`api_base` is an origin and nothing more"
        );
        Ok(base)
    }
}
