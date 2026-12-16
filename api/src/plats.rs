//! `/v1/plats/*`: the plats a user composes of their recipes.
//!
//! A plat is a composed dish: a name, and the recipes it is made of, in the
//! order they are served. Like them it is its owner's alone: every route
//! takes [`Session`] and acts on the plats of the user it signs in; someone
//! else's plat is answered as one that does not exist (`plat_not_found`),
//! read or written, and a plat is only ever composed of its owner's
//! recipes.
//!
//! A plat names its recipes and holds nothing of them: it answers each as
//! the recipe now stands. A recipe that is deleted leaves the plats it was
//! part of ([`subscription`]), a moment after the fact; a plat left with no
//! recipe stays, for its owner to recompose or delete.
//!
//! One plat is read from its stream, and its recipes from theirs, so it is
//! as the last command left it. The list is read from a table a
//! subscription fills from the streams, a moment behind them. The plats a
//! list of meals names ([`shown_in`]) and the recipes of a plat
//! (`recipes::summaries`) are read from the tables too, in one read
//! whatever their number, but for those a table is behind on, which are
//! read from their streams (`crate::rows`).

mod model;
mod read_model;

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use timada_core::page::Cursor;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use validator::{Validate, ValidationError};

pub use self::model::PLAT_NOT_FOUND;
pub use self::model::PlatState;
use self::model::{Composition, MAX_RECIPES};
use self::read_model::PlatRow;
pub use self::read_model::{SAGA, SUBSCRIPTION, saga, subscription};
use crate::auth::Session;
use crate::db::Db;
use crate::error::{ApiResult, Body, Params, trimmed, trimmed_opt, valid_cursor};
use crate::openapi::PLATS;
use crate::recipes::{self, RecipeSummary};
use crate::server::AppState;
use crate::together;

/// How many plats a page of the list holds when the request does not say.
const PAGE: u32 = 20;

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create, list))
        .routes(routes!(plat, edit, delete))
        .routes(routes!(add_recipe))
}

fn no_duplicate(recipe_ids: &[String]) -> Result<(), ValidationError> {
    let mut seen = HashSet::new();
    if recipe_ids.iter().all(|id| seen.insert(id)) {
        Ok(())
    } else {
        Err(ValidationError::new("duplicate"))
    }
}

/// Everything a plat is: what composing one takes, and what recomposing
/// one sets it to.
#[derive(Deserialize, Validate, ToSchema)]
struct PlatBody {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "Sunday roast")]
    name: String,
    /// The recipes it is made of, in the order they are served: recipes of
    /// the user, none twice.
    #[validate(
        length(min = 1, max = MAX_RECIPES, code = "count"),
        custom(function = "no_duplicate")
    )]
    recipe_ids: Vec<String>,
}

impl From<PlatBody> for Composition {
    fn from(body: PlatBody) -> Self {
        Self {
            name: body.name,
            recipe_ids: body.recipe_ids,
        }
    }
}

/// A plat as its owner is told of it. Moments are unix seconds.
#[derive(Clone, Serialize, ToSchema)]
pub struct Plat {
    id: String,
    name: String,
    /// The recipes it is made of, in the order they are served, each as the
    /// list of the recipes shows it.
    recipes: Vec<RecipeSummary>,
    created_at: u64,
    updated_at: u64,
}

