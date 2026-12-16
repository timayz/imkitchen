//! `/images`: the pictures of the recipes, all that are used or only those
//! several recipes share, and `/images/{image_id}`: one of them, the
//! recipes that show it and the button that takes it off them all.

use topcoat::{
    Result,
    context::Cx,
    router::{error::not_found, href, page, path_param, query_params},
    view::{View, class, view},
};

use super::recipes::{self, recipe_id};
use super::users::{self, user_id};
use super::{DONE, act_for_good, done, fresh, not_done, notice, pager, read, token, when};
use crate::app::{api, db, events};
use crate::listing::{PAGE_SIZE, Pages};

/// How many recipes the page of a picture lists.
const RECIPES_SHOWN: i64 = 200;

path_param!(pub image_id);

#[query_params]
struct Query {
    /// Only the pictures used more than once.
    shared: Option<String>,
    page: Option<u32>,
    /// What was just done to a picture.
    done: Option<String>,
}

/// A weight in bytes, as a person reads it.
fn weight(bytes: i64) -> String {
    if bytes < 1024 * 1024 {
        format!("{} kB", (bytes + 1023) / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[page]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let query = query_params::<Query>(cx).ok();
    let shared = query.is_some_and(|query| query.shared.is_some());
    let removed = query.is_some_and(|query| query.done.as_deref() == Some("removed"));
    let pages = Pages::new(
        query.and_then(|query| query.page),
        read(crate::images::count(db, shared).await)?,
    );
    let images = read(crate::images::list(db, shared, pages.offset(), PAGE_SIZE).await)?;
    let listed = |shared: bool| shared.then_some(("shared", "1".to_owned()));
    let at = |page: u32| {
        let pairs: Vec<_> = listed(shared)
            .into_iter()
            .chain([("page", page.to_string())])
            .collect();
        href!(list).query(pairs).resolve(cx)
    };
    let (previous, next) = (pages.previous().map(at), pages.next().map(at));

    Ok(view! {
        <main class="page">
            <h1 class="h1">"Pictures"</h1>
            <p class="mt-2 text-ink-muted">
                "A picture is stored once however many recipes show it."
            </p>
            if removed {
                notice(
                    what: "removed",
                    message: "The picture is taken off the recipes that showed it. It leaves this list once its files are deleted.",
                )
            }
            <nav class="mt-6 flex flex-wrap gap-2 text-sm" aria-label="Which pictures">
                <a
                    class=(class!("tab", "tab-current" if !shared))
                    href=(href!(list))
                >
                    "All"
                </a>
                <a
                    class=(class!("tab", "tab-current" if shared))
                    href=(href!(list).query([("shared", "1")]))
                >
                    "Shared"
                </a>
            </nav>
            <div class="table-scroll mt-4">
                <table class="table">
                    <thead>
                        <tr>
                            <th>"Picture"</th>
                            <th>"Uses"</th>
                            <th>"Size"</th>
                            <th>"Weight"</th>
                            <th>"Stored"</th>
                        </tr>
                    </thead>
                    <tbody>
                        for image in &images {
                            <tr data-image=(image.image_id.as_str()) data-uses=(image.uses)>
                                <td>
                                    <a class="link" href=(href!(show, image_id: image.image_id.as_str()))>
                                        if let Some(picture) = api(cx).picture(&image.file_id) {
                                            <img class="size-16 rounded-sm object-cover" src=(picture) alt="" loading="lazy">
                                        } else {
                                            (image.image_id.get(..12).unwrap_or(&image.image_id))
                                        }
                                    </a>
                                </td>
                                <td>(image.uses)</td>
                                <td>(image.width) " × " (image.height)</td>
                                <td>(weight(image.bytes))</td>
                                <td>(when(image.stored_at))</td>
                            </tr>
                        }
                    </tbody>
                </table>
            </div>
            if images.is_empty() {
                <p class="empty mt-6" data-empty="">"No picture is found."</p>
            }
            pager(pages: pages, previous: previous, next: next)
        </main>
    })
}

#[page("./{image_id}")]
pub async fn show(cx: &Cx) -> Result<impl View> {
    let (db, id) = (db(cx), image_id(cx));
    let image = fresh(
        cx,
        crate::images::get(events(cx), db, id),
        crate::images::row(db, id),
    )
    .await?;
    let Some(image) = image else {
        return Err(not_found().into());
    };
    let shown_by = read(crate::recipes::showing(db, &image.image_id, RECIPES_SHOWN).await)?;
    let owners = shown_by.iter().map(|recipe| recipe.owner_id.as_str());
    let owners = read(crate::users::names(db, owners).await)?;

    Ok(view! {
        <main class="page" data-image=(image.image_id.as_str())>
            <p class="text-sm"><a class="link" href=(href!(list))>"Pictures"</a></p>
            <h1 class="h1">"Picture"</h1>
            if let Some(picture) = api(cx).picture(&image.file_id) {
                <img class="mt-6 max-h-80 rounded-lg" src=(picture) alt="" loading="lazy">
            }
            <dl class="facts mt-6">
                <div><dt>"Uses"</dt><dd data-uses=(image.uses)>(image.uses)</dd></div>
                <div><dt>"Size"</dt><dd>(image.width) " × " (image.height)</dd></div>
                <div><dt>"Weight"</dt><dd>(weight(image.bytes))</dd></div>
                <div><dt>"Stored"</dt><dd>(when(image.stored_at))</dd></div>
                <div class="sm:col-span-2">
                    <dt>"SHA-256"</dt>
                    <dd class="break-all">(image.image_id.as_str())</dd>
                </div>
            </dl>

            <div class="mt-4 flex flex-wrap items-start gap-3 text-sm">
                act_for_good(
                    action: href!(remove, image_id: image.image_id.as_str()).resolve(cx),
                    what: "remove",
                    label: "Take it off the recipes",
                    warning: "Every recipe and every step that shows this picture is left without one, and its files are deleted. The recipes stay. Nothing keeps someone from giving the same picture to a recipe again.",
                )
            </div>

            <h2 class="h2 mt-10">"Shown by"</h2>
            if shown_by.is_empty() {
                <p class="mt-4 text-sm text-ink-muted">"No recipe."</p>
            } else {
                <ul class="mt-4 grid gap-1 text-sm" data-shown-by=(shown_by.len())>
                    for recipe in &shown_by {
                        <li>
                            <a class="link" href=(href!(recipes::show, recipe_id: recipe.id.as_str()))>
                                (recipe.title.as_str())
                            </a>
                            " of "
                            <a class="link" href=(href!(users::show, user_id: recipe.owner_id.as_str()))>
                                (owners.get(&recipe.owner_id).map_or(recipe.owner_id.as_str(), String::as_str))
                            </a>
                        </li>
                    }
                </ul>
            }
        </main>
    })
}

/// Takes the picture off every recipe that shows it, and sends the browser
/// to the list. The recipes are said to show it no more a moment later.
#[page(POST "./{image_id}/remove")]
async fn remove(cx: &Cx) -> Result<impl View> {
    let id = image_id(cx);
    let outcome = api(cx).delete_image(&token(cx)?, id).await;
    let then = href!(list).query([(DONE, "removed")]).resolve(cx);
    let failure = done(cx, outcome, then)?;

    Ok(view! { not_done(failure: failure, back: href!(show, image_id: id).resolve(cx)) })
}
