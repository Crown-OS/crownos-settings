//! Which app opens a MIME type, by the XDG MIME Applications spec, and the
//! edit that changes the user's choice in `$XDG_CONFIG_HOME/mimeapps.list`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::util::xdg_dirs::{config_dirs, data_dirs, desktop_names};

const LIST_NAME: &str = "mimeapps.list";
const CACHE_NAME: &str = "mimeinfo.cache";
const APPLICATIONS_DIR: &str = "applications";
const DEFAULT_GROUP: &str = "Default Applications";
const ADDED_GROUP: &str = "Added Associations";
const REMOVED_GROUP: &str = "Removed Associations";
const CACHE_GROUP: &str = "MIME Cache";
const CONFIG_DIR_MODE: u32 = 0o700;

type DesktopIds = HashMap<String, Vec<String>>;

/// One `mimeapps.list` or `mimeinfo.cache`.
#[derive(Debug, Default)]
struct Associations {
    defaults: DesktopIds,
    added: DesktopIds,
    removed: DesktopIds,
}

/// Every association file, the most important first.
#[derive(Debug, Default)]
pub struct MimeApps {
    sources: Vec<Associations>,
}

impl MimeApps {
    /// Reads every file, and keeps only the types in `wanted`. Blocking.
    pub fn load(wanted: &HashSet<&str>) -> Self {
        let sources = association_paths()
            .iter()
            .filter_map(|path| fs::read_to_string(path).ok())
            .map(|text| parse(&text, wanted))
            .collect();
        Self { sources }
    }

    /// The app that opens `mime_type`: the first installed default, else the
    /// first installed association that no file removes before it.
    pub fn default_for(
        &self,
        mime_type: &str,
        is_installed: impl Fn(&str) -> bool,
    ) -> Option<&str> {
        let explicit = self
            .sources
            .iter()
            .filter_map(|source| source.defaults.get(mime_type))
            .flatten()
            .map(String::as_str)
            .find(|id| is_installed(id));
        explicit.or_else(|| {
            let mut removed: Vec<&str> = Vec::new();
            for source in &self.sources {
                removed.extend(
                    source
                        .removed
                        .get(mime_type)
                        .into_iter()
                        .flatten()
                        .map(String::as_str),
                );
                let associated = source
                    .added
                    .get(mime_type)
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .find(|id| !removed.contains(id) && is_installed(id));
                if associated.is_some() {
                    return associated;
                }
            }
            None
        })
    }
}

/// Makes each `(mime type, desktop ID)` pair a default of the user. Writes
/// `mimeapps.list` in the user's config directory, and also each desktop
/// specific list there, which would hide it otherwise. Blocking.
pub fn write_user_defaults(defaults: &[(&str, &str)]) -> Result<()> {
    let config_home = config_dirs()
        .into_iter()
        .next()
        .context("Could not find your config folder")?;
    DirBuilder::new()
        .recursive(true)
        .mode(CONFIG_DIR_MODE)
        .create(&config_home)
        .with_context(|| format!("Could not create {}", config_home.display()))?;
    let desktop_lists = desktop_names()
        .into_iter()
        .map(|desktop| config_home.join(format!("{desktop}-{LIST_NAME}")))
        .filter(|path| path.is_file());
    for path in std::iter::once(config_home.join(LIST_NAME)).chain(desktop_lists) {
        write_defaults_to(&path, defaults)?;
    }
    Ok(())
}

fn write_defaults_to(path: &Path, defaults: &[(&str, &str)]) -> Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(error).with_context(|| format!("Could not read {}", path.display()));
        }
    };
    let edited = with_defaults(&text, defaults);
    if edited == text {
        return Ok(());
    }
    let temporary = path.with_extension("list.crownsettings");
    fs::write(&temporary, edited)
        .and_then(|()| fs::rename(&temporary, path))
        .with_context(|| format!("Could not save {}", path.display()))
}

/// The lists in each config directory, then the lists and the cache in each
/// applications directory. A desktop-specific list comes before the plain
/// one in the same directory.
fn association_paths() -> Vec<PathBuf> {
    let list_names: Vec<String> = desktop_names()
        .iter()
        .map(|desktop| format!("{desktop}-{LIST_NAME}"))
        .chain([LIST_NAME.to_owned()])
        .collect();
    let lists_in = |directory: PathBuf| {
        list_names
            .iter()
            .map(move |name| directory.join(name))
            .collect::<Vec<_>>()
    };
    let config_lists = config_dirs().into_iter().flat_map(lists_in);
    let data_lists = data_dirs().into_iter().flat_map(|directory| {
        let applications = directory.join(APPLICATIONS_DIR);
        let cache = applications.join(CACHE_NAME);
        lists_in(applications).into_iter().chain([cache])
    });
    config_lists.chain(data_lists).collect()
}

