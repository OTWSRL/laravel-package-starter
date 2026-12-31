//! What the application says as it starts, and the migration.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_setting_that_makes_no_sense_stops_the_application() {
    for (name, value, says) in [
        ("SITE_NOTICES_AT_ONCE", "0", "a number from 1 to 20, and it is 0"),
        ("SITE_NOTICES_AT_ONCE", "21", "a number from 1 to 20, and it is 21"),
        (
            "SITE_NOTICES_TIMEZONE",
            "Mars/Olympus",
            "`Mars/Olympus`, which is no time zone's name",
        ),
    ] {
        let started = builder().with_env(name, value).create().boot().await;
        let error = started.expect_err("it doesn't start").to_string();
        assert!(error.contains(name) && error.contains(says), "{error}");
    }
}

#[laravel::test]
async fn the_site_shows_as_many_as_were_set_the_newest_first() -> laravel::Result<()> {
    let app = builder().with_env("SITE_NOTICES_AT_ONCE", "2").create();

    app.scope(async || {
        let eve = user_in("Eve", "editor").await?;
        for title in ["One", "Two", "Three"] {
            record(&eve, title, true).await?;
        }
        record(&eve, "Waits", false).await?;
        let titles: Vec<String> = laravel_site_notices::showing()
            .await?
            .into_iter()
            .map(|record| record.title)
            .collect();
        assert_eq!(titles, ["Three", "Two"]);

        Ok(())
    })
    .await
}

/// MySQL and MariaDB keep each table as it is made. Where a run was cut short after the first, the next one says what
/// to do, and goes through once that was done.
#[laravel::test]
async fn a_migration_that_was_cut_short_says_what_to_do() -> laravel::Result<()> {
    let own = own("site_notices_cut").await?;
    own.app
        .scope(async || {
            db::default_connection()?.schema().drop("site_notices_settings").await?;
            db::table("migrations")
                .filter(db::col("migration").eq("2026_12_27_000000_create_site_notices_tables"))
                .delete()
                .await?;

            let ran = own.app.command("migrate --force").await;
            ran.assert_exit_code(1);
            let says = ran.error_output();
            assert!(
                says.contains("makes tables that are there already (site_notices)"),
                "{says}"
            );

            db::default_connection()?.schema().drop("site_notices").await?;
            own.app.command("migrate --force").await.assert_exit_code(0);
            assert_eq!(db::table("site_notices_settings").count().await?, 1);

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
