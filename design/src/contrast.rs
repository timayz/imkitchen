//! How legible a colour is on another, as WCAG 2 measures it, and what the
//! design holds its colours to: level AA, in light and in dark.

use crate::{Color, Entries};

/// What AA asks of a text against what it is written on (1.4.3).
pub const TEXT: f64 = 4.5;

/// What AA asks of what tells a control from what is around it (1.4.11).
pub const CONTROL: f64 = 3.0;

/// A colour drawn over another, and the least contrast it must keep.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub foreground: &'static str,
    pub background: &'static str,
    pub min: f64,
}

/// The surfaces a text is read on.
const SURFACES: [&str; 3] = ["paper", "surface", "sunken"];

/// The colours a text is written in on any surface.
const TEXTS: [&str; 7] = [
    "ink",
    "ink-muted",
    "accent",
    "accent-strong",
    "success",
    "warning",
    "danger",
];

/// Every pair the design draws: the texts and the edge of a control on each
/// surface, what is written on the accent, and what is written on a tint.
pub fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for background in SURFACES {
        for foreground in TEXTS {
            pairs.push(Pair {
                foreground,
                background,
                min: TEXT,
            });
        }
        pairs.push(Pair {
            foreground: "line-strong",
            background,
            min: CONTROL,
        });
    }
    for (foreground, background) in [
        ("on-accent", "accent"),
        ("on-accent", "accent-strong"),
        ("ink", "accent-soft"),
        ("accent", "accent-soft"),
        ("accent-strong", "accent-soft"),
        ("success", "success-soft"),
        ("warning", "warning-soft"),
        ("danger", "danger-soft"),
    ] {
        pairs.push(Pair {
            foreground,
            background,
            min: TEXT,
        });
    }
    pairs
}

/// The contrast of a pair among `colors`, or the name of the colour that is
/// not one of them.
pub fn of(pair: &Pair, colors: &Entries<Color>) -> Result<f64, &'static str> {
    let foreground = colors.get(pair.foreground).ok_or(pair.foreground)?;
    let background = colors.get(pair.background).ok_or(pair.background)?;
    Ok(ratio(*foreground, *background))
}

/// The contrast ratio of two colours: from 1 (the same) to 21 (black on
/// white).
pub fn ratio(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The relative luminance of a colour.
fn luminance(Color([r, g, b]): Color) -> f64 {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_on_white_is_21() {
        let ratio = ratio(Color([0, 0, 0]), Color([255, 255, 255]));
        assert!((ratio - 21.0).abs() < 1e-9, "{ratio}");
    }

    #[test]
    fn a_colour_on_itself_is_1() {
        let ratio = ratio(Color([176, 61, 20]), Color([176, 61, 20]));
        assert!((ratio - 1.0).abs() < 1e-9, "{ratio}");
    }

    #[test]
    fn the_order_does_not_matter() {
        let (a, b) = (Color([27, 20, 12]), Color([251, 245, 233]));
        assert_eq!(ratio(a, b), ratio(b, a));
    }
}
