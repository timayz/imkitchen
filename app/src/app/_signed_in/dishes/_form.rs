//! The form a dish is composed with, at `/dishes/new` ([`super::new`]) and
//! at `/dishes/{dish_id}/edit`, where one is recomposed.
//!
//! A dish is a name and recipes of who composes it, picked among theirs:
//! the form shows those of the dish, in the order they are served, then
//! the others, the most recent first or those a search finds. A recipe is
//! part of the dish while its box is ticked.
//!
//! The form works without a script. Searching, and moving a recipe up or
//! down, post the form, which comes back as it was left: the recipes that
//! were ticked among the others have joined those of the dish, after them,
//! and those that were unticked have left it. Nothing is written until the
//! form is saved.
//!
//! A recipe the dish lacks is written or imported from the form
//! ([`Left`]): the browser goes to where that is done with what the form
//! held in its address, and comes back to the form as it was left, the
//! new recipe picked, last. Giving up comes back the same, without it.
//!
//! What was picked goes to the api as it was picked: app decides nothing of
//! what a dish may hold. What the api refuses is said under the name, or
//! under the recipes.
//!
//! A dish composed is the second step of the tutorial ([`tutorial`]).

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use serde::Serialize;
use timada_core::Rendition;
use topcoat::{
    Result,
    context::Cx,
    l10n::Translation,
    metadata::Metadata,
    router::{
        content::Form,
        error::{not_found, see_other},
        href, page, query_params,
    },
    view::{View, component, view},
};

use super::{Composed, dish_id, list, named, own, show};
use crate::app::_signed_in::{Failure, account, asking, failed, read, recipes, tutorial};
use crate::app::{api, db, events, language, t};
use crate::dishes::Dish;
use crate::recipes::RecipeRow;

/// How many of the recipes that are not part of the dish the form shows:
/// the others are searched for.
const OTHERS: usize = 24;

/// What a post asks for when it is not saving the dish.
#[derive(Debug, PartialEq)]
enum Asked {
    /// The other recipes, searched.
    Search,
    /// The recipe to be served before the one it follows.
    Up(String),
    /// The recipe to be served after the one that follows it.
    Down(String),
    /// A recipe the dish lacks, to be written.
    Write,
    /// A recipe the dish lacks, to be imported from a page of the web.
    Import,
}

/// What the address of the form says of how it was left to write or
/// import a recipe.
#[query_params]
struct LeftAs {
    name: Option<String>,
    /// The recipes that were picked, in their order, a comma between them.
    recipes: Option<String>,
    /// The recipe that was just written or imported, to pick last.
    add: Option<String>,
}

/// What the address of a page where a recipe is written or imported says
/// of the form of a dish it was opened from.
#[query_params]
struct LeftFor {
    /// The dish that was being recomposed, or [`COMPOSED`].
    for_dish: Option<String>,
    dish_name: Option<String>,
    dish_recipes: Option<String>,
}

/// What [`LeftFor`] says of a dish that is being composed, and has no id.
const COMPOSED: &str = "new";

/// What an address carries of a form that was left ([`LeftFor`]): nothing
/// of none.
#[derive(Default, Serialize)]
pub(crate) struct Carried<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    for_dish: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dish_name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dish_recipes: Option<&'a str>,
}

/// The form of a dish that was left to write or import a recipe the dish
/// lacks: the pages where that is done carry it in their address, from one
/// post to the next, to send the browser back to it.
pub(crate) struct Left {
    /// The dish that was being recomposed; `None` for one being composed.
    dish: Option<String>,
    name: String,
    /// The recipes that were picked, in their order, a comma between them.
    recipes: String,
}

impl Left {
    /// The form the page being read was opened from, when it was from one.
    pub(crate) fn of(cx: &Cx) -> Option<Self> {
        let query = query_params::<LeftFor>(cx).ok()?;
        let dish = query.for_dish.as_deref()?;
        Some(Self {
            dish: Some(dish)
                .filter(|dish| *dish != COMPOSED)
                .map(str::to_owned),
            name: query.dish_name.clone().unwrap_or_default(),
            recipes: query.dish_recipes.clone().unwrap_or_default(),
        })
    }

