use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("links", |table| {
            table.id();
            table.string("title").length(120);
            table.string("address").length(500);
        })
        .await
}
