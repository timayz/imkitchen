//! What app knows of the sessions and of the users they sign in: who reads
//! a page, and the devices an account is signed in on.
//!
//! The api holds the sessions and app follows them, like the rest: a
//! session is a projection of its stream ([`SessionState`]) whose snapshot
//! is its row of the `sessions` table, and a user one of theirs
//! ([`UserState`]) in the `users` table, each kept by a projection
//! subscription ([`subscription`], [`users_subscription`]). Of a user app
//! keeps what it shows: their address and their name, and the last time
//! they signed out everywhere. The api does not tell app the hash of a
//! password.
//!
//! A row of `sessions` is under the id of its stream, which is a hash of
//! the token ([`id_of`]): the token itself is in the cookie of its browser
//! and nowhere in the store, and nothing read from the store signs anyone
//! in.
//!
//! Who a token signs in is read from the two rows ([`row_of`]), without
//! asking the api anything: a moment behind what the api wrote. A page that
//! follows a command, and one whose session app has not followed yet (it
//! just signed in), reads the same from the rows and the events written
//! after them ([`of`]).
//!
//! A session that ended keeps its row until it expires, so its browser is
//! signed out without the api; those that expired lose theirs as another
//! is written. A user whose account was deleted loses their row, and their
//! sessions theirs: what their browsers still keep, the api's events say
//! is over.
//!
//! The api extends a session that is used, and notes once a day that it
//! was: it sees the commands of a user, not the pages they read. So that a
//! session whose user only reads goes on, app tells the api once a day
//! that it is in use ([`InUse`]), on its own time: no page waits for it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::identity::{
    Deleted, EmailAdded, EmailRegistered, Ended, ProfileUpdated, Refreshed, Registered,
    RootEstablished, Session as SessionStream, SessionsRevoked, Started, User, session_id,
};
use sha2::{Digest, Sha256};
use timada_core::db::FromRow;
use timada_core::unix_now;

use crate::api::Account;
use crate::db::Db;

/// The cursor identity of the subscription of the sessions, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-app/sessions";

/// The same for the users.
pub const USERS_SUBSCRIPTION: &str = "imkitchen-app/users";

/// How long a session in use goes before the api is told it is, in
/// seconds: what the api itself notes a session it sees used by.
const USE_NOTED_EVERY_SECS: u64 = 24 * 3600;

/// How long the api is left alone once it was told a session is in use,
/// whether it heard or not.
const TOLD_EVERY: Duration = Duration::from_secs(3600);

/// How many sessions are remembered as told of at most.
const MOST_TOLD: usize = 10_000;

/// The id of the session `token` opened: of its stream, and of its row.
/// A hash of the token, as the api derives it.
pub fn id_of(token: &str) -> String {
    session_id(&Sha256::digest(token.as_bytes()).into())
}

/// A session, as its stream leaves it.
#[evento::projection]
#[derive(Debug)]
pub struct SessionState {
    pub user_id: String,
    /// What the device named itself when it signed in.
    pub user_agent: Option<String>,
    /// Unix seconds of `Started`.
    pub started_at: u64,
    /// The same in milliseconds: what a revocation is compared to.
    pub started_at_ms: u64,
    /// Unix seconds.
    pub expires_at: u64,
    /// Unix seconds of the last event that says it is used.
    pub last_used_at: u64,
    pub ended: bool,
}

fn projection<E: Executor>(db: Db) -> Projection<E, SessionState> {
    Projection::new::<SessionStream>()
        .handler(on_started())
        .handler(on_refreshed())
        .handler(on_ended())
        .data(db)
}

/// Keeps the row of each session in `db` as its stream leaves it.
pub fn subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, SessionState> {
    projection(db).subscription(SUBSCRIPTION)
}

