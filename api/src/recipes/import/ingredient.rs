//! Reads an ingredient as a page writes it, in one line ("150 g de
//! farine, tamisée"), into how much, of what unit, of what, and what the
//! page says of it beside its name.
//!
//! Only what is read for sure is taken apart: a line that starts with a
//! number, followed or not by a known unit. Anything else stays
//! whole as the name, which is what the owner sees and may rewrite.
//!
//! The name is what the ingredient is, for the groceries to merge it with
//! the same thing of another recipe: the article it starts with leaves it
//! ("des œufs frais" is "œufs frais"), and so does how it is prepared,
//! which is kept as its note ("ail (haché)" is "ail", noted "haché").
//! Nobody is there to shorten it: an imported recipe is saved at once.

use imkitchen_aggregates::recipe::{Ingredient, units, uses};

/// The bounds a recipe holds an ingredient to (`recipes::Ingredient`).
const NAME_MAX: usize = 200;
const NOTE_MAX: usize = 200;
const QUANTITY_MIN: f64 = 0.001;
const QUANTITY_MAX: f64 = 1_000_000.0;

/// What links a unit to what it counts: "150 g de farine", "a cup of
/// flour".
const LINKS: &[&str] = &["de ", "d'", "d’", "of "];

/// The articles a name starts with and is the same without, in French and
/// in English, the longest first: "un peu de sel" is "sel".
const ARTICLES: &[&str] = &[
    "un peu de ",
    "un peu d'",
    "un peu d’",
    "a little ",
    "quelques ",
    "a few ",
    "de la ",
    "de l'",
    "de l’",
    "some ",
    "des ",
    "les ",
    "the ",
    "une ",
    "du ",
    "le ",
    "la ",
    "un ",
    "an ",
    "l'",
    "l’",
    "a ",
];

/// The ingredient `line` writes, a text without blanks around it.
pub fn parse(line: &str) -> Ingredient {
    let (quantity, unit, name) = match taken_apart(line) {
        Some((quantity, unit, name)) => (Some(quantity), unit, name),
        None => (None, None, line),
    };
    // A line that gives an amount names one thing, and what follows its
    // comma is said of it. One that gives none may name several ("sel,
    // poivre"): it is not cut there.
    let (name, note) = named(name, quantity.is_some()).unwrap_or((name.to_owned(), None));
    Ingredient {
        name: clip(&name, NAME_MAX),
        quantity,
        unit: unit.map(str::to_owned),
        note: note.map(|note| clip(&note, NOTE_MAX)),
    }
}

/// How much `line` says, of what unit when it gives one, and what of.
fn taken_apart(line: &str) -> Option<(f64, Option<&str>, &str)> {
    let (quantity, rest) = quantity(line)?;
    if !(QUANTITY_MIN..=QUANTITY_MAX).contains(&quantity) {
        return None;
    }
    let (unit, rest) = match unit(rest.trim_start()) {
        Some((unit, rest)) => (Some(unit), rest),
        None => (None, rest),
    };
    let mut name = rest.trim_start();
    // "150g": a unit holds to its number, a name does not ("2oeufs").
    if name.len() == rest.len() && unit.is_none() && !name.is_empty() {
        return None;
    }
    if unit.is_some() {
        name = LINKS
            .iter()
            .find_map(|link| strip_prefix_ignore_case(name, link))
            .unwrap_or(name)
            .trim_start();
    }
    if name.is_empty() {
        return None;
    }
    Some((quantity, unit, name))
}

/// What `text` names, and what it says of it beside: what it writes in
/// parentheses and, for one thing (`one`), after its first comma leave the
/// name for the note; the article it starts with leaves it for good.
///
/// `None` when nothing is cut for sure: when nothing is there to cut, when
/// a parenthesis is not closed, when what follows the comma gives an
/// amount of its own ("200 g de farine, 100 g de sucre"), or when the name
/// left would be empty or would have no word that names something ("de
/// la", "(gros)").
fn named(text: &str, one: bool) -> Option<(String, Option<String>)> {
    let (outside, mut notes) = parentheses(text)?;
    let mut name = outside.as_str();
    if one && let Some((before, after)) = name.split_once(',') {
        let after = after.trim();
        if after.starts_with(|c: char| c.is_ascii_digit()) || fraction(after).is_some() {
            return None;
        }
        name = before;
        if !after.is_empty() {
            notes.push(after.to_owned());
        }
    }
    let name = name.trim();
    let name = ARTICLES
        .iter()
        .find_map(|article| strip_prefix_ignore_case(name, article))
        .unwrap_or(name)
        .trim_start();
    // The blanks a parenthesis left behind it.
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name == text || uses::naming(&name).is_empty() {
        return None;
    }
    let note = Some(notes.join(", ")).filter(|note| !note.is_empty());
    Some((name, note))
}

