//! `/v1/recipes/*`: a user's own recipes.
//!
//! A recipe is its owner's alone: there is no sharing, no chef and no public
//! profile. Every route takes [`Session`] and acts on the recipes of the
//! user it signs in; someone else's recipe is answered as one that does not
//! exist (`recipe_not_found`), read or written.
//!
//! A recipe is written by hand or imported from a page of the web
//! ([`import`]); once it is there, nothing tells the two apart.
//!
//! A recipe may show a picture: the one its owner uploads
//! (`PUT /v1/recipes/{id}/image`), or the one of the page it was imported
//! from. The picture is kept by `crate::images`, once however many recipes
//! show it; the recipe names the use it makes of it.
//!
//! Each of its steps may show a picture too, kept the same way: uploaded
//! for the step at a place (`PUT /v1/recipes/{id}/instructions/{index}/image`)
//! or imported with it. A rewrite says every step again, so a step keeps
//! its picture by naming it (`image_id`).
//!
//! One recipe is read from its stream, so it is as the last command left
//! it. The list is read from a table a subscription fills from the streams
//! ([`subscription`]), a moment behind them. What a plat, a list or the
//! groceries read of many recipes at once ([`summaries`], [`taken`]) is
//! read from that table too, in one read whatever their number, but for
//! the recipes it is behind on, which are read from their streams
//! (`crate::rows`): they are as their last command left them.

mod import;
mod model;
mod read_model;

use std::collections::HashMap;

use axum::Json;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use futures_util::FutureExt;
use imkitchen_aggregates::image::RecipeImage;
use serde::{Deserialize, Serialize};
use timada_core::Rendition;
use timada_core::page::Cursor;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;
use validator::Validate;

use self::import::valid_page_url;
pub use self::import::{NO_RECIPE_ON_PAGE, PAGE_UNREACHABLE, PageError, Pages, Web};
use self::model::{Content, RecipeState};
pub use self::model::{INSTRUCTION_NOT_FOUND, RECIPE_NOT_FOUND};
use self::read_model::RecipeRow;
pub use self::read_model::{SUBSCRIPTION, subscription};
use crate::auth::Session;
use crate::db::Db;
use crate::error::{
    ApiError, ApiResult, Body, Params, or_default, trimmed, trimmed_opt, valid_cursor,
};
use crate::images::{self, IMAGE_TOO_LARGE, MAX_IMAGE_BYTES};
use crate::openapi::RECIPES;
use crate::plats::{self, PlatName};
use crate::server::AppState;
use crate::together::{self, distinct};

/// How many recipes a page of the list holds when the request does not say.
const PAGE: u32 = 20;

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create, list))
        // A page sent along weighs more than a body usually may; twice
        // what it holds, for what JSON adds to it.
        .routes(routes!(import).layer(DefaultBodyLimit::max(2 * import::PAGE_MAX)))
        .routes(routes!(recipe, edit, delete))
        // A picture is read to its own bound, which says so in the words
        // of a refusal.
        .routes(routes!(set_image, remove_image).layer(DefaultBodyLimit::disable()))
        .routes(routes!(set_step_image, remove_step_image).layer(DefaultBodyLimit::disable()))
}

/// The recipes' pictures a recipe showed and let go of, for
/// `crate::images` to give back.
pub async fn images_let_go<E: evento::Executor>(
    executor: &E,
    recipe_id: &str,
) -> anyhow::Result<Vec<RecipeImage>> {
    let recipe = model::load(executor, recipe_id).await?;
    Ok(recipe.map(|recipe| recipe.let_go).unwrap_or_default())
}

/// The recipe `id` as a list shows it, when it is one of `owner_id`'s:
/// `None` for one that does not exist, was deleted or is someone else's.
pub async fn own<E: evento::Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> anyhow::Result<Option<RecipeSummary>> {
    let recipe = model::load(executor, id).await?;
    Ok(recipe
        .filter(|recipe| !recipe.deleted && recipe.owner_id == owner_id)
        .map(RecipeSummary::from))
}

/// Whose the recipe `id` is, or was when it was deleted; `None` for one
/// that was never written.
pub async fn owner_of<E: evento::Executor>(
    executor: &E,
    id: &str,
) -> anyhow::Result<Option<String>> {
    let recipe = model::load(executor, id).await?;
    Ok(recipe.map(|recipe| recipe.owner_id))
}

