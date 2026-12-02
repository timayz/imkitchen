//! What a deleted account leaves behind is deleted with it.
//!
//! Deleting a user is one event on their stream (`timada_identity`), which
//! ends their sessions and says nothing of what they kept. A saga follows
//! it: their tutorial, their settings, their groceries with the aisles
//! they sorted them into and their list are deleted, then each of their
//! plats and each of their recipes, as when they delete one themself. So every read model drops its rows, here and
//! in the sidecars, and the pictures of the recipes are let go of the way
//! they always are (`crate::images`): one another user also shows stays
//! for them.
//!
//! What is under the id of the user (tutorial, settings, groceries,
//! aisles, list) is deleted whether it was ever written or not, and takes
//! nothing once deleted: a command of the user that was on its way finds it closed.
//!
//! The recipes and the plats are found in the tables of `db`, by owner. A
//! recipe written while the account was being deleted comes by later; so
//! every recipe and every plat that is created has its owner looked at,
//! and is deleted when they are gone. The saga does both, in the order of
//! the events: whichever of the two comes last finds the other. For the
//! tables to know a recipe when the saga reaches the deletion, it reads
//! each one it sees created through the projection that writes its row
//! (`recipes::noted`), rather than counting on the subscription to be as
//! far. Deleting what is deleted writes nothing, so delivery may repeat,
//! and every node may run it.
//!
//! All of it is looked at on this node's file, which is as far as the
//! event at hand: a deletion that file holds is one for good. A recipe of
//! a user who is there, which most are, ends there, at no cost to the
//! cluster. It is asked for what is about to be deleted alone (`Writes`).

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use evento::{AggregateExt, Executor};
use imkitchen_aggregates::{identity, plat, recipe};

use crate::db::Db;
use crate::subscriptions::Writes;
use crate::{groceries, list, plats, recipes, settings, tutorial};

/// The cursor identity of the saga, in the store.
pub const SAGA: &str = "imkitchen-api/user-deletion";

/// Deletes what the deleted users kept, which `db` names by owner. Start
/// it over a handle that reads this node's file as it stands; it writes
/// through `writes`, whose reads wait for the writes before them.
pub fn saga<E: Executor>(db: Db, writes: E) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SAGA)
        .data(db)
        .data(Writes::new(writes))
        .handler(on_user_deleted())
        .handler(on_recipe_created())
        .handler(on_plat_created())
        .retry(5)
}

#[evento::subscription]
async fn on_user_deleted<E: Executor>(
    context: &Context<'_, E>,
    event: Event<identity::Deleted>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let writes: Writes<E> = context.extract();
    let user_id = &event.aggregate_id;

    // What follows the commands of a user first, then what names their
    // recipes, then the recipes: nothing is taken out of a plat or off a
    // list that is going anyway.
    tutorial::delete_of(&*writes, user_id).await?;
    settings::delete_of(&*writes, user_id).await?;
    groceries::delete_of(&*writes, user_id).await?;
    list::delete_of(&*writes, user_id).await?;
    for (plat_id, _) in plats::composed_by(&db, user_id).await? {
        plats::delete_owned(&*writes, user_id, &plat_id).await?;
    }
    for recipe_id in recipes::ids_of(&db, user_id).await? {
        recipes::delete_owned(&*writes, user_id, &recipe_id).await?;
    }
    Ok(())
}

/// Whether the account of `user_id` was deleted, as this node's file holds
/// it.
async fn is_gone<E: Executor>(context: &Context<'_, E>, user_id: &str) -> anyhow::Result<bool> {
    let deleted = context.executor.has_event::<identity::Deleted>(user_id);
    deleted.await
}

#[evento::subscription]
async fn on_recipe_created<E: Executor>(
    context: &Context<'_, E>,
    event: Event<recipe::Created>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let recipe_id = &event.aggregate_id;
    // Read through the projection, which writes the row: the table knows
    // the recipe before the saga handles a later event.
    let Some(owner_id) = recipes::noted(context.executor, &db, recipe_id).await? else {
        return Ok(());
    };
    if !is_gone(context, &owner_id).await? {
        return Ok(());
    }
    // Written while its owner was being deleted: their deletion came by
    // before the recipe was there to delete.
    let writes: Writes<E> = context.extract();
    recipes::delete_owned(&*writes, &owner_id, recipe_id).await
}

#[evento::subscription]
async fn on_plat_created<E: Executor>(
    context: &Context<'_, E>,
    event: Event<plat::Created>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let plat_id = &event.aggregate_id;
    let Some(owner_id) = plats::noted(context.executor, &db, plat_id).await? else {
        return Ok(());
    };
    if !is_gone(context, &owner_id).await? {
        return Ok(());
    }
    let writes: Writes<E> = context.extract();
    plats::delete_owned(&*writes, &owner_id, plat_id).await
}
