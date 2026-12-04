//! Gaming packages: whether they are wanted, and whether they have arrived.
//!
//! The switch only asks. `crownos-gaming.service` installs the packages as
//! soon as the machine is online and retries until it is, so the page reads
//! the outcome from the filesystem rather than following the install.

use std::path::Path;

use crate::util::pkexec::run_as_admin;

/// Present while the service is enabled, which is what "on" means.
const ENABLED_LINK: &str = "/etc/systemd/system/multi-user.target.wants/crownos-gaming.service";
const STEAM: &str = "/usr/bin/steam";
/// Run through `pkexec`; its polkit action is `org.crownos.gaming.manage`.
const HELPER: &str = "/usr/bin/crownos-gaming";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gaming {
    Off,
    Installing,
    Ready,
}

impl Gaming {
    pub fn current() -> Self {
        match (Path::new(ENABLED_LINK).exists(), Path::new(STEAM).exists()) {
            (false, _) => Self::Off,
            (true, false) => Self::Installing,
            (true, true) => Self::Ready,
        }
    }

    pub fn is_on(self) -> bool {
        self != Self::Off
    }
}

/// Asks for the gaming packages on or off, and returns where that left it:
/// unchanged when the user dismisses the password prompt.
pub async fn request(on: bool) -> Gaming {
    let action = if on { "on" } else { "off" };
    let _ = tokio::task::spawn_blocking(move || run_as_admin(HELPER, &[action])).await;
    Gaming::current()
}
