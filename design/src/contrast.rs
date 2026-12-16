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

/// What a text is read on anywhere: the page, what is lifted off it, what
/// is set into it, and a quiet button.
const SURFACES: [&str; 4] = ["ground", "surface", "sunken", "quiet"];

/// The colours a text is written in on any of them. The tomato is not one:
/// on what is sunken or quiet it is not dark enough, and the strong one is
/// written there.
const TEXTS: [&str; 4] = ["ink", "ink-muted", "tomato-strong", "danger"];

/// The page and what is lifted off it: where a title, a link and the word
/// of a state are written, and where a field is drawn.
const PAGES: [&str; 2] = ["ground", "surface"];

/// The colours a text is written in on a page only.
const ON_PAGES: [&str; 3] = ["tomato", "sun-ink", "done"];

/// The tints and the blobs: the ink is read on every one of them.
const TINTS: [&str; 7] = [
    "tomato-soft",
    "sun-soft",
    "done-soft",
    "danger-soft",
    "blob-peach",
    "blob-lilac",
    "blob-lime",
];

/// Every pair the design draws: the texts on each surface, the edge of a
/// field on a page, what is written on a fill, and what is written on a
/// tint.
pub fn pairs() -> Vec<Pair> {
    let text = |foreground, background| Pair {
        foreground,
        background,
        min: TEXT,
    };
    let mut pairs = Vec::new();
    for background in SURFACES {
        for foreground in TEXTS {
            pairs.push(text(foreground, background));
        }
    }
    for background in PAGES {
        for foreground in ON_PAGES {
            pairs.push(text(foreground, background));
        }
        pairs.push(Pair {
            foreground: "line-strong",
            background,
            min: CONTROL,
        });
    }
    for background in TINTS {
        pairs.push(text("ink", background));
    }
    for (foreground, background) in [
        // The main button, and what is written on a fill.
        ("ground", "ink"),
        ("on-tomato", "tomato"),
        ("on-tomato", "tomato-strong"),
        ("on-sun", "sun"),
        ("ground", "danger"),
        // The word of a state on its tint.
        ("tomato-strong", "tomato-soft"),
        ("sun-ink", "sun-soft"),
        ("done", "done-soft"),
        ("danger", "danger-soft"),
    ] {
        pairs.push(text(foreground, background));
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
        let ratio = ratio(Color([207, 56, 18]), Color([207, 56, 18]));
        assert!((ratio - 1.0).abs() < 1e-9, "{ratio}");
    }

    #[test]
    fn the_order_does_not_matter() {
        let (a, b) = (Color([31, 22, 17]), Color([253, 246, 236]));
        assert_eq!(ratio(a, b), ratio(b, a));
    }
}
