//! What keeps the lists free of the meals that are gone: a recipe or a plat
//! that is deleted leaves the list of its owner.
//!
//! The list is under the id of its user, so there is no table to look it
//! up in: the deletion says whose list to look at. A meal put on the list
//! while it was being deleted comes by later; so every event of a list
//! that puts meals on it has those meals looked at too. One subscription
//! does both, in the order of the events: whichever of the two comes last
//! finds the other. Taking off what is no longer there writes nothing, so
//! delivery may repeat, and every node may run it.
//!
//! All of it is looked at on this node's file, which is as far as the
//! event at hand: a deletion that file holds is one for good, and a list
//! that no longer holds a meal has nothing to be taken off. Most events
//! end there, at no cost to the cluster. It is asked for the list a meal
//! is about to be taken off alone (`Writes`).

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::list::{EntryAdded, EntryReplaced, Generated, Meal};
use imkitchen_aggregates::{plat, recipe};

use super::model;
use crate::db::Db;
use crate::subscriptions::Writes;
use crate::{plats, recipes};

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-api/list";

/// Follows the deleted recipes and plats out of the lists, which `db`
/// lists the meals of. Start it over a handle that reads this node's file
/// as it stands; it writes through `writes`, whose reads wait for the
/// writes before them.
pub fn subscription<E: evento::Executor>(db: Db, writes: E) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(db)
        .data(Writes::new(writes))
        .handler(on_generated())
        .handler(on_entry_added())
        .handler(on_entry_replaced())
        .handler(on_recipe_deleted())
        .handler(on_plat_deleted())
        .retry(5)
}

// An entry taken off (`EntryRemoved`) leaves no meal behind: it is not
// followed.

#[evento::subscription]
async fn on_generated<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Generated>,
) -> anyhow::Result<()> {
    let meals: Vec<Meal> = event.data.entries.iter().map(|e| e.meal.clone()).collect();
    put_on(context, &event.aggregate_id, &meals).await
}

#[evento::subscription]
async fn on_entry_added<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<EntryAdded>,
) -> anyhow::Result<()> {
    let meal = event.data.entry.meal.clone();
    put_on(context, &event.aggregate_id, &[meal]).await
}

#[evento::subscription]
async fn on_entry_replaced<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<EntryReplaced>,
) -> anyhow::Result<()> {
    let meal = event.data.entry.meal.clone();
    put_on(context, &event.aggregate_id, &[meal]).await
}

/// Looks at `meals`, which an event put on the list of `user_id`: those
/// deleted before it, or while it was written, are taken off.
async fn put_on<E: evento::Executor>(
    context: &Context<'_, E>,
    user_id: &str,
    meals: &[Meal],
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    // The list first: one generated again since holds none of them.
    let held = model::held(context.executor, user_id, meals).await?;
    if held.is_empty() {
        return Ok(());
    }
    let gone = model::gone(context.executor, &db, user_id, &held).await?;
    if gone.is_empty() {
        return Ok(());
    }
    let writes: Writes<E> = context.extract();
    model::take_off(&*writes, user_id, &gone).await
}

#[evento::subscription]
async fn on_recipe_deleted<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<recipe::Deleted>,
) -> anyhow::Result<()> {
    let owner = recipes::owner_of(context.executor, &event.aggregate_id).await?;
    let meal = Meal::Recipe(event.aggregate_id.to_owned());
    deleted(context, owner, meal).await
}

#[evento::subscription]
async fn on_plat_deleted<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<plat::Deleted>,
) -> anyhow::Result<()> {
    let owner = plats::owner_of(context.executor, &event.aggregate_id).await?;
    let meal = Meal::Plat(event.aggregate_id.to_owned());
    deleted(context, owner, meal).await
}

/// Takes `meal`, which was deleted, off the list of its owner, when it is
/// on it.
async fn deleted<E: evento::Executor>(
    context: &Context<'_, E>,
    owner: Option<String>,
    meal: Meal,
) -> anyhow::Result<()> {
    let Some(owner_id) = owner else {
        return Ok(());
    };
    let gone = model::held(context.executor, &owner_id, &[meal]).await?;
    if gone.is_empty() {
        return Ok(());
    }
    let writes: Writes<E> = context.extract();
    model::take_off(&*writes, &owner_id, &gone).await
}
