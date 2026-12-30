//! Set CROWN_TEST_WAYLAND_SOCKET to the absolute socket of a private nested
//! Crownpositor. Run with `cargo test --test activation -- --ignored`.

use std::{
    env, fs,
    os::unix::fs::{DirBuilderExt, FileTypeExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

struct Session(PathBuf);

impl Session {
    fn private() -> Result<Self> {
        let directory = env::temp_dir().join(format!("settings-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&directory)?;
        Ok(Self(directory))
    }

    fn launch(&self, socket: &Path, page: &str) -> Result<Launch> {
        let trace = self.0.join(page.replace('/', "_"));
        let child = Command::new(env!("CARGO_BIN_EXE_crownsettings"))
            .arg(page)
            .env_clear()
            .env("PATH", "/usr/bin")
            .env("HOME", &self.0)
            .env("XDG_RUNTIME_DIR", &self.0)
            .env("CROWN_CONFIG_DIR", self.0.join("config"))
            .env("CROWN_CONFIG_LAYERS", self.0.join("defaults"))
            .env("WAYLAND_DISPLAY", socket)
            .env("LIBGL_ALWAYS_SOFTWARE", "1")
            .env("WAYLAND_DEBUG", "client")
            .stderr(fs::File::create(&trace)?)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent/system")
            .stdin(Stdio::null())
            .spawn()?;
        Ok(Launch(child, trace))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Launch(Child, PathBuf);

impl Launch {
    fn status(&mut self) -> Result<Option<ExitStatus>> {
        Ok(self.0.try_wait()?)
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn race(session: &Session, socket: &Path) -> Result<()> {
    let mut sound = session.launch(socket, "sound")?;
    let mut display = session.launch(socket, "crown://settings/display")?;
    let deadline = Instant::now() + Duration::from_secs(8);
    let owner = loop {
        match (sound.status()?, display.status()?) {
            (None, Some(status)) if status.success() => break &mut sound,
            (Some(status), None) if status.success() => break &mut display,
            (None, None) => ensure!(Instant::now() < deadline, "two Settings owners"),
            statuses => anyhow::bail!("startup failed {statuses:?}"),
        }
        thread::sleep(Duration::from_millis(20));
    };
    loop {
        let trace = fs::read_to_string(&owner.1)?;
        if trace.contains("set_app_id(\"crownsettings\")") && trace.contains("attach(wl_buffer") {
            break;
        }
        ensure!(
            owner.status()?.is_none() && Instant::now() < deadline,
            "no Settings frame: {trace}"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let mut followup = session.launch(socket, "network")?;
    while followup.status()?.is_none() {
        ensure!(Instant::now() < deadline, "request did not reach the owner");
        thread::sleep(Duration::from_millis(20));
    }
    ensure!(followup.0.wait()?.success(), "navigation failed");
    ensure!(owner.status()?.is_none(), "the owner stopped");
    Ok(())
}

#[test]
#[ignore = "requires a private nested Crownpositor"]
fn simultaneous_shortcuts_choose_one_owner_even_after_a_crash() -> Result<()> {
    let socket =
        PathBuf::from(env::var_os("CROWN_TEST_WAYLAND_SOCKET").context("missing test socket")?);
    ensure!(socket.is_absolute() && socket.metadata()?.file_type().is_socket());
    let session = Session::private()?;
    race(&session, &socket)?;
    // Dropping the launches killed the owner without removing its socket.
    race(&session, &socket)
}
