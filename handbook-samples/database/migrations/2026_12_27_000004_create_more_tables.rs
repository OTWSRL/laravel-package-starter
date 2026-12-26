use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["loans", "albums", "papers"]).await?;

    tx.schema()
        .create("loans", |table| {
            table.id();
            table.string("book").length(120).index();
            table.string("reader").length(190);
            table.timestamp("lent_at");
            table.timestamp("back_at").nullable();
        })
        .await?;
    tx.schema()
        .create("albums", |table| {
            table.id();
            table.string("name").length(80);
            table.big_integer("cover_id").nullable();
        })
        .await?;
    tx.schema()
        .create("papers", |table| {
            table.charset("utf8mb4");
            table.id();
            table.string("name").length(120);
            table.string("path").length(190);
        })
        .await
}
