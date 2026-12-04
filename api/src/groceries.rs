//! `/v1/groceries/*`: what a user has to buy to cook their list.
//!
//! A user has one set of groceries, their own: every route takes
//! [`Session`] and acts on the groceries of the user it signs in. They are
//! worked out from the list as it stands ([`items`]): the ingredients of
//! every meal, scaled to the people it is cooked for, the same ones
//! merged. Nothing of it is kept, so they are the list's at every read,
//! and its recipes' as they now stand.
//!
//! An item is one thing to buy, whatever its recipes count it in: it has
//! an amount for each unit they write, as they write it ("500 g, 0.5 kg,
//! 2 cups" of flour). What is written in the same unit is added up, and no
//! unit is turned into another.
//!
//! What the user says of an item is kept ([`model`]): that it is in the
//! basket, or that they buy another quantity of one of its amounts. It is
//! said of the item as the list then called for it, and holds for as long
//! as it calls for that much: a list change that leaves the item as it was
//! leaves it checked, one that changes how much is needed has it to buy
//! again.
//!
//! What the user says of where an item is in their store lasts across
//! lists ([`aisles`]): the groceries answer the aisles in the order the
//! user walks them, and each item the one it is in.

mod aisles;
mod items;
mod model;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use validator::Validate;

use crate::auth::Session;
use crate::error::{ApiError, ApiResult, Body};
use crate::openapi::GROCERIES;
use crate::server::AppState;

/// The list calls for no such item: it never did, or no longer does.
pub const GROCERY_ITEM_NOT_FOUND: &str = "grocery_item_not_found";

pub use self::aisles::{AISLE_NOT_FOUND, AISLES_FULL};

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(groceries))
        .routes(routes!(check, uncheck))
        .routes(routes!(check_all))
        .routes(routes!(adjust, unadjust))
        .merge(aisles::routes())
}

/// Deletes the groceries of `user_id`, whose account was deleted, and the
/// aisles they sorted them into: nothing more is said of any item.
pub async fn delete_of<E: evento::Executor>(executor: &E, user_id: &str) -> anyhow::Result<()> {
    model::delete(executor, user_id).await?;
    aisles::model::delete(executor, user_id).await
}

/// One thing to buy.
#[derive(Serialize, ToSchema)]
struct Item {
    /// The same for the same thing, whatever the list holds and whatever
    /// it is counted in.
    #[schema(example = "5e0f2c1d9a7b4e3f8a6c0b1d2e3f4a5b")]
    id: String,
    #[schema(example = "flour")]
    name: String,
    /// How much the list calls for: an amount for each unit the recipes
    /// write, what is written in the same unit added up, and no unit
    /// turned into another ("500 g, 0.5 kg, 2 cups"). Never empty: an item
    /// no recipe says how much of ("salt") has one amount, without a
    /// `quantity`.
    amounts: Vec<Amount>,
    /// In the basket: all of it, whatever it is counted in.
    checked: bool,
    /// What the item goes by where it is sorted: the same for the same
    /// thing however it is spelled. Compared, not shown.
    #[schema(example = "flour")]
    placed_as: String,
    /// The aisle the user put it in, one of `aisles`. Left out for an item
    /// in no aisle.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "01JD8Q3X5V7ZK2M4N6P8R0T2W4")]
    aisle_id: Option<String>,
}

/// How much of an item the list calls for in one unit.
#[derive(Serialize, ToSchema)]
struct Amount {
    /// The same for the same thing in the same unit, whatever the list
    /// holds: what the amount is adjusted by.
    #[schema(example = "9c1d2e3f4a5b5e0f2c1d9a7b4e3f8a6c")]
    id: String,
    /// What `quantity` counts, as the recipes write it ("g", "kg",
    /// "tbsp"). Left out for the thing itself ("2 eggs").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "g")]
    unit: Option<String>,
    /// How much the list calls for, in `unit`. Left out when no recipe
    /// says ("salt").
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 350)]
    quantity: Option<f64>,
    /// How much the user buys instead, in `unit`, when they said so.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 500)]
    adjusted_quantity: Option<f64>,
}

