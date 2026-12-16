//! `/auth`: what app shows a visitor who is not signed in, and where a
//! session starts and ends. `/auth/sign-in`, `/auth/register` and
//! `/auth/password-reset` are the three pages, `POST /auth/sign-out` ends
//! the session.
//!
//! Everything a visitor is shown is under this one prefix: it is what the
//! gateway in front of imkitchen routes to app whether the browser keeps
//! the marker of a session or not. The pages lead back to the public ones,
//! which are www's.
//!
//! Signing in is the api's: the form posts an address and its password,
//! and the api opens a session. No code is mailed for it, but to an
//! administrator, whom the api asks one as it does to create an account.
//!
//! Registering is the api's too, in two steps: the form posts an address
//! and a password, the api mails a code to the address, and the same again
//! with the code opens a session. Who forgot their password sets a new one
//! the same way: the address and the new password, then the code.
//!
//! The page that asks the code asks nothing else. What was typed before it
//! stays with the browser meanwhile, in a private cookie
//! ([`session::Pending`]), and is handed to the api again with the code:
//! the password is never written back into a page. From that page a
//! visitor has another code mailed, or goes back to correct the address.
//!
//! What the api refuses is said as it words it, in the language the page
//! is read in, a field that is not valid under the field.

pub mod password_reset;
pub mod register;
pub mod sign_in;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    l10n::Translation,
    router::{
        Slot, StatusCode, error::see_other, header::USER_AGENT, href, layout, request::headers,
        route,
    },
    view::{View, component, view},
};

use super::{_signed_in, api, language, public, t};
use crate::api::{CommandError, Credentials, Refusal, Reset, SignIn};
use crate::session::{self, Kept, Pending};

/// How the api refuses to mail a code so soon after another.
const CODE_RECENTLY_SENT: &str = "code_recently_sent";

/// What the three forms post: the address and the password first; from the
/// page that asks the code, the code alone, or the wish for another.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Posted {
    email: String,
    password: String,
    code: String,
    /// Set by the button that has another code mailed.
    again: String,
}

/// Which of the three a form does.
pub(crate) use crate::session::Form as Doing;

/// How a page stands with who fills its form.
pub(crate) enum Outcome {
    /// Nothing was posted yet.
    Blank,
    /// The api took the address and the password, and a code is on its way.
    CodeSent,
    /// The api refused, as it says.
    Refused(Refusal),
    /// The api could not be asked.
    Failed,
    /// A code was typed for a form the browser keeps no more: it took
    /// longer than a code lasts. The form starts over.
    Expired,
}

/// A form as it is shown again: what was typed of it, and how it went.
pub(crate) struct Filled {
    email: String,
    /// Whether the page asks the code, and nothing else: once one was
    /// mailed, and again when it was wrong.
    pub(crate) asks_code: bool,
    outcome: Outcome,
}

impl Filled {
    pub(crate) fn blank() -> Self {
        Self {
            email: String::new(),
            asks_code: false,
            outcome: Outcome::Blank,
        }
    }
}

/// Sends a browser that is signed in already to the kitchen: it has nothing
/// to do on these pages. A session the api ended is found out there.
pub(crate) fn visitors_only(cx: &Cx) -> Result<()> {
    if session::kept(cx).is_some() {
        return Err(see_other(href!(_signed_in::kitchen::show).resolve(cx)).into());
    }
    Ok(())
}

