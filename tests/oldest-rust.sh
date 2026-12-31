#!/bin/sh
# Builds the package with the oldest Rust that Cargo.toml promises: ./tests/oldest-rust.sh
#
# You write and test with the newest one, which takes things that the oldest doesn't know yet. The number stands in
# Cargo.toml alone: with --which this only says it, and .github/workflows/ci.yml installs that version.
set -eu
unset CDPATH
cd "$(dirname "$0")/.."
oldest=$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)
: "${oldest:?Cargo.toml has no rust-version}"
# `1.99` promises its first version, and rustup takes it for its last.
case "$oldest" in *.*.*) ;; *) oldest=$oldest.0 ;; esac
if [ "${1:-}" = --which ]; then
    echo "$oldest"
    exit
fi
# It says what is missing and installs nothing: what is on this machine is for you to decide.
if ! RUSTUP_AUTO_INSTALL=0 rustup run "$oldest" rustc --version; then
    echo "Cargo.toml promises that the package builds with Rust $oldest, and this machine doesn't have it. Install it with:" >&2
    echo "  rustup toolchain install $oldest --profile minimal" >&2
    exit 1
fi
# With `site`, since the package names no database and doesn't build alone.
rustup run "$oldest" cargo check --workspace --locked
# starter
(cd handbook-samples && rustup run "$oldest" cargo check --workspace --locked)
# /starter
