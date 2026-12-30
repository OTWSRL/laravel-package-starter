use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["shelves", "books", "book_shelf"]).await?;

    tx.schema()
        .create("shelves", |table| {
            table.id();
            table.string("name").length(80).unique();
            // The index finds what stands inside a shelf that is deleted: without one MySQL holds every shelf meanwhile.
            table.big_integer("parent_id").nullable().index();
        })
        .await?;
    tx.schema()
        .create("books", |table| {
            table.id();
            table.string("title").length(120);
            table.string("author").length(120);
            table.integer("year").default(0);
            table.string("format").length(20);
            table.string("address").length(200).nullable();
            table.string("tags").length(200).default("");
            table.big_integer("owner_id").nullable();
        })
        .await?;
    tx.schema()
        .create("book_shelf", |table| {
            table.big_integer("book_id");
            table.big_integer("shelf_id");
            table.primary(["book_id", "shelf_id"]);
        })
        .await
}
