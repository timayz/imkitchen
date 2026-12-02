//! `/recipes/{recipe_id}/cook`: the recipe being cooked, in a kitchen: one
//! step at a time, large enough to be read from across the counter, with
//! how much it takes of what it names under it and every ingredient at
//! hand. Nothing else is on the page: the screens of the application are a
//! tap away once the cooking is stopped (`signed_in` leaves them out).
//!
//! The page holds the whole recipe, and reads as one without a script:
//! every step, in order. Its script (`cook.js`) shows one step at a time,
//! keeps the screen awake where the browser has the Screen Wake Lock, and
//! runs the timers of the steps that have one: started by who cooks,
//! counting down on the page, with a sound and a notification when the
//! browser grants them.
//!
//! The step being read and the timers that were started are kept in the
//! browser (local storage, under the id of the recipe): they survive
//! reloading the page and closing the tab, and are gone once the cooking
//! is finished or stopped. Nothing of them is sent to the api, nor found
//! on another device.
//!
//! `servings` in the address says how many it is cooked for, when that is
//! not as many as the recipe is written for (a meal of the list): the
//! quantities follow.
//!
//! The script says nothing itself: every sentence it shows is in the page,
//! in the language it is read in.

use timada_core::Rendition;
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    metadata::Metadata,
    router::{error::not_found, href, page, query_params},
    view::{View, class, view},
};

use super::{Taken, own, recipe_id, show, taken, used};
use crate::app::{api, t};

/// What shows a step at a time, keeps the screen awake and runs the timers.
pub const SCRIPT: Asset = asset!("./cook.js");

/// The most a meal is cooked for, as the api has it.
const MAX_SERVINGS: i64 = 1000;

#[query_params]
struct Query {
    /// How many it is cooked for, when not as many as the recipe says.
    servings: Option<String>,
}

/// A step as the page shows it.
struct Step {
    /// From 0: what the script knows it by.
    at: usize,
    /// From 1: what a person reads.
    number: usize,
    text: String,
    timer_minutes: Option<u32>,
    /// Where the picture it shows is, and its size.
    picture: Option<(String, u32, u32)>,
    /// What it takes of the ingredients it names.
    uses: Vec<Taken>,
}

