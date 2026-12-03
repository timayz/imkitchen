//! The tutorial: the five steps a new user is walked through, done with
//! what they really do in the application. A recipe written or imported, a
//! dish composed, the settings changed, the list filled and an item of the
//! groceries checked each do their step, wherever they are done from.
//!
//! It is the api's ([`crate::tutorial`] follows it), so it is the same on
//! every device: who leaves finds it where they left it, here or elsewhere.
//! It is shown at `/tutorial`, every step with where it is done
//! ([`steps`]), and above every other page while a step is ahead, the one
//! the user is at ([`banner`]). It is skipped from its page
//! (`/tutorial/skip`), and skipped or started over from the settings
//! ([`super::settings`]).
//!
//! The api notes a step a moment after the command that does it: a page
//! that hands such a command waits for the api to have noted it
//! ([`noted`]), so the page the browser is sent to leads to the next one.
//! Only while the step is ahead of the user ([`ahead`]): once it is done,
//! or the tutorial skipped, nothing is waited for.

use std::time::Duration;

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use tokio::time::{Instant, sleep, timeout_at};
use topcoat::{
    Result,
    context::{Cx, context},
    l10n::Translation,
    metadata::Metadata,
    router::{error::see_other, href, page},
    view::{View, class, component, view},
};

use super::{
    Failure, account, asking, backdrop, dishes, failed, groceries, kitchen, recipes, settings,
    tutorial_of,
};
use crate::api::CommandError;
use crate::app::{api, db, events, language, t};
use crate::events::Events;
use crate::tutorial::{Tutorial, word};

/// How long a page waits for the api to note a step, before it sends the
/// browser on anyway: the api notes it within a second or so.
const NOTED_WITHIN: Duration = Duration::from_secs(2);

/// How long it waits before it first asks whether the step is noted, and
/// at most between two times it asks: each wait is twice the one before.
const NOTED_FIRST: Duration = Duration::from_millis(100);
const NOTED_APART: Duration = Duration::from_millis(400);

/// What a step asks of the user, and where it is done.
struct Guide {
    title: Translation<'static>,
    text: Translation<'static>,
    /// The pages it is done on, each with what it is done by there: the
    /// first is where the tutorial leads.
    ways: Vec<(String, Translation<'static>)>,
}

fn guide(cx: &Cx, step: Step) -> Guide {
    match step {
        Step::Recipe => Guide {
            title: t!(tutorial_recipe),
            text: t!(tutorial_recipe_text),
            ways: vec![
                (
                    href!(recipes::new::blank).resolve(cx).to_string(),
                    t!(tutorial_recipe_write),
                ),
                (
                    href!(recipes::import::ask).resolve(cx).to_string(),
                    t!(tutorial_recipe_import),
                ),
            ],
        },
        Step::Plat => Guide {
            title: t!(tutorial_plat),
            text: t!(tutorial_plat_text),
            ways: vec![(
                href!(dishes::new::blank).resolve(cx).to_string(),
                t!(tutorial_plat_compose),
            )],
        },
        Step::Settings => Guide {
            title: t!(tutorial_settings),
            text: t!(tutorial_settings_text),
            ways: vec![(
                href!(settings::show).resolve(cx).to_string(),
                t!(tutorial_settings_open),
            )],
        },
        Step::List => Guide {
            title: t!(tutorial_list),
            text: t!(tutorial_list_text),
            ways: vec![
                (
                    href!(kitchen::show).resolve(cx).to_string(),
                    t!(tutorial_list_generate),
                ),
                (
                    href!(kitchen::_pick::add).resolve(cx).to_string(),
                    t!(tutorial_list_pick),
                ),
            ],
        },
        Step::Groceries => Guide {
            title: t!(tutorial_groceries),
            text: t!(tutorial_groceries_text),
            ways: vec![(
                href!(groceries::show).resolve(cx).to_string(),
                t!(tutorial_groceries_open),
            )],
        },
    }
}

/// Where `step` is among the steps, from 1.
pub(crate) fn number(step: Step) -> usize {
    Step::ALL
        .iter()
        .position(|of| *of == step)
        .unwrap_or_default()
        + 1
}

/// The tutorial of who reads the page, as it was read before the page.
pub(crate) fn progress(cx: &Cx) -> &Tutorial {
    tutorial_of(cx)
}

/// Whether `step` is ahead of who reads the page: a command that does it
/// is one the api notes it for. Not once they did it, or skipped the
/// tutorial: the api notes nothing then.
pub(crate) fn ahead(cx: &Cx, step: Step) -> bool {
    let tutorial = progress(cx);
    !tutorial.skipped && !tutorial.did(step)
}

/// Waits until the api noted `step`, which a command of who reads the page
/// just did, so that the page the browser is sent to shows the tutorial
/// past it: the api notes it a moment after the command. Nothing is waited
/// for unless the step was ahead of them ([`ahead`]), and the api is asked
/// a few times at most, further and further apart. Nor for long: past
/// [`NOTED_WITHIN`], or while app does not reach the api's events, the
/// page shows the step a moment later.
///
/// The command must be one the api wrote something for: one that left
/// things as they stood does no step.
pub(crate) async fn noted(cx: &Cx, step: Step) {
    if !ahead(cx, step) {
        return;
    }
    let (db, user_id) = (db(cx), account(cx).id.as_str());
    let deadline = Instant::now() + NOTED_WITHIN;
    let mut wait = NOTED_FIRST;
    while Instant::now() + wait < deadline && context::<Events>(cx).connected() {
        sleep(wait).await;
        wait = (wait * 2).min(NOTED_APART);
        let asked = timeout_at(deadline, crate::tutorial::of(events(cx), db, user_id)).await;
        match asked {
            Ok(Ok(tutorial)) if !tutorial.skipped && !tutorial.did(step) => {}
            // Noted; or a tutorial that cannot be read, which is the next
            // page's to say.
            _ => return,
        }
    }
}

/// Skips the tutorial of who reads the page, on every device: the page the
/// browser is sent to shows it skipped. The steps they did stay done.
pub(crate) async fn skipped(cx: &Cx) -> Result<(), CommandError> {
    asked(cx, "skip").await
}

/// Starts the tutorial of who reads the page over, on every device: no
/// step is done, and it is not skipped.
pub(crate) async fn restarted(cx: &Cx) -> Result<(), CommandError> {
    asked(cx, "restart").await
}

/// Hands the api `command` of the tutorial.
async fn asked(cx: &Cx, command: &str) -> Result<(), CommandError> {
    let language = language(cx);
    api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["tutorial", command],
            None::<&()>,
        )
        .await
}

