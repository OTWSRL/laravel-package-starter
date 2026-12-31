# For whoever works on this package

It is a crate that adds screens to the admin panel for Laravel Rust. An application adds the crate and registers one
provider. Read this file whole before you change anything.

## Where things are

| Path | What it is |
| --- | --- |
| `src/lib.rs` | The provider: everything the package adds to the admin is registered here |
| `src/capability.rs` | The names of the capabilities |
| `src/writer.rs` | Who is asking, which records they may change, and what follows when an account is deleted |
| `src/site_notice.rs` | The model, and what the site reads |
| `src/screen.rs` | The list, the form, and how a record is added, saved and changed with others |
| `src/change.rs` | One change: its turn, its time limit, and what is tried again |
| `src/settings.rs`, `src/tell.rs` | The settings screen, and the job that sends mail |
| `src/config.rs`, `src/when.rs` | What comes from the environment, and time zones |
| `database/migrations/` | The tables. A migration that was released is never edited: add another one |
| `site/` | An example application, for trying it and for the browser tests. It isn't published |
| `tests/` | The tests: `roles`, `form`, `list`, `tell`, `queries`, `races`, `start`. The people and the browser that uses the screens are the admin's: `otwdesign_admin::testing`. In `common/`, `own.rs` has two people wait for each other |
| `e2e/` | The browser tests |

## The commands that prove the work

```sh
cargo check --workspace --all-targets   # does it build? A plain `cargo check` can't work, see below
cargo test                 # SQLite, seconds
./test-all.sh --quick      # format, lint, tests, and what the crate would publish. Before each push
./tests/oldest-rust.sh     # does it build with the oldest Rust that Cargo.toml promises? It says how to get that one
./tests/on-servers.sh      # the same tests on PostgreSQL, MySQL and MariaDB. It says how to start them
npx playwright test        # the browser tests, after `npm ci` and `npx playwright install chromium`
./test-all.sh              # all of it. Before each release
```

A plain `cargo check` or `cargo build` ends with errors about `DriverRow` in the framework's own code. This crate names no
database, since the application chooses one, and the framework doesn't build without. The tests and `site` name all of them,
so check these too.

Work isn't done while one of these fails. Show their output when you say that it is done.

## The rules

What the admin does by itself:

- It checks that somebody is signed in, may enter the admin, and holds the capability that `Resource::capability` names,
  before it asks this package anything.
- It checks each value against its field: that it is there, its length, that a choice is one of the choices. It hands on
  no value for a field that `fields` didn't give this person.
- It escapes everything it draws, and checks that a form came from its own page.

What is this package's to do:

1. **Which records.** A capability says what somebody may do, not to which records. Ask that in `find`, `update`, `bulk`
   and every other place that is given an id. A locked row in the list is what people see and protects nothing.
2. **Every change that a request asks for goes through `change::make`.** It is one transaction, it has a few seconds, and
   whoever sends a thousand of them waits for themselves. Where another change was in the way it is made again from its
   start, also where the database's word comes inside a library's error, and MariaDB's 1020 counts as one. Hand on the
   error of a change that came to nothing: the admin's page says what became of it, and what was typed or ticked stays. A
   request that makes several changes says itself what was done before one of them came to nothing: `why.said(..)`.
3. **Ask again inside the change.** A request waits for rows that others hold. Meanwhile a role can be taken away and a
   record can change. So in this order: hold the rows (`lock_for_update`), read who is asking (`Writer::now`), check that
   the record is still what the form showed (`seen`), check the rules, write. Read nothing before that without holding
   it. MySQL and MariaDB go on answering from the first such read, so a role that was taken meanwhile is still there.
4. **Hold several rows in one read, in the order of their keys.** Two changes that take them in different orders end each
   other.
5. **What may be there only once has a unique index.** Two changes at the same moment both look, find nothing, and add it.
6. **All of what was ticked, or none.** Look at every record before you change the first.
7. **Nothing slow inside a change.** No mail, no call to a service. Do it before, or queue a job: a job that is dispatched
   inside a change starts when the change is kept.
8. **A job reads everything again when it runs.** What was true when it was queued may be over.
9. **Four databases.** Use the schema and query builders. Raw SQL has to run on SQLite, PostgreSQL, MySQL and MariaDB.
10. **Queries don't grow with the rows.** `tests/queries.rs` counts them for one record and for many.
11. **Say what is wrong in a sentence the person can act on**, and put it beside its field with `Invalid::field`.
12. **No name of a company** in a table, a capability, an address, a setting or a text.

## Mistakes made most

- The capability is checked, and somebody else's record is changed by its id.
- `Access::can` is asked with what was true when the request arrived, inside a change that waited.
- A new field is in the form and not in `values()`, so an edit screen shows it empty and the next save empties it.
- A text column is longer in the form than in the table. MySQL refuses the save, or cuts the text.
- The mark of what the form showed (`seen`) is taken for a protection. A program leaves it out: test with `by_hand` too.
- A page has a view, and `include` in `Cargo.toml` or `build.rs` doesn't name its folder.
- `daily_at("07:00")` is taken for the time of the place. The scheduler knows UTC alone.
- A test passes with the protection taken out. Take it out once, and see the test fail.
- A test takes the first record's number for 1. On SQLite it is. A server's database is used by one test after another, and
  goes on counting: ask for the number, as `record` in `tests/common/mod.rs` does.
- A migration that was released is edited. Sites that ran it never run it again.
- A capability is added, and nobody has it: `admin:install` has to run after the update. Say so in the README.
- `Cargo.lock` has two versions of `laravel-rust`, and the compiler says that a trait isn't implemented.

## To change it

- **A field:** the migration (a new one, once the package was released), the model, `fields`, `values`, `Typed`, `add` and
  `save` in `src/screen.rs`, `record` in `tests/common/mod.rs`, then a test in `tests/form.rs`.
- **A bulk action:** `bulk_actions`, `Asked` and `several` in `src/screen.rs`, its capability in `capability`, then a test
  in `tests/roles.rs` for who may not.
- **A capability:** `src/capability.rs`, `register` in `src/lib.rs`, the table in `README.md`, a test in `tests/roles.rs`.
- **A setting in the environment:** `src/config.rs` with a check in `problem`, the table in `README.md`, `tests/start.rs`.

## Where to read more

The handbook for packages explains each of these with samples. Each says at its top which file it is from: the
`handbook-samples` are in the starter package's repository and not in a copy that was renamed. All of it is Markdown: its
site has a list of every page in `/llms.txt` and the whole text in `/llms-full.txt`. The admin's own documentation is in
its README and in its public types: `cargo doc --open -p otwdesign-laravel-admin`.

The framework's own guides are in its crate, on this machine: `ls ~/.cargo/registry/src/*/laravel-rust-0.7.0/docs`. Read
the one you need (`queries.md`, `queues.md`, `mail.md`) before you guess a method's name.
