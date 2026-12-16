//! `/recipes/import`: where a recipe is imported from a page of the web.
//!
//! The address of the page is all that is asked: the api fetches it and
//! reads the recipe it holds. What it gives is a recipe of who asked, theirs
//! to rewrite like one they wrote, and the browser is sent to it. A page
//! the api cannot read, or reads no recipe on, is said as the api words it.
//!
//! A site that only answers the browsers of people refuses the api
//! (`page_unreachable`). The form then asks for the page itself, which the
//! person has: its source pasted, or the page saved as a file. It is sent
//! next to the address, and the api reads the recipe on it and fetches
//! nothing.

use imkitchen_aggregates::tutorial::Step;
use serde::Serialize;
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{BodyLimit, StatusCode, content::multipart::Multipart, error::see_other, href, page},
    view::{View, component, view},
};

use super::{Written, all, recipe_id, show};
use crate::app::_signed_in::dishes::_form::Left;
use crate::app::_signed_in::{Failure, asking, backdrop, failed, tutorial};
use crate::app::{api, language, t};

/// The most the api takes of a page, in bytes (its `PAGE_MAX`).
const PAGE_MAX: usize = 4 * 1024 * 1024;

/// The most the form may weigh: a page pasted and one chosen, each as much
/// as the api takes, so that one too heavy is said so here and not by a
/// bare "too large".
const FORM_LIMIT: BodyLimit = BodyLimit::max(3 * PAGE_MAX);

/// The refusal of a page the api could not fetch.
const PAGE_UNREACHABLE: &str = "page_unreachable";

/// What the form posts.
#[derive(Default)]
struct Posted {
    url: String,
    /// The page itself, when it was given: the file that was chosen, or
    /// else the source that was pasted.
    html: Option<String>,
    /// Whether the form asked for the page itself.
    page_asked: bool,
}

impl Posted {
    async fn of(mut multipart: Multipart) -> Result<Self> {
        let mut posted = Self::default();
        let mut pasted = None;
        while let Some(field) = multipart.next_field().await? {
            match field.name() {
                Some("url") => posted.url = field.text().await?,
                Some("html") => {
                    posted.page_asked = true;
                    let text = field.text().await?;
                    if !text.trim().is_empty() {
                        pasted = Some(text);
                    }
                }
                Some("page") => {
                    posted.page_asked = true;
                    // A form whose file was not chosen sends an empty one.
                    // A page that is not UTF-8 keeps what the recipe needs:
                    // what describes it is ASCII, but for the accents.
                    let bytes = field.bytes().await?;
                    if !bytes.is_empty() {
                        posted.html = Some(String::from_utf8_lossy(&bytes).into_owned());
                    }
                }
                _ => {}
            }
        }
        posted.html = posted.html.or(pasted);
        Ok(posted)
    }
}

/// What the api is sent.
#[derive(Serialize)]
struct ImportBody<'a> {
    url: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<&'a str>,
}

/// What the form shows again.
#[derive(Default)]
struct Again {
    url: String,
    failure: Option<Failure>,
    /// Whether to ask for the page itself.
    page_asked: bool,
    /// Whether the page that was given is more than the api takes.
    page_too_large: bool,
}

#[page(with(Metadata::new().title(t!(import_meta_title))))]
pub async fn ask(cx: &Cx) -> Result<impl View> {
    Ok(view! { content(again: Again::default()) })
}

#[page(
    POST,
    with(Metadata::new().title(t!(import_meta_title))),
    with(FORM_LIMIT)
)]
async fn submit(cx: &Cx, multipart: Multipart) -> Result<impl View> {
    let again = hand(cx, Posted::of(multipart).await?).await?;

    Ok(view! { content(again: again) })
}

