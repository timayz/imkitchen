//! What the tokens are held to: every file written from them is the one in
//! the repository, and what is read or acted on is legible, in light and in
//! dark.

use std::path::Path;

use imkitchen_design::{Tokens, contrast, outputs};

#[test]
fn the_written_files_follow_the_tokens() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let behind: Vec<_> = outputs(&Tokens::load())
        .into_iter()
        .filter(|output| {
            std::fs::read_to_string(root.join(output.path))
                .ok()
                .as_ref()
                != Some(&output.content)
        })
        .map(|output| output.path)
        .collect();
    assert!(
        behind.is_empty(),
        "behind design/tokens.toml, run `make tokens`: {behind:?}"
    );
}

#[test]
fn texts_and_controls_meet_wcag_aa_in_light_and_dark() {
    let tokens = Tokens::load();
    let mut failures = Vec::new();
    for (theme, colors) in tokens.color.each() {
        for pair in contrast::pairs() {
            let ratio = contrast::of(&pair, colors)
                .unwrap_or_else(|name| panic!("no colour `{name}` in color.{theme}"));
            if ratio < pair.min {
                failures.push(format!(
                    "{theme}: {} on {} is {ratio:.2}, under {}",
                    pair.foreground, pair.background, pair.min
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_colour_is_held_to_a_contrast() {
    // A colour no pair names could be given any value.
    let tokens = Tokens::load();
    let pairs = contrast::pairs();
    let unchecked: Vec<_> = tokens
        .color
        .light
        .names()
        // What only separates: it tells nothing a reader would miss.
        .filter(|name| *name != "line")
        .filter(|name| {
            !pairs
                .iter()
                .any(|pair| pair.foreground == *name || pair.background == *name)
        })
        .collect();
    assert!(unchecked.is_empty(), "{unchecked:?}");
}

#[test]
fn a_theme_that_lacks_a_colour_is_refused() {
    let source = include_str!("../tokens.toml").replacen("sunken = \"#1a1817\"\n", "", 1);
    let error = Tokens::parse(&source).unwrap_err();
    assert!(error.contains("color.light and color.dark"), "{error}");
}

#[test]
fn a_colour_that_is_not_one_is_refused() {
    let source = include_str!("../tokens.toml").replacen("#fdf6ec", "cream", 1);
    let error = Tokens::parse(&source).unwrap_err();
    assert!(error.contains("`cream` is not a colour"), "{error}");
}

#[test]
fn every_font_served_to_a_browser_is_in_the_repository_with_its_licence() {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    for (role, font) in Tokens::load().font.iter() {
        assert!(fonts.join(&font.web).is_file(), "font.{role}: {}", font.web);
        let licence = fonts.join(licence_of(&font.family));
        assert!(licence.is_file(), "font.{role}: {}", licence.display());
    }
}

/// The file a font comes with its licence in: named after the family,
/// without its spaces, as its other files are.
fn licence_of(family: &str) -> String {
    format!("{}-OFL.txt", family.replace(' ', ""))
}

#[test]
fn every_font_of_the_mobile_app_is_in_the_repository_with_its_licence() {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mobile/src/assets/fonts");
    for (role, font) in Tokens::load().font.iter() {
        assert!(!font.lynx.is_empty(), "font.{role} has no file for Lynx");
        for (purpose, file) in font.lynx.iter() {
            assert!(
                fonts.join(file).is_file(),
                "font.{role}.lynx.{purpose}: {file}"
            );
        }
        let licence = fonts.join(licence_of(&font.family));
        assert!(licence.is_file(), "font.{role}: {}", licence.display());
    }
}

/// The shells of the mobile app show the ground before a page has rendered,
/// and cannot read it from the tokens: each writes it, and is held to it
/// here.
#[test]
fn the_shells_of_the_mobile_app_show_the_ground_of_the_tokens() {
    let tokens = Tokens::load();
    let ground = |colors: &imkitchen_design::Entries<imkitchen_design::Color>| {
        colors.get("ground").expect("ground").to_string()
    };
    let (light, dark) = (ground(&tokens.color.light), ground(&tokens.color.dark));
    let mobile = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mobile");
    for (file, written) in [
        (
            "android/app/src/main/java/app/imkitchen/android/HostPages.kt",
            vec![format!("\"{light}\""), format!("\"{dark}\"")],
        ),
        (
            "android/app/src/main/res/values/ic_launcher_background.xml",
            vec![format!(">{light}<")],
        ),
        (
            "ios/SparklingGo/SparklingGo/SparklingSwiftVC.swift",
            vec![
                format!("\"%23{}\"", &light[1..]),
                format!("\"%23{}\"", &dark[1..]),
            ],
        ),
        ("scripts/icons.mjs", vec![format!("'{light}'")]),
    ] {
        let shell = std::fs::read_to_string(mobile.join(file)).unwrap();
        for color in written {
            assert!(shell.contains(&color), "{file} does not hold {color}");
        }
    }
}

/// The icons are drawn on the ground, the pot in the tomato and its knob in
/// the sun: they cannot read them from the tokens either.
#[test]
fn the_icons_are_drawn_in_the_colours_of_the_tokens() {
    let tokens = Tokens::load();
    let light = |name: &str| tokens.color.light.get(name).expect(name).to_string();
    let (ground, ink) = (light("ground"), light("ink"));
    let (tomato, sun) = (light("tomato"), light("sun"));
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    for (file, written) in [
        (
            "icon.svg",
            vec![
                format!("fill=\"{ground}\""),
                format!("fill=\"{tomato}\""),
                format!("fill=\"{sun}\""),
            ],
        ),
        (
            "render.sh",
            vec![format!("PAPER='{ground}'"), format!("INK='{ink}'")],
        ),
    ] {
        let icon = std::fs::read_to_string(icons.join(file)).unwrap();
        for color in written {
            assert!(icon.contains(&color), "{file} does not hold {color}");
        }
    }
}