/// Hands what a form posted to the api. A session opened is kept on the
/// browser, which is sent to the kitchen; anything else is the form again.
pub(crate) async fn attempt(cx: &Cx, doing: Doing, posted: Posted) -> Result<Filled> {
    // The page that asks the code has no field for the address: what it
    // posts goes with what the browser kept of the form before it.
    let from_code = posted.email.trim().is_empty();
    let (email, password, code) = if from_code {
        let kept = session::pending(cx).filter(|pending| pending.form == doing);
        let Some(kept) = kept else {
            return Ok(Filled {
                email: String::new(),
                asks_code: false,
                outcome: Outcome::Expired,
            });
        };
        let code = posted
            .again
            .is_empty()
            .then(|| posted.code.trim().to_owned());
        (kept.email, kept.password, code)
    } else {
        (posted.email.trim().to_owned(), posted.password, None)
    };
    let pending = Pending {
        form: doing,
        email: email.clone(),
        password: password.clone(),
    };
    let user_agent = headers(cx)
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok());
    let language = language(cx);
    let asked = match doing {
        Doing::SigningIn | Doing::Registering => {
            let credentials = Credentials {
                email: email.clone(),
                password,
                code,
            };
            if doing == Doing::SigningIn {
                api(cx).sign_in(&credentials, user_agent, &language).await
            } else {
                api(cx).register(&credentials, user_agent, &language).await
            }
        }
        Doing::Resetting => {
            let reset = Reset {
                email: email.clone(),
                password: Some(password),
                code,
            };
            api(cx).reset_password(&reset, user_agent, &language).await
        }
    };

    let outcome = match asked {
        Ok(SignIn::Done(opened)) => {
            session::forget_pending(cx);
            session::keep(
                cx,
                Kept {
                    token: opened.token,
                    expires_at: opened.expires_at,
                },
            )?;
            return Err(see_other(href!(_signed_in::kitchen::show).resolve(cx)).into());
        }
        Ok(SignIn::CodeSent) => Outcome::CodeSent,
        Err(CommandError::Refused(refusal)) => Outcome::Refused(refusal),
        Err(CommandError::Unreachable(err)) => {
            tracing::warn!(err = format!("{err:#}"), "a form was not handed to the api");
            Outcome::Failed
        }
    };
    let asks_code = match &outcome {
        Outcome::CodeSent => true,
        // A code asked for again too soon: the one mailed before is still
        // the one to type.
        Outcome::Refused(refusal) if refusal.code == CODE_RECENTLY_SENT => true,
        // What the api says of the address or of the password is corrected
        // where they are typed.
        Outcome::Refused(refusal) => {
            from_code && refusal.field("email").is_none() && refusal.field("password").is_none()
        }
        Outcome::Failed => from_code,
        Outcome::Blank | Outcome::Expired => false,
    };
    if asks_code {
        if !from_code {
            session::keep_pending(cx, pending)?;
        }
    } else if from_code {
        session::forget_pending(cx);
    }

    Ok(Filled {
        email,
        asks_code,
        outcome,
    })
}

/// Ends the session of the browser, at the api and on it, and sends it to
/// the main domain: with the marker gone, what the gateway serves there is
/// www. Whoever asks is signed out, the api answering or not: a session it
/// could not be told to end lasts until it expires, with nothing left that
/// opens it.
#[route(POST "./sign-out")]
pub(crate) async fn sign_out(cx: &Cx) -> Result<()> {
    if let Some(kept) = session::kept(cx)
        && let Err(err) = api(cx).sign_out(&kept.token).await
    {
        tracing::warn!(err = format!("{err:#}"), "a session was not ended");
    }
    Err(_signed_in::signed_out(cx))
}

#[layout]
async fn visitor(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        // Shapes of colour behind the name and the title, cut at the edge
        // of the page: they say nothing.
        <div class="relative isolate flex min-h-dvh flex-col overflow-hidden">
            <div class="blob -top-16 -right-20 -z-10 h-64 w-72" aria-hidden="true"></div>
            <div class="blob blob-lilac top-36 -left-16 -z-10 size-40" aria-hidden="true"></div>
            <div class="blob blob-sun top-48 right-16 -z-10 size-13" aria-hidden="true"></div>
            // On a phone the form sits at the bottom, under the thumb.
            <main class="mx-auto flex w-full max-w-md flex-1 flex-col px-5 pt-6 pb-8">
                <p class="brand">
                    <a href=(public(cx, "")) aria-label=(t!(public_about))>"imkitchen"</a>
                </p>
                // Room for the shapes above the title.
                <div class="h-40 shrink-0 sm:h-32" aria-hidden="true"></div>
                <div class="mt-auto sm:mt-0">(slot)</div>
                <nav
                    class="mt-8 flex justify-center gap-5 text-sm text-ink-muted sm:mt-auto sm:pt-8"
                    aria-label=(t!(public_pages))
                >
                    <a class="hover:underline" href=(public(cx, "/help"))>(t!(public_help))</a>
                    <a class="hover:underline" href=(public(cx, "/terms"))>(t!(public_terms))</a>
                    <a class="hover:underline" href=(public(cx, "/privacy"))>(t!(public_privacy))</a>
                </nav>
            </main>
        </div>
    })
}

