use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["shared_pictures"]).await?;

    tx.schema()
        .create("shared_pictures", |table| {
            table.big_integer("post_id").primary();
            // The library's record. It has no foreign key: the library may be any package's.
            table.big_integer("picture_id");
        })
        .await
}
