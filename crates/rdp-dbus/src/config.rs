use std::net::SocketAddr;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Default config directory under `$XDG_CONFIG_HOME`.
const CONFIG_DIR: &str = "cosmic-ext-rdp-server";
/// Default config file name.
const CONFIG_FILE: &str = "config.toml";

/// Resolve the default config file path.
///
/// Returns `$XDG_CONFIG_HOME/cosmic-ext-rdp-server/config.toml` or
/// `~/.config/cosmic-ext-rdp-server/config.toml`.
#[must_use]
pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join(CONFIG_DIR)
        .join(CONFIG_FILE)
}

/// Load the server configuration from a TOML file.
///
/// If `path` is `None`, reads from the default location.
/// Returns the default configuration if the file does not exist.
///
/// # Errors
///
/// Returns an error if the file exists but cannot be read or parsed.
pub fn load(path: Option<&Path>) -> Result<ServerConfig> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => config_path(),
    };

    if !path.exists() {
        tracing::debug!(?path, "Config file not found, using defaults");
        return Ok(ServerConfig::default());
    }

    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read config: {}", path.display()))?;

    let config: ServerConfig = toml::from_str(&contents)
        .with_context(|| format!("failed to parse config: {}", path.display()))?;

    tracing::info!(?path, "Configuration loaded");
    Ok(config)
}

/// Save the server configuration to the default TOML location.
///
/// Uses atomic write (write to temp file, then rename) to prevent
/// partial writes. Creates the parent directory if it does not exist.
///
/// # Errors
///
/// Returns an error if the file cannot be written.
pub fn save(config: &ServerConfig) -> Result<()> {
    config.validate()?;
    let path = config_path();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create config dir: {}", parent.display()))?;

        // Restrict directory permissions (config may contain auth password).
        #[cfg(unix)]
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("failed to set config dir permissions: {}", parent.display()))?;
    }

    let contents = toml::to_string_pretty(config).context("failed to serialize config")?;

    // Atomic write: write to temp file, then rename.
    let tmp_path = path.with_extension("toml.tmp");
    std::fs::write(&tmp_path, contents)
        .with_context(|| format!("failed to write temp config: {}", tmp_path.display()))?;

    // Set restrictive permissions before rename (config may contain auth password).
    #[cfg(unix)]
    std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("failed to set config permissions: {}", tmp_path.display()))?;

    std::fs::rename(&tmp_path, &path)
        .with_context(|| format!("failed to rename config: {}", path.display()))?;

    tracing::info!(?path, "Configuration saved");
    Ok(())
}

/// Server configuration loaded from TOML file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    /// Network bind address and port.
    pub bind: SocketAddr,

    /// TLS certificate path (PEM). If absent, generate self-signed.
    pub cert_path: Option<PathBuf>,

    /// TLS private key path (PEM). Required if `cert_path` is set.
    pub key_path: Option<PathBuf>,

    /// Use a static blue screen instead of live capture.
    pub static_display: bool,

    /// Authentication settings.
    pub auth: AuthConfig,

    /// Capture settings.
    pub capture: CaptureConfig,

    /// Encoding settings.
    pub encode: EncodeConfig,

    /// Clipboard settings.
    pub clipboard: ClipboardConfig,

    /// Audio forwarding settings.
    pub audio: AudioConfig,
}

/// NLA authentication configuration.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    /// Enable NLA (Network Level Authentication) via `CredSSP`.
    /// When enabled, clients must authenticate before seeing the desktop.
    pub enable: bool,

    /// Username for NLA authentication.
    pub username: String,

    /// Password for NLA authentication.
    /// Consider using a secrets file instead of storing in the config.
    pub password: String,

    /// Windows domain (optional).
    pub domain: Option<String>,
}

impl std::fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthConfig")
            .field("enable", &self.enable)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("domain", &self.domain)
            .finish()
    }
}

/// Screen capture settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureConfig {
    /// Target frames per second.
    pub fps: u32,

    /// `PipeWire` channel capacity (number of buffered frames).
    pub channel_capacity: usize,

    /// Enable multi-monitor capture (merges all selected monitors into
    /// a single virtual desktop).
    pub multi_monitor: bool,

    /// Swap Red and Blue color channels.  Enabled by default because
    /// COSMIC's xdg-desktop-portal delivers `RGBx` byte-order data while
    /// reporting `BGRx` format.  Set to `false` if colors look inverted.
    pub swap_colors: bool,
}

