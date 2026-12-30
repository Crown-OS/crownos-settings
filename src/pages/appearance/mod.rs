//! Theme, glass effects, motion and wallpaper.

mod gallery;

use std::ffi::OsStr;
use std::path::Path;

use crownos_config::schema::{AccentColor, AnimationProfile, Appearance, appearance};
use crownui::kit::{
    ButtonOptions, ButtonSize, ButtonVariant, SliderOptions, StatusOptions, Tone, button, icons,
    status,
};
use crownui::prelude::{
    AnyView, Cx, Listeners, Runtime, Semantic, Signal, Styled, View, bind, hstack, spacer, vstack,
};

use crate::controls::{Options, choice, fraction_slider, stepped_slider, switch};
use crate::layout::{
    INLINE_GAP, optional, setting_row, setting_row_content, setting_row_desc, settings_card,
    settings_divider, value_text, when,
};
use crate::net::wallpaper::WallpaperState;
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::bridge;

/// Crownpositor limits the blur pyramid to eight passes.
const MAX_BLUR_PASSES: u16 = 8;
/// The shader adds grain to each color channel. Keep the change within ±5%.
const MAX_FROST_PERCENT: f32 = 10.0;

static ACCENTS: Options<AccentColor> = Options::new(&[
    ("Purple", AccentColor::Purple),
    ("Blue", AccentColor::Blue),
    ("Green", AccentColor::Green),
    ("Orange", AccentColor::Orange),
    ("Pink", AccentColor::Pink),
]);

static ANIMATIONS: Options<AnimationProfile> = Options::new(&[
    ("Off", AnimationProfile::None),
    ("Snappy", AnimationProfile::Snappy),
    ("Standard", AnimationProfile::Standard),
    ("Smooth", AnimationProfile::Smooth),
]);

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Appearance",
    slug: "appearance",
    icon: icons::PALETTE,
    keywords: &[
        "blur",
        "transparency",
        "frost",
        "glass",
        "wallpaper",
        "animations",
        "motion",
    ],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    page(
        &PAGE,
        (
            settings_card((
                setting_row(
                    "Dark mode",
                    switch(cx, store, appearance::DarkMode).label("Dark mode"),
                ),
                settings_divider(),
                setting_row(
                    "Accent color",
                    choice(cx, store, appearance::Accent, &ACCENTS).label("Accent color"),
                ),
                settings_divider(),
                setting_row("Blur", blur_slider(cx, store)),
                settings_divider(),
                setting_row(
                    "Transparency",
                    fraction_slider(cx, store, appearance::Transparency).label("Transparency"),
                ),
                settings_divider(),
                setting_row(
                    "Frost",
                    fraction_slider(cx, store, appearance::BlurNoise)
                        .range(0.0, MAX_FROST_PERCENT)
                        .label("Frost")
                        .disabled(bind(move |runtime| !store.get(runtime, appearance::Blur))),
                ),
            )),
            settings_card(setting_row_desc(
                "Animations",
                bind(move |runtime| {
                    animation_effect(store.get(runtime, appearance::Animations)).to_owned()
                }),
                choice(cx, store, appearance::Animations, &ANIMATIONS).label("Animations"),
            )),
            wallpaper_card(store),
        ),
    )
}

/// What an animation profile does, in the words of the row that picks it.
fn animation_effect(profile: AnimationProfile) -> &'static str {
    match profile {
        AnimationProfile::None => "Changes appear at once, with no movement",
        AnimationProfile::Snappy => "Quicker movement",
        AnimationProfile::Standard => "The usual speed",
        AnimationProfile::Smooth => "Slower, softer movement",
    }
}

fn blur_slider(cx: &mut Cx, store: Store) -> impl View + use<> {
    let passes = bridge(
        cx,
        move |runtime| {
            store.section(runtime, |appearance: &Appearance| {
                if appearance.blur {
                    f32::from(appearance.blur_passes.clamp(1, MAX_BLUR_PASSES))
                } else {
                    0.0
                }
            })
        },
        move |runtime, value| {
            store.update(runtime, |appearance: &mut Appearance| {
                appearance.blur = value > 0.0;
                if appearance.blur {
                    appearance.blur_passes = value as u16;
                }
            });
        },
    );
    stepped_slider(passes, 0.0, f32::from(MAX_BLUR_PASSES), 1.0).label("Blur")
}

