//! The tokens as the mobile app takes them: the custom properties of its
//! Lynx pages, and the colours of what cannot take one.
//!
//! Lynx lays out in pixels, and its `@font-face` takes one file a weight:
//! a font is a family of its own for each weight the app uses.

use std::fmt::Write;

use crate::tailwind::em;
use crate::{Font, GENERATED, Tokens};

/// `mobile/src/styles/tokens.css`.
pub fn stylesheet(tokens: &Tokens) -> String {
    let mut css = format!(
        "/*\n * {GENERATED}\n *\n \
         * The design tokens every screen is built from, light then dark. A screen\n \
         * takes them through `var()` only; `Screen` (src/ui/Screen.tsx) puts\n \
         * `theme--dark` on the page root when the system is in dark mode. What cannot\n \
         * take a variable reads the same colours from src/lib/tokens.ts.\n */\n:root {{\n"
    );

    for (name, color) in tokens.color.light.iter() {
        let _ = writeln!(css, "  --color-{name}: {color};");
    }

    css.push('\n');
    for (_, font) in tokens.font.iter() {
        for (role, file) in font.lynx.iter() {
            let _ = writeln!(css, "  --font-{role}: '{}';", Font::lynx_family(file));
        }
    }

    css.push('\n');
    for (name, (size, line)) in tokens.text.iter() {
        let _ = writeln!(css, "  --text-{name}: {size}px;");
        let _ = writeln!(css, "  --leading-{name}: {line}px;");
    }

    css.push('\n');
    for (name, tracking) in tokens.tracking.iter() {
        let _ = writeln!(css, "  --tracking-{name}: {};", em(*tracking));
    }

    css.push('\n');
    for step in &tokens.space.steps {
        let _ = writeln!(css, "  --space-{step}: {}px;", step * tokens.space.unit);
    }

    css.push('\n');
    for (name, radius) in tokens.radius.iter() {
        let _ = writeln!(css, "  --radius-{name}: {radius}px;");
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

    css.push_str("}\n\n.theme--dark {\n");
    for (name, color) in tokens.color.dark.iter() {
        let _ = writeln!(css, "  --color-{name}: {color};");
    }
    css.push('\n');
    for (name, shadow) in tokens.elevation.dark.iter() {
        let _ = writeln!(css, "  --shadow-{name}: {shadow};");
    }
    css.push_str("}\n");
    css
}

/// `mobile/src/styles/fonts.css`.
pub fn fonts(tokens: &Tokens) -> String {
    let mut css = format!(
        "/*\n * {GENERATED}\n *\n \
         * The fonts of the design tokens, one static file a weight, cut down to\n \
         * Latin: Lynx `@font-face` ignores `font-weight`, so each weight is a family\n \
         * of its own (`--font-title`, `--font-text`, `--font-strong` in tokens.css),\n \
         * and a rule never sets a `font-weight`, which Android would stack as a\n \
         * synthetic bold on top of the outlines. The files (SIL OFL, see\n \
         * ../assets/fonts) are inlined as base64 by rspeedy\n \
         * (`output.dataUriLimit.font` in app.config.ts): Lynx only loads a custom\n \
         * font from `url()` (remote or data URI) or an absolute `local(file://…)`.\n */\n"
    );
    for (_, font) in tokens.font.iter() {
        for (_, file) in font.lynx.iter() {
            let _ = write!(
                css,
                "@font-face {{\n  font-family: '{}';\n  src: url('../assets/fonts/{file}');\n}}\n",
                Font::lynx_family(file)
            );
        }
    }
    css
}

/// `mobile/src/lib/tokens.ts`.
pub fn module(tokens: &Tokens) -> String {
    let mut ts = format!(
        "// {GENERATED}\n\n\
         /**\n \
         * The colours of the design, light and dark, for what takes a literal instead\n \
         * of a CSS variable. They are the `--color-*` of src/styles/tokens.css.\n \
         */\n\
         export const color = {{\n"
    );
    for (theme, colors) in tokens.color.each() {
        let _ = writeln!(ts, "  {theme}: {{");
        for (name, color) in colors.iter() {
            let _ = writeln!(ts, "    {}: '{color}',", camel(name));
        }
        ts.push_str("  },\n");
    }
    ts.push_str("};\n");
    ts
}

/// `ink-muted` as a property of a TypeScript object: `inkMuted`.
fn camel(name: &str) -> String {
    let mut camel = String::with_capacity(name.len());
    let mut upper = false;
    for character in name.chars() {
        if character == '-' {
            upper = true;
        } else if upper {
            camel.extend(character.to_uppercase());
            upper = false;
        } else {
            camel.push(character);
        }
    }
    camel
}

#[cfg(test)]
mod tests {
    use super::camel;

    #[test]
    fn a_name_is_a_property() {
        assert_eq!(camel("paper"), "paper");
        assert_eq!(camel("ink-muted"), "inkMuted");
        assert_eq!(camel("on-accent"), "onAccent");
    }
}
