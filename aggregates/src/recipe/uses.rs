//! Which ingredients a step of a recipe uses, worked out: a recipe says
//! what it takes and how it is made, not which of the first goes into
//! which of the second. A page that shows a step shows next to it how much
//! of what the step names, so nobody scrolls back to the list of
//! ingredients with their hands in the dough.
//!
//! The api tells of it with each step and app works it out from its read
//! model. Both do it here, so that a recipe reads the same in the browser
//! and on the phone.

use std::collections::{BTreeMap, BTreeSet};

use timada_core::db::search_key;

/// The words that say nothing of an ingredient, in the languages the
/// recipes are written in, as [`words`] leaves them: "huile d'olive" is
/// "huile" and "olive".
const SMALL_WORDS: [&str; 31] = [
    "a", "an", "and", "au", "aux", "avec", "d", "de", "des", "du", "en", "et", "for", "in", "l",
    "la", "le", "les", "of", "or", "ou", "pour", "sans", "soit", "some", "sur", "the", "to", "un",
    "une", "with",
];

/// The words that say how much of an ingredient or how it comes, which a
/// site often leaves in its name ("bonne cuillère à café de levure", "A
/// pinch of salt"): a step that writes one names no ingredient by it.
const MEASURES: [&str; 40] = [
    "bonne",
    "bouquet",
    "branche",
    "bunch",
    "cafe",
    "clove",
    "cuillere",
    "cup",
    "feuille",
    "frais",
    "fraiche",
    "fresh",
    "gousse",
    "grand",
    "grande",
    "gros",
    "grosse",
    "handful",
    "large",
    "morceau",
    "petit",
    "petite",
    "piece",
    "pincee",
    "pinch",
    "poignee",
    "sachet",
    "slice",
    "small",
    "soupe",
    "spoon",
    "tablespoon",
    "tasse",
    "teaspoon",
    "tranche",
    "verre",
    "zest",
    "zeste",
    "ju",
    "juice",
];

/// The shortest word that names an ingredient by itself: "oil", "sel",
/// "ail".
const SHORTEST: usize = 3;

