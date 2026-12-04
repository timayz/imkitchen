//! `/sign-in`: where an administrator says who they are.
//!
//! Signing in is the api's: the form posts an address and its password.
//! For an administrator the api mails a code to the address, and the same
//! again with the code opens a session; root needs no code, and neither
//! does someone who is no administrator, whose session is ended as soon as
//! it is opened.
//!
//! The page that asks the code asks nothing else. What was typed before it
//! stays with the browser meanwhile, in a private cookie
//! ([`session::Pending`]), and is handed to the api again with the code:
//! the password is never written back into a page. From that page another
//! code is mailed, or the form is started over.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        StatusCode, content::Form, error::see_other, header::USER_AGENT, href, page, query_params,
        request::headers,
    },
    view::{View, component, view},
};

use super::{_admin, api};
use crate::api::{CommandError, Credentials, SignIn};
use crate::session::{self, Kept, Pending};

/// How the api refuses to mail a code so soon after another.
const CODE_RECENTLY_SENT: &str = "code_recently_sent";

/// In the address of the page: someone signed in who is not an
/// administrator, and was signed out.
pub(crate) const REFUSED: &str = "refused";

/// What the form posts: the address and the password first; from the page
/// that asks the code, the code alone, or the wish for another.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Posted {
    email: String,
    password: String,
    code: String,
    /// Set by the button that has another code mailed.
    again: String,
}

#[query_params]
struct Query {
    refused: Option<String>,
}

/// How the page stands with who signs in.
enum Outcome {
    /// Nothing was posted yet.
    Blank,
    /// The password was right, and a code is on its way.
    CodeSent,
    /// Who signed in is not an administrator.
    NotAdmin,
    /// The api refused the sign-in, as it says.
    Refused {
        status: u16,
        code: String,
        message: String,
    },
    /// The api could not be asked.
    Failed,
    /// A code was typed for a form the browser keeps no more: it took
    /// longer than a code lasts. The form starts over.
    Expired,
}

#[page]
pub async fn sign_in(cx: &Cx) -> Result<impl View> {
    let outcome = match query_params::<Query>(cx) {
        Ok(Query { refused: Some(_) }) => Outcome::NotAdmin,
        _ => Outcome::Blank,
    };

    Ok(view! { content(email: String::new(), asks_code: false, outcome: outcome) })
}

#[page(POST)]
async fn submit(cx: &Cx, Form(posted): Form<Posted>) -> Result<impl View> {
    let (email, asks_code, outcome) = attempt(cx, posted).await?;

    Ok(view! { content(email: email, asks_code: asks_code, outcome: outcome) })
}

/// Hands what the form posted to the api. A session opened for an
/// administrator is kept on the browser, which is sent to the pages;
/// anything else is the form again: the address typed, whether the code is
/// asked for, and how it went.
async fn attempt(cx: &Cx, posted: Posted) -> Result<(String, bool, Outcome)> {
    // The page that asks the code has no field for the address: what it
    // posts goes with what the browser kept of the form before it.
    let from_code = posted.email.trim().is_empty();
    let credentials = if from_code {
        let Some(kept) = session::pending(cx) else {
            return Ok((String::new(), false, Outcome::Expired));
        };
        Credentials {
            email: kept.email,
            password: kept.password,
            code: posted
                .again
                .is_empty()
                .then(|| posted.code.trim().to_owned()),
        }
    } else {
        Credentials {
            email: posted.email.trim().to_owned(),
            password: posted.password,
            code: None,
        }
    };
    let user_agent = headers(cx)
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok());

    let outcome = match api(cx).sign_in(&credentials, user_agent).await {
        Ok(SignIn::Done(session)) if session.user.is_admin() => {
            session::forget_pending(cx);
            session::keep(
                cx,
                Kept {
                    token: session.token,
                    expires_at: session.expires_at,
                },
            )?;
            return Err(see_other(href!(_admin::dashboard).resolve(cx)).into());
        }
        Ok(SignIn::Done(session)) => {
            if let Err(err) = api(cx).sign_out(&session.token).await {
                tracing::warn!(err = format!("{err:#}"), "a session was not ended");
            }
            Outcome::NotAdmin
        }
        Ok(SignIn::CodeSent) => Outcome::CodeSent,
        Err(CommandError::Refused(refusal)) => Outcome::Refused {
            status: refusal.status,
            code: refusal.code,
            message: refusal.message,
        },
        Err(CommandError::Unreachable(err)) => {
            tracing::warn!(
                err = format!("{err:#}"),
                "a sign-in was not handed to the api"
            );
            Outcome::Failed
        }
    };
    // The code is asked for once one was mailed, and again when it was
    // wrong.
    let asks_code = match &outcome {
        Outcome::CodeSent => true,
        // A code asked for again too soon: the one mailed before is still
        // the one to type.
        Outcome::Refused { code, .. } if code == CODE_RECENTLY_SENT => true,
        Outcome::Refused { .. } | Outcome::Failed => from_code,
        Outcome::Blank | Outcome::NotAdmin | Outcome::Expired => false,
    };
    if asks_code {
        if !from_code {
            session::keep_pending(
                cx,
                Pending {
                    email: credentials.email.clone(),
                    password: credentials.password,
                },
            )?;
        }
    } else if from_code {
        session::forget_pending(cx);
    }

    Ok((credentials.email, asks_code, outcome))
}

