//! The sound devices of this machine, as PipeWire reports them.
//!
//! The mixer itself is `crownos-audio`, which crownbar uses too, so the Sound
//! page and the bar always show the same level. It publishes its state on a
//! `watch` and connects again when the server restarts; this module mirrors
//! that state into a signal.
//!
//! Every change names its device by PipeWire `node.name`. A control made for
//! one device thus never changes the one that takes over when it is unplugged.
//!
//! Level and mute changes appear as soon as the mixer accepts them. The next state that the
//! mixer publishes replaces it, whether the change took effect or not.
//!
//! Nothing here reads or writes `sound.ron`. Its fields stay in the schema for
//! the files that hold them, but a level stored there is not what the machine
//! plays at, and applying it would change the volume without a request.

use std::cmp::Reverse;

use crownos_audio::{
    AudioCommand, AudioState, Availability, CommandFailure, CommandSender, Device, MixerOptions,
    SendError, start,
};
use crownui::prelude::{Cx, Signal};

use crate::util::follow_watch::follow_watch;

const PERCENT: f32 = 100.0;

/// Which half of the mixer a control belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Output,
    Input,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundDevice {
    /// The PipeWire `node.name`.
    pub node_name: String,
    pub description: String,
}

/// The devices of one side, and the volume of the one in use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundSide {
    /// By priority, then by description: a choice does not move the rows.
    pub devices: Vec<SoundDevice>,
    /// The default device's place in `devices`.
    pub selected: Option<usize>,
    /// Whole percents. A level above 100 is boosted.
    pub percent: f32,
    pub muted: bool,
}

/// What keeps the mixer from doing what the user asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixerProblem {
    /// There is no PipeWire server. The mixer tries again on its own.
    NoServer,
    /// The device was unplugged before the last change reached it.
    DeviceGone,
    /// Nothing resolves the default devices.
    NoSessionManager,
    /// The server refused the last change, or did not act on it.
    Refused,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MixerSnapshot {
    /// A problem with a change stays until the next change.
    pub problem: Option<MixerProblem>,
    pub output: SoundSide,
    pub input: SoundSide,
}

/// The sound half of the app's [`Store`](crate::state::Store).
#[derive(Debug, Default)]
pub struct MixerState {
    commands: Option<CommandSender>,
    pub snapshot: MixerSnapshot,
}

impl MixerState {
    /// A mixer whose commands go to `commands`, for tests that read them.
    #[cfg(test)]
    pub fn sending_to(commands: CommandSender) -> Self {
        Self {
            commands: Some(commands),
            ..Self::default()
        }
    }

    pub fn side(&self, side: Side) -> &SoundSide {
        match side {
            Side::Output => &self.snapshot.output,
            Side::Input => &self.snapshot.input,
        }
    }

    /// Sets the level of `node_name`, as long as it is still in use.
    pub fn set_percent(&mut self, side: Side, node_name: &str, percent: f32) {
        if self.is_in_use(side, node_name) {
            let command = AudioCommand::SetDeviceVolume {
                name: node_name.to_owned(),
                level: percent / PERCENT,
            };
            self.change(side, command, |sound| sound.percent = percent);
        }
    }

    pub fn set_muted(&mut self, side: Side, node_name: &str, muted: bool) {
        if self.is_in_use(side, node_name) {
            let command = AudioCommand::SetDeviceMuted {
                name: node_name.to_owned(),
                muted,
            };
            self.change(side, command, |sound| sound.muted = muted);
        }
    }

    /// Makes `node_name` the default device, as long as it is still there.
    pub fn choose(&mut self, side: Side, node_name: &str) {
        let place = self.side(side).place_of(node_name);
        if place.is_some() {
            let command = match side {
                Side::Output => AudioCommand::SetDefaultOutput(node_name.to_owned()),
                Side::Input => AudioCommand::SetDefaultInput(node_name.to_owned()),
            };
            // Wait for PipeWire to supply the new default and its level together.
            self.change(side, command, |_| {});
        }
    }

    fn is_in_use(&self, side: Side, node_name: &str) -> bool {
        self.side(side)
            .in_use()
            .is_some_and(|device| device.node_name == node_name)
    }

    /// Shows the change that `show` makes only if the mixer took the command.
    fn change(&mut self, side: Side, command: AudioCommand, show: impl FnOnce(&mut SoundSide)) {
        let Some(commands) = &self.commands else {
            return;
        };
        match commands.send(command) {
            Ok(()) => show(match side {
                Side::Output => &mut self.snapshot.output,
                Side::Input => &mut self.snapshot.input,
            }),
            Err(SendError::Stopped) => self.snapshot.problem = Some(MixerProblem::NoServer),
            Err(SendError::Full) => self.snapshot.problem = Some(MixerProblem::Refused),
        }
    }
}