/// Hands what the form posted to the api. Once it made a recipe of it, the
/// browser is sent to the recipe; anything else is the form again.
async fn hand(cx: &Cx, posted: Posted) -> Result<Again> {
    let html = posted.html.as_deref();
    if html.is_some_and(|html| html.len() > PAGE_MAX) {
        return Ok(Again {
            url: posted.url,
            failure: None,
            page_asked: true,
            page_too_large: true,
        });
    }
    let language = language(cx);
    let body = ImportBody {
        url: &posted.url,
        html,
    };
    let imported = api(cx)
        .create::<_, Written>(asking(cx, &language), &["recipes", "import"], &body)
        .await;
    let failure = match imported {
        Ok(written) => {
            // A recipe imported is the first step of the tutorial too.
            tutorial::noted(cx, Step::Recipe).await;
            // Imported from the form of a dish that lacked it: back to
            // that form, which picks it.
            let then = match Left::of(cx) {
                Some(left) => left.back(cx, Some(&written.id)),
                None => href!(show, recipe_id: written.id.as_str())
                    .resolve(cx)
                    .to_string(),
            };
            return Err(see_other(then).into());
        }
        Err(err) => Failure::of(cx, err)?,
    };
    // The page the api could not fetch is asked of the person, and stays
    // asked while what they give does not make a recipe.
    let unreachable =
        matches!(&failure, Failure::Refused(refusal) if refusal.code == PAGE_UNREACHABLE);
    Ok(Again {
        url: posted.url,
        failure: Some(failure),
        page_asked: posted.page_asked || unreachable,
        page_too_large: false,
    })
}

#[component]
async fn content(cx: &Cx, again: Again) -> Result<impl View> {
    let Again {
        url,
        failure,
        page_asked,
        page_too_large,
    } = again;
    let url_refused = failure.as_ref().and_then(|failure| failure.field("url"));
    let too_large = page_too_large.then_some(StatusCode::PAYLOAD_TOO_LARGE);
    // The form of a dish it is imported from, which every post carries on
    // and giving up goes back to.
    let left = Left::of(cx);
    let action = href!(submit)
        .query(Left::carried(left.as_ref()))
        .resolve(cx)
        .to_string();
    let back = left.map(|left| left.back(cx, None));

    Ok(view! {
        <main class="page">
            if let Some(back) = back {
                <p class="text-sm">
                    <a class="link" href=(back) data-back="dish">(t!(recipe_back_to_dish))</a>
                </p>
                <p class="notice mt-4" data-for="dish">(t!(recipe_for_dish))</p>
            } else {
                <p class="text-sm"><a class="link" href=(all(cx))>(t!(recipes_all))</a></p>
            }
            backdrop(colour: "blob-lime")
            <h1 class="h1 mt-2">(t!(import_title))</h1>
            <p class="mt-2 text-ink-muted">(t!(import_text))</p>
            <form
                class="card mt-6 grid gap-4 p-4 sm:p-6"
                method="post"
                action=(action)
                enctype="multipart/form-data"
            >
                failed(failure: failure)
                <div>
                    <label class="label" for="import-url">(t!(import_url))</label>
                    <input
                        id="import-url"
                        class="input"
                        type="url"
                        name="url"
                        value=(url)
                        placeholder="https://"
                        aria-invalid=(url_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = url_refused {
                        <p class="field-error" data-field="url">(message)</p>
                    }
                </div>
                if page_asked {
                    <fieldset class="border-t border-line pt-4" data-page="asked">
                        <legend class="h2 float-left w-full">(t!(import_page))</legend>
                        <p class="small clear-both mt-1">(t!(import_page_text))</p>
                        if let Some(status) = too_large {
                            (status)
                            <p class="field-error" role="alert" data-field="html">
                                (t!(import_page_too_large))
                            </p>
                        }
                        <div class="mt-4">
                            <label class="label" for="import-html">(t!(import_page_source))</label>
                            <textarea
                                id="import-html"
                                class="input"
                                name="html"
                                rows="6"
                                spellcheck="false"
                                autocomplete="off"
                                aria-invalid=(page_too_large.then_some("true"))
                            ></textarea>
                        </div>
                        <div class="mt-4">
                            <label class="label" for="import-page">(t!(import_page_file))</label>
                            <input
                                id="import-page"
                                class="block w-full text-sm"
                                type="file"
                                name="page"
                                accept=".html,.htm,text/html"
                            >
                        </div>
                    </fieldset>
                }
                <div>
                    <button class="btn" type="submit">(t!(import_submit))</button>
                </div>
            </form>
        </main>
    })
}