/// Those of the recipes `ids` that are `owner_id`'s, each as a list shows
/// it, by id, as their streams leave them: read from the rows of `db`, in
/// one read whatever their number, where the rows are as far as the
/// streams (`crate::rows`). The others, written within the moment or
/// without a row, are read from their streams, together. One that does not
/// exist, was deleted or is someone else's is not among them.
pub async fn summaries<E: evento::Executor>(
    executor: &E,
    db: &Db,
    owner_id: &str,
    ids: &[String],
) -> anyhow::Result<HashMap<String, RecipeSummary>> {
    let ids = distinct(ids);
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let behind = read_model::behind(executor).await?;
    let rows = read_model::recipes_in(db, owner_id, &ids).await?;
    let mut recipes: HashMap<String, RecipeSummary> = rows
        .into_iter()
        .filter(|row| !behind.is(&row.id))
        .map(|row| (row.id.clone(), RecipeSummary::from(row)))
        .collect();
    let mut unknown = Vec::new();
    for id in &ids {
        if !recipes.contains_key(id) {
            unknown.push(own(executor, owner_id, id).boxed());
        }
    }
    let loaded = together::all(unknown).await?;
    recipes.extend(
        loaded
            .into_iter()
            .flatten()
            .map(|recipe| (recipe.id.clone(), recipe)),
    );
    Ok(recipes)
}

/// What a recipe takes, and how many people that feeds.
pub struct Taken {
    pub ingredients: Vec<imkitchen_aggregates::recipe::Ingredient>,
    pub servings: u32,
}

/// What those of the recipes `ids` that are `owner_id`'s take, by id, as
/// their streams leave them: read as [`summaries`] reads them, from the
/// rows of `db` where they are as far as the streams. Without `db`, every
/// one is read from its stream.
pub async fn taken<E: evento::Executor>(
    executor: &E,
    db: Option<&Db>,
    owner_id: &str,
    ids: &[String],
) -> anyhow::Result<HashMap<String, Taken>> {
    let ids = distinct(ids);
    let mut recipes = HashMap::new();
    if let Some(db) = db.filter(|_| !ids.is_empty()) {
        let behind = read_model::behind(executor).await?;
        let rows = read_model::taken_in(db, owner_id, &ids).await?;
        recipes.extend(
            rows.into_iter()
                .filter(|row| !behind.is(&row.id))
                .map(|row| {
                    let taken = Taken {
                        ingredients: row.ingredients,
                        servings: row.servings,
                    };
                    (row.id, taken)
                }),
        );
    }
    let mut unknown = Vec::new();
    for id in &ids {
        if !recipes.contains_key(id) {
            unknown.push(model::load(executor, id).boxed());
        }
    }
    let loaded = together::all(unknown).await?.into_iter().flatten();
    let own = loaded.filter(|recipe| !recipe.deleted && recipe.owner_id == owner_id);
    recipes.extend(own.map(|recipe| {
        let taken = Taken {
            ingredients: recipe.content.ingredients,
            servings: recipe.content.servings,
        };
        (recipe.id, taken)
    }));
    Ok(recipes)
}

/// Those of the recipes `ids` that are `owner_id`'s and this node's list
/// knows, in no order: one just written is there a moment later, one
/// deleted is not.
pub async fn listed(db: &Db, owner_id: &str, ids: &[String]) -> anyhow::Result<Vec<RecipeSummary>> {
    let rows = read_model::recipes_in(db, owner_id, ids).await?;
    Ok(rows.into_iter().map(RecipeSummary::from).collect())
}

/// The ids of every recipe of `owner_id` this node's list knows, in no
/// order: one just written is there a moment later.
pub async fn ids_of(db: &Db, owner_id: &str) -> anyhow::Result<Vec<String>> {
    read_model::ids_of(db, owner_id).await
}

/// Whose the recipe `id` is, `None` for one that does not exist or was
/// deleted; this node's list knows the recipe from then on ([`ids_of`]),
/// without the moment it otherwise takes.
pub async fn noted<E: evento::Executor>(
    executor: &E,
    db: &Db,
    id: &str,
) -> anyhow::Result<Option<String>> {
    read_model::noted(executor, db, id).await
}

