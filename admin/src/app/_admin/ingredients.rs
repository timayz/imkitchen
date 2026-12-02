//! `/ingredients`: the names the recipes give what they take, each with
//! how many recipes take it, those nobody looked at first. Names and
//! counts: nothing of whose recipes they are.
//!
//! Some names are the same thing and no rule tells ("courgette" and
//! "zucchini"). An administrator picks them and says so, once for
//! everybody: the groceries of every user then merge them. No recipe is
//! rewritten, so taking a name out of its group undoes it.

use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, href, page, query_params},
    view::{View, view},
};

use super::{DONE, done, fresh, not_done, notice, pager, read, search, token};
use crate::api::CommandError;
use crate::app::{api, db, events};
use crate::ingredients::{Listed, Said};
use crate::listing::{PAGE_SIZE, Pages, searched};

/// The form the names are picked in, and the one a name is taken out of
/// its group with: a button of the table posts one or the other.
const PICKED: &str = "ingredients-picked";
const APART: &str = "ingredient-apart";

#[query_params]
struct Query {
    q: Option<String>,
    page: Option<u32>,
    /// What was just said of some names.
    done: Option<String>,
}

/// What the form posts: the names picked (`name`, as they are compared),
/// the one of them the others are the same as (`same_as`), and where the
/// list stood (`q`, `page`).
struct Posted {
    names: Vec<String>,
    same_as: Option<String>,
    q: Option<String>,
    page: Option<String>,
}

impl From<Vec<(String, String)>> for Posted {
    fn from(fields: Vec<(String, String)>) -> Self {
        let mut posted = Self {
            names: Vec::new(),
            same_as: None,
            q: None,
            page: None,
        };
        for (field, value) in fields {
            let value = Some(value).filter(|value| !value.trim().is_empty());
            match (field.as_str(), value) {
                ("name", Some(name)) => posted.names.push(name),
                ("same_as", value) => posted.same_as = value,
                ("q", value) => posted.q = value,
                ("page", value) => posted.page = value,
                _ => {}
            }
        }
        posted
    }
}

/// What the administrators said of the names, as the commands handed the
/// api left it.
async fn said(cx: &Cx) -> Result<Said> {
    let db = db(cx);
    fresh(
        cx,
        crate::ingredients::said(events(cx), db),
        crate::ingredients::row(db),
    )
    .await
}

/// The names said to be the same as `one`, or the one it is the same as,
/// as the page says it.
fn group(one: &Listed) -> Option<String> {
    match (&one.same_as, one.members.as_slice()) {
        (Some(head), _) => Some(format!("Same as {head}")),
        (None, []) => None,
        (None, members) => Some(format!("Also {}", members.join(", "))),
    }
}

#[page]
pub async fn list(cx: &Cx) -> Result<impl View> {
    let db = db(cx);
    let query = query_params::<Query>(cx).ok();
    let q = searched(query.and_then(|query| query.q.as_deref()));
    let done = match query.and_then(|query| query.done.as_deref()) {
        Some("same") => Some(("same", "These names are the same thing, on every list.")),
        Some("apart") => Some(("apart", "This name is the same as no other again.")),
        Some("seen") => Some(("seen", "These names were looked at.")),
        _ => None,
    };
    let said = said(cx).await?;
    let names = read(crate::ingredients::named(db).await)?;
    let names = crate::ingredients::listed(names, &said, q);
    let pages = Pages::new(query.and_then(|query| query.page), names.len() as u64);
    let shown: Vec<Listed> = names
        .into_iter()
        .skip(pages.offset() as usize)
        .take(PAGE_SIZE as usize)
        .collect();
    let at = |page: u32| {
        href!(list)
            .query([("q", q.unwrap_or_default())])
            .query([("page", page)])
            .resolve(cx)
    };
    let (previous, next) = (pages.previous().map(at), pages.next().map(at));

    Ok(view! {
        <main class="page">
            <h1 class="h1">"Ingredients"</h1>
            <p class="mt-3 text-sm text-ink-muted">
                "The names recipes give what they take, whatever their case, their accents and their plural, with how many recipes take each. Pick the names that are the same thing and say so: on every list, of every user, they are then one item to buy. No recipe is rewritten, and a name taken out of its group is itself again."
            </p>
            if let Some((what, message)) = done {
                notice(what: what, message: message)
            }
            search(
                action: href!(list).resolve(cx),
                q: q.unwrap_or_default().to_owned(),
                label: "Name",
                kept: Vec::new(),
            )
            <form id=(PICKED) method="post" action=(href!(same)) data-action="same">
                <input type="hidden" name="q" value=(q.unwrap_or_default())>
                <input type="hidden" name="page" value=(pages.page)>
            </form>
            <form id=(APART) method="post" action=(href!(apart)) data-action="apart">
                <input type="hidden" name="q" value=(q.unwrap_or_default())>
                <input type="hidden" name="page" value=(pages.page)>
            </form>
            <div class="table-scroll mt-6">
                <table class="table">
                    <thead>
                        <tr>
                            <th>"Pick"</th>
                            <th>"Name"</th>
                            <th>"Recipes"</th>
                            <th>"Group"</th>
                            <th>"The others are the same as"</th>
                        </tr>
                    </thead>
                    <tbody>
                        for one in &shown {
                            <tr
                                data-ingredient=(one.named.key.as_str())
                                data-looked-at=(if one.looked_at { "true" } else { "false" })
                                data-same-as=(one.same_as.as_deref())
                            >
                                <td>
                                    <input
                                        type="checkbox"
                                        name="name"
                                        value=(one.named.key.as_str())
                                        form=(PICKED)
                                        aria-label=(format!("Pick {}", one.named.name))
                                    >
                                </td>
                                <td>
                                    (one.named.name.as_str())
                                    if !one.looked_at {
                                        " "
                                        <span class="text-ink-muted" data-new="">"· new"</span>
                                    }
                                </td>
                                <td data-recipes=(one.named.recipes)>(one.named.recipes)</td>
                                <td>
                                    if let Some(group) = group(one) {
                                        <span data-group="">(group)</span>
                                    }
                                    if one.same_as.is_some() {
                                        " "
                                        <button
                                            class="link"
                                            type="submit"
                                            form=(APART)
                                            name="name"
                                            value=(one.named.key.as_str())
                                            data-apart=(one.named.key.as_str())
                                        >
                                            "Take out"
                                        </button>
                                    }
                                </td>
                                <td>
                                    <input
                                        type="radio"
                                        name="same_as"
                                        value=(one.named.key.as_str())
                                        form=(PICKED)
                                        aria-label=(format!("The others are the same as {}", one.named.name))
                                    >
                                </td>
                            </tr>
                        }
                    </tbody>
                </table>
            </div>
            if shown.is_empty() {
                <p class="empty mt-6" data-empty="">"No name is found."</p>
            } else {
                <div class="mt-6 flex flex-wrap items-start gap-3 text-sm">
                    <button class="btn" type="submit" form=(PICKED)>"Say they are the same"</button>
                    <button
                        class="btn btn-quiet"
                        type="submit"
                        form=(PICKED)
                        formaction=(href!(seen))
                        data-action="seen"
                    >
                        "Mark as looked at"
                    </button>
                </div>
                <p class="mt-3 text-sm text-ink-muted">
                    "What you say is said for every user: two names merged by mistake are one item on every list until one is taken out. Without a name chosen in the last column, the picked names are the same as the most taken of them. An item keeps the name its user's own recipes give it."
                </p>
            }
            pager(pages: pages, previous: previous, next: next)
        </main>
    })
}

