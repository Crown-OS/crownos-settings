//! The Battery & Power page.
//!
//! The idle timeouts write `power.ron`, which the compositor follows. The
//! profile row instead talks to power-profiles-daemon over D-Bus (see
//! [`crate::net::power`]), the same client crownbar speaks, so the choice
//! here and the one in the bar always agree — and both show the truth when
//! the switch is made anywhere else.

use crownos_config::schema::power;
use crownui::kit::icons;
use crownui::prelude::{AnyView, Cx};

use crate::controls::{Options, choice, field_choice};
use crate::layout::{
    glyph, setting_row_desc, setting_row_icon, settings_card, settings_card_titled,
    settings_divider,
};
use crate::net::power::Profile;
use crate::pages::{PageDescriptor, page};
use crate::state::Store;

/// Idle timeouts, in minutes. A file holding a value that isn't offered here —
/// including `0`, i.e. "never" — shows as no selection rather than as a lie
/// about what's stored.
static TIMEOUTS: Options<u32> = Options::new(&[
    ("1 minute", 1),
    ("5 minutes", 5),
    ("10 minutes", 10),
    ("15 minutes", 15),
    ("30 minutes", 30),
    ("1 hour", 60),
]);

/// The daemon's answer is the value: nothing selected while it has not
/// answered, and a switch it refuses snaps back to what it reports.
static PROFILES: Options<Option<Profile>> = Options::new(&[
    ("Power Saver", Some(Profile::Saver)),
    ("Balanced", Some(Profile::Balanced)),
    ("Performance", Some(Profile::Performance)),
]);

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Battery & Power",
    slug: "battery",
    icon: icons::BATTERY_FULL,
    keywords: &[],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    page(
        &PAGE,
        (
            settings_card_titled(
                "Idle",
                (
                    setting_row_desc(
                        "Turn display off after",
                        "Blank the screen when there's no input",
                        choice(cx, store, power::ScreenOffMinutes, &TIMEOUTS),
                    ),
                    settings_divider(),
                    setting_row_desc(
                        "Sleep after",
                        "Suspend the machine when there's no input",
                        choice(cx, store, power::SleepMinutes, &TIMEOUTS),
                    ),
                ),
            ),
            settings_card((setting_row_icon(
                glyph(icons::BATTERY_FULL),
                "Power profile",
                field_choice(
                    cx,
                    &PROFILES,
                    move |runtime| store.power.with(runtime, |state| state.profiles.active),
                    move |runtime, profile| {
                        if let Some(profile) = profile {
                            store
                                .power
                                .with_untracked(runtime, |state| state.set_profile(profile));
                        }
                    },
                ),
            ),)),
        ),
    )
}
