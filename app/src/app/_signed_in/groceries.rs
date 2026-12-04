//! `/groceries`: what who reads the page has to buy to cook their list, to
//! be read in the shop: the ingredients of every meal, for as many as it is
//! cooked for, the same ones added up, by name: one row for a thing,
//! with every amount of it, each in the unit its recipes write ("500 g,
//! 0.5 kg, 2 cups").
//!
//! The groceries are worked out from the list as app knows it, at every
//! read ([`crate::groceries`]): they are the list's as it stands, and its
//! recipes' as they now are.
//!
//! An item is checked once it is in the basket, and unchecked to buy it
//! again: a command of the api's, so it is checked on every device. Without
//! a script each item is a form that posts to its page, which sends the
//! browser back to the groceries; with it (`groceries.js`) the item is
//! checked at once and the command sent behind the page, to an address that
//! answers without a page: nothing is read again.
//!
//! The script says nothing itself: every sentence it shows is in the page,
//! in the language it is read in.
//!
//! An item checked or unchecked is the last step of the tutorial
//! ([`tutorial`]).
//!
//! Who made aisles of their own ([`aisles`]) reads the groceries aisle by
//! aisle, in the order they walk their store: everything to take in one,
//! then the next, and last what is in no aisle, so that a new ingredient
//! is seen and can be sorted ([`_place`]). An aisle the list takes nothing
//! of is not shown. Inside an aisle the items come by name, checked or
//! not. With no aisle at all, the groceries are one list, by name.

pub mod _place;
pub mod aisles;

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    metadata::Metadata,
    router::{StatusCode, error::see_other, href, page, path_param, query_params, route},
    view::{View, class, component, view},
};

use super::{Failure, account, asking, backdrop, failed, fresh, kitchen, tutorial};
use crate::aisles::Aisles;
use crate::api::CommandError;
use crate::app::{api, db, events, language, t};
use crate::groceries::Grocery;

/// What checks and unchecks an item without reading the page again.
pub const SCRIPT: Asset = asset!("./groceries.js");

/// What the api refuses a command on an item its list no longer calls for
/// with.
const ITEM_NOT_FOUND: &str = "grocery_item_not_found";

/// What the api refuses a command on an aisle its user does not have with:
/// one removed on another device.
const AISLE_NOT_FOUND: &str = "aisle_not_found";

/// What the address of the groceries says of what just happened: the list
/// changed since the page was read.
const CHANGED: &str = "changed";

path_param!(pub item_id);

#[query_params]
struct Query {
    /// What just happened to the groceries.
    done: Option<String>,
}

/// `quantity` of something counted in `unit`, as a person reads it: "300 g",
/// "2.5". To the thousandth, which the groceries are rounded to.
fn amount(quantity: f64, unit: Option<&str>) -> String {
    let quantity = format!("{quantity:.3}");
    let quantity = quantity.trim_end_matches('0').trim_end_matches('.');
    match unit {
        Some(unit) => format!("{quantity} {unit}"),
        None => quantity.to_owned(),
    }
}

/// The groceries of who reads the page, as the commands they handed the api
/// left their list and what they said of them.
pub(crate) async fn standing(cx: &Cx) -> Result<Vec<Grocery>> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::groceries::of(events(cx), db, owner_id),
        crate::groceries::row_of(db, owner_id),
    )
    .await
}

/// The aisles of who reads the page, as the commands they handed the api
/// left them.
pub(crate) async fn sorted(cx: &Cx) -> Result<Aisles> {
    let (db, owner_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::aisles::of(events(cx), db, owner_id),
        crate::aisles::row_of(db, owner_id),
    )
    .await
}

/// What became of an item said in the basket, or out of it.
enum Said {
    /// The api did it.
    Done,
    /// The list changed since the page was read, and calls for no such
    /// item any more.
    Changed,
    /// The api did not do it.
    Failed(Failure),
}

