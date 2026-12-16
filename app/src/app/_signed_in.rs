//! What a signed-in user reads: every page of app but those of [`auth`].
//! Each screen of the application (the kitchen, which holds the list, the
//! recipes, the dishes, the groceries, the settings) is at the address of
//! its module below. `/` is none of them: it leads to the kitchen, the
//! screen opened most.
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
//! read from the rows alone, who reads it among them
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
//! screens is on a line above the page where there is room for one, and a
//! bar that floats over its bottom where there is not. While the reader goes through the
//! tutorial, the step they are at is above every page but the tutorial's
//! own, where every step is ([`tutorial`]).
//!
//! [`auth`]: super::auth

pub mod dishes;
pub mod groceries;
pub mod kitchen;
pub mod recipes;
pub mod settings;
pub mod tutorial;

use std::future::Future;
use std::time::Duration;

use timada_core::unix_now;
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
use crate::api::{Account, Asking, CommandError, Refusal};
use crate::events::Events;
use crate::session::{self, Kept};
use crate::sessions::{self, InUse, Known, Reader, Session};
use crate::settings::Settings;
use crate::tutorial::Tutorial;

/// How long a browser waits before it asks again, when app could not say
/// who it is: in seconds.
const RETRY_AFTER_SECS: u64 = 5;

// Anything else is the "not found" page, of a signed-in user's too.
not_found!();

/// How long a page waits for the api to answer a load, of what it shows or
/// of who reads it, before it goes by what app holds.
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

