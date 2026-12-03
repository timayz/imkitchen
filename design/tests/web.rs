//! What the pages of www, admin and app are held to: no colour, no font, no
//! size of text, no distance and no corner but those of the tokens.
//!
//! A page is styled by the classes its Rust names, and by the parts the
//! three share (`design/web/components.css`): every class of both is read
//! here. The theme the tokens are written as drops what Tailwind comes with
//! (`design/web/tokens.css`), so a class of the stock palette would draw
//! nothing; this says so before a page is looked at. The size of a thing
//! (`w-56`, `max-w-3xl`, `min-h-12`) stays a number, as in the mobile app.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use imkitchen_design::Tokens;

/// The applications whose pages are read.
const APPLICATIONS: [&str; 3] = ["www", "admin", "app"];

/// What a class that names a colour may say instead of one.
const NO_COLOUR: [&str; 3] = ["transparent", "current", "inherit"];

/// What the tokens allow, as the words a class ends with.
struct Allowed {
    colours: BTreeSet<String>,
    sizes: BTreeSet<String>,
    fonts: BTreeSet<String>,
    tracking: BTreeSet<String>,
    steps: BTreeSet<String>,
    corners: BTreeSet<String>,
    shadows: BTreeSet<String>,
    durations: BTreeSet<String>,
    easings: BTreeSet<String>,
}

impl Allowed {
    fn of(tokens: &Tokens) -> Self {
        let set = |names: &mut dyn Iterator<Item = &str>| names.map(str::to_owned).collect();
        Self {
            colours: set(&mut tokens.color.light.names()),
            sizes: set(&mut tokens.text.names()),
            fonts: set(&mut tokens.font.names().chain(tokens.weight.names())),
            tracking: set(&mut tokens.tracking.names()),
            steps: tokens.space.steps.iter().map(u16::to_string).collect(),
            corners: set(&mut tokens.radius.names()),
            shadows: set(&mut tokens.elevation.light.names()),
            durations: set(&mut tokens.motion.duration.names()),
            easings: set(&mut tokens.motion.easing.names()),
        }
    }

    /// A colour of the tokens, as it is or let through in part
    /// (`accent/40`).
    fn colour(&self, value: &str) -> bool {
        let name = value.split_once('/').map_or(value, |(name, _)| name);
        self.colours.contains(name) || NO_COLOUR.contains(&name)
    }

    /// Why `class` is not of the tokens, when it is not. `class` is one
    /// word of a `class` attribute or of an `@apply`.
    fn refuses(&self, class: &str) -> Option<&'static str> {
        // What a class applies under (`md:`, `hover:`) and its sign change
        // nothing to what it draws with.
        let utility = class.rsplit(':').next().unwrap_or(class);
        let utility = utility.trim_start_matches(['-', '!']);
        let Some((family, value)) = utility.split_once('-') else {
            return match utility {
                "rounded" => Some("a corner of no token"),
                "shadow" => Some("a shadow of no token"),
                _ => None,
            };
        };
        let number = |value: &str| value.parse::<u16>().is_ok();

        match family {
            "bg" => (!self.colour(value)).then_some("a colour of no token"),
            "text" => {
                let said = [
                    "left", "center", "right", "justify", "start", "end", "wrap", "nowrap",
                    "balance", "pretty", "ellipsis", "clip",
                ];
                (!self.colour(value) && !self.sizes.contains(value) && !said.contains(&value))
                    .then_some("a colour or a size of text of no token")
            }
            "border" | "divide" | "ring" | "outline" | "decoration" => {
                // The side comes before the colour: `border-t-line`.
                let value = ["t-", "r-", "b-", "l-", "x-", "y-", "s-", "e-", "offset-"]
                    .iter()
                    .find_map(|side| value.strip_prefix(side))
                    .unwrap_or(value);
                let said = [
                    "t", "r", "b", "l", "x", "y", "s", "e", "collapse", "separate", "solid",
                    "dashed", "dotted", "double", "none", "hidden", "inset", "reverse", "auto",
                    "wavy",
                ];
                (!self.colour(value) && !number(value) && !said.contains(&value))
                    .then_some("a colour of no token")
            }
            "fill" | "stroke" | "accent" | "caret" | "placeholder" => {
                (!self.colour(value) && !number(value) && value != "none" && value != "auto")
                    .then_some("a colour of no token")
            }
            "shadow" => (!self.shadows.contains(value) && value != "none" && !self.colour(value))
                .then_some("a shadow of no token"),
            "rounded" => {
                let corner = value.rsplit('-').next().unwrap_or(value);
                (!self.corners.contains(corner) && corner != "none")
                    .then_some("a corner of no token")
            }
            "font" => (!self.fonts.contains(value)).then_some("a font or a weight of no token"),
            "tracking" => (!self.tracking.contains(value)).then_some("a tracking of no token"),
            // The height of a line comes with the size of its text.
            "leading" => (value != "none").then_some("a height of line of no token"),
            "duration" => (!self.durations.contains(value)).then_some("a duration of no token"),
            "ease" => (!self.easings.contains(value)).then_some("an easing of no token"),
            "p" | "pt" | "pr" | "pb" | "pl" | "px" | "py" | "ps" | "pe" | "m" | "mt" | "mr"
            | "mb" | "ml" | "mx" | "my" | "ms" | "me" | "gap" | "space" => {
                let step = ["x-", "y-"]
                    .iter()
                    .find_map(|axis| value.strip_prefix(axis))
                    .unwrap_or(value);
                (!self.steps.contains(step) && !["0", "px", "auto", "reverse"].contains(&step))
                    .then_some("a distance of no step of the tokens")
            }
            _ => None,
        }
    }
}

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every `.rs` file under `dir`.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// What is written between quotes in a line of Rust: a `class` is one of
/// them, whichever way a page puts it together.
fn literals(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else { break };
        found.push(&after[..end]);
        rest = &after[end + 1..];
    }
    found
}

