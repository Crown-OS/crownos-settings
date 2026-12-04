//! The Keybinds page: shortcuts the desktop grabs globally.
//!
//! What belongs here is a shortcut that has to work no matter what has focus.
//!
//! The launchpad and application chords go to `keybinds.ron`. The compositor
//! reads that file live: it gives application actions the chords set here, and
//! it keeps the launchpad chord free of application shortcuts. The dictation
//! chord goes to `input.ron`, which crowndictator follows live. It stays
//! disabled while dictation is off on the Input page.

mod applications;
mod user_chords;

use crownos_config::schema::{input, keybinds};
use crownui::kit::{StatusOptions, Tone, icons, status};
use crownui::prelude::{AnyView, Cx, Semantic, View, bind, vstack};

use crate::controls::keybind;
use crate::layout::{
    setting_row_content, setting_row_desc, settings_card_titled, settings_divider, when,
};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use applications::applications_card;

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Keybinds",
    slug: "keybinds",
    icon: icons::KEYBOARD,
    keywords: &["shortcuts", "dictation", "launchpad"],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    page(
        &PAGE,
        (
            settings_card_titled(
                "Launchpad",
                (
                    setting_row_desc(
                        "Show the launchpad",
                        "Press it once to open, again to close",
                        keybind(cx, store, keybinds::Launcher),
                    ),
                    // The row above looks perfectly healthy when it is empty, so
                    // the consequence has to be said out loud.
                    when(
                        move |runtime| store.get(runtime, keybinds::Launcher).is_empty(),
                        |_| {
                            warning(
                                "No shortcut is set, so the launchpad can only be opened from the bar",
                            )
                        },
                    ),
                ),
            ),
            settings_card_titled(
                "Dictation",
                (
                    setting_row_desc(
                        "Hold to dictate",
                        bind(move |runtime| {
                            let line = if store.get(runtime, input::DictationEnabled) {
                                "Hold it to speak, then release it to type what you said"
                            } else {
                                "Turn on dictation on the Input page to use this shortcut"
                            };
                            line.to_owned()
                        }),
                        keybind(cx, store, input::DictationHotkey).disabled(bind(move |runtime| {
                            !store.get(runtime, input::DictationEnabled)
                        })),
                    ),
                    when(
                        move |runtime| {
                            store.get(runtime, input::DictationEnabled)
                                && store.get(runtime, input::DictationHotkey).is_empty()
                        },
                        |_| warning("No shortcut is set, so dictation cannot be started"),
                    ),
                ),
            ),
            applications_card(cx, store),
        ),
    )
}

fn warning(message: &'static str) -> impl View {
    vstack((
        settings_divider(),
        setting_row_content(status(message).tone(Tone::Warning)),
    ))
}
