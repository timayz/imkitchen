//! `/dishes`: the dishes of who reads the page, searched by name, with the
//! recipes that are in none of them, each a tap from being one; or, asked
//! for them (`show=recipes`), every recipe ([`recipes::listing`]): the one
//! screen of both, since a recipe is there to make a dish. And
//! `/dishes/{dish_id}`: one of them, the recipes it is made of in the order
//! they are served, and the buttons that put it on the list and that delete
//! it. A dish is composed at
//! `/dishes/new` ([`new`]) and recomposed at `/dishes/{dish_id}/edit`
//! ([`_form`]), by picking recipes. Cooking one (`/dishes/{dish_id}/cook`)
//! asks which of its recipes to cook.
//!
//! A dish names its recipes: each is shown as it now stands, and one that
//! was deleted is no longer part of it. Someone else's dish is one that
//! does not exist.

pub mod _form;
pub mod new;

use std::collections::HashMap;

use reqwest::Method;
use serde::Deserialize;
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

use super::kitchen::{self, EntryBody, Planned, listed, onto, planned};
use super::recipes::{self, recipe_id};
use super::{Failure, account, asking, failed, fresh, read};
use crate::app::{api, db, events, language, t};
use crate::dishes::Dish;
use crate::recipes::RecipeRow;

path_param!(pub dish_id);

/// How many dishes a page of the list shows.
const PAGE: usize = 24;

/// What the address of the list says of a dish that was just deleted.
const DELETED: &str = "deleted";

/// What the address of the list says to show every recipe instead of the
/// dishes.
pub(crate) const RECIPES: &str = "recipes";

/// What the address of the list says of a recipe a dish was just made of,
/// and what the button that does it says of where it is.
pub(crate) const LISTED: &str = "dishes";

/// How many of the recipes that are in no dish the list shows: the others
/// are among all the recipes.
const APART: usize = 12;

#[query_params]
struct Cooked {
    /// How many the dish is cooked for, when it is a meal of the list.
    servings: Option<String>,
}

#[query_params]
struct Query {
    q: Option<String>,
    /// Where the page before stopped.
    after: Option<String>,
    /// What was just done to a dish.
    done: Option<String>,
    /// The dish that was just deleted, which the table may hold a moment
    /// longer: the list leaves it out.
    gone: Option<String>,
    /// [`RECIPES`] for every recipe instead of the dishes.
    show: Option<String>,
    /// The recipe a dish was just made of, which the tables may still say
    /// is in none, and that dish, which they may not hold yet.
    made: Option<String>,
    dish: Option<String>,
}

/// Where the browser is sent once the dish `dish` was made of the recipe
/// `recipe` from the list: back to it, which says so.
pub(crate) fn made(cx: &Cx, recipe: &str, dish: &str) -> String {
    href!(list)
        .query([("done", LISTED)])
        .query([("made", recipe)])
        .query([("dish", dish)])
        .resolve(cx)
        .to_string()
}

/// What the api answers a dish composed with (a plat): the id it is under.
#[derive(Debug, Deserialize)]
pub(crate) struct Composed {
    pub(crate) id: String,
}

/// The dish `id` of who reads the page, as the commands they handed the api
/// left it.
pub(crate) async fn own(cx: &Cx, id: &str) -> Result<Option<Dish>> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::dishes::get_own(events(cx), db, owner_id, id),
        crate::dishes::row_own(db, owner_id, id),
    )
    .await
}

/// The recipes `ids` name among those of who reads the page, by id: one
/// that was deleted is not among them.
pub(crate) async fn named(cx: &Cx, ids: &[String]) -> Result<HashMap<String, RecipeRow>> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    let rows = read(crate::recipes::listed_own(db, owner_id, ids).await)?;
    let mut named: HashMap<String, RecipeRow> =
        rows.into_iter().map(|row| (row.id.clone(), row)).collect();
    // On a page that follows a command, a recipe written a moment ago may
    // have no row yet: it is read as the command left it.
    for id in ids {
        if named.contains_key(id) {
            continue;
        }
        let loaded = crate::recipes::get_own(events(cx), db, owner_id, id);
        if let Some(recipe) = fresh(cx, loaded, async { Ok(None) }).await? {
            named.insert(recipe.id.clone(), RecipeRow::from(recipe));
        }
    }
    Ok(named)
}

