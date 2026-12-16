//! `/messages`: what was written to imkitchen, the most recent first: the
//! messages that still need something, those that are resolved, or all of
//! them. `/messages/{message_id}`: one message, as it was written, the
//! link that answers it by mail, and the buttons that resolve it and
//! reopen it.

use topcoat::{
    Result,
    context::Cx,
    router::{error::not_found, href, page, path_param, query_params},
    view::{View, class, view},
};

use super::users::{self, user_id};
use super::{DONE, act, done, followed, not_done, notice, pager, read, token, when};
use crate::api::CommandError;
use crate::app::{api, db};
use crate::db::Db;
use crate::listing::{PAGE_SIZE, Pages};
use crate::messages::{MessageRow, Status};

/// How much of a message the list shows, in characters.
const EXCERPT: usize = 120;

path_param!(message_id);

#[query_params]
struct Query {
    /// Which messages: `open` without one, `resolved` or `all`.
    status: Option<String>,
    page: Option<u32>,
}

#[query_params]
struct Shown {
    /// What was just done to the message.
    done: Option<String>,
}

/// The start of `message`, on one line.
fn excerpt(message: &str) -> String {
    let line = message.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(EXCERPT) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// Whether a message is resolved, as an address names it and as it is
/// said to a person.
fn status(message: &MessageRow) -> (&'static str, &'static str) {
    if message.is_resolved() {
        ("resolved", "Resolved")
    } else {
        ("open", "Open")
    }
}

/// What the mail that answers a message is about, in the language of who
/// wrote it.
fn subject(language: &str) -> &'static str {
    match language {
        "fr" => "Re: votre message à imkitchen",
        _ => "Re: your message to imkitchen",
    }
}

/// `text` as a part of an address: whatever is not a letter of it, written
/// as its bytes.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'@' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The address that opens a mail to who wrote `message`, about it.
fn reply(message: &MessageRow) -> String {
    format!(
        "mailto:{}?subject={}",
        encoded(&message.email),
        encoded(subject(&message.language))
    )
}

#[page]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let query = query_params::<Query>(cx).ok();
    let shown = query
        .and_then(|query| query.status.as_deref())
        .and_then(Status::parse)
        .unwrap_or_default();
    let pages = Pages::new(
        query.and_then(|query| query.page),
        read(crate::messages::count(db, shown).await)?,
    );
    let messages = read(crate::messages::list(db, shown, pages.offset(), PAGE_SIZE).await)?;
    // The list of the messages `status` holds: the open ones are what its
    // address shows without a word.
    let listed = |status: Status| {
        let mut pairs = Vec::new();
        if status != Status::default() {
            pairs.push(("status", status.as_str().to_owned()));
        }
        pairs
    };
    let at = |page: u32| {
        let mut pairs = listed(shown);
        pairs.push(("page", page.to_string()));
        href!(list).query(pairs).resolve(cx)
    };
    let (previous, next) = (pages.previous().map(at), pages.next().map(at));
    let tabs = Status::ALL.map(|status| {
        (
            status.as_str(),
            match status {
                Status::Open => "Open",
                Status::Resolved => "Resolved",
                Status::All => "All",
            },
            status == shown,
            href!(list).query(listed(status)).resolve(cx),
        )
    });

    Ok(view! {
        <main class="page">
            <h1 class="h1">"Messages"</h1>
            <nav class="tabs mt-4" aria-label="Which messages">
                for (word, name, current, address) in tabs {
                    <a
                        class=(class!("tab", "tab-current" if current))
                        aria-current=(current.then_some("true"))
                        data-status-filter=(word)
                        href=(address)
                    >
                        (name)
                    </a>
                }
            </nav>
            <div class="table-scroll mt-4">
                <table class="table">
                    <thead>
                        <tr>
                            <th>"When"</th>
                            <th>"From"</th>
                            <th>"Message"</th>
                            <th>"Status"</th>
                        </tr>
                    </thead>
                    <tbody>
                        for message in &messages {
                            <tr data-message=(message.id.as_str()) data-status=(status(message).0)>
                                <td>(when(message.sent_at))</td>
                                <td>
                                    (message.name.as_str())
                                    <span class="block text-ink-muted">(message.email.as_str())</span>
                                </td>
                                <td>
                                    <a class="link" href=(href!(show, message_id: message.id.as_str()))>
                                        (excerpt(&message.message))
                                    </a>
                                </td>
                                <td>
                                    <span class=(class!("chip", "chip-warning" if status(message).0 == "open", "chip-done" if status(message).0 != "open"))>
                                        (status(message).1)
                                    </span>
                                </td>
                            </tr>
                        }
                    </tbody>
                </table>
            </div>
            if messages.is_empty() {
                <p class="empty mt-6" data-empty="">
                    (match shown {
                        Status::Open => "No message is open.",
                        Status::Resolved => "No message is resolved.",
                        Status::All => "Nobody wrote yet.",
                    })
                </p>
            }
            pager(pages: pages, previous: previous, next: next)
        </main>
    })
}

