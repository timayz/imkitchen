//! What an administrator reads: every page of admin but the one that signs
//! in. `/` is the dashboard; the users, the recipes, the names of their
//! ingredients, their imports, their pictures and the messages written to
//! imkitchen each have a module below.
//!
//! Every page is read from the store of admin, which its subscriptions
//! fill from the api's events. What an administrator does from a page is
//! not written there: it is posted to the page, which hands it to the api
//! as a command ([`done`]). One recipe or picture is loaded from its rows
//! and the events written after them ([`fresh`]), so its page shows what a
//! command just did; the lists are read from the tables, a moment behind,
//! and a page waits for what admin follows of the users and of the
//! messages ([`followed`]).
//!
//! The module adds nothing to the addresses of its pages (its name starts
//! with `_`). What it adds is who may read them: whatever is declared here
//! or below is behind [`administrators_only`], which asks the api who
//! reads a page once in a while, and before every command.

pub mod images;
pub mod imports;
pub mod ingredients;
pub mod messages;
pub mod recipes;
pub mod users;

use std::future::Future;
use std::time::Duration;

use anyhow::anyhow;
use timada_core::civil::format_time;
use tokio::time::{Instant, sleep, timeout};
use topcoat::{
    Error, Result,
    context::{Cx, context},
    router::{
        Body, Method, Next, Slot, StatusCode,
        error::{NotFoundError, see_other, service_unavailable},
        href, layer, layout, not_found, page,
        request::{method, uri},
        response::Response,
    },
    view::{View, class, component, error_boundary, view},
};

use super::{api, db, sign_in, sign_out};
use crate::accounts::{Accounts, Remembered};
use crate::api::{Account, CommandError, Me};
use crate::events::Events;
use crate::listing::Pages;
use crate::session::{self, Kept};

/// How long a browser waits before it asks again, when the api could not
/// say who it is: in seconds.
const RETRY_AFTER_SECS: u64 = 5;

/// How long a page waits for admin to follow what a command wrote, before
/// it sends the browser on to a page that may not show it yet. A
/// subscription is a second or two behind the api.
const FOLLOWED_WITHIN: Duration = Duration::from_secs(5);

/// In the address of a page: what was just done, for the page to say.
pub(crate) const DONE: &str = "done";

// Anything else is the "not found" page, of an administrator's too.
not_found!();

/// Who reads the page.
pub(crate) fn account(cx: &Cx) -> &Account {
    context(cx)
}

/// Who the session `kept` signs in: `None` once it ended.
///
/// A page goes by what the api said of it a moment ago, without asking it
/// again. The api is asked when that was a while ago, and before every
/// command (`commanding`): nothing is done on the word of a session that
/// ended, or of somebody who is an administrator no more. When it cannot
/// be asked, what it last said is gone by a moment longer; when it never
/// said anything, nobody is let through.
async fn reader(cx: &Cx, kept: &Kept, commanding: bool) -> anyhow::Result<Option<Me>> {
    let accounts = context::<Accounts>(cx);
    let before = match accounts.of(&kept.token) {
        Some(Remembered::Now(me)) if !commanding => return Ok(Some(me)),
        Some(Remembered::Now(me) | Remembered::Before(me)) => Some(me),
        None => None,
    };
    let asked = api(cx).account(&kept.token);
    let said = match &before {
        // With something to go by, the page does not wait for long.
        Some(_) => timeout(LOADED_WITHIN, asked)
            .await
            .unwrap_or_else(|_| Err(anyhow!("the api did not say who reads admin in time"))),
        None => asked.await,
    };
    match (said, before) {
        (Ok(Some(me)), _) => {
            accounts.keep(&kept.token, me.clone());
            Ok(Some(me))
        }
        (Ok(None), _) => {
            accounts.forget(&kept.token);
            Ok(None)
        }
        (Err(err), Some(me)) => {
            tracing::warn!(
                err = format!("{err:#}"),
                "the api does not say who reads admin: going by what it last said"
            );
            accounts.put_off(&kept.token);
            Ok(Some(me))
        }
        (Err(err), None) => Err(err),
    }
}

