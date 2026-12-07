//! Where this installation keeps its configuration.
//!
//! The desk and the wall share `$XDG_CONFIG_HOME/arcons-cc/`; the ops app does too, and names its own
//! credential in that directory's `config.toml` (`ops-credentials.toml`) so three applications on one
//! machine cannot overwrite one secret with another. Nothing here reads a token or prints one.

use std::path::PathBuf;

/// The directory both configurations live in, beside the wall's and the desk's.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("arcons-cc"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config").join("arcons-cc"))
}
