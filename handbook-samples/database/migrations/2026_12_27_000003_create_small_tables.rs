use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["signatures", "watchwords", "printers", "weather_settings"]).await?;

    tx.schema()
        .create("signatures", |table| {
            table.string("person").length(191).primary();
            table.string("line").length(80);
        })
        .await?;
    tx.schema()
        .create("watchwords", |table| {
            table.string("person").length(191).primary();
            table.string("word");
            table.string("mark").length(32);
        })
        .await?;
    tx.schema()
        .create("printers", |table| {
            table.id();
            table.string("name").length(80);
            table.string("host").length(120);
        })
        .await?;
    tx.schema()
        .create("weather_settings", |table| {
            table.string("name").length(40).primary();
            table.text("value");
        })
        .await
}