/// Lets an administrator through, and nobody else. Whose session the
/// browser keeps is the api's to say: it is asked, and what it says is
/// remembered a moment ([`reader`]), so a session that ended, or whose
/// user is an administrator no more, reads little further, and does
/// nothing.
#[layer]
async fn administrators_only(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let sign_in = href!(sign_in::sign_in);
    let Some(kept) = session::kept(cx) else {
        return Err(see_other(sign_in.resolve(cx)).into());
    };
    let commanding = !matches!(*method(cx), Method::GET | Method::HEAD);
    let me = match reader(cx, &kept, commanding).await {
        Ok(Some(me)) => me,
        Ok(None) => {
            session::forget(cx);
            return Err(see_other(sign_in.resolve(cx)).into());
        }
        Err(err) => {
            tracing::warn!(
                err = format!("{err:#}"),
                "the api does not say who reads admin"
            );
            return Err(service_unavailable(RETRY_AFTER_SECS).into());
        }
    };
    if !me.user.is_admin() {
        // Its session was opened for admin, which has no use for it.
        if let Err(err) = api(cx).sign_out(&kept.token).await {
            tracing::warn!(err = format!("{err:#}"), "a session was not ended");
        }
        context::<Accounts>(cx).forget(&kept.token);
        session::forget(cx);
        let refused = sign_in.query([(sign_in::REFUSED, "1")]);
        return Err(see_other(refused.resolve(cx)).into());
    }
    // The api extends a session that is used: so does the browser.
    if me.expires_at > kept.expires_at {
        session::keep(
            cx,
            Kept {
                expires_at: me.expires_at,
                ..kept
            },
        )?;
    }
    next.run(&cx.with(me.user), body).await
}

/// The token of who reads the page, for what they ask of the api.
pub(crate) fn token(cx: &Cx) -> Result<String> {
    match session::kept(cx) {
        Some(kept) => Ok(kept.token),
        None => Err(see_other(href!(sign_in::sign_in).resolve(cx)).into()),
    }
}

/// A command the api did not do, as the page it was posted to says it.
pub(crate) struct NotDone {
    status: StatusCode,
    message: String,
}

/// What became of a command handed to the api. Done, the browser is sent
/// on to `then`. Refused, the page says so in the words of the api; a
/// session that ended meanwhile signs in again.
pub(crate) fn done(cx: &Cx, outcome: Result<(), CommandError>, then: String) -> Result<NotDone> {
    match outcome {
        Ok(()) => Err(see_other(then).into()),
        Err(CommandError::Refused(refusal)) if refusal.status == 401 => {
            if let Some(kept) = session::kept(cx) {
                context::<Accounts>(cx).forget(&kept.token);
            }
            session::forget(cx);
            Err(see_other(href!(sign_in::sign_in).resolve(cx)).into())
        }
        Err(CommandError::Refused(refusal)) => Ok(NotDone {
            status: StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::BAD_GATEWAY),
            message: refusal.message,
        }),
        Err(CommandError::Unreachable(err)) => {
            tracing::warn!(
                err = format!("{err:#}"),
                "a command was not handed to the api"
            );
            Ok(NotDone {
                status: StatusCode::BAD_GATEWAY,
                message: "The api did not answer. It may have been done all the same: \
                          look again in a moment."
                    .to_owned(),
            })
        }
    }
}

/// Waits until admin followed what a command just wrote, so that the page
/// the browser is sent to shows it: `shown` says whether it does. Not for
/// long: past [`FOLLOWED_WITHIN`] the page shows it a moment later.
pub(crate) async fn followed<F>(mut shown: impl FnMut() -> F)
where
    F: Future<Output = anyhow::Result<bool>>,
{
    let deadline = Instant::now() + FOLLOWED_WITHIN;
    // A read that fails is the next page's to say.
    while !shown().await.unwrap_or(true) && Instant::now() < deadline {
        sleep(Duration::from_millis(50)).await;
    }
}

/// How long a page waits for the api to answer a load, before it shows what
/// the read models of admin hold.
const LOADED_WITHIN: Duration = Duration::from_secs(2);

/// One recipe or picture as the commands handed the api left it: `loaded`
/// from its rows and the events the api wrote after them. While admin does
/// not reach the api's events, or when they do not answer within
/// [`LOADED_WITHIN`], what its rows hold (`kept`), a moment behind: the
/// page is shown all the same.
pub(crate) async fn fresh<T>(
    cx: &Cx,
    loaded: impl Future<Output = anyhow::Result<T>>,
    kept: impl Future<Output = anyhow::Result<T>>,
) -> Result<T> {
    if context::<Events>(cx).connected() {
        match timeout(LOADED_WITHIN, loaded).await {
            Ok(Ok(value)) => return Ok(value),
            Ok(Err(err)) => tracing::warn!(
                err = format!("{err:#}"),
                "a load from the api's events failed: the page shows the read model"
            ),
            Err(_) => tracing::warn!(
                "a load from the api's events was not answered in time: the page shows the read model"
            ),
        }
    }
    read(kept.await)
}

/// A read of the store that failed, as the error of a page.
pub(crate) fn read<T>(read: anyhow::Result<T>) -> Result<T> {
    read.map_err(Error::from_anyhow)
}