impl SoundSide {
    fn new(devices: &[Device]) -> Self {
        let mut sorted: Vec<&Device> = devices.iter().collect();
        sorted.sort_by(|left, right| {
            (Reverse(left.priority), &left.description, &left.name).cmp(&(
                Reverse(right.priority),
                &right.description,
                &right.name,
            ))
        });
        let selected = sorted.iter().position(|device| device.default);
        let volume = selected
            .map(|index| sorted[index].volume)
            .unwrap_or_default();
        Self {
            devices: sorted
                .into_iter()
                .map(|device| SoundDevice {
                    node_name: device.name.clone(),
                    description: device.description.clone(),
                })
                .collect(),
            selected,
            percent: (volume.level * PERCENT).round(),
            muted: volume.muted,
        }
    }

    /// The default device, which the volume and the mute belong to.
    pub fn in_use(&self) -> Option<&SoundDevice> {
        self.devices.get(self.selected?)
    }

    fn place_of(&self, node_name: &str) -> Option<usize> {
        self.devices
            .iter()
            .position(|device| device.node_name == node_name)
    }
}

impl MixerProblem {
    fn in_state(state: &AudioState) -> Option<Self> {
        if let Availability::Unavailable(_) = state.availability {
            return Some(Self::NoServer);
        }
        state.failure.as_ref().map(|failure| match failure {
            CommandFailure::TargetGone => Self::DeviceGone,
            CommandFailure::NoSessionManager => Self::NoSessionManager,
            CommandFailure::Refused(_) | CommandFailure::NotConfirmed => Self::Refused,
        })
    }
}

impl From<&AudioState> for MixerSnapshot {
    fn from(state: &AudioState) -> Self {
        Self {
            problem: MixerProblem::in_state(state),
            output: SoundSide::new(&state.outputs),
            input: SoundSide::new(&state.inputs),
        }
    }
}

/// Starts the mixer and keeps `mixer` in step with it for as long as the
/// calling component lives.
pub fn follow_mixer(cx: &mut Cx, mixer: Signal<MixerState>) {
    let backend = start(MixerOptions::default());
    mixer.update(cx, |state| state.commands = Some(backend.commands));
    follow_watch(
        cx,
        backend.state,
        |state| MixerSnapshot::from(&**state),
        move |cx, snapshot| show(cx, mixer, snapshot),
    );
}

/// Compares with what is on show, not with the last snapshot: a change that
/// had no effect goes back although the mixer's own state never moved.
pub fn show(cx: &mut Cx, mixer: Signal<MixerState>, snapshot: MixerSnapshot) {
    if mixer.with_untracked(cx, |state| state.snapshot != snapshot) {
        mixer.update(cx, |state| state.snapshot = snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crownos_audio::{DeviceKind, Volume};

    fn device(id: u64, name: &str, priority: i32, default: bool) -> Device {
        Device {
            id,
            name: name.to_owned(),
            description: format!("The {name}"),
            kind: DeviceKind::Speakers,
            volume: Volume {
                level: 0.424,
                muted: false,
            },
            default,
            card: None,
            card_port: None,
            priority,
            bluetooth_address: None,
        }
    }

    fn names(sound: &SoundSide) -> Vec<&str> {
        sound
            .devices
            .iter()
            .map(|device| device.node_name.as_str())
            .collect()
    }

    #[test]
    fn a_new_default_moves_the_selection_and_not_the_rows() {
        let before = SoundSide::new(&[
            device(1, "speakers", 20, true),
            device(2, "hdmi", 10, false),
        ]);
        let after = SoundSide::new(&[
            device(2, "hdmi", 10, true),
            device(1, "speakers", 20, false),
        ]);
        assert_eq!(names(&before), ["speakers", "hdmi"]);
        assert_eq!(names(&before), names(&after));
        assert_eq!((before.selected, after.selected), (Some(0), Some(1)));
        assert_eq!(before.percent, 42.0, "whole percents");
    }

    #[test]
    fn choosing_a_device_waits_for_its_level() {
        let (sender, _commands) = crownos_audio::command_channel();
        let mut mixer = MixerState::sending_to(sender);
        mixer.snapshot.output = SoundSide::new(&[
            device(1, "speakers", 20, true),
            device(2, "hdmi", 10, false),
        ]);
        let before = mixer.snapshot.clone();
        mixer.choose(Side::Output, "hdmi");
        assert_eq!(mixer.snapshot, before);
    }

    #[test]
    fn a_change_that_cannot_be_sent_is_not_on_show() {
        let mut mixer = MixerState::default();
        mixer.snapshot.output = SoundSide::new(&[
            device(1, "speakers", 20, true),
            device(2, "hdmi", 10, false),
        ]);
        let before = mixer.snapshot.clone();
        mixer.set_percent(Side::Output, "speakers", 60.0);
        mixer.set_muted(Side::Output, "speakers", true);
        mixer.choose(Side::Output, "hdmi");
        assert_eq!(mixer.snapshot, before);
    }

    #[test]
    fn a_lost_server_hides_an_older_failure() {
        let mut state = AudioState::default();
        assert_eq!(MixerProblem::in_state(&state), None, "still connecting");
        state.failure = Some(CommandFailure::TargetGone);
        assert_eq!(
            MixerProblem::in_state(&state),
            Some(MixerProblem::DeviceGone)
        );
        state.availability = Availability::Unavailable("gone".into());
        assert_eq!(MixerProblem::in_state(&state), Some(MixerProblem::NoServer));
    }
}
