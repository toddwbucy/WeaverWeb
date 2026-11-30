//! **`weaver-claude`'s config** (Spec 8.4). Every location is the install's
//! and has no default here, since a default would be a box path in the
//! repository. The file is read without following a link, and refused
//! where it is not a regular file or where a group or other may write it,
//! since it names the program the service runs.

use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use url::Url;

/// The API's origin, where the key's check asks. The one default: a
/// product constant, not a box fact.
pub const API_BASE: &str = "https://api.anthropic.com/";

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
}

fn api_base() -> String {
    API_BASE.to_owned()
}

impl ClaudeConfig {
    /// **The config at `path`**, read without following a link, a regular
    /// file no group or other may write, of at most 64 KiB.
    pub fn load(path: &Path) -> anyhow::Result<ClaudeConfig> {
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(|e| anyhow::anyhow!("the config could not be opened: {e}"))?;
        let meta = file.metadata()?;
        anyhow::ensure!(meta.is_file(), "the config is not a regular file");
        anyhow::ensure!(
            meta.mode() & 0o022 == 0,
            "the config may be written by a group or by others, and it names the program run"
        );
        anyhow::ensure!(meta.len() <= CONFIG_BOUND, "the config is past 64 KiB");
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let config: ClaudeConfig = toml::from_str(&text)?;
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
        self.api_base_url()?;
        Ok(())
    }

    /// The API's base as a URL: `https` or `http`, a host, no path, query,
    /// fragment or credentials.
    pub fn api_base_url(&self) -> anyhow::Result<Url> {
        let base = Url::parse(&self.api_base)?;
        anyhow::ensure!(
            matches!(base.scheme(), "https" | "http")
                && base.host_str().is_some()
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
