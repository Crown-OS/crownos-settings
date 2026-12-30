//! Windows apps support: whether Wine is wanted, and whether it has arrived.
//!
//! The switch only asks. `crownos-windows-apps.service` installs Wine as soon
//! as the machine is online and tries again each minute until it can, so the
//! page reads the outcome from the filesystem rather than following the
//! install.

use std::fs;
use std::path::Path;

use crate::util::pkexec::run_as_admin;

/// Present while the service is enabled, which is what "on" means.
const ENABLED_LINK: &str =
    "/etc/systemd/system/multi-user.target.wants/crownos-windows-apps.service";
const WINE: &str = "/usr/bin/wine";
/// Run through `pkexec`; its polkit action is `org.crownos.windows-apps.manage`.
const HELPER: &str = "/usr/bin/crownos-windows-apps";
/// What pacman wrote to stderr in the last failed install. The helper removes
/// it when an install succeeds and when the support is turned on or off.
const INSTALL_FAILURE: &str = "/run/crownos-windows-apps/failure";

/// The words in pacman's errors that tell that no mirror could be reached.
const UNREACHABLE_MIRROR: [&str; 5] = [
    "Could not resolve host",
    "Failed to connect",
    "Connection timed out",
    "Operation too slow",
    "failed retrieving file",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsApps {
    Off,
    Installing,
    /// The last install failed; the service tries again in a minute.
    Retrying(InstallFailure),
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallFailure {
    /// No package mirror could be reached.
    Offline,
    /// pacman reached a mirror but could not install the packages.
    Packages,
}

impl InstallFailure {
    fn from_pacman_errors(errors: &str) -> Self {
        if UNREACHABLE_MIRROR
            .iter()
            .any(|words| errors.contains(words))
        {
            Self::Offline
        } else {
            Self::Packages
        }
    }
}

impl WindowsApps {
    pub fn current() -> Self {
        let failure = fs::read_to_string(INSTALL_FAILURE).ok();
        Self::from_disk(
            Path::new(ENABLED_LINK).exists(),
            Path::new(WINE).exists(),
            failure.as_deref(),
        )
    }

    fn from_disk(enabled: bool, wine_installed: bool, install_failure: Option<&str>) -> Self {
        match (enabled, wine_installed, install_failure) {
            (false, _, _) => Self::Off,
            (true, true, _) => Self::Ready,
            (true, false, None) => Self::Installing,
            (true, false, Some(errors)) => {
                Self::Retrying(InstallFailure::from_pacman_errors(errors))
            }
        }
    }

    pub fn is_on(self) -> bool {
        self != Self::Off
    }
}

pub fn helper_installed() -> bool {
    Path::new(HELPER).is_file()
}

/// Asks for Windows apps support on or off, and returns where that left it:
/// unchanged when the user dismisses the password prompt.
pub async fn request(on: bool) -> WindowsApps {
    if !helper_installed() {
        return WindowsApps::current();
    }
    let action = if on { "on" } else { "off" };
    let _ = tokio::task::spawn_blocking(move || run_as_admin(HELPER, &[action])).await;
    WindowsApps::current()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFLINE: &str = "error: failed retrieving file 'core.db' from mirror : \
        Could not resolve host: mirror\nerror: failed to synchronize all databases";
    const CONFLICT: &str = "error: failed to commit transaction (conflicting files)";

    #[test]
    fn a_failed_install_reads_as_retrying_with_its_cause() {
        assert_eq!(
            WindowsApps::from_disk(true, false, Some(OFFLINE)),
            WindowsApps::Retrying(InstallFailure::Offline)
        );
        assert_eq!(
            WindowsApps::from_disk(true, false, Some(CONFLICT)),
            WindowsApps::Retrying(InstallFailure::Packages)
        );
    }

    #[test]
    fn off_and_ready_do_not_depend_on_an_old_failure() {
        assert_eq!(
            WindowsApps::from_disk(false, false, Some(OFFLINE)),
            WindowsApps::Off
        );
        assert_eq!(
            WindowsApps::from_disk(true, true, Some(OFFLINE)),
            WindowsApps::Ready
        );
        assert_eq!(
            WindowsApps::from_disk(true, false, None),
            WindowsApps::Installing
        );
    }
}
