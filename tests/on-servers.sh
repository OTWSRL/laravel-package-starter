#!/bin/sh
# The Rust tests on PostgreSQL, MySQL and MariaDB, one after another: ./tests/on-servers.sh [what `cargo test` takes]
# It asks for the servers of tests/databases.yml, and makes and drops its own database on each.
set -eu
unset CDPATH
cd "$(dirname "$0")/.."

ask() {
    server=$1
    shift
    case "$server" in
        postgres) docker exec "site-notices-tests-$server-1" psql -U postgres -v ON_ERROR_STOP=1 -qAtc "$*" ;;
        mysql | mariadb) docker exec "site-notices-tests-$server-1" "$server" -uroot -N -B -e "$*" ;;
    esac
}
# The database of the tests, the copies of it that the framework makes for tests that run side by side, and those that one
# test has to itself.
drop_all() {
    for server in postgres mysql mariadb; do
        case "$server" in
            postgres) databases='SELECT datname FROM pg_database' ;;
            *) databases='SHOW DATABASES' ;;
        esac
        for name in $(ask "$server" "$databases" 2>/dev/null); do
            case "$name" in
                site_notices_*) ask "$server" "DROP DATABASE IF EXISTS $name" >/dev/null 2>&1 || true ;;
            esac
        done
    done
}

for server in "postgres 5432 54931" "mysql 3306 33931" "mariadb 3306 33932"; do
    set -- $server -- "$@"
    listens=$(docker port "site-notices-tests-$1-1" "$2" 2>/dev/null || true)
    if [ "$listens" != "127.0.0.1:$3" ]; then
        echo "The test database $1 isn't running. Start all three with:" >&2
        echo "  docker compose -f tests/databases.yml up -d --wait" >&2
        echo "and remove them when you are done with:" >&2
        echo "  docker compose -f tests/databases.yml down --volumes" >&2
        exit 1
    fi
    shift 4
done
trap drop_all EXIT
trap 'exit 130' INT TERM
drop_all
for at in "postgres 54931" "mysql 33931" "mariadb 33932"; do
    server=${at% *}
    printf '\n== Rust tests on %s\n' "$server"
    ask "$server" "CREATE DATABASE site_notices_tests"
    user=root
    [ "$server" = postgres ] && user=postgres
    SITE_NOTICES_TEST_DATABASE_URL="$server://$user@127.0.0.1:${at#* }/site_notices_tests" \
        cargo test --locked -p laravel-site-notices "$@"
done
