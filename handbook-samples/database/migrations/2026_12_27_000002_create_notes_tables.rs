use laravel::db::Transaction;
use otwdesign_admin::begin_again;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    begin_again(tx, &["notes", "note_versions", "note_autosaves"]).await?;

    tx.schema()
        .create("notes", |table| {
            table.charset("utf8mb4");
            table.id();
            table.string("title").length(120);
            table.text("body");
            table.boolean("public").default(false);
            table.big_integer("written_by").nullable();
            table.timestamp("written_at").nullable();
        })
        .await?;
    tx.schema()
        .create("note_versions", |table| {
            table.charset("utf8mb4");
            table.id();
            table.big_integer("note_id").index();
            table.string("title").length(120);
            table.text("body");
            table.big_integer("written_by").nullable();
            table.timestamp("written_at").nullable();
        })
        .await?;
    tx.schema()
        .create("note_autosaves", |table| {
            table.charset("utf8mb4");
            table.id();
            table.big_integer("note_id");
            table.big_integer("user_id").index();
            table.string("title").length(120);
            table.text("body");
            table.string("mark").length(32);
            table.timestamp("kept_at");
            table.unique(["note_id", "user_id"]);
        })
        .await
}
