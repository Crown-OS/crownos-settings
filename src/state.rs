//! The two kinds of state a page can see, joined into one.
//!
//! * [`Settings`] — declared, persisted, authoritative because the user said
//!   so. Kept private here and reached only through the delegating
//!   [`get`](Store::get) / [`set`](Store::set) / [`section`](Store::section)
//!   methods, so that "mutate without persisting" stays unspeakable.
//! * The backends' states — observed, transient, authoritative because the
//!   hardware (or a daemon) said so. Public signals, because there is nothing
//!   to protect: a page reads the snapshot and pushes commands at it, and
//!   nothing needs saving.
//!
//! Every field is a `Copy` handle into the reactive runtime, so a [`Store`] is
//! passed around by value and a binding that reads one fact re-runs when that
//! fact changes, and only then.
//!
//! ## Who owns the seam
//!
//! When the two halves disagree, the fact wins and the preference is corrected:
//! [`mirror_wifi`](Store::mirror_wifi) writes NetworkManager's radio state and
//! current SSID back into `wifi.ron` every time a snapshot arrives. That is how
//! the CrownOS bar and every other app watching that file learn what the
//! network is doing, without each of them opening its own D-Bus connection.
//! It is cheap because [`Settings::set`] drops writes that change nothing.

use crownos_config::Key;
use crownos_config::schema::{Compositor, appearance, wifi};
use crownui::prelude::{Cx, Runtime, Signal};

use crate::config::{Section, Settings};
use crate::net::android::{AndroidState, android_worker};
use crate::net::audio::{Microphones, follow_microphones};
use crate::net::crownlink::{CrossDeviceState, crownlink_worker};
use crate::net::inference::{InferenceState, inference_worker};
use crate::net::mixer::{MixerState, follow_mixer};
use crate::net::outputs::{Monitor, OutputState, output_worker};
use crate::net::plugins::{PluginsState, plugins_worker};
use crate::net::power::{PowerState, power_worker};
use crate::net::updates::{UpdatesState, updates_worker};
use crate::net::voice::{VoiceState, voice_worker};
use crate::net::wallpaper::{WallpaperEvent, WallpaperState, wallpaper_worker};
use crate::net::wifi::{WifiEvent, WifiSnapshot, WifiState, wifi_worker};

/// Everything a page is allowed to see: the settings on disk, and the system
/// as it actually is. Navigation and window chrome are deliberately not in
/// here.
#[derive(Debug, Clone, Copy)]
pub struct Store {
    /// Private: every write has to go through something that persists it.
    config: Settings,
    pub wifi: Signal<WifiState>,
    /// The crownpaper daemon and the thumbnails the Appearance page draws.
    pub wallpaper: Signal<WallpaperState>,
    /// The monitors the compositor is driving, and the edits not yet applied
    /// to them. The compositor persists the arrangement, so nothing here is
    /// written to a RON file.
    pub outputs: Signal<OutputState>,
    /// The devices crownlink pairs with, and the pairing flow in progress.
    pub cross_device: Signal<CrossDeviceState>,
    /// The themes and plugins crownplugind runs, and their settings.
    pub plugins: Signal<PluginsState>,
    /// power-profiles-daemon: the profile the machine actually runs on.
    pub power: Signal<PowerState>,
    /// The microphones in the PipeWire graph, followed as they come and go;
    /// see [`crate::net::audio`] for why that needs no worker.
    pub microphones: Signal<Microphones>,
    /// The PipeWire outputs and inputs, their volumes and the defaults.
    pub mixer: Signal<MixerState>,
    /// crown-voiced, as far as the Voice page's status row is concerned.
    pub voice: Signal<VoiceState>,
    /// crownos-inferenced: the models the Local AI page offers and the ones it runs.
    pub inference: Signal<InferenceState>,
    /// crownos-updated: the next release and the update step in progress.
    pub updates: Signal<UpdatesState>,
    /// crown-androidd and the Android setup, for the Android apps page.
    pub android: Signal<AndroidState>,
}

impl Store {
    /// Load the settings off disk and start with an empty view of the system:
    /// no worker has run yet, so every page starts in its "looking…" state.
    pub fn load(runtime: &mut Runtime) -> Self {
        let config = Settings::load(runtime);
        Self::with(runtime, config)
    }

