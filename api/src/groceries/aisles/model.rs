//! The write side of a user's aisles: what their stream says of them, and
//! the commands of the user.
//!
//! The stream is under the id of the user, and starts with the first
//! aisle they make. It holds the aisles in the order the user walks them,
//! and what they put in each: the name an item goes by
//! (`Item::placed_as`), not the item, so it holds whatever the list calls
//! for and however much.
//!
//! The state folds every event of the stream (`strict()`), so the version
//! it holds, which a write goes out at, is never stale. It is snapshotted
//! in the node's store: a load reads the snapshot and the events written
//! after it. The snapshot is the state as bitcode lays it out: a change to
//! [`AislesState`] or to [`Aisle`] comes with a `.revision()` on
//! [`projection`], which has the snapshots taken before it folded again.
//!
//! A stream holds 65 535 versions: past [`EVENTS_MAX`] nothing more is
//! taken of what the user says of their aisles, which stay as they are.
//!
//! The aisles of a user whose account was deleted are deleted with it
//! ([`delete`]): there is none, and none is made.

use std::collections::HashMap;

use axum::http::StatusCode;
use evento::metadata::Event;
use evento::{Executor, Projection, ProjectionAggregate, WriteBuilder, WriteError};
use imkitchen_aggregates::aisles::{
    Aisles, Deleted, Made, Ordered, Placed, Removed, Renamed, TakenOut,
};
use ulid::Ulid;

use super::{AISLE_NOT_FOUND, AISLES_FULL};
use crate::error::{ApiError, ApiResult, SIGNED_OUT};

/// How many times a write that lost to another on the same aisles is made
/// again, over the aisles as the other left them.
const WRITE_ATTEMPTS: u32 = 3;

/// How many aisles a user has at most.
pub const AISLES_MAX: usize = 30;

/// How many events the stream of a user's aisles takes.
const EVENTS_MAX: u16 = 60_000;

/// One aisle of a user's store.
#[derive(Debug, Clone, PartialEq, Eq, bitcode::Encode, bitcode::Decode)]
pub struct Aisle {
    pub id: String,
    pub name: String,
}

/// The aisles of a user as their stream leaves them.
#[evento::projection(
    id = id,
    name = "imkitchen/AislesState",
    bitcode::Encode,
    bitcode::Decode
)]
#[derive(Debug, PartialEq)]
pub struct AislesState {
    /// The id of the user.
    pub id: String,
    /// The aisles, in the order the user walks them.
    pub aisles: Vec<Aisle>,
    /// The id of the aisle of what is in one, by the name it goes by.
    pub placed: HashMap<String, String>,
    /// The account of the user was deleted, and their aisles with it.
    pub deleted: bool,
}

impl AislesState {
    /// The id of the aisle what goes by `name` is in.
    pub fn aisle_of(&self, name: &str) -> Option<&str> {
        self.placed.get(name).map(String::as_str)
    }

    fn has(&self, aisle_id: &str) -> bool {
        self.aisles.iter().any(|aisle| aisle.id == aisle_id)
    }

    /// The ids of the aisles with those of `aisle_ids` first, as it orders
    /// them, and the others after, as they are among themselves. An id
    /// that is no aisle's, or that comes again, counts for nothing.
    fn ordered(&self, aisle_ids: &[String]) -> Vec<String> {
        let mut ordered: Vec<String> = Vec::with_capacity(self.aisles.len());
        for id in aisle_ids {
            if self.has(id) && !ordered.contains(id) {
                ordered.push(id.to_owned());
            }
        }
        for aisle in &self.aisles {
            if !ordered.contains(&aisle.id) {
                ordered.push(aisle.id.to_owned());
            }
        }
        ordered
    }
}

fn projection<E: Executor>() -> Projection<E, AislesState> {
    Projection::new::<Aisles>()
        .handler(on_made())
        .handler(on_renamed())
        .handler(on_removed())
        .handler(on_ordered())
        .handler(on_placed())
        .handler(on_taken_out())
        .handler(on_deleted())
        .strict()
}

#[evento::handler]
async fn on_made(event: Event<Made>, aisles: &mut AislesState) -> anyhow::Result<()> {
    aisles.id = event.aggregate_id.to_owned();
    aisles.aisles.push(Aisle {
        id: event.data.aisle_id.to_owned(),
        name: event.data.name.to_owned(),
    });
    Ok(())
}

#[evento::handler]
async fn on_renamed(event: Event<Renamed>, aisles: &mut AislesState) -> anyhow::Result<()> {
    let renamed = aisles
        .aisles
        .iter_mut()
        .find(|aisle| aisle.id == event.data.aisle_id);
    if let Some(aisle) = renamed {
        aisle.name = event.data.name.to_owned();
    }
    Ok(())
}

#[evento::handler]
async fn on_removed(event: Event<Removed>, aisles: &mut AislesState) -> anyhow::Result<()> {
    let removed = &event.data.aisle_id;
    aisles.aisles.retain(|aisle| &aisle.id != removed);
    aisles.placed.retain(|_, aisle_id| aisle_id != removed);
    Ok(())
}

#[evento::handler]
async fn on_ordered(event: Event<Ordered>, aisles: &mut AislesState) -> anyhow::Result<()> {
    let ordered = aisles.ordered(&event.data.aisle_ids);
    let place = |aisle: &Aisle| ordered.iter().position(|id| id == &aisle.id);
    aisles.aisles.sort_by_key(place);
    Ok(())
}

#[evento::handler]
async fn on_placed(event: Event<Placed>, aisles: &mut AislesState) -> anyhow::Result<()> {
    let Placed { name, aisle_id } = &event.data;
    if aisles.has(aisle_id) {
        aisles.placed.insert(name.to_owned(), aisle_id.to_owned());
    }
    Ok(())
}

