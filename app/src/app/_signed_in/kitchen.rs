//! `/kitchen`: the meals who reads the page plans to cook, in the order they
//! were planned. The list is generated at `/kitchen/generate`, drawn by the
//! api as the settings say, or filled by hand: a meal is added at
//! `/kitchen/add` and replaced at `/kitchen/{entry_id}/replace` ([`_pick`]), put
//! on it from the page of its recipe or of its dish ([`onto`]), and taken
//! off from here.
//!
//! Generating replaces what the list holds, so it is asked on a page of its
//! own, which says what is replaced and takes how many meals and for how
//! many people, for this once: no list is replaced by one tap.
//!
//! A meal is cooked from here, for as many as the list says
//! ([`recipes::_cook`]; a dish asks which of its recipes first).
//!
//! A meal is a recipe or a dish, cooked for so many people. The list names
//! it and keeps nothing of it: each is shown as it now stands, and one
//! that was deleted is no longer on the list.

pub mod _pick;

use std::collections::HashMap;

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use timada_core::Rendition;
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    l10n::Translation,
    metadata::Metadata,
    router::{content::Form, error::see_other, href, page, path_param, query_params},
    view::{View, component, view},
};

use super::dishes::{self, dish_id};
use super::recipes::_form::Number;
use super::recipes::{self, recipe_id};
use super::{
    Failure, account, asking, backdrop, failed, fresh, photo, read, seed, settings, tutorial,
};
use crate::api::CommandError;
use crate::app::{api, db, events, language, t};
use crate::list::Entry;

path_param!(pub entry_id);

/// What tells a meal that is being cooked from the others: it reads what
/// the cooking screen keeps in the browser.
pub const SCRIPT: Asset = asset!("./kitchen.js");

/// What the address of the list says of what was just done to it.
const GENERATED: &str = "generated";
pub(crate) const ADDED: &str = "added";
pub(crate) const REPLACED: &str = "replaced";
const REMOVED: &str = "removed";

#[query_params]
struct Query {
    /// What was just done to the list.
    done: Option<String>,
}

/// The list of who reads the page, as the commands they handed the api
/// left it.
pub(crate) async fn entries(cx: &Cx) -> Result<Vec<Entry>> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::list::of(events(cx), db, owner_id),
        crate::list::row_of(db, owner_id),
    )
    .await
}

/// Sends the browser back to the list, which shows what the api did, once
/// the api did what was asked, saying `done`, and noted `step` of the
/// tutorial when what was asked does one; or says what the api refused.
pub(crate) async fn changed(
    cx: &Cx,
    done: &str,
    step: Option<Step>,
    asked: Result<(), CommandError>,
) -> Result<Failure> {
    match asked {
        Ok(()) => {
            if let Some(step) = step {
                tutorial::noted(cx, step).await;
            }
            let then = href!(show).query([("done", done)]).resolve(cx);
            Err(see_other(then).into())
        }
        Err(err) => Failure::of(cx, err),
    }
}

/// A recipe or a dish, as a meal is shown.
pub(crate) struct Meal {
    pub(crate) title: String,
    /// What a dish is made of: the titles of its recipes, when it has
    /// some.
    pub(crate) made_of: Option<String>,
    pub(crate) picture: Option<String>,
    /// Where it is read.
    pub(crate) address: String,
    /// The recipes it is cooked from: itself, or those of the dish.
    pub(crate) recipe_ids: Vec<String>,
}

/// The recipes and the dishes of who reads the page among `recipe_ids` and
/// `dish_ids`, as meals, by id: one that was deleted is not among them.
pub(crate) async fn meals(
    cx: &Cx,
    mut recipe_ids: Vec<String>,
    dish_ids: &[String],
) -> Result<(HashMap<String, Meal>, HashMap<String, Meal>)> {
    let found = read(crate::dishes::listed_own(db(cx), &account(cx).id, dish_ids).await)?;
    // The recipes of the dishes with the others, read at once.
    let alone = recipe_ids.clone();
    recipe_ids.extend(
        found
            .iter()
            .flat_map(|dish| dish.recipe_ids.0.iter().cloned()),
    );
    recipe_ids.sort_unstable();
    recipe_ids.dedup();
    let named = dishes::named(cx, &recipe_ids).await?;
    let picture = |file_id: &str| api(cx).picture(file_id, Rendition::Listing);
    let dishes = found
        .into_iter()
        .map(|dish| {
            let parts: Vec<_> = dish
                .recipe_ids
                .0
                .iter()
                .filter_map(|id| named.get(id))
                .collect();
            let meal = Meal {
                made_of: Some(
                    parts
                        .iter()
                        .map(|recipe| recipe.title.as_str())
                        .collect::<Vec<_>>()
                        .join(" · "),
                )
                .filter(|made_of| !made_of.is_empty()),
                picture: parts
                    .iter()
                    .find_map(|recipe| recipe.file_id.as_deref())
                    .map(picture),
                address: href!(dishes::show, dish_id: dish.id.as_str())
                    .resolve(cx)
                    .to_string(),
                recipe_ids: parts.iter().map(|recipe| recipe.id.clone()).collect(),
                title: dish.name,
            };
            (dish.id, meal)
        })
        .collect();
    let recipes = alone
        .iter()
        .filter_map(|id| named.get(id))
        .map(|recipe| {
            let meal = Meal {
                title: recipe.title.clone(),
                made_of: None,
                picture: recipe.file_id.as_deref().map(picture),
                address: href!(recipes::show, recipe_id: recipe.id.as_str())
                    .resolve(cx)
                    .to_string(),
                recipe_ids: vec![recipe.id.clone()],
            };
            (recipe.id.clone(), meal)
        })
        .collect();
    Ok((recipes, dishes))
}

