//! The names of ingredients that are the same thing and that no rule
//! tells: "tomates bien mûres" and "tomate", "courgette" and "zucchini",
//! "ail haché" and "ail".
//!
//! An administrator says it once, for everybody: the groceries of every
//! user merge by it ([`crate::groceries::items::merge`]). No recipe is
//! rewritten, so what is said holds for every recipe there is and is
//! undone by taking it back.
//!
//! A name is kept as it is compared ([`crate::recipe::name::key`]), never
//! as a recipe spells it. The names said to be the same are a group, known
//! by one of them, its head: the others are the same as it.

use std::collections::BTreeMap;

use bitcode::{Decode, Encode};

/// The id of the one stream of the names: what is said of them is said for
/// everybody.
pub const STREAM: &str = "names";

/// What the administrators say of the names of ingredients, in one stream
/// ([`STREAM`]). Every name is one as it is compared. `by` is the
/// administrator who says it.
#[evento::aggregate(name = "imkitchen/IngredientNames")]
pub enum IngredientNames {
    /// `names` are the same thing as `same_as`, the head of their group:
    /// each leaves the group it was in, and the names that were the same
    /// as one of them are the same as `same_as` too.
    Same {
        names: Vec<String>,
        same_as: String,
        by: String,
    },
    /// `name` is the same as no other. When it was the head of its group,
    /// the others stay together, under the first of them.
    Apart { name: String, by: String },
    /// `names` were looked at: nothing more is to say of them for now.
    Seen { names: Vec<String>, by: String },
    /// `name` is not the same thing as `same_as`, which it looks like
    /// ("lait de coco" and "lait"): admin does not propose it again.
    Refused {
        name: String,
        same_as: String,
        by: String,
    },
}

/// The names said to be the same as another one: each with the head of
/// its group. A head is the same as itself, and is not listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Encode, Decode)]
pub struct SameNames(BTreeMap<String, String>);

impl SameNames {
    /// What `name` is merged under: the head of its group, itself when it
    /// is in none.
    pub fn head<'a>(&'a self, name: &'a str) -> &'a str {
        self.0.get(name).map_or(name, String::as_str)
    }

    /// Whether no name is the same as another.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each name that is the same as another, with the head of its group.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(name, head)| (name.as_str(), head.as_str()))
    }

    /// The names that are the same as `head`, itself left out.
    pub fn members<'a>(&'a self, head: &'a str) -> impl Iterator<Item = &'a str> {
        self.iter()
            .filter(move |(_, of)| *of == head)
            .map(|(name, _)| name)
    }

    /// Whether `name` is part of a group, as its head or as one of the
    /// others.
    pub fn grouped(&self, name: &str) -> bool {
        self.0.contains_key(name) || self.0.values().any(|head| head == name)
    }

    /// Says `names` the same as `same_as`, as [`Same`] does: under the
    /// head of the group `same_as` is in, with the names that were the
    /// same as one of them.
    pub fn say_same<'a>(&mut self, names: impl IntoIterator<Item = &'a str>, same_as: &str) {
        let head = self.head(same_as).to_owned();
        for name in names {
            if name == head {
                continue;
            }
            for of in self.0.values_mut().filter(|of| *of == name) {
                head.clone_into(of);
            }
            self.0.insert(name.to_owned(), head.clone());
        }
    }

    /// Takes `name` out of its group, as [`Apart`] does.
    pub fn set_apart(&mut self, name: &str) {
        if self.0.remove(name).is_some() {
            return;
        }
        let Some(head) = self.members(name).next().map(str::to_owned) else {
            return;
        };
        self.0.remove(&head);
        for of in self.0.values_mut().filter(|of| *of == name) {
            head.clone_into(of);
        }
    }
}

impl From<BTreeMap<String, String>> for SameNames {
    fn from(names: BTreeMap<String, String>) -> Self {
        Self(names)
    }
}

impl From<SameNames> for BTreeMap<String, String> {
    fn from(names: SameNames) -> Self {
        names.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups(names: &SameNames) -> Vec<(&str, &str)> {
        names.iter().collect()
    }

    #[test]
    fn names_said_the_same_are_merged_under_one_of_them() {
        let mut names = SameNames::default();
        assert_eq!(names.head("tomate"), "tomate");
        assert!(names.is_empty() && !names.grouped("tomate"));

        names.say_same(["tomate bien mure", "tomate"], "tomate");
        assert_eq!(groups(&names), [("tomate bien mure", "tomate")]);
        assert_eq!(names.head("tomate bien mure"), "tomate");
        assert!(names.grouped("tomate") && names.grouped("tomate bien mure"));

        // The same as one that is the same as another: as that other.
        names.say_same(["tomate ronde"], "tomate bien mure");
        assert_eq!(names.head("tomate ronde"), "tomate");

        // A head said the same as another takes its group with it.
        names.say_same(["tomate"], "tomato");
        assert_eq!(
            groups(&names),
            [
                ("tomate", "tomato"),
                ("tomate bien mure", "tomato"),
                ("tomate ronde", "tomato"),
            ]
        );
        // One of a group said the same as another leaves the first alone.
        names.say_same(["tomate ronde"], "boule");
        assert_eq!(names.head("tomate ronde"), "boule");
        assert_eq!(names.members("tomato").count(), 2);
    }

    #[test]
    fn a_name_taken_out_of_its_group_is_itself_again() {
        let mut names = SameNames::default();
        names.say_same(["ail hache", "ail rose", "gousse ail"], "ail");

        names.set_apart("ail rose");
        assert_eq!(names.head("ail rose"), "ail rose");
        assert_eq!(names.members("ail").count(), 2);

        // The head taken out leaves the others together.
        names.set_apart("ail");
        assert_eq!(groups(&names), [("gousse ail", "ail hache")]);
        assert!(!names.grouped("ail"));

        names.set_apart("ail hache");
        assert!(names.is_empty());
        names.set_apart("ail hache");
        assert!(names.is_empty());
    }
}