/// The groceries of a user.
#[derive(Serialize, ToSchema)]
struct Groceries {
    /// What there is to buy, by name.
    items: Vec<Item>,
    /// The aisles of the user's store, in the order they walk them: all of
    /// them, those nothing of the list is in too.
    aisles: Vec<aisles::Aisle>,
}

/// How much the user buys in place of an amount of an item.
#[derive(Deserialize, Validate, ToSchema)]
struct QuantityBody {
    /// In the unit of the amount, as it is answered.
    #[validate(range(min = 0.001, max = 1000000.0))]
    #[schema(example = 500)]
    quantity: f64,
}

/// What a user says of one item among several.
#[derive(Deserialize, Serialize, Validate, ToSchema)]
struct CheckBody {
    /// The item's id.
    #[validate(length(min = 1, max = 64))]
    #[schema(example = "5e0f2c1d9a7b4e3f8a6c0b1d2e3f4a5b")]
    id: String,
    /// In the basket, or to buy again.
    checked: bool,
}

/// What a user says of several items at once.
#[derive(Deserialize, Validate, ToSchema)]
struct ChecksBody {
    /// The items, 200 at most. Of an item that is there twice, the last
    /// stands.
    #[validate(length(min = 1, max = 200, code = "too_many"), nested)]
    items: Vec<CheckBody>,
}

/// What `find` picks of the groceries of `owner_id`, as the list now
/// calls for them.
///
/// The list is read as this node holds it, and what its meals take in
/// one read of the node's tables: which recipes take an item depends on
/// the names said to be the same, so the whole groceries are worked out.
/// A round of the cluster for each recipe would be much to pay at every
/// tap: what is said of an item is said of the amount it is read at, and
/// is nothing once the list calls for another, so an item read a moment
/// late decides nothing. What the node does not know is worked out from
/// the streams, through the cluster, before it is refused.
async fn found<T>(
    state: &AppState,
    owner_id: &str,
    find: impl Fn(Vec<items::Item>) -> Option<T>,
) -> ApiResult<T> {
    let held = items::of(&state.reads(), Some(&state.db), owner_id).await?;
    if let Some(found) = find(held) {
        return Ok(found);
    }
    let items = items::of(&state.executor, None, owner_id).await?;
    find(items).ok_or(ApiError::refused(
        StatusCode::NOT_FOUND,
        GROCERY_ITEM_NOT_FOUND,
    ))
}

/// The item `id` of the groceries of `owner_id`, as the list now calls for
/// it.
async fn item(state: &AppState, owner_id: &str, id: &str) -> ApiResult<items::Item> {
    found(state, owner_id, |items| {
        items.into_iter().find(|item| item.id == id)
    })
    .await
}

/// The amount `id` of an item of the groceries of `owner_id`, as the list
/// now calls for it.
async fn amount(state: &AppState, owner_id: &str, id: &str) -> ApiResult<items::Amount> {
    found(state, owner_id, |items| {
        let mut amounts = items.into_iter().flat_map(|item| item.amounts);
        amounts.find(|amount| amount.id == id)
    })
    .await
}

/// The groceries of the user
///
/// What their list takes, as it stands: the ingredients of every meal,
/// scaled to the people it is cooked for, by name. The same thing is one
/// item however its recipes spell it ("Tomates", "tomate") and whatever
/// they count it in: it has an amount for each unit they write ("500 g",
/// "0.5 kg", "2 cups"), of the sum of what is written in it, and no unit
/// is turned into another. So are the names an administrator said are the
/// same thing ("courgette", "zucchini"). It is named as most of them spell
/// it. Empty for an empty list.
///
/// Each item says the aisle the user put it in (`aisle_id`), and `aisles`
/// gives them in the order the user walks their store: the items of one,
/// then those of the next, and last those in no aisle.
#[utoipa::path(
    get,
    path = "/groceries",
    tag = GROCERIES,
    security(("session" = [])),
    responses((status = OK, body = Groceries))
)]
async fn groceries(State(state): State<AppState>, session: Session) -> ApiResult<Json<Groceries>> {
    let owner_id = &session.user.id;
    let reads = state.reads();
    let items = items::of(&reads, Some(&state.db), owner_id).await?;
    let said = model::load(&reads, owner_id).await?;
    let sorted = aisles::model::load(&reads, owner_id).await?;
    let items = items
        .into_iter()
        .map(|item| {
            let amounts = item.amounts.iter().map(|amount| Amount {
                id: amount.id.clone(),
                unit: amount.unit.clone(),
                quantity: amount.quantity,
                adjusted_quantity: said.mark(amount).quantity,
            });
            Item {
                amounts: amounts.collect(),
                checked: said.checked(&item),
                aisle_id: sorted.aisle_of(&item.key).map(str::to_owned),
                placed_as: item.placed_as(),
                id: item.id,
                name: item.name,
            }
        })
        .collect();
    let aisles = sorted.aisles.into_iter().map(Into::into).collect();
    Ok(Json(Groceries { items, aisles }))
}

