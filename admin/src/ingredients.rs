//! What admin knows of the names of ingredients: those the recipes take,
//! with how many recipes take each, and what the administrators said of
//! them: which are the same thing, which were looked at, and which are
//! not the same though they look it.
//!
//! Saying which names are the same is endless work if every group is made
//! by hand, and most are plain to see: a name whose words hold those of
//! another one ("tomates bien mûres" holds "tomate"). Those are proposed
//! ([`proposals`]); nothing is merged before an administrator confirms,
//! for "concentré de tomate" holds "tomate" and is not it.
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

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use evento::Executor;
use evento::metadata::Event;
use evento::projection::{Context, Projection, ProjectionSubscription, Snapshot};
use imkitchen_aggregates::ingredients::{
    Apart, IngredientNames, Refused, STREAM, Same, SameNames, Seen,
};
use imkitchen_aggregates::recipe::uses::naming;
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
    /// The names said not to be the same as one they look like, each with
    /// that one: what is proposed no more.
    pub refused: BTreeSet<(String, String)>,
}

impl Said {
    /// Whether somebody looked at `name`: said so, or said it the same as
    /// another.
    pub fn looked_at(&self, name: &str) -> bool {
        self.seen.contains(name) || self.same.grouped(name)
    }

    /// Whether `name` was said not to be the same as `same_as`.
    fn refuses(&self, name: &str, same_as: &str) -> bool {
        let pair = (name.to_owned(), same_as.to_owned());
        self.refused.contains(&pair)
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
        .handler(on_refused())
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
    let name = &event.data.name;
    // Taken out of the group it was in, it is not proposed back into it.
    let head = state.said.same.head(name).to_owned();
    if head != *name {
        state.said.refused.insert((name.to_owned(), head));
    }
    state.said.same.set_apart(name);
    // Whoever took it out looked at it.
    state.said.seen.insert(name.to_owned());
    Ok(())
}

#[evento::handler]
async fn on_refused(event: Event<Refused>, state: &mut NamesState) -> anyhow::Result<()> {
    let Refused { name, same_as, .. } = &event.data;
    state
        .said
        .refused
        .insert((name.to_owned(), same_as.to_owned()));
    // Whoever refused it looked at it.
    state.said.seen.insert(name.to_owned());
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
    refused: Json<BTreeSet<(String, String)>>,
}

impl From<Kept> for Said {
    fn from(kept: Kept) -> Self {
        Self {
            same: kept.same.0.into(),
            seen: kept.seen.0,
            refused: kept.refused.0,
        }
    }
}

/// The row of the names, and how far their stream was folded into it.
#[derive(FromRow)]
struct Row {
    same: Json<BTreeMap<String, String>>,
    seen: Json<BTreeSet<String>>,
    refused: Json<BTreeSet<(String, String)>>,
    cursor: String,
    aggregate_version: i64,
}

impl<E: Executor> Snapshot<E> for NamesState {
    async fn restore(context: &Context<'_, E>) -> anyhow::Result<Option<Self>> {
        let db: Db = context.extract();
        let row: Option<Row> = db
            .fetch_optional(
                "SELECT same, seen, refused, cursor, aggregate_version FROM ingredient_names
                 WHERE id = ?1",
                (context.id.as_str(),),
            )
            .await?;
        Ok(row.map(|row| NamesState {
            said: Said {
                same: row.same.0.into(),
                seen: row.seen.0,
                refused: row.refused.0,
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
            "INSERT INTO ingredient_names (id, same, seen, refused, cursor, aggregate_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET same = excluded.same, seen = excluded.seen,
                refused = excluded.refused, cursor = excluded.cursor,
                aggregate_version = excluded.aggregate_version",
            (
                context.id.as_str(),
                Json(&same).to_text()?,
                Json(&self.said.seen).to_text()?,
                Json(&self.said.refused).to_text()?,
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
            "SELECT same, seen, refused FROM ingredient_names WHERE id = ?1",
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
        let by = |one: &Listed| (one.looked_at, Reverse(one.named.recipes));
        by(a)
            .cmp(&by(b))
            .then_with(|| a.named.key.cmp(&b.named.key))
    });
    listed
}

/// Two names that look the same: `name` and the one it is proposed to be
/// the same as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub name: Named,
    pub same_as: Named,
}

impl Proposal {
    /// How many recipes take one or the other: what confirming it merges.
    pub fn recipes(&self) -> u64 {
        self.name.recipes + self.same_as.recipes
    }
}

/// The names of `names` that look the same as another one, each with that
/// one: a name whose naming words (`uses::naming`) hold all those of
/// another, more taken, one. "tomates bien mûres" is proposed as "tomate";
/// so is "concentré de tomate", which an administrator refuses.
///
/// A name is proposed once, as the most taken of those it looks like, and
/// as the head of the group that one is in. It is not when it is in a
/// group already, nor as one it was said not to be the same as
/// (`said.refused`). Of two names taken as much, the one with more words
/// is proposed as the other. They come by how many recipes they would
/// merge, the most first.
pub fn proposals(names: &[Named], said: &Said) -> Vec<Proposal> {
    let words: Vec<BTreeSet<String>> = names
        .iter()
        .map(|named| naming(&named.key).into_iter().collect())
        .collect();
    // The names each word is in, by their place.
    let mut holding: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (place, words) in words.iter().enumerate() {
        for word in words {
            holding.entry(word.as_str()).or_default().push(place);
        }
    }
    let by_key: BTreeMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(place, named)| (named.key.as_str(), place))
        .collect();
    // What sets the one a name is proposed as before the name: more
    // recipes, then fewer words, then a shorter name.
    let rank = |place: usize| {
        let named = &names[place];
        (
            Reverse(named.recipes),
            words[place].len(),
            named.key.len(),
            named.key.as_str(),
        )
    };

    let mut proposals: Vec<Proposal> = Vec::new();
    for (place, named) in names.iter().enumerate() {
        if words[place].is_empty() || said.same.head(&named.key) != named.key {
            continue;
        }
        let like: BTreeSet<usize> = words[place]
            .iter()
            .flat_map(|word| holding[word.as_str()].iter().copied())
            .filter(|other| *other != place && words[*other].is_subset(&words[place]))
            .filter(|other| rank(*other) < rank(place))
            .collect();
        // As the head of the group the one it looks like is in, when the
        // recipes take that head.
        let same_as = like
            .into_iter()
            .filter_map(|other| {
                let head = said.same.head(&names[other].key);
                let refused =
                    said.refuses(&named.key, &names[other].key) || said.refuses(&named.key, head);
                (!refused && head != named.key).then_some((other, head))
            })
            .min_by_key(|(other, _)| rank(*other))
            .map(|(other, head)| by_key.get(head).copied().unwrap_or(other));
        if let Some(same_as) = same_as {
            proposals.push(Proposal {
                name: named.clone(),
                same_as: names[same_as].clone(),
            });
        }
    }
    proposals.sort_by(|a, b| {
        let by = |one: &Proposal| Reverse(one.recipes());
        by(a).cmp(&by(b)).then_with(|| a.name.key.cmp(&b.name.key))
    });
    proposals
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

    fn proposed(names: &[Named], said: &Said) -> Vec<(String, String)> {
        proposals(names, said)
            .into_iter()
            .map(|one| (one.name.key, one.same_as.key))
            .collect()
    }

    fn pair(name: &str, same_as: &str) -> (String, String) {
        (name.to_owned(), same_as.to_owned())
    }

    #[test]
    fn a_name_that_holds_the_words_of_another_is_proposed_as_it() {
        let names = vec![
            named("tomate", 7),
            named("tomate bien mure", 1),
            named("concentre de tomate", 3),
            named("lait", 9),
            named("lait de coco", 2),
            named("ail", 1),
            named("ail hache", 1),
            named("sel", 4),
            named("de la", 2),
            // "frais" says how it comes, not what it is.
            named("oeuf frai", 6),
            named("oeuf", 2),
        ];
        let mut said = Said::default();

        assert_eq!(
            proposed(&names, &said),
            [
                pair("lait de coco", "lait"),
                pair("concentre de tomate", "tomate"),
                pair("oeuf", "oeuf frai"),
                pair("tomate bien mure", "tomate"),
                // Taken as much: the one with more words as the other.
                pair("ail hache", "ail"),
            ],
            "by how many recipes they would merge"
        );

        // Refused, it is proposed no more; confirmed, neither.
        said.refused.insert(pair("lait de coco", "lait"));
        said.same.say_same(["tomate bien mure"], "tomate");
        assert_eq!(
            proposed(&names, &said),
            [
                pair("concentre de tomate", "tomate"),
                pair("oeuf", "oeuf frai"),
                pair("ail hache", "ail"),
            ]
        );
    }

    #[test]
    fn a_name_is_proposed_as_the_head_of_the_group_the_other_is_in() {
        let names = vec![
            named("tomato", 1),
            named("tomate", 7),
            named("tomate ronde", 2),
            named("tomate ronde bio", 1),
        ];
        let mut said = Said::default();
        said.same.say_same(["tomate"], "tomato");

        // The most taken of those it looks like, as what that one goes by.
        assert_eq!(
            proposed(&names, &said),
            [
                pair("tomate ronde", "tomato"),
                pair("tomate ronde bio", "tomato"),
            ]
        );
        // Not as the head it was said not to be the same as.
        said.refused.insert(pair("tomate ronde", "tomato"));
        assert_eq!(
            proposed(&names, &said),
            [pair("tomate ronde bio", "tomato")]
        );
    }
}