#[evento::handler]
async fn on_taken_out(event: Event<TakenOut>, aisles: &mut AislesState) -> anyhow::Result<()> {
    aisles.placed.remove(&event.data.name);
    Ok(())
}

#[evento::handler]
async fn on_deleted(event: Event<Deleted>, aisles: &mut AislesState) -> anyhow::Result<()> {
    aisles.id = event.aggregate_id.to_owned();
    aisles.aisles.clear();
    aisles.placed.clear();
    aisles.deleted = true;
    Ok(())
}

/// The aisles of `user_id` as their stream leaves them, none for a user
/// who made none.
pub async fn load<E: Executor>(executor: &E, user_id: &str) -> anyhow::Result<AislesState> {
    let aisles = projection().load(user_id).execute(executor).await?;
    Ok(aisles.unwrap_or_default())
}

fn not_found() -> ApiError {
    ApiError::refused(StatusCode::NOT_FOUND, AISLE_NOT_FOUND)
}

/// Makes an aisle of `user_id` that goes by `name`, after those they
/// have, and answers it.
pub async fn make<E: Executor>(executor: &E, user_id: &str, name: &str) -> ApiResult<Aisle> {
    let aisle = Aisle {
        id: Ulid::generate().to_string(),
        name: name.to_owned(),
    };
    write(executor, user_id, |aisles, write| {
        if aisles.aisles.len() >= AISLES_MAX {
            return Err(ApiError::refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                AISLES_FULL,
            ));
        }
        write.event(&Made {
            aisle_id: aisle.id.to_owned(),
            name: aisle.name.to_owned(),
        });
        Ok(true)
    })
    .await?;
    Ok(aisle)
}

/// Has the aisle `aisle_id` of `user_id` go by `name`; the name it has
/// writes nothing.
pub async fn rename<E: Executor>(
    executor: &E,
    user_id: &str,
    aisle_id: &str,
    name: &str,
) -> ApiResult<()> {
    write(executor, user_id, |aisles, write| {
        let mut all = aisles.aisles.iter();
        let aisle = all
            .find(|aisle| aisle.id == aisle_id)
            .ok_or_else(not_found)?;
        if aisle.name == name {
            return Ok(false);
        }
        write.event(&Renamed {
            aisle_id: aisle_id.to_owned(),
            name: name.to_owned(),
        });
        Ok(true)
    })
    .await
}

/// Removes the aisle `aisle_id` of `user_id`: what was in it is in no
/// aisle. One that is no more writes nothing.
pub async fn remove<E: Executor>(executor: &E, user_id: &str, aisle_id: &str) -> ApiResult<()> {
    write(executor, user_id, |aisles, write| {
        if !aisles.has(aisle_id) {
            return Ok(false);
        }
        write.event(&Removed {
            aisle_id: aisle_id.to_owned(),
        });
        Ok(true)
    })
    .await
}

/// Puts the aisles of `user_id` in the order of `aisle_ids`, those it does
/// not name after the others; the order they are in writes nothing.
pub async fn order<E: Executor>(
    executor: &E,
    user_id: &str,
    aisle_ids: &[String],
) -> ApiResult<()> {
    write(executor, user_id, |aisles, write| {
        let ordered = aisles.ordered(aisle_ids);
        if ordered
            .iter()
            .eq(aisles.aisles.iter().map(|aisle| &aisle.id))
        {
            return Ok(false);
        }
        write.event(&Ordered { aisle_ids: ordered });
        Ok(true)
    })
    .await
}

/// Puts what goes by `name` in the aisle `aisle_id` of `user_id`, `None`
/// for no aisle; where it already is writes nothing.
pub async fn place<E: Executor>(
    executor: &E,
    user_id: &str,
    name: &str,
    aisle_id: Option<&str>,
) -> ApiResult<()> {
    write(executor, user_id, |aisles, write| {
        if aisles.aisle_of(name) == aisle_id {
            return Ok(false);
        }
        match aisle_id {
            Some(aisle_id) if aisles.has(aisle_id) => write.event(&Placed {
                name: name.to_owned(),
                aisle_id: aisle_id.to_owned(),
            }),
            Some(_) => return Err(not_found()),
            None => write.event(&TakenOut {
                name: name.to_owned(),
            }),
        };
        Ok(true)
    })
    .await
}

/// Appends what `change` adds to the aisles of `user_id`, at the version
/// they were loaded at, 0 for a user who made none yet; `change` answers
/// `false` when there is nothing to write. A write another one got ahead
/// of is made again over the aisles as they now stand.
async fn write<E: Executor>(
    executor: &E,
    user_id: &str,
    change: impl Fn(&AislesState, &mut WriteBuilder) -> ApiResult<bool>,
) -> ApiResult<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let aisles = load(executor, user_id).await?;
        if aisles.deleted {
            return Err(ApiError::refused(StatusCode::UNAUTHORIZED, SIGNED_OUT));
        }
        let version = aisles.aggregate_version()?;
        let mut write = evento::append(user_id);
        write.original_version(version);
        if !change(&aisles, &mut write)? {
            return Ok(());
        }
        if version >= EVENTS_MAX {
            break;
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

/// Deletes the aisles of `user_id`, whose account was deleted: written for
/// a user who made none too, so that none is made afterwards. Those
/// deleted already write nothing.
pub async fn delete<E: Executor>(executor: &E, user_id: &str) -> anyhow::Result<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let aisles = load(executor, user_id).await?;
        if aisles.deleted {
            return Ok(());
        }
        let mut write = evento::append(user_id);
        write.original_version(aisles.aggregate_version()?);
        write.event(&Deleted);
        match write.commit(executor).await {
            Ok(_) => return Ok(()),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("the aisles of {user_id} kept being written by others")
}