/// A dish as the list shows it.
struct Card {
    id: String,
    address: String,
    name: String,
    /// The picture of the first of its recipes that shows one.
    picture: Option<String>,
    /// How many recipes it is made of.
    count: usize,
    /// Their titles, in the order they are served.
    titles: String,
}

/// A recipe that is in no dish, as the list shows it.
struct Apart {
    id: String,
    address: String,
    title: String,
    picture: Option<String>,
    /// Where the button that makes a dish of it posts.
    make: String,
}

#[page(with(Metadata::new().title(t!(dishes_meta_title))))]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let query = query_params::<Query>(cx).ok();
    let all_recipes = query.and_then(|query| query.show.as_deref()) == Some(RECIPES);
    let current = |current: bool| match current {
        true => ("tab tab-current", Some("page")),
        false => ("tab", None),
    };
    let (dishes_tab, dishes_current) = current(!all_recipes);
    let (recipes_tab, recipes_current) = current(all_recipes);

    Ok(view! {
        <main class="page max-w-5xl">
            <div class="flex flex-wrap items-center justify-between gap-4">
                <h1 class="h1">(t!(dishes_title))</h1>
                // Everything that is added, in one place.
                <p class="flex flex-wrap gap-3">
                    <a class="btn btn-quiet" href=(href!(recipes::import::ask)) data-action="import">
                        (t!(recipes_import))
                    </a>
                    <a class="btn btn-quiet" href=(href!(recipes::new::blank)) data-action="new-recipe">
                        (t!(recipes_new))
                    </a>
                    <a class="btn" href=(href!(new::blank)) data-action="new">
                        (t!(dishes_new))
                    </a>
                </p>
            </div>
            <nav class="mt-6 flex gap-2" aria-label=(t!(dishes_show))>
                <a class=(dishes_tab) href=(href!(list)) aria-current=(dishes_current) data-show="dishes">
                    (t!(dishes_title))
                </a>
                <a
                    class=(recipes_tab)
                    href=(recipes::all(cx))
                    aria-current=(recipes_current)
                    data-show=(RECIPES)
                >
                    (t!(recipes_all))
                </a>
            </nav>
            if all_recipes {
                recipes::listing()
            } else {
                composed()
            }
        </main>
    })
}

