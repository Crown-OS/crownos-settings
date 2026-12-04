//! The Input page: everything that turns a person into text.
//!
//! Today that is dictation and the keyboard layout swap, each in its own card.
//! It is filed as *Input* rather than as *Dictation* for the same reason
//! `input.ron` is — the page is the home for text entry generally.
//!
//! Everything on it writes straight to `input.ron`, and crowndictator follows
//! that file live: the toggle releases its keyboard grab, the shortcut re-arms
//! it, and the device is picked up at the start of the next recording.
//! crownpositor follows the same file live for the Caps Lock and Escape swap.

use crownos_config::schema::input;
use crownui::kit::{StatusOptions, Tone, icons, status};
use crownui::prelude::{AnyView, Cx, Runtime, Semantic, bind, vstack};

use crate::controls::{NamedOption, auto_name_choice, keybind, ranged_slider, switch};
use crate::layout::{
    glyph, optional, setting_row_content, setting_row_desc, setting_row_icon, settings_card_titled,
    settings_divider, when,
};
use crate::net::audio::Microphones;
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::derived;

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Input",
    slug: "input",
    icon: icons::MIC,
    keywords: &["dictation", "microphone", "keyboard", "caps lock", "escape"],
    build,
};

/// Slider bounds as `(min, max, step)`. The defaults, 200 ms and 65 a second,
/// sit inside them.
const REPEAT_DELAY_MS: (f32, f32, f32) = (100.0, 1000.0, 10.0);
const REPEAT_RATE: (f32, f32, f32) = (5.0, 100.0, 1.0);

fn build(cx: &mut Cx, store: Store) -> AnyView {
    // Everything below the switch configures a feature that is off, so it is
    // shown disabled rather than hidden: a user turning dictation back on
    // should be able to see what it is about to do before it does it.
    let enabled = move |runtime: &mut Runtime| store.get(runtime, input::DictationEnabled);
    let disabled = move || bind(move |runtime| !enabled(runtime));
    let options = derived(cx, move |runtime| {
        store.microphones.with(runtime, microphone_options)
    });

    let microphone = auto_name_choice(
        cx,
        store,
        input::DictationMicrophone,
        options,
        move |runtime| {
            store.microphones.with(runtime, |microphones| {
                automatic_label(microphones.default.as_deref())
            })
        },
    )
    .disabled(disabled());

    page(
        &PAGE,
        (
            settings_card_titled(
                "Dictation",
                (
                    setting_row_desc(
                        "Dictation",
                        "Hold the shortcut anywhere to speak, release to type what you said",
                        switch(cx, store, input::DictationEnabled),
                    ),
                    settings_divider(),
                    setting_row_icon(glyph(icons::MIC), "Microphone source", microphone),
                    settings_divider(),
                    setting_row_desc(
                        "Shortcut",
                        "Click, then press the keys you want to hold",
                        keybind(cx, store, input::DictationHotkey).disabled(disabled()),
                    ),
                    // A cleared shortcut leaves the feature on with no way to
                    // reach it — worth saying, because the rest of the card looks
                    // perfectly healthy.
                    when(
                        move |runtime| {
                            enabled(runtime)
                                && store.get(runtime, input::DictationHotkey).is_empty()
                        },
                        |_| {
                            warning("No shortcut is set, so dictation cannot be started".to_owned())
                        },
                    ),
                    // A microphone that has since been unplugged is still what the
                    // user asked for, so it is not silently rewritten — but
                    // recording falls back to the default until it is back.
                    optional(
                        move |runtime| {
                            if !enabled(runtime) {
                                return None;
                            }
                            let chosen = store.get(runtime, input::DictationMicrophone);
                            store.microphones.with(runtime, |microphones| {
                                missing_microphone(chosen, microphones)
                            })
                        },
                        |_, missing| {
                            warning(format!(
                                "“{missing}” isn't connected — recording uses the default microphone until it is"
                            ))
                        },
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Use GPU acceleration",
                        "Falls back to the processor when no supported GPU is available",
                        switch(cx, store, input::DictationGpu).disabled(disabled()),
                    ),
                ),
            ),
            settings_card_titled(
                "Keyboard",
                (
                    setting_row_desc(
                        "Swap Caps Lock and Escape",
                        "Makes the Caps Lock key act as Escape and the Escape key act as Caps Lock",
                        switch(cx, store, input::SwapCapsAndEsc).label("Swap Caps Lock and Escape"),
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Repeat delay",
                        "How long to hold a key before it starts repeating, in milliseconds",
                        ranged_slider(cx, store, input::KeyboardRepeatDelay, REPEAT_DELAY_MS),
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Repeat rate",
                        "How many times a second a held key repeats",
                        ranged_slider(cx, store, input::KeyboardRepeatRate, REPEAT_RATE),
                    ),
                ),
            ),
        ),
    )
}

