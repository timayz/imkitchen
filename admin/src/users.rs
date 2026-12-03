//! What admin knows of the users: who they are, how they sign in, the
//! sessions they have and whether an administrator suspended them.
//!
//! admin keeps one row per user, deleted or not (a deleted account says
//! so), and one per session. Whatever the event, the handler reads the
//! user or the session again from its events, through the api, and leaves
//! the row as it stands: an event delivered twice (the subscription is
//! at-least-once) changes nothing. A suspension is a row of its own, there
//! for as long as it lasts.

use std::collections::HashMap;

use evento::metadata::Event;
use evento::metadata::RawEvent;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_aggregates::identity::{Session, User};
use imkitchen_aggregates::search::{self, Search};
use imkitchen_aggregates::suspension::{Reactivated, Suspended};
use timada_core::db::{FromRow, execute, params_from_iter, placeholders};
use timada_identity::{UserState, session_projection, user_projection};

use crate::db::Db;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-admin/users";

/// Follows the users, their sessions and their suspensions into `db`.
pub fn subscription<E: evento::Executor>(db: Db) -> SubscriptionBuilder<E> {
    SubscriptionBuilder::new(SUBSCRIPTION)
        .data(db)
        .handler(on_user_event())
        .handler(on_session_event())
        .handler(on_suspended())
        .handler(on_reactivated())
}

#[evento::subscription_all]
async fn on_user_event<E: evento::Executor>(
    context: &Context<'_, E>,
    event: RawEvent<User>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let Some(user) = user_projection()
        .load(&event.aggregate_id)
        .execute(context.executor)
        .await?
    else {
        return Ok(());
    };
    upsert(&db, &user).await
}

/// The row of a user as their events leave it, and the sessions a "sign
/// out everywhere" ended, in one transaction.
async fn upsert(db: &Db, user: &UserState) -> anyhow::Result<()> {
    db.write(user, |tx, user| {
        Box::pin(async move {
            execute(
                tx,
                "INSERT INTO users (id, account, label, is_admin, deleted, registered_at,
                    last_sign_in_at, sign_in_count, oauth2_count, passkey_count, has_password,
                    search)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT (id) DO UPDATE SET
                    account = excluded.account, label = excluded.label,
                    is_admin = excluded.is_admin, deleted = excluded.deleted,
                    registered_at = excluded.registered_at,
                    last_sign_in_at = excluded.last_sign_in_at,
                    sign_in_count = excluded.sign_in_count, oauth2_count = excluded.oauth2_count,
                    passkey_count = excluded.passkey_count,
                    has_password = excluded.has_password, search = excluded.search",
                (
                    user.id.as_str(),
                    user.account.as_str(),
                    user.label.as_str(),
                    user.is_admin,
                    user.deleted,
                    user.registered_at as i64,
                    user.last_sign_in().map(|sign_in| sign_in.at as i64),
                    user.sign_ins.len() as i64,
                    user.oauth2_accounts.len() as i64,
                    user.passkeys.len() as i64,
                    user.password.is_some(),
                    search::key(&format!("{}\n{}", user.account, user.label)),
                ),
            )
            .await?;
            if let Some(revoked) = &user.sessions_revoked {
                execute(
                    tx,
                    "UPDATE user_sessions SET ended = 1
                     WHERE user_id = ?1 AND started_at_ms <= ?2 AND (?3 IS NULL OR id <> ?3)",
                    (
                        user.id.as_str(),
                        revoked.at_ms as i64,
                        revoked.except_session.as_deref(),
                    ),
                )
                .await?;
            }
            Ok(())
        })
    })
    .await
}

#[evento::subscription_all]
async fn on_session_event<E: evento::Executor>(
    context: &Context<'_, E>,
    event: RawEvent<Session>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    let Some(session) = session_projection()
        .load(&event.aggregate_id)
        .execute(context.executor)
        .await?
    else {
        return Ok(());
    };
    // Once ended, ended: what a "sign out everywhere" ended stays so.
    db.execute(
        "INSERT INTO user_sessions (id, user_id, started_at, started_at_ms, expires_at, ended,
            user_agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET
            expires_at = excluded.expires_at,
            ended = user_sessions.ended OR excluded.ended",
        (
            session.id.as_str(),
            session.user_id.as_str(),
            session.started_at as i64,
            session.started_at_ms as i64,
            session.expires_at as i64,
            session.ended,
            session.user_agent.as_deref(),
        ),
    )
    .await?;
    Ok(())
}

