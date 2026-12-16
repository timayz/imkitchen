//! What moves the tutorials forward: the commands the users really make.
//!
//! No command knows of the tutorial. A subscription follows the events
//! they write and notes the step each one does, on the tutorial of the
//! user who made it: a moment after the fact. A step is noted once, so
//! delivery may repeat, and every node may run it.
//!
//! Most of what it follows changes no tutorial: a user checks items of
//! their groceries for as long as they have an account, and the step was
//! done the first time. So what is left to note is decided without the
//! cluster: on what this node remembers of the tutorials ([`Settled`]),
//! then on its file, which is as far as the event at hand. The cluster is
//! asked for the tutorial a step is about to be noted on alone (`Writes`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use evento::metadata::{Event, RawEvent};
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::groceries::{self, Groceries, GroceriesEvent};
use imkitchen_aggregates::settings::{Settings, SettingsEvent};
use imkitchen_aggregates::tutorial::{Restarted, Step};
use imkitchen_aggregates::{plat, recipe};

use super::model;
use crate::subscriptions::Writes;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-api/tutorial";

/// How many users' steps are remembered: past that, all are forgotten and
/// read again as they come by.
const SETTLED_MAX: usize = 100_000;

/// The steps this node knows there is nothing left to note of, by user:
/// those it read as done, every one for a tutorial it read as skipped. They
/// stay so until the tutorial is started over, which the subscription sees
/// (`Restarted`) before any command made after it: what is remembered of
/// the user is forgotten then. Kept in memory: a node that starts reads
/// each tutorial once more, on its own file.
#[derive(Clone, Default)]
struct Settled(Arc<Mutex<HashMap<String, u8>>>);

impl Settled {
    fn bit(step: Step) -> u8 {
        1 << step as u8
    }

    /// Whether nothing is left to note of `step` for `user_id`.
    fn is(&self, user_id: &str, step: Step) -> bool {
        let settled = self.0.lock().expect("the settled steps lock is poisoned");
        settled
            .get(user_id)
            .is_some_and(|steps| steps & Self::bit(step) != 0)
    }

    /// Remembers that nothing is left to note of `steps` for `user_id`.
    fn note(&self, user_id: &str, steps: &[Step]) {
        let mut settled = self.0.lock().expect("the settled steps lock is poisoned");
        if settled.len() >= SETTLED_MAX && !settled.contains_key(user_id) {
            settled.clear();
        }
        let known = settled.entry(user_id.to_owned()).or_default();
        for step in steps {
            *known |= Self::bit(*step);
        }
    }

    /// Forgets what is remembered of `user_id`.
    fn forget(&self, user_id: &str) {
        let mut settled = self.0.lock().expect("the settled steps lock is poisoned");
        settled.remove(user_id);
    }
}

/// Follows what the users do into their tutorials. Start it over a handle
/// that reads this node's file as it stands; it writes through `writes`,
/// whose reads wait for the writes before them.
pub fn subscription<E: evento::Executor>(writes: E) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(Settled::default())
        .data(Writes::new(writes))
        .handler(on_recipe_created())
        .handler(on_plat_created())
        .handler(on_settings_event())
        .handler(on_list_generated())
        .handler(on_list_entry_added())
        .handler(on_groceries_event())
        .handler(on_restarted())
        .retry(5)
}

/// Notes that `user_id` did `step`, by a command written at `at` (unix
/// seconds), unless there is nothing left to note of it.
async fn did<E: evento::Executor>(
    context: &Context<'_, E>,
    user_id: &str,
    step: Step,
    at: u64,
) -> anyhow::Result<()> {
    let settled: Settled = context.extract();
    if settled.is(user_id, step) {
        return Ok(());
    }
    let tutorial = model::load(context.executor, user_id).await?;
    // Skipped, or gone with the account of its user: no step is noted.
    if tutorial.skipped || tutorial.deleted {
        settled.note(user_id, &Step::ALL);
        return Ok(());
    }
    if !tutorial.done.is_empty() {
        settled.note(user_id, &tutorial.done);
    }
    // Done, or a command from before the tutorial was started over: what
    // the cluster holds more of the tutorial changes neither.
    if tutorial.done.contains(&step) || at < tutorial.restarted_at {
        return Ok(());
    }
    let writes: Writes<E> = context.extract();
    model::complete(&*writes, user_id, step, at).await
}

/// Started over: every step is ahead again.
#[evento::subscription]
async fn on_restarted<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Restarted>,
) -> anyhow::Result<()> {
    let settled: Settled = context.extract();
    settled.forget(&event.aggregate_id);
    Ok(())
}

/// Written by hand or imported: both are `Created`.
#[evento::subscription]
async fn on_recipe_created<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<recipe::Created>,
) -> anyhow::Result<()> {
    let owner_id = &event.data.owner_id;
    did(context, owner_id, Step::Recipe, event.timestamp).await
}

#[evento::subscription]
async fn on_plat_created<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<plat::Created>,
) -> anyhow::Result<()> {
    let owner_id = &event.data.owner_id;
    did(context, owner_id, Step::Plat, event.timestamp).await
}

/// Any setting: the stream is under the id of its user. Settings deleted
/// with their account are no command of the user.
#[evento::subscription_all]
async fn on_settings_event<E: evento::Executor>(
    context: &Context<'_, E>,
    event: RawEvent<Settings>,
) -> anyhow::Result<()> {
    if let SettingsEvent::Deleted(_) = event.decode()? {
        return Ok(());
    }
    let user_id = &event.aggregate_id;
    did(context, user_id, Step::Settings, event.timestamp).await
}

#[evento::subscription]
async fn on_list_generated<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<imkitchen_aggregates::list::Generated>,
) -> anyhow::Result<()> {
    let user_id = &event.aggregate_id;
    did(context, user_id, Step::List, event.timestamp).await
}

/// A meal picked by hand. One replaced or taken off is not what the step
/// asks.
#[evento::subscription]
async fn on_list_entry_added<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<imkitchen_aggregates::list::EntryAdded>,
) -> anyhow::Result<()> {
    let user_id = &event.aggregate_id;
    did(context, user_id, Step::List, event.timestamp).await
}

/// An item checked, unchecked or adjusted: the user is at their groceries.
/// Groceries deleted with their account are no command of the user.
#[evento::subscription_all]
async fn on_groceries_event<E: evento::Executor>(
    context: &Context<'_, E>,
    event: RawEvent<Groceries>,
) -> anyhow::Result<()> {
    if let GroceriesEvent::Deleted(_) = event.decode()? {
        return Ok(());
    }
    let user_id = groceries::owner_of(&event.aggregate_id);
    did(context, user_id, Step::Groceries, event.timestamp).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_settled_until_the_tutorial_is_started_over() {
        let settled = Settled::default();
        assert!(!settled.is("alice", Step::Groceries));

        settled.note("alice", &[Step::Recipe, Step::Groceries]);
        assert!(settled.is("alice", Step::Groceries));
        assert!(settled.is("alice", Step::Recipe));
        assert!(!settled.is("alice", Step::Plat), "a step she did not do");
        assert!(!settled.is("bob", Step::Groceries), "hers alone");

        settled.note("alice", &[Step::Plat]);
        assert!(settled.is("alice", Step::Plat));
        assert!(settled.is("alice", Step::Groceries), "what was known stays");

        settled.forget("alice");
        for step in Step::ALL {
            assert!(!settled.is("alice", step));
        }
    }
}
