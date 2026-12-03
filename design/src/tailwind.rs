//! The tokens as www, admin and app take them: a Tailwind theme, which the
//! stylesheet of each imports. A token gives its utilities (`bg-ground`,
//! `text-ink-muted`, `font-serif`, `rounded-lg`, `shadow-md`) their value.

use std::fmt::Write;

use crate::{GENERATED, Tokens, rem};

/// The namespaces of Tailwind's own theme the tokens stand in for.
const STOCK: [&str; 9] = [
    "color",
    "font",
    "text",
    "font-weight",
    "tracking",
    "leading",
    "radius",
    "shadow",
    "ease",
];

/// `design/web/tokens.css`.
pub fn theme(tokens: &Tokens) -> String {
    let mut css = format!(
        "/* {GENERATED}\n\n   \
         The design tokens as a Tailwind theme: light, then what dark changes,\n   \
         which follows the setting of the system. */\n\n@theme {{\n"
    );

    // What Tailwind comes with is dropped: a page is left with the tokens,
    // and a class of the stock palette (`bg-stone-50`) draws nothing.
    for namespace in STOCK {
        let _ = writeln!(css, "  --{namespace}-*: initial;");
    }
    css.push('\n');

    for (name, color) in tokens.color.light.iter() {
        let _ = writeln!(css, "  --color-{name}: {color};");
    }

    css.push('\n');
    for (role, font) in tokens.font.iter() {
        let _ = writeln!(
            css,
            "  --font-{role}: {};",
            stack(&font.family, &font.fallback)
        );
    }

    css.push('\n');
    for (name, (size, line)) in tokens.text.iter() {
        let _ = writeln!(css, "  --text-{name}: {};", rem(*size));
        let _ = writeln!(css, "  --text-{name}--line-height: {};", rem(*line));
    }

    css.push('\n');
    for (name, weight) in tokens.weight.iter() {
        let _ = writeln!(css, "  --font-weight-{name}: {weight};");
    }

    css.push('\n');
    for (name, tracking) in tokens.tracking.iter() {
        let _ = writeln!(css, "  --tracking-{name}: {};", em(*tracking));
    }

    // Tailwind makes every distance a number of units (`p-4` is four).
    let _ = writeln!(css, "\n  --spacing: {};", rem(tokens.space.unit));

    css.push('\n');
    for (name, radius) in tokens.radius.iter() {
        let _ = writeln!(css, "  --radius-{name}: {};", corner(*radius));
    }

    css.push('\n');
    for (name, shadow) in tokens.elevation.light.iter() {
        let _ = writeln!(css, "  --shadow-{name}: {shadow};");
    }

    css.push('\n');
    for (name, duration) in tokens.motion.duration.iter() {
        let _ = writeln!(css, "  --duration-{name}: {duration}ms;");
    }
    for (name, easing) in tokens.motion.easing.iter() {
        let _ = writeln!(css, "  --ease-{name}: {easing};");
    }
    // What a `transition` utility does when it is told nothing more.
    if let Some(duration) = tokens.motion.duration.get("base") {
        let _ = writeln!(css, "  --default-transition-duration: {duration}ms;");
    }
    if let Some(easing) = tokens.motion.easing.get("standard") {
        let _ = writeln!(css, "  --default-transition-timing-function: {easing};");
    }

    css.push_str("}\n\n@media (prefers-color-scheme: dark) {\n  :root {\n");
    for (name, color) in tokens.color.dark.iter() {
        let _ = writeln!(css, "    --color-{name}: {color};");
    }
    css.push('\n');
    for (name, shadow) in tokens.elevation.dark.iter() {
        let _ = writeln!(css, "    --shadow-{name}: {shadow};");
    }
    css.push_str("  }\n}\n");
    css
}

/// A `font-family`: the font, then what stands in for it.
pub(crate) fn stack(family: &str, fallback: &[String]) -> String {
    let mut stack = format!("\"{family}\"");
    for name in fallback {
        // A generic family (`serif`, `system-ui`) is a keyword: quoted, it
        // would be the name of a font.
        if name.contains(' ') {
            let _ = write!(stack, ", \"{name}\"");
        } else {
            let _ = write!(stack, ", {name}");
        }
    }
    stack
}

/// A spacing of the letters.
pub(crate) fn em(tracking: f64) -> String {
    if tracking == 0.0 {
        "0".to_owned()
    } else {
        format!("{tracking}em")
    }
}

/// A corner. One as round as it gets is not to grow with the text size.
fn corner(px: u16) -> String {
    if px >= 9999 {
        format!("{px}px")
    } else {
        rem(px)
    }
}