// A user is suspended, then reactivated, then suspended again, in that
// order: the row is that of the last suspension, and gone once it is over.
#[evento::subscription]
async fn on_suspended<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Suspended>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    db.execute(
        "INSERT INTO user_suspensions (user_id, by_id, at) VALUES (?1, ?2, ?3)
         ON CONFLICT (user_id) DO UPDATE SET by_id = excluded.by_id, at = excluded.at",
        (
            event.aggregate_id.as_str(),
            event.data.by.as_str(),
            event.timestamp as i64,
        ),
    )
    .await?;
    Ok(())
}

#[evento::subscription]
async fn on_reactivated<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<Reactivated>,
) -> anyhow::Result<()> {
    let db: Db = context.extract();
    db.execute(
        "DELETE FROM user_suspensions WHERE user_id = ?1",
        (event.aggregate_id.as_str(),),
    )
    .await?;
    Ok(())
}

/// A user.
#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct UserRow {
    pub id: String,
    /// The address they sign in with.
    pub account: String,
    /// The name they show.
    pub label: String,
    pub is_admin: bool,
    /// Their account is deleted.
    pub deleted: bool,
    /// Unix seconds.
    pub registered_at: i64,
    /// Unix seconds.
    pub last_sign_in_at: Option<i64>,
    pub sign_in_count: i64,
    /// How many accounts of other sites they sign in with.
    pub oauth2_count: i64,
    pub passkey_count: i64,
    pub has_password: bool,
    /// Unix seconds: since when they are suspended, when they are.
    pub suspended_at: Option<i64>,
    /// The administrator who suspended them.
    pub suspended_by: Option<String>,
}

impl UserRow {
    pub fn is_suspended(&self) -> bool {
        self.suspended_at.is_some()
    }

    /// Where their account stands: deleted, it is suspended no more.
    pub fn state(&self) -> State {
        match (self.deleted, self.is_suspended()) {
            (true, _) => State::Deleted,
            (false, true) => State::Suspended,
            (false, false) => State::Active,
        }
    }
}

const ROW: &str = "SELECT id, account, label, is_admin, deleted, registered_at, last_sign_in_at,
        sign_in_count, oauth2_count, passkey_count, has_password,
        (SELECT s.at FROM user_suspensions s WHERE s.user_id = users.id) AS suspended_at,
        (SELECT s.by_id FROM user_suspensions s WHERE s.user_id = users.id) AS suspended_by
    FROM users";

/// A session of a user.
#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct SessionRow {
    /// Unix seconds.
    pub started_at: i64,
    /// Unix seconds.
    pub expires_at: i64,
    pub ended: bool,
    /// The browser it was opened from, as it names itself.
    pub user_agent: Option<String>,
}

impl SessionRow {
    /// Whether it still signs its user in at `now` (unix seconds).
    pub fn is_active_at(&self, now: i64) -> bool {
        !self.ended && self.expires_at > now
    }
}

/// How many users there are whose account is not deleted, as far as admin
/// has followed.
pub async fn count(db: &Db) -> anyhow::Result<u64> {
    let count: i64 = db
        .fetch_scalar("SELECT count(*) FROM users WHERE deleted = 0", ())
        .await?;
    Ok(count.max(0) as u64)
}

/// How many of them are administrators.
pub async fn administrators(db: &Db) -> anyhow::Result<u64> {
    let count: i64 = db
        .fetch_scalar(
            "SELECT count(*) FROM users WHERE deleted = 0 AND is_admin = 1",
            (),
        )
        .await?;
    Ok(count.max(0) as u64)
}

/// Where the account of a user stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It signs in.
    Active,
    Suspended,
    Deleted,
}

impl State {
    pub const ALL: [State; 3] = [State::Active, State::Suspended, State::Deleted];

