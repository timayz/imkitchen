//! Importing a recipe from a page of the web.
//!
//! The page is fetched ([`page`]) and the recipe is read out of it: the one
//! it describes to machines when it does ([`schema_org`]), the one it shows
//! to people otherwise ([`article`]). That becomes a recipe of the user
//! like one they wrote: the recipe says nothing of where it came from, and
//! the same page imported twice, by one user or by two, is two recipes.
//!
//! Each try is noted apart ([`note`]), whether it gave a recipe or not: what
//! admin tells the sites that are imported from, and those the api fails to
//! read, by.
//!
//! The picture the page gives its recipe is fetched too and comes with the
//! recipe ([`image`]). Two recipes imported from the same page show the
//! same picture, which is stored once (`crate::images`).
//!
//! So are the pictures the page gives its steps ([`step_images`]):
//! [`STEP_PICTURES_MAX`] of them at most, fetched together, and waited for
//! [`STEP_PICTURES_TIME`] at most. A step whose picture is not had by then
//! is imported without it.
//!
//! A step that says how long to wait has that as its timer: the time the
//! page gives the step when it does, the first one its text says otherwise
//! ([`spoken`]).
//!
//! What is read is held to the bounds a recipe written by hand is held to
//! (`recipes::RecipeBody`), cut short rather than refused.

mod article;
mod html;
mod ingredient;
mod page;
mod schema_org;
mod spoken;

use std::time::Duration;

use anyhow::Context as _;
use axum::http::StatusCode;
use futures_util::stream;
use futures_util::{FutureExt, StreamExt};
use imkitchen_aggregates::image::RecipeImage;
use imkitchen_aggregates::recipe::Instruction;
use imkitchen_aggregates::recipe_import::{Failed, Imported};
use reqwest::Url;
use tokio::sync::Semaphore;
use tokio::time::Instant;
use validator::ValidationError;

pub use self::page::{PageError, Pages, Web};
use super::model::Content;
use crate::error::{ApiError, ApiResult, INTERNAL, VALIDATION_FAILED};
use crate::images;
use crate::server::AppState;

/// The page was not read: nothing answers at its address, not in time, not
/// with a page, or the address is not one the api goes to.
pub const PAGE_UNREACHABLE: &str = "page_unreachable";
/// The page was read and holds no recipe the api can read.
pub const NO_RECIPE_ON_PAGE: &str = "no_recipe_on_page";

const TITLE_MAX: usize = 200;
const DESCRIPTION_MAX: usize = 2000;
const INGREDIENTS_MAX: usize = 100;
const INSTRUCTIONS_MAX: usize = 100;
const INSTRUCTION_MAX: usize = 4000;
const MINUTES_MAX: u32 = 10080;
const SERVINGS_MAX: u32 = 1000;
/// How many people a recipe that does not say is taken to feed.
const SERVINGS: u32 = 4;
/// How many pictures of steps an import fetches: those of the first steps
/// that have one.
const STEP_PICTURES_MAX: usize = 20;
/// How many of them are fetched at once.
const STEP_PICTURES_AT_ONCE: usize = 4;
/// How long the pictures of the steps are waited for, all together: what
/// did not answer by then is left out, and the import answers.
const STEP_PICTURES_TIME: Duration = Duration::from_secs(15);

/// What a reader found of a recipe on a page, as the page writes it.
#[derive(Debug, Default, PartialEq)]
struct Found {
    title: String,
    description: String,
    /// One line each, to be taken apart ([`ingredient::parse`]).
    ingredients: Vec<String>,
    /// The steps, in the order they are made.
    instructions: Vec<Step>,
    prep_minutes: Option<u32>,
    cook_minutes: Option<u32>,
    /// How long it all takes, for the pages that say nothing else.
    total_minutes: Option<u32>,
    servings: Option<u32>,
    /// Where the page says the picture of the recipe is, as it writes it.
    image: Option<String>,
}

/// One step of a recipe on a page, as the page writes it.
#[derive(Debug, Default, PartialEq)]
struct Step {
    text: String,
    /// The minutes to wait once it is done, when the page says so apart
    /// from the text.
    timer_minutes: Option<u32>,
    /// Where the page says the picture of the step is, as it writes it.
    image: Option<String>,
}

impl From<String> for Step {
    fn from(text: String) -> Self {
        Self {
            text,
            timer_minutes: None,
            image: None,
        }
    }
}

impl Step {
    /// The step as one of ours, with the timer the page gives it or, when
    /// it gives none, the first time its text says ("25 min", "1 h 30"). Its
    /// picture is not fetched yet: it has none.
    fn into_instruction(self) -> Instruction {
        let text = ingredient::clip(&self.text, INSTRUCTION_MAX);
        let timer_minutes = self
            .timer_minutes
            .or_else(|| spoken::first_minutes(&text))
            .filter(|minutes| *minutes > 0)
            .map(|minutes| minutes.min(MINUTES_MAX));
        Instruction {
            text,
            timer_minutes,
            image: None,
        }
    }
}

