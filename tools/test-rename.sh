#!/bin/sh
# Renames a copy of this package, and runs the copy's own quick check: ./tools/test-rename.sh
set -eu
unset CDPATH
cd "$(dirname "$0")/.."
root=$(pwd)
place=$(mktemp -d)
trap 'rm -rf "$place"' EXIT
trap 'exit 130' INT TERM

if said=$(cp -R tools src "$place/" && "$place/tools/rename" laravel-rows row rows --by Somebody 2>&1); then
    echo "tools/rename took a name that a type of the package has already." >&2
    exit 1
fi
case "$said" in
    *"\`Row\` is a type that this package uses already"*) ;;
    *) echo "tools/rename refused for another reason: $said" >&2; exit 1 ;;
esac
rm -rf "$place/tools" "$place/src"

copy="$place/laravel-opening-hours"
mkdir "$copy"
# What git keeps, and what is new and not ignored.
git ls-files -co --exclude-standard | while IFS= read -r file; do
    [ -f "$file" ] || continue
    mkdir -p "$copy/$(dirname "$file")"
    cp -p "$file" "$copy/$file"
done
# Where cargo finds the admin: beside the copy, as beside this one, and as a cargo setting of this folder says.
[ ! -d "$root/../laravel-admin-rust" ] || ln -s "$root/../laravel-admin-rust" "$place/laravel-admin-rust"
[ ! -d .cargo ] || cp -R .cargo "$copy/"

cd "$copy"
git init -q -b main
./tools/rename laravel-opening-hours "opening hour" "opening hours" --by "Somebody Else"
git add -A
grep -qx 'Copyright 20[0-9]* Somebody Else' NOTICE
grep -q 'an opening hour' README.md
if grep -rn 'a opening hour' --include='*.rs' --include='*.md' src tests README.md AGENTS.md; then
    exit 1
fi
# In any spelling, a backslash in it too: a script that drops databases by the old name would drop somebody else's.
if git grep -niE 'site.{0,2}notice'; then
    echo "tools/rename left the starter's name in the copy." >&2
    exit 1
fi
# What is built already is used again, unless a cargo setting names a place of its own.
[ -n "${CARGO_TARGET_DIR:-}" ] || [ -d .cargo ] || export CARGO_TARGET_DIR="$root/target"
./test-all.sh --quick
