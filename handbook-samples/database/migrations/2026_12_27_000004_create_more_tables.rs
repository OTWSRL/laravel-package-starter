use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["loans", "albums", "papers", "wishes"]).await?;

    tx.schema()
        .create("loans", |table| {
            table.id();
            table.big_integer("book_id").index();
            table.string("reader").length(190);
            table.timestamp("lent_at");
            table.timestamp("back_at").nullable();
            // What is out, and since when: the page of late books and the box on the Dashboard ask for it.
            table.index(["back_at", "lent_at"]);
        })
        .await?;
    tx.schema()
        .create("albums", |table| {
            table.id();
            table.string("name").length(80);
            table.big_integer("cover_id").nullable();
            table.boolean("on_site").default(false);
        })
        .await?;
    tx.schema()
        .create("papers", |table| {
            table.charset("utf8mb4");
            table.id();
            table.string("name").length(120);
            table.string("path").length(190);
        })
        .await?;
    tx.schema()
        .create("wishes", |table| {
            table.charset("utf8mb4");
            table.id();
            table.string("title").length(120);
            table.text("why");
            table.timestamp("sent_at").index();
        })
        .await
}
