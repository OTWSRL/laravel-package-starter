//! Tells Cargo to build again when a migration is added, renamed or removed.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
