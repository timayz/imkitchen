//! The name of an ingredient as it is compared: a recipe spells what it
//! takes as its user writes it, "Tomates" in one and "tomate" in the next,
//! and both are the same thing to buy and to find in a step.
//!
//! The groceries merge by it ([`crate::groceries::items`]) and the steps
//! find the ingredients they name by it ([`super::uses`]). Both fold a
//! name here, so that what is one thing to one is one thing to the other.
//! What is folded is compared and never shown: "couscous" loses a letter
//! in its key, not on the page.

use timada_core::db::search_key;

/// The shortest word that names an ingredient by itself: "oil", "sel",
/// "ail". A shorter one has no plural to lose.
pub(super) const SHORTEST: usize = 3;

/// `text` as the words it is compared by: without case, accents or
/// punctuation, the plural of a word as its singular ("Pommes," is "pomme").
pub fn words(text: &str) -> Vec<String> {
    search_key(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(singular)
        .collect()
}

/// A word without the mark of its plural, when it is long enough to have
/// one: "apples" is "apple", "tomatoes" "tomato", "oeufs" "oeuf", "gateaux"
/// "gateau". "couscous" loses a letter too, wherever it is written.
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

/// What the ingredient named `name` is known by: its [`words`], a space
/// between them. "Échalotes", "echalote" and " ÉCHALOTE " are "echalote".
///
/// A name without a letter or a digit ("???") has no word: it is known by
/// what it is written as, without case or spacing, and is the same as
/// itself alone.
pub fn key(name: &str) -> String {
    let words = words(name);
    if words.is_empty() {
        let written: Vec<&str> = name.split_whitespace().collect();
        return written.join(" ").to_lowercase();
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_known_whatever_its_case_its_accents_and_its_plural() {
        for name in ["Tomates", "tomate", " TOMATE ", "tomate."] {
            assert_eq!(key(name), "tomate");
        }
        assert_eq!(key("Échalote"), key("echalotes"));
        assert_eq!(key("Olive  oil"), "olive oil");
        assert_eq!(key("Pommes de terre"), key("pomme de terre"));
        assert_eq!(key("Œufs"), "oeuf");
        assert_eq!(key("tomatoes"), "tomato");
        assert_eq!(key("gâteaux"), "gateau");
    }

    #[test]
    fn a_short_word_has_no_plural() {
        assert_eq!(key("riz"), "riz");
        assert_eq!(key("ras el hanout"), "ras el hanout");
        assert_ne!(key("lait"), key("laitue"));
    }

    #[test]
    fn a_name_without_a_word_is_itself() {
        assert_eq!(key(" ?? "), "??");
        assert_ne!(key("??"), key("!"));
        assert_eq!(key(""), "");
    }
}