    /// The word of it, in an address and in the store.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Active => "active",
            State::Suspended => "suspended",
            State::Deleted => "deleted",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == word)
    }
}

/// Which users a list holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filter<'a> {
    /// Those it is found in: their address or their name, whatever the
    /// case and the accents.
    pub q: Option<&'a str>,
    /// Only those whose account stands so.
    pub state: Option<State>,
    /// Only the administrators (`true`), or only those who are not.
    pub admin: Option<bool>,
}

impl Filter<'_> {
    /// How it searches, and the conditions of a statement over `users`
    /// whose parameters `?1` to `?3` are the search, the state and whether
    /// they are administrators.
    fn statement(&self) -> (Search, String) {
        let search = Search::everywhere(self.q);
        let filtered = format!("{} AND {FILTERED}", search.condition(1));
        (search, filtered)
    }
}

const FILTERED: &str = "(?2 IS NULL OR ?2 = CASE
        WHEN deleted THEN 'deleted'
        WHEN EXISTS (SELECT 1 FROM user_suspensions s WHERE s.user_id = users.id) THEN 'suspended'
        ELSE 'active' END)
    AND (?3 IS NULL OR is_admin = ?3)";

/// How many users `filter` holds, deleted or not: everyone without one.
pub async fn found(db: &Db, filter: Filter<'_>) -> anyhow::Result<u64> {
    let (search, filtered) = filter.statement();
    let count: i64 = db
        .fetch_scalar(
            &format!("SELECT count(*) FROM users WHERE {filtered}"),
            (
                search.param(),
                filter.state.map(State::as_str),
                filter.admin,
            ),
        )
        .await?;
    Ok(count.max(0) as u64)
}

/// The users `filter` holds, by name, those whose account is deleted last:
/// `limit` of them from the `offset`th.
pub async fn list(
    db: &Db,
    filter: Filter<'_>,
    offset: i64,
    limit: i64,
) -> anyhow::Result<Vec<UserRow>> {
    let (search, filtered) = filter.statement();
    db.fetch_all(
        &format!(
            "{ROW} WHERE {filtered}
             ORDER BY deleted, label COLLATE NOCASE, id LIMIT ?4 OFFSET ?5"
        ),
        (
            search.param(),
            filter.state.map(State::as_str),
            filter.admin,
            limit,
            offset,
        ),
    )
    .await
}

/// The user `id`, if admin knows of one.
pub async fn get(db: &Db, id: &str) -> anyhow::Result<Option<UserRow>> {
    db.fetch_optional(&format!("{ROW} WHERE id = ?1"), (id,))
        .await
}

/// Whether a session of the user `id` still signs them in at `now` (unix
/// seconds), as far as admin has followed.
pub async fn is_signed_in(db: &Db, id: &str, now: i64) -> anyhow::Result<bool> {
    let active: i64 = db
        .fetch_scalar(
            "SELECT count(*) FROM user_sessions
             WHERE user_id = ?1 AND ended = 0 AND expires_at > ?2",
            (id, now),
        )
        .await?;
    Ok(active > 0)
}

/// Every session admin knows of the user `id`, the most recent first.
pub async fn sessions(db: &Db, id: &str) -> anyhow::Result<Vec<SessionRow>> {
    db.fetch_all(
        "SELECT started_at, expires_at, ended, user_agent FROM user_sessions
         WHERE user_id = ?1 ORDER BY started_at DESC, id",
        (id,),
    )
    .await
}

#[derive(FromRow)]
struct Name {
    id: String,
    label: String,
}

/// The names of the users `ids`, by id: those admin knows of.
pub async fn names(
    db: &Db,
    ids: impl IntoIterator<Item = &str>,
) -> anyhow::Result<HashMap<String, String>> {
    let mut ids: Vec<&str> = ids.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let names: Vec<Name> = db
        .fetch_all(
            &format!(
                "SELECT id, label FROM users WHERE id IN ({})",
                placeholders(ids.len())
            ),
            params_from_iter(ids),
        )
        .await?;
    Ok(names
        .into_iter()
        .map(|name| (name.id, name.label))
        .collect())
}