/// A word that could be a class: what a sentence, an address or a query
/// holds is not read as one.
fn class_like(word: &str) -> bool {
    word.contains('-')
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-:/.[]()_#%,!*".contains(c))
}

#[test]
fn the_pages_use_no_colour_font_or_spacing_outside_the_tokens() {
    let allowed = Allowed::of(&Tokens::load());
    let root = root();
    let mut refused = Vec::new();

    for application in APPLICATIONS {
        let mut files = Vec::new();
        sources(&root.join(application).join("src"), &mut files);
        assert!(!files.is_empty(), "{application} has no page");
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            for (at, line) in source.lines().enumerate() {
                // A comment says what it likes.
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for class in literals(line)
                    .into_iter()
                    .flat_map(str::split_whitespace)
                    .filter(|word| class_like(word))
                {
                    if let Some(why) = allowed.refuses(class) {
                        refused.push(format!(
                            "{}:{}: `{class}` is {why}",
                            file.strip_prefix(&root).unwrap().display(),
                            at + 1
                        ));
                    }
                }
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn the_shared_parts_use_no_colour_font_or_spacing_outside_the_tokens() {
    let allowed = Allowed::of(&Tokens::load());
    let parts = std::fs::read_to_string(root().join("design/web/components.css")).unwrap();
    let mut refused = Vec::new();
    let mut applied = 0;

    for (at, line) in parts.lines().enumerate() {
        let line = line.trim();
        if let Some(classes) = line.strip_prefix("@apply ") {
            for class in classes.trim_end_matches(';').split_whitespace() {
                applied += 1;
                if let Some(why) = allowed.refuses(class) {
                    refused.push(format!("{}: `{class}` is {why}", at + 1));
                }
            }
            continue;
        }
        // Outside an `@apply`, a rule may only name a token.
        let Some((property, value)) = line.split_once(':') else {
            continue;
        };
        let held = [
            "color",
            "background",
            "border",
            "outline",
            "font",
            "padding",
            "margin",
            "gap",
            "radius",
            "shadow",
            "letter-spacing",
            "line-height",
        ];
        if !line.ends_with(';') || !held.iter().any(|name| property.contains(name)) {
            continue;
        }
        // The width of an outline or of an edge and how far an outline
        // stands off are sizes of a thing, and so is the shape of a blob,
        // which no corner of the tokens draws.
        if property.ends_with("-width") || (property == "border-radius" && value.contains('%')) {
            continue;
        }
        let literal = value
            .split_whitespace()
            .map(|word| word.trim_end_matches(';'))
            .any(|word| {
                !word.starts_with("var(--")
                    && !["solid", "light", "dark", "none", "inherit"].contains(&word)
                    && !(property.contains("outline") && word.ends_with("px"))
            });
        if literal {
            refused.push(format!("{}: `{line}` names no token", at + 1));
        }
    }

    assert!(applied > 0, "components.css applies nothing");
    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn a_class_outside_the_tokens_is_refused() {
    let allowed = Allowed::of(&Tokens::load());
    for class in [
        "bg-stone-50",
        "text-white",
        "hover:text-red-700",
        "md:border-stone-200",
        "border-t-amber-300",
        "bg-[#fff]",
        "text-6xl",
        "text-[13px]",
        "font-black",
        "font-mono",
        "leading-relaxed",
        "tracking-wide",
        "rounded",
        "rounded-2xl",
        "rounded-t-3xl",
        "shadow-xl",
        "p-7",
        "md:px-9",
        "mt-[3px]",
        "-mt-14",
        "gap-x-7",
        "space-y-11",
        "duration-300",
    ] {
        assert!(allowed.refuses(class).is_some(), "{class}");
    }
}

#[test]
fn a_class_of_the_tokens_is_let_through() {
    let allowed = Allowed::of(&Tokens::load());
    for class in [
        "bg-ground",
        "text-ink-muted",
        "hover:text-tomato-strong",
        "md:border-b-0",
        "border-t",
        "border-line-strong",
        "divide-y",
        "divide-line",
        "bg-tomato/40",
        "bg-transparent",
        "text-5xl",
        "text-center",
        "font-serif",
        "font-semibold",
        "tracking-tight",
        "rounded-md",
        "rounded-t-lg",
        "rounded-full",
        "shadow-md",
        "p-4",
        "md:px-8",
        "-mt-2",
        "mx-auto",
        "gap-x-6",
        "space-y-3",
        "duration-fast",
        // The size of a thing is a number.
        "w-56",
        "max-w-3xl",
        "min-h-12",
        "size-20",
        "grid-cols-[4.5rem_4.5rem_minmax(0,1fr)]",
    ] {
        assert_eq!(allowed.refuses(class), None, "{class}");
    }
}
