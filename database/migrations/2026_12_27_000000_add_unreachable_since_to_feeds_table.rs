use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("feeds", |table| {
            table.timestamp("unreachable_since").nullable();
        })
        .await?;

    // Feeds already showing this failure are tried again soon instead of after six hours
    tx.query(
        "UPDATE feeds SET unreachable_since = last_fetched_at \
         WHERE last_error = 'The address could not be reached.'",
    )
    .statement()
    .await?;

    Ok(())
}
