//! The pages of one language, under its code: `/en`, `/fr`.

pub mod contact;
pub mod help;
pub mod privacy;
pub mod terms;

use topcoat::{
    Error, Result,
    context::Cx,
    l10n::{Locale, Translation},
    router::{
        Body, Method, Next, StatusCode,
        error::not_found,
        header::{CACHE_CONTROL, HeaderValue},
        href, layer, module_param, not_found, page,
        request::{method, uri},
        response::Response,
    },
    view::{View, class, component, view},
};

use super::{db, locales, site, t};
use crate::recipes;

module_param!(pub language: Locale else not_found);

// Anything else under a language is that language's "not found" page.
not_found!();

/// The pages of a language, as what follows its code in their address: the
/// home, then one per module below. The sitemap lists them, and each names
/// itself in the other languages.
pub(crate) const PAGES: [&str; 5] = ["", "/help", "/terms", "/privacy", "/contact"];

/// The address of `page`, one of [`PAGES`], in `language`.
pub(crate) fn address(language: &Locale, page: &str) -> String {
    format!("/{}{page}", language.id())
}

/// Which of [`PAGES`] is at `path` in `language`, when one is.
pub(crate) fn page(path: &str, language: &Locale) -> Option<&'static str> {
    let rest = path.strip_prefix(&address(language, ""))?;
    PAGES.into_iter().find(|page| *page == rest)
}

/// How long a page that was read may be shown again without asking: it is
/// the same for everyone in its language, and the count of the home is no
/// older than this.
const KEPT: HeaderValue = HeaderValue::from_static("public, max-age=60");

/// The pages below are read in the language of their address. A code www
/// has no sentences for is the address of nothing, and neither is another
/// way to write one it has (`/EN`): a page has one address.
///
/// A page that is read may be kept a moment ([`KEPT`]); what answers a form,
/// and what says something went wrong, is not.
#[layer]
async fn spoken(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let language = language(cx)?;
    let written = uri(cx)
        .path()
        .strip_prefix(&address(language, ""))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if !written || !locales().contains(language) {
        return Err(not_found().into());
    }
    let mut response = next.run(&cx.with(language.clone()), body).await?;
    if method(cx) == Method::GET && response.status() == StatusCode::OK {
        response.headers_mut().insert(CACHE_CONTROL, KEPT);
    }
    Ok(response)
}

