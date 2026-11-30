//! The design tokens of imkitchen, and everything written from them.
//!
//! `design/tokens.toml` is the one place a colour, a font, a size or a shape
//! is decided ([`Tokens`]). From it are written ([`outputs`]):
//!
//! - the Tailwind theme www, admin and app import in their stylesheet
//!   (`design/web/tokens.css`);
//! - the custom properties of the Lynx pages, and the colours of what cannot
//!   take one, for the mobile app (`mobile/src/styles/tokens.css`,
//!   `mobile/src/lib/tokens.ts`), and its fonts
//!   (`mobile/src/styles/fonts.css`);
//! - the reference page, which shows every token (`design/reference.html`).
//!
//! They are kept in the repository: the mobile app is built without Rust,
//! and a change of a token is read in a diff. `make tokens` writes them
//! again, and a test fails while one of them is behind the tokens.
//!
//! The colours a text or a control is drawn in are held to WCAG AA against
//! what they are drawn over ([`contrast`]), in light and in dark.
//!
//! With the `web` feature, [`web`] gives a topcoat application the fonts and
//! the icons (`design/icons`) as assets of its own: none is loaded from a
//! third party.

pub mod contrast;
mod lynx;
mod reference;
mod tailwind;
mod tokens;
#[cfg(feature = "web")]
pub mod web;

pub use tokens::{Color, Entries, Font, Motion, Space, Themed, Tokens};

/// What every written file starts by saying, in a comment of its language.
const GENERATED: &str = "Generated from design/tokens.toml by `make tokens`: do not edit.";

/// A file written from the tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Where it is kept, from the root of the repository.
    pub path: &'static str,
    pub content: String,
}

/// Every file written from `tokens`.
pub fn outputs(tokens: &Tokens) -> Vec<Output> {
    vec![
        Output {
            path: "design/web/tokens.css",
            content: tailwind::theme(tokens),
        },
        Output {
            path: "design/reference.html",
            content: reference::page(tokens),
        },
        Output {
            path: "mobile/src/styles/tokens.css",
            content: lynx::stylesheet(tokens),
        },
        Output {
            path: "mobile/src/styles/fonts.css",
            content: lynx::fonts(tokens),
        },
        Output {
            path: "mobile/src/lib/tokens.ts",
            content: lynx::module(tokens),
        },
    ]
}

/// A length in pixels as a browser is given it: in rem, so that it follows
/// the text size its user chose.
fn rem(px: u16) -> String {
    if px == 0 {
        return "0".to_owned();
    }
    format!("{}rem", f64::from(px) / 16.0)
}
