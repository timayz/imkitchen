//! The devices a user is signed in on: the `sessions` table their list is
//! read from, each row the snapshot of a projection of the session's
//! stream ([`Kept`]), kept by a projection subscription ([`subscription`]).
//!
//! Identity finds a session by its token and knows no other way to one:
//! the table is what names the sessions of a user. A session that ended
//! loses its row, and so does one that expired, when another is written.
//! One a "sign out everywhere" ended keeps its row until it expires: the
//! revocation is on the stream of the user, and is looked at when the rows
//! are read ([`of`]).
//!
//! Every node runs the subscription over its own file. The rows are read
//! as their streams leave them all the same: the sessions the subscription
//! has not folded yet are read from their streams, so the device a user
//! just signed out is gone from the list they read next.
//!
//! When a session was last used is when it was last written: when it was
//! started, or extended since (`crate::auth` extends one in use a day
//! after it was last written).

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::identity::{Ended, Refreshed, Session, Started};
use timada_core::db::FromRow;
use timada_identity::UserState;

use crate::db::Db;
use crate::rows;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-api/sessions";

/// A session as its row of `sessions` holds it.
#[evento::projection]
#[derive(Debug)]
pub struct Kept {
    pub id: String,
    pub user_id: String,
    /// What the device named itself when it signed in.
    pub user_agent: Option<String>,
    /// Unix seconds of `Started`.
    pub started_at: u64,
    /// The same in milliseconds: what a revocation is compared to.
    pub started_at_ms: u64,
    /// Unix seconds.
    pub expires_at: u64,
    /// Unix seconds of the last event.
    pub last_used_at: u64,
    pub ended: bool,
}

fn projection<E: Executor>(db: Db) -> Projection<E, Kept> {
    Projection::new::<Session>()
        .handler(on_started())
        .handler(on_refreshed())
        .handler(on_ended())
        .data(db)
}

/// Keeps the row of each session in `db` as its stream leaves it. Start it
/// over a handle that reads this node's file as it stands: what it loads is
/// behind the event it handles.
pub fn subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, Kept> {
    projection(db).subscription(SUBSCRIPTION)
}

