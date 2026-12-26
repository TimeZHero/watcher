use laravel::db::Transaction;

/// Moves every watched GitHub repository from its tags feed to its published releases.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Releases are identified by their page address, which the tags feed stored as the entry's link
    tx.query(
        "UPDATE entries SET guid = url WHERE url LIKE 'https://github.com/%/releases/tag/%' \
         AND feed_id IN (SELECT id FROM feeds WHERE url LIKE 'https://github.com/%/%/releases.atom')",
    )
    .statement()
    .await?;

    // Unread entries may be tags that were never released, which nothing can tell apart here.
    // The next refresh stores the real releases again; entries already read keep their state.
    tx.query(
        "DELETE FROM entries WHERE read_at IS NULL \
         AND feed_id IN (SELECT id FROM feeds WHERE url LIKE 'https://github.com/%/%/releases.atom')",
    )
    .statement()
    .await?;

    tx.query(
        "UPDATE feeds SET url = replace(replace(url, 'https://github.com/', 'https://api.github.com/repos/'), '/releases.atom', '/releases') \
         WHERE url LIKE 'https://github.com/%/%/releases.atom'",
    )
    .statement()
    .await?;

    Ok(())
}