/// `/tutorial`: every step of the tutorial of who reads the page. One who
/// skipped it has nothing to read here, and is sent to the kitchen.
#[page(with(Metadata::new().title(t!(tutorial_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    if progress(cx).skipped {
        return Err(see_other(href!(kitchen::show).resolve(cx)).into());
    }

    Ok(view! { whole(failure: None) })
}

/// Skips the tutorial from its page, or closes it once every step is done,
/// and sends the browser to the kitchen; or says why it was not.
#[page(POST "./skip", with(Metadata::new().title(t!(tutorial_meta_title))))]
pub(crate) async fn skip(cx: &Cx) -> Result<impl View> {
    let failure = match skipped(cx).await {
        Ok(()) => return Err(see_other(href!(kitchen::show).resolve(cx)).into()),
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! { whole(failure: Some(failure)) })
}

/// The page of the tutorial, and what `failure` says of skipping it, when
/// that was just refused.
#[component]
async fn whole(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    Ok(view! {
        <main class="page">
            backdrop(colour: "blob-lilac")
            <h1 class="h1">(t!(tutorial_heading))</h1>
            steps(failure: failure)
        </main>
    })
}

/// A step of the tutorial, as its page shows it.
struct Row {
    word: &'static str,
    number: usize,
    done: bool,
    /// The step the user is at.
    current: bool,
    guide: Guide,
}