#[evento::handler]
async fn on_started(event: Event<Started>, session: &mut SessionState) -> anyhow::Result<()> {
    session.user_id = event.data.user_id.to_owned();
    session.user_agent = event.data.user_agent.to_owned();
    session.started_at = event.timestamp;
    session.started_at_ms = event.timestamp * 1000 + u64::from(event.timestamp_subsec);
    session.expires_at = event.data.expires_at;
    session.last_used_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_refreshed(event: Event<Refreshed>, session: &mut SessionState) -> anyhow::Result<()> {
    session.expires_at = event.data.expires_at;
    session.last_used_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_ended(_event: Event<Ended>, session: &mut SessionState) -> anyhow::Result<()> {
    session.ended = true;
    Ok(())
}

/// The row of a session, and how far its stream was folded into it.
#[derive(FromRow)]
struct SessionRow {
    id: String,
    user_id: String,
    user_agent: Option<String>,
    started_at: i64,
    started_at_ms: i64,
    expires_at: i64,
    last_used_at: i64,
    ended: i64,
    cursor: String,
    aggregate_version: i64,
}

const SESSION_COLUMNS: &str = "id, user_id, user_agent, started_at, started_at_ms, expires_at, \
                               last_used_at, ended, cursor, aggregate_version";

impl SessionRow {
    fn state(self) -> (String, SessionState) {
        let state = SessionState {
            user_id: self.user_id,
            user_agent: self.user_agent,
            started_at: self.started_at as u64,
            started_at_ms: self.started_at_ms as u64,
            expires_at: self.expires_at as u64,
            last_used_at: self.last_used_at as u64,
            ended: self.ended != 0,
            cursor: self.cursor,
            aggregate_version: self.aggregate_version as u16,
            ..Default::default()
        };
        (self.id, state)
    }
}

async fn session_row(db: &Db, id: &str) -> anyhow::Result<Option<SessionState>> {
    let row: Option<SessionRow> = db
        .fetch_optional(
            &format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE id = ?1"),
            (id,),
        )
        .await?;
    Ok(row.map(|row| row.state().1))
}

impl<E: Executor> Snapshot<E> for SessionState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        session_row(&db, context.id.as_str()).await
    }

    /// A session that ended keeps its row, which says so: its browser is
    /// signed out by it. Those that expired lose theirs as another is
    /// written.
    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        db.execute(
            "INSERT INTO sessions (id, user_id, user_agent, started_at, started_at_ms, expires_at,
                last_used_at, ended, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (id) DO UPDATE SET
                expires_at = excluded.expires_at, last_used_at = excluded.last_used_at,
                ended = excluded.ended, cursor = excluded.cursor,
                aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                self.user_id.as_str(),
                self.user_agent.as_deref(),
                self.started_at as i64,
                self.started_at_ms as i64,
                self.expires_at as i64,
                self.last_used_at as i64,
                i64::from(self.ended),
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        db.execute(
            "DELETE FROM sessions WHERE expires_at <= ?1",
            (unix_now() as i64,),
        )
        .await?;
        Ok(())
    }
}

/// The last "sign out everywhere" of a user: the sessions started up to it
/// are over, but the one that asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revocation {
    /// Unix milliseconds.
    pub at_ms: u64,
    /// The id of the session it spared.
    pub except: Option<String>,
}

impl Revocation {
    fn ended(&self, id: &str, session: &SessionState) -> bool {
        session.started_at_ms <= self.at_ms && self.except.as_deref() != Some(id)
    }
}

/// What app shows of a user, and what ended their sessions, as their
/// stream leaves them.
#[evento::projection]
#[derive(Debug)]
pub struct UserState {
    /// The address they sign in with.
    pub email: String,
    pub name: String,
    pub revoked: Option<Revocation>,
    /// Their account was deleted.
    pub deleted: bool,
}

fn users_projection<E: Executor>(db: Db) -> Projection<E, UserState> {
    Projection::new::<User>()
        .handler(on_registered())
        .handler(on_root_established())
        .handler(on_profile_updated())
        .handler(on_email_registered())
        .handler(on_email_added())
        .handler(on_sessions_revoked())
        .handler(on_deleted())
        .data(db)
}

/// Keeps the row of each user in `db` as their stream leaves them.
pub fn users_subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, UserState> {
    users_projection(db).subscription(USERS_SUBSCRIPTION)
}

#[evento::handler]
async fn on_registered(event: Event<Registered>, user: &mut UserState) -> anyhow::Result<()> {
    user.email = event.data.account.to_owned();
    user.name = event.data.label.to_owned();
    Ok(())
}

/// Root goes by its address.
#[evento::handler]
async fn on_root_established(
    event: Event<RootEstablished>,
    user: &mut UserState,
) -> anyhow::Result<()> {
    user.email = event.data.email.to_owned();
    user.name = event.data.email.to_owned();
    Ok(())
}

