use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entries", |table| {
            table.id();
            table.foreign_id("feed_id").constrained().cascade_on_delete();
            table.string("guid").length(2048);
            table.string("title").length(500);
            table.string("url").length(2048);
            table.string("author").nullable();
            table.text("content").nullable();
            table.timestamp("published_at").index();
            table.timestamp("read_at").nullable();
            table.timestamps();
            table.unique(["feed_id", "guid"]);
        })
        .await
}