/// The tutorial of who reads the page, on its page: every step, those they
/// did and the one they are at, with where each is done; and what
/// `failure` says of skipping it, when that was just refused. Once every
/// step is done it says so, until it is closed. Nothing once it is skipped.
#[component]
pub(crate) async fn steps(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let tutorial = progress(cx);
    let shown = !tutorial.skipped;
    let completed = tutorial.completed();
    let current = tutorial.current();
    let rows: Vec<Row> = Step::ALL
        .into_iter()
        .map(|step| Row {
            word: word(step),
            number: number(step),
            done: tutorial.did(step),
            current: current == Some(step),
            guide: guide(cx, step),
        })
        .collect();
    let total = rows.len();
    let did = rows.iter().filter(|row| row.done).count();
    let (title, text, leave) = if completed {
        (
            t!(tutorial_done_title),
            t!(tutorial_done_text),
            t!(tutorial_close),
        )
    } else {
        (t!(tutorial_title), t!(tutorial_text), t!(tutorial_skip))
    };

    Ok(view! {
        if shown {
            <section
                class="mt-6"
                aria-labelledby="tutorial-title"
                data-tutorial=(current.map_or("none", word))
            >
                <h2 id="tutorial-title" class="h2 text-2xl">(title)</h2>
                <p class="mt-1 max-w-2xl text-ink-muted">(text)</p>
                <p class="mt-5 text-sm text-ink-muted tabular-nums" data-tutorial-done=(did)>
                    (t!(tutorial_progress, done: did, total: total))
                </p>
                <progress class="meter mt-1" max=(total) value=(did) aria-hidden="true"></progress>
                <div class="mt-4 empty:hidden">failed(failure: failure)</div>
                // A step done is set into the page, in a line; the others
                // are cards, the one the user is at with its number in the
                // tomato and its way as the main button.
                <ol class="mt-5 grid gap-3">
                    for row in rows {
                        <li
                            class=(class!(
                                "rounded-md p-4",
                                "flex items-center gap-3 bg-sunken" if row.done,
                                "bg-surface shadow-md" if !row.done,
                            ))
                            data-tutorial-step=(row.word)
                            data-completed=(row.done.to_string())
                            aria-current=(row.current.then_some("step"))
                        >
                            <div class=(class!("flex min-w-0 items-center gap-3", "flex-1" if row.done))>
                                <span
                                    class=(class!(
                                        "flex size-9 shrink-0 items-center justify-center rounded-full font-serif text-lg font-normal tabular-nums",
                                        "bg-surface text-ink-muted" if row.done,
                                        "bg-tomato text-on-tomato" if row.current,
                                        "bg-tomato-soft text-tomato-strong" if !row.done && !row.current,
                                    ))
                                    aria-hidden="true"
                                >
                                    (row.number)
                                </span>
                                <h3
                                    class=(class!(
                                        "min-w-0",
                                        "text-ink-muted" if row.done,
                                        "font-serif text-xl font-normal" if !row.done,
                                    ))
                                >
                                    (row.guide.title)
                                </h3>
                            </div>
                            if row.done {
                                <span class="chip chip-done shrink-0">(t!(tutorial_step_done))</span>
                            } else {
                                <p class="mt-2 text-sm">(row.guide.text)</p>
                                <p class="mt-3 flex flex-wrap gap-3">
                                    for (at, (address, label)) in row.guide.ways.into_iter().enumerate() {
                                        <a
                                            class=(match (row.current, at) {
                                                (true, 0) => "btn btn-sm min-h-11 px-5",
                                                _ => "btn btn-quiet btn-sm min-h-11 px-5",
                                            })
                                            href=(address)
                                        >
                                            (label)
                                        </a>
                                    }
                                </p>
                            }
                        </li>
                    }
                </ol>
                <form class="mt-8" method="post" action=(href!(skip))>
                    <button class="link text-sm" type="submit">
                        (leave)
                    </button>
                </form>
            </section>
        }
    })
}

/// The step of the tutorial who reads the page is at, above every page but
/// its own: what it asks, where it is done, and the way to every step.
/// Nothing once the tutorial is skipped or every step done.
#[component]
pub(crate) async fn banner(cx: &Cx) -> Result<impl View> {
    let current = progress(cx)
        .current()
        .map(|step| (word(step), number(step), guide(cx, step)));
    let total = Step::ALL.len();
    let all = href!(show).resolve(cx).to_string();

    Ok(view! {
        if let Some((at, position, asked)) = current {
            <aside
                class="border-b border-line bg-surface"
                aria-label=(t!(tutorial_title))
                data-tutorial-banner=(at)
            >
                // The links beside what the step asks where there is room,
                // under it where there is not.
                <div class="mx-auto flex max-w-6xl flex-wrap items-center gap-x-6 gap-y-1 px-5 py-3 text-sm sm:px-10">
                    <p class="grow basis-64">
                        <span class="font-semibold">(t!(tutorial_step_of, number: position, total: total))</span>
                        " · "
                        (asked.title)
                    </p>
                    <p class="flex flex-wrap gap-x-4 gap-y-1">
                        for (address, label) in asked.ways {
                            <a class="link" href=(address)>(label)</a>
                        }
                        <a class="text-ink-muted hover:text-ink hover:underline" href=(all)>
                            (t!(tutorial_all_steps))
                        </a>
                    </p>
                </div>
            </aside>
        }
    })
}
