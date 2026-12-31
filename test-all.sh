#!/bin/sh
# Everything, in one command: ./test-all.sh
# It stops at the first failure and exits with that step's status.
#
# ./test-all.sh --quick runs what needs no Docker and no browser: format, lint, the Rust tests on SQLite, and what the
# crate would publish. Run it before each push, and the whole script before each release.
#
# The whole script then builds with the oldest Rust that Cargo.toml promises, runs the same Rust tests on PostgreSQL, MySQL
# and MariaDB, and the browser tests in Chromium, Firefox and WebKit. It needs that Rust (tests/oldest-rust.sh says how to
# get it), the servers of tests/databases.yml, which it never starts or stops, and the browsers of `npx playwright install`.
set -eu
# A shell that sets this would send `cd` to another folder of the same name.
unset CDPATH
# Nothing a shell exported under this name plays a part.
unset ADMIN_TEST_DATABASE_URL
cd "$(dirname "$0")"
quick=
case "${1:-}" in
    '') ;;
    --quick) quick=1 ;;
    *)
        echo "usage: ./test-all.sh [--quick]" >&2
        exit 2
        ;;
esac

step() { printf '\n== %s\n' "$1"; }

step "The lock file holds one version of the framework"
# With two of them nothing compiles, and the compiler's words don't say why.
if [ "$(grep -c '^name = "laravel-rust"$' Cargo.lock)" != 1 ]; then
    echo "Cargo.lock holds more than one laravel-rust. Move them to the one that the admin asks for:" >&2
    echo "  cargo tree -d    # says which there are, and who asks for them" >&2
    echo "  cargo update -p laravel-rust@<the other> --precise <the admin's>" >&2
    exit 1
fi

step "Format and lint"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings

step "Rust tests on SQLite"
cargo test --workspace --locked

step "What the crate would publish"
packed=$(cargo package --list --allow-dirty --offline)
printf '%s\n' "$packed" | while IFS= read -r file; do
    # Cargo writes these three itself.
    case "$file" in .cargo_vcs_info.json | Cargo.toml.orig | Cargo.lock) continue ;; esac
    if ! git ls-files --error-unmatch -- "$file" >/dev/null 2>&1; then
        echo "The crate would publish $file, which git doesn't keep." >&2
        exit 1
    fi
done
git ls-files -- src database/migrations resources build.rs | while IFS= read -r file; do
    if ! printf '%s\n' "$packed" | grep -qxF -- "$file"; then
        echo "The crate would be published without $file." >&2
        exit 1
    fi
done

# starter
step "The handbook's samples"
(
    cd handbook-samples
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --workspace --locked
)
# The pages are kept in another repository. With HANDBOOK_PAGES, the folder of their Markdown, each sample on them is
# held against the code it was taken from.
if [ -n "${HANDBOOK_PAGES:-}" ]; then
    ./handbook-samples/check.py "$HANDBOOK_PAGES"
else
    echo "HANDBOOK_PAGES isn't set: the handbook's pages weren't compared with these samples."
fi
# /starter

if [ -n "$quick" ]; then
    printf '\nQuick: the oldest Rust, the three database servers and the browsers were left out.\n'
    exit 0
fi

step "The oldest Rust that Cargo.toml promises"
./tests/oldest-rust.sh

# starter
step "A copy with another name"
./tools/test-rename.sh
# /starter

./tests/on-servers.sh

# starter
./handbook-samples/on-servers.sh
if [ -n "${HANDBOOK_PAGES:-}" ]; then
    step "The two pages of the handbook that are followed step by step"
    ./handbook-samples/follow.py "$HANDBOOK_PAGES" first-package
    ./handbook-samples/follow.py "$HANDBOOK_PAGES" starter
fi
# /starter

step "Browser tests in Chromium, Firefox and WebKit"
npm ci --no-audit --no-fund
npx tsc --noEmit
E2E_ENGINES=all npx playwright test

printf '\nAll checks passed.\n'
