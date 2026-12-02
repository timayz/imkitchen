//! `/recipes`: every recipe, searched by title or by ingredient, and
//! `/recipes/{recipe_id}`: one of them, all it says, and the button that
//! deletes it.

use topcoat::{
    Result,
    context::Cx,
    router::{error::not_found, href, page, path_param, query_params},
    view::{View, view},
};

use super::images::{self, image_id};
use super::users::{self, user_id};
use super::{DONE, act_for_good, done, fresh, not_done, notice, pager, read, search, token, when};
use crate::app::{api, db, events};
use crate::listing::{PAGE_SIZE, Pages, searched};
use crate::recipes::Ingredient;

path_param!(pub recipe_id);

#[query_params]
struct Query {
    q: Option<String>,
    page: Option<u32>,
    /// What was just done to a recipe.
    done: Option<String>,
    /// The recipe that was just deleted, which the table may hold a moment
    /// longer: the list leaves it out.
    gone: Option<String>,
}

#[page]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let query = query_params::<Query>(cx).ok();
    let q = searched(query.and_then(|query| query.q.as_deref()));
    let deleted = query.is_some_and(|query| query.done.as_deref() == Some("deleted"));
    let gone = query.and_then(|query| query.gone.as_deref());
    let pages = Pages::new(
        query.and_then(|query| query.page),
        read(crate::recipes::count(db, q).await)?,
    );
    let mut recipes = read(crate::recipes::list(db, q, pages.offset(), PAGE_SIZE).await)?;
    recipes.retain(|recipe| Some(recipe.id.as_str()) != gone);
    let owners = recipes.iter().map(|recipe| recipe.owner_id.as_str());
    let owners = read(crate::users::names(db, owners).await)?;
    let at = |page: u32| {
        href!(list)
            .query([("q", q.unwrap_or_default())])
            .query([("page", page)])
            .resolve(cx)
    };
    let (previous, next) = (pages.previous().map(at), pages.next().map(at));

    Ok(view! {
        <main class="page">
            <h1 class="h1">"Recipes"</h1>
            if deleted {
                notice(what: "deleted", message: "The recipe is deleted.")
            }
            search(
                action: href!(list).resolve(cx),
                q: q.unwrap_or_default().to_owned(),
                label: "Title or ingredient",
                kept: Vec::new(),
            )
            <div class="table-scroll mt-6">
                <table class="table">
                    <thead>
                        <tr>
                            <th>"Title"</th>
                            <th>"Of"</th>
                            <th>"Picture"</th>
                            <th>"Written"</th>
                        </tr>
                    </thead>
                    <tbody>
                        for recipe in &recipes {
                            <tr data-recipe=(recipe.id.as_str())>
                                <td>
                                    <a class="link" href=(href!(show, recipe_id: recipe.id.as_str()))>
                                        (recipe.title.as_str())
                                    </a>
                                </td>
                                <td>
                                    <a class="link" href=(href!(users::show, user_id: recipe.owner_id.as_str()))>
                                        (owners.get(&recipe.owner_id).map_or(recipe.owner_id.as_str(), String::as_str))
                                    </a>
                                </td>
                                <td>(if recipe.file_id.is_some() { "Yes" } else { "" })</td>
                                <td>(when(recipe.created_at))</td>
                            </tr>
                        }
                    </tbody>
                </table>
            </div>
            if recipes.is_empty() {
                <p class="empty mt-6" data-empty="">"No recipe is found."</p>
            }
            pager(pages: pages, previous: previous, next: next)
        </main>
    })
}

