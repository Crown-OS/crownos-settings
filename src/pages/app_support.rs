//! The App Support page: run Windows .exe and .msi programs with Wine.

use std::time::Duration;

use crownui::kit::{icons, toggle};
use crownui::prelude::{AnyView, Cx, Signal, bind};

use crate::layout::{nothing, setting_row_desc, settings_card};
use crate::net::windows_apps::{self, InstallFailure, WindowsApps};
use crate::pages::{PageDescriptor, page};
use crate::state::Store;
use crate::util::bridge::bridge;
use crate::util::worker::mailbox;

/// How often an install in progress, or one that waits to try again, is looked
/// at again while the page is open.
const RECHECK_INTERVAL: Duration = Duration::from_secs(5);

pub const PAGE: PageDescriptor = PageDescriptor {
    title: "App Support",
    slug: "app-support",
    icon: icons::APP_WINDOW,
    keywords: &["windows", "wine", "exe", "msi", "compatibility"],
    build,
};

fn build(cx: &mut Cx, _store: Store) -> AnyView {
    if !windows_apps::helper_installed() {
        return page(
            &PAGE,
            (settings_card((setting_row_desc(
                "Windows apps support",
                "Windows apps are unavailable on this installation.",
                nothing(),
            ),)),),
        );
    }
    let status = cx.signal(WindowsApps::current());
    let requests = mailbox(cx, move |cx, on: bool| {
        cx.spawn(windows_apps::request(on), move |cx, now| {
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

    page(
        &PAGE,
        (settings_card((setting_row_desc(
            "Windows apps support",
            bind(move |runtime| description(status.get(runtime)).to_owned()),
            toggle(on),
        ),)),),
    )
}

fn recheck_while_installing(cx: &mut Cx, status: Signal<WindowsApps>) {
    let pause = async { tokio::time::sleep(RECHECK_INTERVAL).await };
    cx.spawn(pause, move |cx, ()| {
        let before = status.with_untracked(cx, |status| *status);
        if matches!(before, WindowsApps::Installing | WindowsApps::Retrying(_)) {
            let now = WindowsApps::current();
            if now != before {
                status.set(cx, now);
            }
        }
        recheck_while_installing(cx, status);
    });
}

fn description(status: WindowsApps) -> &'static str {
    match status {
        WindowsApps::Off => "Run .exe and .msi programs with Wine",
        WindowsApps::Installing => "Setting up in the background; Wine installs once you're online",
        WindowsApps::Retrying(InstallFailure::Offline) => {
            "Can't reach the download server. Trying again in a minute"
        }
        WindowsApps::Retrying(InstallFailure::Packages) => {
            "Wine couldn't be installed. Trying again in a minute"
        }
        WindowsApps::Ready => "Ready. Open any .exe or .msi file to run it",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_says_what_happens_next() {
        let lines = [
            WindowsApps::Off,
            WindowsApps::Installing,
            WindowsApps::Retrying(InstallFailure::Offline),
            WindowsApps::Retrying(InstallFailure::Packages),
            WindowsApps::Ready,
        ]
        .map(description);
        assert!(lines.iter().all(|line| !line.is_empty()));
        assert!(lines[1].contains("online"));
        assert!(lines[2..4].iter().all(|line| line.contains("Trying again")));
        assert_ne!(lines[2], lines[3]);
    }
}