    /// A store of nothing but defaults, for tests that must not touch the
    /// filesystem — or NetworkManager, or PipeWire.
    #[cfg(test)]
    pub fn defaults(runtime: &mut Runtime) -> Self {
        let config = Settings::defaults(runtime);
        Self::with(runtime, config)
    }

    fn with(runtime: &mut Runtime, config: Settings) -> Self {
        Self {
            config,
            wifi: runtime.signal(WifiState::default()),
            wallpaper: runtime.signal(WallpaperState::default()),
            outputs: runtime.signal(OutputState::default()),
            cross_device: runtime.signal(CrossDeviceState::default()),
            plugins: runtime.signal(PluginsState::default()),
            power: runtime.signal(PowerState::default()),
            microphones: runtime.signal(Microphones::default()),
            mixer: runtime.signal(MixerState::default()),
            voice: runtime.signal(VoiceState::default()),
            inference: runtime.signal(InferenceState::default()),
            updates: runtime.signal(UpdatesState::default()),
            android: runtime.signal(AndroidState::default()),
        }
    }

    /// Start following the config files and every backend, for as long as the
    /// calling component lives.
    pub fn start(self, cx: &mut Cx) {
        self.config.watch(cx);
        follow_microphones(cx, self.microphones);
        follow_mixer(cx, self.mixer);
        wifi_worker(cx, self.wifi, move |cx, event| self.mirror_wifi(cx, event));
        wallpaper_worker(cx, self.wallpaper, move |cx, event| {
            self.mirror_wallpaper(cx, event);
        });
        output_worker(cx, self.outputs);
        crownlink_worker(cx, self.cross_device);
        plugins_worker(cx, self.plugins);
        power_worker(cx, self.power);
        voice_worker(cx, self.voice);
        inference_worker(cx, self.inference);
        updates_worker(cx, self.updates);
        android_worker(cx, self.android);
    }

    // --- MARK: Config delegation ---

    /// Reads one section. See [`Settings::section`].
    pub fn section<S: Section, R>(self, runtime: &mut Runtime, read: impl FnOnce(&S) -> R) -> R {
        self.config.section(runtime, read)
    }

    /// The current value of one key. See [`Settings::get`].
    pub fn get<K: Key>(self, runtime: &mut Runtime, key: K) -> K::Value
    where
        K::Section: Section,
    {
        self.config.get(runtime, key)
    }

    /// Edit a section and persist it. See [`Settings::update`].
    pub fn update<S: Section>(self, runtime: &mut Runtime, edit: impl FnOnce(&mut S)) {
        self.config.update(runtime, edit);
    }

    /// Reads a whole section, tracked. See [`Settings::with_section`].
    pub fn with_section<S: Section, R>(
        self,
        runtime: &mut Runtime,
        read: impl FnOnce(&S) -> R,
    ) -> R {
        self.config.with_section(runtime, read)
    }

    /// Sets a section without writing it, for tests that show a state.
    #[cfg(test)]
    pub fn seed<S: Section>(self, runtime: &mut Runtime, value: S) {
        self.config.seed(runtime, value);
    }

    /// Write one key and persist its section. See [`Settings::set`].
    pub fn set<K: Key>(self, runtime: &mut Runtime, key: K, value: K::Value)
    where
        K::Section: Section,
    {
        self.config.set(runtime, key, value);
    }

    /// Reads the primary monitor: the one `compositor.ron` names, else the
    /// one the compositor reports, else the top-left one.
    pub fn with_primary_monitor<R>(
        self,
        runtime: &mut Runtime,
        read: impl FnOnce(Option<&Monitor>) -> R,
    ) -> R {
        let configured = self.section(runtime, |compositor: &Compositor| {
            compositor.primary_output.clone()
        });
        self.outputs.with(runtime, |outputs| {
            read(outputs.primary(configured.as_deref()))
        })
    }

    // --- MARK: The seam ---