/// A page of a user's plats.
#[derive(Serialize, ToSchema)]
struct PlatList {
    plats: Vec<Plat>,
    /// What `after` takes to read the page that follows; left out on the
    /// last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// Which of the user's plats to list.
#[derive(Deserialize, Validate, IntoParams)]
#[into_params(parameter_in = Query)]
struct Listing {
    /// Only the plats whose name this is found in, whatever the case and
    /// the accents.
    #[serde(default, deserialize_with = "trimmed_opt")]
    #[validate(length(max = 100))]
    q: Option<String>,
    /// The `next` of the page before; left out for the first page.
    #[validate(custom(function = "valid_cursor"))]
    after: Option<String>,
    /// How many plats at most, 20 when left out.
    #[validate(range(min = 1, max = 100))]
    limit: Option<u32>,
}

impl From<PlatState> for PlatRow {
    fn from(plat: PlatState) -> Self {
        Self {
            id: plat.id,
            name: plat.composition.name,
            recipe_ids: timada_core::db::Json(plat.composition.recipe_ids),
            created_at: plat.created_at as i64,
            updated_at: plat.updated_at as i64,
        }
    }
}

impl Plat {
    /// `row` as its owner is told of it, made of those of `recipes` it
    /// names: one that is not among them, deleted and not taken out of the
    /// plat yet, is left out.
    fn of(row: PlatRow, recipes: &HashMap<String, RecipeSummary>) -> Self {
        Self {
            id: row.id,
            name: row.name,
            recipes: row
                .recipe_ids
                .0
                .iter()
                .filter_map(|id| recipes.get(id).cloned())
                .collect(),
            created_at: row.created_at as u64,
            updated_at: row.updated_at as u64,
        }
    }
}

/// `plat` as its owner is told of it: with its recipes, each as its stream
/// leaves it (`recipes::summaries`).
pub async fn shown<E: evento::Executor>(
    executor: &E,
    db: &Db,
    plat: PlatState,
) -> anyhow::Result<Plat> {
    let recipe_ids = &plat.composition.recipe_ids;
    let recipes = recipes::summaries(executor, db, &plat.owner_id, recipe_ids).await?;
    Ok(Plat::of(plat.into(), &recipes))
}

/// Those of the plats `ids` that are `owner_id`'s, by id, as their streams
/// leave them: read from the rows of `db`, in one read whatever their
/// number, where the rows are as far as the streams (`crate::rows`). The
/// others, composed within the moment or without a row, are read from
/// their streams, together. One that does not exist, was deleted or is
/// someone else's is not among them. Without `db`, every one is read from
/// its stream.
async fn rows_in<E: evento::Executor>(
    executor: &E,
    db: Option<&Db>,
    owner_id: &str,
    ids: &[String],
) -> anyhow::Result<HashMap<String, PlatRow>> {
    let ids = together::distinct(ids);
    let mut plats = HashMap::new();
    if let Some(db) = db.filter(|_| !ids.is_empty()) {
        let behind = read_model::behind(executor).await?;
        let rows = read_model::plats_in(db, owner_id, &ids).await?;
        let rows = rows.into_iter().filter(|row| !behind.is(&row.id));
        plats.extend(rows.map(|row| (row.id.clone(), row)));
    }
    let mut unknown = Vec::new();
    for id in &ids {
        if !plats.contains_key(id) {
            unknown.push(found(executor, owner_id, id).boxed());
        }
    }
    let loaded = together::all(unknown).await?;
    plats.extend(
        loaded
            .into_iter()
            .flatten()
            .map(|plat| (plat.id.clone(), PlatRow::from(plat))),
    );
    Ok(plats)
}

/// Those of the plats `ids` that are `owner_id`'s, each as its owner is
/// told of it, by id: the plats and their recipes as their streams leave
/// them, read from the tables of `db` where they are as far.
pub async fn shown_in<E: evento::Executor>(
    executor: &E,
    db: &Db,
    owner_id: &str,
    ids: &[String],
) -> anyhow::Result<HashMap<String, Plat>> {
    let rows = rows_in(executor, Some(db), owner_id, ids).await?;
    let recipe_ids: Vec<String> = rows
        .values()
        .flat_map(|row| row.recipe_ids.0.iter().cloned())
        .collect();
    let recipes = recipes::summaries(executor, db, owner_id, &recipe_ids).await?;
    Ok(rows
        .into_iter()
        .map(|(id, row)| (id, Plat::of(row, &recipes)))
        .collect())
}

/// The ids of the recipes each of the plats `ids` is made of, in the order
/// they are served, for those that are `owner_id`'s: read as [`shown_in`]
/// reads the plats, or from their streams alone without `db`.
pub async fn recipe_ids_in<E: evento::Executor>(
    executor: &E,
    db: Option<&Db>,
    owner_id: &str,
    ids: &[String],
) -> anyhow::Result<HashMap<String, Vec<String>>> {
    let rows = rows_in(executor, db, owner_id, ids).await?;
    Ok(rows
        .into_iter()
        .map(|(id, row)| (id, row.recipe_ids.0))
        .collect())
}

/// The plat `id` as its stream leaves it, when it is one of `owner_id`'s:
/// `None` for one that does not exist, was deleted or is someone else's.
pub async fn found<E: evento::Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> anyhow::Result<Option<PlatState>> {
    let plat = model::load(executor, id).await?;
    Ok(plat.filter(|plat| !plat.deleted && plat.owner_id == owner_id))
}

/// Whose the plat `id` is, or was when it was deleted; `None` for one that
/// was never composed.
pub async fn owner_of<E: evento::Executor>(
    executor: &E,
    id: &str,
) -> anyhow::Result<Option<String>> {
    let plat = model::load(executor, id).await?;
    Ok(plat.map(|plat| plat.owner_id))
}

/// Every plat of `owner_id` this node's list knows, each with the ids of
/// its recipes, in no order: one just composed is there a moment later.
pub async fn composed_by(db: &Db, owner_id: &str) -> anyhow::Result<Vec<(String, Vec<String>)>> {
    let plats = read_model::composed_by(db, owner_id).await?;
    Ok(plats
        .into_iter()
        .map(|plat| (plat.id, plat.recipe_ids.0))
        .collect())
}

/// Whose the plat `id` is, `None` for one that does not exist or was
/// deleted; this node's list knows the plat from then on ([`composed_by`]),
/// without the moment it otherwise takes.
pub async fn noted<E: evento::Executor>(
    executor: &E,
    db: &Db,
    id: &str,
) -> anyhow::Result<Option<String>> {
    read_model::noted(executor, db, id).await
}

/// The recipes the plats of `owner_id` are made of, each once, as this
/// node's list knows the plats.
pub async fn held_by(db: &Db, owner_id: &str) -> anyhow::Result<Vec<String>> {
    let plats = read_model::composed_by(db, owner_id).await?;
    let held: HashSet<String> = plats
        .into_iter()
        .flat_map(|plat| plat.recipe_ids.0)
        .collect();
    Ok(held.into_iter().collect())
}

/// A plat as a recipe it is made of names it.
#[derive(Serialize, ToSchema)]
pub struct PlatName {
    id: String,
    name: String,
}

/// The plats of `owner_id` that are made of the recipe `recipe_id`, the
/// oldest first, as this node's list knows them: a plat just composed or
/// recomposed is there a moment later.
pub async fn holding(db: &Db, owner_id: &str, recipe_id: &str) -> anyhow::Result<Vec<PlatName>> {
    // A user has a few dozen plats: all of theirs are looked at.
    let plats = read_model::named_by(db, owner_id).await?;
    Ok(plats
        .into_iter()
        .filter(|plat| plat.recipe_ids.0.iter().any(|id| id == recipe_id))
        .map(|plat| PlatName {
            id: plat.id,
            name: plat.name,
        })
        .collect())
}

/// Deletes the plat `id` for good when it is one of `owner_id`, whose
/// account was deleted. Any other writes nothing.
pub async fn delete_owned<E: evento::Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> anyhow::Result<()> {
    model::delete_owned(executor, owner_id, id).await
}

/// Composes a plat of recipes of the user
///
/// Refused with `validation_failed` when one of `recipe_ids` is not a
/// recipe of the user: its field says `recipe_not_found`.
#[utoipa::path(
    post,
    path = "/plats",
    tag = PLATS,
    security(("session" = [])),
    request_body = PlatBody,
    responses((status = CREATED, description = "The plat is composed", body = Plat))
)]
async fn create(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<PlatBody>,
) -> ApiResult<(StatusCode, Json<Plat>)> {
    let owner_id = &session.user.id;
    let (id, recipes) = model::create(&state.executor, owner_id, form.into()).await?;
    // Read for its moments alone: its recipes are as the command found
    // them.
    let plat = model::load_own(&state.executor, owner_id, &id).await?;
    let recipes = recipes
        .into_iter()
        .map(|recipe| (recipe.id.clone(), recipe))
        .collect();
    Ok((StatusCode::CREATED, Json(Plat::of(plat.into(), &recipes))))
}

