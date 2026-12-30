//! The Input page: the keyboard, the mouse, the trackpad and dictation, each
//! in its own card.
//!
//! Everything on it writes straight to `input.ron`, and crowndictator follows
//! that file live: the toggle releases its keyboard grab, and the device is
//! picked up at the start of the next recording. The dictation shortcut is on
//! the Keybinds page, with the other global shortcuts.
//! crownpositor follows the same file live for the keyboard, mouse and trackpad.

use crownos_config::schema::{DictationModel, input};
use crownui::kit::{StatusOptions, Tone, icons, status};
use crownui::prelude::{AnyView, Cx, Runtime, Semantic, View, bind, vstack};

use crate::controls::{
    NamedOption, Options, auto_name_choice, choice, percent_slider, ranged_slider, switch,
};
use crate::layout::{
    glyph, optional, setting_row_content, setting_row_desc, setting_row_icon, settings_card_titled,
    settings_divider,
};
use crate::net::audio::Microphones;
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::derived;

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Input",
    slug: "input",
    icon: icons::MIC,
    keywords: &[
        "dictation",
        "speech model",
        "model",
        "nemotron",
        "parakeet",
        "microphone",
        "keyboard",
        "caps lock",
        "escape",
        "mouse",
        "trackpad",
        "touchpad",
        "sensitivity",
        "acceleration",
        "natural scrolling",
    ],
    build,
};

/// Slider bounds as `(min, max, step)`. The defaults, 200 ms and 65 a second,
/// sit inside them.
const REPEAT_DELAY_MS: (f32, f32, f32) = (100.0, 1000.0, 10.0);
const REPEAT_RATE: (f32, f32, f32) = (5.0, 100.0, 1.0);

static DICTATION_MODELS: Options<DictationModel> = Options::new(&[
    ("Nemotron 0.6B (Default)", DictationModel::NemotronSpeech06B),
    (
        "Parakeet 120M (Lightweight)",
        DictationModel::ParakeetRealtime120M,
    ),
]);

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
            keyboard_card(cx, store),
            mouse_card(cx, store),
            trackpad_card(cx, store),
            settings_card_titled(
                "Dictation",
                (
                    setting_row_desc(
                        "Dictation",
                        "Hold the dictation shortcut anywhere to speak, then release it to type what you said. Set the shortcut on the Keybinds page",
                        switch(cx, store, input::DictationEnabled).label("Dictation"),
                    ),
                    settings_divider(),
                    setting_row_icon(glyph(icons::MIC), "Microphone source", microphone),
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
                        "Speech model",
                        "Nemotron (default) punctuates and capitalizes English; Parakeet is lighter on CPU and outputs lowercase without punctuation",
                        choice(cx, store, input::DictationModelKey, &DICTATION_MODELS)
                            .label("Speech model")
                            .disabled(disabled()),
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Use GPU acceleration",
                        "Falls back to the processor when no supported GPU is available",
                        switch(cx, store, input::DictationGpu).disabled(disabled()),
                    ),
                ),
            ),
        ),
    )
}

fn keyboard_card(cx: &mut Cx, store: Store) -> impl View + use<> {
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
    )
}

fn mouse_card(cx: &mut Cx, store: Store) -> impl View + use<> {
    settings_card_titled(
        "Mouse",
        (
            setting_row_desc(
                "Sensitivity",
                "How fast the pointer moves with the mouse",
                percent_slider(cx, store, input::MouseSensitivity).label("Mouse sensitivity"),
            ),
            settings_divider(),
            setting_row_desc(
                "Acceleration",
                "Moves the pointer farther when you move the mouse faster",
                switch(cx, store, input::MouseAcceleration).label("Mouse acceleration"),
            ),
            settings_divider(),
            setting_row_desc(
                "Natural scrolling",
                "Moves the content in the direction that the wheel turns",
                switch(cx, store, input::MouseNaturalScroll).label("Mouse natural scrolling"),
            ),
        ),
    )
}

fn trackpad_card(cx: &mut Cx, store: Store) -> impl View + use<> {
    settings_card_titled(
        "Trackpad",
        (
            setting_row_desc(
                "Sensitivity",
                "How fast the pointer moves with your finger",
                percent_slider(cx, store, input::TrackpadSensitivity).label("Trackpad sensitivity"),
            ),
            settings_divider(),
            setting_row_desc(
                "Natural scrolling",
                "Moves the content in the direction that your fingers move",
                switch(cx, store, input::TrackpadNaturalScroll).label("Trackpad natural scrolling"),
            ),
        ),
    )
}

fn warning(message: String) -> impl View {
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

    #[test]
    fn speech_model_selector_updates_store_and_disables_with_dictation() {
        use std::cell::Cell;
        use std::rc::Rc;

        use crowntest::{Role, TestApp, role, text};
        use crownui::prelude::component;

        let selected_model = Rc::new(Cell::new(DictationModel::NemotronSpeech06B));
        let recorded = Rc::clone(&selected_model);

        let mut app = TestApp::with_size(
            component(move |cx| {
                let store = Store::defaults(cx);
                let recorded = Rc::clone(&recorded);
                cx.effect(move |runtime| {
                    recorded.set(store.get(runtime, input::DictationModelKey));
                });
                build(cx, store)
            }),
            800.0,
            900.0,
        );
        app.settle();

        let selector = || role(Role::ComboBox).name("Speech model");
        assert_eq!(
            app.find(selector()).value.as_deref(),
            Some("Nemotron 0.6B (Default)")
        );
        assert!(app.exists(text(
            "Nemotron (default) punctuates and capitalizes English; Parakeet is lighter on CPU and outputs lowercase without punctuation"
        )));

        app.click(selector()).settle();
        app.click(role(Role::ListItem).name("Parakeet 120M (Lightweight)"))
            .settle();

        assert_eq!(selected_model.get(), DictationModel::ParakeetRealtime120M);
        assert_eq!(
            app.find(selector()).value.as_deref(),
            Some("Parakeet 120M (Lightweight)")
        );

        app.click(role(Role::Switch).name("Dictation")).settle();
        assert!(app.find(selector()).states.disabled);
        assert_eq!(selected_model.get(), DictationModel::ParakeetRealtime120M);
    }
}
