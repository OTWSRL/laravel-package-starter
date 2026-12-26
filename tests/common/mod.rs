//! What the tests share: an application with the admin and this package in it, people with a role each, and a browser.
//!
//! Each test file is a program of its own and uses a part of this.
#![allow(dead_code)]

pub mod browser;
pub mod own;

use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::testing::prelude::*;

pub use browser::*;
pub use own::*;

laravel::db::migrations!(fn migrations = "tests/migrations");

/// The list, in the admin.
pub const LIST: &str = "/admin/site-notices";
/// The settings screen.
pub const SETTINGS: &str = "/admin/settings/site-notices";

// ── The application ─────────────────────────────────────────────────────────────────────────

/// The database the tests run on: SQLite in memory, or the one that `SITE_NOTICES_TEST_DATABASE_URL` names, such as
/// `postgres://postgres@127.0.0.1:54931/site_notices_tests`. Of that one the framework gives each test a copy of its
/// own, which it takes away again.
pub fn database() -> (String, String) {
    match std::env::var("SITE_NOTICES_TEST_DATABASE_URL") {
        Ok(url) if !url.is_empty() => {
            let connection = match url.split("://").next().unwrap_or_default() {
                "postgresql" => "postgres",
                scheme => scheme,
            };
            (connection.to_owned(), url)
        }
        _ => ("sqlite".to_owned(), "sqlite::memory:".to_owned()),
    }
}

fn host(url: &str) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DB_CONNECTION", database().0)
        .with_env("DATABASE_URL", url)
        .with_env("APP_URL", "https://example.test")
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<Account>>();
        })
        .with_providers(|providers| {
            providers.add(otwdesign_admin::service_provider::<Account>());
        })
}

fn with_this_package(host: ApplicationBuilder) -> ApplicationBuilder {
    host.with_providers(|providers| {
        providers.add(laravel_site_notices::service_provider::<Account>());
    })
}

/// The admin and nothing of this package.
pub fn without() -> Application {
    host(&database().1).refresh_database().create()
}

/// The admin with this package, before it is made: for a test that sets something more.
pub fn builder() -> ApplicationBuilder {
    with_this_package(host(&database().1)).refresh_database()
}

/// The admin with this package. `#[laravel::test(app = common::create)]` gives it to a test.
pub fn create() -> Application {
    builder().create()
}

/// A database that one test has to itself, with this package in it.
pub async fn own(name: &'static str) -> laravel::Result<Own> {
    Own::new(name, &database().1, |url| with_this_package(host(url))).await
}

// ── What is stored ──────────────────────────────────────────────────────────────────────────

/// A record as the table has it.
#[derive(Debug, Clone, PartialEq, Eq, db::FromRow)]
pub struct Stored {
    pub id: i64,
    pub user_id: Option<i64>,
    pub title: String,
    pub message: String,
    pub showing: bool,
}

/// Every record, the oldest first.
pub async fn stored() -> laravel::Result<Vec<Stored>> {
    db::table("site_notices")
        .select(("id", "user_id", "title", "message", "showing"))
        .order_by("id")
        .get()
        .await
}

/// Puts a record in the table, past everything the screens ask.
pub async fn record(by: &Account, title: &str, showing: bool) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    db::table("site_notices")
        .insert_get_id(
            db::values! {
                user_id: by.id,
                title: title,
                message: format!("{title}, in more words."),
                showing: showing,
                created_at: now,
                updated_at: now,
            },
            "id",
        )
        .await
}

/// The address of the form of the record `id`.
pub fn form_of(id: i64) -> String {
    format!("{LIST}/{id}/edit")
}
