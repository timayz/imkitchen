//! The fonts and the icons of the design in a topcoat application: assets
//! of its own, bundled with it and served by it, so that no page loads
//! either from a third party.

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
    ("YoungSerif.woff2", asset!("../fonts/YoungSerif.woff2")),
    ("Figtree.woff2", asset!("../fonts/Figtree.woff2")),
];

/// The files of `design/icons` a browser is served, under their name: the
/// icon of a tab as a drawing, the same for a browser that takes none, and
/// the one of a home screen. `design/icons/render.sh` draws the last two
/// from the first.
pub const ICONS: [(&str, Asset); 3] = [
    ("icon.svg", ICON),
    ("icon-32.png", ICON_32),
    ("touch-icon.png", TOUCH_ICON),
];

const ICON: Asset = asset!("../icons/icon.svg");
const ICON_32: Asset = asset!("../icons/icon-32.png");
const TOUCH_ICON: Asset = asset!("../icons/touch-icon.png");

/// The picture of a link to imkitchen, where one is shown with one: a
/// messaging application, a social network. [`PREVIEW_SIZE`] says how large
/// it is.
pub const PREVIEW: (&str, Asset) = ("preview.png", asset!("../icons/preview.png"));

/// The icons of an application that is installed, on a home screen or a
/// desktop: the file, how wide and high it is in pixels, and what it is for
/// in a web manifest (`any`, or `maskable` for the one a system cuts its
/// own shape out of). `design/icons/render.sh` draws them too.
pub const INSTALLED: [(&str, Asset, u32, &str); 3] = [
    ("icon-192.png", asset!("../icons/icon-192.png"), 192, "any"),
    ("icon-512.png", asset!("../icons/icon-512.png"), 512, "any"),
    (
        "icon-maskable.png",
        asset!("../icons/icon-maskable.png"),
        512,
        "maskable",
    ),
];

/// The width and the height of [`PREVIEW`], in pixels.
pub const PREVIEW_SIZE: (u32, u32) = (1200, 630);

/// Every file of the design each application serves, with the type it is
/// served as: the fonts and the icons.
pub fn files() -> impl Iterator<Item = (&'static str, &'static str, Asset)> {
    let fonts = FONTS
        .into_iter()
        .map(|(file, font)| (file, "font/woff2", font));
    let icons = ICONS.into_iter().map(|(file, icon)| {
        let kind = if file.ends_with(".svg") {
            "image/svg+xml"
        } else {
            "image/png"
        };
        (file, kind, icon)
    });
    fonts.chain(icons)
}

/// The tokens, read once.
static TOKENS: LazyLock<Tokens> = LazyLock::new(Tokens::load);

/// The ground of the tokens, in light: what an installed application is
/// drawn on while it opens.
pub fn ground() -> Option<String> {
    TOKENS.color.light.get("ground").map(ToString::to_string)
}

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

/// What the `<head>` of a page names the icons with, and the colour a
/// browser draws around the page: the ground, in light and in dark. A
/// browser takes the last icon it can draw: the drawing where it draws
/// one.
#[component]
pub async fn icons(cx: &Cx) -> Result<impl View> {
    let tokens = &*TOKENS;
    let ground =
        |colors: &crate::Entries<crate::Color>| colors.get("ground").map(ToString::to_string);
    let (light, dark) = (ground(&tokens.color.light), ground(&tokens.color.dark));

    Ok(view! {
        <link rel="icon" href=(ICON_32) type="image/png" sizes="32x32">
        <link rel="icon" href=(ICON) type="image/svg+xml">
        <link rel="apple-touch-icon" href=(TOUCH_ICON)>
        if let Some(light) = light {
            <meta name="theme-color" content=(light) media="(prefers-color-scheme: light)">
        }
        if let Some(dark) = dark {
            <meta name="theme-color" content=(dark) media="(prefers-color-scheme: dark)">
        }
    })
}

/// The pot of imkitchen beside its name, in the colours of the tokens: the
/// drawing of `icons/icon.svg` without its tile, so it sits on any ground.
/// It says nothing the name beside it does not.
const POT: &str = r#"<svg aria-hidden="true" viewBox="-290 -260 580 480" width="48" height="40"><g fill="var(--color-tomato)"><path d="M -180 -80 L -180 120 Q -180 180 -120 200 L 120 200 Q 180 180 180 120 L 180 -80 Q 180 -100 160 -100 L -160 -100 Q -180 -100 -180 -80 Z"/><path d="M -200 -40 Q -240 -40 -260 -60 L -260 -100 Q -260 -120 -240 -120 L -220 -120 Q -200 -120 -200 -100 Z"/><path d="M 200 -40 Q 240 -40 260 -60 L 260 -100 Q 260 -120 240 -120 L 220 -120 Q 200 -120 200 -100 Z"/><ellipse cx="0" cy="-100" rx="200" ry="28"/></g><path fill="var(--color-sun)" d="M -25 -140 Q -25 -160 0 -160 Q 25 -160 25 -140 L 25 -120 Q 25 -110 15 -105 Q 0 -100 -15 -105 Q -25 -110 -25 -120 Z"/><rect fill="var(--color-ground)" x="-70" y="-60" width="140" height="140" rx="8"/></svg>"#;

/// The pot, where a page starts with the name of imkitchen.
#[component]
pub async fn pot(cx: &Cx) -> Result<impl View> {
    Ok(view! { (Unescaped::new_unchecked(POT)) })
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
