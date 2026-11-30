//! The messages written to imkitchen: by a visitor of www, who has no
//! account, or by a user.
//!
//! A message is mailed to who answers them, when the api is told an address
//! to: by a subscription, which records how it went on the stream
//! (`MailClaimed`, `MailSent`, `MailUndeliverable`, `MailDeferred`,
//! `MailFailed`; see `timada_core::Sending`). Times are unix seconds.
//!
//! An administrator resolves a message once it needs nothing more, and
//! reopens one that does after all.

/// One message, under an id of its own.
#[evento::aggregate(name = "imkitchen/ContactMessage")]
pub enum ContactMessage {
    /// Someone wrote to imkitchen.
    Sent {
        /// Who writes, as they name themselves.
        name: String,
        /// Where they are answered. Nothing proves it is theirs.
        email: String,
        message: String,
        /// The language they read, as its tag (`en`, `fr`): the one to
        /// answer them in.
        language: String,
    },
    /// Node `by` took the mailing of the message, until `until` should it
    /// never say how it went.
    MailClaimed { by: String, until: u64 },
    /// The message was handed to the mail server.
    MailSent,
    /// The mail server refused for good; `reason` is what it said.
    MailUndeliverable { reason: String },
    /// The send failed for a reason worth a retry (`reason` says which),
    /// after `attempts` tries in all; the next may be made at `retry_at`.
    MailDeferred {
        retry_at: u64,
        attempts: u32,
        reason: String,
    },
    /// Given up on after `attempts` tries: the last failed with `reason`
    /// and no retry is left.
    MailFailed { reason: String, attempts: u32 },
    /// The administrator `by` says the message needs nothing more.
    Resolved { by: String },
    /// The administrator `by` says it does after all.
    Reopened { by: String },
}
