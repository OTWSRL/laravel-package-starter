use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["search_listings", "book_repairs"]).await?;

    tx.schema()
        .create("search_listings", |table| {
            table.charset("utf8mb4");
            table.big_integer("post_id").primary();
            table.string("title").length(60);
            table.string("description").length(160);
        })
        .await?;
    tx.schema()
        .create("book_repairs", |table| {
            table.charset("utf8mb4");
            table.big_integer("book_id").primary();
            table.text("damage");
            table.boolean("in_workshop").default(false);
        })
        .await
}
