//! The XDG base directories, the user's own directory first.

use std::path::PathBuf;

/// `$XDG_CONFIG_HOME`, then each of `$XDG_CONFIG_DIRS`.
pub fn config_dirs() -> Vec<PathBuf> {
    base_dirs("XDG_CONFIG_HOME", ".config", "XDG_CONFIG_DIRS", "/etc/xdg")
}

/// `$XDG_DATA_HOME`, then each of `$XDG_DATA_DIRS`.
pub fn data_dirs() -> Vec<PathBuf> {
    base_dirs(
        "XDG_DATA_HOME",
        ".local/share",
        "XDG_DATA_DIRS",
        "/usr/local/share:/usr/share",
    )
}

/// The names in `$XDG_CURRENT_DESKTOP`, in lowercase, as the desktop-specific
/// file names use them.
pub fn desktop_names() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|name| !name.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn base_dirs(
    home_variable: &str,
    home_fallback: &str,
    dirs_variable: &str,
    dirs_fallback: &str,
) -> Vec<PathBuf> {
    let home = std::env::var_os(home_variable)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(home_fallback)));
    let dirs = std::env::var(dirs_variable)
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| dirs_fallback.to_owned());
    home.into_iter()
        .chain(
            dirs.split(':')
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
        )
        .collect()
}
