//! The application entries under the XDG data directories, with the MIME
//! types that each one opens.

use std::collections::HashSet;
use std::path::PathBuf;

const APPLICATIONS_DIR: &str = "applications";
const DESKTOP_EXTENSION: &str = "desktop";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The file name, which `mimeapps.list` names the entry by.
    pub id: String,
    pub name: String,
    pub mime_types: Vec<String>,
    /// Left out of menus and pickers, but it can still open files.
    pub no_display: bool,
}

/// Every application entry. The first directory that has an ID decides, so
/// the user's own copy, or a `Hidden` one, masks the system entry.
pub fn installed_entries() -> Vec<DesktopEntry> {
    let mut seen_ids = HashSet::new();
    let mut entries = Vec::new();
    for directory in application_dirs() {
        let Ok(files) = std::fs::read_dir(&directory) else {
            continue;
        };
        for file in files.filter_map(Result::ok) {
            let path = file.path();
            if path
                .extension()
                .is_none_or(|extension| extension != DESKTOP_EXTENSION)
            {
                continue;
            }
            let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !seen_ids.insert(id.to_owned()) {
                continue;
            }
            let parsed = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| parse_entry(id, &text));
            entries.extend(parsed);
        }
    }
    entries
}

/// The installed entry with the ID `id`, read again from the disk.
pub fn find_entry(id: &str) -> Option<DesktopEntry> {
    if id.contains('/') {
        return None;
    }
    application_dirs()
        .into_iter()
        .map(|directory| directory.join(id))
        .find(|path| path.is_file())
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| parse_entry(id, &text))
}

fn application_dirs() -> Vec<PathBuf> {
    crate::util::xdg_dirs::data_dirs()
        .into_iter()
        .map(|directory| directory.join(APPLICATIONS_DIR))
        .collect()
}

/// The entry in `text`, if it is an application that is not hidden.
fn parse_entry(id: &str, text: &str) -> Option<DesktopEntry> {
    let mut in_main_group = false;
    let mut name = None;
    let mut mime_types = Vec::new();
    let mut no_display = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_main_group = line == "[Desktop Entry]";
            continue;
        }
        let Some((field, value)) = line.split_once('=').filter(|_| in_main_group) else {
            continue;
        };
        let value = value.trim();
        match field.trim() {
            "Name" => name = Some(value.to_owned()),
            "MimeType" => {
                mime_types = value
                    .split(';')
                    .map(str::trim)
                    .filter(|mime_type| !mime_type.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "NoDisplay" => no_display = value == "true",
            "Type" if value != "Application" => return None,
            "Hidden" if value == "true" => return None,
            _ => {}
        }
    }
    Some(DesktopEntry {
        id: id.to_owned(),
        name: name?,
        mime_types,
        no_display,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_lists_its_mime_types() {
        let entry = parse_entry(
            "viewer.desktop",
            "[Desktop Entry]\nType=Application\nName=Viewer\nMimeType=image/png;image/jpeg;\n",
        );
        assert_eq!(
            entry.map(|entry| entry.mime_types),
            Some(vec!["image/png".to_owned(), "image/jpeg".to_owned()])
        );
    }

    #[test]
    fn hidden_entries_links_and_other_groups_are_left_out() {
        assert!(parse_entry("a.desktop", "[Desktop Entry]\nName=A\nHidden=true\n").is_none());
        assert!(parse_entry("a.desktop", "[Desktop Entry]\nType=Link\nName=A\n").is_none());
        assert!(parse_entry("a.desktop", "[Desktop Action new]\nName=A\n").is_none());
    }

    #[test]
    fn a_no_display_entry_is_kept_and_marked() {
        let entry = parse_entry("a.desktop", "[Desktop Entry]\nName=A\nNoDisplay=true\n");
        assert_eq!(entry.map(|entry| entry.no_display), Some(true));
    }
}