/// One of the three forms: its `title`, where it posts (`action`), what
/// its button says (`submit`), and the way to another (`other`, behind
/// `other_label`). The one that signs in leads to the one of a forgotten
/// password too. Once a code was mailed the page is another: the code, and
/// what goes with a code.
#[component]
pub(crate) async fn form(
    cx: &Cx,
    doing: Doing,
    filled: Filled,
    title: Translation<'static>,
    submit: Translation<'static>,
    action: String,
    other: String,
    other_label: Translation<'static>,
) -> Result<impl View> {
    let Filled {
        email,
        asks_code,
        outcome,
    } = filled;
    let status = match &outcome {
        Outcome::Blank | Outcome::CodeSent => StatusCode::OK,
        Outcome::Refused(refusal) => {
            StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::BAD_GATEWAY)
        }
        Outcome::Failed => StatusCode::SERVICE_UNAVAILABLE,
        Outcome::Expired => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let code_sent = matches!(outcome, Outcome::CodeSent);
    let failed = matches!(outcome, Outcome::Failed);
    let expired = matches!(outcome, Outcome::Expired);
    // What the api says of the whole, and of each field it names.
    let (refused, email_refused, password_refused, code_refused) = match outcome {
        Outcome::Refused(refusal) => (
            Some((refusal.code.clone(), refusal.message.clone())),
            refusal.field("email").map(str::to_owned),
            refusal.field("password").map(str::to_owned),
            refusal.field("code").map(str::to_owned),
        ),
        Outcome::Blank | Outcome::CodeSent | Outcome::Failed | Outcome::Expired => {
            (None, None, None, None)
        }
    };
    let password_autocomplete = match doing {
        Doing::SigningIn => "current-password",
        Doing::Registering | Doing::Resetting => "new-password",
    };
    let password_label = match doing {
        Doing::SigningIn | Doing::Registering => t!(auth_password),
        Doing::Resetting => t!(auth_new_password),
    };
    let resetting = doing == Doing::Resetting;
    // Where the code was mailed: said as done when it just was, as a
    // reminder after that.
    let (mailed_class, mailed_mark) = if code_sent {
        ("notice notice-done", "code-sent")
    } else {
        ("text-sm text-ink-muted", "code-asked")
    };
    let forgotten = (doing == Doing::SigningIn).then(|| {
        href!(password_reset::password_reset)
            .resolve(cx)
            .to_string()
    });
    Ok(view! {
        (status)
        <h1 class="h1">(title)</h1>
        <form class="mt-6 grid gap-4 rounded-lg bg-surface px-4 py-5 shadow-lg" method="post" action=(action.as_str())>
            if let Some((code, message)) = refused {
                <p
                    class="notice notice-error"
                    role="alert"
                    data-auth="refused"
                    data-code=(code)
                >
                    (message)
                </p>
            }
            if failed {
                <p
                    class="notice notice-error"
                    role="alert"
                    data-auth="failed"
                >
                    (t!(auth_failed))
                </p>
            }
            if expired {
                <p
                    class="notice notice-error"
                    role="alert"
                    data-auth="expired"
                >
                    (t!(auth_code_expired))
                </p>
            }
            if asks_code {
                <p class=(mailed_class) role=(code_sent.then_some("status")) data-auth=(mailed_mark)>
                    // A forgotten password does not say whether the address
                    // has an account.
                    if resetting {
                        (t!(password_reset_code_sent, email: email.as_str()))
                    } else {
                        (t!(auth_code_sent, email: email.as_str()))
                    }
                </p>
                <div>
                    <label class="label" for="auth-code">(t!(auth_code))</label>
                    <input
                        id="auth-code"
                        class="input"
                        type="text"
                        name="code"
                        inputmode="numeric"
                        autocomplete="one-time-code"
                        autofocus=""
                        aria-invalid=(code_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = code_refused {
                        <p class="field-error" data-field="code">(message)</p>
                    }
                </div>
                <button class="btn w-full" type="submit">(submit)</button>
                // Posts without the code: the field is not asked for then.
                <button
                    class="btn btn-quiet w-full"
                    type="submit"
                    name="again"
                    value="1"
                    formnovalidate=""
                >
                    (t!(auth_code_again))
                </button>
            } else {
                <div>
                    <label class="label" for="auth-email">(t!(auth_email))</label>
                    <input
                        id="auth-email"
                        class="input"
                        type="email"
                        name="email"
                        value=(email.as_str())
                        autocomplete="username"
                        aria-invalid=(email_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = email_refused {
                        <p class="field-error" data-field="email">(message)</p>
                    }
                </div>
                <div>
                    <label class="label" for="auth-password">(password_label)</label>
                    <input
                        id="auth-password"
                        class="input"
                        type="password"
                        name="password"
                        autocomplete=(password_autocomplete)
                        aria-invalid=(password_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = password_refused {
                        <p class="field-error" data-field="password">(message)</p>
                    }
                </div>
                <button class="btn w-full" type="submit">(submit)</button>
                if let Some(forgotten) = forgotten {
                    <p class="text-center text-sm">
                        <a class="link" href=(forgotten)>(t!(sign_in_to_password_reset))</a>
                    </p>
                }
            }
        </form>
        <p class="mt-6">
            if asks_code {
                // The form again, from its start.
                <a class="btn btn-quiet w-full" href=(action.as_str())>(t!(auth_code_other_address))</a>
            } else {
                <a class="btn btn-quiet w-full" href=(other)>(other_label)</a>
            }
        </p>
    })
}
