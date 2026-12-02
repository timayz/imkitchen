//! What a signed-in user reads: every page of app but those of [`auth`].
//! `/` is the home, and each screen of the application (the recipes, the
//! dishes, the list, the groceries, the settings) is at the address of its
//! module below.
//!
//! The module adds nothing to the addresses of its pages (its name starts
//! with `_`). What it adds is who may read them: whatever is declared here
//! or below is behind [`signed_in_only`].
//!
//! A page shows what the store of app holds, and nothing a user does is
//! written there: a form posts to its page, which hands it to the api as a
//! command (with [`token`], what the api refuses said as [`Failure`]) and
//! sends the browser on at once. The page it is sent to loads what the
//! command changed from its row and the events the api wrote after it
//! ([`fresh`]); a list is read from its table, a moment behind.
//!
//! Only a page that follows a command asks the api anything. Any other is
//! read from the rows alone, by someone the api was asked of a moment ago
//! ([`signed_in_only`]): the api away, the pages are read all the same.
//!
//! What was read is read again while the network is away: every page
//! registers the service worker of app, and says whose it is, so that the
//! worker keeps nothing of one user for another
//! ([`_installed`](super::_app::_installed)).
//!
//! The pages are read in the language their reader set, when they set one
//! ([`settings`]), whatever device they are on. Their settings and their
//! tutorial are read once, before the page ([`Standing`]).
//!
//! One layout serves the desktop and the phone: the navigation between the
//! screens is a column beside the page where there is room for one, and a
//! bar under it where there is not. While the reader goes through the
//! tutorial, the step they are at is above every page but the home, where
//! the whole tutorial is ([`tutorial`]).
//!
//! [`auth`]: super::auth

pub mod dishes;
pub mod groceries;
pub mod list;
pub mod recipes;
pub mod settings;
pub mod tutorial;

use std::future::Future;
use std::time::Duration;

use anyhow::anyhow;
use tokio::time::timeout;
use topcoat::{
    Error, Result,
    context::{Cx, context},
    l10n::{Locale, Translation},
    router::{
        Body, Method, Next, Slot, StatusCode,
        error::{self, NotFoundError, see_other, service_unavailable},
        header::HeaderValue,
        href, layer, layout, not_found, page,
        request::{method, uri},
        response::{Response, response_headers},
    },
    view::{View, class, component, error_boundary, view},
};

use super::_app::_installed::{self, KEEP, READER};
use super::{api, auth, db, events, public, t};
use crate::accounts::{Accounts, Remembered};
use crate::api::{Account, Asking, CommandError, Me, Refusal};
use crate::events::Events;
use crate::session::{self, Kept};
use crate::settings::Settings;
use crate::tutorial::Tutorial;

/// How long a browser waits before it asks again, when the api could not
/// say who it is: in seconds.
const RETRY_AFTER_SECS: u64 = 5;

// Anything else is the "not found" page, of a signed-in user's too.
not_found!();

/// How long a page waits for the api to answer a load, or to say again who
/// reads it, before it goes by what app holds.
const LOADED_WITHIN: Duration = Duration::from_secs(2);

/// Whether the page follows a command its reader handed a moment ago: what
/// the command did may not be in the rows of app yet.
struct Following(bool);

/// What every page reads of its reader besides who they are, read once,
/// before the page.
struct Standing {
    settings: Settings,
    tutorial: Tutorial,
}

/// The settings of who reads the page.
pub(crate) fn settings_of(cx: &Cx) -> &Settings {
    &context::<Standing>(cx).settings
}

/// The tutorial of who reads the page.
pub(crate) fn tutorial_of(cx: &Cx) -> &Tutorial {
    &context::<Standing>(cx).tutorial
}

/// Who reads the page.
pub(crate) fn account(cx: &Cx) -> &Account {
    context(cx)
}

/// The token of the session of who reads the page.
struct Token(String);

/// What the commands of who reads the page are sent with: their token,
/// asking for the refusals in `language`, the one the page is read in.
pub(crate) fn asking<'a>(cx: &'a Cx, language: &'a str) -> Asking<'a> {
    let Token(token) = context(cx);
    Asking {
        language,
        token: Some(token),
    }
}

/// Why a command was not done, as a page says it.
pub(crate) enum Failure {
    /// The api refused it, and says why.
    Refused(Refusal),
    /// The api could not be asked.
    Unreachable,
}