/// The dishes of who reads the page, a page at a time, searched by name,
/// and under the first page of them the recipes that are in none.
#[component]
async fn composed(cx: &Cx) -> Result<impl View> {
    let query = query_params::<Query>(cx).ok();
    let owner_id = account(cx).id.as_str();
    let q = query
        .and_then(|query| query.q.as_deref())
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let after = query
        .and_then(|query| query.after.as_deref())
        .and_then(Cursor::parse);
    let done = query.and_then(|query| query.done.as_deref());
    let deleted = done == Some(DELETED);
    let gone = query.and_then(|query| query.gone.as_deref());
    // One more than shown: whether there is a page beyond.
    let mut dishes =
        read(crate::dishes::list_of(db(cx), owner_id, q, after.as_ref(), PAGE as i64 + 1).await)?;
    dishes.retain(|dish| Some(dish.id.as_str()) != gone);
    let more = dishes.len() > PAGE;
    dishes.truncate(PAGE);
    let next = dishes.last().filter(|_| more).map(|last| {
        href!(list)
            .query([("q", q.unwrap_or_default())])
            .query([("after", last.cursor().param())])
            .resolve(cx)
            .to_string()
    });
    // The first page of everything: the list as it opens.
    let first = after.is_none();
    let whole = q.is_none() && first;

    // The dish that was just made of a recipe, as the command left it: the
    // table may not hold it yet. It is the most recent.
    let just = match query.and_then(|query| query.dish.as_deref()) {
        Some(dish) if done == Some(LISTED) => own(cx, dish).await?,
        _ => None,
    };
    let just_made = just.as_ref().map(|dish| {
        (
            href!(show, dish_id: dish.id.as_str())
                .resolve(cx)
                .to_string(),
            dish.name.clone(),
        )
    });
    if let Some(just) = &just
        && whole
        && !dishes.iter().any(|dish| dish.id == just.id)
    {
        dishes.insert(0, just.clone());
    }

    // The recipes no dish is made of, on the first page: a user has a few
    // dozen dishes, all of theirs are looked at.
    let mut apart = Vec::new();
    let mut more_apart = false;
    if first {
        let mut held: Vec<String> = read(crate::dishes::all_of(db(cx), owner_id).await)?
            .into_iter()
            .filter(|dish| Some(dish.id.as_str()) != gone)
            .flat_map(|dish| dish.recipe_ids.0)
            .collect();
        held.extend(
            just.iter()
                .flat_map(|dish| dish.recipe_ids.0.iter().cloned()),
        );
        held.extend(query.and_then(|query| query.made.clone()));
        held.sort_unstable();
        held.dedup();
        apart = read(crate::recipes::apart_of(db(cx), owner_id, q, &held, APART as i64 + 1).await)?;
        more_apart = apart.len() > APART;
        apart.truncate(APART);
    }
    let apart: Vec<Apart> = apart
        .into_iter()
        .map(|recipe| Apart {
            address: href!(recipes::show, recipe_id: recipe.id.as_str())
                .resolve(cx)
                .to_string(),
            make: href!(recipes::make_dish, recipe_id: recipe.id.as_str())
                .resolve(cx)
                .to_string(),
            picture: recipe
                .file_id
                .as_deref()
                .map(|file_id| api(cx).picture(file_id, Rendition::Listing)),
            id: recipe.id,
            title: recipe.title,
        })
        .collect();

    // The recipes of the whole page at once.
    let mut recipe_ids: Vec<String> = dishes
        .iter()
        .flat_map(|dish| dish.recipe_ids.0.iter().cloned())
        .collect();
    recipe_ids.sort_unstable();
    recipe_ids.dedup();
    let recipes = named(cx, &recipe_ids).await?;
    let cards: Vec<Card> = dishes
        .into_iter()
        .map(|dish| {
            let parts: Vec<&RecipeRow> = dish
                .recipe_ids
                .0
                .iter()
                .filter_map(|id| recipes.get(id))
                .collect();
            Card {
                address: href!(show, dish_id: dish.id.as_str())
                    .resolve(cx)
                    .to_string(),
                picture: parts
                    .iter()
                    .find_map(|recipe| recipe.file_id.as_deref())
                    .map(|file_id| api(cx).picture(file_id, Rendition::Listing)),
                count: parts.len(),
                titles: parts
                    .iter()
                    .map(|recipe| recipe.title.as_str())
                    .collect::<Vec<_>>()
                    .join(" · "),
                id: dish.id,
                name: dish.name,
            }
        })
        .collect();
    let searched = q.unwrap_or_default().to_owned();
    let (no_dish, any_apart) = (cards.is_empty(), !apart.is_empty());
    // Nothing at all: a dish is made of recipes, and there is none.
    let nothing = whole && no_dish && !any_apart;

    Ok(view! {
        if deleted {
            <p
                class="notice notice-done mt-6"
                role="status"
                data-done=(DELETED)
            >
                (t!(dish_deleted))
            </p>
        }
        if let Some((address, name)) = just_made {
            <p class="notice notice-done mt-6" role="status" data-done=(LISTED)>
                (t!(dishes_made, name: name.as_str()))
                " "
                <a class="link" href=(address)>(t!(recipe_dish_see))</a>
            </p>
        }
        if nothing {
            <div class="state mt-8" data-empty="">
                <h2 class="state-title">(t!(recipes_none_title))</h2>
                <p class="state-text">(t!(dishes_nothing))</p>
                <p class="mt-2 flex flex-wrap justify-center gap-3">
                    <a class="btn" href=(href!(recipes::new::blank))>(t!(recipes_new))</a>
                    <a class="btn btn-quiet" href=(href!(recipes::import::ask))>(t!(recipes_import))</a>
                </p>
            </div>
        } else {
            <form class="mt-6 flex gap-3" method="get" action=(href!(list)) role="search">
                <label class="sr-only" for="dishes-q">(t!(dishes_search_label))</label>
                <input
                    id="dishes-q"
                    class="input"
                    type="search"
                    name="q"
                    value=(searched)
                    placeholder=(t!(dishes_search_label))
                >
                <button class="btn btn-quiet" type="submit">(t!(recipes_search))</button>
            </form>
            if no_dish {
                <p class="empty mt-8" data-empty="">
                    if !whole {
                        (t!(dishes_none_found))
                    } else {
                        (t!(dishes_none))
                    }
                </p>
            }
        }
        <ul class="mt-8 grid gap-4 empty:hidden sm:grid-cols-2 lg:grid-cols-3">
            for card in cards {
                <li data-dish=(card.id)>
                    <a
                        class="block h-full overflow-hidden card hover:border-ink"
                        href=(card.address)
                    >
                        if let Some(picture) = card.picture {
                            <img
                                class="aspect-4/3 w-full object-cover"
                                src=(picture)
                                alt=""
                                loading="lazy"
                            >
                        } else {
                            <div class="aspect-4/3 w-full bg-sunken" aria-hidden="true"></div>
                        }
                        <div class="p-4">
                            // A name someone typed: it may be one long
                            // word.
                            <h2 class="font-serif text-lg font-semibold wrap-break-word">(card.name)</h2>
                            <p class="small mt-1" data-recipes=(card.count)>
                                (t!(dish_recipes_count, count: card.count))
                            </p>
                            if card.count > 0 {
                                <p class="small mt-1 line-clamp-2">
                                    (card.titles)
                                </p>
                            }
                        </div>
                    </a>
                </li>
            }
        </ul>
        if let Some(next) = next {
            <p class="mt-8 text-center">
                <a class="btn btn-quiet" href=(next) rel="next" data-more="">(t!(dishes_more))</a>
            </p>
        }
        // A generated list draws from the dishes: the recipes that are in
        // none are told apart, each a tap from being one.
        if any_apart {
            <section class="mt-12" aria-labelledby="dishes-apart" data-apart=(apart.len())>
                <h2 id="dishes-apart" class="h2">(t!(dishes_apart_title))</h2>
                <p class="small mt-1 max-w-2xl">(t!(dishes_apart_text))</p>
                <ul class="mt-4 grid gap-3 sm:grid-cols-2">
                    for recipe in apart {
                        <li class="card flex items-center gap-3 overflow-hidden pr-3" data-apart-recipe=(recipe.id)>
                            <a class="flex min-w-0 flex-1 items-center gap-3" href=(recipe.address)>
                                if let Some(picture) = recipe.picture {
                                    <img
                                        class="size-16 shrink-0 object-cover"
                                        src=(picture)
                                        alt=""
                                        loading="lazy"
                                    >
                                } else {
                                    <div class="size-16 shrink-0 bg-sunken" aria-hidden="true"></div>
                                }
                                <span class="min-w-0 py-2 font-semibold wrap-break-word">(recipe.title)</span>
                            </a>
                            <form method="post" action=(recipe.make) data-action="dish">
                                <input type="hidden" name="from" value=(LISTED)>
                                <button class="btn btn-quiet btn-sm" type="submit">
                                    (t!(recipe_make_dish))
                                </button>
                            </form>
                        </li>
                    }
                </ul>
                if more_apart {
                    <p class="mt-4">
                        <a class="link" href=(recipes::all(cx)) data-more="apart">(t!(dishes_apart_more))</a>
                    </p>
                }
            </section>
        }
    })
}