/// The meal `entry` names among `recipes` and `dishes`, when it is still
/// there.
pub(crate) fn meal_of<'a>(
    entry: &Entry,
    recipes: &'a HashMap<String, Meal>,
    dishes: &'a HashMap<String, Meal>,
) -> Option<&'a Meal> {
    match (&entry.recipe_id, &entry.dish_id) {
        (Some(id), _) => recipes.get(id),
        (None, Some(id)) => dishes.get(id),
        (None, None) => None,
    }
}

/// A meal as the api takes it: the body of `POST /v1/list/entries` and of
/// `PUT /v1/list/entries/{id}`. A number the api cannot read as one is
/// sent as it was typed, for the api to refuse.
#[derive(Serialize)]
pub(crate) struct EntryBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) recipe_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) plat_id: Option<&'a str>,
    /// Left out when nothing was typed: as many as the settings say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) servings: Option<Number<'a>>,
}

/// What the address of the page of a recipe or of a dish says once it was
/// put on the list.
pub(crate) const LISTED: &str = "listed";

/// What the form that puts a recipe or a dish on the list posts, from the
/// page of the one or of the other.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Planned {
    /// How many people the meal is cooked for.
    pub(crate) servings: String,
}

/// Puts the meal `body` says on the list, after the others, from the page
/// of its recipe or of its dish. Once the api did it, the browser is sent
/// to `back`, that page, which says so; what the api refused is answered,
/// for the page to say.
pub(crate) async fn planned(cx: &Cx, body: &EntryBody<'_>, back: &str) -> Result<Failure> {
    let language = language(cx);
    let added = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["list", "entries"],
            Some(body),
        )
        .await;
    match added {
        Ok(()) => {
            // The fourth step of the tutorial.
            tutorial::noted(cx, Step::List).await;
            Err(see_other(back).into())
        }
        Err(err) => Failure::of(cx, err),
    }
}

/// The form that puts a recipe or a dish on the list, on the page of the
/// one or of the other: it posts to `action`, for as many as the settings
/// say until another number is typed (`again`, what was typed when the api
/// refused it, and why).
#[component]
pub(crate) async fn onto(
    cx: &Cx,
    action: String,
    again: Option<(Planned, Failure)>,
) -> Result<impl View> {
    let (servings, failure) = match again {
        Some((typed, failure)) => (typed.servings, Some(failure)),
        None => (settings::standing(cx).servings.to_string(), None),
    };
    let refused = |field: &str| failure.as_ref().and_then(|failure| failure.field(field));
    let servings_refused = refused("servings");
    // What the api says of the meal itself: it was deleted meanwhile.
    let meal_refused = refused("recipe_id").or_else(|| refused("plat_id"));

    Ok(view! {
        <form class="grid gap-3" method="post" action=(action) data-action="list">
            failed(failure: failure)
            if let Some(message) = meal_refused {
                <p class="field-error" data-field="meal">(message)</p>
            }
            <div class="flex flex-wrap items-end gap-3">
                <div class="w-40">
                    <label class="label" for="list-servings">(t!(settings_servings))</label>
                    <input
                        id="list-servings"
                        class="input"
                        type="number"
                        name="servings"
                        value=(servings)
                        min="1"
                        inputmode="numeric"
                        aria-invalid=(servings_refused.is_some().then_some("true"))
                    >
                </div>
                <button class="btn btn-quiet" type="submit">(t!(list_put_on))</button>
            </div>
            if let Some(message) = servings_refused {
                <p class="field-error" data-field="servings">(message)</p>
            }
        </form>
    })
}

