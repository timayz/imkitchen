//! `/groceries/{item_id}/aisle`: where an item of the groceries is put in
//! one of the aisles of who reads the page, or taken out of any.
//!
//! An item is put in an aisle once: it is there on every list that calls
//! for it after that, whatever the amount and whatever it is counted in.
//! Each aisle is a button of one form, and so is "no aisle": the one that
//! is pressed is a command of the api's, and the browser is sent back to
//! the groceries, which show the item where it now is.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{not_found, see_other},
        href, page,
    },
    view::{View, class, component, view},
};

use super::{AISLE_NOT_FOUND, ITEM_NOT_FOUND, aisles, changed, item_id, show, sorted, standing};
use crate::api::CommandError;
use crate::app::_signed_in::{Failure, asking, backdrop, failed};
use crate::app::{api, language, t};

/// What the form posts: the aisle that was pressed, nothing for none.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Chosen {
    aisle_id: String,
}

/// What the api is told of the aisle an item goes in.
#[derive(Serialize)]
struct PlaceBody<'a> {
    aisle_id: &'a str,
}

#[page("./{item_id}/aisle", with(Metadata::new().title(t!(place_meta_title))))]
pub async fn ask(cx: &Cx) -> Result<impl View> {
    Ok(view! { chooser(failure: None) })
}

/// Puts the item in the aisle that was pressed, or in none. An item the
/// list no longer calls for sends the browser to the groceries as they now
/// stand; an aisle that is no more, to the aisles there are.
#[page(POST "./{item_id}/aisle", with(Metadata::new().title(t!(place_meta_title))))]
async fn submit(cx: &Cx, Form(chosen): Form<Chosen>) -> Result<impl View> {
    let id = item_id(cx);
    let language = language(cx);
    let asking = asking(cx, &language);
    let item = ["groceries", "items", id, "aisle"];
    let asked = match chosen.aisle_id.as_str() {
        "" => {
            api(cx)
                .command(asking, Method::DELETE, &item, None::<&()>)
                .await
        }
        aisle_id => {
            let body = PlaceBody { aisle_id };
            api(cx)
                .command(asking, Method::PUT, &item, Some(&body))
                .await
        }
    };
    let failure = match asked {
        Ok(()) => return Err(see_other(href!(show).resolve(cx)).into()),
        Err(CommandError::Refused(refusal)) if refusal.code == ITEM_NOT_FOUND => {
            return Err(see_other(changed(cx)).into());
        }
        Err(CommandError::Refused(refusal)) if refusal.code == AISLE_NOT_FOUND => {
            return Err(see_other(href!(ask, item_id: id).resolve(cx)).into());
        }
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! { chooser(failure: Some(failure)) })
}

/// An aisle the item may go in, as its button shows it.
struct Row {
    id: String,
    name: String,
    /// The item is in it.
    current: bool,
}

/// The aisles the item of the address may go in, the one it is in told
/// apart, and what `failure` says of the command that was just refused.
#[component]
async fn chooser(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let id = item_id(cx);
    let groceries = standing(cx).await?;
    let Some(grocery) = groceries.into_iter().find(|grocery| grocery.id == id) else {
        return Err(not_found().into());
    };
    let sorted = sorted(cx).await?;
    let current = sorted.aisle_of(&grocery.placed_as).map(str::to_owned);
    let placed = current.is_some();
    let rows: Vec<Row> = sorted
        .aisles
        .into_iter()
        .map(|aisle| Row {
            current: current.as_deref() == Some(aisle.id.as_str()),
            id: aisle.id,
            name: aisle.name,
        })
        .collect();
    let none = rows.is_empty();
    let action = href!(submit, item_id: id).resolve(cx).to_string();

    Ok(view! {
        <main class="page max-w-xl" data-place=(id)>
            backdrop(colour: "")
            <h1 class="h1">(t!(place_title, name: grocery.name.as_str()))</h1>
            <p class="mt-2 text-ink-muted">(t!(place_text))</p>
            <div class="mt-6 empty:hidden">failed(failure: failure)</div>
            if none {
                <div class="state mt-8" data-empty="">
                    <h2 class="state-title">(t!(aisles_none_title))</h2>
                    <p class="state-text">(t!(aisles_none))</p>
                </div>
            }
            // An aisle a row to tap: the one the item is in on the tint,
            // told by more than its colour.
            <form class="mt-6 grid gap-3" method="post" action=(action)>
                for row in rows {
                    <button
                        data-aisle=(row.id.as_str())
                        class=(class!(
                            "flex min-h-13 cursor-pointer items-center justify-between gap-3 rounded-lg px-6 py-2 text-left font-semibold",
                            "bg-tomato-soft" if row.current,
                            "bg-surface shadow-md hover:text-tomato-strong" if !row.current,
                        ))
                        type="submit"
                        name="aisle_id"
                        value=(row.id.as_str())
                        aria-pressed=(row.current.to_string())
                    >
                        <span class="min-w-0 wrap-break-word">(row.name)</span>
                        if row.current {
                            <span class="shrink-0 text-tomato-strong" aria-hidden="true">"✓"</span>
                        }
                    </button>
                }
                if placed {
                    <button
                        class="btn btn-quiet justify-start"
                        type="submit"
                        name="aisle_id"
                        value=""
                        data-aisle=""
                    >
                        (t!(place_no_aisle))
                    </button>
                }
            </form>
            <p class="mt-8 flex flex-wrap items-center gap-3">
                <a class="btn btn-quiet" href=(href!(show))>(t!(recipe_cancel))</a>
                <a class="btn btn-quiet" href=(href!(aisles::show)) data-action="aisles">
                    (t!(groceries_aisles))
                </a>
            </p>
        </main>
    })
}
