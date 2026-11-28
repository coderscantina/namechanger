//! The `namechanger` command. Filled in by milestone 07.

fn main() {
    println!(
        "{} {}",
        namechanger_core::product::CLI,
        env!("CARGO_PKG_VERSION")
    );
}