/// Deletes the recipe `id` for good when it is one of `owner_id`, whose
/// account was deleted: its picture is let go of as when its owner deletes
/// it. Any other writes nothing.
pub async fn delete_owned<E: evento::Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> anyhow::Result<()> {
    model::delete_owned(executor, owner_id, id).await
}

/// Deletes the recipe `id` for good, whoever's it is: an administrator's
/// to do. One that does not exist or was deleted is refused
/// (`recipe_not_found`).
pub async fn remove<E: evento::Executor>(executor: &E, id: &str) -> ApiResult<()> {
    model::remove(executor, id).await
}

/// Takes the picture `image_id` off every recipe this node's list knows to
/// show it, itself or on one of its steps, whoever's they are: an
/// administrator's to do. A recipe given
/// the picture a moment ago is not among them yet, and one that changed
/// picture or was deleted meanwhile is left as it is.
pub async fn remove_image_shown<E: evento::Executor>(
    executor: &E,
    db: &Db,
    image_id: &str,
) -> ApiResult<()> {
    for id in read_model::showing(db, image_id).await? {
        match model::remove_image_shown(executor, &id, image_id).await {
            Err(ApiError::Refused(StatusCode::NOT_FOUND, _)) => {}
            done => done?,
        }
    }
    Ok(())
}

/// One size of a picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ImageFile {
    /// Its address, from the root of the api. It never changes: another
    /// picture is another address.
    #[schema(example = "/v1/images/400/01JDQ0B6V5K1X5C3E8W4T9Z2YH.webp")]
    url: String,
    width: u32,
    height: u32,
}

/// The picture a recipe or one of its steps shows, in the two sizes it is
/// kept in: neither is larger than what was given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Image {
    /// For lists and cards: 400 pixels on its longest side at most.
    small: ImageFile,
    /// For the recipe itself: 1200 pixels on its longest side at most.
    large: ImageFile,
}

impl From<&RecipeImage> for Image {
    fn from(image: &RecipeImage) -> Self {
        let file = |rendition: Rendition| {
            let file = image.picture.rendition(rendition);
            ImageFile {
                url: images::path(rendition.dir(), &image.file_id),
                width: file.width,
                height: file.height,
            }
        };
        Self {
            small: file(Rendition::Listing),
            large: file(Rendition::Page),
        }
    }
}

/// What a recipe takes of one thing.
#[derive(Serialize, Deserialize, Validate, ToSchema)]
struct Ingredient {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "flour")]
    name: String,
    /// How much of it, in `unit`. Left out when the recipe does not say
    /// ("salt").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[validate(range(min = 0.001, max = 1000000.0))]
    #[schema(example = 250)]
    quantity: Option<f64>,
    /// What `quantity` counts ("g", "tbsp"). Left out for the thing itself
    /// ("2 eggs").
    #[serde(
        default,
        deserialize_with = "trimmed_opt",
        skip_serializing_if = "Option::is_none"
    )]
    #[validate(length(max = 32))]
    #[schema(example = "g")]
    unit: Option<String>,
    /// What is said of it beside its name: how it is prepared ("finely
    /// chopped"), what it may be replaced by. Shown next to it, and no part
    /// of what the groceries know it by. Left out when nothing is.
    #[serde(
        default,
        deserialize_with = "trimmed_opt",
        skip_serializing_if = "Option::is_none"
    )]
    #[validate(length(max = 200))]
    #[schema(example = "sifted")]
    note: Option<String>,
}

/// One step of a recipe.
#[derive(Serialize, Deserialize, Validate, ToSchema)]
struct Instruction {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 4000))]
    text: String,
    /// The minutes to wait once the step is done ("bake 25 minutes"): what
    /// a timer is started from. Left out when there is nothing to wait for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[validate(range(min = 1, max = 10080))]
    #[schema(example = 25)]
    timer_minutes: Option<u32>,
    /// Which of the ingredients the step uses, as their places in
    /// `ingredients` (from 0): those it names. The api works it out and
    /// tells of it; sent with a recipe, it is not read. Left out when the
    /// step names none.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    #[schema(read_only, example = json!([0, 2]))]
    ingredients: Vec<usize>,
    /// The picture shown with the step, when it has one. The api tells of
    /// it; sent with a recipe, it is not read.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    #[schema(read_only)]
    image: Option<Image>,
    /// What the recipe knows the picture of the step by. Sent back with a
    /// step when the recipe is rewritten, the step keeps its picture,
    /// wherever it stands among the steps by then; left out, the step has
    /// none. One the recipe does not know is no picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[validate(length(max = 64))]
    #[schema(example = "01JDQ0B6V5K1X5C3E8W4T9Z2YH")]
    image_id: Option<String>,
}