/// Audio forwarding settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// Enable RDPSND audio forwarding.
    pub enable: bool,

    /// Audio sample rate in Hz.
    pub sample_rate: u32,

    /// Number of audio channels.
    pub channels: u16,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enable: true,
            sample_rate: 44100,
            channels: 2,
        }
    }
}

/// Clipboard sharing settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    /// Enable clipboard sharing between local and remote sessions.
    pub enable: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self { enable: true }
    }
}

/// Video encoding settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EncodeConfig {
    /// Preferred encoder: "vaapi", "nvenc", "software", or "auto".
    pub encoder: String,

    /// H.264 encoding preset.
    pub preset: String,

    /// Target bitrate in bits per second.
    pub bitrate: u32,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:3389".parse().expect("valid default address"),
            cert_path: None,
            key_path: None,
            static_display: false,
            auth: AuthConfig::default(),
            capture: CaptureConfig::default(),
            encode: EncodeConfig::default(),
            clipboard: ClipboardConfig::default(),
            audio: AudioConfig::default(),
        }
    }
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            fps: 30,
            channel_capacity: 4,
            multi_monitor: false,
            // COSMIC's xdg-desktop-portal delivers RGBx byte-order pixel
            // data while reporting BGRx format ID.  Default to swapping
            // R↔B so colors are correct out of the box.
            swap_colors: true,
        }
    }
}

impl Default for EncodeConfig {
    fn default() -> Self {
        Self {
            encoder: "auto".to_string(),
            preset: "ultrafast".to_string(),
            bitrate: 10_000_000,
        }
    }
}

impl ServerConfig {
    /// Apply the same constraints on launch, on reload and before saving from the GUI.
    pub fn validate(&self) -> Result<()> {
        use anyhow::ensure;
        ensure!(self.bind.port() > 0, "Port must be between 1 and 65535");
        ensure!(self.bind.ip().is_loopback() || self.auth.enable,
            "Enable NLA before sharing beyond localhost");
        if self.auth.enable {
            ensure!(!self.auth.username.trim().is_empty() && !self.auth.password.is_empty(),
                "NLA requires a username and password");
        }
        ensure!(self.key_path.is_some() == self.cert_path.is_some(),
            "Choose both certificate and private key or leave both blank");
        ensure!((1..=240).contains(&self.capture.fps), "FPS must be between 1 and 240");
        ensure!((1..=64).contains(&self.capture.channel_capacity),
            "Buffer capacity must be between 1 and 64");
        ensure!((100_000..=100_000_000).contains(&self.encode.bitrate),
            "Bitrate must be between 0.1 and 100 Mbps");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_local_only() {
        let cfg = ServerConfig::default();
        assert!(cfg.bind.ip().is_loopback());
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn zero_port_is_rejected_before_announcing_an_address() {
        let mut cfg = ServerConfig::default();
        cfg.bind.set_port(0);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn public_bind_needs_complete_nla_credentials() {
        for bind in ["0.0.0.0:3389", "[::]:3389"] {
            let mut cfg = ServerConfig { bind: bind.parse().unwrap(), ..Default::default() };
            assert!(cfg.validate().is_err());
            cfg.auth.enable = true;
            assert!(cfg.validate().is_err());
            cfg.auth.username = "test".into();
            assert!(cfg.validate().is_err());
            cfg.auth.password = "example".into();
            assert!(cfg.validate().is_ok());
        }
    }

    #[test]
    fn invalid_video_settings_are_rejected_before_capture() {
        let mut cfg = ServerConfig::default();
        cfg.capture.fps = 0;
        assert!(cfg.validate().is_err());
        cfg.capture.fps = 60;
        cfg.capture.channel_capacity = 0;
        assert!(cfg.validate().is_err());
        cfg.capture.channel_capacity = 4;
        cfg.encode.bitrate = 0;
        assert!(cfg.validate().is_err());
    }
}