fn warning(message: String) -> impl crownui::prelude::View {
    vstack((
        settings_divider(),
        setting_row_content(status(message).tone(Tone::Warning)),
    ))
}

/// Each microphone as the picker lists it: by description, stored by node name.
fn microphone_options(microphones: &Microphones) -> Vec<NamedOption> {
    microphones
        .available
        .iter()
        .map(|microphone| NamedOption {
            name: microphone.node_name.clone(),
            label: microphone.description.clone(),
        })
        .collect()
}

/// What the "Automatic" row says, named with the device it currently resolves
/// to, as in "Automatic (Built-in Microphone)".
fn automatic_label(default: Option<&str>) -> String {
    match default {
        Some(name) => format!("Automatic ({name})"),
        None => "Automatic".to_owned(),
    }
}

/// The configured microphone's node name, if one is configured and the
/// machine doesn't currently have it — and nothing on a machine that could
/// not list anything at all, where every name would look missing.
fn missing_microphone(chosen: Option<String>, present: &Microphones) -> Option<String> {
    let chosen = chosen?;
    if present.available.is_empty() || present.has(&chosen) {
        return None;
    }
    Some(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::audio::Microphone;

    fn devices() -> Microphones {
        let microphone = |node_name: &str, description: &str| Microphone {
            node_name: node_name.to_owned(),
            description: description.to_owned(),
        };
        Microphones {
            available: vec![
                microphone("alsa_input.usb-yeti", "Yeti"),
                microphone("alsa_input.usb-webcam", "Webcam"),
            ],
            default: Some("Yeti".to_owned()),
        }
    }

    #[test]
    fn the_picker_labels_by_description_and_stores_the_node_name() {
        assert_eq!(
            microphone_options(&devices())[1],
            NamedOption {
                name: "alsa_input.usb-webcam".to_owned(),
                label: "Webcam".to_owned(),
            }
        );
    }

    #[test]
    fn automatic_names_the_device_it_resolves_to() {
        assert_eq!(automatic_label(Some("Yeti")), "Automatic (Yeti)");
        assert_eq!(
            automatic_label(None),
            "Automatic",
            "a machine with no default should not offer empty brackets"
        );
    }

    #[test]
    fn only_a_configured_and_absent_microphone_is_reported_missing() {
        assert_eq!(missing_microphone(None, &devices()), None);
        assert_eq!(
            missing_microphone(Some("alsa_input.usb-webcam".to_owned()), &devices()),
            None,
            "it is plugged in"
        );
        assert_eq!(
            missing_microphone(Some("alsa_input.usb-yeti-pro".to_owned()), &devices()),
            Some("alsa_input.usb-yeti-pro".to_owned())
        );
        assert_eq!(
            missing_microphone(Some("Webcam".to_owned()), &devices()),
            Some("Webcam".to_owned()),
            "a name stored from the old device list matches no node"
        );
        assert_eq!(
            missing_microphone(
                Some("alsa_input.usb-yeti-pro".to_owned()),
                &Microphones::default()
            ),
            None,
            "a machine that listed nothing reports nothing missing"
        );
    }
}