/// Everything a recipe says: what writing one takes, and what rewriting one
/// sets it to.
#[derive(Deserialize, Validate, ToSchema)]
struct RecipeBody {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 200))]
    title: String,
    #[serde(default, deserialize_with = "trimmed_opt")]
    #[validate(length(max = 2000))]
    description: Option<String>,
    #[serde(default, deserialize_with = "or_default")]
    #[validate(length(max = 100, code = "too_many"), nested)]
    ingredients: Vec<Ingredient>,
    /// The steps, in the order they are made.
    #[serde(default, deserialize_with = "or_default")]
    #[validate(length(max = 100, code = "too_many"), nested)]
    instructions: Vec<Instruction>,
    /// Minutes of preparation; left out, 0: the recipe says none.
    #[serde(default, deserialize_with = "or_default")]
    #[validate(range(max = 10080))]
    prep_minutes: u32,
    /// Minutes of cooking; left out, 0: the recipe says none.
    #[serde(default, deserialize_with = "or_default")]
    #[validate(range(max = 10080))]
    cook_minutes: u32,
    /// How many people it feeds as written.
    #[validate(range(min = 1, max = 1000))]
    servings: u32,
}

impl RecipeBody {
    /// What the body says, and the picture each of its steps keeps.
    fn into_content(mut self) -> (Content, Vec<Option<String>>) {
        let kept = self
            .instructions
            .iter_mut()
            .map(|step| step.image_id.take())
            .collect();
        (self.into(), kept)
    }
}

impl From<RecipeBody> for Content {
    /// What the body says, its steps without a picture.
    fn from(body: RecipeBody) -> Self {
        Self {
            title: body.title,
            description: body.description.unwrap_or_default(),
            ingredients: body
                .ingredients
                .into_iter()
                .map(|one| imkitchen_aggregates::recipe::Ingredient {
                    name: one.name,
                    quantity: one.quantity,
                    unit: one.unit,
                    note: one.note,
                })
                .collect(),
            instructions: body
                .instructions
                .into_iter()
                .map(|one| imkitchen_aggregates::recipe::Instruction {
                    text: one.text,
                    timer_minutes: one.timer_minutes,
                    image: None,
                })
                .collect(),
            prep_minutes: body.prep_minutes,
            cook_minutes: body.cook_minutes,
            servings: body.servings,
        }
    }
}

/// Where to import a recipe from.
#[derive(Deserialize, Validate, ToSchema)]
struct ImportBody {
    /// The address of a page that holds a recipe: one that describes it
    /// the way schema.org says to (`Recipe`, as JSON-LD or microdata), which
    /// most recipe sites do, or an article that shows its ingredients and
    /// its steps under headings that say so.
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(max = 2000), custom(function = "valid_page_url"))]
    #[schema(
        example = "https://www.marmiton.org/recettes/recette_pancakes-faciles-et-rapides_81518.aspx"
    )]
    url: String,
    /// The page at `url`, as the browser of the client got it. With it the
    /// api reads the recipe on what is sent and fetches nothing: the way
    /// to import from a site that only answers the browsers of people.
    #[serde(default)]
    #[validate(length(max = 4194304))]
    html: Option<String>,
}

/// A recipe just imported, and what of its page the api could not have.
#[derive(Serialize, ToSchema)]
struct ImportedRecipe {
    #[serde(flatten)]
    recipe: Recipe,
    /// The pictures the page gives that are not on the recipe: their site
    /// did not answer the api with them. A client that has the page as a
    /// browser may fetch them where the api could not, and give them to the
    /// recipe as pictures of its own (`PUT /recipes/{id}/image`,
    /// `PUT /recipes/{id}/instructions/{index}/image`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pictures_left: Vec<PictureLeft>,
}

/// A picture a page gives its recipe that an import did not have.
#[derive(Debug, Serialize, ToSchema)]
struct PictureLeft {
    /// Where the page says it is.
    url: String,
    /// The step it is the picture of, by its place from 0. The picture of
    /// the recipe itself has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    instruction: Option<usize>,
}