#[evento::handler]
async fn on_profile_updated(
    event: Event<ProfileUpdated>,
    user: &mut UserState,
) -> anyhow::Result<()> {
    user.email = event.data.account.to_owned();
    user.name = event.data.label.to_owned();
    Ok(())
}

#[evento::handler]
async fn on_email_registered(
    event: Event<EmailRegistered>,
    user: &mut UserState,
) -> anyhow::Result<()> {
    user.email = event.data.email.to_owned();
    user.name = event.data.label.to_owned();
    Ok(())
}

/// A user who signed in another way gains an address: the one their
/// account goes by stays.
#[evento::handler]
async fn on_email_added(_event: Event<EmailAdded>, _user: &mut UserState) -> anyhow::Result<()> {
    Ok(())
}

#[evento::handler]
async fn on_sessions_revoked(
    event: Event<SessionsRevoked>,
    user: &mut UserState,
) -> anyhow::Result<()> {
    user.revoked = Some(Revocation {
        at_ms: event.timestamp * 1000 + u64::from(event.timestamp_subsec),
        except: event.data.except_session.to_owned(),
    });
    Ok(())
}

#[evento::handler]
async fn on_deleted(_event: Event<Deleted>, user: &mut UserState) -> anyhow::Result<()> {
    user.deleted = true;
    Ok(())
}

/// The row of a user, and how far their stream was folded into it.
#[derive(FromRow)]
struct UserRow {
    email: String,
    name: String,
    revoked_at_ms: Option<i64>,
    revoked_except: Option<String>,
    cursor: String,
    aggregate_version: i64,
}

async fn user_row(db: &Db, id: &str) -> anyhow::Result<Option<UserState>> {
    let row: Option<UserRow> = db
        .fetch_optional(
            "SELECT email, name, revoked_at_ms, revoked_except, cursor, aggregate_version
             FROM users WHERE id = ?1",
            (id,),
        )
        .await?;
    Ok(row.map(|row| UserState {
        email: row.email,
        name: row.name,
        revoked: row.revoked_at_ms.map(|at_ms| Revocation {
            at_ms: at_ms as u64,
            except: row.revoked_except,
        }),
        cursor: row.cursor,
        aggregate_version: row.aggregate_version as u16,
        ..Default::default()
    }))
}

impl<E: Executor> Snapshot<E> for UserState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        user_row(&db, context.id.as_str()).await
    }

    /// A user whose account was deleted loses their row, and the sessions
    /// app holds of them theirs: loading them again folds their stream
    /// from the start, which says they are deleted.
    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        if self.deleted {
            db.execute("DELETE FROM users WHERE id = ?1", (context.id.as_str(),))
                .await?;
            db.execute(
                "DELETE FROM sessions WHERE user_id = ?1",
                (context.id.as_str(),),
            )
            .await?;
            return Ok(());
        }
        let revoked = self.revoked.as_ref();
        db.execute(
            "INSERT INTO users (id, email, name, revoked_at_ms, revoked_except, cursor,
                aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET
                email = excluded.email, name = excluded.name,
                revoked_at_ms = excluded.revoked_at_ms,
                revoked_except = excluded.revoked_except, cursor = excluded.cursor,
                aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                self.email.as_str(),
                self.name.as_str(),
                revoked.map(|revoked| revoked.at_ms as i64),
                revoked.and_then(|revoked| revoked.except.as_deref()),
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        Ok(())
    }
}

/// A session that signs its user in: a device of theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// What the device named itself when it signed in.
    pub user_agent: Option<String>,
    /// Unix seconds.
    pub started_at: u64,
    /// Unix seconds: when the api ends it, if it is not used.
    pub expires_at: u64,
    /// Unix seconds, exact to the day.
    pub last_used_at: u64,
}

impl Session {
    fn of(id: &str, session: SessionState) -> Self {
        Self {
            id: id.to_owned(),
            user_agent: session.user_agent,
            started_at: session.started_at,
            expires_at: session.expires_at,
            last_used_at: session.last_used_at,
        }
    }

    /// Whether the api is to be told it is in use at `now`: it has not
    /// noted so for a day.
    pub fn use_unnoted(&self, now: u64) -> bool {
        self.last_used_at + USE_NOTED_EVERY_SECS <= now
    }
}

/// Who reads a page: their session, and who it signs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub session: Session,
    pub user: Account,
}

