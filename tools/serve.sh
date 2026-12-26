#!/bin/sh
# Starts the example site with a new database, on http://127.0.0.1:8931:
#
#   read -rs SITE_PASSWORD && export SITE_PASSWORD     # type a password of your own: nothing of it is shown
#   ./tools/serve.sh
#
# The admin is at /admin, for these accounts, each with that password: administrator@example.test,
# editor@example.test, contributor@example.test and subscriber@example.test.
#
# It empties the database it runs on. So it takes no address of one: it runs on an SQLite file of its own, in the
# folder .run, with settings of its own, and with none of the shell's variables. A DATABASE_URL that a shell exports
# would win over any settings file.
set -eu
# A shell that sets this would send `cd` to another folder of the same name.
unset CDPATH
cd "$(dirname "$0")/.."
root=$(pwd)
port=8931

if [ -z "${SITE_PASSWORD:-}" ]; then
    echo "Choose a password for the example accounts. Run this line, type it, and start this script again:" >&2
    echo "  read -rs SITE_PASSWORD && export SITE_PASSWORD" >&2
    exit 2
fi

# Cargo says where it put the program. A path written here is wrong as soon as a setting of cargo's names another one.
report=$(mktemp)
cargo build --locked -p site-notices-site --message-format=json-render-diagnostics > "$report"
program=$(python3 -c 'import json, sys
for line in open(sys.argv[1], encoding="utf-8"):
    built = json.loads(line)
    if built.get("target", {}).get("name") == "site-notices-site" and built.get("executable"):
        print(built["executable"])' "$report")
rm -f "$report"

rm -rf "$root/.run"
mkdir -p "$root/.run/storage/app"
cd "$root/.run"
ln -s ../site/resources resources
cat > .env <<ENV
APP_NAME="Example"
APP_ENV=local
APP_KEY=
APP_DEBUG=true
APP_URL=http://127.0.0.1:$port
ADMIN_NAME="Example"
LOG_CHANNEL=stderr
DB_CONNECTION=sqlite
DATABASE_URL=sqlite://storage/app/site.sqlite?mode=rwc
SESSION_DRIVER=database
CACHE_STORE=database
QUEUE_CONNECTION=database
MAIL_MAILER=log
MAIL_FROM_ADDRESS=site@example.test
ENV

site() {
    env -i PATH="$PATH" HOME="$HOME" SITE_PASSWORD="$SITE_PASSWORD" "$program" "$@"
}
site key:generate
site migrate --force
site site:seed
echo "http://127.0.0.1:$port/admin"
exec env -i PATH="$PATH" HOME="$HOME" "$program" serve --host 127.0.0.1 --port "$port"
