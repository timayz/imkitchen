//! What app knows of the names of ingredients an administrator said are
//! the same thing: "courgette" and "zucchini", "tomates bien mûres" and
//! "tomate". They are said once for everybody, and the groceries of every
//! user merge by them ([`crate::groceries`]), so that app works out the
//! same items, under the same ids, as the api does.
//!
//! The names are a projection of their one stream
//! (`imkitchen_aggregates::ingredients`), whose snapshot is the one row of
//! the `ingredient_names` table, kept by a projection subscription
//! ([`subscription`]). The groceries of a page read them from the row and
//! the events written after it ([`of`]).
//!
//! Nothing was said while there is no row: no name is the same as another.

use std::collections::BTreeMap;

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::ingredients::{Apart, IngredientNames, STREAM, Same, SameNames};
use timada_core::db::{FromRow, Json};

use crate::db::Db;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-app/ingredient-names";

/// The names, as their stream leaves them.
#[evento::projection]
#[derive(Debug)]
pub struct NamesState {
    same: SameNames,
}

fn projection<E: Executor>(db: Db) -> Projection<E, NamesState> {
    Projection::new::<IngredientNames>()
        .handler(on_same())
        .handler(on_apart())
        .data(db)
}

/// Keeps the row of the names in `db` as their stream leaves them.
pub fn subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, NamesState> {
    projection(db).subscription(SUBSCRIPTION)
}

#[evento::handler]
async fn on_same(event: Event<Same>, state: &mut NamesState) -> anyhow::Result<()> {
    let said = event.data.names.iter().map(String::as_str);
    state.same.say_same(said, &event.data.same_as);
    Ok(())
}

#[evento::handler]
async fn on_apart(event: Event<Apart>, state: &mut NamesState) -> anyhow::Result<()> {
    state.same.set_apart(&event.data.name);
    Ok(())
}

/// The row of the names.
#[derive(FromRow)]
struct Kept {
    same: Json<BTreeMap<String, String>>,
}

/// The row of the names, and how far their stream was folded into it.
#[derive(FromRow)]
struct Row {
    same: Json<BTreeMap<String, String>>,
    cursor: String,
    aggregate_version: i64,
}

impl<E: Executor> Snapshot<E> for NamesState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        let row: Option<Row> = db
            .fetch_optional(
                "SELECT same, cursor, aggregate_version FROM ingredient_names WHERE id = ?1",
                (context.id.as_str(),),
            )
            .await?;
        Ok(row.map(|row| NamesState {
            same: row.same.0.into(),
            cursor: row.cursor,
            aggregate_version: row.aggregate_version as u16,
            ..Default::default()
        }))
    }

    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        let same: BTreeMap<String, String> = self.same.clone().into();
        db.execute(
            "INSERT INTO ingredient_names (id, same, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET same = excluded.same, cursor = excluded.cursor,
                aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                Json(&same).to_text()?,
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        Ok(())
    }
}

/// The names said to be the same as another one, as their row holds them:
/// a moment behind the commands.
pub async fn row(db: &Db) -> anyhow::Result<SameNames> {
    let kept: Option<Kept> = db
        .fetch_optional("SELECT same FROM ingredient_names WHERE id = ?1", (STREAM,))
        .await?;
    Ok(kept.map(|kept| kept.same.0.into()).unwrap_or_default())
}

/// The names said to be the same as another one, as their stream leaves
/// them: their row and the events written after it, read from the api.
pub async fn of<E: Executor>(executor: &E, db: &Db) -> anyhow::Result<SameNames> {
    let state = projection(db.clone())
        .load(STREAM)
        .execute(executor)
        .await?;
    Ok(state.map(|state| state.same).unwrap_or_default())
}
