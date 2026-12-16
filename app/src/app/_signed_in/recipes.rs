//! The recipes of who reads the page, listed and searched by title or by
//! ingredient on the screen of the dishes ([`listing`]; `/recipes` leads
//! there), and `/recipes/{recipe_id}`: one of them, all it says, the
//! dishes it is part of, and the buttons that put it on the list, that
//! make a dish of it and that delete it. A recipe is
//! written at `/recipes/new`
//! ([`new`]), imported from a page of the web at `/recipes/import`
//! ([`import`]), rewritten at `/recipes/{recipe_id}/edit` ([`_form`]) and
//! cooked at `/recipes/{recipe_id}/cook` ([`_cook`]).
//! Once it is there, nothing tells one that was imported from one that was
//! written.
//!
//! Someone else's recipe is one that does not exist.

pub mod _cook;
pub mod _form;
pub mod import;
pub mod new;

use imkitchen_aggregates::recipe::uses::uses;
use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use timada_core::Rendition;
use timada_core::page::Cursor;
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{not_found, see_other},
        href, page, path_param, query_params,
    },
    view::{View, component, view},
};

use super::dishes::{self, Composed, dish_id};
use super::kitchen::{EntryBody, LISTED, Planned, listed, onto, planned};
use super::{Failure, account, asking, failed, fresh, photo, read, seed, tutorial};
use crate::app::{api, db, events, language, t};
use crate::recipes::{Ingredient, Instruction, Recipe, RecipeRow};

path_param!(pub recipe_id);

/// How many recipes a page of the list shows.
const PAGE: usize = 24;

/// What the address of the list says of a recipe that was just deleted.
const DELETED: &str = "deleted";

/// What the address of a recipe says once it was made part of a dish.
const IN_DISH: &str = "dish";

#[query_params]
struct Query {
    q: Option<String>,
    /// Where the page before stopped.
    after: Option<String>,
    /// What was just done to a recipe.
    done: Option<String>,
    /// The recipe that was just deleted, which the table may hold a moment
    /// longer: the list leaves it out.
    gone: Option<String>,
    /// The dish the recipe was just made part of, which the table may not
    /// say yet.
    dish: Option<String>,
}

/// What the api answers a recipe written or imported with: the id it is
/// under.
#[derive(Debug, Deserialize)]
pub(crate) struct Written {
    pub(crate) id: String,
}

/// The recipe `id` of who reads the page, as the commands they handed the
/// api left it.
pub(crate) async fn own(cx: &Cx, id: &str) -> Result<Option<Recipe>> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::recipes::get_own(events(cx), db, owner_id, id),
        crate::recipes::row_own(db, owner_id, id),
    )
    .await
}

/// What a recipe takes of one thing, as a page writes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Taken {
    /// How much of it: "200 g", "2"; `None` when the recipe does not say
    /// ("salt").
    pub(crate) amount: Option<String>,
    pub(crate) name: String,
    /// What is said of it beside its name ("finely chopped"), when
    /// something is.
    pub(crate) note: Option<String>,
}

impl Taken {
    /// As a recipe writes it on one line: "200 g flour", "2 eggs", "salt".
    pub(crate) fn line(&self) -> String {
        match &self.amount {
            Some(amount) => format!("{amount} {}", self.name),
            None => self.name.clone(),
        }
    }
}

/// `quantity`, written for `written` people, for `cooked`: to two decimals.
fn scaled(quantity: f64, written: i64, cooked: i64) -> f64 {
    if written <= 0 || written == cooked {
        return quantity;
    }
    (quantity * cooked as f64 / written as f64 * 100.0).round() / 100.0
}

/// What a recipe written for `written` people takes when it is cooked for
/// `cooked`, in the order it lists it.
pub(crate) fn taken(ingredients: &[Ingredient], written: i64, cooked: i64) -> Vec<Taken> {
    ingredients
        .iter()
        .map(|ingredient| {
            let amount: Vec<String> = [
                ingredient
                    .quantity
                    .map(|quantity| scaled(quantity, written, cooked).to_string()),
                ingredient.unit.clone(),
            ]
            .into_iter()
            .flatten()
            .collect();
            Taken {
                amount: Some(amount.join(" ")).filter(|amount| !amount.is_empty()),
                name: ingredient.name.clone(),
                note: ingredient.note.clone(),
            }
        })
        .collect()
}

