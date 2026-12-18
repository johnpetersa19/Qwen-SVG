//! Configuration constants for Qwen-SVG GTK app
//!
//! This file replaces the meson-generated config.rs.in

/// Application version
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Gettext package name
pub const GETTEXT_PACKAGE: &str = "qwen-svg";

/// Locale directory (set at runtime)
pub fn localedir() -> String {
    // Try to find locale directory
    if let Ok(path) = std::env::var("QWEN_SVG_LOCALEDIR") {
        return path;
    }
    // Default fallback
    dirs::data_dir()
        .map(|p| p.join("locale").to_string_lossy().to_string())
        .unwrap_or_else(|| "/usr/share/locale".to_string())
}

/// Package data directory (set at runtime)
pub fn pkgdatadir() -> String {
    if let Ok(path) = std::env::var("QWEN_SVG_PKGDATADIR") {
        return path;
    }
    dirs::data_dir()
        .map(|p| p.join("qwen-svg").to_string_lossy().to_string())
        .unwrap_or_else(|| "/usr/share/qwen-svg".to_string())
}
