//! The units a recipe counts its ingredients in, as English and French
//! pages write them, by kind: "g", "gramme" and "kg" are a weight, "c. à
//! s." and "tbsp" a tablespoon.
//!
//! A unit is free text, as its recipe wrote it. The import reads the ones
//! written here off a line ([`written`]), and the groceries add up what
//! is written in the same unit, however it is spelled ([`same`]): "g" and
//! "grammes" are one unit, "kg" another. A unit that is not here is known
//! to nobody, and stays the text it is.

use timada_core::db::search_key;

/// The units that count the same thing.
struct Kind {
    /// Each unit, in lowercase, and how many of the first it is: those
    /// that are as many are the same unit, spelled another way.
    units: &'static [(&'static str, f64)],
}

const KINDS: &[Kind] = &[
    Kind {
        units: &[
            ("g", 1.0),
            ("gr", 1.0),
            ("gram", 1.0),
            ("grams", 1.0),
            ("gramme", 1.0),
            ("grammes", 1.0),
            ("mg", 0.001),
            ("kg", 1000.0),
            ("kilo", 1000.0),
            ("kilos", 1000.0),
        ],
    },
    Kind {
        units: &[
            ("ml", 1.0),
            ("cl", 10.0),
            ("dl", 100.0),
            ("l", 1000.0),
            ("liter", 1000.0),
            ("liters", 1000.0),
            ("litre", 1000.0),
            ("litres", 1000.0),
        ],
    },
    // Not turned into grams: who cooks in ounces buys in ounces.
    Kind {
        units: &[
            ("oz", 1.0),
            ("ounce", 1.0),
            ("ounces", 1.0),
            ("lb", 16.0),
            ("lbs", 16.0),
            ("pound", 16.0),
            ("pounds", 16.0),
        ],
    },
    Kind {
        units: &[
            ("tbsp", 1.0),
            ("tablespoon", 1.0),
            ("tablespoons", 1.0),
            ("cuillère à soupe", 1.0),
            ("cuillères à soupe", 1.0),
            ("c. à soupe", 1.0),
            ("c. à s.", 1.0),
            ("c. à s", 1.0),
            ("c à s", 1.0),
            ("càs", 1.0),
        ],
    },
    Kind {
        units: &[
            ("tsp", 1.0),
            ("teaspoon", 1.0),
            ("teaspoons", 1.0),
            ("cuillère à café", 1.0),
            ("cuillères à café", 1.0),
            ("c. à café", 1.0),
            ("c. à c.", 1.0),
            ("c. à c", 1.0),
            ("c à c", 1.0),
            ("càc", 1.0),
        ],
    },
    Kind {
        units: &[("cuillère", 1.0), ("cuillères", 1.0)],
    },
    Kind {
        units: &[("cup", 1.0), ("cups", 1.0), ("tasse", 1.0), ("tasses", 1.0)],
    },
    Kind {
        units: &[
            ("pinch", 1.0),
            ("pinches", 1.0),
            ("pincée", 1.0),
            ("pincées", 1.0),
        ],
    },
    Kind {
        units: &[
            ("clove", 1.0),
            ("cloves", 1.0),
            ("gousse", 1.0),
            ("gousses", 1.0),
        ],
    },
    Kind {
        units: &[
            ("slice", 1.0),
            ("slices", 1.0),
            ("tranche", 1.0),
            ("tranches", 1.0),
        ],
    },
    Kind {
        units: &[("can", 1.0), ("cans", 1.0), ("boîte", 1.0), ("boîtes", 1.0)],
    },
    Kind {
        units: &[("stick", 1.0), ("sticks", 1.0)],
    },
    Kind {
        units: &[("sachet", 1.0), ("sachets", 1.0)],
    },
    Kind {
        units: &[("verre", 1.0), ("verres", 1.0)],
    },
    Kind {
        units: &[("brin", 1.0), ("brins", 1.0)],
    },
    Kind {
        units: &[("feuille", 1.0), ("feuilles", 1.0)],
    },
    Kind {
        units: &[("botte", 1.0), ("bottes", 1.0)],
    },
];

/// Every unit known, in lowercase, as a page writes it.
pub fn written() -> impl Iterator<Item = &'static str> {
    KINDS
        .iter()
        .flat_map(|kind| kind.units.iter().map(|(unit, _)| *unit))
}

/// `unit` as it is looked up: without case, accents, points or spaces, so
/// "Kg.", "c.à.s" and "Cuillere a soupe" are the units they read as.
fn folded(unit: &str) -> String {
    search_key(unit)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The unit `unit` is, when it is a known one: the same for every way to
/// spell it ("g" for "Gramme", "kg" for "kilos", "cup" for "tasses"), and
/// another for a unit that is more or less of the same kind.
pub fn same(unit: &str) -> Option<&'static str> {
    let unit = folded(unit);
    if unit.is_empty() {
        return None;
    }
    KINDS.iter().find_map(|kind| {
        let (_, per) = kind.units.iter().find(|(one, _)| folded(one) == unit)?;
        let first = kind.units.iter().find(|(_, other)| other == per);
        first.map(|(first, _)| *first)
    })
}

/// The units bought by the tenth: one of them is much of a thing, and a
/// shop sells less ("1.4 l", "0.3 kg").
const BY_THE_TENTH: &[&str] = &["kg", "l", "lb"];

/// What an amount to buy in `unit` is rounded up to: a tenth of a large
/// unit, one of any other, of a unit nobody knows and of the thing itself
/// ("334 g", "4 gousses", "3 eggs").
pub fn step(unit: &str) -> f64 {
    match same(unit) {
        Some(unit) if BY_THE_TENTH.contains(&unit) => 0.1,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_known_however_it_is_written() {
        for (unit, is) in [
            ("g", "g"),
            ("Gramme", "g"),
            ("Kg.", "kg"),
            ("kilos", "kg"),
            ("mg", "mg"),
            ("cl", "cl"),
            (" L ", "l"),
            ("litres", "l"),
            ("lbs", "lb"),
            ("c.à.s", "tbsp"),
            ("Cuillere a soupe", "tbsp"),
            ("càc", "tsp"),
            ("Gousses", "clove"),
            ("pincée", "pinch"),
        ] {
            assert_eq!(same(unit), Some(is), "{unit}");
        }
        for unit in ["", " . ", "handful", "grande cuillère", "kg de"] {
            assert_eq!(same(unit), None, "{unit}");
        }
    }

    #[test]
    fn a_large_unit_is_bought_by_the_tenth_and_any_other_by_the_one() {
        for unit in ["kg", "Kilos", "l", "Litres", "lbs"] {
            assert_eq!(step(unit), 0.1, "{unit}");
            assert!(BY_THE_TENTH.contains(&same(unit).unwrap()), "{unit}");
        }
        for unit in ["g", "ml", "cl", "oz", "gousse", "tbsp", "handful", ""] {
            assert_eq!(step(unit), 1.0, "{unit}");
        }
    }

    #[test]
    fn a_unit_is_of_one_kind_and_a_kind_is_counted_in_its_first_unit() {
        let mut seen = std::collections::BTreeMap::new();
        for kind in KINDS {
            let (base, per) = kind.units[0];
            assert_eq!(per, 1.0, "{base}");
            for (unit, _) in kind.units {
                assert_eq!(*unit, unit.to_lowercase(), "{unit}");
                let other = seen.insert(folded(unit), base);
                assert!(other.is_none_or(|other| other == base), "{unit}");
            }
        }
    }
}
