//! `/groceries`: what who reads the page has to buy to cook their list, to
//! be read in the shop: the ingredients of every meal, for as many as it is
//! cooked for, the same ones added up, by name.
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

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    metadata::Metadata,
    router::{StatusCode, error::see_other, href, page, path_param, query_params, route},
    view::{View, component, view},
};

use super::{Failure, account, asking, failed, fresh, kitchen, tutorial};
use crate::api::CommandError;
use crate::app::{api, db, events, language, t};
use crate::groceries::Grocery;

/// What checks and unchecks an item without reading the page again.
pub const SCRIPT: Asset = asset!("./groceries.js");

/// What the api refuses a command on an item its list no longer calls for
/// with.
const ITEM_NOT_FOUND: &str = "grocery_item_not_found";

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
    /// How much of it to buy, when a recipe says.
    amount: Option<String>,
    /// How much the list calls for, when the user buys another amount.
    called_for: Option<String>,
    checked: bool,
    /// Where it is checked, and where it is unchecked.
    check: String,
    uncheck: String,
}

/// The groceries, and what `failure` says of the command that was just
/// refused.
#[component]
async fn content(cx: &Cx, failure: Option<Failure>) -> Result<impl View> {
    let groceries = standing(cx).await?;
    let rows: Vec<Row> = groceries
        .into_iter()
        .map(|grocery| {
            let unit = grocery.unit.as_deref();
            let needed = grocery.quantity.map(|quantity| amount(quantity, unit));
            let bought = grocery
                .adjusted_quantity
                .map(|quantity| amount(quantity, unit));
            Row {
                check: href!(check, item_id: grocery.id.as_str())
                    .resolve(cx)
                    .to_string(),
                uncheck: href!(uncheck, item_id: grocery.id.as_str())
                    .resolve(cx)
                    .to_string(),
                id: grocery.id,
                name: grocery.name,
                called_for: needed.clone().filter(|_| bought.is_some()),
                amount: bought.or(needed),
                checked: grocery.checked,
            }
        })
        .collect();
    let total = rows.len();
    let checked = rows.iter().filter(|row| row.checked).count();
    let changed_at = changed(cx);
    let changed = failure.is_none()
        && query_params::<Query>(cx)
            .ok()
            .is_some_and(|query| query.done.as_deref() == Some(CHANGED));

    Ok(view! {
        // Where the script goes when the list changed under it.
        <main class="page" data-groceries="" data-changed-at=(changed_at)>
            <h1 class="h1">(t!(groceries_title))</h1>
            <p class="small mt-3">(t!(groceries_text))</p>
            if changed {
                <p
                    class="notice notice-warning mt-6"
                    role="status"
                    data-done=(CHANGED)
                >
                    (t!(groceries_changed))
                </p>
            }
            <div class="mt-6">failed(failure: failure)</div>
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
                    <h2 class="state-title">(t!(groceries_none_title))</h2>
                    <p class="state-text">(t!(groceries_none))</p>
                    <p class="mt-2">
                        <a class="btn" href=(href!(kitchen::show))>(t!(groceries_fill))</a>
                    </p>
                </div>
            } else {
                // How far along the shop is, which the script keeps up
                // with what is said.
                <div class="mt-8">
                    <p class="flex items-baseline justify-between gap-3" aria-live="polite">
                        <span class="eyebrow tabular-nums">
                            <span data-groceries-checked="">(checked)</span>
                            " / "
                            (total)
                            " "
                            (t!(groceries_in_basket))
                        </span>
                        <span
                            class="text-sm font-semibold text-success"
                            data-groceries-done=""
                            hidden=((checked < total).then_some(""))
                        >
                            (t!(groceries_all_in))
                        </span>
                    </p>
                    <progress
                        class="meter mt-2"
                        max=(total)
                        value=(checked)
                        aria-hidden="true"
                        data-groceries-meter=""
                    ></progress>
                </div>
            }
            <ul
                class="card mt-4 divide-y divide-line overflow-hidden empty:hidden"
                data-items=(total)
            >
                for row in rows {
                    <li data-item=(row.id) data-checked=(row.checked.to_string())>
                        <form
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
                                class="group flex min-h-16 w-full cursor-pointer items-center gap-4 px-4 py-3 text-left hover:bg-sunken aria-checked:bg-sunken"
                                type="submit"
                                role="checkbox"
                                aria-checked=(row.checked.to_string())
                            >
                                <span
                                    class="flex size-8 shrink-0 items-center justify-center rounded-full border-2 border-line-strong text-base font-semibold text-on-accent group-aria-checked:border-accent group-aria-checked:bg-accent"
                                    aria-hidden="true"
                                >
                                    <span class="invisible group-aria-checked:visible">"✓"</span>
                                </span>
                                <span class="min-w-0 flex-1 text-xl wrap-break-word group-aria-checked:text-ink-muted group-aria-checked:line-through">
                                    (row.name)
                                </span>
                                <span class="shrink-0 text-right group-aria-checked:text-ink-muted">
                                    if let Some(amount) = row.amount {
                                        <span class="text-lg font-semibold tabular-nums" data-amount=(amount.as_str())>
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
                    </li>
                }
            </ul>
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
