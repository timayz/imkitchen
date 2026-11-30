//! The write side of a message written to imkitchen: what its stream says
//! of it, and of the mail that tells who answers them it is there.
//!
//! The stream starts with the message, written once, and goes on with how
//! its mail went ([`timada_core::Sending`]): the node that writes its claim
//! first is the one that mails, and the outcome is recorded after it, so an
//! event delivered again finds it and does nothing.
//!
//! The state folds every event of the stream (`strict()`), so the version
//! it holds, which a write goes out at, is never stale. It is not
//! snapshotted: a message holds a handful of events at most.

use evento::metadata::Event;
use evento::{Executor, Projection, ProjectionAggregate, WriteError};
use imkitchen_aggregates::contact::{
    ContactMessage, MailClaimed, MailDeferred, MailFailed, MailSent, MailUndeliverable, Sent,
};
use timada_core::sending::{Claim, Claimant, LEASE_SECS, Outcome, Record, Sending};

/// How long the mail of a message is tried for, from when the message was
/// written, in seconds: past it the message is read in admin alone.
pub const MAIL_TTL_SECS: u64 = 24 * 3600;

/// How many times a write that lost to another on the same message is made
/// again, over the message as the other left it.
const WRITE_ATTEMPTS: u32 = 3;

/// A message as its stream leaves it.
#[evento::projection(id = id, name = "imkitchen/ContactMessageState")]
#[evento::snapshot(none)]
#[derive(Debug, PartialEq)]
pub struct ContactMessageState {
    pub id: String,
    /// Who writes, as they name themselves.
    pub name: String,
    /// Where they are answered. Nothing proves it is theirs.
    pub email: String,
    pub message: String,
    /// The language they read, as its tag.
    pub language: String,
    /// Unix seconds of `Sent`.
    pub sent_at: u64,
    /// Where its mail stands.
    pub mail: Sending,
}

impl ContactMessageState {
    /// When its mail is no longer tried, in unix seconds.
    pub fn mail_expires_at(&self) -> u64 {
        self.sent_at + MAIL_TTL_SECS
    }
}

fn projection<E: Executor>() -> Projection<E, ContactMessageState> {
    Projection::new::<ContactMessage>()
        .handler(on_sent())
        .handler(on_mail_claimed())
        .handler(on_mail_sent())
        .handler(on_mail_undeliverable())
        .handler(on_mail_deferred())
        .handler(on_mail_failed())
        .strict()
}

#[evento::handler]
async fn on_sent(event: Event<Sent>, message: &mut ContactMessageState) -> anyhow::Result<()> {
    message.id = event.aggregate_id.to_owned();
    message.name = event.data.name.clone();
    message.email = event.data.email.clone();
    message.message = event.data.message.clone();
    message.language = event.data.language.clone();
    message.sent_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_mail_claimed(
    event: Event<MailClaimed>,
    message: &mut ContactMessageState,
) -> anyhow::Result<()> {
    message.mail = message.mail.claimed(&event.data.by, event.data.until);
    Ok(())
}

#[evento::handler]
async fn on_mail_sent(
    _event: Event<MailSent>,
    message: &mut ContactMessageState,
) -> anyhow::Result<()> {
    message.mail = Sending::Sent;
    Ok(())
}

#[evento::handler]
async fn on_mail_undeliverable(
    event: Event<MailUndeliverable>,
    message: &mut ContactMessageState,
) -> anyhow::Result<()> {
    message.mail = Sending::Undeliverable {
        reason: event.data.reason.clone(),
    };
    Ok(())
}

#[evento::handler]
async fn on_mail_deferred(
    event: Event<MailDeferred>,
    message: &mut ContactMessageState,
) -> anyhow::Result<()> {
    message.mail = Sending::Deferred {
        retry_at: event.data.retry_at,
        attempts: event.data.attempts,
        reason: event.data.reason.clone(),
    };
    Ok(())
}

#[evento::handler]
async fn on_mail_failed(
    event: Event<MailFailed>,
    message: &mut ContactMessageState,
) -> anyhow::Result<()> {
    message.mail = Sending::Failed {
        reason: event.data.reason.clone(),
        attempts: event.data.attempts,
    };
    Ok(())
}

/// The message `id` as `executor` reads it, if there is one.
pub async fn load<E: Executor>(
    executor: &E,
    id: &str,
) -> anyhow::Result<Option<ContactMessageState>> {
    projection().load(id).execute(executor).await
}

/// Whether `claimant` has the mail of `message` to send: not once its
/// outcome is recorded, while another node is sending or the next try is
/// not due, or past the time it is tried for.
pub fn may_mail(message: &ContactMessageState, claimant: Claimant<'_>) -> bool {
    let Claimant { node, now } = claimant;
    now < message.mail_expires_at() && message.mail.claim(node, now) != Claim::Leave
}

/// Claims the mail of the message `id` for the node of `claimant`: the
/// message to mail, or `None` when this node mails nothing ([`may_mail`]).
/// A node that holds the claim gets the message again, to send it again
/// after a failure worth a retry.
pub async fn claim_mail<E: Executor>(
    executor: &E,
    id: &str,
    claimant: Claimant<'_>,
) -> anyhow::Result<Option<ContactMessageState>> {
    let Claimant { node, now } = claimant;
    for _ in 0..WRITE_ATTEMPTS {
        let Some(message) = load(executor, id).await? else {
            return Ok(None);
        };
        if !may_mail(&message, claimant) {
            return Ok(None);
        }
        if message.mail.claim(node, now) == Claim::Held {
            return Ok(Some(message));
        }
        let claimed = MailClaimed {
            by: node.to_owned(),
            until: now + LEASE_SECS,
        };
        match message.write()?.event(&claimed).commit(executor).await {
            Ok(_) => return Ok(Some(message)),
            // Another node claimed it: decide again on what it left.
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("the mail of the message {id} was not claimed: others kept writing it")
}

/// Records how the send of the mail of the message `id` went. Nothing is
/// written once an outcome is recorded, or for a failure told by a node
/// that no longer holds the claim.
pub async fn record_mail<E: Executor>(
    executor: &E,
    id: &str,
    outcome: Outcome<'_>,
) -> anyhow::Result<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let Some(message) = load(executor, id).await? else {
            return Ok(());
        };
        let mut write = message.write()?;
        match message.mail.record(outcome, message.mail_expires_at()) {
            Record::Nothing => return Ok(()),
            Record::Sent => write.event(&MailSent),
            Record::Undeliverable(reason) => write.event(&MailUndeliverable { reason }),
            Record::Deferred {
                retry_at,
                attempts,
                reason,
            } => write.event(&MailDeferred {
                retry_at,
                attempts,
                reason,
            }),
            Record::Failed { reason, attempts } => write.event(&MailFailed { reason, attempts }),
        };
        match write.commit(executor).await {
            Ok(_) => return Ok(()),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("how the mail of the message {id} went was not recorded: others kept writing it")
}