/// A recipe as its owner is told of it. Times are minutes, 0 when the
/// recipe says none; moments are unix seconds.
#[derive(Serialize, ToSchema)]
struct Recipe {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    ingredients: Vec<Ingredient>,
    /// The steps, in the order they are made.
    instructions: Vec<Instruction>,
    prep_minutes: u32,
    cook_minutes: u32,
    servings: u32,
    /// Its picture, when it shows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<Image>,
    /// The plats it is part of, the oldest first, as the list of the plats
    /// knows them, a moment behind. Only reading the recipe says them:
    /// what writes one leaves them out.
    #[serde(skip_serializing_if = "Option::is_none")]
    plats: Option<Vec<PlatName>>,
    created_at: u64,
    updated_at: u64,
}

impl From<RecipeState> for Recipe {
    fn from(recipe: RecipeState) -> Self {
        let content = recipe.content;
        let used = {
            let names: Vec<&str> = content
                .ingredients
                .iter()
                .map(|one| one.name.as_str())
                .collect();
            let steps: Vec<&str> = content
                .instructions
                .iter()
                .map(|one| one.text.as_str())
                .collect();
            imkitchen_aggregates::recipe::uses::uses(&names, &steps)
        };
        Self {
            id: recipe.id,
            image: recipe.image.as_ref().map(Image::from),
            title: content.title,
            description: Some(content.description).filter(|text| !text.is_empty()),
            ingredients: content
                .ingredients
                .into_iter()
                .map(|one| Ingredient {
                    name: one.name,
                    quantity: one.quantity,
                    unit: one.unit,
                    note: one.note,
                })
                .collect(),
            instructions: content
                .instructions
                .into_iter()
                .zip(used)
                .map(|(one, ingredients)| Instruction {
                    text: one.text,
                    timer_minutes: one.timer_minutes,
                    ingredients,
                    image_id: one.image.as_ref().map(|image| image.use_id.clone()),
                    image: one.image.as_ref().map(Image::from),
                })
                .collect(),
            prep_minutes: content.prep_minutes,
            cook_minutes: content.cook_minutes,
            servings: content.servings,
            plats: None,
            created_at: recipe.created_at,
            updated_at: recipe.updated_at,
        }
    }
}

/// What the list shows of a recipe: everything but its ingredients and its
/// steps.
#[derive(Clone, Serialize, ToSchema)]
pub struct RecipeSummary {
    pub(crate) id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    prep_minutes: i64,
    cook_minutes: i64,
    servings: i64,
    /// Its picture, when it shows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<Image>,
    created_at: i64,
    updated_at: i64,
}