/// Puts the item of the address in the basket (`checked`) or back among
/// what is to buy, and says what became of it, once the api noted the step
/// of the tutorial when the item changed.
async fn said(cx: &Cx, checked: bool) -> Result<Said> {
    let language = language(cx);
    let id = item_id(cx);
    // An item said as it already was writes nothing, and does no step of
    // the tutorial: how it was is read while the step is ahead, and only
    // then.
    let changes = tutorial::ahead(cx, Step::Groceries)
        && standing(cx)
            .await
            .ok()
            .and_then(|groceries| groceries.into_iter().find(|grocery| grocery.id == id))
            .is_some_and(|grocery| grocery.checked != checked);
    let method = if checked { Method::PUT } else { Method::DELETE };
    let asked = api(cx)
        .command(
            asking(cx, &language),
            method,
            &["groceries", "items", id, "check"],
            None::<&()>,
        )
        .await;
    match asked {
        Ok(()) => {
            if changes {
                tutorial::noted(cx, Step::Groceries).await;
            }
            Ok(Said::Done)
        }
        Err(CommandError::Refused(refusal)) if refusal.code == ITEM_NOT_FOUND => Ok(Said::Changed),
        Err(err) => Failure::of(cx, err).map(Said::Failed),
    }
}

/// Where the groceries say the list changed since the page was read.
fn changed(cx: &Cx) -> String {
    href!(show)
        .query([("done", CHANGED)])
        .resolve(cx)
        .to_string()
}

/// What a form answers an item said with: the browser is sent back to the
/// groceries, which show what the api did, or as they now stand when the
/// list changed; or what the api refused, for the page to say.
async fn posted(cx: &Cx, checked: bool) -> Result<Failure> {
    match said(cx, checked).await? {
        Said::Done => Err(see_other(href!(show).resolve(cx)).into()),
        Said::Changed => Err(see_other(changed(cx)).into()),
        Said::Failed(failure) => Ok(failure),
    }
}

/// What the script is answered an item said with: no page, the status says
/// it all. A list that changed is a conflict, and the script reads the
/// groceries again.
async fn told(cx: &Cx, checked: bool) -> Result<StatusCode> {
    Ok(match said(cx, checked).await? {
        Said::Done => StatusCode::NO_CONTENT,
        Said::Changed => StatusCode::CONFLICT,
        Said::Failed(failure) => failure.status(),
    })
}

#[page(with(Metadata::new().title(t!(groceries_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { content(failure: None) })
}

/// Puts an item in the basket, for a form.
#[page(POST "./{item_id}/check", with(Metadata::new().title(t!(groceries_meta_title))))]
async fn check(cx: &Cx) -> Result<impl View> {
    let failure = posted(cx, true).await?;

    Ok(view! { content(failure: Some(failure)) })
}

/// Takes an item out of the basket, for a form: it is to buy again.
#[page(POST "./{item_id}/uncheck", with(Metadata::new().title(t!(groceries_meta_title))))]
async fn uncheck(cx: &Cx) -> Result<impl View> {
    let failure = posted(cx, false).await?;

    Ok(view! { content(failure: Some(failure)) })
}

/// Puts an item in the basket, for the script.
#[route(PUT "./{item_id}/check")]
async fn put_in(cx: &Cx) -> Result<StatusCode> {
    told(cx, true).await
}

/// Takes an item out of the basket, for the script.
#[route(DELETE "./{item_id}/check")]
async fn taken_out(cx: &Cx) -> Result<StatusCode> {
    told(cx, false).await
}

/// An item of the groceries, as it is shown.
struct Row {
    id: String,
    name: String,
    /// How much of it to buy, when a recipe says: every amount of it,
    /// each in its unit.
    amount: Option<String>,
    /// How much the list calls for, when the user buys another amount.
    called_for: Option<String>,
    checked: bool,
    /// Where it is checked, and where it is unchecked.
    check: String,
    uncheck: String,
    /// Where it is put in an aisle, for who has any.
    place: Option<String>,
    /// What says so, to who does not see the page.
    place_label: String,
}

/// The items of one aisle, or those in none.
struct Group {
    /// The id of the aisle, empty for no aisle.
    id: String,
    /// What the items are under: nothing for who has no aisle.
    name: Option<String>,
    rows: Vec<Row>,
}

