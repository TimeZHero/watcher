use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("feeds", |table| {
            table.text("credentials").nullable();
        })
        .await
}