/// A moment (unix seconds) as the pages write it.
pub(crate) fn when(at: i64) -> String {
    format_time(at.max(0) as u64)
}

/// The page of a command the api did not do: why, and the way `back`.
#[component]
pub(crate) async fn not_done(cx: &Cx, failure: NotDone, back: String) -> Result<impl View> {
    Ok(view! {
        (failure.status)
        <main class="page">
            <h1 class="h1">"This was not done"</h1>
            <p
                class="notice notice-error mt-6"
                role="alert"
                data-not-done=""
            >
                (failure.message)
            </p>
            <p class="mt-6 text-sm"><a class="link" href=(back)>"Back"</a></p>
        </main>
    })
}

/// What was just done, said on the page the browser was sent to: `what`
/// is the word its address carries.
#[component]
pub(crate) async fn notice(
    cx: &Cx,
    what: &'static str,
    message: &'static str,
) -> Result<impl View> {
    Ok(view! {
        <p
            class="notice notice-done mt-6"
            role="status"
            data-done=(what)
        >
            (message)
        </p>
    })
}

/// A button that posts to `action`: a command, done when it is pressed.
#[component]
pub(crate) async fn act(
    cx: &Cx,
    action: String,
    what: &'static str,
    label: &'static str,
) -> Result<impl View> {
    Ok(view! {
        <form method="post" action=(action) data-action=(what)>
            <button class="btn btn-quiet" type="submit">(label)</button>
        </form>
    })
}

/// The same for what is not undone: the button is behind `label`, next to
/// what pressing it does (`warning`).
#[component]
pub(crate) async fn act_for_good(
    cx: &Cx,
    action: String,
    what: &'static str,
    label: &'static str,
    warning: &'static str,
) -> Result<impl View> {
    Ok(view! {
        <details class="disclosure">
            <summary>(label) "…"</summary>
            <p class="mt-3 text-ink-muted">(warning)</p>
            <form class="mt-3" method="post" action=(action) data-action=(what)>
                <button
                    class="btn btn-danger"
                    type="submit"
                >
                    (label)
                </button>
            </form>
        </details>
    })
}

/// Where a list stands, with the pages before and after when there are
/// some: `previous` and `next` are their addresses.
#[component]
pub(crate) async fn pager(
    cx: &Cx,
    pages: Pages,
    previous: Option<String>,
    next: Option<String>,
) -> Result<impl View> {
    Ok(view! {
        <nav
            class="mt-4 flex items-center justify-between gap-3 text-sm text-ink-muted"
            aria-label="Pages"
            data-total=(pages.total)
        >
            <p>(pages.total) " in all · page " (pages.page) " of " (pages.pages)</p>
            <p class="flex gap-2">
                if let Some(previous) = previous {
                    <a class="btn btn-quiet btn-sm" href=(previous) rel="prev">"Previous"</a>
                }
                if let Some(next) = next {
                    <a class="btn btn-quiet btn-sm" href=(next) rel="next">"Next"</a>
                }
            </p>
        </nav>
    })
}