#[page]
pub async fn home(cx: &Cx) -> Result<impl View> {
    let recipes = recipes::count(db(cx)).await.map_err(Error::from_anyhow)?;
    let features = [
        (t!(home_recipes_title), t!(home_recipes_text)),
        (t!(home_dishes_title), t!(home_dishes_text)),
        (t!(home_list_title), t!(home_list_text)),
        (t!(home_groceries_title), t!(home_groceries_text)),
    ];
    let app = &site(cx).app;
    // The listings that are live, each under the sentence of its link.
    let listings: Vec<_> = [
        (t!(get_web), &app.web),
        (t!(get_google_play), &app.google_play),
        (t!(get_app_store), &app.app_store),
        (t!(get_desktop), &app.desktop),
    ]
    .into_iter()
    .filter_map(|(label, link)| Some((label, link.as_deref()?)))
    .collect();

    // The shapes the features are told apart by: they say nothing.
    let shapes = ["blob", "blob blob-lilac", "blob blob-lime", "blob blob-sun"];
    let features: Vec<_> = features.into_iter().zip(shapes).collect();
    let wrap = "mx-auto w-full max-w-6xl px-5 sm:px-10";

    Ok(view! {
        <main>
            <section class=(class!(wrap, "flex flex-wrap items-center gap-x-12 gap-y-8 pt-6 sm:pt-16"))>
                <div class="min-w-0 flex-[1_1_26rem]">
                    <h1 class="font-serif text-4xl font-normal tracking-tight sm:text-5xl">
                        (t!(home_title_lead))
                        " "
                        <span class="title-em">(t!(home_title_em))</span>
                    </h1>
                    <p class="mt-6 max-w-lg text-lg">(t!(home_text))</p>
                    <p class="mt-6 flex flex-wrap gap-3">
                        <a class="btn min-h-14 px-8 max-sm:w-full" href="#get">(t!(nav_get))</a>
                        if let Some(web) = app.web.as_deref() {
                            <a class="btn btn-quiet min-h-14 px-8 max-sm:w-full" href=(web) rel="noopener">
                                (t!(get_web))
                            </a>
                        }
                    </p>
                </div>
                // The kitchen of the application, drawn small over shapes
                // of colour: a picture, which says nothing to who does
                // not see it.
                <div class="relative min-h-[30rem] min-w-0 flex-[1_1_22rem] sm:min-h-[32rem]" aria-hidden="true">
                    <div class="blob top-0 -right-16 h-96 w-96"></div>
                    <div class="blob blob-lilac bottom-5 left-0 size-48"></div>
                    <div class="blob blob-sun right-5 bottom-16 size-20"></div>
                    <div class="absolute top-6 left-1/2 grid w-64 -translate-x-1/2 gap-3 rounded-lg bg-ground p-4 shadow-lg">
                        <p class="font-serif text-xl font-normal">
                            (t!(home_art_lead))
                            " "
                            <span class="title-em">(t!(home_art_em))</span>
                        </p>
                        <div class="overflow-hidden rounded-sm bg-surface shadow-md">
                            <div class="h-20 bg-blob-lime"></div>
                            <div class="grid justify-items-start gap-2 p-3">
                                <p class="text-sm">"Gratin dauphinois, salade verte"</p>
                                <p class="chip chip-sun tabular-nums">"47:12"</p>
                            </div>
                        </div>
                        <div class="flex items-center gap-3 rounded-sm bg-surface p-2 shadow-md">
                            <div class="size-10 shrink-0 rounded-sm bg-blob-lilac"></div>
                            <p class="min-w-0 flex-1 text-sm">"Soupe au pistou"</p>
                            <p class="chip chip-sun">(t!(home_art_cook))</p>
                        </div>
                        <div class="flex items-center gap-3 rounded-sm bg-surface p-2 shadow-md">
                            <div class="size-10 shrink-0 rounded-sm bg-blob-peach"></div>
                            <p class="min-w-0 flex-1 text-sm">"Poulet rôti"</p>
                            <p class="chip chip-sun">(t!(home_art_cook))</p>
                        </div>
                        <div class="flex rounded-full bg-surface p-1 text-xs font-semibold shadow-md">
                            <p class="flex min-h-7 flex-1 items-center justify-center rounded-full bg-tomato text-on-tomato">
                                (t!(home_art_kitchen))
                            </p>
                            <p class="flex min-h-7 flex-1 items-center justify-center text-ink-muted">
                                (t!(home_art_dishes))
                            </p>
                            <p class="flex min-h-7 flex-1 items-center justify-center text-ink-muted">
                                (t!(home_art_groceries))
                            </p>
                        </div>
                    </div>
                </div>
            </section>
            <section class=(class!(wrap, "pt-16"))  aria-labelledby="features">
                <h2 id="features" class="max-w-lg font-serif text-3xl font-normal tracking-tight">
                    (t!(home_features_title))
                </h2>
                <ul class="mt-8 grid gap-6 sm:grid-cols-[repeat(auto-fit,minmax(14.5rem,1fr))]">
                    for ((title, text), shape) in features {
                        <li class="card p-6">
                            <div class=(class!(shape, "static size-13")) aria-hidden="true"></div>
                            <h3 class="mt-3 font-serif text-xl font-normal">(title)</h3>
                            <p class="mt-2 text-sm text-ink-muted">(text)</p>
                        </li>
                    }
                </ul>
            </section>
            // The guided start, and where the application is got: on the
            // tint of the sun, a shape of it past its corner.
            <section id="get" class=(class!(wrap, "pt-16")) aria-labelledby="start">
                <div class="relative overflow-hidden rounded-lg bg-sun-soft p-6 sm:p-12">
                    <div class="blob blob-lime -right-16 -bottom-20 h-60 w-64 bg-sun max-sm:hidden" aria-hidden="true"></div>
                    <div class="relative">
                        <h2 id="start" class="font-serif text-3xl font-normal tracking-tight">
                            (t!(home_start_title))
                        </h2>
                        <p class="mt-4 max-w-xl">(t!(home_start_text))</p>
                        <h3 class="mt-8 font-semibold">(t!(get_title))</h3>
                        <p class="mt-1 max-w-xl">(t!(get_text))</p>
                        if listings.is_empty() {
                            <p class="mt-2 max-w-xl" data-get="coming">
                                (t!(get_coming))
                            </p>
                        } else {
                            <ul class="mt-4 flex flex-wrap gap-3">
                                for (at, (label, link)) in listings.into_iter().enumerate() {
                                    <li class="max-sm:w-full">
                                        <a
                                            class=(class!("btn w-full", "bg-surface text-ink" if at > 0))
                                            href=(link)
                                            rel="noopener"
                                        >
                                            (label)
                                        </a>
                                    </li>
                                }
                            </ul>
                        }
                        <p class="mt-6 text-sm" data-recipes=(recipes)>
                            (t!(home_recipes, count: recipes))
                        </p>
                    </div>
                </div>
            </section>
        </main>
    })
}

