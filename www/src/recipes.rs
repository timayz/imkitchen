//! What www knows of the recipes: how many there are.
//!
//! A recipe is its owner's alone, and nothing it says is public. www keeps
//! how many there are in one row of `counts`, which is all the home page
//! reads to say it, and one row per recipe that is not deleted, holding its
//! id and nothing else, which is how the count stays right.
//!
//! The handlers leave both as they should be when an event is delivered
//! twice (the subscription is at-least-once): a recipe is counted once
//! however often it is created, and gone however often it is deleted. Its
//! row and the count are written in one transaction, and the count only
//! moves when the row does.

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::recipe;

use crate::db::{Db, execute};

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-www/recipes";

/// Follows the recipes into `db`.
pub fn subscription<E: evento::Executor>(db: Db) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(db)
        .handler(on_recipe_created())
        .handler(on_recipe_deleted())
}

#[evento::subscription]
async fn on_recipe_created<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<recipe::Created>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    created(&db, &event.aggregate_id).await
}

#[evento::subscription]
async fn on_recipe_deleted<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<recipe::Deleted>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    deleted(&db, &event.aggregate_id).await
}

/// The recipe `id` is there: one more, unless it was counted already.
async fn created(db: &Db, id: &str) -> anyhow::Result<()> {
    db.write(id, |tx, id| {
        Box::pin(async move {
            let added = execute(
                tx,
                "INSERT INTO recipes (id) VALUES (?1) ON CONFLICT (id) DO NOTHING",
                (id,),
            )
            .await?;
            if added > 0 {
                execute(tx, "UPDATE counts SET n = n + 1 WHERE name = 'recipes'", ()).await?;
            }
            Ok(())
        })
    })
    .await
}

/// The recipe `id` is gone: one less, unless it was not counted.
async fn deleted(db: &Db, id: &str) -> anyhow::Result<()> {
    db.write(id, |tx, id| {
        Box::pin(async move {
            let removed = execute(tx, "DELETE FROM recipes WHERE id = ?1", (id,)).await?;
            if removed > 0 {
                execute(tx, "UPDATE counts SET n = n - 1 WHERE name = 'recipes'", ()).await?;
            }
            Ok(())
        })
    })
    .await
}

/// How many recipes there are, as far as www has followed: one row read,
/// however many they are.
pub async fn count(db: &Db) -> anyhow::Result<u64> {
    let count: i64 = db
        .fetch_scalar("SELECT n FROM counts WHERE name = 'recipes'", ())
        .await?;
    Ok(count.max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_recipe_is_counted_once_however_often_its_events_are_delivered() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::from(
            crate::db::migrate(&dir.path().join("www.db"))
                .await
                .unwrap(),
        );
        assert_eq!(count(&db).await.unwrap(), 0);

        created(&db, "soup").await.unwrap();
        created(&db, "soup").await.unwrap();
        created(&db, "tart").await.unwrap();
        assert_eq!(count(&db).await.unwrap(), 2);

        deleted(&db, "soup").await.unwrap();
        deleted(&db, "soup").await.unwrap();
        // One www never heard of.
        deleted(&db, "roast").await.unwrap();
        assert_eq!(count(&db).await.unwrap(), 1);

        // The count is what the rows add up to.
        let rows: i64 = db
            .fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .unwrap();
        assert_eq!(rows, 1);
    }
}
