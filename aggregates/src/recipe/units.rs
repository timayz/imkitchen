//! The units a recipe counts its ingredients in, as English and French
//! pages write them, by kind: "g", "gramme" and "kg" are a weight, "c. à
//! s." and "tbsp" a tablespoon.
//!
//! A unit is free text, as its recipe wrote it. The import reads the ones
//! written here off a line ([`written`]), and the groceries add up the
//! same thing across those of one kind ([`counted`]), each amount brought
//! to the unit its kind is counted in. A unit that is not here is known to
//! nobody, and stays the text it is.

use timada_core::db::search_key;

/// The units that count the same thing.
struct Kind {
    /// What every amount of the kind is brought to, itself one of its
    /// units: "g".
    base: &'static str,
    /// The unit an amount reads better in from that many of `base` up:
    /// "kg" from 1000. A kind that has one is written as `base` or as it,
    /// whatever its recipes wrote; one that has none ("pincée", "pinch")
    /// as its recipe wrote it.
    larger: Option<(&'static str, f64)>,
    /// Each unit, in lowercase, and how many of `base` it is.
    units: &'static [(&'static str, f64)],
}

const KINDS: &[Kind] = &[
    Kind {
        base: "g",
        larger: Some(("kg", 1000.0)),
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
        base: "ml",
        larger: Some(("L", 1000.0)),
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
        base: "oz",
        larger: Some(("lb", 16.0)),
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
        base: "tbsp",
        larger: None,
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
        base: "tsp",
        larger: None,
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
        base: "cuillère",
        larger: None,
        units: &[("cuillère", 1.0), ("cuillères", 1.0)],
    },
    Kind {
        base: "cup",
        larger: None,
        units: &[("cup", 1.0), ("cups", 1.0), ("tasse", 1.0), ("tasses", 1.0)],
    },
    Kind {
        base: "pinch",
        larger: None,
        units: &[
            ("pinch", 1.0),
            ("pinches", 1.0),
            ("pincée", 1.0),
            ("pincées", 1.0),
        ],
    },
    Kind {
        base: "clove",
        larger: None,
        units: &[
            ("clove", 1.0),
            ("cloves", 1.0),
            ("gousse", 1.0),
            ("gousses", 1.0),
        ],
    },
    Kind {
        base: "slice",
        larger: None,
        units: &[
            ("slice", 1.0),
            ("slices", 1.0),
            ("tranche", 1.0),
            ("tranches", 1.0),
        ],
    },
    Kind {
        base: "can",
        larger: None,
        units: &[("can", 1.0), ("cans", 1.0), ("boîte", 1.0), ("boîtes", 1.0)],
    },
    Kind {
        base: "stick",
        larger: None,
        units: &[("stick", 1.0), ("sticks", 1.0)],
    },
    Kind {
        base: "sachet",
        larger: None,
        units: &[("sachet", 1.0), ("sachets", 1.0)],
    },
    Kind {
        base: "verre",
        larger: None,
        units: &[("verre", 1.0), ("verres", 1.0)],
    },
    Kind {
        base: "brin",
        larger: None,
        units: &[("brin", 1.0), ("brins", 1.0)],
    },
    Kind {
        base: "feuille",
        larger: None,
        units: &[("feuille", 1.0), ("feuilles", 1.0)],
    },
    Kind {
        base: "botte",
        larger: None,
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

/// A known unit, as the groceries count it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Counted {
    /// The unit its kind is counted in: the same for every unit of the
    /// kind.
    pub base: &'static str,
    /// How many of `base` one of the unit is.
    pub per: f64,
    /// Whether an amount of the kind is written in `base` (or in what
    /// [`larger`] says), rather than in the unit its recipe wrote.
    pub measured: bool,
}

/// What `unit` counts, when it is a known one.
pub fn counted(unit: &str) -> Option<Counted> {
    let unit = folded(unit);
    if unit.is_empty() {
        return None;
    }
    KINDS.iter().find_map(|kind| {
        let (_, per) = kind.units.iter().find(|(one, _)| folded(one) == unit)?;
        Some(Counted {
            base: kind.base,
            per: *per,
            measured: kind.larger.is_some(),
        })
    })
}

/// The unit `quantity` of `base` reads better in, and how many of `base`
/// one of it is: "kg" and 1000 for 1500 of "g". `None` when it reads best
/// as it is, and for a unit no kind is counted in.
pub fn larger(base: &str, quantity: f64) -> Option<(&'static str, f64)> {
    let kind = KINDS.iter().find(|kind| kind.base == base)?;
    kind.larger.filter(|(_, per)| quantity >= *per)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_known_however_it_is_written() {
        for (unit, base, per) in [
            ("g", "g", 1.0),
            ("Gramme", "g", 1.0),
            ("Kg.", "g", 1000.0),
            ("mg", "g", 0.001),
            ("cl", "ml", 10.0),
            (" L ", "ml", 1000.0),
            ("lbs", "oz", 16.0),
            ("c.à.s", "tbsp", 1.0),
            ("Cuillere a soupe", "tbsp", 1.0),
            ("càc", "tsp", 1.0),
            ("Gousses", "clove", 1.0),
            ("pincée", "pinch", 1.0),
        ] {
            let counted = counted(unit).unwrap_or_else(|| panic!("{unit}"));
            assert_eq!((counted.base, counted.per), (base, per), "{unit}");
        }
        for unit in ["", " . ", "handful", "grande cuillère", "kg de"] {
            assert_eq!(counted(unit), None, "{unit}");
        }
        assert!(counted("kg").unwrap().measured);
        assert!(!counted("tbsp").unwrap().measured);
    }

    #[test]
    fn a_unit_is_of_one_kind_and_a_kind_is_counted_in_one_of_its_units() {
        let mut seen = std::collections::BTreeMap::new();
        for kind in KINDS {
            let base = kind.units.iter().find(|(unit, _)| *unit == kind.base);
            assert_eq!(base.map(|(_, per)| *per), Some(1.0), "{}", kind.base);
            for (unit, _) in kind.units {
                assert_eq!(*unit, unit.to_lowercase(), "{unit}");
                let other = seen.insert(folded(unit), kind.base);
                assert!(other.is_none_or(|other| other == kind.base), "{unit}");
            }
        }
    }

    #[test]
    fn an_amount_reads_in_the_larger_unit_from_one_of_it_up() {
        assert_eq!(larger("g", 999.999), None);
        assert_eq!(larger("g", 1000.0), Some(("kg", 1000.0)));
        assert_eq!(larger("ml", 1500.0), Some(("L", 1000.0)));
        assert_eq!(larger("oz", 24.0), Some(("lb", 16.0)));
        assert_eq!(larger("tbsp", 5000.0), None);
        assert_eq!(larger("handful", 5000.0), None);
    }
}