/// Sends the browser back to the list where it stood once `outcome` is
/// done, to be told `what` was; the page of what was not otherwise.
fn back<'a>(
    cx: &'a Cx,
    posted: &Posted,
    outcome: Result<(), CommandError>,
    what: &str,
) -> Result<impl View + use<'a>> {
    let stood = || {
        let mut pairs = Vec::new();
        pairs.extend(posted.q.as_deref().map(|q| ("q", q)));
        pairs.extend(posted.page.as_deref().map(|page| ("page", page)));
        pairs
    };
    let mut told = stood();
    told.push((DONE, what));
    let then = href!(list).query(told).resolve(cx);
    let failure = done(cx, outcome, then)?;
    let back = href!(list).query(stood()).resolve(cx);
    Ok(view! { not_done(failure: failure, back: back) })
}

/// The picked names are the same thing as the one chosen among them, or
/// as the most taken of them. Fewer than two names say nothing.
#[page(POST "./same")]
async fn same(cx: &Cx, Form(fields): Form<Vec<(String, String)>>) -> Result<impl View> {
    let posted = Posted::from(fields);
    let same_as = match &posted.same_as {
        Some(same_as) => Some(same_as.clone()),
        None => {
            let named = read(crate::ingredients::named(db(cx)).await)?;
            let taken = |name: &String| {
                let named = named.iter().find(|named| &named.key == name);
                named.map_or(0, |named| named.recipes)
            };
            // The first of the most taken: `max_by_key` would keep the
            // last.
            let most = posted.names.iter().map(taken).max();
            let mut picked = posted.names.iter();
            picked.find(|name| Some(taken(name)) == most).cloned()
        }
    };
    let others = |same_as: &String| posted.names.iter().any(|name| name != same_as);
    let outcome = match same_as.filter(others) {
        Some(same_as) => {
            api(cx)
                .same_ingredients(&token(cx)?, &posted.names, &same_as)
                .await
        }
        None => Err(CommandError::Refused(crate::api::Refusal {
            status: 422,
            code: "invalid".to_owned(),
            message: "Pick at least two names that are the same thing.".to_owned(),
        })),
    };
    back(cx, &posted, outcome, "same")
}

/// The name is taken out of its group.
#[page(POST "./apart")]
async fn apart(cx: &Cx, Form(fields): Form<Vec<(String, String)>>) -> Result<impl View> {
    let posted = Posted::from(fields);
    let outcome = match posted.names.first() {
        Some(name) => api(cx).ingredient_apart(&token(cx)?, name).await,
        None => Ok(()),
    };
    back(cx, &posted, outcome, "apart")
}

/// The picked names were looked at.
#[page(POST "./seen")]
async fn seen(cx: &Cx, Form(fields): Form<Vec<(String, String)>>) -> Result<impl View> {
    let posted = Posted::from(fields);
    let outcome = match posted.names.is_empty() {
        false => api(cx).ingredients_seen(&token(cx)?, &posted.names).await,
        true => Err(CommandError::Refused(crate::api::Refusal {
            status: 422,
            code: "invalid".to_owned(),
            message: "Pick the names you looked at.".to_owned(),
        })),
    };
    back(cx, &posted, outcome, "seen")
}
