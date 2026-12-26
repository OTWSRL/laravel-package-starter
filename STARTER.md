# Begin a package of your own

This repository is a whole, small package. It has a list with a form, roles, a settings screen, a job that sends mail, a
migration, an example site and tests. Copy it, give it your name, and change it piece by piece. Its tests tell you
which change broke something.

You need Rust 1.99 or newer, Python 3, git, and Node 22 for the browser tests. Docker is needed for the tests on
PostgreSQL, MySQL and MariaDB, and for nothing else.

1. **Copy it** into a folder named after your crate:

   ```sh
   git clone --depth 1 https://github.com/OTWSRL/laravel-package-starter laravel-recipes
   cd laravel-recipes
   ```

   Until version 0.2.0 of the admin is on crates.io, put a copy of the admin's repository beside it, in a folder named
   `laravel-admin-rust`. The last lines of `Cargo.toml` point there.

2. **Give it your name**: the crate's, what one record is called, and what several are.

   ```sh
   ./tools/rename laravel-recipes recipe recipes
   ```

   It changes names in the code, the table, the capabilities, the addresses, the settings and the texts, and gives the
   tests ports of their own. A name of two words goes in quotes: `"opening hour" "opening hours"`.

   Some words can't be taken, such as `event`, `row` or `field`: the code uses types of these names already. The tool
   says so and changes nothing. Take two words then: `"club event" "club events"`. What people read is in `label` and
   `noun` in `src/screen.rs`, and you can shorten it there to "Events" afterwards.

   Your copy has no `handbook-samples` any more, which holds the whole code behind the handbook's samples. Keep a second
   copy of this repository to look things up in.

3. **Begin a history of your own**:

   ```sh
   rm -rf .git
   git init -b main
   git add -A
   git commit -m "Begin"
   ```

4. **See that it works**:

   ```sh
   ./test-all.sh --quick
   read -rs SITE_PASSWORD && export SITE_PASSWORD
   ./tools/serve.sh
   ```

   `read` waits for a password of your own, and shows nothing of it. Open the address that the script prints, and sign in
   as `editor@example.test` with that password.

5. **Make it yours.** Put your own beside what is there, one column at a time, and take the old out last. After each
   step `cargo test` tells you what it broke:

   | Step | File |
   | --- | --- |
   | A column of yours | `database/migrations/`, the model in `src/recipe.rs`, then `fields`, `values`, `Typed`, `add` and `save` in `src/screen.rs`, and `record` in `tests/common/mod.rs` |
   | The list, and the rules of a save | `src/screen.rs`, with a test for each in `tests/` |
   | Who may do what | `src/capability.rs`, `src/writer.rs`, `tests/roles.rs` |
   | Take out the old columns, and the settings and the mail if you don't need them | their files, `src/lib.rs`, `tests/` |
   | The example site and the browser tests | `site/src/app.rs`, `site/src/console.rs` (its accounts), `site/resources/`, `e2e/` |
   | The texts | `README.md`, the first lines of `Cargo.toml` |

An agent does steps 2 to 5 for you: open the folder with it, say what the package is for, and tell it to read `AGENTS.md`
first. That file has the rules, the commands that prove the work, and the mistakes made most.