/// What is known of the session a browser keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// It signs its user in.
    Reads(Reader),
    /// It is over: ended, expired, or its user signed out everywhere or
    /// deleted their account.
    Over,
    /// Not followed yet, the session or its user: what it is, the api's
    /// events say.
    Unknown,
}

/// What a session and its user make of the session `id` at `now` (unix
/// seconds), each `None` when it is not known.
fn known(id: &str, session: Option<SessionState>, user: Option<UserState>, now: u64) -> Known {
    let Some(session) = session else {
        return Known::Unknown;
    };
    if session.ended || session.expires_at <= now {
        return Known::Over;
    }
    let Some(user) = user else {
        return Known::Unknown;
    };
    if user.deleted
        || user
            .revoked
            .as_ref()
            .is_some_and(|revoked| revoked.ended(id, &session))
    {
        return Known::Over;
    }
    Known::Reads(Reader {
        user: Account {
            id: session.user_id.clone(),
            email: user.email,
            name: user.name,
        },
        session: Session::of(id, session),
    })
}

/// What the rows say of the session `id` at `now` (unix seconds): a moment
/// behind the api, and without asking it.
pub async fn row_of(db: &Db, id: &str, now: u64) -> anyhow::Result<Known> {
    let Some(session) = session_row(db, id).await? else {
        return Ok(Known::Unknown);
    };
    let user = user_row(db, &session.user_id).await?;
    Ok(known(id, Some(session), user, now))
}

/// Who the session `id` signs in at `now` (unix seconds), as the streams
/// leave it: the rows and the events written after them, read from the
/// api. `None` when it signs nobody in, or is no session at all.
pub async fn of<E: Executor>(
    executor: &E,
    db: &Db,
    id: &str,
    now: u64,
) -> anyhow::Result<Option<Reader>> {
    let Some(session) = projection(db.clone()).load(id).execute(executor).await? else {
        return Ok(None);
    };
    let user = users_projection(db.clone())
        .load(session.user_id.as_str())
        .execute(executor)
        .await?
        // A session of nobody signs nobody in.
        .unwrap_or_else(|| UserState {
            deleted: true,
            ..Default::default()
        });
    Ok(match known(id, Some(session), Some(user), now) {
        Known::Reads(reader) => Some(reader),
        Known::Over | Known::Unknown => None,
    })
}

/// The rows of the sessions of `user_id` that neither ended nor expired at
/// `now`, by id.
async fn rows_of(db: &Db, user_id: &str, now: u64) -> anyhow::Result<Vec<(String, SessionState)>> {
    let rows: Vec<SessionRow> = db
        .fetch_all(
            &format!(
                "SELECT {SESSION_COLUMNS} FROM sessions
                 WHERE user_id = ?1 AND ended = 0 AND expires_at > ?2"
            ),
            (user_id, now as i64),
        )
        .await?;
    Ok(rows.into_iter().map(SessionRow::state).collect())
}

/// The devices `user_id` is signed in on at `now` (unix seconds), as the
/// rows hold them, in no order: a moment behind the api.
pub async fn devices_kept(db: &Db, user_id: &str, now: u64) -> anyhow::Result<Vec<Session>> {
    let revoked = user_row(db, user_id).await?.and_then(|user| user.revoked);
    let rows = rows_of(db, user_id, now).await?;
    Ok(rows
        .into_iter()
        .filter(|(id, session)| !revoked.as_ref().is_some_and(|by| by.ended(id, session)))
        .map(|(id, session)| Session::of(&id, session))
        .collect())
}

/// The same as the streams leave them: each session app holds and their
/// user, read with the events written after their rows. The device a user
/// just signed out is not among them.
pub async fn devices<E: Executor>(
    executor: &E,
    db: &Db,
    user_id: &str,
    now: u64,
) -> anyhow::Result<Vec<Session>> {
    let revoked = users_projection(db.clone())
        .load(user_id)
        .execute(executor)
        .await?
        .and_then(|user| user.revoked);
    let mut devices = Vec::new();
    for (id, _) in rows_of(db, user_id, now).await? {
        let loaded = projection(db.clone())
            .load(id.as_str())
            .execute(executor)
            .await?;
        let Some(session) = loaded else { continue };
        if session.ended
            || session.expires_at <= now
            || revoked.as_ref().is_some_and(|by| by.ended(&id, &session))
        {
            continue;
        }
        devices.push(Session::of(&id, session));
    }
    Ok(devices)
}

