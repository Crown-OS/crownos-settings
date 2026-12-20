//! What the page reads off the disk rather than asking the daemon: the
//! system's Android setup, the setup service's progress and the space Android
//! takes. Read on the blocking pool, since walking the images is real IO.

use std::path::{Path, PathBuf};

use crownos_config::system::AndroidConfig;
use setup_state::{STATUS_PATH, SetupStatus};

use super::Storage;
use crate::util::tree_size::tree_size;

/// The setup service downloads into `staging/` and unpacks into `images/`.
const IMAGE_DIRS: [&str; 2] = [
    "/var/lib/crownos/android/images",
    "/var/lib/crownos/android/staging",
];
/// Under `$HOME`, where Waydroid keeps every app's data.
const USER_DATA_DIR: &str = ".local/share/waydroid";

#[derive(Debug, Default)]
pub(super) struct Survey {
    pub(super) installed: Option<AndroidConfig>,
    pub(super) setup: Option<SetupStatus>,
    pub(super) storage: Storage,
}

pub(super) async fn survey() -> Survey {
    tokio::task::spawn_blocking(survey_now)
        .await
        .unwrap_or_default()
}

/// A file that cannot be read or parsed reads as absent: the page then shows
/// Android as not set up rather than an error the user cannot act on.
fn survey_now() -> Survey {
    Survey {
        installed: AndroidConfig::load().ok().flatten(),
        setup: setup_state::load(Path::new(STATUS_PATH)).ok().flatten(),
        storage: Storage {
            images_bytes: total_size(IMAGE_DIRS.map(Path::new)),
            data_bytes: user_data_dir().as_deref().and_then(tree_size),
        },
    }
}

/// The sum over the `directories` that can be listed, or `None` when not one can.
fn total_size<'a>(directories: impl IntoIterator<Item = &'a Path>) -> Option<u64> {
    directories
        .into_iter()
        .filter_map(tree_size)
        .reduce(|total, size| total + size)
}

fn user_data_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| Path::new(&home).join(USER_DATA_DIR))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_image_space_adds_every_readable_directory() -> std::io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("crownsettings-images-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let images = root.join("images/lineage-mainline");
        let staging = root.join("staging");
        fs::create_dir_all(&images)?;
        fs::create_dir_all(&staging)?;
        fs::write(images.join("system.img"), vec![0u8; 3000])?;
        fs::write(staging.join("vendor.zip"), vec![0u8; 700])?;
        let missing = root.join("missing");

        assert_eq!(
            total_size([root.join("images").as_path(), &staging, &missing]),
            Some(3700)
        );
        assert_eq!(total_size([missing.as_path()]), None);

        fs::remove_dir_all(&root)
    }
}