impl Failure {
    /// What a command that failed leaves a page to say. A session that
    /// ended is none of it: the browser is sent to the main domain, as on
    /// any page. Nor is a thing that does not exist, or is someone else's:
    /// that is the "not found" page.
    pub(crate) fn of(cx: &Cx, err: CommandError) -> Result<Self> {
        match err {
            CommandError::Refused(refusal) if refusal.signed_out() => Err(signed_out(cx)),
            CommandError::Refused(refusal) if refusal.status == StatusCode::NOT_FOUND.as_u16() => {
                Err(error::not_found().into())
            }
            CommandError::Refused(refusal) => Ok(Self::Refused(refusal)),
            CommandError::Unreachable(err) => {
                tracing::warn!(
                    err = format!("{err:#}"),
                    "a command was not handed to the api"
                );
                Ok(Self::Unreachable)
            }
        }
    }

    /// The status of the page that says it.
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::Refused(refusal) => {
                StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::BAD_GATEWAY)
            }
            Self::Unreachable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// What the api says of the field `name`, when it refused it.
    pub(crate) fn field(&self, name: &str) -> Option<String> {
        match self {
            Self::Refused(refusal) => refusal.field(name).map(str::to_owned),
            Self::Unreachable => None,
        }
    }
}

/// One aggregate of who reads the page. On a page that follows a command,
/// as the command left it: `loaded` from its row and the events the api
/// wrote after it. On any other, what its row holds (`kept`), a moment
/// behind, without asking the api; and so too while app does not reach the
/// api's events, or when they do not answer within [`LOADED_WITHIN`]: the
/// page is shown all the same.
pub(crate) async fn fresh<T>(
    cx: &Cx,
    loaded: impl Future<Output = anyhow::Result<T>>,
    kept: impl Future<Output = anyhow::Result<T>>,
) -> Result<T> {
    if context::<Following>(cx).0 && context::<Events>(cx).connected() {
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

/// What a command that failed leaves to say above its form: the refusal as
/// the api worded it, or that it could not be asked.
#[component]
pub(crate) async fn failed(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let status = failure.as_ref().map(Failure::status);
    let (refused, unreachable) = match failure {
        Some(Failure::Refused(refusal)) => (Some((refusal.code, refusal.message)), false),
        Some(Failure::Unreachable) => (None, true),
        None => (None, false),
    };

    Ok(view! {
        if let Some(status) = status {
            (status)
        }
        if let Some((code, message)) = refused {
            <p class="notice notice-error" role="alert" data-command="refused" data-code=(code)>(message)</p>
        }
        if unreachable {
            <p class="notice notice-error" role="alert" data-command="failed">(t!(command_failed))</p>
        }
    })
}

/// Who the session `kept` signs in: `None` once it ended.
///
/// What the api said of it a moment ago is gone by, without asking it
/// again. The api is asked when that was a while ago, and on a page that
/// follows a command (`following`): the command may have ended the
/// session, or renamed its user. When it cannot be asked, what it last
/// said is gone by a moment longer; when it never said anything, nobody is
/// let through.
async fn reader(cx: &Cx, kept: &Kept, following: bool) -> anyhow::Result<Option<Me>> {
    let accounts = context::<Accounts>(cx);
    let before = match accounts.of(&kept.token) {
        Some(Remembered::Now(me)) if !following => return Ok(Some(me)),
        Some(Remembered::Now(me) | Remembered::Before(me)) => Some(me),
        None => None,
    };
    let asked = api(cx).account(&kept.token);
    let said = match &before {
        // With something to go by, the page does not wait for long.
        Some(_) => timeout(LOADED_WITHIN, asked)
            .await
            .unwrap_or_else(|_| Err(anyhow!("the api did not say who reads app in time"))),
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
                "the api does not say who reads app: going by what it last said"
            );
            accounts.put_off(&kept.token);
            Ok(Some(me))
        }
        (Err(err), None) => Err(err),
    }
}