/// A part of a legal page: its title, its paragraphs, then the facts it
/// lists, each under its name.
pub(crate) struct Section {
    pub title: Translation<'static>,
    pub paragraphs: Vec<Translation<'static>>,
    pub facts: Vec<(Translation<'static>, String)>,
}

impl Section {
    pub fn new<const N: usize>(
        title: Translation<'static>,
        paragraphs: [Translation<'static>; N],
    ) -> Self {
        Self {
            title,
            paragraphs: paragraphs.into(),
            facts: Vec::new(),
        }
    }

    pub fn facts<const N: usize>(mut self, facts: [(Translation<'static>, &str); N]) -> Self {
        self.facts = facts
            .into_iter()
            .map(|(name, fact)| (name, fact.to_owned()))
            .collect();
        self
    }
}

/// A legal page: what it is, in short, then each of its parts.
#[component]
pub(crate) async fn document(
    cx: &Cx,
    title: Translation<'static>,
    intro: Translation<'static>,
    sections: Vec<Section>,
) -> Result<impl View> {
    let listed: Vec<_> = sections
        .iter()
        .enumerate()
        .map(|(at, section)| (format!("#part-{}", at + 1), section.title.clone()))
        .collect();

    Ok(view! {
        <main class=(READING)>
            contents(contents: listed)
            <article class=(ARTICLE)>
                <h1 class="h1">(title)</h1>
                <p class="mt-4 text-lg">(intro)</p>
                <p class="small mt-2">(t!(legal_updated))</p>
                for (at, section) in sections.into_iter().enumerate() {
                    <section class="mt-8" aria-labelledby=(format!("part-{}", at + 1))>
                        <h2 id=(format!("part-{}", at + 1)) class="font-serif text-2xl font-normal">
                            (section.title)
                        </h2>
                        for paragraph in section.paragraphs {
                            <p class="mt-3">(paragraph)</p>
                        }
                        if !section.facts.is_empty() {
                            <dl class="mt-4 grid gap-x-6 gap-y-2 sm:grid-cols-[12rem_1fr]">
                                for (name, fact) in section.facts {
                                    <dt class="text-ink-muted">(name)</dt>
                                    <dd>(fact)</dd>
                                }
                            </dl>
                        }
                    </section>
                }
                <p class="mt-10 text-sm">
                    <a class="link" href=(href!(contact::contact, language: language(cx)?))>
                        (t!(legal_contact))
                    </a>
                </p>
            </article>
        </main>
    })
}

/// A page that is read: its parts listed beside it where there is room,
/// above it where there is not ([`contents`]), then what it says.
pub(crate) const READING: &str = "mx-auto flex w-full max-w-6xl flex-wrap items-start gap-x-16 gap-y-6 px-5 pt-6 sm:px-10 sm:pt-16";

/// What a page that is read says, in a column that keeps a line readable.
pub(crate) const ARTICLE: &str = "max-w-2xl min-w-0 flex-[999_1_30rem]";

/// The parts of a page that is read: the address of each on the page,
/// under its name.
#[component]
pub(crate) async fn contents(
    cx: &Cx,
    contents: Vec<(String, Translation<'static>)>,
) -> Result<impl View> {
    Ok(view! {
        <nav
            class="grid max-w-72 flex-[1_1_14rem] gap-1 rounded-md bg-sunken p-5 text-sm"
            aria-label=(t!(help_contents))
        >
            <p class="font-semibold text-ink-muted">(t!(help_contents))</p>
            for (address, name) in contents {
                <a class="inline-flex min-h-9 items-center hover:underline" href=(address)>(name)</a>
            }
        </nav>
    })
}