/// `text` without what it writes in parentheses, and what it writes there,
/// in its order. `None` when one is opened inside another or is not
/// closed, or closed without being opened.
fn parentheses(text: &str) -> Option<(String, Vec<String>)> {
    let (mut outside, mut inside) = (String::new(), Vec::new());
    let mut opened: Option<String> = None;
    for c in text.chars() {
        match (c, &mut opened) {
            ('(', None) => opened = Some(String::new()),
            (')', Some(written)) => {
                let written = written.trim();
                if !written.is_empty() {
                    inside.push(written.to_owned());
                }
                opened = None;
                outside.push(' ');
            }
            ('(', Some(_)) | (')', None) => return None,
            (c, Some(written)) => written.push(c),
            (c, None) => outside.push(c),
        }
    }
    opened.is_none().then_some((outside, inside))
}

/// The number `text` starts with and what follows it: "2", "1,5", "1/2",
/// "½", "1 1/2". `None` when it starts with none, or with a span ("2-3",
/// "2 à 3"), which is not one quantity.
fn quantity(text: &str) -> Option<(f64, &str)> {
    let (quantity, rest) = match number(text) {
        Some((whole, rest)) => match rest.strip_prefix('/').and_then(integer) {
            Some((divisor, rest)) if divisor > 0.0 => (whole / divisor, rest),
            Some(_) => return None,
            None => match fraction(rest.trim_start()) {
                Some((part, rest)) => (whole + part, rest),
                None => (whole, rest),
            },
        },
        None => fraction(text)?,
    };
    let after = rest.trim_start();
    let span = ["-", "–", "à ", "to ", "ou ", "or "]
        .iter()
        .filter_map(|link| strip_prefix_ignore_case(after, link))
        .any(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()));
    (!span).then_some((quantity, rest))
}

/// A whole or decimal number, with a point or a comma.
fn number(text: &str) -> Option<(f64, &str)> {
    let (whole, rest) = digits(text)?;
    let decimals = rest
        .strip_prefix(['.', ','])
        .and_then(digits)
        .map(|(decimals, rest)| (format!("{whole}.{decimals}"), rest));
    match decimals {
        Some((number, rest)) => Some((number.parse().ok()?, rest)),
        None => Some((whole.parse().ok()?, rest)),
    }
}

fn integer(text: &str) -> Option<(f64, &str)> {
    let (digits, rest) = digits(text)?;
    Some((digits.parse().ok()?, rest))
}