    /// What the address of a page carries of `left`: `.query(…)` of it.
    pub(crate) fn carried(left: Option<&Self>) -> Carried<'_> {
        left.map_or_else(Carried::default, |left| Carried {
            for_dish: Some(left.dish.as_deref().unwrap_or(COMPOSED)),
            dish_name: Some(&left.name),
            dish_recipes: Some(&left.recipes),
        })
    }

    /// Where the form is found again as it was left, the recipe `added`
    /// picked last when one was written.
    pub(crate) fn back(&self, cx: &Cx, added: Option<&str>) -> String {
        let left = [
            ("name", self.name.as_str()),
            ("recipes", self.recipes.as_str()),
            ("add", added.unwrap_or_default()),
        ];
        match self.dish.as_deref() {
            Some(id) => href!(edit, dish_id: id).query(left).resolve(cx).to_string(),
            None => href!(super::new::blank).query(left).resolve(cx).to_string(),
        }
    }
}

/// Everything the form holds, as it was left.
#[derive(Default)]
pub(crate) struct Typed {
    name: String,
    /// The recipes whose box is ticked: those of the dish in the order they
    /// are served, then those that join it.
    recipe_ids: Vec<String>,
    /// What the other recipes are searched for.
    q: String,
    asked: Option<Asked>,
    /// The recipe that was written or imported from the form: the table
    /// may not hold it yet.
    added: Option<String>,
}

/// What composing a dish and recomposing one both take: the body of
/// `POST /v1/plats` and of `PUT /v1/plats/{id}`.
#[derive(Serialize)]
struct DishBody<'a> {
    name: &'a str,
    recipe_ids: &'a [String],
}

impl Typed {
    /// The form as its address says it was left, when it does: what it
    /// held, and the recipe that was written meanwhile, picked last.
    pub(crate) fn left(cx: &Cx) -> Option<Self> {
        let query = query_params::<LeftAs>(cx).ok()?;
        if query.name.is_none() && query.recipes.is_none() {
            return None;
        }
        let added = query.add.clone().filter(|id| !id.is_empty());
        let mut recipe_ids: Vec<String> = query
            .recipes
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect();
        recipe_ids.extend(added.clone().filter(|id| !recipe_ids.contains(id)));
        Some(Self {
            name: query.name.clone().unwrap_or_default(),
            recipe_ids,
            added,
            ..Self::default()
        })
    }

    /// The form of `dish`, as it stands.
    fn of(dish: Dish) -> Self {
        Self {
            name: dish.name,
            recipe_ids: dish.recipe_ids.0,
            ..Self::default()
        }
    }

    /// What the form posted, a recipe moved when one was asked to be.
    fn posted(fields: Vec<(String, String)>) -> Self {
        let mut typed = Self::default();
        for (name, value) in fields {
            match name.as_str() {
                "name" => typed.name = value,
                "recipe_ids" => typed.recipe_ids.push(value),
                "q" => typed.q = value,
                "search" => typed.asked = Some(Asked::Search),
                "write" => typed.asked = Some(Asked::Write),
                "import" => typed.asked = Some(Asked::Import),
                "added" => typed.added = Some(value).filter(|id| !id.is_empty()),
                "up" => typed.asked = Some(Asked::Up(value)),
                "down" => typed.asked = Some(Asked::Down(value)),
                _ => {}
            }
        }
        let ids = &mut typed.recipe_ids;
        let at = |moved: &String| ids.iter().position(|id| id == moved);
        match &typed.asked {
            Some(Asked::Up(moved)) => {
                if let Some(at) = at(moved).filter(|at| *at > 0) {
                    ids.swap(at, at - 1);
                }
            }
            Some(Asked::Down(moved)) => {
                if let Some(at) = at(moved).filter(|at| at + 1 < ids.len()) {
                    ids.swap(at, at + 1);
                }
            }
            Some(Asked::Search | Asked::Write | Asked::Import) | None => {}
        }
        typed
    }

    fn body(&self) -> DishBody<'_> {
        DishBody {
            name: &self.name,
            recipe_ids: &self.recipe_ids,
        }
    }
}

/// How a form that was posted went, when it did not send the browser on.
pub(crate) struct Again {
    typed: Typed,
    failure: Option<Failure>,
}

impl Again {
    /// A form nothing was posted of yet.
    pub(crate) fn of(typed: Typed) -> Self {
        Self {
            typed,
            failure: None,
        }
    }
}

