//! Tools for tests of two people at the same moment: a database that one test has to itself, and somebody who holds a row
//! while another waits for it. Nothing here knows of this package.

use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

/// A database that one test has to itself, with every table in it, and an application that runs on it as one that is
/// served does. In the environment `testing` everything a test does is one transaction, so nothing there ever waits
/// for anything else.
pub struct Own {
    there: Application,
    name: &'static str,
    on_a_server: bool,
    pub app: Application,
}

impl Own {
    /// The database `name`, beside the one that the tests run on: see `site` in the admin's tools for tests. `build` makes the
    /// application.
    pub async fn new(name: &'static str, build: impl Fn() -> ApplicationBuilder) -> laravel::Result<Self> {
        let there = build().create();
        let url = std::env::var("ADMIN_TEST_DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
        let on_a_server = !url.starts_with("sqlite:");
        let url = if on_a_server {
            let (server, _) = url.rsplit_once('/').expect("the address names a database");
            run_on(&there, &format!("drop database if exists {name}")).await?;
            run_on(&there, &format!("create database {name}")).await?;

            format!("{server}/{name}")
        } else {
            let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.sqlite"));
            for ending in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{ending}", file.display()));
            }

            format!("sqlite://{}?mode=rwc", file.display())
        };
        let app = build()
            .with_env("DATABASE_URL", &url)
            .with_env("APP_ENV", "staging")
            .create();
        app.command("migrate --force").await.assert_exit_code(0);

        Ok(Self {
            there,
            name,
            on_a_server,
            app,
        })
    }

    /// Takes the database away.
    pub async fn drop(self) -> laravel::Result<()> {
        self.app
            .scope(async || {
                db::manager().shutdown().await;

                Ok::<_, laravel::Error>(())
            })
            .await?;
        if self.on_a_server {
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

/// Holds the row `id` of `table` while `then` begins, does `meanwhile`, and lets go: `then` waited behind it.
pub async fn while_it_waits(
    table: &'static str,
    id: i64,
    meanwhile: impl AsyncFnOnce() -> laravel::Result<()>,
    then: impl Future<Output = ()>,
) -> laravel::Result<()> {
    let (holds, held) = tokio::sync::oneshot::channel();
    let holder = async {
        db::transaction(async |_| {
            // It changes nothing, and holds the row on every database.
            db::table(table)
                .filter(db::col("id").eq(id))
                .update(db::values! { id: id })
                .await?;
            let _ = holds.send(());
            // Long enough for the other to be at the row, and well within the five seconds it has.
            laravel::task::sleep(700.milliseconds()).await;

            meanwhile().await
        })
        .await
    };
    let waiter = async {
        let _ = held.await;
        then.await;
    };
    let (held, ()) = tokio::join!(holder, waiter);

    held
}
