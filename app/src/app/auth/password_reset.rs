//! `/auth/password-reset`: where who forgot their password sets a new one,
//! and is signed in with it.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{content::Form, href, page},
    view::{View, component, view},
};

use super::{Doing, Filled, Posted, attempt, form, sign_in, visitors_only};
use crate::app::t;

#[page(with(Metadata::new().title(t!(password_reset_meta_title))))]
pub async fn password_reset(cx: &Cx) -> Result<impl View> {
    visitors_only(cx)?;

    Ok(view! { content(filled: Filled::blank()) })
}

#[page(POST, with(Metadata::new().title(t!(password_reset_meta_title))))]
async fn submit(cx: &Cx, Form(posted): Form<Posted>) -> Result<impl View> {
    let filled = attempt(cx, Doing::Resetting, posted).await?;

    Ok(view! { content(filled: filled) })
}

#[component]
async fn content(cx: &Cx, filled: Filled) -> Result<impl View> {
    let action = href!(submit).resolve(cx).to_string();
    let other = href!(sign_in::sign_in).resolve(cx).to_string();
    // The address and the new password first, which has the code mailed;
    // then the code.
    let button = if filled.asks_code {
        t!(password_reset_submit)
    } else {
        t!(password_reset_ask)
    };

    Ok(view! {
        form(
            doing: Doing::Resetting,
            filled: filled,
            title: t!(password_reset_title),
            submit: button,
            action: action,
            other: other,
            other_label: t!(password_reset_to_sign_in),
        )
    })
}
