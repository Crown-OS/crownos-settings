//! Only a request for a public page can reuse a Settings window.
//! Each Wayland session has its own endpoint, including nested sessions.

use crate::{app::Navigation, pages};
use anyhow::{Context, Result};
use crownos_actions_client::{ActivationError, Settings as Client};
use crownos_actions_core::settings::Page;
use crownos_actions_provider::Settings;
use crownui::prelude::Cx;
use std::env;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use tokio::sync::mpsc::{self, Receiver};

pub enum Startup {
    Forwarded,
    Window(Option<Settings>),
}

fn directory() -> Option<PathBuf> {
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let display = env::var_os("WAYLAND_DISPLAY")?;
    let socket = fs::metadata(runtime.join(display)).ok()?;
    Some(runtime.join(format!("settings-{:x}-{:x}", socket.dev(), socket.ino())))
}

pub fn start(page: Option<Page>) -> Result<Startup> {
    let Some(dir) = directory() else {
        return Ok(Startup::Window(None));
    };
    // Serialize the check and bind. A second launch can arrive before
    // the first window has constructed its UI.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.with_extension("lock"))?;
    lock.lock()?;
    if let Some(page) = page {
        match Client::connect_in(&dir) {
            Ok(mut client) => {
                drop(lock);
                client.open_page(page)?;
                return Ok(Startup::Forwarded);
            }
            Err(ActivationError::Unavailable) => {}
            Err(error) => return Err(error.into()),
        }
    }
    match Settings::bind_in(&dir) {
        Ok(server) => Ok(Startup::Window(Some(server))),
        Err(crownos_ipc::Error::ServiceRunning { .. }) if page.is_none() => {
            Ok(Startup::Window(None))
        }
        Err(error) => Err(error.into()),
    }
}

pub fn serve(server: Settings) -> Result<Receiver<Page>> {
    let (tx, rx) = mpsc::channel(8);
    let available: Vec<_> = Page::ALL
        .into_iter()
        .filter(|page| pages::ordinal_of(page.slug()).is_some())
        .collect();
    std::thread::Builder::new()
        .name("settings-activation".to_owned())
        .spawn(move || {
            if let Err(error) = server.serve(&available, |page| tx.try_send(page).is_ok()) {
                eprintln!("Settings activation stopped: {error}");
            }
        })
        .context("start Settings activation")?;
    Ok(rx)
}

pub fn follow(cx: &mut Cx, navigation: Navigation, mut requests: Receiver<Page>) {
    cx.spawn(
        async move {
            let request = requests.recv().await;
            (requests, request)
        },
        move |cx, (requests, request)| {
            if let Some(page) = request {
                show(cx, navigation, page);
                follow(cx, navigation, requests);
            }
        },
    );
}

pub fn show(cx: &mut Cx, navigation: Navigation, page: Page) {
    if let Some(ordinal) = pages::ordinal_of(page.slug()) {
        navigation.show(cx, ordinal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_public_actions_resolve_to_one_registered_page() {
        for page in Page::ALL {
            assert_eq!(
                pages::all_pages()
                    .filter(|entry| entry.slug == page.slug())
                    .count(),
                1
            );
        }
    }
}
