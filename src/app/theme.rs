use crownconfig::{
    SectionWatch, ThemeOverrides, ThemeSettings, load_theme_overrides, watch_section,
};
use crownos_config::schema::{Appearance, appearance};
use crownui::kit::{Theme, WindowRadius, motion_policy, provide_theme, provide_window_radius};
use crownui::prelude::{Cx, Signal};

use crate::state::Store;

/// Provides the theme the Appearance page is describing, to everything built
/// inside the calling component.
///
/// Derived from the store's own `appearance` section rather than from the
/// file, so flipping dark mode restyles the window the moment the switch
/// moves instead of after the debounced write lands. `theme.ron` — edited
/// elsewhere — is followed as well.
pub fn provide_app_theme(cx: &mut Cx, store: Store) -> Signal<Theme> {
    let overrides = cx.signal(load_theme_overrides());
    let initial = overrides.with_untracked(cx, Clone::clone);
    follow_overrides(
        cx,
        overrides,
        watch_section(ThemeOverrides::SECTION, initial),
    );

    let settings = move |runtime: &mut _| ThemeSettings {
        appearance: store.section(runtime, Appearance::clone),
        overrides: overrides.with(runtime, Clone::clone),
    };
    let first = cx.untrack(|runtime| Theme::from_settings(&settings(runtime)));
    let theme = provide_theme(cx, first);
    let motion = cx.motion_policy();
    cx.effect(move |runtime| {
        let next = motion_policy(store.get(runtime, appearance::Animations));
        if motion.with_untracked(runtime, |value| *value != next) {
            motion.set(runtime, next);
        }
    });
    cx.effect(move |runtime| {
        let next = Theme::from_settings(&settings(runtime));
        if theme.with_untracked(runtime, |current| *current != next) {
            theme.set(runtime, next);
        }
    });
    theme
}

/// Provides the compositor's window corner radius, read from the store's
/// `appearance` section so the content card re-rounds as the slider moves.
pub fn provide_app_window_radius(cx: &mut Cx, store: Store) {
    let radius = move |runtime: &mut _| {
        WindowRadius(f32::from(store.get(runtime, appearance::BorderRadius)))
    };
    let first = cx.untrack(radius);
    let window_radius = provide_window_radius(cx, first);
    cx.effect(move |runtime| {
        let next = radius(runtime);
        if window_radius.with_untracked(runtime, |current| *current != next) {
            window_radius.set(runtime, next);
        }
    });
}

fn follow_overrides(
    cx: &mut Cx,
    overrides: Signal<ThemeOverrides>,
    mut watch: SectionWatch<ThemeOverrides>,
) {
    let next_edit = async move {
        let value = watch.changed().await;
        (watch, value)
    };
    cx.spawn(next_edit, move |cx, (watch, value)| {
        overrides.set(cx, value);
        follow_overrides(cx, overrides, watch);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::root::shell, pages};
    use crowntest::{Role, TestApp, role};
    use crownui::prelude::{MotionPolicy, component};

    #[test]
    fn appearance_changes_the_open_window_before_the_config_write() -> anyhow::Result<()> {
        let page = pages::ordinal_of("appearance")
            .ok_or_else(|| anyhow::anyhow!("missing Appearance page"))?;
        let mut app = TestApp::with_size(
            component(move |cx| {
                let store = Store::defaults(cx);
                provide_app_theme(cx, store);
                shell(cx, store, page)
            }),
            1040.0,
            900.0,
        );
        app.settle();
        let policy = app.ui().cx().motion_policy();
        for (label, expected) in [
            ("Off", MotionPolicy::None),
            ("Smooth", MotionPolicy::Smooth),
            ("Snappy", MotionPolicy::Snappy),
            ("Standard", MotionPolicy::Standard),
        ] {
            app.click(role(Role::ComboBox).name("Animations"));
            app.click(role(Role::ListItem).name(label));
            assert_eq!(policy.get(app.ui().cx()), expected);
            app.settle();
        }
        Ok(())
    }
}
