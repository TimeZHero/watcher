use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("feeds", |table| {
            table.text("sample").nullable();
        })
        .await?;

    // A feed that did not change is not read, so without this it would stay without a sample until it does
    tx.query("UPDATE feeds SET etag = NULL, last_modified = NULL")
        .statement()
        .await?;

    Ok(())
}