/// What says, on the page of a recipe or of a dish, that it was just put
/// on the list, with the way there.
#[component]
pub(crate) async fn listed(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <p class="notice notice-done" role="status" data-done=(LISTED)>
            (t!(list_added))
            " "
            <a class="link" href=(href!(show))>(t!(list_see))</a>
        </p>
    })
}

#[page(with(Metadata::new().title(t!(list_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { content(failure: None) })
}

/// What the form that generates the list posts: how many meals and for how
/// many people, for this once. Left blank, as the settings say.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Drawn {
    meals: String,
    servings: String,
}

/// What the api takes of it: the body of `POST /v1/list/generate`.
#[derive(Serialize)]
struct GenerateBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    meals: Option<Number<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    servings: Option<Number<'a>>,
}

/// Where the list is generated: the page says what is replaced, and asks
/// how many meals and for how many people, as the settings say until
/// another number is typed.
#[page("./generate", with(Metadata::new().title(t!(list_generate_meta_title))))]
pub async fn generate(cx: &Cx) -> Result<impl View> {
    let settings = settings::standing(cx);
    let typed = Drawn {
        meals: settings.meals.to_string(),
        servings: settings.servings.to_string(),
    };

    Ok(view! { drawing(typed: typed, failure: None) })
}

/// Generates the list: drawn by the api as the settings say, but for the
/// numbers typed, in place of what it held.
#[page(POST "./generate", with(Metadata::new().title(t!(list_generate_meta_title))))]
async fn submit_generate(cx: &Cx, Form(typed): Form<Drawn>) -> Result<impl View> {
    let language = language(cx);
    let body = GenerateBody {
        meals: Number::whole(&typed.meals),
        servings: Number::whole(&typed.servings),
    };
    let generated = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["list", "generate"],
            Some(&body),
        )
        .await;
    // The fourth step of the tutorial.
    let failure = changed(cx, GENERATED, Some(Step::List), generated).await?;

    Ok(view! { drawing(typed: typed, failure: Some(failure)) })
}

/// The page the list is generated from, as it was left when it comes back.
#[component]
async fn drawing(cx: &Cx, typed: Drawn, failure: Option<Failure>) -> Result<impl View> {
    // What generating replaces: nothing to warn of on an empty list.
    let held = entries(cx).await?.len();
    let refused = |field: &str| failure.as_ref().and_then(|failure| failure.field(field));
    let meals_refused = refused("meals");
    let servings_refused = refused("servings");

    Ok(view! {
        <main class="page">
            <p class="text-sm"><a class="link" href=(href!(show))>(t!(list_title))</a></p>
            <h1 class="h1">(t!(list_generate))</h1>
            <p class="lead mt-4 max-w-2xl">(t!(list_generate_hint))</p>
            <form
                class="mt-8 grid max-w-2xl gap-5"
                method="post"
                action=(href!(submit_generate))
                data-action="generate"
            >
                failed(failure: failure)
                <div class="grid gap-5 sm:grid-cols-2">
                    <div>
                        <label class="label" for="generate-meals">(t!(settings_meals))</label>
                        <input
                            id="generate-meals"
                            class="input"
                            type="number"
                            name="meals"
                            value=(typed.meals)
                            min="1"
                            max="31"
                            inputmode="numeric"
                            aria-invalid=(meals_refused.is_some().then_some("true"))
                        >
                        if let Some(message) = meals_refused {
                            <p class="field-error" data-field="meals">(message)</p>
                        }
                    </div>
                    <div>
                        <label class="label" for="generate-servings">(t!(settings_servings))</label>
                        <input
                            id="generate-servings"
                            class="input"
                            type="number"
                            name="servings"
                            value=(typed.servings)
                            min="1"
                            inputmode="numeric"
                            aria-invalid=(servings_refused.is_some().then_some("true"))
                        >
                        if let Some(message) = servings_refused {
                            <p class="field-error" data-field="servings">(message)</p>
                        }
                    </div>
                </div>
                <p class="small">(t!(list_generate_once))</p>
                if held > 0 {
                    <p class="notice notice-warning" role="note" data-replaces=(held)>
                        (t!(list_generate_replaces, count: held))
                    </p>
                }
                <p class="flex flex-wrap gap-3">
                    <button class="btn" type="submit">
                        if held > 0 {
                            (t!(list_generate_confirm))
                        } else {
                            (t!(list_generate))
                        }
                    </button>
                    <a class="btn btn-quiet" href=(href!(show))>(t!(recipe_cancel))</a>
                </p>
            </form>
        </main>
    })
}

