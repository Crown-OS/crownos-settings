//! power-profiles-daemon, over D-Bus: the profile the machine actually runs
//! on.
//!
//! The house shape (see [`crate::net`]), cut down to what the Battery &
//! Power page needs: one command, [`PowerCommand::SetProfile`], and one
//! event, the snapshot the daemon's properties read as. The daemon pushes
//! `PropertiesChanged`, so the choice the page shows is never stale and a
//! switch made elsewhere — crownbar, `powerprofilesctl` — shows up at once,
//! which is what keeps this page and the bar in agreement.

mod daemon;

use crownui::prelude::{Cx, Signal};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::util::worker::{MessageProxy, spawn_worker};

/// The three profiles power-profiles-daemon defines.
///
/// A machine advertises a subset — a desktop with no `platform_profile`
/// driver has no `power-saver` — so a switch the daemon refuses snaps the
/// page's choice back through the next snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Saver,
    Balanced,
    Performance,
}

impl Profile {
    pub fn id(self) -> &'static str {
        match self {
            Self::Saver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "power-saver" => Some(Self::Saver),
            "balanced" => Some(Self::Balanced),
            "performance" => Some(Self::Performance),
            _ => None,
        }
    }
}

/// Everything the Battery & Power page can ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerCommand {
    SetProfile(Profile),
}

/// What the daemon offers, and what it is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PowerProfiles {
    pub supported: Vec<Profile>,
    pub active: Option<Profile>,
    /// The daemon's `PerformanceDegraded`, when non-empty: thermally or
    /// lap-limited, so High Power currently cannot be what it says.
    pub degraded: Option<String>,
}

/// Where talking to the daemon stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PowerService {
    /// No answer yet.
    #[default]
    Checking,
    Ready,
    /// The daemon answered but refused the last switch; the message says
    /// why. The next snapshot it reports clears this.
    Refused(String),
    /// Nothing answers either of the daemon's bus names.
    Unavailable(String),
}

/// The power half of the app's [`Store`](crate::state::Store).
#[derive(Debug, Default)]
pub struct PowerState {
    sender: Option<UnboundedSender<PowerCommand>>,
    pub service: PowerService,
    pub profiles: PowerProfiles,
}

impl PowerState {
    /// Ask the daemon to switch profiles. Silent without a worker, as in
    /// tests; a refusal snaps the choice back through the next snapshot.
    pub fn set_profile(&self, profile: Profile) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(PowerCommand::SetProfile(profile));
        }
    }
}

/// Everything the worker can tell the UI.
enum PowerEvent {
    Snapshot(PowerProfiles),
    Refused(String),
    Unavailable(String),
}

/// Starts the power backend for as long as the calling component lives.
pub fn power_worker(cx: &mut Cx, power: Signal<PowerState>) {
    let sender = spawn_worker(cx, run, move |cx, event| {
        power.update(cx, |state| match event {
            PowerEvent::Snapshot(profiles) => {
                state.profiles = profiles;
                state.service = PowerService::Ready;
            }
            PowerEvent::Refused(reason) => state.service = PowerService::Refused(reason),
            PowerEvent::Unavailable(reason) => state.service = PowerService::Unavailable(reason),
        });
    });
    power.update(cx, |state| state.sender = Some(sender));
}

async fn run(proxy: MessageProxy<PowerEvent>, mut commands: UnboundedReceiver<PowerCommand>) {
    use futures_util::StreamExt;

    let bus = match zbus::Connection::system().await {
        Ok(bus) => bus,
        Err(error) => {
            let _ = proxy.message(PowerEvent::Unavailable(format!(
                "the system bus is not available: {error}"
            )));
            return;
        }
    };
    let profiles = match daemon::connect(&bus).await {
        Ok(profiles) => profiles,
        Err(error) => {
            let _ = proxy.message(PowerEvent::Unavailable(format!(
                "power-profiles-daemon is not available: {error}"
            )));
            return;
        }
    };
    let mut changes = std::pin::pin!(daemon::changes(&profiles).await);
    publish(&proxy, &profiles).await;
    loop {
        tokio::select! {
            command = commands.recv() => {
                let Some(PowerCommand::SetProfile(profile)) = command else { return };
                if let Err(error) = profiles.set_active_profile(profile.id()).await {
                    let _ = proxy.message(PowerEvent::Refused(error.to_string()));
                }
                // A granted switch may not move the property — the hardware
                // can veto performance — so the truth is re-read either way.
                publish(&proxy, &profiles).await;
            }
            change = changes.next() => {
                if change.is_none() {
                    return;
                }
                publish(&proxy, &profiles).await;
            }
        }
    }
}

async fn publish(proxy: &MessageProxy<PowerEvent>, profiles: &daemon::PowerProfilesProxy<'_>) {
    match daemon::read(profiles).await {
        Ok(snapshot) => {
            let _ = proxy.message(PowerEvent::Snapshot(snapshot));
        }
        Err(error) => {
            let _ = proxy.message(PowerEvent::Unavailable(error.to_string()));
        }
    }
}
