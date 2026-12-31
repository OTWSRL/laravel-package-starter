<!-- starter -->
> **This is a starter.** It is a whole package that you copy and rename to begin one of your own:
> [STARTER.md](STARTER.md) says how, in five steps. The example isn't on crates.io: what follows is written as your own
> package's README will be.
<!-- /starter -->

# Site notices for Laravel Rust

Short texts that many people write and that your site shows once somebody who may publish them says so. It is a package
for the [admin panel](https://crates.io/crates/otwdesign-laravel-admin) for [Laravel Rust](https://laravel.com/rust).

It is early, and so is Laravel Rust itself (0.7, in beta).

## Installing

Your application has the admin already, installed as
[the admin's README](https://crates.io/crates/otwdesign-laravel-admin) says, with its lines for a development build.

1. Add the crate beside the admin, in your application's `Cargo.toml`:

   ```toml
   [dependencies]
   otwdesign-laravel-admin = "0.4"
   laravel-site-notices = "0.1"
   ```

2. Register its provider after the admin's, with the same user type, in `src/app.rs`:

   ```rust
   .with_providers(|providers| {
       providers.add(otwdesign_admin::service_provider::<User>());
       providers.add(laravel_site_notices::service_provider::<User>());
   })
   ```

3. Make its two tables, and give its capabilities to the roles:

   ```sh
   cargo run -- migrate
   cargo run -- admin:install
   ```

"Site notices" is in the admin's menu now, for everybody who may write a site notice.

## Showing them

The package has no page of its own on your site. Ask for the site notices where you want them, and draw them as you like:

```rust
async fn home() -> laravel::Result<View> {
    let site_notices = laravel_site_notices::showing().await?;

    Ok(view("home", data! { site_notices }))
}
```

```html
{% for site_notice in site_notices %}
<aside>
    <strong>{{ site_notice.title }}</strong>
    <p>{{ site_notice.message }}</p>
</aside>
{% endfor %}
```

Title and message are plain text that a person typed. Write them into a page as text. A view does that by itself; where
you put a page together by hand, escape them.

It is one query each time. The newest come first.

## Who may do what

| Capability | What it allows | Roles that have it at first |
| --- | --- | --- |
| `edit_site_notices` | See the list. Write a site notice, and change or delete one's own while it waits | Administrator, Editor, Author, Contributor |
| `publish_site_notices` | Show and take down site notices. Change and delete everyone's | Administrator, Editor |
| `manage_site_notices` | Change the settings | Administrator |

The Roles screen changes who has them.

When an account is deleted its site notices stay, and only whoever may publish can change them then.

## Settings

In the environment, and read when the application starts. It doesn't start with a value that makes no sense, and says why.

| Name | What it is | Without it |
| --- | --- | --- |
| `SITE_NOTICES_AT_ONCE` | How many the site shows at once, 1 to 20 | `3` |
| `SITE_NOTICES_TIMEZONE` | The time zone people type times in, such as `Europe/Rome` | The site's, `ADMIN_TIMEZONE` |

In the admin, under Site notices → Settings: whether an email is sent when site notices wait, and to whom. One mail is
sent for all that came within five minutes. It says how many wait, and nothing of what they say. For that mail your
application needs three things:

- a mailer that reaches people (`MAIL_MAILER`),
- a queue with a worker (`QUEUE_CONNECTION=database` and `cargo run -- queue:work`); with `sync` each site notice sends its
  mail at once,
- a cache that every copy of the application shares, such as `CACHE_STORE=database`.

## Databases

SQLite, PostgreSQL, MySQL from 8.0.19 and MariaDB from 10.6. MySQL and MariaDB keep each table as it is made: when
`migrate` was cut short there, the next run stops and says what to do. It drops nothing by itself.

## Working on it

```sh
read -rs SITE_PASSWORD && export SITE_PASSWORD   # type a password of your own for the example's accounts
./tools/serve.sh                                  # the example site, on http://127.0.0.1:8931/admin
./test-all.sh --quick                             # before each push
./test-all.sh                                     # before each release
```

[AGENTS.md](AGENTS.md) says where things are and which rules the code keeps to. It is for people as much as for agents.

## Licence

GPL-2.0-or-later, as the admin is that it builds with. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