impl From<RecipeRow> for RecipeSummary {
    fn from(row: RecipeRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            description: Some(row.description).filter(|text| !text.is_empty()),
            prep_minutes: row.prep_minutes,
            cook_minutes: row.cook_minutes,
            servings: row.servings,
            image: row.image.map(|image| image.0),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl From<RecipeState> for RecipeSummary {
    fn from(recipe: RecipeState) -> Self {
        let content = recipe.content;
        Self {
            id: recipe.id,
            title: content.title,
            description: Some(content.description).filter(|text| !text.is_empty()),
            prep_minutes: content.prep_minutes.into(),
            cook_minutes: content.cook_minutes.into(),
            servings: content.servings.into(),
            image: recipe.image.as_ref().map(Image::from),
            created_at: recipe.created_at as i64,
            updated_at: recipe.updated_at as i64,
        }
    }
}

/// A page of a user's recipes.
#[derive(Serialize, ToSchema)]
struct RecipeList {
    recipes: Vec<RecipeSummary>,
    /// What `after` takes to read the page that follows; left out on the
    /// last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// Which of the user's recipes to list.
#[derive(Deserialize, Validate, IntoParams)]
#[into_params(parameter_in = Query)]
struct Listing {
    /// Only the recipes this is found in: their title or one of their
    /// ingredients, whatever the case and the accents.
    #[serde(default, deserialize_with = "trimmed_opt")]
    #[validate(length(max = 100))]
    q: Option<String>,
    /// The `next` of the page before; left out for the first page.
    #[validate(custom(function = "valid_cursor"))]
    after: Option<String>,
    /// How many recipes at most, 20 when left out.
    #[validate(range(min = 1, max = 100))]
    limit: Option<u32>,
    /// `false` for the recipes no plat is made of alone, `true` for those
    /// one is; all of them when left out. As the list of the plats knows
    /// them: a moment behind.
    in_plat: Option<bool>,
}

/// Writes a recipe of the user
#[utoipa::path(
    post,
    path = "/recipes",
    tag = RECIPES,
    security(("session" = [])),
    request_body = RecipeBody,
    responses((status = CREATED, description = "The recipe is written", body = Recipe))
)]
async fn create(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<RecipeBody>,
) -> ApiResult<(StatusCode, Json<Recipe>)> {
    let owner_id = &session.user.id;
    let id = model::create(&state.executor, owner_id, form.into(), None).await?;
    let recipe = model::load_own(&state.executor, owner_id, &id).await?;
    Ok((StatusCode::CREATED, Json(recipe.into())))
}

/// Gives the uses of pictures back when the recipe they were for was not
/// written: nothing names them.
async fn or_give_back<T>(
    state: &AppState,
    images: &[RecipeImage],
    written: ApiResult<T>,
) -> ApiResult<T> {
    // A refusal wrote nothing; any other failure may have, and a recipe
    // must never name a use that was given back.
    if !matches!(written, Err(ApiError::Refused(..))) {
        return written;
    }
    for image in images {
        if let Err(err) = images::release(&state.executor, &image.image_id, &image.use_id).await {
            tracing::warn!(
                err = format!("{err:#}"),
                image = image.image_id,
                "a picture no recipe was given stays used"
            );
        }
    }
    written
}

/// Imports a recipe from a page of the web
///
/// The recipe the page holds becomes one of the user's, theirs to
/// rewrite like one they wrote; the recipe says nothing of the page. What the page
/// does not say is left out (the times), or taken as usual (4 servings).
/// A step that says how long to wait ("25 min", "1 h 30") has that as its
/// `timer_minutes`.
/// The picture the page gives its recipe comes with it when it can be
/// fetched; the recipe is imported without one otherwise. So do the
/// pictures the page gives its steps, those of the first 20 steps that have
/// one: a step whose picture cannot be had in time is imported without it.
/// A site that refuses the api answers the browser of the client: the
/// page it got is sent as `html`, and the api reads that instead of
/// fetching. Such a site refuses its pictures too: those the api did not
/// have are named in `pictures_left`, for the client to fetch. Refused with `page_unreachable` when the page cannot be read, and with
/// `no_recipe_on_page` when no recipe is read on it.
#[utoipa::path(
    post,
    path = "/recipes/import",
    tag = RECIPES,
    security(("session" = [])),
    request_body = ImportBody,
    responses((status = CREATED, description = "The recipe is imported", body = ImportedRecipe))
)]
async fn import(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<ImportBody>,
) -> ApiResult<(StatusCode, Json<ImportedRecipe>)> {
    let owner_id = &session.user.id;
    let tried = import::Try {
        user_id: owner_id,
        url: &form.url,
        page_sent: form.html.is_some(),
    };
    let imported = import_page(&state, owner_id, &form.url, form.html).await;
    let outcome = imported.as_ref().map(|(id, _)| id.as_str());
    import::note(&state, tried, outcome).await;
    let (id, pictures_left) = imported?;
    let recipe = model::load_own(&state.executor, owner_id, &id).await?;
    let imported = ImportedRecipe {
        recipe: recipe.into(),
        pictures_left,
    };
    Ok((StatusCode::CREATED, Json(imported)))
}