/// Puts an item of the groceries in the basket
///
/// All of it, whatever it is counted in. It stays checked for as long as
/// the list calls for as much of it, in the same units.
/// Refused with `grocery_item_not_found` when the list calls for no such
/// item.
#[utoipa::path(
    put,
    path = "/groceries/items/{id}/check",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The item's id")),
    responses((status = NO_CONTENT, description = "The item is checked"))
)]
async fn check(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let item = item(&state, owner_id, &id).await?;
    model::check(&state.executor, owner_id, &item, true).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes an item of the groceries out of the basket
///
/// It is to buy again.
#[utoipa::path(
    delete,
    path = "/groceries/items/{id}/check",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The item's id")),
    responses((status = NO_CONTENT, description = "The item is unchecked"))
)]
async fn uncheck(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let item = item(&state, owner_id, &id).await?;
    model::check(&state.executor, owner_id, &item, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Puts several items of the groceries in the basket, or back
///
/// What was said of them while the api could not be reached, all at
/// once: each item is put in the basket (`checked`) or back among what is
/// to buy, as its own route would, in one write. An item the list calls
/// for no more is left out, and refuses nothing of the others.
#[utoipa::path(
    put,
    path = "/groceries/checks",
    tag = GROCERIES,
    security(("session" = [])),
    request_body = ChecksBody,
    responses((status = NO_CONTENT, description = "The items are as they were said"))
)]
async fn check_all(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<ChecksBody>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    // The whole groceries once, whatever the number of items: as this
    // node holds them, and through the cluster when it does not know one.
    let mut items = items::of(&state.reads(), Some(&state.db), owner_id).await?;
    if !known(&items, &form.items) {
        items = items::of(&state.executor, None, owner_id).await?;
    }
    let mut said: Vec<(items::Item, bool)> = Vec::new();
    for one in &form.items {
        let Some(item) = items.iter().find(|item| item.id == one.id) else {
            continue;
        };
        said.retain(|(other, _)| other.id != item.id);
        said.push((item.clone(), one.checked));
    }
    model::check_all(&state.executor, owner_id, &said).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Whether the list calls for every item of `said`.
fn known(items: &[items::Item], said: &[CheckBody]) -> bool {
    said.iter()
        .all(|one| items.iter().any(|item| item.id == one.id))
}

/// Sets how much the user buys in place of an amount of an item
///
/// In place of what the list calls for in that unit, which is still
/// answered (`quantity`) next to it (`adjusted_quantity`). It holds for as
/// long as the list calls for as much. Checked or not, the item stays as
/// it was. Refused with `grocery_item_not_found` when the list calls for
/// no such amount.
#[utoipa::path(
    put,
    path = "/groceries/amounts/{id}/quantity",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The amount's id")),
    request_body = QuantityBody,
    responses((status = NO_CONTENT, description = "The amount is adjusted"))
)]
async fn adjust(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(form): Body<QuantityBody>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let amount = amount(&state, owner_id, &id).await?;
    model::adjust(&state.executor, owner_id, &amount, Some(form.quantity)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Has the user buy what the list calls for of an amount again
#[utoipa::path(
    delete,
    path = "/groceries/amounts/{id}/quantity",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The amount's id")),
    responses((status = NO_CONTENT, description = "The amount is as the list calls for it"))
)]
async fn unadjust(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let amount = amount(&state, owner_id, &id).await?;
    model::adjust(&state.executor, owner_id, &amount, None).await?;
    Ok(StatusCode::NO_CONTENT)
}