/// The plats of the user, the most recent first
///
/// A page at a time: `next` is what `after` takes to read the following
/// one. With `q`, only the plats it is found in the name of. A plat just
/// composed, recomposed or deleted is in the list a moment later, and so
/// is what changed in its recipes.
#[utoipa::path(
    get,
    path = "/plats",
    tag = PLATS,
    security(("session" = [])),
    params(Listing),
    responses((status = OK, body = PlatList))
)]
async fn list(
    State(state): State<AppState>,
    session: Session,
    Params(listing): Params<Listing>,
) -> ApiResult<Json<PlatList>> {
    let limit = listing.limit.unwrap_or(PAGE) as usize;
    let after = listing.after.as_deref().and_then(Cursor::parse);
    // One more than shown: whether there is a page beyond.
    let mut rows = read_model::plats_of(
        &state.db,
        &session.user.id,
        listing.q.as_deref(),
        after.as_ref(),
        limit as i64 + 1,
    )
    .await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = rows.last().filter(|_| more).map(|row| row.cursor().param());

    // The recipes of the whole page at once, as the list of the recipes
    // knows them.
    let recipe_ids: HashSet<&String> = rows.iter().flat_map(|row| &row.recipe_ids.0).collect();
    let recipe_ids: Vec<String> = recipe_ids.into_iter().cloned().collect();
    let recipes: HashMap<String, RecipeSummary> =
        recipes::listed(&state.db, &session.user.id, &recipe_ids)
            .await?
            .into_iter()
            .map(|recipe| (recipe.id.clone(), recipe))
            .collect();
    let plats = rows
        .into_iter()
        .map(|row| Plat::of(row, &recipes))
        .collect();
    Ok(Json(PlatList { plats, next }))
}

