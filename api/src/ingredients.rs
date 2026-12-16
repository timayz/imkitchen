//! The names of ingredients an administrator says are the same thing:
//! what their one stream says of them, and the commands of the
//! administrators (`/v1/admin/ingredients/*`, in `crate::admin`).
//!
//! The groceries of every user merge by them
//! (`crate::groceries`): they are read with each list, as this node holds
//! them.
//!
//! The state folds every event of the stream (`strict()`), so the version
//! it holds, which a write goes out at, is never stale. It is snapshotted
//! in the node's store: a load reads the snapshot and the events written
//! after it. The snapshot is the state as bitcode lays it out: a change to
//! [`NamesState`] or to `SameNames` comes with a `.revision()` on
//! [`projection`], which has the snapshots taken before it folded again.
//!
//! A stream holds 65 535 versions: past [`EVENTS_MAX`] nothing more is
//! taken of what is said of the names, which stay as they are.

use axum::http::StatusCode;
use evento::metadata::Event;
use evento::{Executor, Projection, ProjectionAggregate, WriteBuilder, WriteError};
use imkitchen_aggregates::ingredients::{
    Apart, IngredientNames, Refused, STREAM, Same, SameNames, Seen,
};
use imkitchen_aggregates::recipe::name;

use crate::error::{ApiError, ApiResult};

/// How many times a write that lost to another on the names is made
/// again, over the names as the other left them.
const WRITE_ATTEMPTS: u32 = 3;

/// How many events the stream of the names takes.
const EVENTS_MAX: u16 = 60_000;

/// The names as their stream leaves them.
#[evento::projection(
    id = id,
    name = "imkitchen/IngredientNamesState",
    bitcode::Encode,
    bitcode::Decode
)]
#[derive(Debug, PartialEq)]
pub struct NamesState {
    /// The id of the stream.
    pub id: String,
    /// The names said to be the same as another one.
    pub same: SameNames,
}

fn projection<E: Executor>() -> Projection<E, NamesState> {
    Projection::new::<IngredientNames>()
        .handler(on_same())
        .handler(on_apart())
        .handler(on_seen())
        .handler(on_refused())
        .strict()
}

#[evento::handler]
async fn on_same(event: Event<Same>, names: &mut NamesState) -> anyhow::Result<()> {
    names.id = event.aggregate_id.to_owned();
    let said = event.data.names.iter().map(String::as_str);
    names.same.say_same(said, &event.data.same_as);
    Ok(())
}

#[evento::handler]
async fn on_apart(event: Event<Apart>, names: &mut NamesState) -> anyhow::Result<()> {
    names.id = event.aggregate_id.to_owned();
    names.same.set_apart(&event.data.name);
    Ok(())
}

/// Who looked at what merges nothing.
#[evento::handler]
async fn on_seen(event: Event<Seen>, names: &mut NamesState) -> anyhow::Result<()> {
    names.id = event.aggregate_id.to_owned();
    Ok(())
}

/// Two names said not to be the same are as they were.
#[evento::handler]
async fn on_refused(event: Event<Refused>, names: &mut NamesState) -> anyhow::Result<()> {
    names.id = event.aggregate_id.to_owned();
    Ok(())
}

/// The names said to be the same as another one, as their stream leaves
/// them: none when nothing was ever said.
pub async fn same<E: Executor>(executor: &E) -> anyhow::Result<SameNames> {
    let names = projection().load(STREAM).execute(executor).await?;
    Ok(names.map(|names| names.same).unwrap_or_default())
}

/// `names` as they are compared, each once, in their order: those that
/// are none ("") left out.
fn keys(names: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::with_capacity(names.len());
    for key in names.iter().map(|one| name::key(one)) {
        if !key.is_empty() && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Says `names` the same thing as `same_as`, however each is spelled, in
/// the name of the administrator `by`. What is so already writes nothing.
pub async fn say_same<E: Executor>(
    executor: &E,
    names: &[String],
    same_as: &str,
    by: &str,
) -> ApiResult<()> {
    let (names, same_as) = (keys(names), name::key(same_as));
    if same_as.is_empty() {
        return Ok(());
    }
    write(executor, |state, write| {
        let mut said = state.same.clone();
        said.say_same(names.iter().map(String::as_str), &same_as);
        if said == state.same {
            return false;
        }
        write.event(&Same {
            names: names.clone(),
            same_as: same_as.clone(),
            by: by.to_owned(),
        });
        true
    })
    .await
}

/// Takes `name` out of its group, in the name of the administrator `by`.
/// One that is in none writes nothing.
pub async fn set_apart<E: Executor>(executor: &E, name: &str, by: &str) -> ApiResult<()> {
    let name = name::key(name);
    write(executor, |state, write| {
        if !state.same.grouped(&name) {
            return false;
        }
        write.event(&Apart {
            name: name.clone(),
            by: by.to_owned(),
        });
        true
    })
    .await
}

/// Says the administrator `by` looked at `names`.
pub async fn see<E: Executor>(executor: &E, names: &[String], by: &str) -> ApiResult<()> {
    let names = keys(names);
    write(executor, |_, write| {
        if names.is_empty() {
            return false;
        }
        write.event(&Seen {
            names: names.clone(),
            by: by.to_owned(),
        });
        true
    })
    .await
}

/// Says `name` is not the same thing as `same_as`, which it looks like,
/// in the name of the administrator `by`: admin proposes it no more. It
/// merges nothing, and takes nothing apart.
pub async fn refuse<E: Executor>(
    executor: &E,
    name: &str,
    same_as: &str,
    by: &str,
) -> ApiResult<()> {
    let (name, same_as) = (name::key(name), name::key(same_as));
    write(executor, |_, write| {
        if name.is_empty() || same_as.is_empty() || name == same_as {
            return false;
        }
        write.event(&Refused {
            name: name.clone(),
            same_as: same_as.clone(),
            by: by.to_owned(),
        });
        true
    })
    .await
}

/// Appends what `change` adds to the names, at the version they were
/// loaded at, 0 when nothing was said yet; `change` answers `false` when
/// there is nothing to write. A write another one got ahead of is made
/// again over the names as they now stand.
async fn write<E: Executor>(
    executor: &E,
    change: impl Fn(&NamesState, &mut WriteBuilder) -> bool,
) -> ApiResult<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let names = projection().load(STREAM).execute(executor).await?;
        let names = names.unwrap_or_default();
        let version = names.aggregate_version()?;
        let mut write = evento::append(STREAM);
        write.original_version(version);
        if !change(&names, &mut write) {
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
