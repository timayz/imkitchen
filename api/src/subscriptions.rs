//! What the node does on its own time, following the events of its store.

use std::sync::Arc;

use anyhow::{Context, Result};
use evento::subscription::Subscription;

use crate::auth::Auth;
use crate::cluster::Executor;
use crate::db::Db;
use crate::images::Images;
use crate::mail::{Mailer, code_mails_subscription};

/// What a saga writes through: a handle whose reads wait for the writes
/// before them, each at the cost of a round of the cluster. A saga is
/// started over this node's file as it stands, which is as far as the event
/// it handles, and decides there whether it has anything to write: most
/// often it has not, and that costs the cluster nothing. Only what it is
/// about to write is read again through this handle, for the version the
/// write goes out at.
pub struct Writes<E>(Arc<E>);

impl<E> Writes<E> {
    pub fn new(executor: E) -> Self {
        Self(Arc::new(executor))
    }
}

impl<E> Clone for Writes<E> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<E> std::ops::Deref for Writes<E> {
    type Target = E;

    fn deref(&self) -> &E {
        &self.0
    }
}

/// Starts every subscription of the api over `executor`, the read models'
/// writing to `db` and the pictures' files kept in `images`. `node` names this node among those of the cluster, for
/// the claims it writes. The messages written to imkitchen are mailed to
/// `contact_to`, to nobody without it. Keep the handles and hand them to
/// [`shutdown`].
pub async fn start(
    executor: &Executor,
    db: &Db,
    auth: &Auth,
    mailer: Arc<dyn Mailer>,
    contact_to: Option<&str>,
    images: Arc<Images>,
    node: &str,
) -> Result<Vec<Subscription>> {
    Ok(vec![
        // Frees the sign-in identities an account let go of, should the
        // command that removed them not have.
        timada_identity::index_release_subscription()
            .supervised()
            .start(executor)
            .await
            .context("cannot start the identity indexes subscription")?,
        code_mails_subscription(executor, mailer.clone(), auth.codes.clone(), node)
            .supervised()
            .start(executor)
            .await
            .context("cannot start the code mails subscription")?,
        // The lists' rows read this node's file as it stands: what they
        // load is behind the event they handle, and needs no round of the
        // cluster.
        crate::recipes::subscription(db.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the recipes subscription")?,
        crate::plats::subscription(db.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the plats subscription")?,
        // The devices each user is signed in on.
        crate::account::subscription(db.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the sessions subscription")?,
        // The sagas decide on this node's file too, and go through the
        // cluster for what they write alone (`Writes`).
        //
        // The recipes that were deleted taken out of the plats they were
        // part of.
        crate::plats::saga(db.clone(), executor.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the plats saga")?,
        // The recipes and the plats that were deleted taken off the lists
        // they were on.
        crate::list::subscription(db.clone(), executor.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the list subscription")?,
        // What the users whose account was deleted kept, deleted with it.
        crate::deletion::saga(db.clone(), executor.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the user deletion saga")?,
        // The steps of the tutorials, noted as the users do them.
        crate::tutorial::subscription(executor.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the tutorial subscription")?,
        // This node's copies of the pictures, from its own file too.
        crate::images::subscription(db.clone(), images)
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the images subscription")?,
        // The messages written to imkitchen, mailed to who answers them.
        crate::contact::mail::subscription(executor.clone(), mailer, contact_to, node)
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the contact mails subscription")?,
        // Gives back the pictures the recipes let go of.
        crate::images::release_subscription(executor.clone())
            .supervised()
            .start(&executor.local_reads())
            .await
            .context("cannot start the image release subscription")?,
    ])
}

/// Stops them, each once the event it is on is handled.
pub async fn shutdown(subscriptions: Vec<Subscription>) {
    for subscription in subscriptions {
        if let Err(err) = subscription.shutdown().await {
            tracing::warn!(%err, "a subscription did not stop cleanly");
        }
    }
}
