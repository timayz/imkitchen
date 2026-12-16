//! What app knows of the aisles of each user: the groups they sort their
//! groceries into, those of the store they shop at, in the order they walk
//! it, and what they put in each.
//!
//! A user who made no aisle has no row. They are theirs alone: nothing is
//! read without saying whose is asked for.
//!
//! The aisles are a projection of their stream, under the id of their user
//! ([`AislesState`]), whose snapshot is their row of the `aisles` table,
//! kept by a projection subscription ([`subscription`]). A page loads
//! those of who reads it from the row and the events written after it
//! ([`of`]), so it shows them as the command its user just handed the api
//! left them.
//!
//! What is in an aisle is named by what an item goes by
//! (`Item::placed_as`), not by the item: it is there whatever the list
//! calls for, and whatever it is counted in.
//!
//! The aisles of a user whose account was deleted are deleted with it, and
//! lose their row.

use std::collections::BTreeMap;

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::aisles::{
    Aisles as AislesStream, Deleted, Made, Ordered, Placed, Removed, Renamed, TakenOut,
};
use serde::{Deserialize, Serialize};
use timada_core::db::{FromRow, Json};

use crate::db::Db;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-app/aisles";

/// One aisle of a user's store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aisle {
    pub id: String,
    pub name: String,
}

/// The aisles of a user.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aisles {
    /// In the order the user walks them.
    pub aisles: Vec<Aisle>,
    /// The id of the aisle of what is in one, by what it goes by.
    pub placed: BTreeMap<String, String>,
}

impl Aisles {
    /// The id of the aisle what goes by `name` is in.
    pub fn aisle_of(&self, name: &str) -> Option<&str> {
        self.placed.get(name).map(String::as_str)
    }
}

/// The aisles of a user, as their stream leaves them.
#[evento::projection]
#[derive(Debug)]
pub struct AislesState {
    aisles: Aisles,
    /// Gone with the account of their user.
    deleted: bool,
}

fn projection<E: Executor>(db: Db) -> Projection<E, AislesState> {
    Projection::new::<AislesStream>()
        .handler(on_made())
        .handler(on_renamed())
        .handler(on_removed())
        .handler(on_ordered())
        .handler(on_placed())
        .handler(on_taken_out())
        .handler(on_deleted())
        .data(db)
}

/// Keeps the row of the aisles of each user in `db` as their stream leaves
/// them.
pub fn subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, AislesState> {
    projection(db).subscription(SUBSCRIPTION)
}

#[evento::handler]
async fn on_made(event: Event<Made>, state: &mut AislesState) -> anyhow::Result<()> {
    state.aisles.aisles.push(Aisle {
        id: event.data.aisle_id.to_owned(),
        name: event.data.name.to_owned(),
    });
    Ok(())
}

#[evento::handler]
async fn on_renamed(event: Event<Renamed>, state: &mut AislesState) -> anyhow::Result<()> {
    let mut aisles = state.aisles.aisles.iter_mut();
    if let Some(aisle) = aisles.find(|aisle| aisle.id == event.data.aisle_id) {
        aisle.name = event.data.name.to_owned();
    }
    Ok(())
}

#[evento::handler]
async fn on_removed(event: Event<Removed>, state: &mut AislesState) -> anyhow::Result<()> {
    let removed = &event.data.aisle_id;
    state.aisles.aisles.retain(|aisle| &aisle.id != removed);
    state
        .aisles
        .placed
        .retain(|_, aisle_id| aisle_id != removed);
    Ok(())
}

/// Those the event names first, as it orders them, and the others after,
/// as they were among themselves.
#[evento::handler]
async fn on_ordered(event: Event<Ordered>, state: &mut AislesState) -> anyhow::Result<()> {
    let named = &event.data.aisle_ids;
    let place = |aisle: &Aisle| {
        let at = named.iter().position(|id| id == &aisle.id);
        at.unwrap_or(named.len())
    };
    state.aisles.aisles.sort_by_key(place);
    Ok(())
}

#[evento::handler]
async fn on_placed(event: Event<Placed>, state: &mut AislesState) -> anyhow::Result<()> {
    let Placed { name, aisle_id } = &event.data;
    if state
        .aisles
        .aisles
        .iter()
        .any(|aisle| &aisle.id == aisle_id)
    {
        let placed = &mut state.aisles.placed;
        placed.insert(name.to_owned(), aisle_id.to_owned());
    }
    Ok(())
}

#[evento::handler]
async fn on_taken_out(event: Event<TakenOut>, state: &mut AislesState) -> anyhow::Result<()> {
    state.aisles.placed.remove(&event.data.name);
    Ok(())
}

#[evento::handler]
async fn on_deleted(_event: Event<Deleted>, state: &mut AislesState) -> anyhow::Result<()> {
    state.aisles = Aisles::default();
    state.deleted = true;
    Ok(())
}

/// The row of the aisles of a user.
#[derive(FromRow)]
struct Kept {
    aisles: Json<Vec<Aisle>>,
    placed: Json<BTreeMap<String, String>>,
}

impl From<Kept> for Aisles {
    fn from(kept: Kept) -> Self {
        Self {
            aisles: kept.aisles.0,
            placed: kept.placed.0,
        }
    }
}

/// The row of the aisles of a user, and how far their stream was folded
/// into it.
#[derive(FromRow)]
struct Row {
    aisles: Json<Vec<Aisle>>,
    placed: Json<BTreeMap<String, String>>,
    cursor: String,
    aggregate_version: i64,
}

impl<E: Executor> Snapshot<E> for AislesState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        let row: Option<Row> = db
            .fetch_optional(
                "SELECT aisles, placed, cursor, aggregate_version FROM aisles WHERE owner_id = ?1",
                (context.id.as_str(),),
            )
            .await?;
        Ok(row.map(|row| AislesState {
            aisles: Aisles {
                aisles: row.aisles.0,
                placed: row.placed.0,
            },
            cursor: row.cursor,
            aggregate_version: row.aggregate_version as u16,
            ..Default::default()
        }))
    }

    /// Deleted aisles lose their row: loading them again folds their
    /// stream from the start, which says they are deleted.
    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        if self.deleted {
            db.execute(
                "DELETE FROM aisles WHERE owner_id = ?1",
                (context.id.as_str(),),
            )
            .await?;
            return Ok(());
        }
        db.execute(
            "INSERT INTO aisles (owner_id, aisles, placed, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (owner_id) DO UPDATE SET aisles = excluded.aisles,
                placed = excluded.placed, cursor = excluded.cursor,
                aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                Json(&self.aisles.aisles).to_text()?,
                Json(&self.aisles.placed).to_text()?,
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        Ok(())
    }
}

/// The aisles of `owner_id`, as their row holds them: a moment behind the
/// commands. None for a user who made none.
pub async fn row_of(db: &Db, owner_id: &str) -> anyhow::Result<Aisles> {
    let kept: Option<Kept> = db
        .fetch_optional(
            "SELECT aisles, placed FROM aisles WHERE owner_id = ?1",
            (owner_id,),
        )
        .await?;
    Ok(kept.map(Into::into).unwrap_or_default())
}

/// The aisles of `owner_id`, as their stream leaves them: their row and
/// the events written after it, read from the api. None for a user who
/// made none.
pub async fn of<E: Executor>(executor: &E, db: &Db, owner_id: &str) -> anyhow::Result<Aisles> {
    let state = projection(db.clone())
        .load(owner_id)
        .execute(executor)
        .await?;
    Ok(state.map(|state| state.aisles).unwrap_or_default())
}
