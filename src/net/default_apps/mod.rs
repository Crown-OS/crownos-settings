//! The apps that open links, folders and each kind of file. A choice is one
//! group of MIME types, as [`categories`] lists them, and it goes into the
//! user's `mimeapps.list`, which every XDG app reads.

mod categories;
mod entries;
mod mimeapps;

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};

use categories::all_categories;
pub use categories::{APPS, AppCategory, FILES};
use entries::{DesktopEntry, find_entry, installed_entries};
use mimeapps::{MimeApps, write_user_defaults};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppChoice {
    pub desktop_id: String,
    pub name: String,
}

/// The apps offered for one group, by name, and which of them is the default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryChoices {
    pub apps: Vec<AppChoice>,
    pub current: Option<usize>,
}

/// The choices for every group, by group title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefaultApps(HashMap<&'static str, CategoryChoices>);

impl DefaultApps {
    /// Reads the installed apps and the association files. Blocking.
    pub fn read() -> Self {
        let entries = installed_entries();
        let installed: HashSet<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        let representative_types: HashSet<&str> = all_categories()
            .filter_map(|category| category.mime_types.first().copied())
            .collect();
        let mime_apps = MimeApps::load(&representative_types);
        let choices = all_categories()
            .map(|category| {
                let current = category.mime_types.first().and_then(|mime_type| {
                    mime_apps.default_for(mime_type, |id| installed.contains(id))
                });
                (category.title, choices_for(category, &entries, current))
            })
            .collect();
        Self(choices)
    }

    pub fn choices(&self, category: &AppCategory) -> Option<&CategoryChoices> {
        self.0.get(category.title)
    }
}

/// Reads the choices on the blocking pool.
pub async fn read_default_apps() -> DefaultApps {
    tokio::task::spawn_blocking(DefaultApps::read)
        .await
        .unwrap_or_default()
}

/// Makes the app `desktop_id` the default for each type in `category`, and
/// for each other type of the group's families that the app opens.
pub async fn set_default(category: &'static AppCategory, desktop_id: String) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let entry = find_entry(&desktop_id).context("That app is no longer installed")?;
        let family_types = entry
            .mime_types
            .iter()
            .map(String::as_str)
            .filter(|mime_type| category.in_family(mime_type));
        let mut mime_types: Vec<&str> = category.mime_types.to_vec();
        for mime_type in family_types {
            if !mime_types.contains(&mime_type) {
                mime_types.push(mime_type);
            }
        }
        let defaults: Vec<(&str, &str)> = mime_types
            .into_iter()
            .map(|mime_type| (mime_type, entry.id.as_str()))
            .collect();
        write_user_defaults(&defaults)
    })
    .await?
}

/// The visible apps that open a type of `category`, by name, and the current
/// default even when it is hidden from menus.
fn choices_for(
    category: &AppCategory,
    entries: &[DesktopEntry],
    current: Option<&str>,
) -> CategoryChoices {
    let mut apps: Vec<AppChoice> = entries
        .iter()
        .filter(|entry| {
            Some(entry.id.as_str()) == current
                || (!entry.no_display
                    && entry
                        .mime_types
                        .iter()
                        .any(|mime_type| category.offers(mime_type)))
        })
        .map(|entry| AppChoice {
            desktop_id: entry.id.clone(),
            name: entry.name.clone(),
        })
        .collect();
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    let current = current.and_then(|id| apps.iter().position(|app| app.desktop_id == id));
    CategoryChoices { apps, current }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, mime_types: &[&str], no_display: bool) -> DesktopEntry {
        DesktopEntry {
            id: id.to_owned(),
            name: name.to_owned(),
            mime_types: mime_types
                .iter()
                .map(|&mime_type| mime_type.to_owned())
                .collect(),
            no_display,
        }
    }

    #[test]
    fn apps_that_open_the_group_are_offered_by_name() {
        let images = &FILES[4];
        let entries = [
            entry("viewer.desktop", "viewer", &["image/x-tga"], false),
            entry("paint.desktop", "Paint", &["image/png"], false),
            entry("player.desktop", "Player", &["video/mp4"], false),
            entry("thumbs.desktop", "Thumbs", &["image/png"], true),
        ];
        let choices = choices_for(images, &entries, Some("viewer.desktop"));
        let names: Vec<&str> = choices.apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["Paint", "viewer"]);
        assert_eq!(choices.current, Some(1));
    }

    #[test]
    fn a_hidden_default_is_still_shown() {
        let entries = [entry("files.desktop", "Files", &["inode/directory"], true)];
        let choices = choices_for(&APPS[1], &entries, Some("files.desktop"));
        assert_eq!(choices.current, Some(0));
    }
}