/// Hands what the form posted to the api: a dish to compose without `id`,
/// the dish `id` to recompose with one. Once the api did it, and noted the
/// step of the tutorial when the dish is a new one, the browser is sent to
/// the dish, which shows what the api did; anything else is the form again.
pub(crate) async fn hand(
    cx: &Cx,
    id: Option<&str>,
    posted: Vec<(String, String)>,
) -> Result<Again> {
    let typed = Typed::posted(posted);
    // A recipe the dish lacks: the form is left as it is, to come back to.
    if let Some(lacking @ (Asked::Write | Asked::Import)) = &typed.asked {
        let left = Left {
            dish: id.map(str::to_owned),
            name: typed.name.clone(),
            recipes: typed.recipe_ids.join(","),
        };
        let carried = Left::carried(Some(&left));
        let then = match lacking {
            Asked::Import => href!(recipes::import::ask)
                .query(carried)
                .resolve(cx)
                .to_string(),
            _ => href!(recipes::new::blank)
                .query(carried)
                .resolve(cx)
                .to_string(),
        };
        return Err(see_other(then).into());
    }
    if typed.asked.is_some() {
        return Ok(Again::of(typed));
    }
    let language = language(cx);
    let asking = asking(cx, &language);
    let written = match id {
        Some(id) => api(cx)
            .command(asking, Method::PUT, &["plats", id], Some(&typed.body()))
            .await
            .map(|()| id.to_owned()),
        None => {
            let composed = api(cx)
                .create::<_, Composed>(asking, &["plats"], &typed.body())
                .await;
            if composed.is_ok() {
                tutorial::noted(cx, Step::Plat).await;
            }
            composed.map(|composed| composed.id)
        }
    };
    match written {
        Ok(id) => Err(see_other(href!(show, dish_id: id.as_str()).resolve(cx)).into()),
        Err(err) => Ok(Again {
            failure: Some(Failure::of(cx, err)?),
            typed,
        }),
    }
}

#[page("./{dish_id}/edit", with(Metadata::new().title(t!(dish_edit_meta_title))))]
pub async fn edit(cx: &Cx) -> Result<impl View> {
    let id = dish_id(cx);
    let Some(dish) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let typed = Typed::left(cx).unwrap_or_else(|| Typed::of(dish));

    Ok(view! {
        form(again: Again::of(typed), recomposes: Some(id.to_owned()))
    })
}

#[page(POST "./{dish_id}/edit", with(Metadata::new().title(t!(dish_edit_meta_title))))]
async fn submit(cx: &Cx, Form(posted): Form<Vec<(String, String)>>) -> Result<impl View> {
    let id = dish_id(cx);
    let again = hand(cx, Some(id), posted).await?;

    Ok(view! { form(again: again, recomposes: Some(id.to_owned())) })
}

/// A recipe as the form shows it.
struct Row {
    id: String,
    title: String,
    picture: Option<String>,
    /// What the api refused of it.
    refused: Option<String>,
    /// Whether it is the first, or the last, of those of the dish.
    first: bool,
    last: bool,
}

