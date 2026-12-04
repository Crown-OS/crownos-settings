//! The Gaming page: the settings a game cares about, in one place.

use std::time::Duration;

use crownos_config::schema::Compositor;
use crownui::kit::{icons, toggle};
use crownui::prelude::{AnyView, Cx, Signal, View, bind};

use crate::layout::{optional, setting_row_desc, settings_card_titled, settings_divider};
use crate::net::gaming::{self, Gaming};
use crate::pages::display::adaptive_sync;
use crate::pages::display::output_names::OutputNames;
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::bridge;
use crate::util::worker::mailbox;

/// How often an install in progress is looked at again while the page is open.
const RECHECK_INTERVAL: Duration = Duration::from_secs(5);

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "Gaming",
    slug: "gaming",
    icon: icons::GAMEPAD_2,
    keywords: &["game", "games", "steam", "vrr", "tearing", "performance"],
    build,
};

fn build(cx: &mut Cx, store: Store) -> AnyView {
    page(
        &PAGE,
        (settings_card_titled(
            "Gaming",
            (
                adaptive_sync_row(cx, store),
                settings_divider(),
                tearing_row(cx, store),
                settings_divider(),
                hold_performance_row(cx, store),
                settings_divider(),
                packages_row(cx),
            ),
        ),),
    )
}

/// Adaptive sync for the primary monitor, the one a game is showing on.
/// Hidden while no connected monitor can do variable refresh.
fn adaptive_sync_row(cx: &mut Cx, store: Store) -> impl View {
    let outputs = store.outputs;
    optional(
        move |runtime| {
            let configured = store.section(runtime, |compositor: &Compositor| {
                compositor.primary_output.clone()
            });
            outputs.with(runtime, |outputs| {
                outputs
                    .primary(configured.as_deref())
                    .filter(|monitor| monitor.vrr_capable)
                    .and_then(OutputNames::of)
            })
        },
        move |cx, names| adaptive_sync::row(cx, store, names, false),
    )
}

/// Lets a fullscreen game tear instead of waiting for vblank.
fn tearing_row(cx: &mut Cx, store: Store) -> impl View {
    let tearing = bridge(
        cx,
        move |runtime| store.section(runtime, |c: &Compositor| c.gaming.allow_tearing),
        move |runtime, on| {
            store.update(runtime, |c: &mut Compositor| c.gaming.allow_tearing = on);
        },
    );
    setting_row_desc(
        "Allow tearing",
        "Let fullscreen games skip vblank to cut latency",
        toggle(tearing),
    )
}

/// Keeps the performance profile while a game is in front.
fn hold_performance_row(cx: &mut Cx, store: Store) -> impl View {
    let hold = bridge(
        cx,
        move |runtime| store.section(runtime, |c: &Compositor| c.gaming.hold_performance_profile),
        move |runtime, on| {
            store.update(runtime, |c: &mut Compositor| {
                c.gaming.hold_performance_profile = on;
            });
        },
    );
    setting_row_desc(
        "Hold the performance profile",
        "Keep the system at full speed while a game is in front",
        toggle(hold),
    )
}

/// The gaming packages, installed in the background the way Windows apps
/// support is.
fn packages_row(cx: &mut Cx) -> impl View {
    let status = cx.signal(Gaming::current());
    let requests = mailbox(cx, move |cx, on: bool| {
        cx.spawn(gaming::request(on), move |cx, now| {
            status.set(cx, now);
        });
    });
    let on = bridge(
        cx,
        move |runtime| status.get(runtime).is_on(),
        move |_, on| {
            let _ = requests.send(on);
        },
    );
    recheck_while_installing(cx, status);
    setting_row_desc(
        "Gaming packages",
        bind(move |runtime| packages_description(status.get(runtime)).to_owned()),
        toggle(on),
    )
}

fn recheck_while_installing(cx: &mut Cx, status: Signal<Gaming>) {
    let pause = async { tokio::time::sleep(RECHECK_INTERVAL).await };
    cx.spawn(pause, move |cx, ()| {
        if status.with_untracked(cx, |status| *status == Gaming::Installing) {
            let now = Gaming::current();
            if now != Gaming::Installing {
                status.set(cx, now);
            }
        }
        recheck_while_installing(cx, status);
    });
}

fn packages_description(status: Gaming) -> &'static str {
    match status {
        Gaming::Off => "Steam, Proton and the CachyOS gaming tools",
        Gaming::Installing => {
            "Setting up in the background; the packages install once you're online"
        }
        Gaming::Ready => "Ready. Open Steam to start playing",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_package_state_says_what_happens_next() {
        let lines = [Gaming::Off, Gaming::Installing, Gaming::Ready].map(packages_description);
        assert!(lines.iter().all(|line| !line.is_empty()));
        assert!(lines[1].contains("online"));
    }
}