#[page("./{recipe_id}/cook", with(Metadata::new().title(t!(cook_meta_title))))]
pub async fn cook(cx: &Cx) -> Result<impl View> {
    let id = recipe_id(cx);
    let Some(recipe) = own(cx, id).await? else {
        return Err(not_found().into());
    };
    let servings = query_params::<Query>(cx)
        .ok()
        .and_then(|query| query.servings.as_deref())
        .and_then(|servings| servings.trim().parse::<i64>().ok())
        .filter(|servings| (1..=MAX_SERVINGS).contains(servings))
        .unwrap_or(recipe.servings);
    let ingredients = taken(&recipe.ingredients.0, recipe.servings, servings);
    let uses = used(&recipe.ingredients.0, &recipe.instructions.0, &ingredients);
    // Twice on the page: beside the steps where there is room, folded
    // above them where there is not.
    let at_hand = ingredients.clone();
    let any_ingredient = !ingredients.is_empty();
    let steps: Vec<Step> = recipe
        .instructions
        .0
        .into_iter()
        .zip(uses)
        .enumerate()
        .map(|(at, (step, uses))| Step {
            at,
            number: at + 1,
            text: step.text,
            timer_minutes: step.timer_minutes,
            picture: step.picture.map(|picture| {
                let address = api(cx).picture(&picture.file_id, Rendition::Page);
                (address, picture.width, picture.height)
            }),
            uses,
        })
        .collect();
    let total = steps.len();
    let picture = recipe
        .file_id
        .as_deref()
        .map(|file_id| api(cx).picture(file_id, Rendition::Listing));
    let back = href!(show, recipe_id: id).resolve(cx).to_string();
    let control = "btn min-h-16 text-xl";

    Ok(view! {
        <main
            class="mx-auto flex min-h-dvh w-full max-w-6xl flex-col px-4 pt-4 md:px-8 md:pt-6"
            data-cook=(recipe.id)
            data-title=(recipe.title.as_str())
        >
            <header class="flex items-center gap-x-4">
                if let Some(picture) = picture {
                    <img class="size-12 shrink-0 rounded-sm object-cover" src=(picture) alt="">
                }
                <div class="min-w-0 flex-1">
                    <h1 class="line-clamp-2 font-serif text-xl font-semibold tracking-tight wrap-break-word md:text-2xl">
                        (recipe.title.as_str())
                    </h1>
                    <p class="small" data-servings=(servings)>
                        (t!(recipe_serves, count: servings))
                    </p>
                </div>
                // Stopping forgets where the cooking was.
                <a class="btn btn-quiet btn-sm shrink-0" href=(back.as_str()) data-cook-leave="">
                    (t!(cook_stop))
                </a>
            </header>
            // How far along, a mark a step: lit by the script up to the
            // one being read.
            if total > 1 {
                <ol class="mt-4 flex gap-1" aria-hidden="true" data-cook-marks="">
                    for at in 0..total {
                        <li
                            class="h-1 flex-1 rounded-full bg-line data-on:bg-accent"
                            data-cook-mark=(at)
                        ></li>
                    }
                </ol>
            }
            // Said by the script, where the browser cannot keep the screen
            // awake.
            <p class="small mt-3" data-cook-asleep="" hidden="">
                (t!(cook_asleep))
            </p>
            // The timers that were started, whatever step is being read.
            <div class="mt-4 grid gap-2 empty:hidden" data-cook-timers="" aria-live="polite"></div>

            if any_ingredient {
                <details class="card mt-4 px-4 py-3 lg:hidden">
                    <summary class="cursor-pointer font-semibold">(t!(recipe_ingredients))</summary>
                    <ul class="mt-2 text-lg">
                        for ingredient in at_hand {
                            <li class="flex gap-4 border-t border-line py-2" data-ingredient=(ingredient.line())>
                                <span class="w-24 shrink-0 font-semibold tabular-nums wrap-break-word">
                                    (ingredient.amount)
                                </span>
                                <span class="min-w-0 wrap-break-word">
                                    (ingredient.name)
                                    if let Some(note) = ingredient.note {
                                        <span class="small block" data-note="">(note)</span>
                                    }
                                </span>
                            </li>
                        }
                    </ul>
                </details>
            }

            <div class="mt-6 flex-1 lg:grid lg:grid-cols-[minmax(0,1fr)_20rem] lg:gap-12">
                <section>
                    if total == 0 {
                        <div class="state" data-cook-empty="">
                            <p class="state-title">(t!(cook_no_step))</p>
                            <p class="state-text">(t!(cook_no_step_text))</p>
                        </div>
                    }
                    <ol class="grid gap-12 empty:hidden" data-cook-steps=(total)>
                        for step in steps {
                            <li
                                data-cook-step=(step.at)
                                data-label=(t!(cook_step, number: step.number))
                                data-minutes=(step.timer_minutes)
                                data-over=(t!(cook_timer_over_of, number: step.number))
                            >
                                <p class="eyebrow text-base md:text-lg">
                                    (t!(cook_step_of, number: step.number, total: total))
                                </p>
                                // Read from across the counter.
                                <p class="mt-3 whitespace-pre-line text-3xl wrap-break-word md:text-4xl xl:text-5xl">
                                    (step.text)
                                </p>
                                if let Some((picture, width, height)) = step.picture {
                                    <img
                                        class="mt-6 block w-full max-w-2xl rounded-lg bg-sunken"
                                        src=(picture)
                                        width=(width)
                                        height=(height)
                                        alt=""
                                        loading="lazy"
                                        data-step-picture=""
                                    >
                                }
                                if !step.uses.is_empty() {
                                    <ul
                                        class="mt-6 flex flex-wrap gap-2"
                                        aria-label=(t!(recipe_step_uses))
                                        data-uses=(step.uses.len())
                                    >
                                        for one in step.uses {
                                            <li class="amount px-4 py-2 text-lg md:text-xl" data-use=(one.line())>
                                                if let Some(amount) = one.amount {
                                                    <strong class="font-semibold">(amount)</strong>
                                                    " "
                                                }
                                                (one.name)
                                            </li>
                                        }
                                    </ul>
                                }
                                if let Some(minutes) = step.timer_minutes {
                                    <p class="mt-6 flex flex-wrap items-center gap-4">
                                        <span class="text-xl text-ink-muted" data-timer=(minutes)>
                                            (t!(cook_timer, minutes: minutes))
                                        </span>
                                        // Without the script there is no
                                        // timer to start.
                                        <button
                                            class="btn btn-quiet min-h-14 text-lg"
                                            type="button"
                                            data-cook-start=""
                                            hidden=""
                                        >
                                            (t!(cook_timer_start))
                                        </button>
                                    </p>
                                }
                            </li>
                        }
                    </ol>
                    <noscript>
                        <p class="mt-10 border-t border-line pt-6">
                            <a class="btn" href=(back.as_str())>(t!(cook_finish))</a>
                        </p>
                    </noscript>
                </section>
                if any_ingredient {
                    <aside class="hidden lg:block">
                        <h2 class="h2">(t!(recipe_ingredients))</h2>
                        <ul class="mt-4 text-lg" data-ingredients=(ingredients.len())>
                            for ingredient in ingredients {
                                <li class="flex gap-4 border-b border-line py-3" data-ingredient=(ingredient.line())>
                                    <span class="w-24 shrink-0 font-semibold tabular-nums wrap-break-word">
                                        (ingredient.amount)
                                    </span>
                                    <span class="min-w-0 wrap-break-word">
                                        (ingredient.name)
                                        if let Some(note) = ingredient.note {
                                            <span class="small block" data-note="">(note)</span>
                                        }
                                    </span>
                                </li>
                            }
                        </ul>
                    </aside>
                }
            </div>

            // Shown by the script, which shows one step at a time: what
            // moves between the steps stays at the bottom of the screen,
            // under the thumb.
            <div
                class="sticky bottom-0 -mx-4 mt-8 flex gap-3 border-t border-line bg-paper px-4 py-3 md:-mx-8 md:px-8 md:py-4"
                data-cook-controls=""
                hidden=""
            >
                <button
                    class=(class!(control, "btn-quiet flex-1"))
                    type="button"
                    data-cook-previous=""
                >
                    (t!(cook_previous))
                </button>
                <button
                    class=(class!(control, "flex-2"))
                    type="button"
                    data-cook-next=""
                >
                    (t!(cook_next))
                </button>
                // On the last step: finishing forgets where the cooking
                // was.
                <a
                    class=(class!(control, "flex-2"))
                    href=(back.as_str())
                    data-cook-finish=""
                    hidden=""
                >
                    (t!(cook_finish))
                </a>
            </div>

            // A timer that was started, as the script shows it.
            <template data-cook-timer-row="">
                <div
                    class="card flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 data-[state=over]:border-accent data-[state=over]:bg-accent-soft"
                    data-cook-running=""
                >
                    <button class="link text-left" type="button" data-cook-show=""></button>
                    <span class="font-serif text-3xl font-semibold tabular-nums md:text-4xl" data-cook-left=""></span>
                    <strong class="text-lg font-semibold text-accent-strong" data-cook-over="" hidden="">
                        (t!(cook_timer_over))
                    </strong>
                    <button
                        class="btn btn-quiet btn-sm ml-auto"
                        type="button"
                        data-cook-cancel=""
                    >
                        (t!(cook_timer_stop))
                    </button>
                </div>
            </template>
        </main>
        <script src=(SCRIPT) defer=""></script>
    })
}
