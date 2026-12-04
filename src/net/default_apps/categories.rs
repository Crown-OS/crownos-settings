//! The groups of MIME types that the Default Apps page shows as one choice
//! each. One choice sets every type in its group.

use crownui::kit::icons;

pub struct AppCategory {
    pub title: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    /// The types that the chosen app gets. The first type tells which app is
    /// the default now.
    pub mime_types: &'static [&'static str],
    /// An app that opens one of these types is offered for the group.
    pub offered_for: &'static [&'static str],
    /// Prefixes such as `image/`: an app that opens a type under one is
    /// offered, and gets each such type that it opens.
    pub families: &'static [&'static str],
}

impl AppCategory {
    pub fn offers(&self, mime_type: &str) -> bool {
        self.offered_for.contains(&mime_type) || self.in_family(mime_type)
    }

    pub fn in_family(&self, mime_type: &str) -> bool {
        self.families
            .iter()
            .any(|family| mime_type.starts_with(family))
    }
}

const WEB_PAGES: &[&str] = &[
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "application/xhtml+xml",
];
const FOLDERS: &[&str] = &["inode/directory"];
const EMAIL: &[&str] = &["x-scheme-handler/mailto"];
const PLAIN_TEXT: &[&str] = &["text/plain"];
const CODE: &[&str] = &[
    "text/x-python",
    "text/css",
    "text/javascript",
    "application/javascript",
    "application/x-javascript",
    "application/typescript",
    "application/json",
    "text/rust",
    "text/x-csrc",
    "text/x-chdr",
    "text/x-c++src",
    "text/x-c++hdr",
    "text/x-csharp",
    "text/x-java",
    "text/x-go",
    "text/x-kotlin",
    "text/x-scala",
    "text/x-lua",
    "text/x-haskell",
    "text/x-elixir",
    "text/x-erlang",
    "text/x-ocaml",
    "text/x-nim",
    "text/x-nix",
    "text/x-shellscript",
    "application/x-shellscript",
    "application/x-php",
    "application/x-ruby",
    "application/x-perl",
    "application/vnd.dart",
    "application/sql",
    "application/toml",
    "application/yaml",
    "application/x-yaml",
    "application/xml",
    "text/xml",
    "text/markdown",
    "text/x-makefile",
    "text/x-cmake",
    "text/x-dockerfile",
    "text/x-patch",
];
const DOCUMENTS: &[&str] = &["application/pdf", "application/epub+zip", "image/vnd.djvu"];
const OFFICE_DOCUMENTS: &[&str] = &[
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.oasis.opendocument.text",
    "application/msword",
    "application/rtf",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.oasis.opendocument.spreadsheet",
    "application/vnd.ms-excel",
    "text/csv",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.oasis.opendocument.presentation",
    "application/vnd.ms-powerpoint",
];
const IMAGES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/svg+xml",
    "image/tiff",
    "image/avif",
    "image/heif",
    "image/jxl",
];
const VIDEOS: &[&str] = &[
    "video/mp4",
    "video/webm",
    "video/matroska",
    "video/x-matroska",
    "video/quicktime",
    "video/vnd.avi",
    "video/x-msvideo",
    "video/mpeg",
    "video/ogg",
];
const MUSIC: &[&str] = &[
    "audio/mpeg",
    "audio/flac",
    "audio/ogg",
    "audio/vnd.wave",
    "audio/x-wav",
    "audio/mp4",
    "audio/aac",
    "audio/x-opus+ogg",
    "audio/x-vorbis+ogg",
];
const ARCHIVES: &[&str] = &[
    "application/zip",
    "application/x-tar",
    "application/gzip",
    "application/x-compressed-tar",
    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-rar",
    "application/x-xz",
    "application/x-xz-compressed-tar",
    "application/x-bzip2",
    "application/zstd",
    "application/x-zstd-compressed-tar",
];

/// The groups for apps, in the order the page shows them.
pub static APPS: &[AppCategory] = &[
    AppCategory {
        title: "Web browser",
        description: "Opens links and web pages",
        icon: icons::GLOBE,
        mime_types: WEB_PAGES,
        offered_for: &["x-scheme-handler/http", "x-scheme-handler/https"],
        families: &[],
    },
    AppCategory {
        title: "File manager",
        description: "Opens folders",
        icon: icons::FOLDER,
        mime_types: FOLDERS,
        offered_for: FOLDERS,
        families: &[],
    },
    AppCategory {
        title: "Email",
        description: "Opens email links",
        icon: icons::MAIL,
        mime_types: EMAIL,
        offered_for: EMAIL,
        families: &[],
    },
];

/// The groups for kinds of file, in the order the page shows them.
pub static FILES: &[AppCategory] = &[
    AppCategory {
        title: "Text files",
        description: "Plain text and notes",
        icon: icons::FILE_TEXT,
        mime_types: PLAIN_TEXT,
        offered_for: PLAIN_TEXT,
        families: &[],
    },
    AppCategory {
        title: "Code files",
        description: "Python, JavaScript, CSS, Rust, JSON and other code",
        icon: icons::FILE_CODE,
        mime_types: CODE,
        offered_for: CODE,
        families: &[],
    },
    AppCategory {
        title: "Documents",
        description: "PDF and e-books",
        icon: icons::FILE,
        mime_types: DOCUMENTS,
        offered_for: DOCUMENTS,
        families: &[],
    },
    AppCategory {
        title: "Office files",
        description: "Word, Excel, PowerPoint and OpenDocument files",
        icon: icons::FILE_SPREADSHEET,
        mime_types: OFFICE_DOCUMENTS,
        offered_for: OFFICE_DOCUMENTS,
        families: &[],
    },
    AppCategory {
        title: "Images",
        description: "Photos, screenshots and other pictures",
        icon: icons::FILE_IMAGE,
        mime_types: IMAGES,
        offered_for: IMAGES,
        families: &["image/"],
    },
    AppCategory {
        title: "Videos",
        description: "Movies and video clips",
        icon: icons::FILE_VIDEO_CAMERA,
        mime_types: VIDEOS,
        offered_for: VIDEOS,
        families: &["video/"],
    },
    AppCategory {
        title: "Music",
        description: "Songs and other audio",
        icon: icons::FILE_MUSIC,
        mime_types: MUSIC,
        offered_for: MUSIC,
        families: &["audio/"],
    },
    AppCategory {
        title: "Archives",
        description: "ZIP, TAR, 7z, RAR and other compressed files",
        icon: icons::FILE_ARCHIVE,
        mime_types: ARCHIVES,
        offered_for: ARCHIVES,
        families: &[],
    },
];

/// Every group: the apps, then the kinds of file.
pub fn all_categories() -> impl Iterator<Item = &'static AppCategory> {
    APPS.iter().chain(FILES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_group_has_a_type_and_offers_its_first_type() {
        for category in all_categories() {
            let first = category.mime_types.first();
            assert!(
                first.is_some_and(|first| category.offers(first)),
                "{}",
                category.title
            );
        }
    }

    #[test]
    fn a_family_takes_types_that_the_list_does_not_name() {
        let images = FILES.iter().find(|category| category.title == "Images");
        assert!(images.is_some_and(|images| images.offers("image/x-portable-pixmap")));
        assert!(images.is_some_and(|images| !images.offers("video/mp4")));
    }
}