/// Takes a meal off the list. Its recipe or its dish stays.
#[page(POST "./{entry_id}/remove", with(Metadata::new().title(t!(list_meta_title))))]
async fn remove(cx: &Cx) -> Result<impl View> {
    let language = language(cx);
    let removed = api(cx)
        .command(
            asking(cx, &language),
            Method::DELETE,
            &["list", "entries", entry_id(cx)],
            None::<&()>,
        )
        .await;
    let failure = changed(cx, REMOVED, None, removed).await?;

    Ok(view! { content(failure: Some(failure)) })
}

/// A meal of the list, as it is shown.
struct Card {
    id: String,
    /// What it is: `recipe` or `dish`.
    kind: &'static str,
    title: String,
    made_of: Option<String>,
    picture: Option<String>,
    address: String,
    servings: u32,
    /// Where it is cooked, for as many as the list says.
    cook: String,
    /// The recipes it is cooked from, each with where it is cooked: the
    /// script shows the way back to one that is being cooked.
    cooked: Vec<(String, String)>,
    replace: String,
    remove: String,
}

/// The list, and what `failure` says of the command that was just refused.
#[component]
async fn content(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let entries = entries(cx).await?;
    let ids = |pick: fn(&Entry) -> &Option<String>| -> Vec<String> {
        entries
            .iter()
            .filter_map(|entry| pick(entry).clone())
            .collect()
    };
    let (recipes, dishes) = meals(
        cx,
        ids(|entry| &entry.recipe_id),
        &ids(|entry| &entry.dish_id),
    )
    .await?;
    let cards: Vec<Card> = entries
        .iter()
        .filter_map(|entry| {
            let meal = meal_of(entry, &recipes, &dishes)?;
            let servings = entry.servings.to_string();
            let cook = match (&entry.recipe_id, &entry.dish_id) {
                (Some(id), _) => href!(recipes::_cook::cook, recipe_id: id.as_str())
                    .query([("servings", servings.as_str())])
                    .resolve(cx)
                    .to_string(),
                (None, Some(id)) => href!(dishes::cook, dish_id: id.as_str())
                    .query([("servings", servings.as_str())])
                    .resolve(cx)
                    .to_string(),
                (None, None) => return None,
            };
            Some(Card {
                cook,
                cooked: meal
                    .recipe_ids
                    .iter()
                    .map(|id| {
                        let address = href!(recipes::_cook::cook, recipe_id: id.as_str())
                            .query([("servings", servings.as_str())])
                            .resolve(cx)
                            .to_string();
                        (id.clone(), address)
                    })
                    .collect(),
                kind: if entry.dish_id.is_some() {
                    "dish"
                } else {
                    "recipe"
                },
                title: meal.title.clone(),
                made_of: meal.made_of.clone(),
                picture: meal.picture.clone(),
                address: meal.address.clone(),
                servings: entry.servings,
                replace: href!(_pick::replace, entry_id: entry.id.as_str())
                    .resolve(cx)
                    .to_string(),
                remove: href!(remove, entry_id: entry.id.as_str())
                    .resolve(cx)
                    .to_string(),
                id: entry.id.clone(),
            })
        })
        .collect();
    let done = query_params::<Query>(cx)
        .ok()
        .and_then(|query| query.done.clone())
        // What a command that was just refused says replaces it.
        .filter(|_| failure.is_none());
    let done: Option<(String, Translation<'static>)> = done.and_then(|done| {
        let said = match done.as_str() {
            GENERATED => t!(list_generated),
            ADDED => t!(list_added),
            REPLACED => t!(list_replaced),
            REMOVED => t!(list_removed),
            _ => return None,
        };
        Some((done, said))
    });
    let count = cards.len();

    Ok(view! {
        <main class="page page-wide">
            backdrop(colour: "blob-lilac")
            <div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
                <div>
                    <h1 class="h1">
                        (t!(list_heading_lead))
                        " "
                        <span class="title-em">(t!(list_heading_em))</span>
                    </h1>
                    if count > 0 {
                        <p class="mt-2 text-ink-muted">(t!(list_meals, count: count))</p>
                    }
                </div>
                <div class="flex w-full gap-3 sm:w-auto">
                    <a class="btn flex-1 px-4 sm:flex-none sm:px-6" href=(href!(_pick::add)) data-action="add">
                        (t!(list_add))
                    </a>
                    <a class="btn btn-quiet flex-1 px-4 sm:flex-none sm:px-6" href=(href!(generate)) data-action="generate">
                        (t!(list_generate))
                    </a>
                </div>
            </div>
            if let Some((done, said)) = done {
                <p
                    class="notice notice-done mt-6"
                    role="status"
                    data-done=(done)
                >
                    (said)
                </p>
            }
            <div class="mt-6 empty:hidden">failed(failure: failure)</div>
            if count == 0 {
                <div class="state mt-8" data-empty="">
                    <span class="blob blob-sun -top-8 -right-8 size-32" aria-hidden="true"></span>
                    <h2 class="state-title">(t!(list_none_title))</h2>
                    <p class="state-text">(t!(list_none))</p>
                    <p class="small max-w-md">(t!(list_generate_hint))</p>
                </div>
            }
            // A card with its picture on top where there is room for
            // several in a row; on a phone, a row with a small picture.
            <ol
                class="mt-8 grid gap-4 empty:hidden sm:grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] sm:gap-6"
                data-entries=(count)
            >
                for card in cards {
                    <li
                        class="card grid grid-cols-[4.5rem_minmax(0,1fr)] gap-3 p-3 data-cooking:order-first sm:flex sm:flex-col sm:gap-0 sm:overflow-hidden sm:p-0"
                        data-entry=(card.id.as_str())
                        data-kind=(card.kind)
                    >
                        <a
                            class="relative block size-18 overflow-hidden rounded-sm sm:aspect-4/3 sm:size-auto sm:rounded-none"
                            href=(card.address.as_str())
                            tabindex="-1"
                            aria-hidden="true"
                        >
                            photo(picture: card.picture, seed: seed(card.id.as_str()))
                        </a>
                        <div class="contents sm:flex sm:flex-1 sm:flex-col sm:gap-3 sm:p-4">
                            <div class="min-w-0 self-center sm:self-auto">
                                // Shown by the script, on a meal that is
                                // being cooked.
                                <p class="chip chip-sun mb-1" data-kitchen-cooking="" hidden="">
                                    (t!(list_cooking))
                                </p>
                                <h2 class="font-serif text-xl font-normal wrap-break-word">
                                    <a class="hover:text-tomato-strong" href=(card.address.as_str())>
                                        (card.title.as_str())
                                    </a>
                                </h2>
                                if let Some(made_of) = card.made_of {
                                    <p class="small line-clamp-2">(made_of)</p>
                                }
                                <p class="small" data-servings=(card.servings)>
                                    (t!(recipe_serves, count: card.servings))
                                </p>
                            </div>
                            <div class="col-span-2 flex flex-wrap items-center gap-2 sm:mt-auto sm:flex-col sm:items-stretch sm:gap-3">
                                // The timer that ends next, in the sun
                                // while it runs and in the ink once over,
                                // and the way back to the step: both the
                                // script's, which reads what the cooking
                                // screen keeps in this browser.
                                <p
                                    class="inline-flex min-h-11 items-center gap-2 self-start rounded-full bg-sun px-5 text-on-sun data-[state=over]:bg-ink data-[state=over]:text-ground"
                                    role="timer"
                                    data-kitchen-timer=""
                                    hidden=""
                                >
                                    <span class="text-2xl font-bold tabular-nums" data-kitchen-left=""></span>
                                    <span class="text-sm font-semibold" data-kitchen-over="" hidden="">
                                        (t!(cook_timer_over))
                                    </span>
                                </p>
                                for (recipe, address) in card.cooked {
                                    <a
                                        class="link inline-flex min-h-11 items-center self-start text-sm"
                                        href=(address)
                                        data-kitchen-cooked=(recipe)
                                        data-label=(t!(list_back_to_step, number: "{n}"))
                                        hidden=""
                                    ></a>
                                }
                                <a
                                    class="btn btn-sun btn-sm min-h-11 px-6"
                                    href=(card.cook)
                                    aria-label=(t!(list_cook_of, title: card.title.as_str()))
                                    data-action="cook"
                                >
                                    (t!(recipe_cook_it))
                                </a>
                                <div class="flex flex-1 items-center justify-between gap-2">
                                    <a
                                        class="btn btn-quiet btn-sm min-h-11"
                                        href=(card.replace)
                                        aria-label=(t!(list_replace_of, title: card.title.as_str()))
                                    >
                                        (t!(list_replace))
                                    </a>
                                    <form method="post" action=(card.remove)>
                                        <button
                                            class="min-h-11 cursor-pointer px-2 text-sm font-semibold text-danger hover:underline"
                                            type="submit"
                                            aria-label=(t!(list_remove_of, title: card.title.as_str()))
                                        >
                                            (t!(list_remove))
                                        </button>
                                    </form>
                                </div>
                            </div>
                        </div>
                    </li>
                }
            </ol>
        </main>
        <script src=(SCRIPT) defer=""></script>
    })
}
