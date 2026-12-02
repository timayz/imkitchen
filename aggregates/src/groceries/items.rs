//! What there is to buy, worked out: the ingredients a list takes, each
//! scaled to the people its meal is cooked for, the same ones merged.
//!
//! The same thing is one item however its recipes spell it
//! ([`crate::recipe::name`]): "Tomates", "tomate" and "TOMATE" are one
//! thing to buy, named as most of them do. It is one item across the units
//! of one kind too ([`crate::recipe::units`]): "500 g" and "0.5 kg" of
//! flour are 1000 g of it, which reads as 1 kg ([`Item::reading`]). A unit
//! nobody knows is the text it is, and adds up with itself alone.
//!
//! Some names are the same thing and no rule tells: an administrator says
//! so ([`crate::ingredients`]), and an item is merged under the head of
//! the group its name is in. It is still named as its user's recipes spell
//! it: who writes "courgette" never reads "zucchini".
//!
//! The api works the groceries out from its streams and app from its read
//! models. Both do it here, so that an item is the same one to both: what
//! a user says of it is said of its id, and of the amount it was then of.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::ingredients::SameNames;
use crate::recipe::{Ingredient, name, units};

/// The smallest amount an item is of, and what amounts are rounded to: a
/// recipe says no less of an ingredient.
const GRAIN: f64 = 0.001;

/// One thing to buy.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it is of and in what kind of unit, as one word: the same for
    /// the same thing whatever the list holds.
    pub id: String,
    /// As most of the recipes that take it spell it, the first of them
    /// when as many spell it another way.
    pub name: String,
    /// What it is merged under: its name as it is compared
    /// ([`name::key`]), or the one that name is said to be the same as
    /// ([`SameNames::head`]). Never shown.
    pub key: String,
    /// What it is added up in: the unit its kind is counted in ("g" for
    /// what its recipes give in grams and in kilos), or the one the first
    /// recipe that takes it wrote, for a kind that is written as it comes
    /// ("pincée") and for a unit nobody knows.
    pub unit: Option<String>,
    /// How much the list calls for, in `unit`; `None` when no recipe says
    /// ("salt"). What is said of the item is said of that much.
    pub quantity: Option<f64>,
}

impl Item {
    /// What the item goes by where its user sorts it
    /// ([`crate::aisles`]): what it is merged under, whatever it is
    /// counted in and however its recipes spell it.
    pub fn placed_as(&self) -> String {
        self.key.clone()
    }

    /// How the amounts of the item are read: in the unit the one the list
    /// calls for reads best in.
    pub fn reading(&self) -> Reading {
        let larger = self
            .unit
            .as_deref()
            .zip(self.quantity)
            .and_then(|(unit, quantity)| units::larger(unit, quantity));
        match larger {
            Some((unit, per)) => Reading {
                unit: Some(unit.to_owned()),
                per,
            },
            None => Reading {
                unit: self.unit.clone(),
                per: 1.0,
            },
        }
    }
}

/// How the amounts of an item are read: 1500 g as 1.5 kg. One unit for
/// everything said of the item, what the list calls for and what its user
/// buys instead alike.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// What the amounts are read in.
    pub unit: Option<String>,
    /// How many of the unit the item is added up in one of `unit` is.
    per: f64,
}

impl Reading {
    /// `quantity` of what the item is added up in, as it is read: to the
    /// thousandth.
    pub fn read(&self, quantity: f64) -> f64 {
        (quantity / self.per / GRAIN).round() * GRAIN
    }

