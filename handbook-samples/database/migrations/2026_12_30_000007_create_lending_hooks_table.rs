use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["lending_hooks"]).await?;

    tx.schema()
        .create("lending_hooks", |table| {
            // There is one row, 1.
            table.big_integer("id").primary();
            table.string("address").length(500);
        })
        .await
}
