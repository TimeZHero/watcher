use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Feed;

#[model]
pub struct Entry {
    pub id: i64,
    pub feed_id: i64,
    /// The identifier the feed gives the entry; unique per feed.
    pub guid: String,
    pub title: String,
    pub url: String,
    pub author: Option<String>,
    /// Sanitized HTML, safe to output unescaped.
    pub content: Option<String>,
    pub published_at: Timestamp,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub feed: BelongsTo<Feed>,
}

#[factory(Entry)]
pub struct EntryFactory;

impl EntryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Entry> {
        let guid = format!("https://example.com/posts/{}", fake.unique().email());

        create!(Entry {
            feed: Feed::factory(),
            url: guid.clone(),
            guid,
            title: fake.sentence(),
            published_at: laravel::now(),
        })
    }

    pub fn read(self) -> Self {
        self.state(|entry, _| entry.read_at(laravel::now()))
    }
}
