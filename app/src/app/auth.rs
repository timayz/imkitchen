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
//! Registering and signing in are the api's, and take the same two steps:
//! the form posts an address and its password, the api mails a code to the
//! address, and the same again with the code opens a session. The password
//! is asked for at both steps, as the api checks it at both, and is never
//! written back into the page. What the api refuses is said as it words it,
//! in the language the page is read in, a field that is not valid under
//! the field.
//!
//! Who forgot their password sets a new one the same way, the api's too:
//! the address alone has a code mailed to it, and the address again with
//! the code and a new password changes it and opens a session.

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
use crate::session::{self, Kept};

/// How the api refuses to mail a code so soon after another.
const CODE_RECENTLY_SENT: &str = "code_recently_sent";

/// What the three forms post.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Posted {
    email: String,
    password: String,
    code: String,
}

/// Which of the three a form does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Doing {
    SigningIn,
    Registering,
    /// Setting a new password: the address alone first, the password with
    /// the code.
    Resetting,
}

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
}

/// A form as it is shown again: what was typed of it, and how it went.
pub(crate) struct Filled {
    email: String,
    /// Whether the code is asked for: once one was mailed, and again when
    /// it was wrong. With it, the form of a forgotten password asks for
    /// the new one.
    asks_code: bool,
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
    let email = posted.email.trim().to_owned();
    let code = Some(posted.code.trim()).filter(|code| match doing {
        Doing::SigningIn | Doing::Registering => !code.is_empty(),
        // A new password is typed with the code only: without the code it
        // is the api's to refuse, not another code to mail.
        Doing::Resetting => !code.is_empty() || !posted.password.is_empty(),
    });
    let code = code.map(str::to_owned);
    let asked_code = code.is_some();
    let user_agent = headers(cx)
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok());
    let language = language(cx);
    let asked = match doing {
        Doing::SigningIn | Doing::Registering => {
            let credentials = Credentials {
                email: email.clone(),
                password: posted.password,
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
                password: asked_code.then_some(posted.password),
                code,
            };
            api(cx).reset_password(&reset, user_agent, &language).await
        }
    };

    let outcome = match asked {
        Ok(SignIn::Done(opened)) => {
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
    let asks_code = match outcome {
        Outcome::CodeSent => true,
        // A code asked for again too soon: the one mailed before is still
        // the one to type.
        Outcome::Refused(ref refusal) if refusal.code == CODE_RECENTLY_SENT => true,
        Outcome::Refused(_) | Outcome::Failed => asked_code,
        Outcome::Blank => false,
    };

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
/// password too.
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
    };
    let code_sent = matches!(outcome, Outcome::CodeSent);
    let failed = matches!(outcome, Outcome::Failed);
    // What the api says of the whole, and of each field it names.
    let (refused, email_refused, password_refused, code_refused) = match outcome {
        Outcome::Refused(refusal) => (
            Some((refusal.code.clone(), refusal.message.clone())),
            refusal.field("email").map(str::to_owned),
            refusal.field("password").map(str::to_owned),
            refusal.field("code").map(str::to_owned),
        ),
        Outcome::Blank | Outcome::CodeSent | Outcome::Failed => (None, None, None, None),
    };
    let password_autocomplete = match doing {
        Doing::SigningIn => "current-password",
        Doing::Registering | Doing::Resetting => "new-password",
    };
    // A new password is asked for with the code, not before.
    let asks_password = doing != Doing::Resetting || asks_code;
    let (password_label, code_sent_text) = match doing {
        Doing::SigningIn | Doing::Registering => (t!(auth_password), t!(auth_code_sent)),
        Doing::Resetting => (t!(auth_new_password), t!(password_reset_code_sent)),
    };
    let forgotten = (doing == Doing::SigningIn).then(|| {
        href!(password_reset::password_reset)
            .resolve(cx)
            .to_string()
    });
    Ok(view! {
        (status)
        <h1 class="h1">(title)</h1>
        <form class="mt-6 grid gap-4 rounded-lg bg-surface px-4 py-5 shadow-lg" method="post" action=(action)>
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
            if code_sent {
                <p
                    class="notice notice-done"
                    role="status"
                    data-auth="code-sent"
                >
                    (code_sent_text)
                </p>
            }
            <div>
                <label class="label" for="auth-email">(t!(auth_email))</label>
                <input
                    id="auth-email"
                    class="input"
                    type="email"
                    name="email"
                    value=(email)
                    autocomplete="username"
                    aria-invalid=(email_refused.is_some().then_some("true"))
                    required=""
                >
                if let Some(message) = email_refused {
                    <p class="field-error" data-field="email">(message)</p>
                }
            </div>
            if asks_password {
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
            }
            if asks_code {
                <div>
                    <label class="label" for="auth-code">(t!(auth_code))</label>
                    <input
                        id="auth-code"
                        class="input"
                        type="text"
                        name="code"
                        inputmode="numeric"
                        autocomplete="one-time-code"
                        aria-invalid=(code_refused.is_some().then_some("true"))
                        required=""
                    >
                    if let Some(message) = code_refused {
                        <p class="field-error" data-field="code">(message)</p>
                    }
                </div>
            }
            <button class="btn w-full" type="submit">(submit)</button>
            if let Some(forgotten) = forgotten {
                <p class="text-center text-sm">
                    <a class="link" href=(forgotten)>(t!(sign_in_to_password_reset))</a>
                </p>
            }
        </form>
        <p class="mt-6">
            <a class="btn btn-quiet w-full" href=(other)>(other_label)</a>
        </p>
    })
}