/// The form, as it was left when it comes back: the one that recomposes
/// the dish `recomposes`, or the one that composes a dish without.
#[component]
pub(crate) async fn form(cx: &Cx, again: Again, recomposes: Option<String>) -> Result<impl View> {
    let Again { typed, failure } = again;
    let (action, back, title): (String, String, Translation<'static>) = match recomposes.as_deref()
    {
        Some(id) => (
            href!(submit, dish_id: id).resolve(cx).to_string(),
            href!(show, dish_id: id).resolve(cx).to_string(),
            t!(dish_edit_title),
        ),
        None => (
            href!(super::new::submit).resolve(cx).to_string(),
            href!(list).resolve(cx).to_string(),
            t!(dish_new_title),
        ),
    };
    let refused = |field: &str| failure.as_ref().and_then(|failure| failure.field(field));
    let name_refused = refused("name");
    let picture =
        |file_id: Option<&str>| file_id.map(|file_id| api(cx).picture(file_id, Rendition::Listing));

    // The recipes of the dish, as they now stand. One that is no longer
    // there (it was deleted) has no row: what the api says of it is said
    // of the recipes as a whole.
    let mut known = named(cx, &typed.recipe_ids).await?;
    // The recipe written from the form a moment ago is read as the command
    // left it while the table does not hold it.
    if let Some(added) = typed.added.as_deref().filter(|id| !known.contains_key(*id)) {
        let (db, owner_id) = (db(cx), account(cx).id.as_str());
        let loaded = crate::recipes::get_own(events(cx), db, owner_id, added).await;
        if let Ok(Some(recipe)) = loaded {
            known.insert(
                recipe.id.clone(),
                RecipeRow {
                    id: recipe.id,
                    title: recipe.title,
                    prep_minutes: recipe.prep_minutes,
                    cook_minutes: recipe.cook_minutes,
                    servings: recipe.servings,
                    file_id: recipe.file_id,
                    created_at: recipe.updated_at,
                },
            );
        }
    }
    let mut recipes_refused: Vec<String> = refused("recipe_ids").into_iter().collect();
    let mut chosen = Vec::new();
    for (at, id) in typed.recipe_ids.iter().enumerate() {
        let said = refused(&format!("recipe_ids[{at}]"));
        match known.remove(id) {
            Some(recipe) => chosen.push(Row {
                picture: picture(recipe.file_id.as_deref()),
                id: recipe.id,
                title: recipe.title,
                refused: said,
                first: false,
                last: false,
            }),
            None => recipes_refused.extend(said.filter(|said| !recipes_refused.contains(said))),
        }
    }
    if let Some(row) = chosen.first_mut() {
        row.first = true;
    }
    if let Some(row) = chosen.last_mut() {
        row.last = true;
    }

    // The others: the most recent, or those the search finds. Those of the
    // dish are read with them, to be left out.
    let q = Some(typed.q.trim()).filter(|q| !q.is_empty());
    let limit = OTHERS + typed.recipe_ids.len() + 1;
    let found =
        read(crate::recipes::list_of(db(cx), &account(cx).id, q, None, limit as i64).await)?;
    let mut others: Vec<Row> = found
        .into_iter()
        .filter(|recipe| !typed.recipe_ids.contains(&recipe.id))
        .map(|recipe| Row {
            picture: picture(recipe.file_id.as_deref()),
            id: recipe.id,
            title: recipe.title,
            refused: None,
            first: false,
            last: false,
        })
        .collect();
    let more = others.len() > OTHERS;
    others.truncate(OTHERS);
    // Nothing to pick, and nothing was searched for: no recipe at all.
    let no_recipe = chosen.is_empty() && others.is_empty() && q.is_none();
    let none_chosen = chosen.is_empty();
    let none_found = others.is_empty();
    let move_button = "btn btn-quiet btn-sm";
    let row = "card flex items-center gap-3 px-3 py-2";
    let thumbnail = "size-10 shrink-0 rounded-sm object-cover";

    Ok(view! {
        <main class="page">
            <p class="text-sm"><a class="link" href=(back.as_str())>(t!(recipe_back))</a></p>
            <h1 class="h1">(title)</h1>
            <form class="mt-8 grid gap-5" method="post" action=(action) data-dish=(recomposes)>
                // What the Enter key does in a field: a search, which writes
                // nothing. A browser takes the first button of a form.
                <button
                    class="sr-only"
                    type="submit"
                    name="search"
                    value="1"
                    tabindex="-1"
                    aria-hidden="true"
                    formnovalidate=""
                ></button>
                failed(failure: failure)
                if let Some(added) = typed.added.as_deref() {
                    <input type="hidden" name="added" value=(added)>
                }
                <div>
                    <label class="label" for="dish-name">(t!(dish_name))</label>
                    <input
                        id="dish-name"
                        class="input"
                        type="text"
                        name="name"
                        value=(typed.name)
                        aria-invalid=(name_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = name_refused {
                        <p class="field-error" data-field="name">(message)</p>
                    }
                </div>

                <fieldset>
                    <legend class="h2 mt-10">(t!(dish_chosen))</legend>
                    <p class="small mt-1">(t!(dish_chosen_hint))</p>
                    for message in recipes_refused {
                        <p class="field-error" data-field="recipe_ids">(message)</p>
                    }
                    if none_chosen {
                        <p class="empty mt-4" data-chosen="none">(t!(dish_chosen_none))</p>
                    }
                    <ol class="mt-4 grid gap-2" data-rows="chosen">
                        for (at, recipe) in chosen.into_iter().enumerate() {
                            <li data-chosen=(recipe.id.as_str())>
                                <div class=(row)>
                                    <label class="flex min-w-0 flex-1 items-center gap-3">
                                        <input
                                            type="checkbox"
                                            name="recipe_ids"
                                            value=(recipe.id.as_str())
                                            checked=""
                                        >
                                        if let Some(picture) = recipe.picture {
                                            <img class=(thumbnail) src=(picture) alt="" loading="lazy">
                                        }
                                        <span class="min-w-0 wrap-break-word">(recipe.title.as_str())</span>
                                    </label>
                                    <button
                                        class=(move_button)
                                        type="submit"
                                        name="up"
                                        value=(recipe.id.as_str())
                                        aria-label=(t!(dish_move_up, title: recipe.title.as_str()))
                                        disabled=(recipe.first.then_some(""))
                                        formnovalidate=""
                                    >
                                        "↑"
                                    </button>
                                    <button
                                        class=(move_button)
                                        type="submit"
                                        name="down"
                                        value=(recipe.id.as_str())
                                        aria-label=(t!(dish_move_down, title: recipe.title.as_str()))
                                        disabled=(recipe.last.then_some(""))
                                        formnovalidate=""
                                    >
                                        "↓"
                                    </button>
                                </div>
                                if let Some(message) = recipe.refused {
                                    <p class="field-error" data-field=(format!("recipe_ids[{at}]"))>
                                        (message)
                                    </p>
                                }
                            </li>
                        }
                    </ol>
                </fieldset>

                <fieldset>
                    <legend class="h2 mt-10">(t!(dish_others))</legend>
                    if no_recipe {
                        <p class="empty mt-4" data-others="no-recipe">
                            (t!(dish_no_recipe_yet))
                        </p>
                    } else {
                        <p class="small mt-1">(t!(dish_others_hint))</p>
                        <div class="mt-4 flex gap-3">
                            <label class="sr-only" for="dish-q">(t!(recipes_search_label))</label>
                            <input
                                id="dish-q"
                                class="input"
                                type="search"
                                name="q"
                                value=(typed.q)
                                placeholder=(t!(recipes_search_label))
                            >
                            // Nothing has to be filled to search.
                            <button
                                class="btn btn-quiet"
                                type="submit"
                                name="search"
                                value="1"
                                formnovalidate=""
                            >
                                (t!(recipes_search))
                            </button>
                        </div>
                        if none_found {
                            <p class="empty mt-4" data-others="none">(t!(dish_others_none))</p>
                        }
                        <ul class="mt-4 grid gap-2 sm:grid-cols-2" data-rows="others">
                            for recipe in others {
                                <li data-other=(recipe.id.as_str())>
                                    <label class=(row)>
                                        <input type="checkbox" name="recipe_ids" value=(recipe.id.as_str())>
                                        if let Some(picture) = recipe.picture {
                                            <img class=(thumbnail) src=(picture) alt="" loading="lazy">
                                        }
                                        <span class="min-w-0 wrap-break-word">(recipe.title)</span>
                                    </label>
                                </li>
                            }
                        </ul>
                        if more {
                            <p class="small mt-3" data-others="more">
                                (t!(dish_others_more))
                            </p>
                        }
                    }
                    // A recipe the dish lacks is written or imported from
                    // here: the form is found again as it is left.
                    <p class="mt-6 flex flex-wrap items-center gap-3" data-lacking="">
                        <span class="small">(t!(dish_lacking))</span>
                        <button
                            class="btn btn-quiet btn-sm"
                            type="submit"
                            name="write"
                            value="1"
                            formnovalidate=""
                        >
                            (t!(recipes_new))
                        </button>
                        <button
                            class="btn btn-quiet btn-sm"
                            type="submit"
                            name="import"
                            value="1"
                            formnovalidate=""
                        >
                            (t!(dish_lacking_import))
                        </button>
                    </p>
                </fieldset>

                <div class="flex flex-wrap items-center gap-4 border-t border-line pt-6">
                    <button class="btn" type="submit">(t!(dish_save))</button>
                    <a class="link" href=(back.as_str())>(t!(recipe_cancel))</a>
                </div>
            </form>
        </main>
    })
}
