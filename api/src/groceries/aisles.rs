//! `/v1/groceries/aisles` and `/v1/groceries/items/{id}/aisle`: the aisles
//! a user sorts their groceries into.
//!
//! The aisles are the user's own, those of the store they shop at: made,
//! renamed, removed and put in order by them, and nothing is guessed from
//! what an item is. An item is put in an aisle once: it is there on every
//! list that calls for it after that, whatever the amount and whatever it
//! is counted in ([`model`]).

pub mod model;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use validator::Validate;

use crate::auth::Session;
use crate::error::{ApiResult, Body, trimmed};
use crate::openapi::GROCERIES;
use crate::server::AppState;

/// The user has no such aisle: they never did, or they removed it.
pub const AISLE_NOT_FOUND: &str = "aisle_not_found";
/// The user has as many aisles as they may.
pub const AISLES_FULL: &str = "aisles_full";

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(make, order))
        .routes(routes!(rename, remove))
        .routes(routes!(place, take_out))
}

/// One aisle of the user's store.
#[derive(Serialize, ToSchema)]
pub struct Aisle {
    #[schema(example = "01JD8Q3X5V7ZK2M4N6P8R0T2W4")]
    id: String,
    #[schema(example = "Épicerie")]
    name: String,
}

impl From<model::Aisle> for Aisle {
    fn from(aisle: model::Aisle) -> Self {
        Self {
            id: aisle.id,
            name: aisle.name,
        }
    }
}

/// What an aisle goes by.
#[derive(Deserialize, Validate, ToSchema)]
struct NameBody {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 40))]
    #[schema(example = "Épicerie")]
    name: String,
}

/// The aisles in the order the user walks them.
#[derive(Deserialize, Validate, ToSchema)]
struct OrderBody {
    /// The ids of the aisles, first to last. An aisle left out comes after
    /// those named.
    #[validate(length(max = 100, code = "too_many"))]
    ids: Vec<String>,
}

/// The aisle an item goes in.
#[derive(Deserialize, Validate, ToSchema)]
struct PlaceBody {
    /// The aisle's id.
    #[validate(length(min = 1, max = 64))]
    #[schema(example = "01JD8Q3X5V7ZK2M4N6P8R0T2W4")]
    aisle_id: String,
}

/// Makes an aisle
///
/// It comes after the aisles the user has, 30 at most (`aisles_full`), and
/// holds nothing until an item is put in it.
#[utoipa::path(
    post,
    path = "/groceries/aisles",
    tag = GROCERIES,
    security(("session" = [])),
    request_body = NameBody,
    responses((status = CREATED, description = "The aisle is made", body = Aisle))
)]
async fn make(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<NameBody>,
) -> ApiResult<(StatusCode, Json<Aisle>)> {
    let aisle = model::make(&state.executor, &session.user.id, &form.name).await?;
    Ok((StatusCode::CREATED, Json(aisle.into())))
}

/// Puts the aisles in order
///
/// The order the user walks them in, which the groceries answer them in.
/// An aisle that is not named comes after those that are; an id that is no
/// aisle's counts for nothing.
#[utoipa::path(
    put,
    path = "/groceries/aisles",
    tag = GROCERIES,
    security(("session" = [])),
    request_body = OrderBody,
    responses((status = NO_CONTENT, description = "The aisles are in that order"))
)]
async fn order(
    State(state): State<AppState>,
    session: Session,
    Body(form): Body<OrderBody>,
) -> ApiResult<StatusCode> {
    model::order(&state.executor, &session.user.id, &form.ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Renames an aisle
///
/// Refused with `aisle_not_found` when the user has no such aisle.
#[utoipa::path(
    put,
    path = "/groceries/aisles/{id}",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The aisle's id")),
    request_body = NameBody,
    responses((status = NO_CONTENT, description = "The aisle goes by that name"))
)]
async fn rename(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(form): Body<NameBody>,
) -> ApiResult<StatusCode> {
    model::rename(&state.executor, &session.user.id, &id, &form.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes an aisle
///
/// What was in it is in no aisle, and is still to buy. Removing one that
/// is no more does nothing.
#[utoipa::path(
    delete,
    path = "/groceries/aisles/{id}",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The aisle's id")),
    responses((status = NO_CONTENT, description = "The aisle is removed"))
)]
async fn remove(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    model::remove(&state.executor, &session.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Puts an item of the groceries in an aisle
///
/// It is there on every list that calls for it, whatever the amount and
/// whatever it is counted in, until it is put in another or taken out.
/// Refused with `grocery_item_not_found` when the list calls for no such
/// item, and with `aisle_not_found` when the user has no such aisle.
#[utoipa::path(
    put,
    path = "/groceries/items/{id}/aisle",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The item's id")),
    request_body = PlaceBody,
    responses((status = NO_CONTENT, description = "The item is in the aisle"))
)]
async fn place(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
    Body(form): Body<PlaceBody>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let name = super::item(&state, owner_id, &id).await?.placed_as();
    model::place(&state.executor, owner_id, &name, Some(&form.aisle_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes an item of the groceries out of its aisle
///
/// It is in no aisle, and still to buy.
#[utoipa::path(
    delete,
    path = "/groceries/items/{id}/aisle",
    tag = GROCERIES,
    security(("session" = [])),
    params(("id" = String, Path, description = "The item's id")),
    responses((status = NO_CONTENT, description = "The item is in no aisle"))
)]
async fn take_out(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let owner_id = &session.user.id;
    let name = super::item(&state, owner_id, &id).await?.placed_as();
    model::place(&state.executor, owner_id, &name, None).await?;
    Ok(StatusCode::NO_CONTENT)
}
