//! What admin knows of the messages written to imkitchen: each one, as it
//! was written, and whether an administrator resolved it.
//!
//! admin keeps one row per message, written once however often its event
//! is delivered (the subscription is at-least-once). Resolved, the row says
//! since when and by whom; reopened, it says so no more: the events come in
//! the order they were written, so the row is left as the last one says.

use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::contact::{Reopened, Resolved, Sent};
use timada_core::db::FromRow;

use crate::db::Db;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-admin/contact-messages";

/// Follows the messages into `db`.
pub fn subscription<E: evento::Executor>(db: Db) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(db)
        .handler(on_sent())
        .handler(on_resolved())
        .handler(on_reopened())
}

#[evento::subscription]
async fn on_sent<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Sent>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let data = &event.data;
    db.execute(
        "INSERT INTO contact_messages (id, name, email, message, language, sent_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO NOTHING",
        (
            event.aggregate_id.as_str(),
            data.name.as_str(),
            data.email.as_str(),
            data.message.as_str(),
            data.language.as_str(),
            event.timestamp as i64,
        ),
    )
    .await?;
    Ok(())
}

#[evento::subscription]
async fn on_resolved<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Resolved>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    db.execute(
        "UPDATE contact_messages SET resolved_at = ?2, resolved_by = ?3 WHERE id = ?1",
        (
            event.aggregate_id.as_str(),
            event.timestamp as i64,
            event.data.by.as_str(),
        ),
    )
    .await?;
    Ok(())
}

#[evento::subscription]
async fn on_reopened<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Reopened>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    db.execute(
        "UPDATE contact_messages SET resolved_at = NULL, resolved_by = NULL WHERE id = ?1",
        (event.aggregate_id.as_str(),),
    )
    .await?;
    Ok(())
}

/// A message written to imkitchen.
#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct MessageRow {
    pub id: String,
    /// Who writes, as they name themselves.
    pub name: String,
    /// Where they are answered. Nothing proves it is theirs.
    pub email: String,
    pub message: String,
    /// The language they read, as its tag: the one to answer them in.
    pub language: String,
    /// Unix seconds.
    pub sent_at: i64,
    /// Unix seconds: since when it is resolved, when it is.
    pub resolved_at: Option<i64>,
    /// The administrator who resolved it.
    pub resolved_by: Option<String>,
}

impl MessageRow {
    pub fn is_resolved(&self) -> bool {
        self.resolved_at.is_some()
    }
}

/// Which messages a list holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    /// Those that still need something: what the inbox shows.
    #[default]
    Open,
    Resolved,
    /// Resolved or not.
    All,
}

impl Status {
    pub const ALL: [Status; 3] = [Status::Open, Status::Resolved, Status::All];

    /// The word of it, in an address.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Resolved => "resolved",
            Status::All => "all",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == word)
    }

    /// Whether the messages it holds are resolved: either without one.
    fn resolved(self) -> Option<bool> {
        match self {
            Status::Open => Some(false),
            Status::Resolved => Some(true),
            Status::All => None,
        }
    }
}

const ROW: &str = "SELECT id, name, email, message, language, sent_at, resolved_at, resolved_by
    FROM contact_messages";

const FILTERED: &str = "(?1 IS NULL OR ?1 = (resolved_at IS NOT NULL))";

/// How many messages `status` holds, as far as admin has followed.
pub async fn count(db: &Db, status: Status) -> anyhow::Result<u64> {
    let count: i64 = db
        .fetch_scalar(
            &format!("SELECT count(*) FROM contact_messages WHERE {FILTERED}"),
            (status.resolved(),),
        )
        .await?;
    Ok(count.max(0) as u64)
}

/// The messages `status` holds, the most recent first: `limit` of them
/// from the `offset`th.
pub async fn list(
    db: &Db,
    status: Status,
    offset: i64,
    limit: i64,
) -> anyhow::Result<Vec<MessageRow>> {
    db.fetch_all(
        &format!("{ROW} WHERE {FILTERED} ORDER BY sent_at DESC, id DESC LIMIT ?2 OFFSET ?3"),
        (status.resolved(), limit, offset),
    )
    .await
}

/// The message `id`, if there is one.
pub async fn get(db: &Db, id: &str) -> anyhow::Result<Option<MessageRow>> {
    db.fetch_optional(&format!("{ROW} WHERE id = ?1"), (id,))
        .await
}
