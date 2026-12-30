//! The Sound page.
//!
//! Everything on it is the live mixer (see [`crate::net::mixer`]): the levels,
//! the mutes and the default devices that crownbar and the volume keys change
//! too. The page stores nothing.

use crownui::kit::{
    SelectKind, SelectOptions, SliderKind, StatusOptions, ToggleKind, Tone, icons, select, status,
    toggle,
};
use crownui::prelude::{AnyView, Cx, Element, Runtime, Semantic, View, bind, keyed};

use crate::controls::stepped_slider;
use crate::layout::{
    glyph, optional, setting_row, setting_row_content, setting_row_desc, setting_row_icon,
    settings_card, settings_card_titled, settings_divider,
};
use crate::net::mixer::{MixerProblem, Side, SoundDevice, SoundSide};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::bridge;

const FULL_PERCENT: f32 = 100.0;

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Sound",
    slug: "sound",
    icon: icons::VOLUME_2,
    keywords: &["volume", "mute", "speakers", "headphones", "microphone"],
    build,
};

/// What the controls of one side are called, on the page and for assistive
/// technology.
struct Wording {
    volume: &'static str,
    mute: &'static str,
    mute_description: &'static str,
    device: &'static str,
    no_device: &'static str,
}

static OUTPUT: Wording = Wording {
    volume: "Output volume",
    mute: "Mute output",
    mute_description: "Silence the selected output and keep its volume level",
    device: "Output device",
    no_device: "No output device",
};

static INPUT: Wording = Wording {
    volume: "Input volume",
    mute: "Mute input",
    mute_description: "Silence the selected input and keep its volume level",
    device: "Input device",
    no_device: "No input device",
};

fn build(_cx: &mut Cx, store: Store) -> AnyView {
    page(
        &PAGE,
        (
            optional(
                move |runtime| store.mixer.with(runtime, |mixer| mixer.snapshot.problem),
                |_, problem| {
                    settings_card((setting_row_content(
                        status(explanation(problem)).tone(Tone::Warning),
                    ),))
                },
            ),
            side_card(store, Side::Output, "Output", icons::VOLUME_2, &OUTPUT),
            side_card(store, Side::Input, "Input", icons::MIC, &INPUT),
        ),
    )
}

fn side_card(
    store: Store,
    side: Side,
    title: &'static str,
    icon: &'static str,
    wording: &'static Wording,
) -> impl View {
    settings_card_titled(
        title,
        (
            keyed(in_use(store, side), move |cx, device| {
                let slider = volume_slider(cx, store, side, device).label(wording.volume);
                setting_row_icon(glyph(icon), wording.volume, slider)
            }),
            settings_divider(),
            keyed(in_use(store, side), move |cx, device| {
                let switch = mute_switch(cx, store, side, device).label(wording.mute);
                setting_row_desc(wording.mute, wording.mute_description, switch)
            }),
            settings_divider(),
            keyed(
                move |runtime| sound(runtime, store, side, |sound| sound.devices.clone()),
                move |cx, devices| {
                    let choice = device_choice(cx, store, side, devices)
                        .placeholder(wording.no_device)
                        .label(wording.device);
                    setting_row(wording.device, choice)
                },
            ),
        ),
    )
}

/// The `node.name` of the device in use. A control is built for one device and
/// built again for the next: a drag that is in progress when another device
/// takes over ends with the device that it started on.
fn in_use(store: Store, side: Side) -> impl FnMut(&mut Runtime) -> Option<String> + 'static {
    move |runtime| {
        sound(runtime, store, side, |sound| {
            sound.in_use().map(|device| device.node_name.clone())
        })
    }
}

/// Muting disables the slider and keeps its level.
fn volume_slider(
    cx: &mut Cx,
    store: Store,
    side: Side,
    device: Option<String>,
) -> Element<SliderKind> {
    let absent = device.is_none();
    let percent = bridge(
        cx,
        move |runtime| sound(runtime, store, side, |sound| sound.percent),
        move |runtime, percent| {
            store.mixer.update(runtime, |mixer| {
                if let Some(device) = &device {
                    mixer.set_percent(side, device, percent);
                }
            });
        },
    );
    stepped_slider(percent, 0.0, FULL_PERCENT, 1.0).disabled(bind(move |runtime| {
        absent || sound(runtime, store, side, |sound| sound.muted)
    }))
}

fn mute_switch(
    cx: &mut Cx,
    store: Store,
    side: Side,
    device: Option<String>,
) -> Element<ToggleKind> {
    let absent = device.is_none();
    let muted = bridge(
        cx,
        move |runtime| sound(runtime, store, side, |sound| sound.muted),
        move |runtime, muted| {
            store.mixer.update(runtime, |mixer| {
                if let Some(device) = &device {
                    mixer.set_muted(side, device, muted);
                }
            });
        },
    );
    toggle(muted).disabled(absent)
}

fn device_choice(
    cx: &mut Cx,
    store: Store,
    side: Side,
    devices: Vec<SoundDevice>,
) -> Element<SelectKind> {
    let descriptions = devices
        .iter()
        .map(|device| device.description.clone())
        .collect();
    let descriptions = cx.signal(descriptions);
    let absent = devices.is_empty();
    let selected = bridge(
        cx,
        move |runtime| sound(runtime, store, side, |sound| sound.selected),
        move |runtime, index: Option<usize>| {
            store.mixer.update(runtime, |mixer| {
                if let Some(device) = index.and_then(|index| devices.get(index)) {
                    mixer.choose(side, &device.node_name);
                }
            });
        },
    );
    select(descriptions, selected).disabled(absent)
}

fn sound<R>(
    runtime: &mut Runtime,
    store: Store,
    side: Side,
    read: impl FnOnce(&SoundSide) -> R,
) -> R {
    store.mixer.with(runtime, |mixer| read(mixer.side(side)))
}

fn explanation(problem: MixerProblem) -> &'static str {
    match problem {
        MixerProblem::NoServer => {
            "The sound service is not running. Settings connects again when it starts"
        }
        MixerProblem::DeviceGone => "That device is no longer connected",
        MixerProblem::NoSessionManager => {
            "The device was not changed because the sound session manager is not running"
        }
        MixerProblem::Refused => "The sound service did not make the change",
    }
}
