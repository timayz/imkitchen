//! The write side of a recipe: what its stream says of it, the commands of
//! its owner and the two an administrator has over anyone's ([`remove`],
//! [`remove_image_shown`]).
//!
//! The state folds every event of the stream (`strict()`), so the version
//! it holds, which a write goes out at, is never stale. It is not
//! snapshotted: a recipe is rewritten a few dozen times at most.
//!
//! A recipe names the use it makes of a picture (`crate::images`), written
//! on the picture's stream before the recipe is given it, and so does each
//! of its steps that shows one. What it let go of is kept in the state
//! ([`RecipeState::let_go`]) for the subscription that gives those uses
//! back.
//!
//! A step is known by its place among the steps, and a rewrite says them
//! all again: the picture of a step is kept by the step that names the use
//! it is ([`edit`]), wherever it stands by then, and let go of when none
//! does.

use std::sync::atomic::{AtomicBool, Ordering};

use axum::http::StatusCode;
use evento::metadata::Event;
use evento::{Executor, Projection, ProjectionAggregate, WriteBuilder, WriteError};
use imkitchen_aggregates::image::RecipeImage;
use imkitchen_aggregates::recipe::{
    Created, Deleted, Edited, ImageRemoved, ImageSet, Ingredient, Instruction, Recipe,
};

use crate::error::{ApiError, ApiResult};

/// The recipe does not exist, was deleted, or is someone else's: all the
/// same to who asks.
pub const RECIPE_NOT_FOUND: &str = "recipe_not_found";
/// The recipe has no step at this place.
pub const INSTRUCTION_NOT_FOUND: &str = "instruction_not_found";

/// How many times a write that lost to another on the same recipe is made
/// again, over the recipe as the other left it.
const WRITE_ATTEMPTS: u32 = 3;

/// Everything a recipe says. Times are minutes, 0 for none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub description: String,
    pub ingredients: Vec<Ingredient>,
    /// The steps, in the order they are made.
    pub instructions: Vec<Instruction>,
    pub prep_minutes: u32,
    pub cook_minutes: u32,
    pub servings: u32,
}

impl Content {
    /// The pictures its steps show.
    fn step_images(&self) -> impl Iterator<Item = &RecipeImage> {
        self.instructions
            .iter()
            .filter_map(|step| step.image.as_ref())
    }

    /// What says it all again.
    fn edited(self) -> Edited {
        Edited {
            title: self.title,
            description: self.description,
            ingredients: self.ingredients,
            instructions: self.instructions,
            prep_minutes: self.prep_minutes,
            cook_minutes: self.cook_minutes,
            servings: self.servings,
        }
    }
}

/// A recipe as its stream leaves it.
#[evento::projection(id = id, name = "imkitchen/RecipeState")]
#[evento::snapshot(none)]
#[derive(Debug, PartialEq)]
pub struct RecipeState {
    pub id: String,
    pub owner_id: String,
    pub content: Content,
    /// The picture it shows, when it shows one.
    pub image: Option<RecipeImage>,
    /// The pictures it and its steps showed and let go of: given another,
    /// shown without one, or deleted.
    pub let_go: Vec<RecipeImage>,
    /// Unix seconds of `Created`.
    pub created_at: u64,
    /// Unix seconds of the last event.
    pub updated_at: u64,
    pub deleted: bool,
}

fn projection<E: Executor>() -> Projection<E, RecipeState> {
    Projection::new::<Recipe>()
        .handler(on_created())
        .handler(on_edited())
        .handler(on_deleted())
        .handler(on_image_set())
        .handler(on_image_removed())
        .strict()
}

