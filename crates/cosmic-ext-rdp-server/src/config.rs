use std::path::Path;

use anyhow::Result;
use rdp_encode::EncoderType;

// Re-export config types from the shared crate.
pub use rdp_dbus::config::ServerConfig;

/// Load configuration from a TOML file.
///
/// If `path` is `None`, falls back to the default XDG location.
/// Returns the default configuration if the file does not exist.
///
/// # Errors
///
/// Returns an error if the file exists but cannot be read or parsed.
pub fn load_config(path: Option<&Path>) -> Result<ServerConfig> {
    rdp_dbus::config::load(path)
}

/// Parse the `[encode].encoder` config string into an [`EncoderType`].
///
/// Returns `None` for `"auto"` (triggers auto-detection).
pub fn parse_encoder_type(cfg: &ServerConfig) -> Option<EncoderType> {
    let s = &cfg.encode.encoder;
    if s.eq_ignore_ascii_case("auto") {
        return None;
    }
    match s.parse() {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("{e}, falling back to auto-detect");
            None
        }
    }
}

/// Share the same encoder settings between live capture and the diagnostic display.
pub fn encoding(cfg: &ServerConfig) -> rdp_encode::EncoderConfig {
    rdp_encode::EncoderConfig {
        encoder_type: parse_encoder_type(cfg),
        bitrate: cfg.encode.bitrate,
        framerate: cfg.capture.fps,
        keyframe_interval: cfg.capture.fps,
        software_preset: cfg.encode.preset.clone(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_encoding_honors_user_settings() {
        let mut cfg = ServerConfig::default();
        cfg.capture.fps = 60;
        cfg.encode.bitrate = 18_000_000;
        cfg.encode.encoder = "nvenc".into();
        cfg.encode.preset = "veryfast".into();
        let video = encoding(&cfg);
        assert_eq!(video.encoder_type, Some(EncoderType::Nvenc));
        assert_eq!(video.framerate, 60);
        assert_eq!(video.bitrate, 18_000_000);
        assert_eq!(video.keyframe_interval, 60);
        assert_eq!(video.software_preset, "veryfast");
    }
}