/// For each step, what it uses of `taken`: the ingredients it names, so a
/// page shows how much of each next to the step, as the api tells the
/// mobile app (`imkitchen_aggregates::recipe::uses`).
pub(crate) fn used(
    ingredients: &[Ingredient],
    steps: &[Instruction],
    taken: &[Taken],
) -> Vec<Vec<Taken>> {
    let names: Vec<&str> = ingredients.iter().map(|one| one.name.as_str()).collect();
    let texts: Vec<&str> = steps.iter().map(|one| one.text.as_str()).collect();
    uses(&names, &texts)
        .into_iter()
        .map(|places| {
            places
                .into_iter()
                .filter_map(|place| taken.get(place).cloned())
                .collect()
        })
        .collect()
}

/// A recipe as a list shows it.
pub(crate) struct Card {
    id: String,
    address: String,
    title: String,
    picture: Option<String>,
    /// From the first thing done to the table: 0 when the recipe says no
    /// time.
    minutes: i64,
    servings: i64,
}

impl Card {
    pub(crate) fn of(cx: &Cx, recipe: RecipeRow) -> Self {
        Self {
            address: href!(show, recipe_id: recipe.id.as_str())
                .resolve(cx)
                .to_string(),
            picture: recipe
                .file_id
                .as_deref()
                .map(|file_id| api(cx).picture(file_id, Rendition::Listing)),
            id: recipe.id,
            title: recipe.title,
            minutes: recipe.prep_minutes + recipe.cook_minutes,
            servings: recipe.servings,
        }
    }
}

/// Recipes as a list shows them: the picture of each, large, over its
/// title, one beside the other as the page gets wider.
#[component]
pub(crate) async fn cards(cx: &Cx, cards: Vec<Card>) -> Result<impl View> {
    Ok(view! {
        <ul
            class="grid grid-cols-2 gap-4 sm:grid-cols-[repeat(auto-fill,minmax(14.5rem,1fr))] sm:gap-6"
            data-recipes-shown=(cards.len())
        >
            for card in cards {
                <li data-recipe=(card.id.as_str())>
                    <a class="group card flex h-full flex-col overflow-hidden" href=(card.address)>
                        // A recipe without a picture keeps its place in
                        // the row.
                        <div class="relative aspect-4/3 overflow-hidden">
                            photo(picture: card.picture, seed: seed(card.id.as_str()))
                        </div>
                        <div class="px-4 pt-3 pb-4">
                            <h2 class="font-serif text-xl font-normal wrap-break-word group-hover:text-tomato-strong">
                                (card.title)
                            </h2>
                            <p
                                class="small"
                                data-minutes=(card.minutes)
                                data-servings=(card.servings)
                            >
                                if card.minutes > 0 {
                                    (t!(recipe_minutes, minutes: card.minutes))
                                    " · "
                                }
                                (t!(recipe_serves, count: card.servings))
                            </p>
                        </div>
                    </a>
                </li>
            }
        </ul>
    })
}

/// Where every recipe is listed: the screen of the dishes, showing the
/// recipes ([`dishes::list`]).
pub(crate) fn all(cx: &Cx) -> String {
    href!(dishes::list)
        .query([("show", dishes::RECIPES)])
        .resolve(cx)
        .to_string()
}

/// `/recipes`, where the recipes had a screen of their own: the browser is
/// sent to where they are listed now, searched the same.
#[page]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let q = query_params::<Query>(cx)
        .ok()
        .and_then(|query| query.q.as_deref())
        .unwrap_or_default();
    let then = href!(dishes::list)
        .query([("show", dishes::RECIPES)])
        .query([("q", q)])
        .resolve(cx);
    Err::<(), _>(see_other(then).into())
}

