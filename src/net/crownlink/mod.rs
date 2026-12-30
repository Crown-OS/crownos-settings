//! The cross-device backend: the crownlink daemon, which pairs, links and
//! syncs this computer with phones, tablets and other computers.
//!
//! The house shape (see [`crate::net`]): [`CrossDeviceCommand`] for everything
//! the Cross-device page can ask, [`CrossDeviceEvent`] for everything the daemon
//! can say, and [`CrossDeviceState`] in the [`Store`](crate::state::Store).
//!
//! The daemon's schema types are re-exported rather than mirrored: they are
//! plain data declared by the daemon itself, so a copy here could only drift.
//! Nothing else of `crownos_ipc` escapes this module.

mod daemon;
mod state;
mod worker;

pub use crownlink_linux::ipc::proto::{
    Battery, DeviceClass, DeviceId, DeviceInfo, Edge, Feature, FeatureSet, LinkKind,
};
#[allow(unused_imports)]
pub use state::PairingPrompt;
pub use state::{CrossDeviceState, Device, Link, PairingInvite, PairingOutcome, PairingSession};

use crownlink_linux::client::LinkId;
use crownlink_linux::ipc::proto;
use crownui::prelude::{Cx, Signal};

use crate::util::worker::spawn_worker;

/// Everything the Cross-device page can ask of the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossDeviceCommand {
    /// Open a pairing window and fetch its QR invitation.
    BeginPairing,
    /// Close the pairing window and void its invitation.
    CancelPairing,
    /// Answer a nearby device's request once the codes were compared.
    ConfirmPairing {
        id: DeviceId,
        accept: bool,
    },
    /// Unpair a device and delete its keys.
    Forget(DeviceId),
    SetFeature {
        id: DeviceId,
        feature: Feature,
        enabled: bool,
    },
    SetHotspot {
        link: LinkId,
        enabled: bool,
    },
    /// Read the hotspot, which no listing carries.
    ReadHotspot(LinkId),
    /// Read the device list, because an event of it was lost.
    ReadDevices,
    SetUnicursorEdge {
        id: DeviceId,
        edge: Edge,
    },
}

/// Everything the worker can tell the page.
#[derive(Debug)]
pub enum CrossDeviceEvent {
    /// Connected and subscribed; the device list follows.
    Online,
    /// The device list, read again in case events were lost.
    Reread(Vec<DeviceInfo>),
    /// The daemon cannot be reached. Retries are already scheduled.
    Offline,
    /// A pushed daemon event, or a reply shaped like one.
    Daemon(proto::Event),
    /// The authoritative feature set of one device, after a toggle.
    Features {
        id: DeviceId,
        allowed: FeatureSet,
    },
    /// Whether a device's hotspot is on, as it last said.
    Hotspot {
        link: LinkId,
        enabled: Option<bool>,
    },
    PairingInvite(PairingInvite),
    /// The wall clock, once a second while an invitation is counting down.
    Tick {
        now_unix_ms: u64,
    },
    /// An operation failed. Already human-readable; shown as-is.
    Error(String),
}

/// Starts the cross-device backend for as long as the calling component
/// lives — the window.
pub fn crownlink_worker(cx: &mut Cx, cross_device: Signal<CrossDeviceState>) {
    let sender = spawn_worker(cx, worker::run, move |cx, event| {
        cross_device.update(cx, |state| state.apply(event));
    });
    cross_device.update(cx, |state| state.attach(sender));
}
