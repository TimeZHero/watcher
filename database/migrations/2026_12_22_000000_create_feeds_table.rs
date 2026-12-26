use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("feeds", |table| {
            table.id();
            table.string("url").length(2048).unique();
            table.string("title");
            table.string("site_url").length(2048).nullable();
            table.text("script").nullable();
            table.timestamp("last_fetched_at").nullable();
            table.text("last_error").nullable();
            table.timestamps();
        })
        .await
}