/// What a page holds: its recipe, and where its pictures are.
#[derive(Debug, PartialEq)]
pub struct Page {
    pub content: Content,
    pub image: Option<Url>,
    /// Where the picture of each step is, step by step of `content`: `None`
    /// for a step the page gives none, and for those past the pictures an
    /// import fetches ([`STEP_PICTURES_MAX`]).
    pub step_images: Vec<Option<Url>>,
}

impl Found {
    /// What was found, as a recipe of ours and the addresses of its
    /// pictures, which the page at `url` may write from where it is. `None`
    /// without a title: there is nothing to call it.
    fn into_page(mut self, url: &Url) -> Option<Page> {
        let address = |image: String| {
            let image = url.join(image.trim()).ok()?;
            Some(image).filter(|image| page_url(image.as_str()).is_some())
        };
        let image = self.image.take().and_then(address);
        let mut fetched = 0;
        let step_images = self
            .instructions
            .iter_mut()
            .take(INSTRUCTIONS_MAX)
            .map(|step| {
                let image = step.image.take().and_then(address)?;
                fetched += 1;
                (fetched <= STEP_PICTURES_MAX).then_some(image)
            })
            .collect();
        Some(Page {
            content: self.into_content()?,
            image,
            step_images,
        })
    }

    /// What was found, as a recipe of ours. `None` without a title: there
    /// is nothing to call it.
    fn into_content(self) -> Option<Content> {
        let title = ingredient::clip(&self.title, TITLE_MAX);
        if title.is_empty() {
            return None;
        }
        let prep_minutes = self.prep_minutes.unwrap_or(0).min(MINUTES_MAX);
        // A page that only says how long it all takes: what is not
        // preparing is cooking.
        let cook_minutes = self
            .cook_minutes
            .or_else(|| Some(self.total_minutes?.saturating_sub(prep_minutes)))
            .unwrap_or(0)
            .min(MINUTES_MAX);
        Some(Content {
            title,
            description: ingredient::clip(&self.description, DESCRIPTION_MAX),
            ingredients: self
                .ingredients
                .iter()
                .take(INGREDIENTS_MAX)
                .map(|line| ingredient::parse(line))
                .collect(),
            instructions: self
                .instructions
                .into_iter()
                .take(INSTRUCTIONS_MAX)
                .map(Step::into_instruction)
                .collect(),
            prep_minutes,
            cook_minutes,
            servings: self
                .servings
                .filter(|servings| (1..=SERVINGS_MAX).contains(servings))
                .unwrap_or(SERVINGS),
        })
    }
}

/// The first number `text` writes: "Pour 4 personnes" says 4.
fn first_number(text: &str) -> Option<u32> {
    let number = text.trim_start_matches(|c: char| !c.is_ascii_digit());
    let end = number
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(number.len());
    number[..end].parse().ok()
}

/// The recipe the page `html` at `url` holds, when it holds one that is
/// read within the budget: the one it describes to machines rather than the
/// one it shows, which is only guessed at.
fn read(html: &str, url: &Url) -> Option<Page> {
    let mut budget = html::Budget::new();
    let document = html::parse(html, &budget)?;
    schema_org::recipe(&document, &mut budget)
        .or_else(|| article::recipe(&document, &mut budget))?
        .into_page(url)
}