/// Every recipe of who reads the page, a page at a time, searched by title
/// or by ingredient: what the screen of the dishes shows when it is asked
/// for the recipes, under its own heading.
#[component]
pub(crate) async fn listing(cx: &Cx) -> Result<impl View> {
    let query = query_params::<Query>(cx).ok();
    let q = query
        .and_then(|query| query.q.as_deref())
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let after = query
        .and_then(|query| query.after.as_deref())
        .and_then(Cursor::parse);
    let deleted = query.is_some_and(|query| query.done.as_deref() == Some(DELETED));
    let gone = query.and_then(|query| query.gone.as_deref());
    // One more than shown: whether there is a page beyond.
    let mut recipes = read(
        crate::recipes::list_of(db(cx), &account(cx).id, q, after.as_ref(), PAGE as i64 + 1).await,
    )?;
    recipes.retain(|recipe| Some(recipe.id.as_str()) != gone);
    let more = recipes.len() > PAGE;
    recipes.truncate(PAGE);
    let all = all(cx);
    let shown = || href!(dishes::list).query([("show", dishes::RECIPES)]);
    let next = recipes.last().filter(|_| more).map(|last| {
        shown()
            .query([("q", q.unwrap_or_default())])
            .query([("after", last.cursor().param())])
            .resolve(cx)
            .to_string()
    });
    let shown: Vec<Card> = recipes
        .into_iter()
        .map(|recipe| Card::of(cx, recipe))
        .collect();
    let none = shown.is_empty();
    // The first page of everything: the list as it opens.
    let whole = q.is_none() && after.is_none();
    let searched = q.unwrap_or_default().to_owned();

    Ok(view! {
        if deleted {
            <p
                class="notice notice-done mt-6"
                role="status"
                data-done=(DELETED)
            >
                (t!(recipe_deleted))
            </p>
        }
        // Nothing to search in a kitchen that holds no recipe yet.
        if !(none && whole) {
            <form class="mt-6 flex max-w-xl gap-3" method="get" action=(href!(dishes::list)) role="search">
                <input type="hidden" name="show" value=(dishes::RECIPES)>
                <label class="sr-only" for="recipes-q">(t!(recipes_search_label))</label>
                <input
                    id="recipes-q"
                    class="input"
                    type="search"
                    name="q"
                    value=(searched.as_str())
                    placeholder=(t!(recipes_search_label))
                >
                <button class="btn btn-quiet" type="submit">(t!(recipes_search))</button>
            </form>
        }
        if none && whole {
            <div class="state mt-8" data-empty="">
                <h2 class="state-title">(t!(recipes_none_title))</h2>
                <p class="state-text">(t!(recipes_none))</p>
                <p class="mt-2 flex flex-wrap gap-3">
                    <a class="btn" href=(href!(new::blank))>(t!(recipes_new))</a>
                    <a class="btn btn-quiet" href=(href!(import::ask))>(t!(recipes_import))</a>
                </p>
            </div>
        } else if none {
            <div class="state mt-8" data-empty="">
                <h2 class="state-title">(t!(recipes_none_found))</h2>
                <p class="state-text">(t!(recipes_none_found_text, q: searched.as_str()))</p>
                <p class="mt-2">
                    <a class="btn btn-quiet" href=(all)>(t!(recipes_all))</a>
                </p>
            </div>
        } else {
            <div class="mt-8">cards(cards: shown)</div>
        }
        if let Some(next) = next {
            <p class="mt-8 text-center">
                <a class="btn btn-quiet" href=(next) rel="next" data-more="">(t!(recipes_more))</a>
            </p>
        }
    })
}

#[page("./{recipe_id}", with(Metadata::new().title(t!(recipes_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { page_of(again: None, refused: None) })
}

/// What making a dish of a recipe hands the api: the body of
/// `POST /v1/plats`.
#[derive(Serialize)]
struct DishBody<'a> {
    name: &'a str,
    recipe_ids: [&'a str; 1],
}

/// What adding a recipe to a dish hands the api: the body of
/// `POST /v1/plats/{id}/recipes`.
#[derive(Serialize)]
struct AddedBody<'a> {
    recipe_id: &'a str,
}

/// What the form that adds the recipe to a dish posts.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Added {
    dish_id: String,
}

/// What the button that makes a dish of the recipe posts.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Made {
    /// Where it was tapped, when not on the page of the recipe: the screen
    /// of the dishes ([`dishes::LISTED`]), which the browser goes back to.
    from: String,
}

/// Where the browser is sent once the recipe `id` is part of the dish
/// `dish`: back to the recipe, which says so.
fn in_dish(cx: &Cx, id: &str, dish: &str) -> String {
    href!(show, recipe_id: id)
        .query([("done", IN_DISH)])
        .query([("dish", dish)])
        .resolve(cx)
        .to_string()
}

