//! What app does on its own time, following the events of the api.

use anyhow::{Context, Result};
use evento::subscription::Subscription;

use crate::db::Db;
use crate::events::Executor;

/// Starts every subscription of app over `executor`, the read models
/// written to `db`. Each starts whether the api answers or not, and handles
/// its first event once it does. Keep the handles and hand them to
/// [`shutdown`].
pub async fn start(executor: &Executor, db: &Db) -> Result<Vec<Subscription>> {
    Ok(vec![
        crate::recipes::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the recipes subscription")?,
        crate::dishes::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the dishes subscription")?,
        crate::list::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the list subscription")?,
        crate::groceries::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the groceries subscription")?,
        crate::aisles::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the aisles subscription")?,
        crate::names::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the ingredient names subscription")?,
        crate::settings::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the settings subscription")?,
        crate::tutorial::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the tutorial subscription")?,
        crate::sessions::subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the sessions subscription")?,
        crate::sessions::users_subscription(db.clone())
            .supervised()
            .start(executor)
            .await
            .context("cannot start the users subscription")?,
    ])
}

/// Handles in every subscription of app what the api wrote until now, once,
/// and returns: the read models hold it from then on. For what fills them
/// when it says and not on their own time, a test above all; not beside
/// [`start`], whose workers hold the same cursors.
pub async fn run_once(executor: &Executor, db: &Db) -> Result<()> {
    tokio::try_join!(
        async {
            crate::recipes::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the recipes subscription")
        },
        async {
            crate::dishes::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the dishes subscription")
        },
        async {
            crate::list::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the list subscription")
        },
        async {
            crate::groceries::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the groceries subscription")
        },
        async {
            crate::aisles::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the aisles subscription")
        },
        async {
            crate::names::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the ingredient names subscription")
        },
        async {
            crate::settings::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the settings subscription")
        },
        async {
            crate::tutorial::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the tutorial subscription")
        },
        async {
            crate::sessions::subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the sessions subscription")
        },
        async {
            crate::sessions::users_subscription(db.clone())
                .run_once(executor)
                .await
                .context("cannot run the users subscription")
        },
    )?;
    Ok(())
}

/// Stops them, each once the event it is on is handled.
pub async fn shutdown(subscriptions: Vec<Subscription>) {
    for subscription in subscriptions {
        if let Err(err) = subscription.shutdown().await {
            tracing::warn!(%err, "a subscription did not stop cleanly");
        }
    }
}