/// The address of a page of the web, if `url` is one.
fn page_url(url: &str) -> Option<Url> {
    Url::parse(url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

/// Checks a field that holds the address of a page (`#[validate(custom)]`).
pub fn valid_page_url(url: &str) -> Result<(), ValidationError> {
    page_url(url)
        .map(drop)
        .ok_or(ValidationError::new("invalid_url"))
}

/// A try at importing the page at `url` for `user_id`: `page_sent` when the
/// client sent the page in place of the api fetching it.
pub struct Try<'a> {
    pub user_id: &'a str,
    pub url: &'a str,
    pub page_sent: bool,
}

/// Notes how a try went: the recipe it gave, or why it gave none. Whatever
/// happens here, the import went as it went: a try that could not be noted
/// is logged and no more.
pub async fn note(state: &AppState, tried: Try<'_>, outcome: Result<&str, &ApiError>) {
    let (user_id, url) = (tried.user_id.to_owned(), tried.url.to_owned());
    let mut write = evento::create();
    match outcome {
        Ok(recipe_id) => write.event(&Imported {
            user_id,
            url,
            page_sent: tried.page_sent,
            recipe_id: recipe_id.to_owned(),
        }),
        Err(err) => write.event(&Failed {
            user_id,
            url,
            page_sent: tried.page_sent,
            reason: match err {
                ApiError::Refused(_, code) => code,
                ApiError::Invalid(_) => VALIDATION_FAILED,
                ApiError::Internal(_) => INTERNAL,
            }
            .to_owned(),
        }),
    };
    if let Err(err) = write.commit(&state.executor).await {
        tracing::warn!(%err, "an import was not noted");
    }
}

/// The most a page may weigh, fetched or sent, in bytes.
pub const PAGE_MAX: usize = 4 * 1024 * 1024;

/// How many pages this node reads at once: each is megabytes parsed into a
/// tree several times its weight, and seconds of a processor.
const READS_AT_ONCE: usize = 4;
static READS: Semaphore = Semaphore::const_new(READS_AT_ONCE);

/// The recipe of the page at `url`: read on `html` when the client sends
/// the page as its browser got it, which a site that only answers browsers
/// leaves no other way to, fetched otherwise.
pub async fn page(pages: &dyn Pages, url: &str, html: Option<String>) -> ApiResult<Page> {
    let refused = |code| ApiError::refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    let url = page_url(url).ok_or(refused(PAGE_UNREACHABLE))?;
    let html = match html {
        Some(html) => html,
        None => pages.fetch(&url).await.map_err(|err| match err {
            PageError::Unreachable(reason) => {
                tracing::info!(reason, "a page to import was not read");
                refused(PAGE_UNREACHABLE)
            }
            PageError::NotHtml => refused(NO_RECIPE_ON_PAGE),
        })?,
    };
    // A page may be megabytes: read off the threads that answer requests,
    // a few at a time. The slot goes with the work, which is not stopped
    // when its request is ended.
    let slot = READS.acquire().await.context("the reads are closed")?;
    let reading = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        read(&html, &url)
    });
    reading
        .await
        .context("reading a page to import failed")?
        .ok_or(refused(NO_RECIPE_ON_PAGE))
}

/// The picture at `url`, used once more for the recipe being imported.
/// `None` when it cannot be had (nothing answers, or not with a picture
/// that is taken): a recipe is imported without its picture rather than
/// not at all.
pub async fn image(state: &AppState, url: &Url) -> Option<RecipeImage> {
    let bytes = match state.pages.image(url).await {
        Ok(bytes) => bytes,
        Err(err) => {
            tracing::info!(%url, ?err, "the picture of a recipe to import was not fetched");
            return None;
        }
    };
    kept(state, url, bytes).await
}

/// The picture `bytes` are, fetched at `url`, used once more. `None` when
/// they are not a picture that is taken.
async fn kept(state: &AppState, url: &Url, bytes: bytes::Bytes) -> Option<RecipeImage> {
    match images::attach(&state.executor, &state.images, bytes).await {
        Ok(image) => Some(image),
        Err(err) => {
            tracing::info!(%url, ?err, "the picture of a recipe to import was not kept");
            None
        }
    }
}

/// The address the picture at `url` is likely whole at, when `url` names
/// one cut to a size the way WordPress does (`dombres-300x205.jpeg`): the
/// same without the size. A habit of such sites and not a rule, so the
/// address as written stays what is fetched when nothing is there.
fn whole(url: &Url) -> Option<Url> {
    let (name, extension) = url.path().rsplit_once('.')?;
    let (rest, size) = name.rsplit_once('-')?;
    let (width, height) = size.split_once('x')?;
    let number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if rest.ends_with('/') || !number(width) || !number(height) || extension.contains('/') {
        return None;
    }
    let mut whole = url.clone();
    whole.set_path(&format!("{rest}.{extension}"));
    Some(whole)
}

/// The pictures at `urls`, step by step, each used once more for the
/// recipe being imported: fetched a few at a time and waited for
/// [`STEP_PICTURES_TIME`] at most, all together. `None` for a step without
/// one, and for one whose picture was not had: the step is imported without
/// it.
///
/// A picture cut to a size is asked whole first ([`whole`]), and as the
/// page writes it when that gives nothing.
pub async fn step_images(state: &AppState, urls: &[Option<Url>]) -> Vec<Option<RecipeImage>> {
    let deadline = Instant::now() + STEP_PICTURES_TIME;
    let mut asked = Vec::new();
    for (place, url) in urls.iter().enumerate() {
        if let Some(url) = url {
            asked.push(step_image(state, deadline, place, url.clone()).boxed());
        }
    }
    let mut images = vec![None; urls.len()];
    let mut had = stream::iter(asked).buffer_unordered(STEP_PICTURES_AT_ONCE);
    while let Some((place, image)) = had.next().await {
        images[place] = image;
    }
    images
}

