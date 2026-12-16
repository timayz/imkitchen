//! What there is to buy, worked out: the ingredients a list takes, each
//! scaled to the people its meal is cooked for, the same ones merged.
//!
//! The same thing is one item however its recipes spell it
//! ([`crate::recipe::name`]): "Tomates", "tomate" and "TOMATE" are one
//! thing to buy, named as most of them do. It is one item whatever its
//! recipes count it in too, with an amount for each unit they write
//! ([`Amount`]): flour is "500 g, 0.5 kg, 2 cups". What is written in the
//! same unit adds up, however the unit is spelled
//! ([`crate::recipe::units`]); nothing is turned into another unit, so an
//! amount reads as its recipes wrote it. A unit nobody knows is the text it
//! is, and adds up with itself alone.
//!
//! An amount is one to buy, so it is rounded up to what a shop sells
//! ([`bought`]): 333.333 g is 334 g, 1.3333 litres 1.4 litres and 3.333
//! cloves 4 cloves.
//!
//! Some names are the same thing and no rule tells: an administrator says
//! so ([`crate::ingredients`]), and an item is merged under the head of
//! the group its name is in. It is still named as its user's recipes spell
//! it: who writes "courgette" never reads "zucchini".
//!
//! The api works the groceries out from its streams and app from its read
//! models. Both do it here, so that an item is the same one to both: what
//! a user says of it is said of the ids of its amounts, and of how much
//! each was then of.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::ingredients::SameNames;
use crate::recipe::{Ingredient, name, units};

/// What amounts are told apart to: a recipe says no less of an
/// ingredient, and what adding up leaves under it is nothing.
const GRAIN: f64 = 0.001;

/// `quantity` of something counted in `unit` as it is bought: rounded up
/// to what the unit is bought by ([`units::step`]), so there is never less
/// than the list calls for, and never nothing. What adding up leaves
/// under a thousandth does not round up: three thirds are one.
fn bought(quantity: f64, unit: &str) -> f64 {
    let step = units::step(unit);
    let quantity = (quantity / GRAIN).round() * GRAIN;
    let steps = (quantity / step - GRAIN / 2.0).ceil().max(1.0);
    // Divided, not multiplied by a thousandth: 1.4 and not 1.4000000000000001.
    (steps * step / GRAIN).round() / (1.0 / GRAIN)
}

/// One thing to buy.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it is of, as one word: the same for the same thing whatever
    /// the list holds and whatever it is counted in.
    pub id: String,
    /// As most of the recipes that take it spell it, the first of them
    /// when as many spell it another way.
    pub name: String,
    /// What it is merged under: its name as it is compared
    /// ([`name::key`]), or the one that name is said to be the same as
    /// ([`SameNames::head`]). Never shown.
    pub key: String,
    /// How much the list calls for, an amount for each unit its recipes
    /// write, by unit, what is counted in none first. Never empty: an item
    /// no recipe says how much of ("salt") has the one amount, of nothing.
    pub amounts: Vec<Amount>,
}

impl Item {
    /// What the item goes by where its user sorts it
    /// ([`crate::aisles`]): what it is merged under, however its recipes
    /// spell it.
    pub fn placed_as(&self) -> String {
        self.key.clone()
    }
}

/// How much of an item the list calls for in one unit. What a user says of
/// an item is said of each of its amounts.
#[derive(Debug, Clone, PartialEq)]
pub struct Amount {
    /// What it is of and in what unit, as one word: the same whatever the
    /// list holds and however the unit is spelled.
    pub id: String,
    /// What it is counted in, as the first recipe that takes it wrote it;
    /// `None` for the thing itself ("2 eggs").
    pub unit: Option<String>,
    /// How much, in `unit`, rounded up to what is bought; `None` when no
    /// recipe says ("salt"). What is said of the amount is said of that
    /// much.
    pub quantity: Option<f64>,
}

/// What a meal takes of one thing: what its recipe says, and what that is
/// multiplied by for the people the meal is cooked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Portion {
    pub ingredient: Ingredient,
    pub factor: f64,
}