/// Makes a recipe of `owner_id` out of the page at `url`, read on `html`
/// when the client sent it: the id of the recipe, and the pictures of the
/// page it was written without.
async fn import_page(
    state: &AppState,
    owner_id: &str,
    url: &str,
    html: Option<String>,
) -> ApiResult<(String, Vec<PictureLeft>)> {
    let page = import::page(state.pages.as_ref(), url, html).await?;
    let (image, step_images) = tokio::join!(
        async {
            match &page.image {
                Some(url) => import::image(state, url).await,
                None => None,
            }
        },
        import::step_images(state, &page.step_images),
    );
    let left = |url: &reqwest::Url, instruction| PictureLeft {
        url: url.to_string(),
        instruction,
    };
    let mut pictures_left: Vec<PictureLeft> = match (&page.image, &image) {
        (Some(url), None) => vec![left(url, None)],
        _ => Vec::new(),
    };
    let steps = page.step_images.iter().zip(&step_images).enumerate();
    pictures_left.extend(steps.filter_map(|(place, pair)| match pair {
        (Some(url), None) => Some(left(url, Some(place))),
        _ => None,
    }));
    let mut content = page.content;
    for (step, image) in content.instructions.iter_mut().zip(&step_images) {
        step.image = image.clone();
    }
    let used: Vec<RecipeImage> = image
        .iter()
        .cloned()
        .chain(step_images.into_iter().flatten())
        .collect();
    let created = model::create(&state.executor, owner_id, content, image).await;
    let id = or_give_back(state, &used, created).await?;
    Ok((id, pictures_left))
}

/// The recipes of the user, the most recent first
///
/// A page at a time: `next` is what `after` takes to read the following
/// one. With `q`, only the recipes it is found in. A recipe just written,
/// rewritten or deleted is in the list a moment later.
#[utoipa::path(
    get,
    path = "/recipes",
    tag = RECIPES,
    security(("session" = [])),
    params(Listing),
    responses((status = OK, body = RecipeList))
)]
async fn list(
    State(state): State<AppState>,
    session: Session,
    Params(listing): Params<Listing>,
) -> ApiResult<Json<RecipeList>> {
    let limit = listing.limit.unwrap_or(PAGE) as usize;
    let after = listing.after.as_deref().and_then(Cursor::parse);
    let owner_id = &session.user.id;
    // A user has a few dozen plats: the recipes of all of theirs are named.
    let held = match listing.in_plat {
        Some(_) => plats::held_by(&state.db, owner_id).await?,
        None => Vec::new(),
    };
    let among = listing.in_plat.map(|in_plat| (held.as_slice(), in_plat));
    // One more than shown: whether there is a page beyond.
    let mut rows = read_model::recipes_of(
        &state.db,
        owner_id,
        listing.q.as_deref(),
        after.as_ref(),
        among,
        limit as i64 + 1,
    )
    .await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = rows.last().filter(|_| more).map(|row| row.cursor().param());
    Ok(Json(RecipeList {
        recipes: rows.into_iter().map(RecipeSummary::from).collect(),
        next,
    }))
}

