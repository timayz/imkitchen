//! `/groceries/aisles`: where who reads the page keeps the aisles they sort
//! their groceries into, those of the store they shop at: they make them,
//! rename them, remove them and put them in the order they walk them.
//!
//! Nothing is guessed: a user who made no aisle has none. Each of what the
//! page does is a command of the api's, posted by a form of its own, which
//! sends the browser back to the aisles as the api left them; what it
//! refuses is said on the page. It works without a script: an aisle is
//! moved one place at a time, by the buttons of its row.
//!
//! Removing an aisle removes nothing to buy: what was in it is in no aisle
//! again.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{content::Form, error::see_other, href, page, path_param},
    view::{View, component, view},
};

use super::{AISLE_NOT_FOUND, sorted};
use crate::api::CommandError;
use crate::app::_signed_in::{Failure, asking, failed};
use crate::app::{api, language, t};

/// How many aisles the api lets a user have: past them, the page offers no
/// other.
const AISLES_MAX: usize = 30;

/// How long the api lets the name of an aisle be.
const NAME_MAX: usize = 40;

path_param!(pub aisle_id);

/// What a form that names an aisle posts.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Named {
    name: String,
}

/// What the api is told of the name of an aisle.
#[derive(Serialize)]
struct NameBody<'a> {
    name: &'a str,
}

/// What the api is told of the order of the aisles.
#[derive(Serialize)]
struct OrderBody<'a> {
    ids: Vec<&'a str>,
}

/// How a form that was posted went, when it did not send the browser on.
#[derive(Default)]
struct Again {
    failure: Option<Failure>,
    /// The name that was typed, and the aisle it was typed for: `None`
    /// for the one to make.
    typed: Option<(Option<String>, String)>,
}

/// What a command on the aisles answers: once the api did it, the browser
/// is sent to the aisles, which show what it did, and so it is when the
/// aisle is no more, removed on another device; anything else is the page
/// again, with what was `typed`.
fn handed(
    cx: &Cx,
    asked: Result<(), CommandError>,
    typed: Option<(Option<String>, String)>,
) -> Result<Again> {
    match asked {
        Ok(()) => Err(see_other(href!(show).resolve(cx)).into()),
        Err(CommandError::Refused(refusal)) if refusal.code == AISLE_NOT_FOUND => {
            Err(see_other(href!(show).resolve(cx)).into())
        }
        Err(err) => Ok(Again {
            failure: Some(Failure::of(cx, err)?),
            typed,
        }),
    }
}

/// Moves the aisle of the address one place: earlier in the store, or
/// later. One that is already first, or last, stays where it is.
async fn moved(cx: &Cx, earlier: bool) -> Result<Again> {
    let id = aisle_id(cx);
    let aisles = sorted(cx).await?.aisles;
    let mut ids: Vec<&str> = aisles.iter().map(|aisle| aisle.id.as_str()).collect();
    let at = ids.iter().position(|one| *one == id);
    let to = at.and_then(|at| match earlier {
        true => at.checked_sub(1),
        false => Some(at + 1).filter(|to| *to < ids.len()),
    });
    let (Some(at), Some(to)) = (at, to) else {
        return Err(see_other(href!(show).resolve(cx)).into());
    };
    ids.swap(at, to);
    let language = language(cx);
    let asked = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["groceries", "aisles"],
            Some(&OrderBody { ids }),
        )
        .await;
    handed(cx, asked, None)
}

#[page(with(Metadata::new().title(t!(aisles_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { content(again: Again::default()) })
}

/// Makes an aisle, after those there are.
#[page(POST, with(Metadata::new().title(t!(aisles_meta_title))))]
async fn make(cx: &Cx, Form(named): Form<Named>) -> Result<impl View> {
    let language = language(cx);
    let body = NameBody {
        name: named.name.trim(),
    };
    let asked = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["groceries", "aisles"],
            Some(&body),
        )
        .await;
    let again = handed(cx, asked, Some((None, named.name)))?;

    Ok(view! { content(again: again) })
}

