//! Gaming packages: whether they are wanted, and whether they have arrived.
//!
//! The switch only asks. `crownos-gaming.service` installs the packages as
//! soon as the machine is online and retries until it is, so the page reads
//! the outcome from the filesystem rather than following the install.

use std::path::Path;

use crate::util::pkexec::{AdminAction, run_as_admin};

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

/// False on a system without the platform's gaming helper: then the packages
/// switch has nothing to run, so the page leaves it out.
pub fn helper_installed() -> bool {
    Path::new(HELPER).exists()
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

/// What the switch asks the helper for. Named, per CONTRIBUTING, instead of
/// a bool flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageAction {
    Enable,
    Disable,
}

impl PackageAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enable => "on",
            Self::Disable => "off",
        }
    }
}

/// Asks for the gaming packages on or off, and returns where that left them
/// and whether the helper ran: a dismissed password prompt is `Declined`, a
/// failed helper is the error the page shows. The filesystem probes stay
/// inside the blocking task, off the async executor.
pub async fn request(action: PackageAction) -> Result<(Gaming, AdminAction), String> {
    tokio::task::spawn_blocking(move || {
        let outcome =
            run_as_admin(HELPER, &[action.as_str()]).map_err(|error| error.to_string())?;
        Ok((Gaming::current(), outcome))
    })
    .await
    .map_err(|join| format!("the gaming helper could not finish: {join}"))?
}
