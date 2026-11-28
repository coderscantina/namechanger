//! Workspace tasks behind `cargo xtask`: fixtures and the composition benchmark. The fixture generator is a library too, so tests in
//! other crates can write a set into a temp dir.

pub mod bench;
pub mod fixtures;
pub mod locales;