#[evento::handler]
async fn on_started(event: Event<Started>, session: &mut Kept) -> anyhow::Result<()> {
    session.id = event.aggregate_id.to_owned();
    session.user_id = event.data.user_id.to_owned();
    session.user_agent = event.data.user_agent.to_owned();
    session.started_at = event.timestamp;
    session.started_at_ms = event.timestamp * 1000 + u64::from(event.timestamp_subsec);
    session.expires_at = event.data.expires_at;
    session.last_used_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_refreshed(event: Event<Refreshed>, session: &mut Kept) -> anyhow::Result<()> {
    session.expires_at = event.data.expires_at;
    session.last_used_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_ended(_event: Event<Ended>, session: &mut Kept) -> anyhow::Result<()> {
    session.ended = true;
    Ok(())
}

/// The row of a session, and how far its stream was folded into it.
#[derive(FromRow)]
struct Row {
    id: String,
    user_id: String,
    user_agent: Option<String>,
    started_at: i64,
    started_at_ms: i64,
    expires_at: i64,
    last_used_at: i64,
    cursor: String,
    aggregate_version: i64,
}

impl<E: Executor> Snapshot<E> for Kept {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        let row: Option<Row> = db
            .fetch_optional(
                "SELECT id, user_id, user_agent, started_at, started_at_ms, expires_at,
                    last_used_at, cursor, aggregate_version
                 FROM sessions WHERE id = ?1",
                (context.id.as_str(),),
            )
            .await?;
        Ok(row.map(|row| Kept {
            id: row.id,
            user_id: row.user_id,
            user_agent: row.user_agent,
            started_at: row.started_at as u64,
            started_at_ms: row.started_at_ms as u64,
            expires_at: row.expires_at as u64,
            last_used_at: row.last_used_at as u64,
            ended: false,
            cursor: row.cursor,
            aggregate_version: row.aggregate_version as u16,
            ..Default::default()
        }))
    }

    /// A session that ended loses its row: loading it again folds its
    /// stream from the start, which says it ended. Those that expired
    /// lose theirs as another is written.
    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        if self.ended {
            db.execute("DELETE FROM sessions WHERE id = ?1", (context.id.as_str(),))
                .await?;
            return Ok(());
        }
        db.execute(
            "INSERT INTO sessions (id, user_id, user_agent, started_at, started_at_ms, expires_at,
                last_used_at, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (id) DO UPDATE SET
                expires_at = excluded.expires_at, last_used_at = excluded.last_used_at,
                cursor = excluded.cursor, aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                self.user_id.as_str(),
                self.user_agent.as_deref(),
                self.started_at as i64,
                self.started_at_ms as i64,
                self.expires_at as i64,
                self.last_used_at as i64,
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        db.execute(
            "DELETE FROM sessions WHERE expires_at <= ?1",
            (timada_core::unix_now() as i64,),
        )
        .await?;
        Ok(())
    }
}

/// One row of `sessions`: what the list shows of a session.
#[derive(Debug, Clone, FromRow, PartialEq, Eq)]
pub struct SessionRow {
    pub id: String,
    pub user_agent: Option<String>,
    /// Unix seconds.
    pub started_at: i64,
    pub started_at_ms: i64,
    /// Unix seconds.
    pub last_used_at: i64,
}

impl From<Kept> for SessionRow {
    fn from(session: Kept) -> Self {
        Self {
            id: session.id,
            user_agent: session.user_agent,
            started_at: session.started_at as i64,
            started_at_ms: session.started_at_ms as i64,
            last_used_at: session.last_used_at as i64,
        }
    }
}

/// The session `id` as `executor` reads its stream: `None` for one that
/// does not exist.
pub async fn read<E: Executor>(executor: &E, db: &Db, id: &str) -> anyhow::Result<Option<Kept>> {
    projection(db.clone()).load(id).execute(executor).await
}

/// The sessions that sign `user` in at `now` (unix seconds), as `executor`
/// reads their streams, in no order: neither ended, nor expired, nor ended
/// by the last "sign out everywhere" of the user.
pub async fn of<E: Executor>(
    executor: &E,
    db: &Db,
    user: &UserState,
    now: u64,
) -> anyhow::Result<Vec<SessionRow>> {
    // The sessions written within the moment, whoever's they are, are read
    // from their streams: a handful at most. Before the rows, as
    // `crate::rows` says.
    let behind = rows::behind::<Session, E>(executor, SUBSCRIPTION).await?;
    let mut written = Vec::new();
    for id in behind.known() {
        written.extend(read(executor, db, id).await?);
    }
    let mut rows: Vec<SessionRow> = db
        .fetch_all(
            "SELECT id, user_agent, started_at, started_at_ms, last_used_at
             FROM sessions INDEXED BY sessions_of
             WHERE user_id = ?1 AND expires_at > ?2",
            (user.id.as_str(), now as i64),
        )
        .await?;
    // Those alone: when the subscription is catching up and which rows are
    // behind is not known, the rows are answered as they are.
    rows.retain(|row| !written.iter().any(|session| session.id == row.id));
    let theirs = written
        .into_iter()
        .filter(|session| session.user_id == user.id && !session.ended && session.expires_at > now);
    rows.extend(theirs.map(SessionRow::from));
    rows.retain(|row| !revoked(user, &row.id, row.started_at_ms as u64));
    Ok(rows)
}

/// Whether the last "sign out everywhere" of `user` ended the session
/// `id`, started at `started_at_ms`.
pub fn revoked(user: &UserState, id: &str, started_at_ms: u64) -> bool {
    user.sessions_revoked.as_ref().is_some_and(|revocation| {
        started_at_ms <= revocation.at_ms && revocation.except_session.as_deref() != Some(id)
    })
}

/// What a device names itself as, read from its `User-Agent`: the
/// application that signed in, and the system it runs on. Each is left out
/// when the device does not say it in a way known here.
pub fn device(user_agent: Option<&str>) -> (Option<&'static str>, Option<&'static str>) {
    let Some(agent) = user_agent else {
        return (None, None);
    };
    let says = |word: &str| agent.contains(word);
    // The browsers name each other: the most particular word first.
    let app = if agent.starts_with("imkitchen") {
        Some("imkitchen")
    } else if says("Edg/") || says("EdgA/") || says("EdgiOS/") {
        Some("Edge")
    } else if says("OPR/") {
        Some("Opera")
    } else if says("Firefox/") || says("FxiOS/") {
        Some("Firefox")
    } else if says("Chrome/") || says("CriOS/") {
        Some("Chrome")
    } else if says("Safari/") {
        Some("Safari")
    } else {
        None
    };
    // Android says Linux too, and an iPhone Mac OS X.
    let system = if says("Android") {
        Some("Android")
    } else if says("iPhone") || says("iPad") || says("iOS") {
        Some("iOS")
    } else if says("Windows") {
        Some("Windows")
    } else if says("CrOS") {
        Some("ChromeOS")
    } else if says("Mac OS X") || says("Macintosh") {
        Some("macOS")
    } else if says("Linux") {
        Some("Linux")
    } else {
        None
    };
    (app, system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_named_from_what_it_says() {
        for (agent, named) in [
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
                (Some("Firefox"), Some("Linux")),
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
                (Some("Edge"), Some("Windows")),
            ),
            (
                "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/140.0.0.0 Mobile Safari/537.36",
                (Some("Chrome"), Some("Android")),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 \
                 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1",
                (Some("Safari"), Some("iOS")),
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
                 (KHTML, like Gecko) Version/18.5 Safari/605.1.15",
                (Some("Safari"), Some("macOS")),
            ),
            (
                "imkitchen-mobile/2.0.0 (Android 15)",
                (Some("imkitchen"), Some("Android")),
            ),
            (
                "imkitchen-mobile/2.0.0 (iOS 18.5)",
                (Some("imkitchen"), Some("iOS")),
            ),
            ("curl/8.14.1", (None, None)),
        ] {
            assert_eq!(device(Some(agent)), named, "{agent}");
        }
        assert_eq!(device(None), (None, None));
    }
}