#[page(POST "./{aisle_id}/rename", with(Metadata::new().title(t!(aisles_meta_title))))]
async fn rename(cx: &Cx, Form(named): Form<Named>) -> Result<impl View> {
    let id = aisle_id(cx);
    let language = language(cx);
    let body = NameBody {
        name: named.name.trim(),
    };
    let asked = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["groceries", "aisles", id],
            Some(&body),
        )
        .await;
    let again = handed(cx, asked, Some((Some(id.to_owned()), named.name)))?;

    Ok(view! { content(again: again) })
}

#[page(POST "./{aisle_id}/remove", with(Metadata::new().title(t!(aisles_meta_title))))]
async fn remove(cx: &Cx) -> Result<impl View> {
    let language = language(cx);
    let asked = api(cx)
        .command(
            asking(cx, &language),
            Method::DELETE,
            &["groceries", "aisles", aisle_id(cx)],
            None::<&()>,
        )
        .await;
    let again = handed(cx, asked, None)?;

    Ok(view! { content(again: again) })
}

/// Moves an aisle one place earlier in the store.
#[page(POST "./{aisle_id}/up", with(Metadata::new().title(t!(aisles_meta_title))))]
async fn up(cx: &Cx) -> Result<impl View> {
    let again = moved(cx, true).await?;

    Ok(view! { content(again: again) })
}

/// Moves an aisle one place later in the store.
#[page(POST "./{aisle_id}/down", with(Metadata::new().title(t!(aisles_meta_title))))]
async fn down(cx: &Cx) -> Result<impl View> {
    let again = moved(cx, false).await?;

    Ok(view! { content(again: again) })
}

/// An aisle, as its row shows it.
struct Row {
    id: String,
    /// The name in its field: the one it has, or the one just typed for it
    /// that the api refused.
    name: String,
    /// What the aisle goes by, whatever is typed.
    called: String,
    /// What the api says of the name typed for it.
    refused: Option<String>,
    first: bool,
    last: bool,
    rename: String,
    remove: String,
    up: String,
    down: String,
}