/// `text` as the words it is compared by: without case, accents or
/// punctuation, the plural of a word as its singular ("Pommes," is "pomme").
fn words(text: &str) -> Vec<String> {
    search_key(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(singular)
        .collect()
}

/// A word without the mark of its plural, when it is long enough to have
/// one: "apples" is "apple", "tomatoes" "tomato", "oeufs" "oeuf", "gateaux"
/// "gateau". "couscous" loses a letter too, in the recipe and in the step
/// alike.
fn singular(word: &str) -> String {
    let long = |stem: &str| stem.chars().count() >= SHORTEST;
    if let Some(stem) = word.strip_suffix("oes").filter(|stem| long(stem)) {
        return format!("{stem}o");
    }
    match word.strip_suffix(['s', 'x']) {
        Some(stem) if long(stem) => stem.to_owned(),
        _ => word.to_owned(),
    }
}

/// The words of the name of an ingredient that say what it is.
fn naming(name: &str) -> Vec<String> {
    words(name)
        .into_iter()
        .filter(|word| word.chars().count() >= SHORTEST)
        .filter(|word| !SMALL_WORDS.contains(&word.as_str()) && !MEASURES.contains(&word.as_str()))
        // "120g", "680".
        .filter(|word| !word.starts_with(|c: char| c.is_ascii_digit()))
        .collect()
}

/// For each of `steps`, in their order, which of `ingredients` it uses, as
/// their places in `ingredients`, in the order the recipe lists them.
///
/// A step uses an ingredient when it writes its name, whatever the case,
/// the accents and the plural ("Peel the apples" uses "Apple"). It also
/// does when it writes one of the words of its name that no other
/// ingredient of the recipe has: "add the flour" uses "all-purpose flour",
/// but "pour the oil" uses neither "olive oil" nor "sesame oil" when the
/// recipe takes both. A step that names nothing uses nothing: the page
/// then shows the step alone.
pub fn uses(ingredients: &[&str], steps: &[&str]) -> Vec<Vec<usize>> {
    let named: Vec<Vec<String>> = ingredients.iter().map(|name| naming(name)).collect();
    // How many names each word is in. A recipe that lists the same thing
    // twice (the parsley of the sauce, the parsley to finish) names one.
    let mut shared: BTreeMap<&str, usize> = BTreeMap::new();
    for name in named.iter().collect::<BTreeSet<_>>() {
        for word in name.iter().collect::<BTreeSet<_>>() {
            *shared.entry(word.as_str()).or_default() += 1;
        }
    }

    steps
        .iter()
        .map(|step| {
            let written = words(step);
            let said: BTreeSet<&str> = written.iter().map(String::as_str).collect();
            named
                .iter()
                .enumerate()
                .filter(|(_, name)| {
                    !name.is_empty()
                        && (written
                            .windows(name.len())
                            .any(|run| run == name.as_slice())
                            || name.iter().any(|word| {
                                shared[word.as_str()] == 1 && said.contains(word.as_str())
                            }))
                })
                .map(|(place, _)| place)
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_uses_the_ingredients_it_names() {
        let used = uses(
            &["apples", "flour", "butter"],
            &[
                "Peel the apples and slice them thin.",
                "Rub the butter into the flour.",
                "Bake until golden.",
            ],
        );
        assert_eq!(used, [vec![0], vec![1, 2], vec![]]);
    }

    #[test]
    fn case_accents_and_plurals_are_the_same_name() {
        let used = uses(
            &["Crème fraîche", "Œuf", "pomme de terre", "Tomato", "gâteau"],
            &[
                "Verser la creme fraiche.",
                "Battre les œufs.",
                "Éplucher les pommes de terre",
                "Dice the TOMATOES",
                "Démouler les gâteaux",
            ],
        );
        assert_eq!(used, [vec![0], vec![1], vec![2], vec![3], vec![4]]);
    }

    #[test]
    fn a_word_of_the_name_is_enough_when_no_other_ingredient_has_it() {
        let used = uses(
            &["all-purpose flour", "huile d'olive", "salt and pepper"],
            &["Add the flour.", "Chauffer l'huile.", "Season with salt."],
        );
        assert_eq!(used, [vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn a_word_two_ingredients_share_names_neither() {
        let ingredients = ["olive oil", "sesame oil"];
        assert_eq!(
            uses(&ingredients, &["Pour the oil."]),
            [Vec::<usize>::new()]
        );
        assert_eq!(uses(&ingredients, &["Pour the sesame oil."]), [vec![1]]);
        assert_eq!(uses(&ingredients, &["Finish with the sesame."]), [vec![1]]);
    }

    #[test]
    fn a_word_within_another_is_not_the_ingredient() {
        // "pea" is not in "peach", nor "egg" in "eggplant".
        let used = uses(&["peas", "egg"], &["Slice the peach and the eggplant."]);
        assert_eq!(used, [Vec::<usize>::new()]);
    }

    #[test]
    fn small_words_name_nothing() {
        let used = uses(
            &["de la", "2", "sel de mer"],
            &["Ajouter de la farine et 2 œufs."],
        );
        assert_eq!(used, [Vec::<usize>::new()]);
    }

    #[test]
    fn a_measure_left_in_a_name_names_nothing() {
        let used = uses(
            &[
                "bonne cuillère à café de levure",
                "A pinch of salt",
                "gousse d'ail",
            ],
            &[
                "À l'aide d'une cuillère à sauce, déposer des ronds.",
                "Add a pinch of sugar.",
                "Mélanger la levure, saler (salt) et presser l'ail.",
            ],
        );
        assert_eq!(used, [vec![], vec![], vec![0, 1, 2]]);
    }

    #[test]
    fn the_same_thing_listed_twice_is_used_twice() {
        let used = uses(
            &["branches de persil", "ail", "branches de persil"],
            &["Ciselez du persil frais."],
        );
        assert_eq!(used, [vec![0, 2]]);
    }

    #[test]
    fn the_ingredients_come_in_the_order_of_the_recipe() {
        let used = uses(
            &["milk", "sugar", "eggs"],
            &["Whisk the eggs with the sugar, add milk."],
        );
        assert_eq!(used, [vec![0, 1, 2]]);
    }

    #[test]
    fn a_recipe_without_steps_or_ingredients_uses_nothing() {
        assert!(uses(&["flour"], &[]).is_empty());
        assert_eq!(uses(&[], &["Mix."]), [Vec::<usize>::new()]);
    }
}
