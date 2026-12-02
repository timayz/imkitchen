//! What admin knows of the names of ingredients: those the recipes take,
//! with how many recipes take each, and what the administrators said of
//! them: which are the same thing, and which were looked at.
//!
//! The names the recipes take are read from `ingredient_uses`, which the
//! recipes keep ([`crate::recipes`]): names and counts, nothing of whose
//! recipes. A name is one as it is compared
//! (`imkitchen_aggregates::recipe::name::key`), shown as most recipes
//! spell it.
//!
//! What is said of the names is a projection of their one stream
//! (`imkitchen_aggregates::ingredients`), whose snapshot is the one row of
//! the `ingredient_names` table, kept by a projection subscription
//! ([`subscription`]). The page loads it from the row and the events
//! written after it ([`said`]), so it shows what the command an
//! administrator just handed the api left.

use std::collections::{BTreeMap, BTreeSet};

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::ingredients::{Apart, IngredientNames, STREAM, Same, SameNames, Seen};
use timada_core::db::{FromRow, Json, search_key};

use crate::db::Db;

/// The cursor identity of the subscription, in the store.
pub const SUBSCRIPTION: &str = "imkitchen-admin/ingredient-names";

/// What the administrators said of the names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// The names said to be the same as another one.
    pub same: SameNames,
    /// The names that were looked at.
    pub seen: BTreeSet<String>,
}

impl Said {
    /// Whether somebody looked at `name`: said so, or said it the same as
    /// another.
    pub fn looked_at(&self, name: &str) -> bool {
        self.seen.contains(name) || self.same.grouped(name)
    }
}

/// What is said of the names, as their stream leaves it.
#[evento::projection]
#[derive(Debug)]
pub struct NamesState {
    said: Said,
}

fn projection<E: Executor>(db: Db) -> Projection<E, NamesState> {
    Projection::new::<IngredientNames>()
        .handler(on_same())
        .handler(on_apart())
        .handler(on_seen())
        .data(db)
}

/// Keeps the row of the names in `db` as their stream leaves them.
pub fn subscription<E: Executor>(db: Db) -> ProjectionSubscription<E, NamesState> {
    projection(db).subscription(SUBSCRIPTION)
}

#[evento::handler]
async fn on_same(event: Event<Same>, state: &mut NamesState) -> anyhow::Result<()> {
    let said = event.data.names.iter().map(String::as_str);
    state.said.same.say_same(said, &event.data.same_as);
    Ok(())
}

#[evento::handler]
async fn on_apart(event: Event<Apart>, state: &mut NamesState) -> anyhow::Result<()> {
    state.said.same.set_apart(&event.data.name);
    // Whoever took it out looked at it.
    state.said.seen.insert(event.data.name.to_owned());
    Ok(())
}

#[evento::handler]
async fn on_seen(event: Event<Seen>, state: &mut NamesState) -> anyhow::Result<()> {
    state.said.seen.extend(event.data.names.iter().cloned());
    Ok(())
}

/// The row of the names.
#[derive(FromRow)]
struct Kept {
    same: Json<BTreeMap<String, String>>,
    seen: Json<BTreeSet<String>>,
}

impl From<Kept> for Said {
    fn from(kept: Kept) -> Self {
        Self {
            same: kept.same.0.into(),
            seen: kept.seen.0,
        }
    }
}

/// The row of the names, and how far their stream was folded into it.
#[derive(FromRow)]
struct Row {
    same: Json<BTreeMap<String, String>>,
    seen: Json<BTreeSet<String>>,
    cursor: String,
    aggregate_version: i64,
}

impl<E: Executor> Snapshot<E> for NamesState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        let row: Option<Row> = db
            .fetch_optional(
                "SELECT same, seen, cursor, aggregate_version FROM ingredient_names
                 WHERE id = ?1",
                (context.id.as_str(),),
            )
            .await?;
        Ok(row.map(|row| NamesState {
            said: Said {
                same: row.same.0.into(),
                seen: row.seen.0,
            },
            cursor: row.cursor,
            aggregate_version: row.aggregate_version as u16,
            ..Default::default()
        }))
    }

    async fn take_snapshot(&self, context: &Context<'_, E>) -> anyhow::Result<()> {
        let db: Db = context.extract();
        let same: BTreeMap<String, String> = self.said.same.clone().into();
        db.execute(
            "INSERT INTO ingredient_names (id, same, seen, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET same = excluded.same, seen = excluded.seen,
                cursor = excluded.cursor, aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                Json(&same).to_text()?,
                Json(&self.said.seen).to_text()?,
                self.cursor.as_str(),
                i64::from(self.aggregate_version),
            ),
        )
        .await?;
        Ok(())
    }
}