/// The digits `text` starts with, when it starts with some.
fn digits(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// A part of one: "1/2" or "½".
fn fraction(text: &str) -> Option<(f64, &str)> {
    if let Some((dividend, rest)) = integer(text) {
        let (divisor, rest) = integer(rest.strip_prefix('/')?)?;
        return (divisor > 0.0).then_some((dividend / divisor, rest));
    }
    let mut chars = text.chars();
    let part = match chars.next()? {
        '½' => 1.0 / 2.0,
        '⅓' => 1.0 / 3.0,
        '⅔' => 2.0 / 3.0,
        '¼' => 1.0 / 4.0,
        '¾' => 3.0 / 4.0,
        '⅛' => 1.0 / 8.0,
        _ => return None,
    };
    Some((part, chars.as_str()))
}

/// The unit `text` starts with, as it writes it, and what follows: the
/// longest of those English and French pages write
/// ([`units::written`]) that ends where a word does.
fn unit(text: &str) -> Option<(&str, &str)> {
    units::written()
        .filter_map(|unit| {
            let rest = strip_prefix_ignore_case(text, unit)?;
            // "tbsp." is "tbsp".
            let rest = match unit.ends_with('.') {
                true => rest,
                false => rest.strip_prefix('.').unwrap_or(rest),
            };
            let ends = !rest.starts_with(|c: char| c.is_alphanumeric());
            ends.then(|| (&text[..unit_len(text, rest, unit)], rest))
        })
        .max_by_key(|(unit, _)| unit.len())
}

/// How many bytes of `text` the unit takes, without the point `rest` may
/// have lost after it.
fn unit_len(text: &str, rest: &str, unit: &str) -> usize {
    let taken = text.len() - rest.len();
    match !unit.ends_with('.') && text[..taken].ends_with('.') {
        true => taken - 1,
        false => taken,
    }
}

/// What follows `prefix` at the start of `text`, whatever the case.
fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut chars = text.chars();
    for expected in prefix.chars() {
        if !chars.next()?.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(chars.as_str())
}

/// `text` held to `max` characters.
pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => text[..end].trim_end().to_owned(),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> (Option<f64>, Option<String>, String) {
        let ingredient = parse(line);
        (ingredient.quantity, ingredient.unit, ingredient.name)
    }

    #[test]
    fn a_name_loses_its_article_and_how_it_is_prepared() {
        for (line, quantity, name, note) in [
            (
                "2 tomates bien mûres, coupées en dés",
                Some(2.0),
                "tomates bien mûres",
                Some("coupées en dés"),
            ),
            ("des œufs frais", None, "œufs frais", None),
            ("ail (haché)", None, "ail", Some("haché")),
            ("Les tomates", None, "tomates", None),
            ("de la farine", None, "farine", None),
            ("un peu de sel", None, "sel", None),
            ("l'huile d'olive", None, "huile d'olive", None),
            ("some fresh basil", None, "fresh basil", None),
            ("A pinch of salt", None, "pinch of salt", None),
            (
                "3 œufs (gros), battus",
                Some(3.0),
                "œufs",
                Some("gros, battus"),
            ),
            (
                "200 g de beurre (demi-sel) fondu",
                Some(200.0),
                "beurre fondu",
                Some("demi-sel"),
            ),
            (
                "1 onion, finely chopped",
                Some(1.0),
                "onion",
                Some("finely chopped"),
            ),
            ("2 carottes,", Some(2.0), "carottes", None),
            // Not for sure: left whole.
            ("sel, poivre", None, "sel, poivre", None),
            ("Salt, to taste", None, "Salt, to taste", None),
            (
                "200 g de farine, 100 g de sucre",
                Some(200.0),
                "farine, 100 g de sucre",
                None,
            ),
            (
                "1 oignon (ou 2 échalotes",
                Some(1.0),
                "oignon (ou 2 échalotes",
                None,
            ),
            ("de la", None, "de la", None),
            ("2 (gros)", Some(2.0), "(gros)", None),
            ("a", None, "a", None),
            ("ananas", None, "ananas", None),
            ("lait", None, "lait", None),
        ] {
            let ingredient = parse(line);
            let read = (
                ingredient.quantity,
                ingredient.name.as_str(),
                ingredient.note.as_deref(),
            );
            assert_eq!(read, (quantity, name, note), "{line}");
        }
    }

    #[test]
    fn a_line_is_taken_apart_when_it_reads_for_sure() {
        for (line, quantity, unit, name) in [
            ("150 g de farine", Some(150.0), Some("g"), "farine"),
            ("150g de farine", Some(150.0), Some("g"), "farine"),
            ("150 G de Farine", Some(150.0), Some("G"), "Farine"),
            ("200 ml de lait", Some(200.0), Some("ml"), "lait"),
            ("1 oeuf", Some(1.0), None, "oeuf"),
            (
                "1 cuillère à soupe de sucre blanc",
                Some(1.0),
                Some("cuillère à soupe"),
                "sucre blanc",
            ),
            (
                "1 cuillère à soupe d'huile ou de beurre fondu",
                Some(1.0),
                Some("cuillère à soupe"),
                "huile ou de beurre fondu",
            ),
            (
                "1 bonne cuillère à café de levure",
                Some(1.0),
                None,
                "bonne cuillère à café de levure",
            ),
            ("2 c. à s. d’huile", Some(2.0), Some("c. à s."), "huile"),
            ("1 c à s de vinaigre", Some(1.0), Some("c à s"), "vinaigre"),
            ("1,5 l d'eau", Some(1.5), Some("l"), "eau"),
            ("2.5 cups of flour", Some(2.5), Some("cups"), "flour"),
            ("1/2 cup sugar", Some(0.5), Some("cup"), "sugar"),
            ("1 1/2 cups sugar", Some(1.5), Some("cups"), "sugar"),
            ("1½ cups sugar", Some(1.5), Some("cups"), "sugar"),
            ("¾ tsp salt", Some(0.75), Some("tsp"), "salt"),
            ("2 Tbsp. butter", Some(2.0), Some("Tbsp"), "butter"),
            ("2 large eggs", Some(2.0), None, "large eggs"),
            // A unit ends where a word does.
            ("2 lemons", Some(2.0), None, "lemons"),
            ("3 gousses d'ail", Some(3.0), Some("gousses"), "ail"),
            // Not for sure: left whole.
            ("sel", None, None, "sel"),
            ("Salt and pepper", None, None, "Salt and pepper"),
            ("2-3 carottes", None, None, "2-3 carottes"),
            ("2 à 3 carottes", None, None, "2 à 3 carottes"),
            ("1 or 2 onions", None, None, "1 or 2 onions"),
            ("1/0 cup", None, None, "1/0 cup"),
            ("0 g de sel", None, None, "0 g de sel"),
            ("4", None, None, "4"),
            ("100 g", None, None, "100 g"),
            ("2oeufs", None, None, "2oeufs"),
            ("7up", None, None, "7up"),
        ] {
            let expected = (quantity, unit.map(str::to_owned), name.to_owned());
            assert_eq!(read(line), expected, "{line}");
        }
    }

    #[test]
    fn a_name_is_held_to_its_bound() {
        let long = "é".repeat(NAME_MAX + 50);
        assert_eq!(parse(&long).name.chars().count(), NAME_MAX);
        let ingredient = parse(&format!("2 kg de {long}"));
        assert_eq!(ingredient.quantity, Some(2.0));
        assert_eq!(ingredient.name.chars().count(), NAME_MAX);
        let ingredient = parse(&format!("2 oeufs ({long})"));
        assert_eq!(ingredient.name, "oeufs");
        assert_eq!(ingredient.note.unwrap().chars().count(), NOTE_MAX);
    }
}
