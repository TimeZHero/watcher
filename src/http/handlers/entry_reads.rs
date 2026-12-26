use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::Entry;

pub async fn store(mut entry: Entry) -> laravel::Result<Redirect> {
    update!(entry {
        read_at: laravel::now()
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn destroy(mut entry: Entry) -> laravel::Result<Redirect> {
    update!(entry {
        read_at: None::<Timestamp>
    })
    .await?;

    Ok(Redirect::back())
}
