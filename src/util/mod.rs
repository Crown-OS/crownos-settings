//! Small pieces with no home in the layered stack — see [`crate`].

pub mod affine;
#[cfg(test)]
pub mod alloc_count;
pub mod bento;
pub mod bridge;
pub mod browser;
pub mod byte_size;
pub mod clock;
pub mod deadline;
pub mod desktop_apps;
pub mod follow_watch;
pub mod home;
pub mod jpeg;
pub mod lucide;
pub mod markdown;
pub mod os_release;
pub mod persist;
pub mod pixmap;
pub mod pkexec;
pub mod qr;
pub mod signal;
pub mod strict_section;
pub mod texture;
pub mod theme;
pub mod tree_size;
pub mod worker;
pub mod xdg_dirs;
