//! Reads the recipe a page shows to people, when it describes none to
//! machines: a blog, most often, that writes its recipes as an article.
//!
//! This is a guess, made from how such pages are laid out: the ingredients
//! are the lines under a heading that says so ("Ingrédients"), the steps
//! those under one that does ("Préparation", "Instructions"), and a page
//! without both holds no recipe. What the guess takes for a line of the
//! recipe may not be one; its owner rewrites it.
//!
//! A picture that stands before the text of a step is taken for that
//! step's ([`steps`]): a guess from the layout too, which may give a
//! picture to the wrong step.

use scraper::{ElementRef, Html, Node, Selector};

use super::html::{self, BREAKS, Budget, NodeRef, following, split};
use super::{Found, Step, first_number, spoken};

/// What the heading of the ingredients starts with, in lowercase.
const INGREDIENTS: &[&str] = &["ingrédient", "ingredient"];
/// What the heading of the steps starts with, in lowercase.
const STEPS: &[&str] = &[
    "préparation",
    "preparation",
    "réalisation",
    "étapes",
    "etapes",
    "instructions",
    "directions",
    "method",
    "steps",
    "how to make",
];
/// What a line that says how many people the recipe feeds starts with, in
/// lowercase.
const SERVES: &[&str] = &["pour ", "serves ", "servings", "for ", "makes ", "yield"];
/// How long such a line may be: "Pour 6-7 parts de haricots rouges à
/// l'antillaise".
const SERVES_MAX: usize = 60;
/// The elements whose text is not the page's: what it runs, and what is
/// there to click.
const SKIPPED: &[&str] = &[
    "script", "style", "noscript", "template", "nav", "form", "button", "select", "aside",
    "figure", "iframe", "svg",
];
/// The elements that hold others rather than text: a link right under one
/// is there to go somewhere, not to be read.
const CONTAINERS: &[&str] = &[
    "div", "section", "article", "main", "body", "header", "footer",
];
/// How many headings that say the right thing are tried for the lines under
/// them.
const HEADINGS_TRIED: usize = 10;
/// How many elements a heading may be wrapped in, alone, above what it
/// heads.
const WRAPPERS: usize = 3;
/// How many elements are tried for a time, and how long their text may be.
const TIMES_TRIED: usize = 50;
const TIME_MAX: usize = 40;
/// What stands around the address of a picture in the text of the steps,
/// where the page shows it: two characters no page writes, that are no
/// blanks.
const PICTURE: char = '\u{e000}';
const PICTURE_END: char = '\u{e001}';
/// Where a page that shows its pictures late says they are, before `src`,
/// which then holds a placeholder.
const PICTURE_ADDRESSES: &[&str] = &["data-src", "data-lazy-src", "data-original", "src"];