/// The sessions the api was told are in use, and when: so that it is told
/// once, and not by every page read until app follows what it then wrote.
/// Each replica remembers for itself; nothing depends on it.
#[derive(Default)]
pub struct InUse {
    told: Mutex<HashMap<String, Instant>>,
}

impl InUse {
    /// Whether the api is to be told now that the session `id` is in use:
    /// it was not within [`TOLD_EVERY`]. Saying yes notes that it is.
    pub fn tell(&self, id: &str) -> bool {
        let now = Instant::now();
        // Nothing is left half written by a thread that panicked.
        let mut told = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if told
            .get(id)
            .is_some_and(|at| now.duration_since(*at) < TOLD_EVERY)
        {
            return false;
        }
        if told.len() >= MOST_TOLD {
            told.retain(|_, at| now.duration_since(*at) < TOLD_EVERY);
            if told.len() >= MOST_TOLD {
                told.clear();
            }
        }
        told.insert(id.to_owned(), now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(started_at: u64, expires_at: u64) -> SessionState {
        SessionState {
            user_id: "alice".to_owned(),
            started_at,
            started_at_ms: started_at * 1000,
            expires_at,
            last_used_at: started_at,
            ..Default::default()
        }
    }

    fn alice() -> UserState {
        UserState {
            email: "alice@example.com".to_owned(),
            name: "Alice".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn a_session_signs_in_until_it_is_over() {
        let reads = known("phone", Some(session(10, 100)), Some(alice()), 50);
        let Known::Reads(reader) = reads else {
            panic!("{reads:?}");
        };
        assert_eq!(reader.session.id, "phone");
        assert_eq!(reader.session.expires_at, 100);
        assert_eq!(
            reader.user,
            Account {
                id: "alice".to_owned(),
                email: "alice@example.com".to_owned(),
                name: "Alice".to_owned(),
            }
        );

        // Expired, or ended.
        assert_eq!(
            known("phone", Some(session(10, 100)), Some(alice()), 100),
            Known::Over
        );
        let ended = SessionState {
            ended: true,
            ..session(10, 100)
        };
        assert_eq!(known("phone", Some(ended), Some(alice()), 50), Known::Over);

        // Its user signed out everywhere, but on the device that asked;
        // what signed in since is not ended by it.
        let revoked = UserState {
            revoked: Some(Revocation {
                at_ms: 20_000,
                except: Some("laptop".to_owned()),
            }),
            ..alice()
        };
        let of = |id: &str, started_at| {
            known(
                id,
                Some(session(started_at, 100)),
                Some(revoked.clone()),
                50,
            )
        };
        assert_eq!(of("phone", 10), Known::Over);
        assert!(matches!(of("laptop", 10), Known::Reads(_)));
        assert!(matches!(of("phone", 21), Known::Reads(_)));

        // Their account was deleted.
        let deleted = UserState {
            deleted: true,
            ..alice()
        };
        assert_eq!(
            known("phone", Some(session(10, 100)), Some(deleted), 50),
            Known::Over
        );

        // What app has not followed is not said to be over.
        assert_eq!(known("phone", None, None, 50), Known::Unknown);
        assert_eq!(
            known("phone", Some(session(10, 100)), None, 50),
            Known::Unknown
        );
        // Unless the session says it by itself.
        assert_eq!(
            known("phone", Some(session(10, 100)), None, 100),
            Known::Over
        );
    }

    #[test]
    fn the_id_of_a_session_is_not_its_token() {
        let id = id_of("the token");
        assert_eq!(id, id_of("the token"));
        assert_ne!(id, id_of("another token"));
        assert!(!id.contains("the token"));
    }

    #[test]
    fn the_api_is_told_once_that_a_session_is_in_use() {
        let now = 10 * USE_NOTED_EVERY_SECS;
        let used = |last_used_at| Session {
            last_used_at,
            ..Session::of("phone", session(0, u64::MAX))
        };
        assert!(!used(now - 60).use_unnoted(now));
        assert!(used(now - USE_NOTED_EVERY_SECS).use_unnoted(now));

        let in_use = InUse::default();
        assert!(in_use.tell("phone"));
        assert!(!in_use.tell("phone"));
        assert!(in_use.tell("laptop"));
    }
}