/// A unit nobody knows as it is compared: "Handful " is "handful".
fn folded(unit: &str) -> String {
    let words: Vec<&str> = unit.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The id of what is `name` counted in `unit`, both as they are compared:
/// of the item `name` itself without a unit.
fn item_id(name: &str, unit: &str) -> String {
    let digest = Sha256::digest(format!("{name}\n{unit}").as_bytes());
    digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What `unit` adds up under: the unit it is when it is a known one
/// ([`units::same`]), itself, folded, when nobody knows it; nothing for a
/// blank one.
fn unit_key(unit: &str) -> String {
    match units::same(unit) {
        Some(unit) => unit.to_owned(),
        None => folded(unit),
    }
}

/// Whether two amounts of an item are the same one, to what amounts are
/// rounded to.
pub fn same_amount(one: Option<f64>, other: Option<f64>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => (one - other).abs() < GRAIN / 2.0,
        (None, None) => true,
        _ => false,
    }
}

/// `portions` as items, by name: those of the same thing are one item,
/// with an amount for each unit they are written in, of the sum of what is
/// written in it, rounded up to what is bought ([`bought`]). A name is the
/// same whatever its case, its accents and
/// its plural, and the item is named as most of its portions spell it. A
/// unit is the same however it is spelled ("g", "Grammes"), and no unit is
/// turned into another: "500 g", "0.5 kg" and "1 cup" of flour are three
/// amounts of the one item. A unit nobody knows is the same as itself
/// alone. A portion without an amount adds nothing to an item that has
/// some.
///
/// The names `same` says are the same thing are one item too. Nothing is
/// read here: who asks hands the names over.
pub fn merge(portions: Vec<Portion>, same: &SameNames) -> Vec<Item> {
    let mut items: BTreeMap<String, Merged> = BTreeMap::new();
    for Portion { ingredient, factor } in portions {
        let key = same.head(&name::key(&ingredient.name)).to_owned();
        let Merged { amounts, spelled } = items.entry(key.clone()).or_default();
        if let Some(quantity) = ingredient.quantity {
            let unit = ingredient.unit.as_deref().unwrap_or_default().trim();
            let unit_key = unit_key(unit);
            let amount = amounts
                .entry(unit_key)
                .or_insert_with_key(|unit_key| Amount {
                    id: item_id(&key, unit_key),
                    unit: (!unit.is_empty()).then(|| unit.to_owned()),
                    quantity: None,
                });
            amount.quantity = Some(amount.quantity.unwrap_or(0.0) + quantity * factor);
        }
        match spelled
            .iter_mut()
            .find(|(name, _)| *name == ingredient.name)
        {
            Some((_, portions)) => *portions += 1,
            None => spelled.push((ingredient.name, 1)),
        }
    }
    items
        .into_iter()
        .map(|(key, Merged { amounts, spelled })| {
            // The first of those most portions spell: `max_by_key` would
            // keep the last.
            let most = spelled.iter().map(|(_, portions)| *portions).max();
            let name = spelled
                .into_iter()
                .find(|(_, portions)| Some(*portions) == most);
            let mut amounts: Vec<Amount> = amounts.into_values().collect();
            for amount in &mut amounts {
                let unit = amount.unit.as_deref().unwrap_or_default();
                amount.quantity = amount.quantity.map(|quantity| bought(quantity, unit));
            }
            if amounts.is_empty() {
                amounts.push(Amount {
                    id: item_id(&key, ""),
                    unit: None,
                    quantity: None,
                });
            }
            Item {
                id: item_id(&key, ""),
                name: name.map(|(name, _)| name).unwrap_or_default(),
                key,
                amounts,
            }
        })
        .collect()
}

/// An item as its portions add up: its amounts by what their unit adds up
/// under, and the ways its portions spell it, in the order they are met,
/// each with how many do.
#[derive(Default)]
struct Merged {
    amounts: BTreeMap<String, Amount>,
    spelled: Vec<(String, usize)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portion(name: &str, quantity: Option<f64>, unit: Option<&str>, factor: f64) -> Portion {
        Portion {
            ingredient: Ingredient {
                name: name.to_owned(),
                quantity,
                unit: unit.map(str::to_owned),
                note: None,
            },
            factor,
        }
    }

    fn merge_as_written(portions: Vec<Portion>) -> Vec<Item> {
        merge(portions, &SameNames::default())
    }

    /// Each item as it reads: its name, then its amounts.
    fn shown(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .map(|item| {
                let amounts: Vec<String> = item
                    .amounts
                    .iter()
                    .filter_map(|amount| {
                        let quantity = amount.quantity?;
                        Some(match &amount.unit {
                            Some(unit) => format!("{quantity} {unit}"),
                            None => quantity.to_string(),
                        })
                    })
                    .collect();
                format!("{}: {}", item.name, amounts.join(", "))
            })
            .collect()
    }

    #[test]
    fn the_same_thing_is_one_item_with_an_amount_for_each_unit() {
        let items = merge_as_written(vec![
            portion("Flour", Some(250.0), Some("g"), 1.0),
            portion("salt", None, None, 1.0),
            portion("Eggs", Some(2.0), None, 1.5),
            portion("flour", Some(100.0), Some("G"), 0.5),
            portion("flour", Some(1.0), Some("cup"), 1.0),
            portion("  eggs ", Some(1.0), None, 2.0),
            portion("Salt", None, None, 3.0),
            portion("olive  oil", Some(1.0), Some("tbsp"), 1.0 / 3.0),
            portion("Olive oil", Some(1.0), Some("tbsp"), 1.0 / 3.0),
        ]);

        assert_eq!(
            shown(&items),
            [
                "Eggs: 5",
                "flour: 1 cup, 300 g",
                "olive  oil: 1 tbsp",
                "salt: ",
            ],
            "by name, as most spell it, rounded up to what is bought"
        );
        assert_eq!(items[3].amounts.len(), 1, "of nothing, and still said of");
        assert_eq!(items[3].amounts[0].quantity, None);
        assert_eq!(items[3].amounts[0].id, items[3].id);
    }

    #[test]
    fn the_same_thing_is_one_item_whatever_its_plural_and_its_accents() {
        let items = merge_as_written(vec![
            portion("Tomates", Some(2.0), None, 1.0),
            portion("tomate", Some(1.0), None, 1.0),
            portion("TOMATE", Some(3.0), None, 0.5),
            portion("Échalote", Some(1.0), None, 1.0),
            portion("echalote", Some(1.0), None, 1.0),
            portion("couscous", Some(200.0), Some("g"), 1.0),
            portion("Pommes de terre", Some(1.0), Some("kg"), 1.0),
            portion("pomme de terre", Some(500.0), Some("g"), 1.0),
            portion("pomme", Some(2.0), None, 1.0),
        ]);

        assert_eq!(
            shown(&items),
            [
                "couscous: 200 g",
                "Échalote: 2",
                "pomme: 2",
                "Pommes de terre: 500 g, 1 kg",
                "Tomates: 5",
            ],
            "named as its recipes spell it, never by what it is merged under"
        );
        assert_eq!(items[0].key, "couscou");
        assert_eq!(items[4].placed_as(), "tomate");
    }

    #[test]
    fn names_said_to_be_the_same_are_one_item_named_as_its_recipes_spell_it() {
        let mut same = SameNames::default();
        same.say_same(["courgette", "tomate bien mure"], "zucchini");
        let portions = || {
            vec![
                portion("Courgettes", Some(2.0), None, 1.0),
                portion("tomates bien mûres", Some(1.0), None, 1.0),
                portion("tomate", Some(1.0), None, 1.0),
            ]
        };

        let items = merge(portions(), &same);
        assert_eq!(
            shown(&items),
            ["tomate: 1", "Courgettes: 3"],
            "never by the name they are said to be the same as"
        );
        assert_eq!(items[1].key, "zucchini");
        assert_eq!(items[1].placed_as(), "zucchini");
        assert_eq!(items[1].id, item_id("zucchini", ""));

        // Taken back, they are two items again, as before.
        same.set_apart("tomate bien mure");
        assert_eq!(merge(portions(), &same).len(), 3);
        assert_eq!(
            merge(portions(), &SameNames::default())[0].id,
            item_id("courgette", "")
        );
    }

    #[test]
    fn an_item_is_named_as_most_of_its_recipes_spell_it() {
        let items = merge_as_written(vec![
            portion("Tomates", Some(1.0), None, 1.0),
            portion("tomate", Some(1.0), None, 1.0),
            portion("tomate", Some(1.0), None, 1.0),
            portion("Oignons", None, None, 1.0),
            portion("oignon", None, None, 1.0),
        ]);

        assert_eq!(
            shown(&items),
            ["Oignons: ", "tomate: 3"],
            "the first met when as many spell it another way"
        );
    }

    #[test]
    fn an_amount_some_recipe_gives_is_not_lost_to_one_that_gives_none() {
        let items = merge_as_written(vec![
            portion("butter", None, None, 1.0),
            portion("butter", Some(20.0), None, 2.0),
            portion("butter", None, Some("g"), 1.0),
            portion("saffron", Some(0.001), Some("g"), 0.01),
        ]);

        assert_eq!(
            shown(&items),
            ["butter: 40", "saffron: 1 g"],
            "and what is called for is never nothing"
        );
        assert_eq!(
            items[0].amounts.len(),
            1,
            "a unit without an amount is none"
        );
    }

    #[test]
    fn an_item_keeps_its_id_whatever_the_list_and_however_it_is_counted() {
        let one = merge_as_written(vec![portion("Olive oil", Some(1.0), Some("tbsp"), 1.0)]);
        let other = merge_as_written(vec![
            portion("olive  OIL", Some(9.0), Some("Tbsp"), 4.0),
            portion("olive oil", Some(9.0), Some("ml"), 4.0),
            portion("olive oil", Some(9.0), None, 4.0),
            portion("olive oil", Some(1.0), Some("cuillère à soupe"), 1.0),
            portion("Olive oil", Some(1.0), Some("L"), 1.0),
        ]);

        assert_eq!(one[0].id.len(), 32);
        assert_eq!(other.len(), 1, "one item whatever it is counted in");
        assert_eq!(other[0].id, one[0].id);
        assert_eq!(other[0].id, item_id("olive oil", ""));
        assert_eq!(other[0].placed_as(), "olive oil");
        // An amount says what the item is merged under and its unit, as
        // it is compared: the same whatever the list.
        let ids: Vec<&str> = other[0]
            .amounts
            .iter()
            .map(|amount| amount.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                item_id("olive oil", ""),
                item_id("olive oil", "l"),
                item_id("olive oil", "ml"),
                item_id("olive oil", "tbsp"),
            ]
        );
        assert_eq!(one[0].amounts[0].id, ids[3]);
    }

    #[test]
    fn what_is_written_in_the_same_unit_adds_up_and_no_unit_is_turned_into_another() {
        let items = merge_as_written(vec![
            portion("Flour", Some(500.0), Some("g"), 1.0),
            portion("flour", Some(0.5), Some("Kg"), 1.0),
            portion("flour", Some(700.0), Some("grammes"), 1.0),
            portion("flour", Some(2.0), Some("cups"), 1.0),
            portion("flour", Some(1.0), Some("tasse"), 1.0),
            portion("milk", Some(25.0), Some("cl"), 2.0),
            portion("Milk", Some(0.2), Some("litre"), 1.0),
            portion("oil", Some(1.0), Some("c. à s."), 1.0),
            portion("oil", Some(2.0), Some("Tbsp"), 1.0),
            portion("garlic", Some(1.0), Some("gousse"), 1.0),
            portion("garlic", Some(2.0), Some("cloves"), 1.0),
            portion("thyme", Some(1.0), Some("Handful"), 1.0),
            portion("thyme", Some(1.0), Some("handful "), 1.0),
            portion("thyme", Some(1.0), Some("handfuls"), 1.0),
        ]);

        assert_eq!(
            shown(&items),
            [
                "flour: 3 cups, 1200 g, 0.5 Kg",
                "garlic: 3 gousse",
                "milk: 50 cl, 0.2 litre",
                "oil: 3 c. à s.",
                "thyme: 2 Handful, 1 handfuls",
            ],
            "each unit as first written, 1200 g never 1.2 kg"
        );
    }

    #[test]
    fn an_amount_is_rounded_up_to_what_is_bought() {
        let items = merge_as_written(vec![
            portion("flour", Some(1000.0), Some("g"), 1.0 / 3.0),
            portion("milk", Some(4.0), Some("litres"), 1.0 / 3.0),
            portion("garlic", Some(10.0), Some("gousse"), 1.0 / 3.0),
            portion("eggs", Some(1.0), None, 2.5),
            portion("sugar", Some(1.0), Some("kg"), 0.25),
            portion("thyme", Some(1.0), Some("handful"), 0.5),
            // Three thirds are one, whatever adding them up leaves.
            portion("butter", Some(100.0), Some("g"), 1.0 / 3.0),
            portion("butter", Some(100.0), Some("g"), 1.0 / 3.0),
            portion("butter", Some(100.0), Some("g"), 1.0 / 3.0),
            portion("oil", Some(0.1), Some("l"), 3.0),
            // What is whole stays as it is.
            portion("rice", Some(250.0), Some("g"), 2.0),
            portion("water", Some(1.5), Some("l"), 1.0),
        ]);

        assert_eq!(
            shown(&items),
            [
                "butter: 100 g",
                "eggs: 3",
                "flour: 334 g",
                "garlic: 4 gousse",
                "milk: 1.4 litres",
                "oil: 0.3 l",
                "rice: 500 g",
                "sugar: 0.3 kg",
                "thyme: 1 handful",
                "water: 1.5 l",
            ]
        );
    }

    #[test]
    fn amounts_are_the_same_to_the_thousandth() {
        assert!(same_amount(None, None));
        assert!(same_amount(Some(0.1 + 0.2), Some(0.3)));
        assert!(!same_amount(Some(0.3), Some(0.301)));
        assert!(!same_amount(Some(1.0), None));
    }
}