/// Lets a signed-in user through, and nobody else. Whose session the
/// browser keeps is the api's to say: it is asked, and what it says is
/// remembered a moment ([`reader`]), so a session that ended reads little
/// further, and does nothing: the api is handed the token with every
/// command.
///
/// A browser that keeps nothing is sent to sign in. One that keeps a
/// session the api no longer knows, or the marker of one without it, has
/// both cookies taken back and is sent to the main domain: what the
/// gateway then serves it is www.
///
/// What the page reads of its reader whatever it shows is read here, once
/// and together: their settings, for the language, and their tutorial.
#[layer]
async fn signed_in_only(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let Some(kept) = session::kept(cx) else {
        if session::claimed(cx) {
            return Err(signed_out(cx));
        }
        return Err(see_other(href!(auth::sign_in::sign_in).resolve(cx)).into());
    };
    let following = session::changed(cx);
    // What is posted is a command: the pages read next follow it.
    if !matches!(*method(cx), Method::GET | Method::HEAD) {
        session::change(cx);
    }
    let me = match reader(cx, &kept, following).await {
        Ok(Some(me)) => me,
        Ok(None) => return Err(signed_out(cx)),
        Err(err) => {
            tracing::warn!(
                err = format!("{err:#}"),
                "the api does not say who reads app"
            );
            return Err(service_unavailable(RETRY_AFTER_SECS).into());
        }
    };
    // Whose page it is, for what the browser keeps of it for when the
    // network is away: the "not found" page is theirs too.
    if let Ok(reader) = HeaderValue::from_str(&me.user.id) {
        response_headers(cx).append(READER, reader);
    }
    let token = Token(kept.token.clone());
    // The api extends a session that is used: so does the browser. And a
    // session never goes without its marker.
    if me.expires_at > kept.expires_at || !session::marked(cx) {
        session::keep(
            cx,
            Kept {
                expires_at: me.expires_at,
                ..kept
            },
        )?;
    }
    let cx = cx.with_many((me.user, token, Following(following)));
    let (db, user_id) = (db(&cx), account(&cx).id.as_str());
    let (settings, tutorial) = tokio::join!(
        fresh(
            &cx,
            crate::settings::of(events(&cx), db, user_id),
            crate::settings::row_of(db, user_id),
        ),
        fresh(
            &cx,
            crate::tutorial::of(events(&cx), db, user_id),
            crate::tutorial::row_of(db, user_id),
        ),
    );
    let (settings, tutorial) = (settings?, tutorial?);
    // The language they chose is the one their pages are read in, on every
    // device: the browser's is for who chose none.
    let chosen = settings.language.as_deref().and_then(spoken);
    let standing = Standing { settings, tutorial };
    match chosen {
        Some(locale) => next.run(&cx.with_many((standing, locale)), body).await,
        None => next.run(&cx.with(standing), body).await,
    }
}

/// The language `tag` names, when app speaks it.
pub(crate) fn spoken(tag: &str) -> Option<Locale> {
    let mut locales = t::locales().iter();
    locales
        .find(|locale| locale.id().to_string() == tag)
        .cloned()
}

/// Takes back what the browser keeps of a session the api does not know,
/// what app remembers of it too, and sends the browser to the main domain.
pub(crate) fn signed_out(cx: &Cx) -> Error {
    if let Some(kept) = session::kept(cx) {
        context::<Accounts>(cx).forget(&kept.token);
    }
    session::forget(cx);
    see_other(href!(home).resolve(cx)).into()
}

/// A screen of the application, as the navigation leads to it.
struct Screen {
    address: String,
    name: Translation<'static>,
    /// Whether it is what is being read.
    current: bool,
}

