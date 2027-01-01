use laravel::db::{self, Builder};
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Entry;
use crate::support::feed_document::FeedItem;

#[model]
pub struct Feed {
    pub id: i64,
    pub url: String,
    pub title: String,
    /// The name the owner groups the feed under; a folder exists for as long as a feed names it.
    pub folder: Option<String>,
    pub site_url: Option<String>,
    /// Rhai source run on every fetched entry; see `support::feed_script`.
    pub script: Option<String>,
    pub last_fetched_at: Option<Timestamp>,
    pub last_error: Option<String>,
    /// What the server last said identifies the feed's current version; see `feed_document::Validators`.
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Encrypted `feed_credentials::Credentials`, sent with every request for the feed.
    #[serde(skip)]
    pub credentials: Option<String>,
    /// The newest entry as the feed last served it, before the script, as JSON; what a script is tried on while typing.
    #[serde(skip)]
    pub sample: Option<String>,
    /// Set while the owner has stopped the feed from being refreshed.
    pub paused_at: Option<Timestamp>,
    /// Since when the address cannot be reached; while set, the feed is tried again soon.
    pub unreachable_since: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub entries: HasMany<Entry>,
}

impl Feed {
    pub fn sample_item(&self) -> Option<FeedItem> {
        serde_json::from_str(self.sample.as_deref()?).ok()
    }

    /// Alphabetical whatever the case, so lowercase titles do not start over after the capitals.
    pub fn by_title(query: Builder<Self>) -> Builder<Self> {
        query.order_by(db::raw!("lower(title)")).order_by(Self::id)
    }
}

#[factory(Feed)]
pub struct FeedFactory;

impl FeedFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Feed> {
        create!(Feed {
            url: format!(
                "https://{}.example.com/feed.xml",
                fake.unique().email().replace(['@', '.'], "-")
            ),
            title: fake.sentence(),
        })
    }
}