/// A plat of the user
#[utoipa::path(
    get,
    path = "/plats/{id}",
    tag = PLATS,
    security(("session" = [])),
    params(("id" = String, Path, description = "The plat's id")),
    responses((status = OK, body = Plat))
)]
async fn plat(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<Json<Plat>> {
    let reads = state.reads();
    let plat = model::load_own(&reads, &session.user.id, &id).await?;
    Ok(Json(shown(&reads, &state.db, plat).await?))
}

/// Recomposes a plat of the user
///
/// The plat is set to what the body says, as a whole: its name, and its
/// recipes in the order given. Refused as composing one is.
#[utoipa::path(
    put,
    path = "/plats/{id}",
    tag = PLATS,
    security(("session" = [])),
    params(("id" = String, Path, description = "The plat's id")),
    request_body = PlatBody,
    responses((status = NO_CONTENT, description = "The plat is recomposed"))
)]
async fn edit(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(form): Body<PlatBody>,
) -> ApiResult<StatusCode> {
    model::edit(&state.executor, &session.user.id, &id, form.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A recipe to add to a plat.
#[derive(Deserialize, Validate, ToSchema)]
struct AddedRecipe {
    /// A recipe of the user.
    #[validate(length(min = 1))]
    recipe_id: String,
}

/// Adds a recipe of the user to one of their plats
///
/// The recipe is served last. Adding one the plat is already made of
/// changes nothing, and is answered the same. Refused with
/// `validation_failed` when `recipe_id` is not a recipe of the user
/// (`recipe_not_found`) or when the plat is made of as many recipes as it
/// may be (`too_many`).
#[utoipa::path(
    post,
    path = "/plats/{id}/recipes",
    tag = PLATS,
    security(("session" = [])),
    params(("id" = String, Path, description = "The plat's id")),
    request_body = AddedRecipe,
    responses((status = NO_CONTENT, description = "The plat is made of the recipe"))
)]
async fn add_recipe(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(added): Body<AddedRecipe>,
) -> ApiResult<StatusCode> {
    model::add_recipe(&state.executor, &session.user.id, &id, &added.recipe_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes a plat of the user
///
/// The recipes it was made of stay.
#[utoipa::path(
    delete,
    path = "/plats/{id}",
    tag = PLATS,
    security(("session" = [])),
    params(("id" = String, Path, description = "The plat's id")),
    responses((status = NO_CONTENT, description = "The plat is deleted"))
)]
async fn delete(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    model::delete(&state.executor, &session.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
