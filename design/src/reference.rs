//! The reference page: every token, shown as it looks, in light and in dark.
//! It is a file a browser opens as it is (`design/reference.html`), with the
//! fonts of `design/fonts` beside it.

use std::fmt::Write;

use crate::tailwind::{em, stack};
use crate::{GENERATED, Tokens, contrast};

/// What a text is shown with: both languages of imkitchen have their say.
const TITLE: &str = "Tarte aux pommes & crème fraîche";
const TEXT: &str = "Peel the apples, slice them thin and lay them over the pastry. 180 °C, 35 min.";

/// `design/reference.html`.
pub fn page(tokens: &Tokens) -> String {
    let mut html = format!(
        "<!doctype html>\n<!-- {GENERATED} -->\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n\
         <title>imkitchen design tokens</title>\n<style>\n"
    );
    html.push_str(&variables(tokens));
    html.push_str(STYLE);
    html.push_str("</style>\n</head>\n<body>\n<main>\n");
    html.push_str(
        "<header>\n<h1>Design tokens</h1>\n\
         <p class=\"lead\">Every colour, font, size and shape of imkitchen, as \
         <code>design/tokens.toml</code> decides them for www, admin, app and the mobile app. \
         The page follows the theme of the system; what depends on the theme is shown in \
         both.</p>\n</header>\n",
    );
    colors(&mut html, tokens);
    contrasts(&mut html, tokens);
    typography(&mut html, tokens);
    spacing(&mut html, tokens);
    radii(&mut html, tokens);
    elevation(&mut html, tokens);
    motion(&mut html, tokens);
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

/// The tokens as custom properties, and the fonts: for the page, which
/// follows the system, and for what shows one theme whatever the system
/// says (`.light`, `.dark`).
fn variables(tokens: &Tokens) -> String {
    let mut css = String::new();
    for (_, font) in tokens.font.iter() {
        let (lightest, heaviest) = font.weight;
        let _ = writeln!(
            css,
            "@font-face {{ font-family: \"{}\"; src: url(\"fonts/{}\") format(\"woff2\"); \
             font-weight: {lightest} {heaviest}; font-display: swap; }}",
            font.family, font.web
        );
    }

    let themed = |css: &mut String, theme: &str, indent: &str| {
        let (colors, shadows) = if theme == "dark" {
            (&tokens.color.dark, &tokens.elevation.dark)
        } else {
            (&tokens.color.light, &tokens.elevation.light)
        };
        for (name, color) in colors.iter() {
            let _ = writeln!(css, "{indent}--color-{name}: {color};");
        }
        for (name, shadow) in shadows.iter() {
            let _ = writeln!(css, "{indent}--shadow-{name}: {shadow};");
        }
    };

    css.push_str(":root {\n  color-scheme: light dark;\n");
    themed(&mut css, "light", "  ");
    for (role, font) in tokens.font.iter() {
        let _ = writeln!(
            css,
            "  --font-{role}: {};",
            stack(&font.family, &font.fallback)
        );
    }
    for (name, radius) in tokens.radius.iter() {
        let _ = writeln!(css, "  --radius-{name}: {radius}px;");
    }
    css.push_str("}\n@media (prefers-color-scheme: dark) {\n  :root {\n");
    themed(&mut css, "dark", "    ");
    css.push_str("  }\n}\n.light {\n  color-scheme: light;\n");
    themed(&mut css, "light", "  ");
    css.push_str("}\n.dark {\n  color-scheme: dark;\n");
    themed(&mut css, "dark", "  ");
    css.push_str("}\n");
    css
}

/// How the page itself looks: with the tokens, and nothing else.
const STYLE: &str = r#"
* { box-sizing: border-box; }
body { margin: 0; background: var(--color-paper); color: var(--color-ink);
  font: 16px/24px var(--font-sans); -webkit-font-smoothing: antialiased; }
main { max-width: 1120px; margin: 0 auto; padding: 48px 24px 96px; }
h1, h2, h3 { font-family: var(--font-serif); font-weight: 600; letter-spacing: -0.02em; margin: 0; }
h1 { font-size: 48px; line-height: 52px; }
h2 { font-size: 30px; line-height: 36px; margin-top: 64px; padding-top: 24px;
  border-top: 1px solid var(--color-line); }
h3 { font-size: 20px; line-height: 28px; margin: 32px 0 12px; }
p { margin: 12px 0 0; }
.lead { max-width: 68ch; color: var(--color-ink-muted); font-size: 18px; line-height: 28px; }
.note { max-width: 68ch; color: var(--color-ink-muted); }
code, .value { font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace; font-size: 13px; }
.value { color: var(--color-ink-muted); }
.themes { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 24px;
  margin-top: 24px; }
.theme { background: var(--color-paper); color: var(--color-ink); padding: 24px;
  border: 1px solid var(--color-line); border-radius: var(--radius-lg); }
.theme > h3 { margin-top: 0; }
.swatches { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 16px; }
.swatch .chip { height: 64px; border: 1px solid var(--color-line); border-radius: var(--radius-md); }
.swatch .name { display: block; margin-top: 8px; font-size: 14px; line-height: 20px; font-weight: 600; }
table { border-collapse: collapse; width: 100%; margin-top: 24px; font-size: 14px; line-height: 20px; }
th, td { text-align: left; padding: 8px 12px; border-bottom: 1px solid var(--color-line); }
th { color: var(--color-ink-muted); font-weight: 500; }
.sample { display: inline-block; min-width: 132px; padding: 6px 12px; font-weight: 500;
  border-radius: var(--radius-sm); }
.sample.edge { background-clip: padding-box; border: 2px solid; }
.pass { color: var(--color-success); font-weight: 600; }
.fail { color: var(--color-danger); font-weight: 600; }
.specimen { display: grid; grid-template-columns: 148px 1fr; gap: 8px 24px; align-items: baseline;
  padding: 16px 0; border-bottom: 1px solid var(--color-line); }
.specimen p { margin: 0; overflow-wrap: anywhere; }
.serif { font-family: var(--font-serif); font-weight: 600; letter-spacing: -0.02em; }
.row { display: grid; grid-template-columns: 148px 1fr; gap: 24px; align-items: center; padding: 8px 0; }
.bar { height: 16px; background: var(--color-accent); border-radius: 4px; }
.shapes { display: flex; flex-wrap: wrap; gap: 24px; margin-top: 24px; }
.shape { width: 132px; }
.shape .box { height: 96px; background: var(--color-surface); border: 1px solid var(--color-line-strong); }
.shape .lifted { height: 96px; background: var(--color-surface); border-radius: var(--radius-lg); }
.shape .name { display: block; margin-top: 12px; font-size: 14px; line-height: 20px; font-weight: 600; }
.track { background: var(--color-sunken); border-radius: var(--radius-full); padding: 4px; }
.runner { width: 32px; height: 32px; background: var(--color-accent); border-radius: var(--radius-full);
  transition-property: transform; }
.track:hover .runner, .track:focus .runner { transform: translateX(240px); }
@media (prefers-reduced-motion: reduce) { .runner { transition-duration: 0s !important; } }
"#;

fn colors(html: &mut String, tokens: &Tokens) {
    html.push_str("<section>\n<h2>Colour</h2>\n<div class=\"themes\">\n");
    for (theme, colors) in tokens.color.each() {
        let _ = writeln!(
            html,
            "<div class=\"theme {theme}\">\n<h3>{}</h3>\n<div class=\"swatches\">",
            titled(theme)
        );
        for (name, color) in colors.iter() {
            let _ = writeln!(
                html,
                "<div class=\"swatch\"><div class=\"chip\" style=\"background: {color}\"></div>\
                 <span class=\"name\">{name}</span><span class=\"value\">{color}</span></div>"
            );
        }
        html.push_str("</div>\n</div>\n");
    }
    html.push_str("</div>\n</section>\n");
}

fn contrasts(html: &mut String, tokens: &Tokens) {
    let _ = writeln!(
        html,
        "<section>\n<h2>Contrast</h2>\n\
         <p class=\"note\">What the design draws over what, held to WCAG AA: {} to 1 for a \
         text, {} to 1 for the edge of a control. A test fails under it.</p>\n\
         <table>\n<thead><tr><th>Drawn</th><th>Over</th><th>At least</th>\
         <th>Light</th><th></th><th>Dark</th><th></th></tr></thead>\n<tbody>",
        contrast::TEXT,
        contrast::CONTROL
    );
    for pair in contrast::pairs() {
        let _ = write!(
            html,
            "<tr><td>{}</td><td>{}</td><td>{}</td>",
            pair.foreground, pair.background, pair.min
        );
        for (_, colors) in tokens.color.each() {
            let (Some(foreground), Some(background)) =
                (colors.get(pair.foreground), colors.get(pair.background))
            else {
                html.push_str("<td></td><td></td>");
                continue;
            };
            let ratio = contrast::ratio(*foreground, *background);
            // The edge of a control is shown as one, a text as a text.
            let sample = if pair.min < contrast::TEXT {
                format!(
                    "<span class=\"sample edge\" style=\"background-color: {background}; \
                     border-color: {foreground}; color: transparent\">Aa</span>"
                )
            } else {
                format!(
                    "<span class=\"sample\" style=\"background: {background}; \
                     color: {foreground}\">Aa {foreground}</span>"
                )
            };
            let verdict = if ratio >= pair.min { "pass" } else { "fail" };
            let _ = write!(
                html,
                "<td>{sample}</td><td class=\"{verdict}\">{ratio:.2}</td>"
            );
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</tbody>\n</table>\n</section>\n");
}

fn typography(html: &mut String, tokens: &Tokens) {
    html.push_str("<section>\n<h2>Typography</h2>\n<h3>Fonts</h3>\n");
    for (role, font) in tokens.font.iter() {
        let (lightest, heaviest) = font.weight;
        let _ = writeln!(
            html,
            "<div class=\"specimen\"><div><strong>{role}</strong><br>\
             <span class=\"value\">{} · {lightest}–{heaviest}<br>{}</span></div>\
             <p style=\"font: 500 36px/40px var(--font-{role})\">{TITLE}</p></div>",
            font.family, font.web
        );
    }

    html.push_str(
        "<h3>Scale</h3>\n<p class=\"note\">The size of a text and the height of its line, in \
         pixels: a title in the serif, a text in the sans-serif.</p>\n",
    );
    for (name, (size, line)) in tokens.text.iter().rev() {
        let _ = writeln!(
            html,
            "<div class=\"specimen\"><div><strong>{name}</strong><br>\
             <span class=\"value\">{size} / {line}</span></div>\
             <div><p class=\"serif\" style=\"font-size: {size}px; line-height: {line}px\">{TITLE}</p>\
             <p style=\"font-size: {size}px; line-height: {line}px\">{TEXT}</p></div></div>"
        );
    }

    html.push_str("<h3>Weight</h3>\n");
    for (name, weight) in tokens.weight.iter() {
        let _ = writeln!(
            html,
            "<div class=\"specimen\"><div><strong>{name}</strong><br>\
             <span class=\"value\">{weight}</span></div>\
             <p style=\"font-weight: {weight}; font-size: 18px; line-height: 28px\">{TEXT}</p></div>"
        );
    }

    html.push_str("<h3>Tracking</h3>\n");
    for (name, tracking) in tokens.tracking.iter() {
        let tracking = em(*tracking);
        let _ = writeln!(
            html,
            "<div class=\"specimen\"><div><strong>{name}</strong><br>\
             <span class=\"value\">{tracking}</span></div>\
             <p style=\"font: 600 30px/36px var(--font-serif); letter-spacing: {tracking}\">\
             {TITLE}</p></div>"
        );
    }
    html.push_str("</section>\n");
}

fn spacing(html: &mut String, tokens: &Tokens) {
    let unit = tokens.space.unit;
    let _ = writeln!(
        html,
        "<section>\n<h2>Spacing</h2>\n\
         <p class=\"note\">Every distance is a number of units of {unit} pixels.</p>"
    );
    for step in &tokens.space.steps {
        let px = step * unit;
        let _ = writeln!(
            html,
            "<div class=\"row\"><div><strong>{step}</strong> <span class=\"value\">{px}px</span></div>\
             <div class=\"bar\" style=\"width: {px}px\"></div></div>"
        );
    }
    html.push_str("</section>\n");
}

fn radii(html: &mut String, tokens: &Tokens) {
    html.push_str("<section>\n<h2>Radius</h2>\n<div class=\"shapes\">\n");
    for (name, radius) in tokens.radius.iter() {
        let _ = writeln!(
            html,
            "<div class=\"shape\"><div class=\"box\" style=\"border-radius: {radius}px\"></div>\
             <span class=\"name\">{name}</span><span class=\"value\">{radius}px</span></div>"
        );
    }
    html.push_str("</div>\n</section>\n");
}

fn elevation(html: &mut String, tokens: &Tokens) {
    html.push_str("<section>\n<h2>Elevation</h2>\n<div class=\"themes\">\n");
    for (theme, shadows) in tokens.elevation.each() {
        let _ = writeln!(
            html,
            "<div class=\"theme {theme}\">\n<h3>{}</h3>\n<div class=\"shapes\">",
            titled(theme)
        );
        for (name, shadow) in shadows.iter() {
            let _ = writeln!(
                html,
                "<div class=\"shape\"><div class=\"lifted\" style=\"box-shadow: {shadow}\"></div>\
                 <span class=\"name\">{name}</span></div>"
            );
        }
        html.push_str("</div>\n</div>\n");
    }
    html.push_str("</div>\n</section>\n");
}

fn motion(html: &mut String, tokens: &Tokens) {
    html.push_str(
        "<section>\n<h2>Motion</h2>\n\
         <p class=\"note\">How long a change takes and how it moves: point at a track, or \
         give it the focus.</p>\n<h3>Duration</h3>\n",
    );
    let standard = tokens
        .motion
        .easing
        .get("standard")
        .map_or("ease", String::as_str);
    for (name, duration) in tokens.motion.duration.iter() {
        runner(html, name, &format!("{duration}ms"), *duration, standard);
    }
    html.push_str("<h3>Easing</h3>\n");
    // Slow enough to tell one from another.
    let slowest = tokens
        .motion
        .duration
        .iter()
        .map(|(_, duration)| *duration)
        .max()
        .unwrap_or(300);
    for (name, easing) in tokens.motion.easing.iter() {
        runner(html, name, easing, slowest * 2, easing);
    }
    html.push_str("</section>\n");
}

fn runner(html: &mut String, name: &str, value: &str, duration: u16, easing: &str) {
    let _ = writeln!(
        html,
        "<div class=\"row\"><div><strong>{name}</strong><br><span class=\"value\">{value}</span></div>\
         <div class=\"track\" tabindex=\"0\" style=\"width: 280px\"><div class=\"runner\" \
         style=\"transition-duration: {duration}ms; transition-timing-function: {easing}\"></div>\
         </div></div>"
    );
}

/// `light` as a title: `Light`.
fn titled(theme: &str) -> String {
    let mut characters = theme.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}