/// What is said of the names, as their row holds it: a moment behind the
/// commands.
pub async fn row(db: &Db) -> anyhow::Result<Said> {
    let kept: Option<Kept> = db
        .fetch_optional(
            "SELECT same, seen FROM ingredient_names WHERE id = ?1",
            (STREAM,),
        )
        .await?;
    Ok(kept.map(Into::into).unwrap_or_default())
}

/// What is said of the names, as their stream leaves it: their row and
/// the events written after it, read from the api.
pub async fn said<E: Executor>(executor: &E, db: &Db) -> anyhow::Result<Said> {
    let state = projection(db.clone())
        .load(STREAM)
        .execute(executor)
        .await?;
    Ok(state.map(|state| state.said).unwrap_or_default())
}

/// How many recipes spell a name one way.
#[derive(FromRow)]
struct Spelled {
    key: String,
    name: String,
    recipes: i64,
}

/// A name the recipes take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// As it is compared.
    pub key: String,
    /// As most of the recipes that take it spell it.
    pub name: String,
    /// How many recipes take it.
    pub recipes: u64,
}

/// Every name the recipes take, as far as admin has followed them, in no
/// order.
pub async fn named(db: &Db) -> anyhow::Result<Vec<Named>> {
    let spelled: Vec<Spelled> = db
        .fetch_all(
            "SELECT key, name, count(*) AS recipes FROM ingredient_uses
             GROUP BY key, name ORDER BY key, recipes DESC, name",
            (),
        )
        .await?;
    let mut names: Vec<Named> = Vec::new();
    for one in spelled {
        let recipes = one.recipes.max(0) as u64;
        match names.last_mut().filter(|last| last.key == one.key) {
            // The spellings of a name come the most used first.
            Some(last) => last.recipes += recipes,
            None => names.push(Named {
                key: one.key,
                name: one.name,
                recipes,
            }),
        }
    }
    Ok(names)
}

/// A name as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub named: Named,
    /// Whether somebody looked at it.
    pub looked_at: bool,
    /// The name it is said to be the same as, when it is: as it is
    /// compared.
    pub same_as: Option<String>,
    /// The names said to be the same as it, as they are compared.
    pub members: Vec<String>,
}

/// `names` as the page lists them: those nobody looked at first, so that
/// what new imports bring is seen, then the most taken first, by name
/// among those taken as much. With `q`, those whose name holds it,
/// whatever the case and the accents.
pub fn listed(names: Vec<Named>, said: &Said, q: Option<&str>) -> Vec<Listed> {
    let q = q.map(search_key);
    let mut listed: Vec<Listed> = names
        .into_iter()
        .filter(|named| {
            q.as_deref()
                .is_none_or(|q| named.key.contains(q) || search_key(&named.name).contains(q))
        })
        .map(|named| {
            let head = said.same.head(&named.key);
            Listed {
                looked_at: said.looked_at(&named.key),
                same_as: Some(head.to_owned()).filter(|head| *head != named.key),
                members: said.same.members(&named.key).map(str::to_owned).collect(),
                named,
            }
        })
        .collect();
    listed.sort_by(|a, b| {
        let by = |one: &Listed| (one.looked_at, std::cmp::Reverse(one.named.recipes));
        by(a)
            .cmp(&by(b))
            .then_with(|| a.named.key.cmp(&b.named.key))
    });
    listed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(key: &str, recipes: u64) -> Named {
        Named {
            key: key.to_owned(),
            name: key.to_uppercase(),
            recipes,
        }
    }

    #[test]
    fn the_names_nobody_looked_at_come_first_then_the_most_taken() {
        let mut said = Said::default();
        said.same.say_same(["tomate bien mure"], "tomate");
        said.seen.insert("sel".to_owned());
        let names = vec![
            named("sel", 9),
            named("tomate", 7),
            named("ail", 2),
            named("tomate bien mure", 1),
            named("farine", 5),
            named("beurre", 5),
        ];

        let all = listed(names.clone(), &said, None);
        let keys: Vec<&str> = all.iter().map(|one| one.named.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "beurre",
                "farine",
                "ail",
                "sel",
                "tomate",
                "tomate bien mure"
            ]
        );
        assert_eq!(all[4].members, ["tomate bien mure"]);
        assert_eq!(all[5].same_as.as_deref(), Some("tomate"));
        assert!(!all[0].looked_at && all[3].looked_at && all[4].looked_at);

        // Searched whatever the case and the accents.
        let found = listed(names, &said, Some("Mûre"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].named.key, "tomate bien mure");
    }
}
