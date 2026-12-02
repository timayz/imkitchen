//! Gives back the pictures the recipes let go of.
//!
//! A recipe names the use it makes of a picture, and so does each of its
//! steps that shows one; given another picture, shown without one,
//! rewritten without the step that showed it or deleted, it lets go of that
//! use, and this subscription releases it on the picture's stream. The last use released
//! takes the files with it: a picture two recipes show survives the
//! deletion of one of them.
//!
//! The handler does not act on the event it is given but on the recipe as
//! its stream leaves it: every use the recipe ever let go of is released,
//! which changes nothing for those released already. So delivery may
//! repeat, and every node runs the subscription at its own pace, a node
//! that was away long after the fact.
//!
//! What is left to release is read on this node's file: a use is written
//! before the recipe that names it, so the file holds it by the time the
//! recipe lets go of it, and a use the file no longer holds was released.
//! The cluster is asked for the uses that are about to be released alone
//! (`Writes`).

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::recipe::{Deleted, Edited, ImageRemoved, ImageSet};

use super::model;
use crate::recipes;
use crate::subscriptions::Writes;

/// The cursor identity of the subscription, in the store. One per node.
pub const SUBSCRIPTION: &str = "imkitchen-api/image-release";

/// Follows the recipes that let go of a picture. Start it over a handle
/// that reads this node's file as it stands; it writes through `writes`,
/// whose reads wait for the writes before them.
pub fn subscription<E: evento::Executor>(writes: E) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(Writes::new(writes))
        .handler(on_image_set())
        .handler(on_image_removed())
        .handler(on_edited())
        .handler(on_deleted())
        .retry(5)
}

#[evento::subscription]
async fn on_image_set<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<ImageSet>,
) -> anyhow::Result<()> {
    release_let_go(context, &event.aggregate_id).await
}

#[evento::subscription]
async fn on_image_removed<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<ImageRemoved>,
) -> anyhow::Result<()> {
    release_let_go(context, &event.aggregate_id).await
}

#[evento::subscription]
async fn on_edited<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Edited>,
) -> anyhow::Result<()> {
    // Most rewrites leave the pictures of the steps as they were.
    release_let_go(context, &event.aggregate_id).await
}

#[evento::subscription]
async fn on_deleted<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Deleted>,
) -> anyhow::Result<()> {
    release_let_go(context, &event.aggregate_id).await
}

/// Releases every use the recipe `recipe_id` let go of and that is not
/// released yet.
async fn release_let_go<E: evento::Executor>(
    context: &Context<'_, E>,
    recipe_id: &str,
) -> anyhow::Result<()> {
    let writes: Writes<E> = context.extract();
    for image in recipes::images_let_go(context.executor, recipe_id).await? {
        if model::is_used(context.executor, &image.image_id, &image.use_id).await? {
            model::release(&*writes, &image.image_id, &image.use_id).await?;
        }
    }
    Ok(())
}