/// An ingredient as a recipe writes it: "200 g flour", "2 eggs", "salt",
/// and what it says of it after: "1 onion (finely chopped)".
fn line(ingredient: &Ingredient) -> String {
    [
        ingredient.quantity.map(|quantity| quantity.to_string()),
        ingredient.unit.clone(),
        Some(ingredient.name.clone()),
        ingredient.note.as_ref().map(|note| format!("({note})")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

#[page("./{recipe_id}")]
pub async fn show(cx: &Cx) -> Result<impl View> {
    let (db, id) = (db(cx), recipe_id(cx));
    let recipe = fresh(
        cx,
        crate::recipes::get(events(cx), db, id),
        crate::recipes::row(db, id),
    )
    .await?;
    let Some(recipe) = recipe else {
        return Err(not_found().into());
    };
    let owner = read(crate::users::get(db, &recipe.owner_id).await)?;
    let owner = owner.map_or(recipe.owner_id.clone(), |owner| owner.label);
    let import = read(crate::imports::of_recipe(db, &recipe.id).await)?;
    let picture = recipe
        .file_id
        .as_deref()
        .and_then(|file_id| api(cx).picture(file_id));

    Ok(view! {
        <main class="page" data-recipe=(recipe.id.as_str())>
            <p class="text-sm"><a class="link" href=(href!(list))>"Recipes"</a></p>
            <h1 class="h1">(recipe.title.as_str())</h1>
            <dl class="facts mt-6">
                <div>
                    <dt>"Of"</dt>
                    <dd>
                        <a class="link" href=(href!(users::show, user_id: recipe.owner_id.as_str()))>
                            (owner)
                        </a>
                    </dd>
                </div>
                <div><dt>"Serves"</dt><dd>(recipe.servings)</dd></div>
                <div>
                    <dt>"Preparation"</dt>
                    <dd>(recipe.prep_minutes) " min"</dd>
                </div>
                <div><dt>"Cooking"</dt><dd>(recipe.cook_minutes) " min"</dd></div>
                <div><dt>"Written"</dt><dd>(when(recipe.created_at))</dd></div>
                <div><dt>"Changed"</dt><dd>(when(recipe.updated_at))</dd></div>
                if let Some(import) = &import {
                    <div class="sm:col-span-2">
                        <dt>"Imported from"</dt>
                        <dd class="break-all" data-imported-from=(import.host.as_str())>
                            <a class="link" href=(import.url.as_str()) rel="noreferrer noopener">
                                (import.url.as_str())
                            </a>
                        </dd>
                    </div>
                }
                if let Some(image_id) = &recipe.image_id {
                    <div class="sm:col-span-2">
                        <dt>"Picture"</dt>
                        <dd>
                            <a class="link" href=(href!(images::show, image_id: image_id.as_str()))>
                                if let Some(picture) = &picture {
                                    <img class="mt-1 max-h-48 rounded-lg" src=(picture.as_str()) alt="" loading="lazy">
                                } else {
                                    "See the picture"
                                }
                            </a>
                        </dd>
                    </div>
                }
            </dl>
            if !recipe.description.is_empty() {
                <p class="mt-6 whitespace-pre-line text-ink-muted">(recipe.description.as_str())</p>
            }

            <div class="mt-4 flex flex-wrap items-start gap-3 text-sm">
                act_for_good(
                    action: href!(delete, recipe_id: recipe.id.as_str()).resolve(cx),
                    what: "delete",
                    label: "Delete the recipe",
                    warning: "The recipe is gone for good, for its owner too: it leaves their plats and their list, and its pictures go unless another recipe shows them.",
                )
            </div>

            <h2 class="h2 mt-10">"Ingredients"</h2>
            <ul class="mt-4 list-disc pl-6 text-sm" data-ingredients=(recipe.ingredients.0.len())>
                for ingredient in &recipe.ingredients.0 {
                    <li>(line(ingredient))</li>
                }
            </ul>

            <h2 class="h2 mt-10">"Steps"</h2>
            <ol class="mt-4 list-decimal pl-6 text-sm" data-instructions=(recipe.instructions.0.len())>
                for step in &recipe.instructions.0 {
                    <li class="mt-1 whitespace-pre-line">
                        (step.text.as_str())
                        if let Some(minutes) = step.timer_minutes {
                            <span class="ml-2 text-ink-muted" data-timer=(minutes)>(format!("{minutes} min"))</span>
                        }
                        if let Some(image_id) = &step.image_id {
                            <a class="link block" href=(href!(images::show, image_id: image_id.as_str())) data-step-picture=(image_id.as_str())>
                                if let Some(picture) = step.file_id.as_deref().and_then(|file_id| api(cx).picture(file_id)) {
                                    <img class="mt-1 max-h-32 rounded-lg" src=(picture) alt="" loading="lazy">
                                } else {
                                    "See the picture"
                                }
                            </a>
                        }
                    </li>
                }
            </ol>
        </main>
    })
}

/// Deletes the recipe, and sends the browser to the list, which leaves it
/// out while its row is still there.
#[page(POST "./{recipe_id}/delete")]
async fn delete(cx: &Cx) -> Result<impl View> {
    let id = recipe_id(cx);
    let outcome = api(cx).delete_recipe(&token(cx)?, id).await;
    let then = href!(list)
        .query([(DONE, "deleted")])
        .query([("gone", id)])
        .resolve(cx);
    let failure = done(cx, outcome, then)?;
    Ok(view! { not_done(failure: failure, back: href!(show, recipe_id: id).resolve(cx)) })
}
