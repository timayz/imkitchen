//! The tokens, as `design/tokens.toml` holds them.

use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;

use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, Visitor};

/// The tokens of the design.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    /// The colours, by name.
    pub color: Themed<Entries<Color>>,
    /// The fonts, by role: `serif` for the titles, `sans` for the text.
    pub font: Entries<Font>,
    /// The type scale: the size of a text and the height of its line, in
    /// pixels.
    pub text: Entries<(u16, u16)>,
    /// The weights of a text.
    pub weight: Entries<u16>,
    /// The spacing of the letters, in em.
    pub tracking: Entries<f64>,
    pub space: Space,
    /// The corners, in pixels.
    pub radius: Entries<u16>,
    /// The shadows of what is lifted off the page.
    pub elevation: Themed<Entries<String>>,
    pub motion: Motion,
}

/// What is decided once for the light theme and once for the dark one,
/// under the same names.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Themed<T> {
    pub light: T,
    pub dark: T,
}

impl<T> Themed<T> {
    /// The two themes, by the name each is known under.
    pub fn each(&self) -> [(&'static str, &T); 2] {
        [("light", &self.light), ("dark", &self.dark)]
    }
}

/// A font of the design.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Font {
    pub family: String,
    /// What is used while the font is not there, or where it lacks a glyph.
    pub fallback: Vec<String>,
    /// The file of `design/fonts` a browser is served.
    pub web: String,
    /// The lightest and the heaviest weight the file holds.
    pub weight: (u16, u16),
    /// The files of `mobile/src/assets/fonts` the mobile app is given, by
    /// what each is for: one a weight.
    pub lynx: Entries<String>,
}

impl Font {
    /// The name a Lynx page knows the font of `file` by: the file's, without
    /// what kind of file it is.
    pub fn lynx_family(file: &str) -> &str {
        file.rsplit_once('.').map_or(file, |(family, _)| family)
    }
}

/// The distances: each is a number of units.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    /// The unit, in pixels.
    pub unit: u16,
    /// The numbers of units the mobile app is given by name.
    pub steps: Vec<u16>,
}

/// How a change of the interface moves.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// How long it takes, in milliseconds.
    pub duration: Entries<u16>,
    pub easing: Entries<String>,
}

impl Tokens {
    /// The tokens of imkitchen, as `design/tokens.toml` held them when this
    /// was compiled.
    ///
    /// # Panics
    ///
    /// Panics if the file is not what [`Tokens::parse`] accepts.
    pub fn load() -> Self {
        Self::parse(include_str!("../tokens.toml")).expect("design/tokens.toml")
    }

    /// The tokens `source` holds. The light and the dark theme must give the
    /// same names, in the same order: a colour only one of them had would be
    /// missing from the other.
    pub fn parse(source: &str) -> Result<Self, String> {
        let tokens: Self = toml::from_str(source).map_err(|error| error.to_string())?;
        same_names("color", &tokens.color)?;
        same_names("elevation", &tokens.elevation)?;
        if tokens.space.unit == 0 {
            return Err("space.unit is 0".to_owned());
        }
        Ok(tokens)
    }
}

fn same_names<T>(what: &str, themed: &Themed<Entries<T>>) -> Result<(), String> {
    if themed.light.names().eq(themed.dark.names()) {
        Ok(())
    } else {
        Err(format!(
            "{what}.light and {what}.dark do not give the same names in the same order"
        ))
    }
}

/// A colour: `#rrggbb` in the tokens, and wherever it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

impl Color {
    fn parse(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        if digits.len() != 6 || !digits.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(Self([channel(0)?, channel(2)?, channel(4)?]))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        Self::parse(&hex)
            .ok_or_else(|| de::Error::custom(format!("`{hex}` is not a colour written #rrggbb")))
    }
}

/// The values of a table of the tokens, in the order they are written in:
/// it is the order every file gives them in.
#[derive(Debug, Clone, PartialEq)]
pub struct Entries<T>(Vec<(String, T)>);

impl<T> Entries<T> {
    /// The value written under `name`.
    pub fn get(&self, name: &str) -> Option<&T> {
        self.0
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(name, _)| name.as_str())
    }
}

impl<T> Deref for Entries<T> {
    type Target = [(String, T)];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Entries<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for InOrder<T> {
            type Value = Entries<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a table")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(InOrder(PhantomData))
    }
}
