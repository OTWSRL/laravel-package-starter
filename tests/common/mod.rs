//! What the tests share: an application with the admin and this package in it, people with a role each, and a browser.
//!
//! Each test file is a program of its own and uses a part of this.
#![allow(dead_code)]

pub mod browser;

use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::testing::prelude::*;

pub use browser::*;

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

/// A database that one test has to itself, with every table in it, and an application that runs on it as one that is
/// served does. In the environment `testing` everything a test does is one transaction, so nothing there ever waits
/// for anything else.
pub struct Own {
    there: Application,
    name: &'static str,
    pub app: Application,
}

impl Own {
    pub async fn new(name: &'static str) -> laravel::Result<Self> {
        let (connection, url) = database();
        let there = host(&url).create();
        let url = if connection == "sqlite" {
            let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.sqlite"));
            for ending in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{ending}", file.display()));
            }

            format!("sqlite://{}?mode=rwc", file.display())
        } else {
            let (server, _) = url.rsplit_once('/').expect("the address names a database");
            run_on(&there, &format!("drop database if exists {name}")).await?;
            run_on(&there, &format!("create database {name}")).await?;

            format!("{server}/{name}")
        };
        let app = with_this_package(host(&url)).with_env("APP_ENV", "staging").create();
        app.command("migrate --force").await.assert_exit_code(0);

        Ok(Self { there, name, app })
    }

    /// Takes the database away.
    pub async fn drop(self) -> laravel::Result<()> {
        self.app
            .scope(async || {
                db::manager().shutdown().await;

                Ok::<_, laravel::Error>(())
            })
            .await?;
        if database().0 != "sqlite" {
            run_on(&self.there, &format!("drop database if exists {}", self.name)).await?;
        }

        Ok(())
    }
}

/// Runs `sql`, whose text is a test's own.
async fn run_on(app: &Application, sql: &str) -> laravel::Result<()> {
    let sql = db::AssertSqlSafe(sql.to_owned());

    app.scope(async || db::default_connection()?.query(sql).unprepared().await.map(drop))
        .await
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