/// The session of who reads the page: the device they read it on.
pub(crate) fn session_of(cx: &Cx) -> &Session {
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

/// A number told from `id`, the same every time: what draws a thing with no
/// picture the same on every page.
pub(crate) fn seed(id: &str) -> usize {
    id.bytes().map(usize::from).sum()
}

/// The picture of a recipe or of a dish, filling what it is in (a box that
/// is `relative` and cuts what goes past it). With none, a colour and a
/// shape drawn from `seed` keep its place: they say nothing.
#[component]
pub(crate) async fn photo(cx: &Cx, picture: Option<String>, seed: usize) -> Result<impl View> {
    let ground = [
        "bg-blob-peach",
        "bg-blob-lime",
        "bg-blob-lilac",
        "bg-sunken",
    ][seed % 4];
    let shape = [
        "blob top-1/4 left-1/4 h-full w-3/4 bg-ground",
        "blob blob-lime top-1/3 -left-1/6 h-full w-3/4 bg-ground",
        "blob blob-lilac -top-1/4 left-1/3 h-full w-3/4 bg-ground",
        "blob top-1/3 left-1/6 h-full w-3/4 bg-ground",
        "blob blob-lime -top-1/6 -left-1/6 h-full w-3/4 bg-ground",
    ][seed % 5];

    Ok(view! {
        if let Some(picture) = picture {
            <img class="absolute inset-0 size-full object-cover" src=(picture) alt="" loading="lazy">
        } else {
            <span class=(class!("absolute inset-0 block", ground)) aria-hidden="true">
                <span class=(shape)></span>
            </span>
        }
    })
}

/// The shape of colour behind the title of a screen, past the corner of
/// the page: `colour` is `blob-lilac`, `blob-lime` or nothing, the peach.
#[component]
pub(crate) async fn backdrop(cx: &Cx, colour: &'static str) -> Result<impl View> {
    Ok(view! {
        <div
            class=(class!(
                "blob -top-36 -right-28 -z-10 h-96 w-96 origin-top-right max-sm:scale-50",
                colour,
            ))
            aria-hidden="true"
        ></div>
    })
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

/// What is known of the session `kept`, and of who it signs in.
///
/// The rows of app say it, without the api being asked anything. On a page
/// that follows a command (`following`) they are read with the events the
/// api wrote after them: the command may have ended the session, or
/// renamed its user. So is a session app has not followed yet, one that
/// just signed in. When the api's events cannot be read, the rows are gone
/// by; when they hold nothing of the session, it stays unknown, and nobody
/// is let through.
async fn reader(cx: &Cx, kept: &Kept, following: bool) -> Result<Known> {
    let (db, id, now) = (db(cx), sessions::id_of(&kept.token), unix_now());
    let known = read(sessions::row_of(db, &id, now).await)?;
    if !following && known != Known::Unknown {
        return Ok(known);
    }
    let events = context::<Events>(cx);
    if events.connected() {
        match timeout(LOADED_WITHIN, sessions::of(events.executor(), db, &id, now)).await {
            Ok(Ok(Some(reader))) => return Ok(Known::Reads(reader)),
            Ok(Ok(None)) => return Ok(Known::Over),
            Ok(Err(err)) => tracing::warn!(
                err = format!("{err:#}"),
                "the api's events do not say who reads app: going by the read model"
            ),
            Err(_) => tracing::warn!(
                "the api's events did not say who reads app in time: going by the read model"
            ),
        }
    }
    Ok(known)
}

/// Tells the api the session of who reads the page is in use, when it has
/// not noted so for a day: it extends the sessions it sees used, and sees
/// the commands of a user, not the pages they read. Once, and on its own
/// time: the page does not wait for it, and is read whether the api hears
/// or not.
fn note_use(cx: &Cx, session: &Session, token: &str) {
    if !session.use_unnoted(unix_now()) || !context::<InUse>(cx).tell(&session.id) {
        return;
    }
    let (api, token) = (api(cx).clone(), token.to_owned());
    tokio::spawn(async move {
        if let Err(err) = api.in_use(&token).await {
            tracing::debug!(
                err = format!("{err:#}"),
                "the api was not told a session is in use"
            );
        }
    });
}

/// Lets a signed-in user through, and nobody else. Whose session the
/// browser keeps is read from what app follows of the api's sessions
/// ([`reader`]): a session that ended elsewhere reads until app followed
/// its end, a moment later, and does nothing meanwhile, the api being
/// handed the token with every command.
///
/// A browser that keeps nothing is sent to sign in. One that keeps a
/// session that is over, or the marker of one without it, has both cookies
/// taken back and is sent to the main domain: what the gateway then serves
/// it is www.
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
    let Reader { session, user } = match reader(cx, &kept, following).await? {
        Known::Reads(reader) => reader,
        Known::Over => return Err(signed_out(cx)),
        Known::Unknown => {
            tracing::warn!(
                "app has not followed the session of who reads it, and does not reach the api's events"
            );
            return Err(service_unavailable(RETRY_AFTER_SECS).into());
        }
    };
    note_use(cx, &session, &kept.token);
    // Whose page it is, for what the browser keeps of it for when the
    // network is away: the "not found" page is theirs too.
    if let Ok(reader) = HeaderValue::from_str(&user.id) {
        response_headers(cx).append(READER, reader);
    }
    let token = Token(kept.token.clone());
    // The api extends a session that is used: so does the browser. And a
    // session never goes without its marker.
    if session.expires_at > kept.expires_at || !session::marked(cx) {
        session::keep(
            cx,
            Kept {
                expires_at: session.expires_at,
                ..kept
            },
        )?;
    }
    let cx = cx.with_many((user, session, token, Following(following)));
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

/// Takes back what the browser keeps of a session that is over, and sends
/// the browser to the main domain.
pub(crate) fn signed_out(cx: &Cx) -> Error {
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
    // A screen is current on the pages under it too.
    let under = |address: &str| {
        reading
            .strip_prefix(address)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    // The recipes are listed on the screen of the dishes: their pages are
    // under it.
    let recipes = under(href!(recipes::list).resolve(cx).to_string().as_str());
    [
        (href!(kitchen::show).resolve(cx), t!(list_title), false),
        (href!(dishes::list).resolve(cx), t!(dishes_title), recipes),
        (
            href!(groceries::show).resolve(cx),
            t!(groceries_title),
            false,
        ),
        (href!(settings::show).resolve(cx), t!(settings_title), false),
    ]
    .into_iter()
    .map(|(address, name, also)| {
        let address = address.to_string();
        Screen {
            current: also || under(address.as_str()),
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
    let brand = href!(kitchen::show).resolve(cx).to_string();
    let back = brand.clone();
    // Its page shows the whole tutorial, and so does skipping it when that
    // failed: the step the reader is at is above the other pages.
    let reading = uri(cx).path();
    let whole_tutorial = [
        href!(tutorial::show).resolve(cx).to_string(),
        href!(tutorial::skip).resolve(cx).to_string(),
    ]
    .iter()
    .any(|address| reading == address);
    // A recipe being cooked is read from across the counter: nothing else
    // is on its page.
    let cooking = reading
        .strip_prefix(href!(recipes::list).resolve(cx).to_string().as_str())
        .is_some_and(|rest| rest.starts_with('/') && rest.ends_with("/cook"));

    Ok(view! {
        // The name, the screens and the way out on a line above the page.
        // Below `sm`, a phone: the screens leave the line for a bar that
        // floats over the bottom of the page.
        // What a screen draws behind its title is cut at the edge of the
        // page, and stays under what the page says.
        <div class="relative isolate min-h-dvh overflow-x-clip">
            if !cooking {
                <header
                    class="mx-auto flex w-full max-w-6xl flex-wrap items-center gap-x-8 gap-y-3 px-5 py-3 sm:px-10 sm:py-5"
                >
                    <a class="brand" href=(brand) aria-label=(t!(nav_home))>
                        "imkitchen"
                    </a>
                    // Between a phone and a desk, the screens take a line
                    // of their own under the name: beside it, the line
                    // would break where a language is longer.
                    <div class="hidden basis-full sm:max-lg:order-last sm:max-lg:block" aria-hidden="true"></div>
                    <nav
                        class="nav fixed inset-x-5 bottom-5 z-10 sm:static sm:max-lg:order-last sm:max-lg:mr-auto"
                        aria-label=(t!(nav_screens))
                    >
                        for screen in screens {
                            <a
                                class="nav-item truncate"
                                href=(screen.address)
                                aria-current=(screen.current.then_some("page"))
                            >
                                (screen.name)
                            </a>
                        }
                    </nav>
                    // Who is signed in, and the way out, at the end of the
                    // line. The line is no wider on a wider screen: the
                    // address is said, not shown (the settings show it),
                    // and the way to the public pages shows only where
                    // the line holds it in every language. In the
                    // ink, which is read over the shape a screen draws
                    // behind its title.
                    <form
                        class="ml-auto flex min-w-0 items-center gap-4 text-sm whitespace-nowrap"
                        method="post"
                        action=(href!(auth::sign_out))
                    >
                        <p class="sr-only" data-account=(email.as_str())>
                            (email.as_str())
                        </p>
                        // The public pages: www's, where it answers a signed-in
                        // user too. The help is a tap away on a phone as well.
                        <a class="hover:underline" href=(public(cx, "/help"))>
                            (t!(public_help))
                        </a>
                        <a
                            class="hidden hover:underline xl:block"
                            href=(public(cx, ""))
                        >
                            (t!(public_about))
                        </a>
                        <button class="cursor-pointer font-semibold underline underline-offset-2" type="submit">
                            (t!(nav_sign_out))
                        </button>
                    </form>
                </header>
            }
            <div class="min-w-0">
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
                                            <a class="btn" href=(back)>(t!(back_to_kitchen))</a>
                                        </p>
                                    </div>
                                </main>
                            },
                        )
                    },
                    (slot)
                )
            </div>
            // The bar of a phone covers the bottom of the page: the page
            // ends above it.
            if !cooking {
                <div class="h-28 sm:hidden" aria-hidden="true"></div>
            }
        </div>
        <script src=(KEEP) defer="" data-worker=(href!(_installed::worker))></script>
    })
}

/// `/`: no page of its own. Who is signed in is sent to the kitchen, the
/// screen they open most.
#[page]
pub async fn home(cx: &Cx) -> Result<impl View> {
    Err::<(), _>(see_other(href!(kitchen::show).resolve(cx)).into())
}
