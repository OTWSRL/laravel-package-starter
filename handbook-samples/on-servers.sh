#!/bin/sh
# The samples' tests on PostgreSQL, MySQL and MariaDB: ./handbook-samples/on-servers.sh
# It asks for the servers of the starter's tests/databases.yml, and makes and drops its own database on each.
set -eu
unset CDPATH
cd "$(dirname "$0")"

ask() {
    case "$1" in
        postgres) docker exec "site-notices-tests-$1-1" psql -U postgres -v ON_ERROR_STOP=1 -qAtc "$2" ;;
        *) docker exec "site-notices-tests-$1-1" "$1" -uroot -N -B -e "$2" ;;
    esac
}
# The copies that the framework makes for tests that run side by side begin with the same name.
drop_all() {
    for server in postgres mysql mariadb; do
        names="SELECT schema_name FROM information_schema.schemata WHERE schema_name LIKE 'handbook\_samples%'"
        [ "$server" = postgres ] && names="SELECT datname FROM pg_database WHERE datname LIKE 'handbook\_samples%'"
        for name in $(ask "$server" "$names"); do
            ask "$server" "DROP DATABASE IF EXISTS $name" >/dev/null
        done
    done
}

drop_all
trap drop_all EXIT
trap 'exit 130' INT TERM
for at in "postgres postgres 54931" "mysql root 33931" "mariadb root 33932"; do
    set -- $at
    printf '\n== The handbook'"'"'s samples on %s\n' "$1"
    ask "$1" "CREATE DATABASE handbook_samples"
    HANDBOOK_TEST_DATABASE_URL="$1://$2@127.0.0.1:$3/handbook_samples" cargo test --locked
done