/// A recipe as its dish shows it.
struct Part {
    id: String,
    address: String,
    title: String,
    picture: Option<String>,
    /// From the first thing done to the table: 0 when the recipe says no
    /// time.
    minutes: i64,
    servings: i64,
}

#[page("./{dish_id}", with(Metadata::new().title(t!(dishes_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { page_of(again: None) })
}

/// Puts the dish on the list, for as many as were typed, and sends the
/// browser back to the dish, which says so.
#[page(POST "./{dish_id}/list", with(Metadata::new().title(t!(dishes_meta_title))))]
async fn put_on_list(cx: &Cx, Form(typed): Form<Planned>) -> Result<impl View> {
    let id = dish_id(cx);
    let body = EntryBody {
        recipe_id: None,
        plat_id: Some(id),
        servings: recipes::_form::Number::whole(&typed.servings),
    };
    let back = href!(show, dish_id: id)
        .query([("done", kitchen::LISTED)])
        .resolve(cx)
        .to_string();
    let failure = planned(cx, &body, &back).await?;

    Ok(view! { page_of(again: Some((typed, failure))) })
}

/// The page of the dish; `again`, what the form that puts it on the list
/// posted when the api refused it, and why.
#[component]
async fn page_of(cx: &Cx, again: Option<(Planned, Failure)>) -> Result<impl View> {
    let id = dish_id(cx);
    // Just put on the list: what a form that was just refused says replaces
    // it.
    let on_list = again.is_none()
        && query_params::<Query>(cx)
            .is_ok_and(|query| query.done.as_deref() == Some(kitchen::LISTED));
    let Some(dish) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let mut recipes = named(cx, &dish.recipe_ids.0).await?;
    let parts: Vec<Part> = dish
        .recipe_ids
        .0
        .iter()
        .filter_map(|id| recipes.remove(id))
        .map(|recipe| Part {
            address: href!(recipes::show, recipe_id: recipe.id.as_str())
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
        })
        .collect();
    let any_part = !parts.is_empty();

    Ok(view! {
        <main class="page" data-dish=(dish.id)>
            <p class="text-sm"><a class="link" href=(href!(list))>(t!(dishes_title))</a></p>
            <h1 class="h1 mt-2 wrap-break-word">(dish.name)</h1>
            if on_list {
                <div class="mt-6">listed()</div>
            }

            <h2 class="h2 mt-10">(t!(dish_recipes))</h2>
            if parts.is_empty() {
                <p class="empty mt-4" data-empty="">(t!(dish_no_recipe))</p>
            }
            <ol class="mt-4 grid gap-3" data-recipes=(parts.len())>
                for part in parts {
                    <li data-recipe=(part.id)>
                        <a
                            class="flex items-center gap-4 overflow-hidden card hover:border-ink"
                            href=(part.address)
                        >
                            if let Some(picture) = part.picture {
                                <img
                                    class="size-20 shrink-0 object-cover"
                                    src=(picture)
                                    alt=""
                                    loading="lazy"
                                >
                            } else {
                                <div class="size-20 shrink-0 bg-sunken" aria-hidden="true"></div>
                            }
                            <div class="min-w-0 py-2 pr-4">
                                <h3 class="font-serif text-lg font-semibold wrap-break-word">(part.title)</h3>
                                <p
                                    class="small mt-1"
                                    data-minutes=(part.minutes)
                                    data-servings=(part.servings)
                                >
                                    if part.minutes > 0 {
                                        (t!(recipe_minutes, minutes: part.minutes))
                                        " · "
                                    }
                                    (t!(recipe_serves, count: part.servings))
                                </p>
                            </div>
                        </a>
                    </li>
                }
            </ol>

            if any_part {
                <p class="mt-6">
                    <a class="btn" href=(href!(cook, dish_id: id)) data-action="cook">
                        (t!(recipe_cook_it))
                    </a>
                </p>
                // A dish made of nothing is no meal.
                onto(action: href!(put_on_list, dish_id: id).resolve(cx).to_string(), again: again)
            }

            <div class="mt-12 flex flex-wrap items-start gap-3 border-t border-line pt-6 text-sm">
                <a class="btn btn-quiet" href=(href!(_form::edit, dish_id: id)) data-action="edit">
                    (t!(recipe_edit))
                </a>
                <details class="disclosure">
                    <summary>
                        (t!(recipe_delete))
                    </summary>
                    <p class="mt-3 max-w-sm text-ink-muted">(t!(dish_delete_warning))</p>
                    <form
                        class="mt-3"
                        method="post"
                        action=(href!(delete, dish_id: id))
                        data-action="delete"
                    >
                        <button
                            class="btn btn-danger"
                            type="submit"
                        >
                            (t!(dish_delete_confirm))
                        </button>
                    </form>
                </details>
            </div>
        </main>
    })
}