#[page("./{message_id}")]
pub async fn show(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let Some(message) = read(crate::messages::get(db, message_id(cx)).await)? else {
        return Err(not_found().into());
    };
    let resolved_by = match &message.resolved_by {
        Some(by) => read(crate::users::get(db, by).await)?,
        None => None,
    };
    let done = query_params::<Shown>(cx).ok();
    let done = match done.and_then(|shown| shown.done.as_deref()) {
        Some("resolved") => Some(("resolved", "This message is resolved.")),
        Some("reopened") => Some(("reopened", "This message is open again.")),
        _ => None,
    };

    Ok(view! {
        <main class="page" data-message=(message.id.as_str())>
            <p class="text-sm"><a class="link" href=(href!(list))>"Messages"</a></p>
            <h1 class="h1">"Message from " (message.name.as_str())</h1>
            if let Some((what, message)) = done {
                notice(what: what, message: message)
            }
            <dl class="facts mt-6">
                <div>
                    <dt>"Answer at"</dt>
                    <dd>
                        <a class="link" href=(format!("mailto:{}", message.email))>
                            (message.email.as_str())
                        </a>
                    </dd>
                </div>
                <div>
                    <dt>"Reads"</dt>
                    <dd data-language=(message.language.as_str())>(message.language.as_str())</dd>
                </div>
                <div><dt>"Written"</dt><dd>(when(message.sent_at))</dd></div>
                <div>
                    <dt>"Status"</dt>
                    <dd data-status=(status(&message).0)>
                        (status(&message).1)
                        if let Some(since) = message.resolved_at {
                            " · " (when(since))
                            if let Some(by) = &resolved_by {
                                " by "
                                <a class="link" href=(href!(users::show, user_id: by.id.as_str()))>
                                    (by.label.as_str())
                                </a>
                            }
                        }
                    </dd>
                </div>
            </dl>
            <p class="mt-6 card p-5 whitespace-pre-line" data-body="">
                (message.message.as_str())
            </p>
            <div class="mt-6 flex flex-wrap items-start gap-3 text-sm">
                <a class="btn" href=(reply(&message)) data-reply="">"Reply by mail"</a>
                if message.is_resolved() {
                    act(
                        action: href!(reopen, message_id: message.id.as_str()).resolve(cx),
                        what: "reopen",
                        label: "Reopen",
                    )
                } else {
                    act(
                        action: href!(resolve, message_id: message.id.as_str()).resolve(cx),
                        what: "resolve",
                        label: "Mark resolved",
                    )
                }
            </div>
            <p class="mt-3 text-sm text-ink-muted">
                "The reply is written in your own mail: admin sends none. Resolved, a message leaves the open ones; it is kept, and can be reopened."
            </p>
        </main>
    })
}

/// Whether the message `id` is resolved or not, as `resolved` says, as far
/// as admin has followed: one it does not know is.
async fn message_is(db: &Db, id: &str, resolved: bool) -> anyhow::Result<bool> {
    Ok(crate::messages::get(db, id)
        .await?
        .is_none_or(|message| message.is_resolved() == resolved))
}

/// Sends the browser back to the message `id` once `outcome` is done, to
/// be told `what` was; the page of what was not otherwise.
fn back(cx: &Cx, id: &str, outcome: Result<(), CommandError>, what: &str) -> Result<impl View> {
    let then = href!(show, message_id: id)
        .query([(DONE, what)])
        .resolve(cx);
    let failure = done(cx, outcome, then)?;
    Ok(view! { not_done(failure: failure, back: href!(show, message_id: id).resolve(cx)) })
}

#[page(POST "./{message_id}/resolve")]
async fn resolve(cx: &Cx) -> Result<impl View> {
    let id = message_id(cx);
    let outcome = api(cx).resolve_message(&token(cx)?, id).await;
    if outcome.is_ok() {
        followed(|| message_is(db(cx), id, true)).await;
    }
    back(cx, id, outcome, "resolved")
}

#[page(POST "./{message_id}/reopen")]
async fn reopen(cx: &Cx) -> Result<impl View> {
    let id = message_id(cx);
    let outcome = api(cx).reopen_message(&token(cx)?, id).await;
    if outcome.is_ok() {
        followed(|| message_is(db(cx), id, false)).await;
    }
    back(cx, id, outcome, "reopened")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_a_mail_to_who_wrote_in_their_language() {
        let message = |email: &str, language: &str| MessageRow {
            id: "id".to_owned(),
            name: "Dave".to_owned(),
            email: email.to_owned(),
            message: "Bonjour".to_owned(),
            language: language.to_owned(),
            sent_at: 0,
            resolved_at: None,
            resolved_by: None,
        };
        assert_eq!(
            reply(&message("dave@example.com", "fr")),
            "mailto:dave@example.com?subject=Re%3A%20votre%20message%20%C3%A0%20imkitchen"
        );
        // An address is written so that it stays one, whatever it holds.
        assert_eq!(
            reply(&message("a+b?cc=x@example.com", "de")),
            "mailto:a%2Bb%3Fcc%3Dx@example.com?subject=Re%3A%20your%20message%20to%20imkitchen"
        );
    }
}