#[evento::handler]
async fn on_created(event: Event<Created>, recipe: &mut RecipeState) -> anyhow::Result<()> {
    let data = &event.data;
    recipe.id = event.aggregate_id.to_owned();
    recipe.owner_id = data.owner_id.to_owned();
    recipe.content = Content {
        title: data.title.to_owned(),
        description: data.description.to_owned(),
        ingredients: data.ingredients.to_owned(),
        instructions: data.instructions.to_owned(),
        prep_minutes: data.prep_minutes,
        cook_minutes: data.cook_minutes,
        servings: data.servings,
    };
    recipe.created_at = event.timestamp;
    recipe.updated_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_edited(event: Event<Edited>, recipe: &mut RecipeState) -> anyhow::Result<()> {
    let data = &event.data;
    let before = std::mem::replace(
        &mut recipe.content,
        Content {
            title: data.title.to_owned(),
            description: data.description.to_owned(),
            ingredients: data.ingredients.to_owned(),
            instructions: data.instructions.to_owned(),
            prep_minutes: data.prep_minutes,
            cook_minutes: data.cook_minutes,
            servings: data.servings,
        },
    );
    // The pictures no step names any more.
    let kept: Vec<&str> = recipe
        .content
        .step_images()
        .map(|image| image.use_id.as_str())
        .collect();
    let gone = before
        .instructions
        .into_iter()
        .filter_map(|step| step.image);
    recipe
        .let_go
        .extend(gone.filter(|image| !kept.contains(&image.use_id.as_str())));
    recipe.updated_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_deleted(event: Event<Deleted>, recipe: &mut RecipeState) -> anyhow::Result<()> {
    recipe.deleted = true;
    recipe.let_go.extend(recipe.image.take());
    let steps = recipe.content.instructions.iter_mut();
    recipe
        .let_go
        .extend(steps.filter_map(|step| step.image.take()));
    recipe.updated_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_image_set(event: Event<ImageSet>, recipe: &mut RecipeState) -> anyhow::Result<()> {
    let before = recipe.image.replace(event.data.image.to_owned());
    recipe.let_go.extend(before);
    recipe.updated_at = event.timestamp;
    Ok(())
}

#[evento::handler]
async fn on_image_removed(
    event: Event<ImageRemoved>,
    recipe: &mut RecipeState,
) -> anyhow::Result<()> {
    recipe.let_go.extend(recipe.image.take());
    recipe.updated_at = event.timestamp;
    Ok(())
}

/// The recipe `id` as its stream leaves it, deleted or not.
pub async fn load<E: Executor>(executor: &E, id: &str) -> anyhow::Result<Option<RecipeState>> {
    projection().load(id).execute(executor).await
}

/// The recipe `id` of `owner_id`. Anyone else's is refused the way one that
/// does not exist is: asking tells nothing of what others wrote.
pub async fn load_own<E: Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> ApiResult<RecipeState> {
    load(executor, id)
        .await?
        .filter(|recipe| !recipe.deleted && recipe.owner_id == owner_id)
        .ok_or(ApiError::refused(StatusCode::NOT_FOUND, RECIPE_NOT_FOUND))
}

/// The recipe `id`, whoever's it is: an administrator's to ask for. One
/// that does not exist or was deleted is refused.
async fn load_live<E: Executor>(executor: &E, id: &str) -> ApiResult<RecipeState> {
    load(executor, id)
        .await?
        .filter(|recipe| !recipe.deleted)
        .ok_or(ApiError::refused(StatusCode::NOT_FOUND, RECIPE_NOT_FOUND))
}

/// Writes a recipe of `owner_id` under a fresh id, which it answers, shown
/// with `image` when there is one.
pub async fn create<E: Executor>(
    executor: &E,
    owner_id: &str,
    content: Content,
    image: Option<RecipeImage>,
) -> ApiResult<String> {
    let mut write = evento::create();
    write.event(&Created {
        owner_id: owner_id.to_owned(),
        title: content.title,
        description: content.description,
        ingredients: content.ingredients,
        instructions: content.instructions,
        prep_minutes: content.prep_minutes,
        cook_minutes: content.cook_minutes,
        servings: content.servings,
    });
    if let Some(image) = image {
        write.event(&ImageSet { image });
    }
    Ok(write.commit(executor).await?)
}

/// Rewrites the recipe `id` of `owner_id` as `content`; the same as it
/// stands writes nothing.
///
/// `kept` says, step by step of `content`, the picture the step keeps: the
/// use a step of the recipe names as it stands, wherever that step was. A
/// use the recipe does not name, or one a step before already kept, is no
/// picture; those no step keeps are let go of.
pub async fn edit<E: Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
    content: Content,
    kept: Vec<Option<String>>,
) -> ApiResult<()> {
    write(executor, Some(owner_id), id, |recipe, write| {
        let mut content = content.clone();
        let mut held: Vec<&RecipeImage> = recipe.content.step_images().collect();
        for (step, kept) in content.instructions.iter_mut().zip(&kept) {
            let place = held
                .iter()
                .position(|image| Some(&image.use_id) == kept.as_ref());
            step.image = place.map(|place| held.swap_remove(place).clone());
        }
        if recipe.content == content {
            return false;
        }
        write.event(&content.edited());
        true
    })
    .await
}

/// Shows the step at `index` of `recipe`, as its owner's command loaded
/// it, with `image`, in place of the picture it had. Refused
/// (`instruction_not_found`) when the recipe has no such step.
pub async fn set_step_image<E: Executor>(
    executor: &E,
    recipe: RecipeState,
    index: usize,
    image: RecipeImage,
) -> ApiResult<()> {
    let (owner_id, id) = (recipe.owner_id.clone(), recipe.id.clone());
    // Said from within the write, which may be made over again.
    let missing = AtomicBool::new(false);
    write_from(
        executor,
        Some(&owner_id),
        &id,
        Some(recipe),
        |recipe, write| {
            let mut content = recipe.content.clone();
            let Some(step) = content.instructions.get_mut(index) else {
                missing.store(true, Ordering::Relaxed);
                return false;
            };
            step.image = Some(image.clone());
            write.event(&content.edited());
            true
        },
    )
    .await?;
    step_found(missing.into_inner())
}

/// Shows the step at `index` of the recipe `id` of `owner_id` without a
/// picture; one that has none writes nothing. Refused
/// (`instruction_not_found`) when the recipe has no such step.
pub async fn remove_step_image<E: Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
    index: usize,
) -> ApiResult<()> {
    // Said from within the write, which may be made over again.
    let missing = AtomicBool::new(false);
    write(executor, Some(owner_id), id, |recipe, write| {
        let mut content = recipe.content.clone();
        let Some(step) = content.instructions.get_mut(index) else {
            missing.store(true, Ordering::Relaxed);
            return false;
        };
        if step.image.take().is_none() {
            return false;
        }
        write.event(&content.edited());
        true
    })
    .await?;
    step_found(missing.into_inner())
}

/// Refuses a command on a step the recipe did not have.
fn step_found(missing: bool) -> ApiResult<()> {
    match missing {
        true => Err(ApiError::refused(
            StatusCode::NOT_FOUND,
            INSTRUCTION_NOT_FOUND,
        )),
        false => Ok(()),
    }
}

/// Shows `recipe`, as its owner's command loaded it, with `image`, in
/// place of the picture it had.
pub async fn set_image<E: Executor>(
    executor: &E,
    recipe: RecipeState,
    image: RecipeImage,
) -> ApiResult<()> {
    let (owner_id, id) = (recipe.owner_id.clone(), recipe.id.clone());
    write_from(executor, Some(&owner_id), &id, Some(recipe), |_, write| {
        write.event(&ImageSet {
            image: image.clone(),
        });
        true
    })
    .await
}

/// Shows the recipe `id` of `owner_id` without a picture; one that has none
/// writes nothing.
pub async fn remove_image<E: Executor>(executor: &E, owner_id: &str, id: &str) -> ApiResult<()> {
    write(executor, Some(owner_id), id, |recipe, write| {
        if recipe.image.is_none() {
            return false;
        }
        write.event(&ImageRemoved);
        true
    })
    .await
}

/// Deletes the recipe `id` of `owner_id` for good.
pub async fn delete<E: Executor>(executor: &E, owner_id: &str, id: &str) -> ApiResult<()> {
    write(executor, Some(owner_id), id, |_, write| {
        write.event(&Deleted);
        true
    })
    .await
}

/// Deletes the recipe `id` for good, whoever's it is: an administrator's
/// to do.
pub async fn remove<E: Executor>(executor: &E, id: &str) -> ApiResult<()> {
    write(executor, None, id, |_, write| {
        write.event(&Deleted);
        true
    })
    .await
}

/// Deletes the recipe `id` for good when it is one of `owner_id`, whose
/// account was deleted. One that does not exist, was deleted already or is
/// someone else's writes nothing.
pub async fn delete_owned<E: Executor>(
    executor: &E,
    owner_id: &str,
    id: &str,
) -> anyhow::Result<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let recipe = load(executor, id).await?;
        let Some(recipe) = recipe.filter(|recipe| !recipe.deleted && recipe.owner_id == owner_id)
        else {
            return Ok(());
        };
        let mut write = recipe.write()?;
        write.event(&Deleted);
        match write.commit(executor).await {
            Ok(_) => return Ok(()),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("the recipe {id} kept being written by others")
}

/// Takes the picture `image_id` off the recipe `id` and off its steps,
/// whoever's it is: an administrator's to do. One that shows it nowhere
/// writes nothing.
pub async fn remove_image_shown<E: Executor>(
    executor: &E,
    id: &str,
    image_id: &str,
) -> ApiResult<()> {
    write(executor, None, id, |recipe, write| {
        let shows = |image: &RecipeImage| image.image_id == image_id;
        let shown = recipe.image.as_ref().is_some_and(shows);
        if shown {
            write.event(&ImageRemoved);
        }
        let on_steps = recipe.content.step_images().any(shows);
        if on_steps {
            let mut content = recipe.content.clone();
            for step in &mut content.instructions {
                step.image.take_if(|image| shows(image));
            }
            write.event(&content.edited());
        }
        shown || on_steps
    })
    .await
}

/// Appends what `change` adds to the recipe `id`, at the version it was
/// loaded at: one of `owner_id`'s, or anyone's without one. `change`
/// answers `false` when there is nothing to write. A write another one got
/// ahead of is made again over the recipe as it now stands.
async fn write<E: Executor>(
    executor: &E,
    owner_id: Option<&str>,
    id: &str,
    change: impl Fn(&RecipeState, &mut WriteBuilder) -> bool,
) -> ApiResult<()> {
    write_from(executor, owner_id, id, None, change).await
}

/// [`write`], over the recipe as the command already loaded it when it
/// did: it is loaded again only for a write that lost.
async fn write_from<E: Executor>(
    executor: &E,
    owner_id: Option<&str>,
    id: &str,
    mut loaded: Option<RecipeState>,
    change: impl Fn(&RecipeState, &mut WriteBuilder) -> bool,
) -> ApiResult<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let recipe = match (loaded.take(), owner_id) {
            (Some(recipe), _) => recipe,
            (None, Some(owner_id)) => load_own(executor, owner_id, id).await?,
            (None, None) => load_live(executor, id).await?,
        };
        let mut write = recipe.write()?;
        if !change(&recipe, &mut write) {
            return Ok(());
        }
        match write.commit(executor).await {
            Ok(_) => return Ok(()),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Err(ApiError::refused(
        StatusCode::SERVICE_UNAVAILABLE,
        timada_core::WRITE_NOT_TAKEN,
    ))
}