    /// Copy what NetworkManager just said into `wifi.ron`.
    ///
    /// Note the direction. Every *other* control in this app writes the config
    /// and expects the system to follow. Here the system leads and the config
    /// follows, because the radio can be turned off by a laptop's function key,
    /// by `nmcli`, or by another app, and none of those go through us.
    pub fn mirror_wifi(self, runtime: &mut Runtime, event: &WifiEvent) {
        let WifiEvent::Snapshot(snapshot) = event else {
            return;
        };
        let (enabled, network) = mirrored_wifi(snapshot);
        self.config.set(runtime, wifi::Enabled, enabled);
        self.config.set(runtime, wifi::Network, network);
    }

    /// Copy what crownpaper just said into `appearance.ron` — the same seam as
    /// [`mirror_wifi`](Self::mirror_wifi), for the same reason: the wallpaper
    /// can be changed by `crownpaper set` in a terminal, and none of those go
    /// through us.
    pub fn mirror_wallpaper(self, runtime: &mut Runtime, event: &WallpaperEvent) {
        let WallpaperEvent::Current(path) = event else {
            return;
        };
        self.config
            .set(runtime, appearance::Wallpaper, path.clone());
    }
}

/// What `wifi.ron`'s two fields should say, given a snapshot.
///
/// Split out from [`Store::mirror_wifi`] so the rule can be asserted without
/// writing a real file.
fn mirrored_wifi(snapshot: &WifiSnapshot) -> (bool, Option<String>) {
    let network = snapshot
        .connection
        .as_ref()
        .map(|current| current.ssid.clone());
    (snapshot.radio_enabled, network)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::wifi::{ActiveWifi, LinkState};
    use crownos_config::schema::{Appearance, Wifi};

    fn joined(ssid: &str) -> WifiSnapshot {
        WifiSnapshot {
            radio_enabled: true,
            present: true,
            connection: Some(ActiveWifi {
                ssid: ssid.to_owned(),
                state: LinkState::Connected,
                strength: Some(64),
                ip4_address: Some("192.168.1.20/24".to_owned()),
                weak_security: false,
            }),
            ..WifiSnapshot::default()
        }
    }

    #[test]
    fn a_snapshot_dictates_both_config_fields() {
        assert_eq!(
            mirrored_wifi(&joined("Workshop")),
            (true, Some("Workshop".to_owned()))
        );
        assert_eq!(
            mirrored_wifi(&WifiSnapshot::default()),
            (false, None),
            "radio off means no network, and the mirror must say both"
        );
        assert_eq!(
            mirrored_wifi(&WifiSnapshot {
                radio_enabled: true,
                present: true,
                ..WifiSnapshot::default()
            }),
            (true, None),
            "radio on but unjoined clears the stored SSID"
        );
    }

    #[test]
    fn only_snapshots_are_mirrored() {
        let mut runtime = Runtime::new();
        let store = Store::defaults(&mut runtime);

        store.mirror_wifi(&mut runtime, &WifiEvent::Connecting("Attic".to_owned()));
        store.mirror_wifi(&mut runtime, &WifiEvent::Error("nope".to_owned()));
        store.mirror_wifi(&mut runtime, &WifiEvent::Unavailable("gone".to_owned()));

        assert_eq!(
            store.section(&mut runtime, Wifi::clone),
            Wifi::default(),
            "a transient event is this window's business alone"
        );
    }

    #[test]
    fn only_the_daemons_current_wallpaper_is_mirrored() {
        let mut runtime = Runtime::new();
        let store = Store::defaults(&mut runtime);

        store.mirror_wallpaper(&mut runtime, &WallpaperEvent::Online);
        store.mirror_wallpaper(&mut runtime, &WallpaperEvent::Offline);
        store.mirror_wallpaper(&mut runtime, &WallpaperEvent::Error("nope".to_owned()));
        store.mirror_wallpaper(
            &mut runtime,
            &WallpaperEvent::Found(vec!["/w/dunes.png".to_owned()]),
        );

        assert_eq!(
            store.section(&mut runtime, Appearance::clone),
            Appearance::default(),
            "a transient event is this window's business alone"
        );
    }

    #[test]
    fn the_delegated_reads_see_the_same_settings() {
        let mut runtime = Runtime::new();
        let store = Store::defaults(&mut runtime);
        let section = store.section(&mut runtime, Wifi::clone);

        assert_eq!(store.get(&mut runtime, wifi::Enabled), section.enabled);
        assert_eq!(store.get(&mut runtime, wifi::Network), section.network);
    }
}
