//! The fonts of the design in a topcoat application: assets of its own,
//! bundled with it and served by it, so that no page loads a font from a
//! third party.

use std::fmt::Write;
use std::sync::LazyLock;

use topcoat::{
    Result,
    asset::{Asset, asset, asset_config},
    context::Cx,
    view::{Unescaped, View, component, view},
};

use crate::Tokens;

/// The files of `design/fonts` a browser is served, under the name the
/// tokens know each by (`web`).
pub const FONTS: [(&str, Asset); 2] = [
    ("Fraunces.woff2", asset!("../fonts/Fraunces.woff2")),
    ("Inter.woff2", asset!("../fonts/Inter.woff2")),
];

/// The tokens, read once.
static TOKENS: LazyLock<Tokens> = LazyLock::new(Tokens::load);

/// The file the tokens name `file`.
///
/// # Panics
///
/// Panics if it is not one of [`FONTS`].
fn file(name: &str) -> Asset {
    FONTS
        .iter()
        .find_map(|(file, asset)| (*file == name).then_some(*asset))
        .unwrap_or_else(|| panic!("design/tokens.toml names a font file web.rs does not: {name}"))
}

/// What the `<head>` of a page loads the fonts with: a `@font-face` for
/// each font of the tokens, at the address the application serves its file
/// at. The font of the text is fetched at once, the others when a page
/// first uses them.
#[component]
pub async fn fonts(cx: &Cx) -> Result<impl View> {
    let assets = asset_config(cx);
    let tokens = &*TOKENS;
    let text = tokens
        .font
        .get("sans")
        .map(|font| assets.resolve(cx, file(&font.web)));

    let mut faces = String::new();
    for (_, font) in tokens.font.iter() {
        let (lightest, heaviest) = font.weight;
        let _ = write!(
            faces,
            "@font-face{{font-family:\"{}\";src:url(\"{}\") format(\"woff2\");\
             font-weight:{lightest} {heaviest};font-display:swap}}",
            font.family,
            assets.resolve(cx, file(&font.web)),
        );
    }

    Ok(view! {
        if let Some(text) = text {
            <link rel="preload" href=(text) as="font" type="font/woff2" crossorigin="">
        }
        <style>(Unescaped::new_unchecked(faces))</style>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_of_the_tokens_is_an_asset() {
        for (_, font) in Tokens::load().font.iter() {
            file(&font.web);
        }
    }

    #[test]
    fn every_asset_is_a_font_of_the_tokens() {
        let tokens = Tokens::load();
        for (name, _) in FONTS {
            assert!(
                tokens.font.iter().any(|(_, font)| font.web == name),
                "{name}"
            );
        }
    }
}
