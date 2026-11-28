//! Workspace tasks behind `cargo xtask`: fixtures, the composition benchmark and the release
//! gate's measures. The fixture generator is a library too, so tests in other crates can write
//! a set into a temp dir.

mod app_probe;
pub mod bench;
pub mod fixtures;
pub mod locales;
pub mod targets;
