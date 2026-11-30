//! What there is to buy: the ingredients of every meal of a user's list,
//! each scaled to the people the meal is cooked for, the same ones merged
//! across the units of one kind (`imkitchen_aggregates::groceries::items`,
//! which app works its own out with).
//!
//! Nothing of it is kept: it is worked out from the list and from its
//! recipes as their streams leave them, so it follows whatever changes in
//! either without a moment's delay. What the recipes take is read from the
//! tables of the recipes and of the plats, a read each whatever the list
//! holds, but for those a table is behind on, which are read from their
//! streams (`crate::rows`).

use std::collections::HashMap;

use evento::Executor;
pub use imkitchen_aggregates::groceries::items::{Item, same_amount};
use imkitchen_aggregates::groceries::items::{Portion, id_of, merge};
use imkitchen_aggregates::list::Meal;

use crate::db::Db;
use crate::{list, plats, recipes};

/// What `owner_id` has to buy to cook their list as it stands. A plat is
/// each of its recipes; a meal that was deleted and is not off the list
/// yet takes nothing.
///
/// The meals are read from the tables of `db` where they are as far as
/// the streams; without it, each from its stream. With `item_id`, that
/// item alone is answered, when the list calls for it, of the amount it
/// has among all of them: the ingredients read are those of the recipes
/// that take it.
pub async fn of<E: Executor>(
    executor: &E,
    db: Option<&Db>,
    owner_id: &str,
    item_id: Option<&str>,
) -> anyhow::Result<Vec<Item>> {
    let entries = list::entries_of(executor, owner_id).await?;
    let plat_ids: Vec<String> = entries
        .iter()
        .filter_map(|entry| match &entry.meal {
            Meal::Plat(id) => Some(id.clone()),
            Meal::Recipe(_) => None,
        })
        .collect();
    let plats = plats::recipe_ids_in(executor, db, owner_id, &plat_ids).await?;
    // The recipes each meal is made of, in the order of the list: the
    // amounts are summed in that order, whatever is read of them.
    let meals: Vec<(u32, Vec<String>)> = entries
        .into_iter()
        .map(|entry| match entry.meal {
            Meal::Recipe(id) => (entry.servings, vec![id]),
            Meal::Plat(id) => (entry.servings, plats.get(&id).cloned().unwrap_or_default()),
        })
        .collect();
    let recipe_ids: Vec<String> = meals
        .iter()
        .flat_map(|(_, recipe_ids)| recipe_ids.clone())
        .collect();
    let recipes: HashMap<String, recipes::Taken> =
        recipes::taken(executor, db, owner_id, &recipe_ids, item_id).await?;

    let mut portions = Vec::new();
    for (servings, recipe_ids) in meals {
        for recipe in recipe_ids.iter().filter_map(|id| recipes.get(id)) {
            let factor = f64::from(servings) / f64::from(recipe.servings.max(1));
            let taken = recipe.ingredients.iter();
            let taken = taken.filter(|one| item_id.is_none_or(|id| id_of(one) == id));
            portions.extend(taken.map(|ingredient| Portion {
                ingredient: ingredient.clone(),
                factor,
            }));
        }
    }
    Ok(merge(portions))
}