/// The page: the form, over the `email` that was typed; once a code was
/// mailed, the code and what goes with a code, and nothing else.
#[component]
async fn content(cx: &Cx, email: String, asks_code: bool, outcome: Outcome) -> Result<impl View> {
    let status = match &outcome {
        Outcome::Blank | Outcome::CodeSent => StatusCode::OK,
        Outcome::NotAdmin => StatusCode::FORBIDDEN,
        Outcome::Refused { status, .. } => {
            StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_GATEWAY)
        }
        Outcome::Failed => StatusCode::SERVICE_UNAVAILABLE,
        Outcome::Expired => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let code_sent = matches!(outcome, Outcome::CodeSent);
    let refused = match outcome {
        Outcome::Blank | Outcome::CodeSent => None,
        Outcome::NotAdmin => Some((
            "not-admin",
            "This account is not an administrator's.".to_owned(),
        )),
        Outcome::Refused { message, .. } => Some(("refused", message)),
        Outcome::Failed => Some((
            "failed",
            "Signing in is not possible right now. Try again in a moment.".to_owned(),
        )),
        Outcome::Expired => Some(("expired", "This took too long. Start again.".to_owned())),
    };
    // Where the code was mailed: said as done when it just was, as a
    // reminder after that.
    let (mailed_class, mailed_mark) = if code_sent {
        ("notice notice-done", "code-sent")
    } else {
        ("text-sm text-ink-muted", "code-asked")
    };

    Ok(view! {
        (status)
        <main class="mx-auto max-w-sm px-4 py-16">
            <p class="inline-flex items-baseline gap-2">
                <span class="font-serif text-xl font-normal text-tomato">"imkitchen"</span>
                <span class="text-xs font-semibold text-ink-muted">"admin"</span>
            </p>
            <h1 class="h1 mt-8">"Sign in"</h1>
            <form class="card mt-6 grid gap-4 p-5" method="post" action=(href!(submit))>
                if let Some((what, message)) = refused {
                    <p
                        class="notice notice-error"
                        role="alert"
                        data-sign-in=(what)
                    >
                        (message)
                    </p>
                }
                if asks_code {
                    <p class=(mailed_class) role=(code_sent.then_some("status")) data-sign-in=(mailed_mark)>
                        "A code was mailed to " (email.as_str()) ". Type it below."
                    </p>
                    <div>
                        <label class="label" for="sign-in-code">"Code"</label>
                        <input
                            id="sign-in-code"
                            class="input"
                            type="text"
                            name="code"
                            inputmode="numeric"
                            autocomplete="one-time-code"
                            autofocus=""
                            required=""
                        >
                    </div>
                    <button class="btn w-full" type="submit">"Sign in"</button>
                    // Posts without the code: the field is not asked for then.
                    <button
                        class="btn btn-quiet w-full"
                        type="submit"
                        name="again"
                        value="1"
                        formnovalidate=""
                    >
                        "Mail me another code"
                    </button>
                    // The form again, from its start.
                    <a class="btn btn-quiet w-full" href=(href!(sign_in))>"Use another address"</a>
                } else {
                    <div>
                        <label class="label" for="sign-in-email">"Email"</label>
                        <input
                            id="sign-in-email"
                            class="input"
                            type="email"
                            name="email"
                            value=(email.as_str())
                            autocomplete="username"
                            required=""
                        >
                    </div>
                    <div>
                        <label class="label" for="sign-in-password">"Password"</label>
                        <input
                            id="sign-in-password"
                            class="input"
                            type="password"
                            name="password"
                            autocomplete="current-password"
                            required=""
                        >
                    </div>
                    <button class="btn w-full" type="submit">"Sign in"</button>
                }
            </form>
        </main>
    })
}