/// Makes a dish of the recipe: one it is alone in, named after it. The
/// browser is sent back to where the button was, the recipe or the screen
/// of the dishes, which names the dish.
#[page(POST "./{recipe_id}/dish", with(Metadata::new().title(t!(recipes_meta_title))))]
pub(crate) async fn make_dish(cx: &Cx, Form(made): Form<Made>) -> Result<impl View> {
    let id = recipe_id(cx);
    let Some(recipe) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let language = language(cx);
    let body = DishBody {
        name: &recipe.title,
        recipe_ids: [id],
    };
    let composed = api(cx)
        .create::<_, Composed>(asking(cx, &language), &["plats"], &body)
        .await;
    let failure = match composed {
        Ok(composed) => {
            // The second step of the tutorial.
            tutorial::noted(cx, Step::Plat).await;
            let then = match made.from == dishes::LISTED {
                true => dishes::made(cx, id, &composed.id),
                false => in_dish(cx, id, &composed.id),
            };
            return Err(see_other(then).into());
        }
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! { page_of(again: None, refused: Some(failure)) })
}

/// Adds the recipe to the dish that was picked, served last, and sends the
/// browser back to the recipe, which names the dish.
#[page(POST "./{recipe_id}/dishes", with(Metadata::new().title(t!(recipes_meta_title))))]
async fn add_to_dish(cx: &Cx, Form(added): Form<Added>) -> Result<impl View> {
    let id = recipe_id(cx);
    let language = language(cx);
    let body = AddedBody { recipe_id: id };
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["plats", &added.dish_id, "recipes"],
            Some(&body),
        )
        .await;
    let failure = match done {
        Ok(()) => return Err(see_other(in_dish(cx, id, &added.dish_id)).into()),
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! { page_of(again: None, refused: Some(failure)) })
}

/// The dishes the recipe `id` is part of, the oldest first, and those it
/// could join, by name: each its id and its name. Read from the table, a
/// moment behind, but for the dish it was just made part of (`just`),
/// which is read as the command left it.
async fn dishes_of(
    cx: &Cx,
    id: &str,
    just: Option<&str>,
) -> Result<(Vec<(String, String)>, Vec<(String, String)>)> {
    let mut all = read(crate::dishes::all_of(db(cx), &account(cx).id).await)?;
    if let Some(just) = just
        && let Some(dish) = dishes::own(cx, just).await?
    {
        all.retain(|known| known.id != dish.id);
        all.push(dish);
    }
    let (holding, mut others): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|dish| dish.recipe_ids.0.iter().any(|held| held == id));
    others.sort_by_cached_key(|dish| dish.name.to_lowercase());
    let named = |dishes: Vec<crate::dishes::Dish>| {
        dishes
            .into_iter()
            .map(|dish| (dish.id, dish.name))
            .collect()
    };
    Ok((named(holding), named(others)))
}

/// Puts the recipe on the list, for as many as were typed, and sends the
/// browser back to the recipe, which says so.
#[page(POST "./{recipe_id}/list", with(Metadata::new().title(t!(recipes_meta_title))))]
async fn put_on_list(cx: &Cx, Form(typed): Form<Planned>) -> Result<impl View> {
    let id = recipe_id(cx);
    let body = EntryBody {
        recipe_id: Some(id),
        plat_id: None,
        servings: _form::Number::whole(&typed.servings),
    };
    let back = href!(show, recipe_id: id)
        .query([("done", LISTED)])
        .resolve(cx)
        .to_string();
    let failure = planned(cx, &body, &back).await?;

    Ok(view! { page_of(again: Some((typed, failure)), refused: None) })
}

