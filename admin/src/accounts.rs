//! Who the sessions sign in, as the api last said: remembered a moment, so
//! that a page is not kept waiting for the api to say it again.
//!
//! The api holds the sessions, and admin asks it whose a token is. What it
//! answers is kept here, by token, for [`REMEMBERED_FOR`]: the pages read
//! meanwhile ask nothing. A session that ended, or one of somebody who is
//! an administrator no more, reads that much longer, and no more; it does
//! nothing: the api is asked again before every command, and is handed the
//! token with it.
//!
//! What is remembered past that is not thrown away: it is what admin goes
//! by while the api cannot be asked ([`Accounts::put_off`]), so its pages
//! are read while the api is away. Nothing is kept past the end of a
//! session, and nothing outlives admin.
//!
//! What an administrator does here to a user who reads admin too (signed
//! out, suspended, deleted, an administrator no more) is not waited out:
//! what is remembered of that user is forgotten with it
//! ([`Accounts::forget_user`]).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use timada_core::unix_now;

use crate::api::Me;

/// How long what the api said of a session is gone by without asking again.
pub const REMEMBERED_FOR: Duration = Duration::from_secs(30);

/// How long the api is left alone once it could not be asked.
const PUT_OFF_FOR: Duration = Duration::from_secs(5);

/// How many sessions are remembered at most: past it, those the api would
/// be asked of again anyway are let go.
const MOST: usize = 10_000;

/// What the api said of a session, and until when it is gone by.
struct Known {
    me: Me,
    until: Instant,
}

/// What is remembered of a session.
#[derive(Debug, Clone)]
pub enum Remembered {
    /// The api said it a moment ago: it is not asked again.
    Now(Me),
    /// The api said it a while ago: it is asked again, and this is gone by
    /// if it cannot be.
    Before(Me),
}

/// Who the sessions sign in, by token.
#[derive(Default)]
pub struct Accounts {
    known: Mutex<HashMap<String, Known>>,
}

impl Accounts {
    fn known(&self) -> std::sync::MutexGuard<'_, HashMap<String, Known>> {
        // Nothing is left half written by a thread that panicked.
        self.known
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What is remembered of the session of `token`: nothing once the
    /// session is over.
    pub fn of(&self, token: &str) -> Option<Remembered> {
        let mut known = self.known();
        let found = known.get(token)?;
        if found.me.expires_at <= unix_now() {
            known.remove(token);
            return None;
        }
        Some(if Instant::now() < found.until {
            Remembered::Now(found.me.clone())
        } else {
            Remembered::Before(found.me.clone())
        })
    }

    /// Remembers what the api just said of the session of `token`.
    pub fn keep(&self, token: &str, me: Me) {
        let now = Instant::now();
        let mut known = self.known();
        if known.len() >= MOST && !known.contains_key(token) {
            known.retain(|_, known| now < known.until);
            if known.len() >= MOST {
                known.clear();
            }
        }
        known.insert(
            token.to_owned(),
            Known {
                me,
                until: now + REMEMBERED_FOR,
            },
        );
    }

    /// Goes by what is remembered of the session of `token` a moment
    /// longer: the api could not be asked, and is left alone meanwhile.
    pub fn put_off(&self, token: &str) {
        if let Some(known) = self.known().get_mut(token) {
            known.until = Instant::now() + PUT_OFF_FOR;
        }
    }

    /// Forgets the session of `token`: it ended, or what the api says of
    /// it changed.
    pub fn forget(&self, token: &str) {
        self.known().remove(token);
    }

    /// Forgets every session of the user `id`: what the api says of them
    /// just changed.
    pub fn forget_user(&self, id: &str) {
        self.known().retain(|_, known| known.me.user.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Account, Role};

    fn me(expires_at: u64) -> Me {
        Me {
            expires_at,
            user: Account {
                id: "user".to_owned(),
                email: "user@example.com".to_owned(),
                name: "User".to_owned(),
                role: Role::Admin,
            },
        }
    }

    /// As if the api had said it `ago` ago.
    fn age(accounts: &Accounts, token: &str, ago: Duration) {
        let mut known = accounts.known();
        let known = known.get_mut(token).unwrap();
        known.until = known.until.checked_sub(ago).unwrap();
    }

    #[test]
    fn a_session_is_remembered_a_moment_then_asked_of_again() {
        let accounts = Accounts::default();
        assert!(accounts.of("token").is_none());

        accounts.keep("token", me(unix_now() + 3600));
        assert!(matches!(accounts.of("token"), Some(Remembered::Now(_))));
        assert!(accounts.of("another").is_none());

        age(&accounts, "token", REMEMBERED_FOR);
        assert!(matches!(accounts.of("token"), Some(Remembered::Before(_))));

        // The api could not be asked: it is left alone a moment.
        accounts.put_off("token");
        assert!(matches!(accounts.of("token"), Some(Remembered::Now(_))));
        age(&accounts, "token", PUT_OFF_FOR);
        assert!(matches!(accounts.of("token"), Some(Remembered::Before(_))));

        accounts.forget("token");
        assert!(accounts.of("token").is_none());

        // Every session of a user at once, and of nobody else.
        accounts.keep("one", me(unix_now() + 3600));
        accounts.keep("two", me(unix_now() + 3600));
        let mut other = me(unix_now() + 3600);
        other.user.id = "other".to_owned();
        accounts.keep("theirs", other);
        accounts.forget_user("user");
        assert!(accounts.of("one").is_none() && accounts.of("two").is_none());
        assert!(accounts.of("theirs").is_some());
    }

    #[test]
    fn nothing_is_remembered_past_the_end_of_a_session() {
        let accounts = Accounts::default();
        accounts.keep("token", me(unix_now()));
        assert!(accounts.of("token").is_none());
        assert!(accounts.known().is_empty());
    }

    #[test]
    fn no_more_than_so_many_sessions_are_remembered() {
        let accounts = Accounts::default();
        for token in 0..MOST {
            accounts.keep(&token.to_string(), me(unix_now() + 3600));
        }
        age(&accounts, "0", REMEMBERED_FOR);
        // The one the api would be asked of again makes room.
        accounts.keep("one more", me(unix_now() + 3600));
        assert!(accounts.of("0").is_none());
        assert!(accounts.of("1").is_some());
        assert_eq!(accounts.known().len(), MOST);
    }
}