/// The recipe `document` shows, when it shows its ingredients and its
/// steps. `None` too once the budget is spent.
pub fn recipe(document: &Html, budget: &mut Budget) -> Option<Found> {
    let mut ingredients = section(document, INGREDIENTS, false, budget)?;
    let instructions = steps(section(document, STEPS, true, budget)?);
    if ingredients.is_empty() || instructions.is_empty() {
        return None;
    }
    let feeds = ingredients.iter().find_map(|line| servings(line));
    // What says how many it feeds, and what names a part of the recipe
    // ("Pour la sauce :"), is not an ingredient.
    ingredients.retain(|line| servings(line).is_none() && !line.ends_with(':'));

    Some(Found {
        title: title(document, budget)?,
        description: meta(document, &["description", "og:description"]).unwrap_or_default(),
        ingredients,
        instructions,
        prep_minutes: time(document, r#"[class*="prep"]"#, budget)?,
        cook_minutes: time(document, r#"[class*="cuisson"], [class*="cook"]"#, budget)?,
        total_minutes: None,
        servings: feeds,
        // The picture the page hands the sites that link to it.
        image: meta(document, &["og:image", "twitter:image"]),
    })
}

fn select(selector: &str) -> Selector {
    Selector::parse(selector).expect("a valid selector")
}

/// What the page is called: its first heading, or what it tells the sites
/// that link to it.
fn title(document: &Html, budget: &mut Budget) -> Option<String> {
    let heading = match document.select(&select("h1")).next() {
        Some(heading) => split(&html::text(heading, budget)?).join(" "),
        None => String::new(),
    };
    Some(match heading.is_empty() {
        true => meta(document, &["og:title"]).unwrap_or_default(),
        false => heading,
    })
}

/// What the page says of itself under the first of `names` it has.
fn meta(document: &Html, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        let named = select(&format!(r#"meta[name="{name}"], meta[property="{name}"]"#));
        let said = document.select(&named).next()?.value().attr("content")?;
        Some(split(said).join(" ")).filter(|said| !said.is_empty())
    })
}

/// The steps the lines of their section are, each with the picture the
/// page shows before its text: on the line itself, or on those before it
/// that say nothing else, the last of them. A picture within a text, or
/// after the last one, is nobody's.
fn steps(lines: Vec<String>) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut shown = None;
    for line in lines {
        let (text, before) = apart(&line);
        shown = before.or(shown);
        if !text.is_empty() {
            steps.push(Step {
                image: shown.take(),
                ..Step::from(text)
            });
        }
    }
    steps
}

/// What `line` says, without the pictures it shows, and the last picture
/// it shows before saying anything.
fn apart(line: &str) -> (String, Option<String>) {
    let mut text = String::new();
    let mut shown = None;
    let mut rest = line;
    while let Some((before, after)) = rest.split_once(PICTURE) {
        text.push_str(before);
        let (address, after) = after.split_once(PICTURE_END).unwrap_or((after, ""));
        if text.trim().is_empty() {
            shown = Some(address.to_owned());
        }
        rest = after;
    }
    text.push_str(rest);
    (text.split_whitespace().collect::<Vec<_>>().join(" "), shown)
}

/// Where the picture `image` shows is, when it is one of the page's text:
/// not what stands for a character, nor one written into the page itself.
fn picture(image: &scraper::node::Element) -> Option<&str> {
    if image.classes().any(|class| class.contains("emoji")) {
        return None;
    }
    let address = PICTURE_ADDRESSES
        .iter()
        .filter_map(|name| image.attr(name))
        .map(str::trim)
        .find(|address| !address.is_empty() && !address.starts_with("data:"))?;
    let plain = |c: char| !c.is_whitespace() && c != PICTURE && c != PICTURE_END;
    Some(address).filter(|address| address.chars().all(plain))
}

/// The lines under the first heading that starts with one of `words`, or
/// that heads an element named after one ([`named`]), and has some. None:
/// no such heading. With `pictures`, the lines hold the pictures the page
/// shows among them ([`PICTURE`]).
fn section(
    document: &Html,
    words: &[&str],
    pictures: bool,
    budget: &mut Budget,
) -> Option<Vec<String>> {
    let mut tried = 0;
    for heading in document.select(&select("h1, h2, h3, h4, h5, h6")) {
        let says = html::text(heading, budget)?.trim_start().to_lowercase();
        let heads = words.iter().any(|word| says.starts_with(word)) || named(heading, words);
        if !heads || aside(heading, budget)? {
            continue;
        }
        let lines = below(heading, pictures, budget)?;
        tried += 1;
        if !lines.is_empty() || tried == HEADINGS_TRIED {
            return Some(lines);
        }
    }
    Some(Vec::new())
}

/// Whether the element `heading` stands in is named after one of `words`,
/// as one of its classes: `<div class="preparation">` holds the steps
/// whatever its heading says ("Cuisson des haricots"). A class that goes on
/// ("preparation-time") names something else.
fn named(heading: ElementRef, words: &[&str]) -> bool {
    let Some(parent) = heading.parent().and_then(ElementRef::wrap) else {
        return false;
    };
    parent.value().classes().any(|class| {
        let class = class.to_lowercase();
        words.iter().any(|word| {
            class
                .strip_prefix(word)
                .is_some_and(|rest| rest.chars().all(char::is_alphabetic))
        })
    })
}

/// Whether `element` is within what is not the page's text ([`SKIPPED`]):
/// a menu, say.
fn aside(element: ElementRef, budget: &mut Budget) -> Option<bool> {
    for ancestor in element.ancestors() {
        budget.walk()?;
        if matches!(ancestor.value(), Node::Element(above) if SKIPPED.contains(&above.name())) {
            return Some(true);
        }
    }
    Some(false)
}

/// The lines `heading` heads: what follows it where it stands or, when
/// nothing does, what follows the elements it is wrapped in.
fn below(heading: ElementRef, pictures: bool, budget: &mut Budget) -> Option<Vec<String>> {
    let level = level(heading.value().name()).unwrap_or(6);
    let mut start = *heading;
    for _ in 0..WRAPPERS {
        let Some(scope) = start.parent() else {
            break;
        };
        let lines = split(&after(start, scope, level, pictures, budget)?);
        // Pictures alone are no lines.
        if lines.iter().any(|line| !apart(line).0.is_empty()) {
            return Some(lines);
        }
        start = scope;
    }
    Some(Vec::new())
}

/// The level of the heading called `name`: 1 for `h1`.
fn level(name: &str) -> Option<u32> {
    match name.as_bytes() {
        [b'h', digit @ b'1'..=b'6'] => Some(u32::from(digit - b'0')),
        _ => None,
    }
}

/// The text that follows `start` within `scope`, gone to the line where the
/// page does, up to the next heading of `level` or above. A heading below
/// it names a part of the section, and is left out. With `pictures`, each
/// picture is written where it stands, as its address between [`PICTURE`]
/// and [`PICTURE_END`].
fn after(
    start: NodeRef,
    scope: NodeRef,
    level: u32,
    pictures: bool,
    budget: &mut Budget,
) -> Option<String> {
    let mut text = String::new();
    let mut next = following(start, false, scope);
    while let Some(node) = next {
        budget.walk()?;
        let mut inside = true;
        match node.value() {
            Node::Text(part) => {
                budget.take(part.len())?;
                text.extend(part.chars().filter(|c| ![PICTURE, PICTURE_END].contains(c)));
            }
            Node::Element(element) => {
                let name = element.name();
                if let Some(address) = picture(element).filter(|_| pictures && name == "img") {
                    budget.take(address.len())?;
                    text.push(PICTURE);
                    text.push_str(address);
                    text.push(PICTURE_END);
                }
                match self::level(name) {
                    Some(other) if other <= level => break,
                    Some(_) => inside = false,
                    None => inside = !SKIPPED.contains(&name) && !goes_elsewhere(node),
                }
                if !inside || BREAKS.contains(&name) {
                    text.push('\n');
                }
            }
            _ => {}
        }
        next = following(node, inside, scope);
    }
    Some(text)
}

/// Whether `node` is a link that stands on its own among elements ("See
/// the conversion table"), rather than within a text.
fn goes_elsewhere(node: NodeRef) -> bool {
    let named = |node: NodeRef, names: &[&str]| matches!(node.value(), Node::Element(element) if names.contains(&element.name()));
    let says = |node: Option<NodeRef>| {
        node.is_some_and(|node| matches!(node.value(), Node::Text(text) if !text.trim().is_empty()))
    };
    named(node, &["a"])
        && node
            .parent()
            .is_some_and(|parent| named(parent, CONTAINERS))
        && !says(node.prev_sibling())
        && !says(node.next_sibling())
}

/// How many people `line` says the recipe feeds, when that is what it
/// says: "Pour 4 personnes :".
fn servings(line: &str) -> Option<u32> {
    let says = line.to_lowercase();
    (line.chars().count() <= SERVES_MAX && SERVES.iter().any(|word| says.starts_with(word)))
        .then(|| first_number(line))
        .flatten()
}

/// The minutes the first element `selector` finds that says a time, and
/// nothing else, says. None: no such element.
fn time(document: &Html, selector: &str, budget: &mut Budget) -> Option<Option<u32>> {
    for element in document.select(&select(selector)).take(TIMES_TRIED) {
        let mut text = String::new();
        for node in element.descendants() {
            budget.walk()?;
            if let Node::Text(part) = node.value() {
                text.push_str(part.trim());
                text.push(' ');
            }
            if text.len() > TIME_MAX {
                break;
            }
        }
        if let Some(minutes) = spoken::minutes(&text).filter(|_| text.len() <= TIME_MAX) {
            return Some(Some(minutes));
        }
    }
    Some(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(html: &str) -> Option<Found> {
        let mut budget = Budget::new();
        let document = html::parse(html, &budget)?;
        super::recipe(&document, &mut budget)
    }

    #[test]
    fn a_recipe_is_read_from_an_article_that_shows_one() {
        let html = r#"
            <html><head>
              <title>Banana bread | A blog</title>
              <meta name="description" content="Moist &amp; easy.">
              <meta property="og:image" content="/img/banana-bread.jpg">
            </head><body>
            <nav><h2>Ingredients of the month</h2><a href="/">Home</a></nav>
            <article>
              <h1>Banana <em>bread</em></h1>
              <p>My grandmother made it every Sunday.</p>
              <span class="prep-time">Prep: 15 min</span>
              <span class="recipe-prep-time">15 min</span>
              <span class="cook-time"><b>1</b> h 05</span>
              <h2>Ingredients</h2>
              <p>Serves 8</p>
              <ul>
                <li>3 ripe bananas</li>
                <li>250 g <a href="/flour">flour</a></li>
              </ul>
              <h3>For the icing</h3>
              <ul><li>100 g icing sugar</li></ul>
              <a href="/convert">Conversion table</a>
              <figure><img src="a.jpg"><figcaption>The batter</figcaption></figure>
              <h2>Instructions:</h2>
              <ol>
                <li>Mash the bananas &amp; mix.</li>
                <li>Bake.<br>Let it cool.</li>
              </ol>
              <script>track("Instructions")</script>
              <h2>Notes</h2>
              <p>Keeps three days.</p>
            </article>
            </body></html>"#;
        assert_eq!(
            recipe(html),
            Some(Found {
                title: "Banana bread".to_owned(),
                description: "Moist & easy.".to_owned(),
                ingredients: vec![
                    "3 ripe bananas".to_owned(),
                    "250 g flour".to_owned(),
                    "100 g icing sugar".to_owned(),
                ],
                instructions: vec![
                    Step::from("Mash the bananas & mix.".to_owned()),
                    Step::from("Bake.".to_owned()),
                    Step::from("Let it cool.".to_owned()),
                ],
                prep_minutes: Some(15),
                cook_minutes: Some(65),
                total_minutes: None,
                servings: Some(8),
                image: Some("/img/banana-bread.jpg".to_owned()),
            })
        );
    }

    #[test]
    fn a_heading_wrapped_alone_heads_what_follows_its_wrapper() {
        let html = r#"
            <meta property="og:title" content="Toast">
            <div class="title"><div><h3>Ingrédients pour 2 personnes</h3></div></div>
            <div><p>Pour la base :</p><p>2 tranches de pain</p></div>
            <div class="title"><h3>Préparation</h3></div>
            <div><p>Griller le pain.</p></div>"#;
        let found = recipe(html).unwrap();
        assert_eq!(found.title, "Toast");
        assert_eq!(found.ingredients, ["2 tranches de pain"]);
        assert_eq!(
            found.instructions,
            [Step::from("Griller le pain.".to_owned())]
        );
        assert_eq!((found.prep_minutes, found.servings), (None, None));
    }

    #[test]
    fn a_heading_heads_the_section_its_element_is_named_after() {
        let html = r#"
            <article class="recette">
              <h1>Cuisson des haricots rouges</h1>
              <div class="ingredients">
                <h2>Ingrédients <div class="close">Fermer</div></h2>
                <div class="contenu"><p class="intro">Pour 6-7 parts de haricots rouges à l'antillaise</p><p>500g de haricots rouges<br>12g de sel</p></div>
                <a class="lien-aide-conversion" href="/aide">Voir l’aide à la conversion</a>
              </div>
              <div class="preparation-time"><h2>Temps</h2><p>1h10</p></div>
              <div class="preparation">
                <h2>Cuisson des haricots rouges à l'antillaise</h2>
                <div class="etape"><p>Mettez à tremper les haricots.</p></div>
                <div class="etape">
                  <div class="col image"><img src="a.jpg" alt="haricots"></div>
                  <div class="col texte"><p>Laissez cuire 45 minutes.</p></div>
                </div>
                <div class="texte-fin"><h2>Les conseils de Tatie Maryse</h2><p>Trempez 12 heures.</p></div>
              </div>
            </article>"#;
        let found = recipe(html).unwrap();
        assert_eq!(found.ingredients, ["500g de haricots rouges", "12g de sel"]);
        assert_eq!(found.servings, Some(6));
        assert_eq!(
            found.instructions,
            [
                Step::from("Mettez à tremper les haricots.".to_owned()),
                // The picture that stands before its text.
                Step {
                    image: Some("a.jpg".to_owned()),
                    ..Step::from("Laissez cuire 45 minutes.".to_owned())
                },
            ]
        );
    }

    #[test]
    fn a_step_has_the_picture_that_stands_before_its_text() {
        let html = r#"
            <h1>Toast</h1>
            <h2>Ingredients</h2>
            <p><img src="bread.jpg"> 2 slices of bread</p>
            <h2>Method</h2>
            <div class="step"><img src="/img/slice-300x200.jpg"><p>Slice the bread.<br>Not too thin.</p></div>
            <p>Butter it <img class="emoji" src="smile.svg"> well.</p>
            <p><img src="data:image/gif;base64,R0lGOD" data-src="toast.jpg">Toast it <img src="within.jpg"> twice.</p>
            <img src="first.jpg"><img src="second.jpg">
            <figure><img src="figure.jpg"><figcaption>The toaster</figcaption></figure>
            <p>Eat <b>it</b>.</p>
            <img src="after.jpg">
            <h2>Notes</h2>
            <p><img src="notes.jpg">Keeps a day.</p>"#;
        let found = recipe(html).unwrap();
        // The pictures among the ingredients are nobody's.
        assert_eq!(found.ingredients, ["2 slices of bread"]);
        let step = |text: &str, image: Option<&str>| Step {
            image: image.map(str::to_owned),
            ..Step::from(text.to_owned())
        };
        assert_eq!(
            found.instructions,
            [
                // The first line that follows it has it, as the page
                // writes it.
                step("Slice the bread.", Some("/img/slice-300x200.jpg")),
                step("Not too thin.", None),
                // What stands for a character is no picture.
                step("Butter it well.", None),
                // Where the page says the picture is once it is shown, and
                // not the one within the text.
                step("Toast it twice.", Some("toast.jpg")),
                // The last one before the text, a figure left out.
                step("Eat it.", Some("second.jpg")),
            ]
        );
    }

    #[test]
    fn a_page_that_does_not_show_both_holds_no_recipe() {
        for html in [
            "<h1>Pancakes</h1><p>Mix everything.</p>",
            "<h1>Pancakes</h1><h2>Ingredients</h2><ul><li>Flour</li></ul>",
            "<h1>Pancakes</h1><h2>Method</h2><p>Mix everything.</p>",
            // Headings that head nothing.
            "<h1>Pancakes</h1><h2>Ingredients</h2><h2>Method</h2>",
        ] {
            assert_eq!(recipe(html), None, "{html}");
        }
    }
}