/// The page of the recipe; `again`, what the form that puts it on the
/// list posted when the api refused it, and why; `refused`, why the api
/// did not make it part of a dish.
#[component]
async fn page_of(
    cx: &Cx,
    again: Option<(Planned, Failure)>,
    refused: Option<Failure>,
) -> Result<impl View> {
    let id = recipe_id(cx);
    let query = query_params::<Query>(cx).ok();
    // Just done: what a form that was just refused says replaces it.
    let done = query
        .and_then(|query| query.done.as_deref())
        .filter(|_| again.is_none() && refused.is_none());
    let on_list = done == Some(LISTED);
    let Some(recipe) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let just = query.and_then(|query| query.dish.as_deref());
    let (holding, others) = dishes_of(cx, id, just).await?;
    // The dish it was just made part of, when it is.
    let joined = just
        .filter(|_| done == Some(IN_DISH))
        .and_then(|just| holding.iter().find(|(id, _)| id == just).cloned());
    let dish_address = |dish: &str| href!(dishes::show, dish_id: dish).resolve(cx).to_string();
    let joined = joined.map(|(dish, name)| (dish_address(&dish), name));
    let holding: Vec<(String, String, String)> = holding
        .into_iter()
        .map(|(dish, name)| (dish_address(&dish), dish, name))
        .collect();
    let (in_no_dish, any_other) = (holding.is_empty(), !others.is_empty());
    // What the api says of the recipe or of the dish that was picked.
    let dish_refused = refused
        .as_ref()
        .and_then(|refused| refused.field("recipe_id"));
    let make = href!(make_dish, recipe_id: id).resolve(cx).to_string();
    let add = href!(add_to_dish, recipe_id: id).resolve(cx).to_string();
    let picture = recipe.file_id.as_deref().map(|file_id| {
        (
            api(cx).picture(file_id, Rendition::Page),
            recipe.image_width,
            recipe.image_height,
        )
    });
    let ingredients = taken(&recipe.ingredients.0, recipe.servings, recipe.servings);
    let uses = used(&recipe.ingredients.0, &recipe.instructions.0, &ingredients);
    let steps: Vec<_> = recipe
        .instructions
        .0
        .into_iter()
        .zip(uses)
        .enumerate()
        .map(|(at, (step, uses))| (at + 1, step, uses))
        .collect();
    let (any_ingredient, any_step) = (!ingredients.is_empty(), !steps.is_empty());
    let edit = href!(_form::edit, recipe_id: id).resolve(cx).to_string();

    Ok(view! {
        // On a phone, one column: the picture, the title, what is done
        // with the recipe, its ingredients, its steps, its dishes. Where
        // there is room, the picture, the ingredients and the dishes stay
        // in a column beside the rest.
        <main
            class="page page-wide flex flex-col gap-6 lg:flex-row lg:items-start lg:gap-12"
            data-recipe=(recipe.id.as_str())
        >
            <div class="lg:hidden">
                <a class="link text-sm" href=(all(cx))>(t!(recipes_all))</a>
            </div>
            <aside class="max-lg:contents lg:flex lg:w-2/5 lg:shrink-0 lg:flex-col lg:gap-6">
                // The picture first, large: from edge to edge on a phone.
                <div class="relative aspect-4/3 overflow-hidden rounded-lg max-lg:order-1 max-sm:-mx-5 max-sm:rounded-none">
                    if let Some((picture, width, height)) = picture {
                        <img
                            class="absolute inset-0 size-full bg-sunken object-cover"
                            src=(picture)
                            width=(width)
                            height=(height)
                            alt=""
                            data-picture=""
                        >
                    } else {
                        photo(picture: None, seed: seed(recipe.id.as_str()))
                    }
                </div>
                <section class="card px-4 pt-5 pb-2 max-lg:order-4" aria-labelledby="recipe-ingredients">
                    <h2 id="recipe-ingredients" class="px-1 font-serif text-2xl font-normal">
                        (t!(recipe_ingredients))
                    </h2>
                    if !any_ingredient {
                        <p class="small px-1 py-3" data-empty="ingredients">
                            (t!(recipe_no_ingredient))
                            " "
                            <a class="link" href=(edit.as_str())>(t!(recipe_edit))</a>
                        </p>
                    }
                    <ul class="mt-2 empty:hidden" data-ingredients=(ingredients.len())>
                        for ingredient in ingredients {
                            <li
                                class="grid grid-cols-[5.5rem_minmax(0,1fr)] gap-3 border-b border-line px-1 py-3 last:border-b-0"
                                data-ingredient=(ingredient.line())
                            >
                                <span class="text-right font-semibold tabular-nums wrap-break-word">
                                    (ingredient.amount)
                                </span>
                                <span class="min-w-0 wrap-break-word">
                                    (ingredient.name)
                                    if let Some(note) = ingredient.note {
                                        <span class="small block" data-note="">(note)</span>
                                    }
                                </span>
                            </li>
                        }
                    </ul>
                </section>
                // A generated list draws from the dishes: a recipe that is
                // in none becomes one here, without anything to type.
                <section
                    class="grid gap-3 max-lg:order-6"
                    aria-labelledby="recipe-dishes"
                    data-dishes=(holding.len())
                >
                    <h2 id="recipe-dishes" class="font-serif text-2xl font-normal">(t!(recipe_dishes_title))</h2>
                    if let Some((address, name)) = joined {
                        <p class="notice notice-done" role="status" data-done=(IN_DISH)>
                            (t!(recipe_in_dish_now, name: name.as_str()))
                            " "
                            <a class="link" href=(address)>(t!(recipe_dish_see))</a>
                        </p>
                    }
                    failed(failure: refused)
                    if let Some(message) = dish_refused {
                        <p class="field-error" data-field="recipe_id">(message)</p>
                    }
                    if in_no_dish {
                        <p class="small">(t!(recipe_no_dish))</p>
                        <form method="post" action=(make.as_str()) data-action="dish">
                            <button class="btn btn-quiet" type="submit">(t!(recipe_make_dish))</button>
                        </form>
                    } else {
                        <ul class="grid gap-3">
                            for (address, dish, name) in holding {
                                <li>
                                    <a
                                        class="card flex min-h-13 items-center rounded-lg px-5 py-2 font-semibold wrap-break-word hover:text-tomato-strong"
                                        href=(address)
                                        data-dish=(dish)
                                    >
                                        (name)
                                    </a>
                                </li>
                            }
                        </ul>
                    }
                    if !in_no_dish || any_other {
                        <details class="disclosure">
                            <summary class="text-ink">(t!(recipe_add_to_dish))</summary>
                            if any_other {
                                <form
                                    class="mt-3 flex flex-wrap items-end gap-3"
                                    method="post"
                                    action=(add)
                                    data-action="add-to-dish"
                                >
                                    <div class="w-64 max-w-full">
                                        <label class="label" for="recipe-dish">(t!(recipe_dish_pick))</label>
                                        <select id="recipe-dish" class="input" name="dish_id" required="">
                                            for (dish, name) in others {
                                                <option value=(dish)>(name)</option>
                                            }
                                        </select>
                                    </div>
                                    <button class="btn btn-quiet" type="submit">(t!(recipe_dish_add))</button>
                                </form>
                            }
                            if !in_no_dish {
                                <form class="mt-3" method="post" action=(make.as_str()) data-action="dish">
                                    <button class="btn btn-quiet" type="submit">(t!(recipe_make_dish_new))</button>
                                </form>
                            }
                        </details>
                    }
                </section>
            </aside>
            <article class="max-lg:contents lg:flex lg:min-w-0 lg:flex-1 lg:flex-col lg:gap-8">
                <div class="grid gap-3 max-lg:order-2">
                    <p class="max-lg:hidden">
                        <a class="link text-sm" href=(all(cx))>(t!(recipes_all))</a>
                    </p>
                    if on_list {
                        listed()
                    }
                    <ul class="flex flex-wrap gap-2">
                        if recipe.prep_minutes > 0 {
                            <li class="chip chip-quiet" data-prep=(recipe.prep_minutes)>
                                (t!(recipe_prep))
                                " "
                                (t!(recipe_minutes, minutes: recipe.prep_minutes))
                            </li>
                        }
                        if recipe.cook_minutes > 0 {
                            <li class="chip chip-quiet" data-cook=(recipe.cook_minutes)>
                                (t!(recipe_cook))
                                " "
                                (t!(recipe_minutes, minutes: recipe.cook_minutes))
                            </li>
                        }
                        <li class="chip chip-quiet" data-servings=(recipe.servings)>
                            (t!(recipe_serves, count: recipe.servings))
                        </li>
                    </ul>
                    // A title someone typed, or a site wrote: it may be one
                    // long word.
                    <h1 class="h1 wrap-break-word">(recipe.title)</h1>
                    if !recipe.description.is_empty() {
                        <p class="max-w-xl whitespace-pre-line text-ink-muted">(recipe.description)</p>
                    }
                </div>
                <div class="grid gap-4 max-lg:order-3">
                    <p class="flex flex-wrap items-center gap-3">
                        <a
                            class="btn btn-sun px-10 max-sm:flex-1"
                            href=(href!(_cook::cook, recipe_id: id))
                            data-action="cook"
                            // Kept with this page for when the network is away.
                            data-offline=""
                        >
                            (t!(recipe_cook_it))
                        </a>
                        <a class="btn btn-quiet max-sm:flex-1" href=(edit.as_str()) data-action="edit">
                            (t!(recipe_edit))
                        </a>
                    </p>
                    onto(action: href!(put_on_list, recipe_id: id).resolve(cx).to_string(), again: again)
                </div>
                <section class="grid max-w-xl gap-6 max-lg:order-5" aria-labelledby="recipe-steps">
                    <h2 id="recipe-steps" class="font-serif text-2xl font-normal">(t!(recipe_instructions))</h2>
                    if !any_step {
                        <p class="small" data-empty="instructions">
                            (t!(cook_no_step))
                            " "
                            <a class="link" href=(edit.as_str())>(t!(recipe_edit))</a>
                        </p>
                    }
                    <ol class="grid gap-6 empty:hidden" data-instructions=(steps.len())>
                        for (number, step, uses) in steps {
                            <li class="grid grid-cols-[2.25rem_minmax(0,1fr)] gap-4" data-step=(number)>
                                <span
                                    class="size-9 rounded-full bg-tomato-soft text-center font-serif text-lg font-normal text-tomato-strong tabular-nums"
                                    aria-hidden="true"
                                >
                                    (number)
                                </span>
                                <div class="grid min-w-0 justify-items-start gap-3 pt-1">
                                    <p class="whitespace-pre-line wrap-break-word">(step.text)</p>
                                    if let Some(picture) = &step.picture {
                                        <img
                                            class="block w-full max-w-md rounded-md bg-sunken"
                                            src=(api(cx).picture(&picture.file_id, Rendition::Page))
                                            width=(picture.width)
                                            height=(picture.height)
                                            alt=""
                                            loading="lazy"
                                            data-step-picture=""
                                        >
                                    }
                                    if !uses.is_empty() {
                                        <ul
                                            class="flex flex-wrap gap-2"
                                            aria-label=(t!(recipe_step_uses))
                                            data-uses=(uses.len())
                                        >
                                            for one in uses {
                                                <li class="amount" data-use=(one.line())>
                                                    if let Some(amount) = one.amount {
                                                        <strong class="font-semibold">(amount)</strong>
                                                        " "
                                                    }
                                                    (one.name)
                                                </li>
                                            }
                                        </ul>
                                    }
                                    if let Some(minutes) = step.timer_minutes {
                                        <p class="chip chip-warning" data-timer=(minutes)>
                                            (t!(cook_timer, minutes: minutes))
                                        </p>
                                    }
                                </div>
                            </li>
                        }
                    </ol>
                </section>
                <details class="disclosure self-start max-lg:order-7">
                    <summary>
                        (t!(recipe_delete))
                    </summary>
                    <p class="mt-3 max-w-sm text-ink-muted">(t!(recipe_delete_warning))</p>
                    <form
                        class="mt-3"
                        method="post"
                        action=(href!(delete, recipe_id: id))
                        data-action="delete"
                    >
                        <button
                            class="btn btn-danger"
                            type="submit"
                        >
                            (t!(recipe_delete_confirm))
                        </button>
                    </form>
                </details>
            </article>
        </main>
    })
}

/// Deletes the recipe, and sends the browser to the list, which leaves it
/// out while its row is still there.
#[page(POST "./{recipe_id}/delete", with(Metadata::new().title(t!(recipes_meta_title))))]
async fn delete(cx: &Cx) -> Result<impl View> {
    let id = recipe_id(cx);
    let language = language(cx);
    let deleted = api(cx)
        .command(
            asking(cx, &language),
            Method::DELETE,
            &["recipes", id],
            None::<&()>,
        )
        .await;
    let failure = match deleted {
        Ok(()) => {
            let then = href!(dishes::list)
                .query([("show", dishes::RECIPES)])
                .query([("done", DELETED)])
                .query([("gone", id)])
                .resolve(cx);
            return Err(see_other(then).into());
        }
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! {
        <main class="page">
            <h1 class="h1">(t!(recipe_not_deleted))</h1>
            <div class="mt-6">failed(failure: Some(failure))</div>
            <p class="mt-6">
                <a class="link" href=(href!(show, recipe_id: id))>(t!(recipe_back))</a>
            </p>
        </main>
    })
}
