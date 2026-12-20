//! How long Android stays up without a window. The choice writes
//! `android.ron`, which crown-androidd follows live.
//!
//! The `share_downloads` and `share_pictures` keys have no switch yet: no
//! part of Android reads them in this version.

use crownos_config::schema::android;
use crownui::kit::icons;
use crownui::prelude::{Cx, View};

use crate::controls::{Options, choice};
use crate::layout::{glyph, setting_row_icon_desc, settings_card_titled};
use crate::state::Store;

/// `idle_minutes` that keeps Android running until the session ends.
const NEVER: u32 = 0;

static IDLE_STOPS: Options<u32> = Options::new(&[
    ("After 1 minute", 1),
    ("After 5 minutes", 5),
    ("After 15 minutes", 15),
    ("After 30 minutes", 30),
    ("Never", NEVER),
]);

pub fn card(cx: &mut Cx, store: Store) -> impl View + use<> {
    settings_card_titled(
        "While Android runs",
        setting_row_icon_desc(
            glyph(icons::TIMER),
            "Stop when unused",
            "Android apps can't ring alarms or notify you while Android is stopped",
            choice(cx, store, android::IdleMinutes, &IDLE_STOPS),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crownos_config::schema::Android;

    #[test]
    fn the_idle_choices_end_in_never_and_offer_the_default() {
        let minutes: Vec<u32> = IDLE_STOPS.values().collect();
        assert_eq!(minutes, [1, 5, 15, 30, NEVER]);
        assert!(minutes.contains(&Android::default().idle_minutes));
    }
}
