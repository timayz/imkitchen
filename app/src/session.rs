//! The session of a user, as their browser keeps it.
//!
//! The api holds the sessions; the browser holds the token of its own, in a
//! private (encrypted, authenticated) cookie no script reads, for as long as
//! the api says the session lasts: closing the browser does not end it.
//! The token is kept nowhere else: what app follows of a session is under a
//! hash of it (`crate::sessions`).
//!
//! Beside it goes a second cookie, the marker ([`MARKER`]): it says a
//! session is there and nothing else. It is what the gateway in front of
//! imkitchen routes the main domain on, to app when it is there and to www
//! when it is not, without being able to read the first. The two are
//! written together and taken back together; the marker alone opens
//! nothing.
//!
//! A third one is kept a few seconds by a browser that just handed a
//! command ([`CHANGED`]): the pages read meanwhile do not go by what app
//! has followed, which is a moment behind what the command did.
//!
//! A visitor who was mailed a code keeps a fourth one meanwhile
//! ([`Pending`]): what they typed before it, for the page that asks the
//! code to ask nothing else.

use serde::{Deserialize, Serialize};
use timada_core::unix_now;
use topcoat::{
    context::{Cx, context},
    cookie::{
        Cookie, Cookies, Key, SameSite, UnparsedCookieStore, cookie_store, cookies,
        private_cookies, time,
    },
};

use crate::config::{ServerConfig, SessionConfig};

const COOKIE: &str = "session";

/// The name of the marker cookie: what the gateway matches.
pub const MARKER: &str = "signed_in";

/// What the marker holds. Its being there is all it says.
const MARKED: &str = "1";

/// The name of the cookie of a browser that just handed a command.
pub const CHANGED: &str = "changed";

/// How long a browser keeps it, in seconds: longer than app takes to follow
/// what a command wrote, a second or two.
const CHANGED_FOR_SECS: u64 = 10;

/// The cookie of what a visitor typed before a code was mailed to them.
const PENDING: &str = "pending";

/// The pages it is sent back to: the ones a visitor signs in on, registers
/// on and sets a new password on.
const PENDING_PATH: &str = "/auth";

/// How long a browser keeps it, in seconds: a little longer than a code
/// lasts.
const PENDING_FOR_SECS: u64 = 15 * 60;

/// How the browsers keep their sessions.
pub struct Sessions {
    /// What the cookie is encrypted under.
    pub key: Key,
    /// Whether the cookies are only ever sent over HTTPS.
    pub secure: bool,
}

impl Sessions {
    /// From the configuration. Without a key, one is drawn now: fine for
    /// one app alone, whose users then sign in again each time it starts.
    pub fn new(session: &SessionConfig, server: &ServerConfig) -> Self {
        let key = match &session.key {
            Some(key) => Key::derive_from(key.expose().as_bytes()),
            None => {
                tracing::warn!(
                    "session.key is not set: whoever is signed in signs in again after a restart"
                );
                Key::generate()
            }
        };
        Self {
            key,
            secure: server.secure(),
        }
    }
}

/// Whether the cookies are only ever sent over HTTPS, for the pages.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Secure(pub bool);

/// What a browser keeps of its session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    pub token: String,
    /// Unix seconds: when the api ends the session, if it is not used.
    pub expires_at: u64,
}

/// How the two cookies are written over `jar`, kept for `max_age_secs`.
fn written<'a>(cx: &Cx, jar: impl Cookies + 'a, max_age_secs: u64) -> impl Cookies + 'a {
    written_under(cx, jar, max_age_secs, "/")
}

/// How a cookie only sent back under `path` is written over `jar`.
fn written_under<'a>(
    cx: &Cx,
    jar: impl Cookies + 'a,
    max_age_secs: u64,
    path: &'static str,
) -> impl Cookies + 'a {
    let max_age = i64::try_from(max_age_secs).unwrap_or(i64::MAX);
    jar.default_same_site(SameSite::Lax)
        .default_path(path)
        .default_http_only(true)
        .default_secure(context::<Secure>(cx).0)
        .default_max_age(time::Duration::seconds(max_age))
}

/// The cookie of the session, kept for `max_age_secs` when it is written.
fn store(cx: &Cx, max_age_secs: u64) -> UnparsedCookieStore<Kept, impl Cookies + '_> {
    cookie_store(written(cx, private_cookies(cx), max_age_secs), COOKIE)
}

/// The session this browser keeps, if any: one the api may have ended.
pub fn kept(cx: &Cx) -> Option<Kept> {
    Some(store(cx, 0).parse().ok()??.get())
}

/// Whether this browser says it keeps a session, with one or with the
/// marker: what there is to take back when the api knows none.
pub fn claimed(cx: &Cx) -> bool {
    cookies(cx).get(COOKIE).is_some() || marked(cx)
}

/// Whether this browser keeps the marker.
pub fn marked(cx: &Cx) -> bool {
    cookies(cx).get(MARKER).is_some()
}

/// Keeps `session` on this browser until the api ends it, the marker beside
/// it for as long.
pub fn keep(cx: &Cx, session: Kept) -> topcoat::Result<()> {
    let lasts = session.expires_at.saturating_sub(unix_now());
    store(cx, lasts).set(session).commit()?;
    written(cx, cookies(cx), lasts).add(Cookie::new(MARKER, MARKED));
    Ok(())
}

/// Forgets the session this browser keeps, and the marker with it.
pub fn forget(cx: &Cx) {
    store(cx, 0).remove();
    let plain = written(cx, cookies(cx), 0);
    plain.remove(Cookie::from(MARKER));
    plain.remove(Cookie::from(CHANGED));
}

/// Whether this browser handed a command a moment ago: what app has
/// followed may not hold what it did yet.
pub fn changed(cx: &Cx) -> bool {
    cookies(cx).get(CHANGED).is_some()
}

/// Notes on this browser that it hands a command, for the pages it reads
/// in the next seconds.
pub fn change(cx: &Cx) {
    written(cx, cookies(cx), CHANGED_FOR_SECS).add(Cookie::new(CHANGED, MARKED));
}

/// What a visitor typed before a code was mailed to them: the page that
/// asks the code hands it to the api again, with the code. Kept by the
/// browser like the session is, in a private cookie no script reads, and
/// never written into a page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pending {
    /// The form it was typed in: what one kept is no use to another.
    pub form: Form,
    pub email: String,
    pub password: String,
}

/// Which of the three a form of `/auth` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    SigningIn,
    Registering,
    /// Setting a new password for an account.
    Resetting,
}

fn pending_store(cx: &Cx, max_age_secs: u64) -> UnparsedCookieStore<Pending, impl Cookies + '_> {
    let jar = written_under(cx, private_cookies(cx), max_age_secs, PENDING_PATH);
    cookie_store(jar, PENDING)
}

/// What this browser keeps of a form a code was mailed for, if anything.
pub fn pending(cx: &Cx) -> Option<Pending> {
    Some(pending_store(cx, 0).parse().ok()??.get())
}

/// Keeps `pending` on this browser for as long as its code may be typed.
pub fn keep_pending(cx: &Cx, pending: Pending) -> topcoat::Result<()> {
    pending_store(cx, PENDING_FOR_SECS).set(pending).commit()?;
    Ok(())
}

/// Forgets what this browser kept of a form.
pub fn forget_pending(cx: &Cx) {
    pending_store(cx, 0).remove();
}