/// Where a dish is cooked: a recipe at a time, so the page asks which. A
/// dish of one recipe has nothing to ask, and sends the browser to it.
/// `servings` in the address, how many the dish is cooked for when it is a
/// meal of the list, goes with the recipe that is picked.
#[page("./{dish_id}/cook", with(Metadata::new().title(t!(cook_choose_meta_title))))]
pub async fn cook(cx: &Cx) -> Result<impl View> {
    let id = dish_id(cx);
    let Some(dish) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let servings = query_params::<Cooked>(cx)
        .ok()
        .and_then(|query| query.servings.clone());
    let mut recipes = named(cx, &dish.recipe_ids.0).await?;
    let parts: Vec<(String, String, String)> = dish
        .recipe_ids
        .0
        .iter()
        .filter_map(|id| recipes.remove(id))
        .map(|recipe| {
            let cooked = href!(recipes::_cook::cook, recipe_id: recipe.id.as_str());
            let cooked = match servings.as_deref() {
                Some(servings) => cooked
                    .query([("servings", servings)])
                    .resolve(cx)
                    .to_string(),
                None => cooked.resolve(cx).to_string(),
            };
            (recipe.id, recipe.title, cooked)
        })
        .collect();
    if let [(_, _, only)] = parts.as_slice() {
        return Err(see_other(only.as_str()).into());
    }
    let back = href!(show, dish_id: id).resolve(cx).to_string();

    Ok(view! {
        <main class="page" data-dish=(dish.id)>
            <p class="text-sm"><a class="link" href=(back)>(dish.name)</a></p>
            <h1 class="h1 mt-2">(t!(cook_choose))</h1>
            if parts.is_empty() {
                <p class="empty mt-6" data-empty="">(t!(dish_no_recipe))</p>
            }
            <ol class="mt-6 grid gap-3" data-recipes=(parts.len())>
                for (id, title, cooked) in parts {
                    <li data-recipe=(id)>
                        <a
                            class="block card px-5 py-4 text-lg font-semibold wrap-break-word hover:border-ink"
                            href=(cooked)
                        >
                            (title)
                        </a>
                    </li>
                }
            </ol>
        </main>
    })
}

/// Deletes the dish, and sends the browser to the list, which leaves it
/// out while its row is still there. Its recipes stay.
#[page(POST "./{dish_id}/delete", with(Metadata::new().title(t!(dishes_meta_title))))]
async fn delete(cx: &Cx) -> Result<impl View> {
    let id = dish_id(cx);
    let language = language(cx);
    let deleted = api(cx)
        .command(
            asking(cx, &language),
            Method::DELETE,
            &["plats", id],
            None::<&()>,
        )
        .await;
    let failure = match deleted {
        Ok(()) => {
            let then = href!(list)
                .query([("done", DELETED)])
                .query([("gone", id)])
                .resolve(cx);
            return Err(see_other(then).into());
        }
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! {
        <main class="page">
            <h1 class="h1">(t!(dish_not_deleted))</h1>
            <div class="mt-6">failed(failure: Some(failure))</div>
            <p class="mt-6">
                <a class="link" href=(href!(show, dish_id: id))>(t!(recipe_back))</a>
            </p>
        </main>
    })
}
