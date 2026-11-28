//! Product names, kept in one place so a rename stays cheap (decision 0010).

/// The product name shown in windows, menus and messages.
pub const NAME: &str = "NameChanger";
/// The macOS bundle identifier, also the data dir name on macOS.
pub const BUNDLE_ID: &str = "com.coderscantina.namechanger";
/// The command line binary, also the data dir name under `$XDG_DATA_HOME` on Linux.
pub const CLI: &str = "namechanger";
/// The source repository.
pub const REPOSITORY: &str = "https://github.com/coderscantina/namechanger";
