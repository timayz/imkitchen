//! Mails each message written to imkitchen to who answers them.
//!
//! The request that takes a message mails nothing: [`subscription`] sees it
//! on every node, and the node that writes its claim on the message first
//! is the one that mails, with the sender to reply to. How the send went is
//! recorded on the message. A server that does not answer is tried again
//! later, for a day at most ([`model::MAIL_TTL_SECS`]); the send runs off
//! the subscription's cursor, so a mail server that is down holds nothing
//! else up. A node that stops in between loses the mail: the message is
//! still in admin.
//!
//! Without an address to mail to, nothing is sent and nothing is written.
//!
//! Whether there is a mail to send is read on this node's file; the cluster
//! is asked for the claim and for what follows it alone (`Writes`).

use std::sync::Arc;
use std::time::Duration;

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::contact::Sent;
use timada_core::sending::{Claimant, Outcome, Sending};
use timada_core::unix_now;

use super::model;
use crate::mail::{ContactMail, MailError, Mailer};
use crate::subscriptions::Writes;

/// The cursor identity of the subscription, in the store. One per node.
pub const SUBSCRIPTION: &str = "imkitchen-api/contact-mails";

/// What a send needs, shared by the handler and the sends it starts.
#[derive(Clone)]
struct Mails {
    mailer: Arc<dyn Mailer>,
    /// Who the messages are mailed to: `name <address>` or an address.
    to: Arc<str>,
    /// What this node signs its claims with.
    node: Arc<str>,
}

/// Follows the messages and mails each one to `to`, nothing without it.
/// Every node runs it; `node` names this one among them. Start it over a
/// handle that reads this node's file as it stands; it writes through
/// `writes`, whose reads wait for the writes before them.
pub fn subscription<E: evento::Executor + 'static>(
    writes: E,
    mailer: Arc<dyn Mailer>,
    to: Option<&str>,
    node: &str,
) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(Writes::new(writes))
        .data(to.map(|to| Mails {
            mailer,
            to: to.into(),
            node: node.into(),
        }))
        .handler(on_sent())
        .retry(5)
}

#[evento::subscription]
async fn on_sent<E: evento::Executor + 'static>(
    context: &Context<'_, E>,
    event: Event<Sent>,
) -> anyhow::Result<()> {
    let Some(mails) = context.extract::<Option<Mails>>() else {
        return Ok(());
    };
    let now = unix_now();
    // A message of the past, met again by a cursor that starts over.
    if event.timestamp + model::MAIL_TTL_SECS <= now {
        return Ok(());
    }
    let claimant = Claimant {
        node: &mails.node,
        now,
    };
    let message = model::load(context.executor, &event.aggregate_id).await?;
    if !message.is_some_and(|message| model::may_mail(&message, claimant)) {
        return Ok(());
    }
    let writes: Writes<E> = context.extract();
    let message_id = event.aggregate_id.clone();
    tokio::spawn(async move {
        if let Err(err) = deliver(&*writes, &mails, &message_id).await {
            tracing::error!(
                err = format!("{err:#}"),
                message_id,
                "cannot mail a contact message"
            );
        }
    });
    Ok(())
}

/// Claims the mail of the message `message_id`, sends it and records how it
/// went, again after each failure worth a retry until the message says to
/// stop: another node took the send, or the tries ran out.
async fn deliver<E: evento::Executor>(
    writes: &E,
    mails: &Mails,
    message_id: &str,
) -> anyhow::Result<()> {
    loop {
        let now = unix_now();
        let claimant = Claimant {
            node: &mails.node,
            now,
        };
        let Some(message) = model::claim_mail(writes, message_id, claimant).await? else {
            return Ok(());
        };
        let mail = ContactMail {
            to: mails.to.to_string(),
            name: message.name,
            email: message.email,
            message: message.message,
            language: message.language,
        };
        let reason = match mails.mailer.send_contact(&mail).await {
            Ok(()) => return model::record_mail(writes, message_id, Outcome::Sent).await,
            Err(MailError::Undeliverable(reason)) => {
                tracing::error!(reason, message_id, "a contact message was refused");
                let refused = Outcome::Undeliverable(&reason);
                return model::record_mail(writes, message_id, refused).await;
            }
            Err(MailError::NotSent(reason)) => reason,
        };
        tracing::warn!(reason, message_id, "a contact message was not mailed");
        let not_sent = Outcome::NotSent {
            node: &mails.node,
            reason: &reason,
            now,
        };
        model::record_mail(writes, message_id, not_sent).await?;
        let retry_at = match model::load(writes, message_id).await? {
            Some(message) => match message.mail {
                Sending::Deferred { retry_at, .. } => retry_at,
                _ => return Ok(()),
            },
            None => return Ok(()),
        };
        tokio::time::sleep(Duration::from_secs(retry_at.saturating_sub(unix_now()))).await;
    }
}