    /// `quantity` as it is read, in what the item is added up in.
    pub fn counted(&self, quantity: f64) -> f64 {
        quantity * self.per
    }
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

/// The id of the item that is `name` counted in `unit`, both as they are
/// compared.
fn item_id(name: &str, unit: &str) -> String {
    let digest = Sha256::digest(format!("{name}\n{unit}").as_bytes());
    digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What `ingredient` is merged under, and what its unit counts when it is
/// a known one: its name as it is compared ([`name::key`]) or the one
/// `same` says it is the same as, and the unit its kind is counted in, or
/// its own, folded, when nobody knows it; no unit for a blank one.
fn key(ingredient: &Ingredient, same: &SameNames) -> ((String, String), Option<units::Counted>) {
    let unit = ingredient.unit.as_deref().unwrap_or_default();
    let counted = units::counted(unit);
    let unit = match counted {
        Some(counted) => counted.base.to_owned(),
        None => folded(unit),
    };
    let name = name::key(&ingredient.name);
    ((same.head(&name).to_owned(), unit), counted)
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

/// `portions` as items, by name: those of the same thing in units of the
/// same kind are one item, of the sum of their amounts, each brought to
/// the unit the kind is counted in ("0.5 kg" is 500 of "g"). A name is
/// the same whatever its case, its accents and its plural, and the item is
/// named as most of its portions spell it; no kind of unit is turned into
/// another, so "200 g" and "1 cup" of flour are two items, and a unit
/// nobody knows is the same as itself alone. A portion without an amount
/// adds nothing to one that has some.
///
/// The names `same` says are the same thing are one item too. Nothing is
/// read here: who asks hands the names over.
pub fn merge(portions: Vec<Portion>, same: &SameNames) -> Vec<Item> {
    let mut items: BTreeMap<(String, String), Merged> = BTreeMap::new();
    for Portion { ingredient, factor } in portions {
        let (key, counted) = key(&ingredient, same);
        let per = counted.map_or(1.0, |counted| counted.per);
        let unit = match counted {
            Some(counted) if counted.measured => Some(counted.base.to_owned()),
            _ => ingredient.unit.filter(|unit| !unit.trim().is_empty()),
        };
        let Merged { item, spelled } =
            items
                .entry(key)
                .or_insert_with_key(|(name, unit_key)| Merged {
                    item: Item {
                        id: item_id(name, unit_key),
                        name: String::new(),
                        key: name.clone(),
                        unit,
                        quantity: None,
                    },
                    spelled: Vec::new(),
                });
        if let Some(quantity) = ingredient.quantity {
            item.quantity = Some(item.quantity.unwrap_or(0.0) + quantity * per * factor);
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
        .into_values()
        .map(|Merged { mut item, spelled }| {
            // The first of those most portions spell: `max_by_key` would
            // keep the last.
            let most = spelled.iter().map(|(_, portions)| *portions).max();
            let name = spelled
                .into_iter()
                .find(|(_, portions)| Some(*portions) == most);
            item.name = name.map(|(name, _)| name).unwrap_or_default();
            item.quantity = item
                .quantity
                .map(|quantity| ((quantity / GRAIN).round() * GRAIN).max(GRAIN));
            item
        })
        .collect()
}

/// An item as its portions add up, and the ways they spell it, in the
/// order they are met, each with how many do.
struct Merged {
    item: Item,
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

    fn shown(items: &[Item]) -> Vec<(&str, Option<f64>, Option<&str>)> {
        items
            .iter()
            .map(|item| (item.name.as_str(), item.quantity, item.unit.as_deref()))
            .collect()
    }

    #[test]
    fn the_same_thing_in_the_same_unit_is_one_item_of_the_sum() {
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
                ("Eggs", Some(5.0), None),
                ("flour", Some(1.0), Some("cup")),
                ("Flour", Some(300.0), Some("g")),
                ("olive  oil", Some(0.667), Some("tbsp")),
                ("salt", None, None),
            ],
            "by name, as first spelled, rounded to the thousandth"
        );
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
                ("couscous", Some(200.0), Some("g")),
                ("Échalote", Some(2.0), None),
                ("pomme", Some(2.0), None),
                ("Pommes de terre", Some(1500.0), Some("g")),
                ("Tomates", Some(4.5), None),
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
            [("tomate", Some(1.0), None), ("Courgettes", Some(3.0), None)],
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
            [("Oignons", None, None), ("tomate", Some(3.0), None)],
            "the first met when as many spell it another way"
        );
    }

    #[test]
    fn an_amount_some_recipe_gives_is_not_lost_to_one_that_gives_none() {
        let items = merge_as_written(vec![
            portion("butter", None, None, 1.0),
            portion("butter", Some(20.0), None, 2.0),
            portion("saffron", Some(0.001), Some("g"), 0.01),
        ]);

        assert_eq!(
            shown(&items),
            [
                ("butter", Some(40.0), None),
                ("saffron", Some(0.001), Some("g")),
            ],
            "and what is called for is never nothing"
        );
    }

    #[test]
    fn an_item_keeps_its_id_whatever_the_list_and_however_it_is_spelled() {
        let one = merge_as_written(vec![portion("Olive oil", Some(1.0), Some("tbsp"), 1.0)]);
        let other = merge_as_written(vec![
            portion("olive  OIL", Some(9.0), Some("Tbsp"), 4.0),
            portion("olive oil", Some(9.0), Some("ml"), 4.0),
            portion("olive oil", Some(9.0), None, 4.0),
            portion("olive oil", Some(1.0), Some("cuillère à soupe"), 1.0),
            portion("Olive oil", Some(1.0), Some("L"), 1.0),
        ]);

        assert_eq!(one[0].id.len(), 32);
        let ids: Vec<&str> = other.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids.iter().filter(|id| **id == one[0].id).count(),
            1,
            "another kind of unit is another item"
        );
        assert_eq!(other.len(), 3);
        // The id says what the item is merged under, and the unit its kind
        // is counted in.
        assert_eq!(one[0].id, item_id("olive oil", "tbsp"));
        // Sorted, it is the same thing whatever it is counted in.
        for item in &other {
            assert_eq!(item.placed_as(), "olive oil");
        }
    }

    #[test]
    fn the_same_thing_adds_up_across_the_units_of_one_kind() {
        let items = merge_as_written(vec![
            portion("Flour", Some(500.0), Some("g"), 1.0),
            portion("flour", Some(0.5), Some("Kg"), 1.0),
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
                ("flour", Some(3.0), Some("cups")),
                ("Flour", Some(1000.0), Some("g")),
                ("garlic", Some(3.0), Some("gousse")),
                ("milk", Some(700.0), Some("ml")),
                ("oil", Some(3.0), Some("c. à s.")),
                ("thyme", Some(2.0), Some("Handful")),
                ("thyme", Some(1.0), Some("handfuls")),
            ],
            "a kind that is measured in its unit, another as first written"
        );
        let read: Vec<(Option<f64>, Option<String>)> = items
            .iter()
            .map(|item| {
                let reading = item.reading();
                (item.quantity.map(|one| reading.read(one)), reading.unit)
            })
            .collect();
        assert_eq!(read[1], (Some(1.0), Some("kg".to_owned())));
        assert_eq!(read[3], (Some(700.0), Some("ml".to_owned())));
        assert_eq!(read[5], (Some(2.0), Some("Handful".to_owned())));
    }

    #[test]
    fn an_item_reads_in_one_unit_whatever_is_said_of_it() {
        let items = merge_as_written(vec![
            portion("flour", Some(1234.5674), Some("g"), 1.0),
            portion("salt", None, Some("g"), 1.0),
        ]);
        let reading = items[0].reading();

        assert_eq!(reading.unit.as_deref(), Some("kg"));
        assert_eq!(reading.read(items[0].quantity.unwrap()), 1.235);
        assert_eq!(reading.read(500.0), 0.5, "less than one of it, bought");
        assert_eq!(reading.counted(2.0), 2000.0);
        let reading = items[1].reading();
        assert_eq!(reading.unit.as_deref(), Some("g"));
        assert_eq!(reading.counted(3.0), 3.0);
    }

    #[test]
    fn amounts_are_the_same_to_the_thousandth() {
        assert!(same_amount(None, None));
        assert!(same_amount(Some(0.1 + 0.2), Some(0.3)));
        assert!(!same_amount(Some(0.3), Some(0.301)));
        assert!(!same_amount(Some(1.0), None));
    }
}
