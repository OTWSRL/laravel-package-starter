//! The notices, and the one row of what the settings screen keeps.

use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // MySQL and MariaDB keep each table as it is made. Where a run was cut short, or the application has a table of
    // this name, this stops the migration with words that say what to do. It drops nothing.
    begin_again(tx, &["site_notices", "site_notices_settings"]).await?;

    tx.schema()
        .create("site_notices", |table| {
            // Any letter of any language, whatever the database's own character set is.
            table.charset("utf8mb4");
            table.id();
            // Who wrote it, until that account is deleted. No foreign key: the users' table is the application's, and
            // its name isn't known here. The index finds them when it is: without one MySQL holds every row meanwhile.
            table.big_integer("user_id").nullable().index();
            table.string("title").length(120);
            table.string("message").length(500);
            table.boolean("showing").default(false);
            table.timestamp("ends_at").nullable();
            table.timestamps();
            // What the site asks on every page that shows notices.
            table.index(["showing", "ends_at"]);
        })
        .await?;

    tx.schema()
        .create("site_notices_settings", |table| {
            table.charset("utf8mb4");
            table.id();
            table.boolean("tells").default(false);
            table.string("address").length(254);
        })
        .await?;

    // One row, there from the start, so that whoever saves the settings always has a row to change.
    tx.query("INSERT INTO site_notices_settings (id, address) VALUES (1, '')")
        .insert()
        .await
        .map(drop)
}