fn parse(text: &str, wanted: &HashSet<&str>) -> Associations {
    let mut associations = Associations::default();
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            group = name;
            continue;
        }
        let Some((mime_type, ids)) = key_and_value(line) else {
            continue;
        };
        let target = match group {
            DEFAULT_GROUP => &mut associations.defaults,
            ADDED_GROUP | CACHE_GROUP => &mut associations.added,
            REMOVED_GROUP => &mut associations.removed,
            _ => continue,
        };
        if !wanted.contains(mime_type) {
            continue;
        }
        let listed = target.entry(mime_type.to_owned()).or_default();
        for id in ids.split(';').map(str::trim).filter(|id| !id.is_empty()) {
            if !listed.iter().any(|known| known == id) {
                listed.push(id.to_owned());
            }
        }
    }
    associations
}

/// `text` with each `(mime type, desktop ID)` pair set in its
/// `[Default Applications]` section. Each other section, key and comment
/// stays. A missing key goes to the end of the section, and a missing
/// section to the end of the file.
fn with_defaults(text: &str, defaults: &[(&str, &str)]) -> String {
    let header = format!("[{DEFAULT_GROUP}]");
    let mut lines: Vec<Cow<str>> = text.lines().map(Cow::Borrowed).collect();
    let header_index = match lines.iter().position(|line| line.trim() == header) {
        Some(index) => index,
        None => {
            if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                lines.push(Cow::Borrowed(""));
            }
            lines.push(Cow::Owned(header));
            lines.len() - 1
        }
    };
    let section_end = lines[header_index + 1..]
        .iter()
        .position(|line| line.trim_start().starts_with('['))
        .map_or(lines.len(), |offset| header_index + 1 + offset);
    let section = header_index + 1..section_end;

    let mut missing_lines = Vec::new();
    for &(mime_type, desktop_id) in defaults {
        let entry = Cow::Owned(format!("{mime_type}={desktop_id}"));
        let existing = section
            .clone()
            .find(|&index| key_and_value(&lines[index]).is_some_and(|(key, _)| key == mime_type));
        match existing {
            Some(index) => lines[index] = entry,
            None => missing_lines.push(entry),
        }
    }
    let insert_index = section
        .clone()
        .rev()
        .find(|&index| !lines[index].trim().is_empty())
        .map_or(section.start, |index| index + 1);
    lines.splice(insert_index..insert_index, missing_lines);

    let mut edited = lines.join("\n");
    edited.push('\n');
    edited
}

fn key_and_value(line: &str) -> Option<(&str, &str)> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(texts: &[&str]) -> MimeApps {
        let wanted = HashSet::from(["text/plain", "image/png"]);
        MimeApps {
            sources: texts.iter().map(|text| parse(text, &wanted)).collect(),
        }
    }

    #[test]
    fn the_first_installed_default_wins() {
        let apps = sources(&[
            "[Default Applications]\ntext/plain=gone.desktop;editor.desktop;\n",
            "[Default Applications]\ntext/plain=other.desktop\n",
        ]);
        let installed = |id: &str| id != "gone.desktop";
        assert_eq!(
            apps.default_for("text/plain", installed),
            Some("editor.desktop")
        );
    }

    #[test]
    fn without_a_default_the_first_association_that_stays_wins() {
        let apps = sources(&[
            "[Removed Associations]\nimage/png=viewer.desktop\n",
            "[MIME Cache]\nimage/png=viewer.desktop;paint.desktop;\n",
        ]);
        assert_eq!(
            apps.default_for("image/png", |_| true),
            Some("paint.desktop")
        );
        assert_eq!(apps.default_for("text/plain", |_| true), None);
    }

    #[test]
    fn types_not_wanted_are_not_kept() {
        let apps = sources(&["[Default Applications]\nvideo/mp4=player.desktop\n"]);
        assert_eq!(apps.default_for("video/mp4", |_| true), None);
    }

    #[test]
    fn an_empty_file_gets_the_section() {
        let edited = with_defaults("", &[("text/plain", "editor.desktop")]);
        assert_eq!(
            edited,
            "[Default Applications]\ntext/plain=editor.desktop\n"
        );
    }

    #[test]
    fn other_sections_keys_and_comments_stay() {
        let text = "[Added Associations]\ntext/html=a.desktop;\n\n[Default Applications]\n# keep\ntext/plain=old.desktop\nimage/png=viewer.desktop\n\n[Removed Associations]\nvideo/mp4=b.desktop\n";
        let edited = with_defaults(
            text,
            &[("text/plain", "new.desktop"), ("text/css", "new.desktop")],
        );
        assert_eq!(
            edited,
            "[Added Associations]\ntext/html=a.desktop;\n\n[Default Applications]\n# keep\ntext/plain=new.desktop\nimage/png=viewer.desktop\ntext/css=new.desktop\n\n[Removed Associations]\nvideo/mp4=b.desktop\n"
        );
    }

    #[test]
    fn setting_the_same_defaults_twice_changes_nothing() {
        let defaults = [("image/png", "viewer.desktop")];
        let once = with_defaults("[Added Associations]\nimage/png=a.desktop;", &defaults);
        assert_eq!(with_defaults(&once, &defaults), once);
    }
}