fn wallpaper_card(store: Store) -> impl View {
    let wallpaper = store.wallpaper;
    settings_card((
        setting_row(
            "Wallpaper",
            value_text(bind(move |runtime| {
                wallpaper_label(current_wallpaper(runtime, store).as_deref())
            })),
        ),
        optional(
            move |runtime| wallpaper.with(runtime, |wallpaper| wallpaper.error.clone()),
            move |_, message| vstack((settings_divider(), error_row(wallpaper, message))),
        ),
        // A standing condition rather than a dismissible error, so it stays
        // for as long as it is true. Picking still works — the choice lands
        // in `appearance.ron` — hence the reassurance.
        when(
            move |runtime| wallpaper.with(runtime, |wallpaper| !wallpaper.online),
            |_| {
                vstack((
                    settings_divider(),
                    setting_row_content(
                        status("The wallpaper service is not reachable — picks are saved and apply when it returns")
                            .tone(Tone::Warning),
                    ),
                ))
            },
        ),
        settings_divider(),
        gallery::gallery(store),
    ))
}

/// The path the selection marker belongs on: the daemon's word when it has
/// spoken, the config's otherwise. The two converge — the mirror in
/// [`crate::state`] writes every `Changed` back into the config — so this
/// only decides who leads in the first seconds and when the daemon is gone.
pub(super) fn current_wallpaper(runtime: &mut Runtime, store: Store) -> Option<String> {
    if let Some(path) = store
        .wallpaper
        .with(runtime, |wallpaper| wallpaper.current.clone())
    {
        return Some(path);
    }
    let configured: String = store.get(runtime, appearance::Wallpaper);
    (!configured.is_empty()).then_some(configured)
}

/// The current wallpaper's display name, or a placeholder — the schema spells
/// "no wallpaper" as an empty string, which would otherwise be a blank row.
fn wallpaper_label(current: Option<&str>) -> String {
    current.map_or_else(|| "None".to_owned(), file_label)
}

/// A path reduced to the name a person would call the image.
pub(super) fn file_label(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(OsStr::to_str)
        .map_or_else(|| path.to_owned(), str::to_owned)
}

/// The dismissible last failure, in the same dress as the Wi-Fi page's.
fn error_row(wallpaper: Signal<WallpaperState>, message: String) -> impl View {
    setting_row_content(
        hstack((
            status(message).tone(Tone::Danger),
            spacer(),
            button("Dismiss")
                .variant(ButtonVariant::Ghost)
                .control_size(ButtonSize::Small)
                .on_click(move |cx, _| wallpaper.update(cx, WallpaperState::dismiss_error)),
        ))
        .gap(INLINE_GAP)
        .items_center()
        .self_stretch(),
    )
}

#[cfg(test)]
mod tests {
    use crowntest::{Role, TestApp, role, text};
    use crownui::prelude::component;

    use super::*;

    /// The page over a store that holds `appearance`. Nothing is picked in it: a pick is saved
    /// to the settings folder.
    fn page_showing(appearance: Appearance) -> TestApp {
        let mut app = TestApp::with_size(
            component(move |cx| {
                let store = Store::defaults(cx);
                store.seed(cx, appearance);
                build(cx, store)
            }),
            760.0,
            900.0,
        );
        app.settle();
        app
    }

    #[test]
    fn the_animations_row_shows_the_stored_profile_and_offers_all_four() {
        for (label, profile) in [
            ("Off", AnimationProfile::None),
            ("Snappy", AnimationProfile::Snappy),
            ("Standard", AnimationProfile::Standard),
            ("Smooth", AnimationProfile::Smooth),
        ] {
            let mut app = page_showing(Appearance {
                animations: profile,
                ..Appearance::default()
            });
            let picker = || role(Role::ComboBox).name("Animations");
            assert_eq!(app.find(picker()).value.as_deref(), Some(label));
            assert!(app.exists(text(animation_effect(profile))));
            app.click(picker());
            for offered in ["Off", "Snappy", "Standard", "Smooth"] {
                assert!(app.exists(role(Role::ListItem).name(offered)), "{offered}");
            }
        }
    }

    #[test]
    fn every_control_of_the_theme_card_has_a_name() {
        let mut app = page_showing(Appearance::default());
        assert!(app.exists(role(Role::Switch).name("Dark mode")));
        assert!(app.exists(role(Role::ComboBox).name("Accent color")));
        for slider in ["Blur", "Transparency", "Frost"] {
            assert!(app.exists(role(Role::Slider).name(slider)), "{slider}");
        }
    }

    #[test]
    fn labels_name_the_image_not_the_directory() {
        assert_eq!(wallpaper_label(None), "None");
        assert_eq!(
            wallpaper_label(Some("/usr/share/backgrounds/dunes.png")),
            "dunes"
        );
        assert_eq!(
            wallpaper_label(Some("/w/archive.tar.webp")),
            "archive.tar",
            "only the final extension comes off"
        );
    }
}