/// A recipe of the user
#[utoipa::path(
    get,
    path = "/recipes/{id}",
    tag = RECIPES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    responses((status = OK, body = Recipe))
)]
async fn recipe(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<Json<Recipe>> {
    let owner_id = &session.user.id;
    let recipe = model::load_own(&state.reads(), owner_id, &id).await?;
    let plats = plats::holding(&state.db, owner_id, &id).await?;
    Ok(Json(Recipe {
        plats: Some(plats),
        ..recipe.into()
    }))
}

/// Rewrites a recipe of the user
///
/// The recipe is set to what the body says, as a whole: what the body
/// leaves out is no longer in it. A step keeps the picture it had by
/// saying its `image_id` again, at whatever place it now stands; the
/// pictures no step names are gone.
#[utoipa::path(
    put,
    path = "/recipes/{id}",
    tag = RECIPES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    request_body = RecipeBody,
    responses((status = NO_CONTENT, description = "The recipe is rewritten"))
)]
async fn edit(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(form): Body<RecipeBody>,
) -> ApiResult<StatusCode> {
    let (content, kept) = form.into_content();
    model::edit(&state.executor, &session.user.id, &id, content, kept).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Gives a recipe of the user its picture
///
/// The body is the picture itself, not JSON: a JPEG, PNG, WebP or GIF of
/// 8 MiB and 25 megapixels at most. It takes the place of the picture the
/// recipe had. What is kept of it is two sizes of it, which the recipe then
/// answers under `image`. Refused with `unsupported_image`,
/// `image_too_large` or `image_too_many_pixels`.
#[utoipa::path(
    put,
    path = "/recipes/{id}/image",
    tag = RECIPES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    request_body(content = Vec<u8>, content_type = "image/*", description = "The picture"),
    responses((status = NO_CONTENT, description = "The recipe shows the picture"))
)]
async fn set_image(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    // Before anything is read: someone else's recipe takes no picture.
    let recipe = model::load_own(&state.executor, owner_id, &id).await?;
    let image = uploaded(&state, &headers, body).await?;
    let set = model::set_image(&state.executor, recipe, image.clone()).await;
    or_give_back(&state, std::slice::from_ref(&image), set).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The picture a request uploads as its body, used once more: whoever is
/// answered it records it in a recipe or gives it back.
async fn uploaded(
    state: &AppState,
    headers: &HeaderMap,
    body: axum::body::Body,
) -> ApiResult<RecipeImage> {
    let too_large = || ApiError::refused(StatusCode::UNPROCESSABLE_ENTITY, IMAGE_TOO_LARGE);
    let announced = headers
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
    if announced.is_some_and(|length| length > MAX_IMAGE_BYTES) {
        return Err(too_large());
    }
    // Before the body is read: only so many are held in memory at once.
    let _slot = state.images.upload_slot().await?;
    let bytes = axum::body::to_bytes(body, MAX_IMAGE_BYTES)
        .await
        .map_err(|_| too_large())?;
    images::attach(&state.executor, &state.images, bytes).await
}

/// Gives a step of a recipe of the user its picture
///
/// The body is the picture itself, as for the picture of the recipe, and
/// is held to the same bounds. It takes the place of the picture the step
/// had. The step is the one at `index` among `instructions`, from 0, as
/// the recipe stands: it then answers the picture under `image`, and what
/// to keep it by under `image_id`. Refused with `instruction_not_found`
/// when the recipe has no step there, and with `unsupported_image`,
/// `image_too_large` or `image_too_many_pixels`.
#[utoipa::path(
    put,
    path = "/recipes/{id}/instructions/{index}/image",
    tag = RECIPES,
    security(("session" = [])),
    params(
        ("id" = String, Path, description = "The recipe's id"),
        ("index" = usize, Path, description = "The place of the step among `instructions`, from 0"),
    ),
    request_body(content = Vec<u8>, content_type = "image/*", description = "The picture"),
    responses((status = NO_CONTENT, description = "The step shows the picture"))
)]
async fn set_step_image(
    State(state): State<AppState>,
    session: Session,
    Path((id, index)): Path<(String, String)>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    // Before anything is read: only a step of one's own takes a picture.
    let recipe = model::load_own(&state.executor, owner_id, &id).await?;
    let index = place(&index).filter(|index| *index < recipe.content.instructions.len());
    let index = index.ok_or_else(no_such_step)?;
    let image = uploaded(&state, &headers, body).await?;
    let set = model::set_step_image(&state.executor, recipe, index, image.clone()).await;
    or_give_back(&state, std::slice::from_ref(&image), set).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes its picture off a step of a recipe of the user
///
/// Refused with `instruction_not_found` when the recipe has no step at
/// `index`.
#[utoipa::path(
    delete,
    path = "/recipes/{id}/instructions/{index}/image",
    tag = RECIPES,
    security(("session" = [])),
    params(
        ("id" = String, Path, description = "The recipe's id"),
        ("index" = usize, Path, description = "The place of the step among `instructions`, from 0"),
    ),
    responses((status = NO_CONTENT, description = "The step shows no picture"))
)]
async fn remove_step_image(
    State(state): State<AppState>,
    session: Session,
    Path((id, index)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    match place(&index) {
        Some(index) => model::remove_step_image(&state.executor, owner_id, &id, index).await?,
        // No step is there, but only one's own recipe says so.
        None => {
            model::load_own(&state.executor, owner_id, &id).await?;
            return Err(no_such_step());
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The place among the steps an address names, when it names one.
fn place(index: &str) -> Option<usize> {
    index.parse().ok()
}

fn no_such_step() -> ApiError {
    ApiError::refused(StatusCode::NOT_FOUND, INSTRUCTION_NOT_FOUND)
}

/// Takes its picture off a recipe of the user
#[utoipa::path(
    delete,
    path = "/recipes/{id}/image",
    tag = RECIPES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    responses((status = NO_CONTENT, description = "The recipe shows no picture"))
)]
async fn remove_image(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    model::remove_image(&state.executor, &session.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes a recipe of the user
#[utoipa::path(
    delete,
    path = "/recipes/{id}",
    tag = RECIPES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    responses((status = NO_CONTENT, description = "The recipe is deleted"))
)]
async fn delete(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    model::delete(&state.executor, &session.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
