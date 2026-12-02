//! `/v1/admin/*`: what an administrator does with the accounts of others
//! and with what they keep. Every route takes [`Admin`], so anyone else is
//! refused before anything is read; identity then holds its own rules on
//! top: only root makes administrators, nobody deletes root or themself.
//! Suspending follows them ([`member`]).
//!
//! A recipe is its owner's alone, and no route but these reads or writes
//! someone else's: an administrator deletes one, or takes a picture off
//! every recipe that shows it.
//!
//! The messages written to imkitchen are answered by mail, outside the
//! api: an administrator says here which need nothing more.
//!
//! Which names of ingredients are the same thing is said here too, once
//! for everybody: the groceries of every user merge by it. The names are
//! read in admin, from the recipes it follows; the api answers none.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use timada_identity::{IdentityError, UserState};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use validator::Validate;

use crate::auth::{Account, Admin, Role, Session};
use crate::contact;
use crate::error::{ApiError, ApiResult, Body};
use crate::images::{self, IMAGE_NOT_FOUND};
use crate::ingredients;
use crate::openapi::ADMIN;
use crate::recipes;
use crate::server::AppState;
use crate::suspension;

pub fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(user, delete_user))
        .routes(routes!(set_role))
        .routes(routes!(sign_out))
        .routes(routes!(suspend, reactivate))
        .routes(routes!(delete_recipe))
        .routes(routes!(delete_image))
        .routes(routes!(resolve_message, reopen_message))
        .routes(routes!(same_ingredients))
        .routes(routes!(ingredient_apart))
        .routes(routes!(ingredients_seen))
        .routes(routes!(ingredient_refused))
}

/// The account of a user
#[utoipa::path(
    get,
    path = "/admin/users/{id}",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    responses((status = OK, body = Account))
)]
async fn user(
    State(state): State<AppState>,
    Admin(_): Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Account>> {
    let user = state
        .identity()
        .load_user(id)
        .await?
        .ok_or(IdentityError::UserNotFound)?;
    Ok(Json(Account::from(&user)))
}

#[derive(Deserialize, Validate, ToSchema)]
struct NewRole {
    role: Role,
}

/// Makes a user an administrator, or one no more
///
/// Root's to do.
#[utoipa::path(
    put,
    path = "/admin/users/{id}/role",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    request_body = NewRole,
    responses((status = NO_CONTENT, description = "The role is set"))
)]
async fn set_role(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
    Body(form): Body<NewRole>,
) -> ApiResult<StatusCode> {
    state
        .identity()
        .set_admin(&admin.user.id, &id, form.role == Role::Admin)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the account of a user
///
/// The account is gone and its sessions end; the person may register again.
/// What they kept goes with it a moment later: their recipes, their plats,
/// their list, their groceries, their settings and their tutorial, and the
/// pictures no one else shows.
#[utoipa::path(
    delete,
    path = "/admin/users/{id}",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    responses((status = NO_CONTENT, description = "The account is deleted"))
)]
async fn delete_user(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.identity().delete_user(&admin.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Ends every session of a user
#[utoipa::path(
    post,
    path = "/admin/users/{id}/sign-out",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    responses((status = NO_CONTENT, description = "The user is signed out everywhere"))
)]
async fn sign_out(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state
        .identity()
        .revoke_sessions(&admin.user.id, &id, None)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The user `id`, when `admin` may keep them out or let them in again: as
/// with deleting, an administrator does it to members and root to
/// administrators too, nobody to themself or to root.
async fn member(state: &AppState, admin: &Session, id: &str) -> ApiResult<UserState> {
    let user = state
        .identity()
        .load_user(id)
        .await?
        .ok_or(IdentityError::UserNotFound)?;
    let allowed =
        user.id != admin.user.id && !user.is_root() && (!user.is_admin || admin.user.is_root());
    if !allowed {
        return Err(IdentityError::Forbidden.into());
    }
    Ok(user)
}

/// Suspends a user
///
/// Their account and all that is theirs stay, but every session of theirs
/// ends and signing in is refused (`account_suspended`) until they are
/// reactivated. A user who is suspended already stays so.
#[utoipa::path(
    put,
    path = "/admin/users/{id}/suspension",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    responses((status = NO_CONTENT, description = "The user is suspended"))
)]
async fn suspend(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let user = member(&state, &admin, &id).await?;
    suspension::suspend(&state.executor, &user.id, &admin.user.id).await?;
    // Whatever the suspension wrote: one whose sessions were not ended the
    // first time ends them when asked again.
    state
        .identity()
        .revoke_sessions(&admin.user.id, &user.id, None)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reactivates a user who is suspended
///
/// They sign in again as before. A user who is not suspended stays so.
#[utoipa::path(
    delete,
    path = "/admin/users/{id}/suspension",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The user's id")),
    responses((status = NO_CONTENT, description = "The user is suspended no more"))
)]
async fn reactivate(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let user = member(&state, &admin, &id).await?;
    suspension::reactivate(&state.executor, &user.id, &admin.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes a recipe, whoever's it is
///
/// The recipe is gone for good, as when its owner deletes it: it leaves
/// the plats and the list it was on a moment later.
#[utoipa::path(
    delete,
    path = "/admin/recipes/{id}",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The recipe's id")),
    responses((status = NO_CONTENT, description = "The recipe is deleted"))
)]
async fn delete_recipe(
    State(state): State<AppState>,
    Admin(_): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    recipes::remove(&state.executor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes a picture off every recipe that shows it
///
/// The recipes stay, shown without a picture, and the files of the picture
/// go once the last of them let go of it. A recipe given the picture a
/// moment ago may still show it: asked again, it is taken off that one
/// too. Nothing keeps the same picture from being given to a recipe again.
#[utoipa::path(
    delete,
    path = "/admin/images/{id}",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The picture's id: the SHA-256 it is known under")),
    responses((status = NO_CONTENT, description = "The recipes show the picture no more"))
)]
async fn delete_image(
    State(state): State<AppState>,
    Admin(_): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    if !images::is_stored(&state.executor, &id).await? {
        return Err(ApiError::refused(StatusCode::NOT_FOUND, IMAGE_NOT_FOUND));
    }
    recipes::remove_image_shown(&state.executor, &state.db, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Resolves a message written to imkitchen
///
/// It needs nothing more: answered, or with nothing to answer. A message
/// that is resolved already stays so.
#[utoipa::path(
    put,
    path = "/admin/contact-messages/{id}/resolution",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The message's id")),
    responses((status = NO_CONTENT, description = "The message is resolved"))
)]
async fn resolve_message(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    contact::model::resolve(&state.executor, &id, &admin.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reopens a message that is resolved
///
/// A message that is not resolved stays so.
#[utoipa::path(
    delete,
    path = "/admin/contact-messages/{id}/resolution",
    tag = ADMIN,
    security(("session" = [])),
    params(("id" = String, Path, description = "The message's id")),
    responses((status = NO_CONTENT, description = "The message is resolved no more"))
)]
async fn reopen_message(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    contact::model::reopen(&state.executor, &id, &admin.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Names of ingredients, as recipes spell them or as they are compared.
#[derive(Deserialize, Validate, ToSchema)]
struct Names {
    /// 100 at most.
    #[validate(length(min = 1, max = 100, code = "too_many"), custom(function = named))]
    #[schema(example = json!(["tomates bien mûres", "tomate ronde"]))]
    names: Vec<String>,
}

/// Names of ingredients and the one they are the same thing as.
#[derive(Deserialize, Validate, ToSchema)]
struct SameNames {
    /// 100 at most.
    #[validate(length(min = 1, max = 100, code = "too_many"), custom(function = named))]
    #[schema(example = json!(["tomates bien mûres", "tomate ronde"]))]
    names: Vec<String>,
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "tomate")]
    same_as: String,
}