/// The groceries, and what `failure` says of the command that was just
/// refused.
#[component]
async fn content(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let groceries = standing(cx).await?;
    let sorted = sorted(cx).await?;
    let has_aisles = !sorted.aisles.is_empty();
    let no_aisle = t!(groceries_no_aisle).resolve(cx).to_string();
    // Aisle by aisle, in the order of the aisles, and last what is in none:
    // the items keep their order inside each, by name.
    let mut groups: Vec<Group> = sorted
        .aisles
        .iter()
        .map(|aisle| Group {
            id: aisle.id.clone(),
            name: Some(aisle.name.clone()),
            rows: Vec::new(),
        })
        .collect();
    groups.push(Group {
        id: String::new(),
        name: has_aisles.then_some(no_aisle),
        rows: Vec::new(),
    });
    let unsorted = groups.len() - 1;
    for grocery in groceries {
        let at = sorted
            .aisle_of(&grocery.placed_as)
            .and_then(|id| sorted.aisles.iter().position(|aisle| aisle.id == id))
            .unwrap_or(unsorted);
        let row = {
            // Every amount of it, one after the other: what the user buys
            // of each, and what the list calls for when they buy another.
            let read = |bought: bool| -> Vec<String> {
                let amounts = grocery.amounts.iter().map(|one| {
                    let adjusted = one.adjusted_quantity.filter(|_| bought);
                    amount(adjusted.unwrap_or(one.quantity), one.unit.as_deref())
                });
                amounts.collect()
            };
            let adjusted = grocery
                .amounts
                .iter()
                .any(|one| one.adjusted_quantity.is_some());
            let all = |amounts: Vec<String>| (!amounts.is_empty()).then(|| amounts.join(", "));
            Row {
                place: has_aisles.then(|| {
                    href!(_place::ask, item_id: grocery.id.as_str())
                        .resolve(cx)
                        .to_string()
                }),
                place_label: t!(groceries_place, name: grocery.name.as_str())
                    .resolve(cx)
                    .to_string(),
                check: href!(check, item_id: grocery.id.as_str())
                    .resolve(cx)
                    .to_string(),
                uncheck: href!(uncheck, item_id: grocery.id.as_str())
                    .resolve(cx)
                    .to_string(),
                id: grocery.id,
                name: grocery.name,
                called_for: all(read(false)).filter(|_| adjusted),
                amount: all(read(true)),
                checked: grocery.checked,
            }
        };
        groups[at].rows.push(row);
    }
    // An aisle the list takes nothing of is not shown.
    groups.retain(|group| !group.rows.is_empty());
    let total: usize = groups.iter().map(|group| group.rows.len()).sum();
    let checked = groups
        .iter()
        .flat_map(|group| &group.rows)
        .filter(|row| row.checked)
        .count();
    let changed_at = changed(cx);
    let changed = failure.is_none()
        && query_params::<Query>(cx)
            .ok()
            .is_some_and(|query| query.done.as_deref() == Some(CHANGED));

    Ok(view! {
        // Where the script goes when the list changed under it.
        <main class="page page-wide" data-groceries="" data-changed-at=(changed_at)>
            backdrop(colour: "")
            <div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
                <div>
                    <h1 class="h1">
                        (t!(groceries_heading_lead))
                        " "
                        <span class="title-em">(t!(groceries_heading_em))</span>
                    </h1>
                    <p class="mt-2 max-w-md text-ink-muted">(t!(groceries_text))</p>
                </div>
                <a
                    class=(class!("btn max-sm:w-full", "btn-quiet" if has_aisles))
                    href=(href!(aisles::show))
                    data-action="aisles"
                >
                    if has_aisles {
                        (t!(groceries_aisles))
                    } else {
                        (t!(groceries_sort))
                    }
                </a>
            </div>
            if changed {
                <p
                    class="notice notice-warning mt-6"
                    role="status"
                    data-done=(CHANGED)
                >
                    (t!(groceries_changed))
                </p>
            }
            <div class="mt-6 empty:hidden">failed(failure: failure)</div>
            // Said by the script, when a command it sent was not done.
            <p
                class="notice notice-error mt-6"
                role="alert"
                data-groceries-failed=""
                hidden=""
            >
                (t!(command_failed))
            </p>
            if total == 0 {
                <div class="state mt-8" data-empty="">
                    <span class="blob blob-lime -top-10 -right-10 size-40" aria-hidden="true"></span>
                    <h2 class="state-title">(t!(groceries_none_title))</h2>
                    <p class="state-text">(t!(groceries_none))</p>
                    <p class="mt-2">
                        <a class="btn" href=(href!(kitchen::show))>(t!(groceries_fill))</a>
                    </p>
                </div>
            } else {
                // How far along the shop is, which the script keeps up
                // with what is said.
                <div class="mt-8 max-w-md">
                    <p class="flex items-baseline justify-between gap-3 text-sm" aria-live="polite">
                        <span class="text-ink-muted tabular-nums">
                            <span data-groceries-checked="">(checked)</span>
                            " / "
                            (total)
                            " "
                            (t!(groceries_in_basket))
                        </span>
                        <span
                            class="font-semibold text-done"
                            data-groceries-done=""
                            hidden=((checked < total).then_some(""))
                        >
                            (t!(groceries_all_in))
                        </span>
                    </p>
                    <progress
                        class="meter mt-1"
                        max=(total)
                        value=(checked)
                        aria-hidden="true"
                        data-groceries-meter=""
                    ></progress>
                </div>
            }
            // An aisle a card, one beside the other where there is room;
            // without aisles, one list that keeps a line readable.
            <div
                class=(class!(
                    "mt-6 grid items-start gap-4 sm:gap-6",
                    "sm:grid-cols-[repeat(auto-fill,minmax(19rem,1fr))]" if has_aisles,
                    "max-w-xl" if !has_aisles,
                ))
                data-items=(total)
            >
            for group in groups {
            // What is in no aisle is set into the page: it waits to be
            // put in one.
            <section
                class=(class!(
                    "rounded-md px-4 pt-4 pb-1",
                    "bg-surface shadow-md" if !(has_aisles && group.id.is_empty()),
                    "bg-sunken" if has_aisles && group.id.is_empty(),
                ))
                data-aisle=(group.id.as_str())
            >
            if let Some(name) = group.name {
                <h2 class="px-1 pb-2 font-serif text-xl font-normal wrap-break-word">(name)</h2>
            }
            <ul class="divide-y divide-line">
                for row in group.rows {
                    <li
                        class="flex items-stretch"
                        data-item=(row.id)
                        data-checked=(row.checked.to_string())
                    >
                        <form
                            class="min-w-0 flex-1"
                            method="post"
                            action=(if row.checked { row.uncheck.as_str() } else { row.check.as_str() })
                            // The script says both to the first: put there, or
                            // deleted from it.
                            data-check=(row.check.as_str())
                            data-uncheck=(row.uncheck.as_str())
                        >
                            // The whole row, and a tall one: reached with
                            // the thumb of the hand that holds the phone,
                            // a basket in the other.
                            <button
                                class="group flex min-h-13 w-full cursor-pointer items-center gap-3 px-1 py-2 text-left"
                                type="submit"
                                role="checkbox"
                                aria-checked=(row.checked.to_string())
                            >
                                <span
                                    class="flex size-6 shrink-0 items-center justify-center rounded-full border-2 border-line-strong text-xs font-bold text-on-tomato group-hover:border-tomato group-aria-checked:border-tomato group-aria-checked:bg-tomato"
                                    aria-hidden="true"
                                >
                                    <span class="invisible group-aria-checked:visible">"✓"</span>
                                </span>
                                <span class="min-w-0 flex-1 wrap-break-word group-aria-checked:text-ink-muted">
                                    <span class="group-aria-checked:line-through">(row.name)</span>
                                    <span class="hidden text-xs group-aria-checked:block" aria-hidden="true">
                                        (t!(groceries_in_basket))
                                    </span>
                                </span>
                                // Every amount of it, on as many lines as they
                                // take: the name keeps two fifths of the row.
                                <span class="max-w-3/5 shrink-0 text-right group-aria-checked:text-ink-muted">
                                    if let Some(amount) = row.amount {
                                        <span class="font-semibold tabular-nums" data-amount=(amount.as_str())>
                                            (amount.as_str())
                                        </span>
                                    }
                                    if let Some(called_for) = row.called_for {
                                        <span
                                            class="block text-xs text-ink-muted"
                                            data-called-for=(called_for.as_str())
                                        >
                                            (t!(groceries_called_for, amount: called_for.as_str()))
                                        </span>
                                    }
                                </span>
                            </button>
                        </form>
                        if let Some(place) = row.place {
                            <a
                                class="flex w-11 shrink-0 items-center justify-center text-lg text-ink-muted hover:text-ink"
                                href=(place)
                                aria-label=(row.place_label)
                                data-action="place"
                            >
                                <span aria-hidden="true">"⋯"</span>
                            </a>
                        }
                    </li>
                }
            </ul>
            </section>
            }
            </div>
        </main>
        <script src=(SCRIPT) defer=""></script>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_read_without_the_zeros_it_does_not_need() {
        assert_eq!(amount(300.0, Some("g")), "300 g");
        assert_eq!(amount(2.5, None), "2.5");
        assert_eq!(amount(0.667, Some("tbsp")), "0.667 tbsp");
        assert_eq!(amount(57.0 * 0.001, Some("kg")), "0.057 kg");
        assert_eq!(amount(1000.0, None), "1000");
    }
}