/// The picture at `url`, of the step at `place`, used once more: whole
/// when it is there, as the page writes it otherwise.
async fn step_image(
    state: &AppState,
    deadline: Instant,
    place: usize,
    url: Url,
) -> (usize, Option<RecipeImage>) {
    if let Some(whole) = whole(&url)
        && let Some(bytes) = fetched_by(state, deadline, &whole).await
        && let Some(image) = kept(state, &whole, bytes).await
    {
        return (place, Some(image));
    }
    let image = match fetched_by(state, deadline, &url).await {
        Some(bytes) => kept(state, &url, bytes).await,
        None => None,
    };
    (place, image)
}

/// What is at `url`, where a page says the picture of a step is, when it
/// answers by `deadline`. Only the fetch is held to the time: a use that
/// is written is one the recipe names or gives back.
async fn fetched_by(state: &AppState, deadline: Instant, url: &Url) -> Option<bytes::Bytes> {
    match tokio::time::timeout_at(deadline, state.pages.image(url)).await {
        Ok(Ok(bytes)) => Some(bytes),
        Ok(Err(err)) => {
            tracing::info!(%url, ?err, "the picture of a step to import was not fetched");
            None
        }
        Err(_) => {
            tracing::info!(%url, "the picture of a step to import was not fetched in time");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_of_a_picture_is_read_from_where_the_page_is() {
        let url = Url::parse("https://example.com/recipes/toast").unwrap();
        let found = |image: &str| Found {
            title: "Toast".to_owned(),
            image: Some(image.to_owned()),
            ..Found::default()
        };
        let image = |image: &str| {
            let page = found(image).into_page(&url).unwrap();
            page.image.map(String::from)
        };

        for (written, read) in [
            (
                "https://cdn.example.com/toast.jpg",
                "https://cdn.example.com/toast.jpg",
            ),
            (
                "//cdn.example.com/toast.jpg",
                "https://cdn.example.com/toast.jpg",
            ),
            ("/img/toast.jpg", "https://example.com/img/toast.jpg"),
            ("toast.jpg", "https://example.com/recipes/toast.jpg"),
        ] {
            assert_eq!(image(written).as_deref(), Some(read), "{written}");
        }
        // Not somewhere a picture is fetched from: the recipe has none.
        for written in [
            "data:image/png;base64,AAAA",
            "file:///etc/passwd",
            "ftp://x/y",
        ] {
            assert_eq!(image(written), None, "{written}");
        }
        // No recipe, no picture.
        assert_eq!(Found::default().into_page(&url), None);
    }

    #[test]
    fn the_pictures_of_the_steps_are_read_step_by_step_up_to_a_number() {
        let url = Url::parse("https://example.com/recipes/toast").unwrap();
        let step = |image: Option<&str>| Step {
            image: image.map(str::to_owned),
            ..Step::from("Toast.".to_owned())
        };
        let mut instructions = vec![step(Some("/a.jpg")), step(None), step(Some("data:x"))];
        instructions.extend((0..STEP_PICTURES_MAX).map(|_| step(Some("b.jpg"))));
        let page = Found {
            title: "Toast".to_owned(),
            instructions,
            ..Found::default()
        };
        let page = page.into_page(&url).unwrap();

        // The steps have no picture until theirs is fetched.
        assert_eq!(page.content.instructions.len(), STEP_PICTURES_MAX + 3);
        assert!(
            page.content
                .instructions
                .iter()
                .all(|step| step.image.is_none())
        );
        let images: Vec<Option<&str>> = page
            .step_images
            .iter()
            .map(|url| url.as_ref().map(Url::as_str))
            .collect();
        assert_eq!(images.len(), STEP_PICTURES_MAX + 3);
        assert_eq!(
            images[..4],
            [
                Some("https://example.com/a.jpg"),
                None,
                // Not somewhere a picture is fetched from.
                None,
                Some("https://example.com/recipes/b.jpg"),
            ]
        );
        // Past as many as an import fetches, the steps go without.
        let fetched = images.iter().flatten().count();
        assert_eq!(fetched, STEP_PICTURES_MAX);
        assert_eq!(images.last(), Some(&None));
    }

    #[test]
    fn a_picture_cut_to_a_size_is_likely_whole_without_the_size() {
        let whole = |url: &str| whole(&Url::parse(url).unwrap()).map(String::from);
        assert_eq!(
            whole("https://example.com/wp-content/uploads/2020/10/A-B-300x205.jpeg?v=2").as_deref(),
            Some("https://example.com/wp-content/uploads/2020/10/A-B.jpeg?v=2")
        );
        for as_written in [
            "https://example.com/img/toast.jpg",
            "https://example.com/img/toast-large.jpg",
            "https://example.com/img/toast-300x.jpg",
            "https://example.com/img/-300x205.jpg",
            "https://example.com/img-300x205/toast",
            "https://example.com/v1.2/img-3x2/toast",
        ] {
            assert_eq!(whole(as_written), None, "{as_written}");
        }
    }
}