/// The screens, in the order the navigation gives them.
fn screens(cx: &Cx) -> Vec<Screen> {
    let reading = uri(cx).path();
    [
        (href!(list::show).resolve(cx), t!(list_title)),
        (href!(recipes::list).resolve(cx), t!(recipes_title)),
        (href!(dishes::list).resolve(cx), t!(dishes_title)),
        (href!(groceries::show).resolve(cx), t!(groceries_title)),
        (href!(settings::show).resolve(cx), t!(settings_title)),
    ]
    .into_iter()
    .map(|(address, name)| {
        let address = address.to_string();
        Screen {
            // A screen is current on the pages under it too.
            current: reading
                .strip_prefix(address.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
            address,
            name,
        }
    })
    .collect()
}

#[layout]
async fn signed_in(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let email = account(cx).email.clone();
    let screens = screens(cx);
    let brand = href!(home).resolve(cx).to_string();
    let back = brand.clone();
    // The home shows the whole tutorial, and so does skipping it when that
    // failed: the step the reader is at is above the other pages.
    let reading = uri(cx).path();
    let skipping = href!(tutorial::skip).resolve(cx).to_string();
    let whole_tutorial = reading == brand || reading == skipping;
    // A recipe being cooked is read from across the counter: nothing else
    // is on its page.
    let cooking = reading
        .strip_prefix(href!(recipes::list).resolve(cx).to_string().as_str())
        .is_some_and(|rest| rest.starts_with('/') && rest.ends_with("/cook"));

    Ok(view! {
        // A phone: the name on top, the page, the screens in a bar that
        // stays at the bottom. From `md` up: the name and the screens in
        // a column that stays beside the page.
        <div class="min-h-dvh md:flex">
            if !cooking {
                <header
                    class="flex items-center justify-between border-b border-line bg-surface md:sticky md:top-0 md:h-dvh md:w-56 md:shrink-0 md:flex-col md:items-stretch md:justify-start md:border-r md:border-b-0"
                >
                    <a
                        class="brand block px-4 py-3 md:px-5 md:py-6"
                        href=(brand)
                        aria-label=(t!(nav_home))
                    >
                        "imkitchen"
                    </a>
                    <nav
                        class="fixed inset-x-0 bottom-0 z-10 flex border-t border-line bg-surface md:static md:flex-col md:gap-1 md:border-t-0 md:px-3"
                        aria-label=(t!(nav_screens))
                    >
                        for screen in screens {
                            <a
                                class=(class!(
                                    "min-w-0 flex-1 truncate px-1 py-3 text-center text-xs md:flex-none md:rounded-sm md:px-3 md:py-2 md:text-left md:text-sm",
                                    "font-semibold text-accent md:bg-accent-soft md:text-accent-strong" if screen.current,
                                    "text-ink-muted hover:text-ink" if !screen.current,
                                ))
                                href=(screen.address)
                                aria-current=(screen.current.then_some("page"))
                            >
                                (screen.name)
                            </a>
                        }
                    </nav>
                    // Who is signed in, and the way out: beside the name on a
                    // phone, under the screens from `md` up.
                    <form
                        class="flex items-center gap-4 px-4 text-sm md:mt-auto md:block md:px-5 md:py-6"
                        method="post"
                        action=(href!(auth::sign_out))
                    >
                        <p class="hidden truncate text-ink-muted md:block" data-account=(email.as_str())>
                            (email.as_str())
                        </p>
                        <button class="link md:mt-1" type="submit">
                            (t!(nav_sign_out))
                        </button>
                        // The public pages: www's, where it answers a signed-in
                        // user too. The help is a tap away on a phone as well.
                        <a
                            class="text-ink-muted hover:text-ink hover:underline md:mt-4 md:block"
                            href=(public(cx, "/help"))
                        >
                            (t!(public_help))
                        </a>
                        <a
                            class="hidden text-ink-muted hover:text-ink hover:underline md:mt-1 md:block"
                            href=(public(cx, ""))
                        >
                            (t!(public_about))
                        </a>
                    </form>
                </header>
            }
            // The bar of a phone covers the bottom of the page: the page
            // ends above it.
            <div class=(class!("min-w-0 flex-1", "pb-16 md:pb-0" if !cooking))>
                if !whole_tutorial && !cooking {
                    tutorial::banner()
                }
                error_boundary(
                    fallback: |error| {
                        if error.downcast_ref::<NotFoundError>().is_none() {
                            return Err(error);
                        }

                        Ok(
                            view! {
                                (StatusCode::NOT_FOUND)
                                <main class="page">
                                    <div class="state">
                                        <h1 class="state-title text-2xl">(t!(not_found_title))</h1>
                                        <p class="state-text">(t!(not_found_text))</p>
                                        <p class="mt-2">
                                            <a class="btn" href=(back)>(t!(not_found_home))</a>
                                        </p>
                                    </div>
                                </main>
                            },
                        )
                    },
                    (slot)
                )
            </div>
        </div>
        <script src=(KEEP) defer="" data-worker=(href!(_installed::worker))></script>
    })
}

/// How many of their last recipes the home shows who reads it.
const LATEST: i64 = 6;

/// The home: what the application is, the tutorial of who reads it, until
/// they skip it, and their last recipes.
#[page]
pub async fn home(cx: &Cx) -> Result<impl View> {
    Ok(view! { welcome(failure: None) })
}

/// The home, and what `failure` says of skipping the tutorial, when that
/// was just refused.
#[component]
pub(crate) async fn welcome(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    // The last recipes of who reads the page: what the home opens on.
    let latest: Vec<recipes::Card> =
        read(crate::recipes::list_of(db(cx), &account(cx).id, None, None, LATEST).await)?
            .into_iter()
            .map(|recipe| recipes::Card::of(cx, recipe))
            .collect();
    let any = !latest.is_empty();

    Ok(view! {
        <main class="page max-w-5xl">
            <h1 class="font-serif text-4xl font-semibold tracking-tight md:text-5xl">(t!(home_title))</h1>
            <p class="lead mt-4 max-w-2xl">(t!(home_text))</p>
            <div class="max-w-3xl">tutorial::steps(failure: failure)</div>
            <section class="mt-12" aria-labelledby="home-latest">
                <div class="flex flex-wrap items-end justify-between gap-3">
                    <h2 id="home-latest" class="h2 text-2xl">(t!(home_latest))</h2>
                    if any {
                        <a class="link" href=(href!(recipes::list))>(t!(home_all_recipes))</a>
                    }
                </div>
                if any {
                    <div class="mt-4">recipes::cards(cards: latest)</div>
                } else {
                    <div class="state mt-4" data-empty="recipes">
                        <h3 class="state-title">(t!(recipes_none_title))</h3>
                        <p class="state-text">(t!(recipes_none))</p>
                        <p class="mt-2 flex flex-wrap justify-center gap-3">
                            <a class="btn" href=(href!(recipes::new::blank))>(t!(recipes_new))</a>
                            <a class="btn btn-quiet" href=(href!(recipes::import::ask))>
                                (t!(recipes_import))
                            </a>
                        </p>
                    </div>
                }
            </section>
        </main>
    })
}