/// The name of an ingredient.
#[derive(Deserialize, Validate, ToSchema)]
struct Name {
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "tomates bien mûres")]
    name: String,
}

/// Each of `names` is one an ingredient may have.
fn named(names: &[String]) -> Result<(), validator::ValidationError> {
    let held = |name: &String| (1..=200).contains(&name.chars().count());
    match names.iter().all(held) {
        true => Ok(()),
        false => Err(validator::ValidationError::new("length")),
    }
}

/// Says names of ingredients are the same thing
///
/// For everybody: on every list, the recipes that call for one of `names`
/// or for `same_as` give one item, named as the recipes of its user spell
/// it. A name is the same whatever its case, its accents and its plural.
/// No recipe is rewritten.
///
/// The names join the group `same_as` is in, each leaving the one it was
/// in; those that were the same as one of them follow it. What is said of
/// an item on a list in progress (bought, another amount) is no longer
/// said once its name joins a group.
#[utoipa::path(
    put,
    path = "/admin/ingredients/same",
    tag = ADMIN,
    security(("session" = [])),
    request_body = SameNames,
    responses((status = NO_CONTENT, description = "The names are the same thing"))
)]
async fn same_ingredients(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Body(form): Body<SameNames>,
) -> ApiResult<StatusCode> {
    let by = &admin.user.id;
    ingredients::say_same(&state.executor, &form.names, &form.same_as, by).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes the name of an ingredient out of its group
///
/// It is the same as no other again, and an item of its own on every
/// list. The names it was the same as stay together. A name that is in no
/// group stays so.
#[utoipa::path(
    put,
    path = "/admin/ingredients/apart",
    tag = ADMIN,
    security(("session" = [])),
    request_body = Name,
    responses((status = NO_CONTENT, description = "The name is the same as no other"))
)]
async fn ingredient_apart(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Body(form): Body<Name>,
) -> ApiResult<StatusCode> {
    ingredients::set_apart(&state.executor, &form.name, &admin.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Says names of ingredients were looked at
///
/// Nothing more is to say of them for now: admin lists them after those
/// nobody looked at yet. It merges nothing.
#[utoipa::path(
    put,
    path = "/admin/ingredients/seen",
    tag = ADMIN,
    security(("session" = [])),
    request_body = Names,
    responses((status = NO_CONTENT, description = "The names were looked at"))
)]
async fn ingredients_seen(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Body(form): Body<Names>,
) -> ApiResult<StatusCode> {
    ingredients::see(&state.executor, &form.names, &admin.user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The name of an ingredient and one it looks like.
#[derive(Deserialize, Validate, ToSchema)]
struct Likeness {
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "lait de coco")]
    name: String,
    #[validate(length(min = 1, max = 200))]
    #[schema(example = "lait")]
    same_as: String,
}

/// Says the name of an ingredient is not the same thing as one it looks like
///
/// admin proposes the names that look the same ("tomates bien mûres" holds
/// "tomate"), and some are not ("lait de coco" is not "lait"): said here,
/// the two are proposed no more. It merges nothing and takes nothing
/// apart.
#[utoipa::path(
    put,
    path = "/admin/ingredients/refused",
    tag = ADMIN,
    security(("session" = [])),
    request_body = Likeness,
    responses((status = NO_CONTENT, description = "The names are not proposed as the same again"))
)]
async fn ingredient_refused(
    State(state): State<AppState>,
    Admin(admin): Admin,
    Body(form): Body<Likeness>,
) -> ApiResult<StatusCode> {
    let by = &admin.user.id;
    ingredients::refuse(&state.executor, &form.name, &form.same_as, by).await?;
    Ok(StatusCode::NO_CONTENT)
}
