//! The root view, and the only places that know a page can be switched.

#[cfg(test)]
mod activation_tests;
#[cfg(test)]
mod android_tests;
#[cfg(test)]
mod fixtures;
mod navigation;
#[cfg(test)]
mod profile;
mod root;
mod search;
#[cfg(test)]
mod tests;
mod theme;
mod window;

pub use navigation::Navigation;
pub use root::root;
pub use window::window_config;