/// The form a list is searched with: `q` is what was searched for, and
/// `kept` what else the address of the list says, which a search leaves as
/// it is.
#[component]
pub(crate) async fn search(
    cx: &Cx,
    action: String,
    q: String,
    label: &'static str,
    kept: Vec<(&'static str, String)>,
) -> Result<impl View> {
    Ok(view! {
        <form class="mt-4 flex gap-2" method="get" action=(action) role="search">
            for (name, value) in kept {
                <input type="hidden" name=(name) value=(value)>
            }
            <input
                class="input max-w-sm"
                type="search"
                name="q"
                value=(q)
                placeholder=(label)
                aria-label=(label)
            >
            <button
                class="btn"
                type="submit"
            >
                "Search"
            </button>
        </form>
    })
}

#[layout]
async fn signed_in(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let account = account(cx);
    let path = uri(cx).path();
    // The section a page is in is the one its address starts with.
    let current = |address: &str| {
        if address == "/" {
            path == "/"
        } else {
            path == address || path.starts_with(&format!("{address}/"))
        }
    };
    let sections = [
        (href!(dashboard).resolve(cx), "Dashboard"),
        (href!(users::list).resolve(cx), "Users"),
        (href!(recipes::list).resolve(cx), "Recipes"),
        (href!(ingredients::list).resolve(cx), "Ingredients"),
        (href!(imports::list).resolve(cx), "Imports"),
        (href!(images::list).resolve(cx), "Pictures"),
        (href!(messages::list).resolve(cx), "Messages"),
    ]
    .map(|(address, name)| (current(&address), address, name));
    let open = read(crate::messages::count(db(cx), crate::messages::Status::Open).await)?;

    Ok(view! {
        // One line: the name, the sections, who is signed in and the way
        // out. The section being read is filled with the tomato.
        <header class="border-b border-line bg-surface">
            <div class="mx-auto flex max-w-6xl flex-wrap items-center gap-x-4 gap-y-2 px-4 py-2 md:px-8">
                <a class="inline-flex items-baseline gap-2" href=(href!(dashboard)) aria-label="imkitchen admin">
                    <span class="font-serif text-xl font-normal text-tomato">"imkitchen"</span>
                    <span class="text-xs font-semibold text-ink-muted">"admin"</span>
                </a>
                // Under the name where they do not fit beside it.
                <nav
                    class="order-last flex basis-full flex-wrap gap-1 text-sm font-semibold lg:order-none lg:flex-1 lg:basis-auto"
                    aria-label="Sections"
                >
                    for (current, address, name) in sections {
                        <a
                            class=(class!(
                                "inline-flex min-h-9 items-center gap-2 rounded-full px-3",
                                "bg-tomato text-on-tomato" if current,
                                "text-ink-muted hover:text-ink" if !current,
                            ))
                            aria-current=(current.then_some("page"))
                            href=(address)
                        >
                            (name)
                            // How many messages wait for an answer.
                            if name == "Messages" && open > 0 {
                                <span class="chip chip-quiet min-h-5 px-2 tabular-nums" data-open=(open)>(open)</span>
                            }
                        </a>
                    }
                </nav>
                <div class="ml-auto flex items-center gap-4 text-sm">
                    <span class="text-ink-muted max-lg:hidden" data-account=(account.email.as_str())>
                        (account.email.as_str())
                    </span>
                    <form method="post" action=(href!(sign_out))>
                        <button class="btn btn-quiet btn-sm min-h-9" type="submit">"Sign out"</button>
                    </form>
                </div>
            </div>
        </header>
        error_boundary(
            fallback: |error| {
                if error.downcast_ref::<NotFoundError>().is_none() {
                    return Err(error);
                }

                Ok(
                    view! {
                        (topcoat::router::StatusCode::NOT_FOUND)
                        <main class="page">
                            <h1 class="h1">"This page does not exist"</h1>
                            <p class="mt-4 text-ink-muted">
                                "The address may have changed, or never was one."
                            </p>
                        </main>
                    },
                )
            },
            (slot)
        )
    })
}

/// The key numbers of imkitchen, as far as admin has followed: who uses
/// it and what they keep, and nothing of who visits.
#[page]
pub async fn dashboard(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let all = crate::imports::Filter::default();
    let failed = crate::imports::Filter {
        failed: true,
        ..all
    };
    let numbers = [
        (
            "users",
            "Users",
            read(crate::users::count(db).await)?,
            href!(users::list).resolve(cx),
        ),
        (
            "administrators",
            "Administrators",
            read(crate::users::administrators(db).await)?,
            href!(users::list).resolve(cx),
        ),
        (
            "recipes",
            "Recipes",
            read(crate::recipes::count(db, None).await)?,
            href!(recipes::list).resolve(cx),
        ),
        (
            "imports",
            "Imports",
            read(crate::imports::count(db, all).await)?,
            href!(imports::list).resolve(cx),
        ),
        (
            "failed-imports",
            "Failed imports",
            read(crate::imports::count(db, failed).await)?,
            href!(imports::list).query([("failed", "1")]).resolve(cx),
        ),
        (
            "sources",
            "Sources",
            read(crate::imports::count_sources(db).await)?,
            href!(imports::sources).resolve(cx),
        ),
        (
            "pictures",
            "Pictures",
            read(crate::images::count(db, false).await)?,
            href!(images::list).resolve(cx),
        ),
        (
            "shared-pictures",
            "Shared pictures",
            read(crate::images::count(db, true).await)?,
            href!(images::list).query([("shared", "1")]).resolve(cx),
        ),
        (
            "open-messages",
            "Open messages",
            read(crate::messages::count(db, crate::messages::Status::Open).await)?,
            href!(messages::list).resolve(cx),
        ),
    ];

    Ok(view! {
        <main class="page">
            <h1 class="h1">"Dashboard"</h1>
            <dl class="mt-4 grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
                for (key, name, number, address) in numbers {
                    <div class="card p-4">
                        <dt class="text-sm text-ink-muted">
                            <a class="hover:underline" href=(address)>(name)</a>
                        </dt>
                        <dd class="mt-2 font-serif text-3xl font-normal" data-number=(key) data-value=(number)>
                            (number)
                        </dd>
                    </div>
                }
            </dl>
        </main>
    })
}