/// The aisles of who reads the page, and how the form that was just posted
/// went.
#[component]
async fn content(cx: &Cx, again: Again) -> Result<impl View> {
    let Again { failure, typed } = again;
    let aisles = sorted(cx).await?.aisles;
    let name_refused = failure.as_ref().and_then(|failure| failure.field("name"));
    let (typed_for, typed_name) = match typed {
        Some((whose, name)) => (Some(whose), name),
        None => (None, String::new()),
    };
    let count = aisles.len();
    let rows: Vec<Row> = aisles
        .into_iter()
        .enumerate()
        .map(|(at, aisle)| {
            let typed_here = typed_for
                .as_ref()
                .is_some_and(|whose| whose.as_deref() == Some(&aisle.id));
            let id = aisle.id.as_str();
            Row {
                rename: href!(rename, aisle_id: id).resolve(cx).to_string(),
                remove: href!(remove, aisle_id: id).resolve(cx).to_string(),
                up: href!(up, aisle_id: id).resolve(cx).to_string(),
                down: href!(down, aisle_id: id).resolve(cx).to_string(),
                name: match typed_here {
                    true => typed_name.clone(),
                    false => aisle.name.clone(),
                },
                refused: name_refused.clone().filter(|_| typed_here),
                first: at == 0,
                last: at + 1 == count,
                called: aisle.name,
                id: aisle.id,
            }
        })
        .collect();
    // What was typed for a new aisle, and what the api says of it.
    let making = typed_for.as_ref().is_some_and(Option::is_none);
    let new_name = if making { typed_name } else { String::new() };
    let new_refused = name_refused.filter(|_| making);
    let full = count >= AISLES_MAX;
    let move_button = "btn btn-quiet btn-sm";

    Ok(view! {
        <main class="page" data-aisles=(count)>
            <p>
                <a class="btn btn-quiet btn-sm min-h-11" href=(href!(super::show))>(t!(aisles_back))</a>
            </p>
            <h1 class="h1 mt-4">(t!(aisles_title))</h1>
            <p class="mt-2 text-ink-muted">(t!(aisles_text))</p>
            <div class="mt-6 empty:hidden">failed(failure: failure)</div>
            if count == 0 {
                <div class="state mt-8" data-empty="">
                    <span class="blob blob-lime -top-10 -right-10 size-40" aria-hidden="true"></span>
                    <h2 class="state-title">(t!(aisles_none_title))</h2>
                    <p class="state-text">(t!(aisles_none))</p>
                </div>
            }
            <ol class="mt-6 grid gap-3 empty:hidden">
                for row in rows {
                    <li class="card px-4 py-3" data-aisle=(row.id.as_str()) data-name=(row.called.as_str())>
                        <form class="flex flex-wrap items-end gap-3" method="post" action=(row.rename)>
                            <div class="min-w-0 flex-1">
                                <label class="label" for=(format!("aisle-{}", row.id))>(t!(aisles_name))</label>
                                <input
                                    id=(format!("aisle-{}", row.id))
                                    class="input"
                                    type="text"
                                    name="name"
                                    value=(row.name)
                                    maxlength=(NAME_MAX)
                                    aria-invalid=(row.refused.is_some().then_some("true"))
                                    required=""
                                >
                                if let Some(message) = row.refused {
                                    <p class="field-error" data-field="name">(message)</p>
                                }
                            </div>
                            <button class="btn btn-quiet" type="submit">(t!(aisles_rename))</button>
                        </form>
                        <div class="mt-3 flex flex-wrap items-start gap-3">
                            <form method="post" action=(row.up)>
                                <button
                                    class=(move_button)
                                    type="submit"
                                    aria-label=(t!(aisles_up, name: row.called.as_str()))
                                    disabled=(row.first.then_some(""))
                                >
                                    "↑"
                                </button>
                            </form>
                            <form method="post" action=(row.down)>
                                <button
                                    class=(move_button)
                                    type="submit"
                                    aria-label=(t!(aisles_down, name: row.called.as_str()))
                                    disabled=(row.last.then_some(""))
                                >
                                    "↓"
                                </button>
                            </form>
                            <details class="disclosure">
                                <summary>(t!(aisles_remove))</summary>
                                <p class="mt-3 max-w-sm text-ink-muted">(t!(aisles_remove_warning))</p>
                                <form class="mt-3" method="post" action=(row.remove) data-action="remove">
                                    <button class="btn btn-danger" type="submit">
                                        (t!(aisles_remove_confirm))
                                    </button>
                                </form>
                            </details>
                        </div>
                    </li>
                }
            </ol>
            if full {
                <p class="small mt-8" data-full="">(t!(aisles_full))</p>
            } else {
                // What is added is set into the page, apart from what
                // is there.
                <form
                    class="mt-6 flex flex-wrap items-end gap-3 rounded-md bg-sunken p-4"
                    method="post"
                    action=(href!(make))
                    data-action="make"
                >
                    <div class="min-w-0 flex-1">
                        <label class="label" for="aisle-new">(t!(aisles_new))</label>
                        <input
                            id="aisle-new"
                            class="input"
                            type="text"
                            name="name"
                            value=(new_name)
                            maxlength=(NAME_MAX)
                            aria-invalid=(new_refused.is_some().then_some("true"))
                            required=""
                        >
                        if let Some(message) = new_refused {
                            <p class="field-error" data-field="name">(message)</p>
                        }
                    </div>
                    <button class="btn" type="submit">(t!(aisles_make))</button>
                </form>
            }
        </main>
    })
}
