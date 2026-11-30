//! `/settings`: how the list of who reads the page is generated, the
//! language they read, the tutorial, and their account: the name it shows,
//! its password, the devices it is signed in on, and deleting it.
//!
//! Each part is a form of its own, posted to an address of its own under
//! `/settings` and saved as a whole by a command of the api's. What the api
//! refuses is said in the part it was asked of, the others as they stand.
//!
//! The settings are read from the store of app, which follows them: what
//! is set here is set on every device the user signs in on, the language
//! among it ([`super::signed_in_only`] reads every page in it). The account
//! is the api's alone: its name comes with who the session signs in, and
//! its devices are asked of the api each time the page is read.
//!
//! Changing the list or the language is the third step of the tutorial
//! ([`tutorial`]), which is skipped and started over from here too.

use imkitchen_aggregates::tutorial::Step;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use timada_core::unix_now;
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{content::Form, error::see_other, href, page, query_params},
    view::{View, component, view},
};

use super::recipes::_form::Number;
use super::{Failure, account, asking, failed, fresh, home, signed_out, spoken, tutorial};
use crate::api::CommandError;
use crate::app::{api, db, events, language, t};
use crate::settings::{SOURCES, Settings};

/// A part of the settings: what one form sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    List,
    Language,
    Tutorial,
    Name,
    Password,
    Sessions,
    Device,
    Deletion,
}

impl Part {
    /// What the address of the page says once it was set.
    fn word(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Language => "language",
            Self::Tutorial => "tutorial",
            Self::Name => "name",
            Self::Password => "password",
            Self::Sessions => "sessions",
            Self::Device => "device",
            Self::Deletion => "deletion",
        }
    }
}

#[query_params]
struct Query {
    /// The part that was just set.
    done: Option<String>,
}

/// The settings of who reads the page, as the commands they handed the api
/// left them.
pub(crate) async fn standing(cx: &Cx) -> Result<Settings> {
    let (db, user_id) = (db(cx), account(cx).id.as_str());
    fresh(
        cx,
        crate::settings::of(events(cx), db, user_id),
        crate::settings::row_of(db, user_id),
    )
    .await
}

/// Waits for the step of the tutorial the settings do when the api left
/// them other than they were (`before`, read before the form was handed to
/// it): saved as they stood, they write nothing, and do no step.
async fn step_noted(cx: &Cx, before: Option<Settings>) {
    let Ok(after) = standing(cx).await else {
        return;
    };
    if before.is_some_and(|before| before != after) {
        tutorial::noted(cx, Step::Settings).await;
    }
}

/// How a form that was posted went, when it did not send the browser on.
#[derive(Default)]
struct Again {
    /// The part the api refused, and why.
    failure: Option<(Part, Failure)>,
    /// What was typed of the list, and of the name, when it was refused.
    list: Option<ListForm>,
    name: Option<String>,
}

/// Sends the browser back to the settings once `part` is set, saying so;
/// or says what the api refused of it.
fn set(cx: &Cx, part: Part, done: Result<(), CommandError>) -> Result<Failure> {
    match done {
        Ok(()) => {
            let then = href!(show).query([("done", part.word())]).resolve(cx);
            Err(see_other(then).into())
        }
        Err(err) => Failure::of(cx, err),
    }
}

#[page(with(Metadata::new().title(t!(settings_meta_title))))]
pub async fn show(cx: &Cx) -> Result<impl View> {
    Ok(view! { content(again: Again::default()) })
}

/// What the form of the list posts.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ListForm {
    servings: String,
    meals: String,
    sources: String,
}

/// The body of `PUT /v1/settings/list`: a number the api cannot read as
/// one is sent as it was typed, for the api to refuse.
#[derive(Serialize)]
struct ListBody<'a> {
    servings: Option<Number<'a>>,
    meals: Option<Number<'a>>,
    sources: &'a str,
}

#[page(POST "./list", with(Metadata::new().title(t!(settings_meta_title))))]
async fn set_list(cx: &Cx, Form(posted): Form<ListForm>) -> Result<impl View> {
    let language = language(cx);
    let body = ListBody {
        servings: Number::whole(&posted.servings),
        meals: Number::whole(&posted.meals),
        sources: &posted.sources,
    };
    let before = standing(cx).await.ok();
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["settings", "list"],
            Some(&body),
        )
        .await;
    if done.is_ok() {
        step_noted(cx, before).await;
    }
    let failure = set(cx, Part::List, done)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::List, failure)),
            list: Some(posted),
            ..Again::default()
        })
    })
}

/// What the form of the language posts: nothing for the language of the
/// device.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LanguageForm {
    language: Option<String>,
}

/// The body of `PUT /v1/settings/language`.
#[derive(Serialize)]
struct LanguageBody<'a> {
    language: Option<&'a str>,
}

#[page(POST "./language", with(Metadata::new().title(t!(settings_meta_title))))]
async fn set_language(cx: &Cx, Form(posted): Form<LanguageForm>) -> Result<impl View> {
    let language = language(cx);
    let body = LanguageBody {
        language: posted.language.as_deref().filter(|tag| !tag.is_empty()),
    };
    let before = standing(cx).await.ok();
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["settings", "language"],
            Some(&body),
        )
        .await;
    if done.is_ok() {
        // The page the browser is sent to is read in it.
        step_noted(cx, before).await;
    }
    let failure = set(cx, Part::Language, done)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Language, failure)),
            ..Again::default()
        })
    })
}

/// Skips the tutorial, on every device: the steps done stay done.
#[page(POST "./tutorial/skip", with(Metadata::new().title(t!(settings_meta_title))))]
async fn skip_tutorial(cx: &Cx) -> Result<impl View> {
    let failure = set(cx, Part::Tutorial, tutorial::skipped(cx).await)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Tutorial, failure)),
            ..Again::default()
        })
    })
}

/// Starts the tutorial over, on every device, and sends the browser to the
/// home, where its first step is.
#[page(POST "./tutorial/restart", with(Metadata::new().title(t!(settings_meta_title))))]
async fn restart_tutorial(cx: &Cx) -> Result<impl View> {
    let failure = match tutorial::restarted(cx).await {
        Ok(()) => return Err(see_other(href!(home).resolve(cx)).into()),
        Err(err) => Failure::of(cx, err)?,
    };

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Tutorial, failure)),
            ..Again::default()
        })
    })
}

/// What the form of the name posts, and the body of
/// `PUT /v1/account/profile`.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct NameForm {
    name: String,
}

#[page(POST "./name", with(Metadata::new().title(t!(settings_meta_title))))]
async fn set_name(cx: &Cx, Form(posted): Form<NameForm>) -> Result<impl View> {
    let language = language(cx);
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["account", "profile"],
            Some(&posted),
        )
        .await;
    let failure = set(cx, Part::Name, done)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Name, failure)),
            name: Some(posted.name),
            ..Again::default()
        })
    })
}

/// What the form of the password posts, and the body of
/// `PUT /v1/account/password`.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct PasswordForm {
    current_password: String,
    password: String,
}

#[page(POST "./password", with(Metadata::new().title(t!(settings_meta_title))))]
async fn set_password(cx: &Cx, Form(posted): Form<PasswordForm>) -> Result<impl View> {
    let language = language(cx);
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::PUT,
            &["account", "password"],
            Some(&posted),
        )
        .await;
    let failure = set(cx, Part::Password, done)?;

    // Neither password is typed back.
    Ok(view! {
        content(again: Again {
            failure: Some((Part::Password, failure)),
            ..Again::default()
        })
    })
}

/// Ends every other session of who reads the page: this one stays.
#[page(POST "./sign-out-everywhere", with(Metadata::new().title(t!(settings_meta_title))))]
async fn sign_out_everywhere(cx: &Cx) -> Result<impl View> {
    let language = language(cx);
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["account", "sign-out-everywhere"],
            None::<&()>,
        )
        .await;
    let failure = set(cx, Part::Sessions, done)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Sessions, failure)),
            ..Again::default()
        })
    })
}

/// What the form of a device posts: the session to end.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct DeviceForm {
    id: String,
}

/// Signs one device of who reads the page out.
#[page(POST "./sessions/end", with(Metadata::new().title(t!(settings_meta_title))))]
async fn sign_out_device(cx: &Cx, Form(posted): Form<DeviceForm>) -> Result<impl View> {
    let language = language(cx);
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::DELETE,
            &["account", "sessions", &posted.id],
            None::<&()>,
        )
        .await;
    let failure = set(cx, Part::Device, done)?;

    Ok(view! {
        content(again: Again {
            failure: Some((Part::Device, failure)),
            ..Again::default()
        })
    })
}

/// What the form that deletes the account posts, and the body of
/// `POST /v1/account/delete`.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct DeletionForm {
    password: String,
}

/// Deletes the account of who reads the page: the browser keeps nothing of
/// it, and is sent to the main domain.
#[page(POST "./delete", with(Metadata::new().title(t!(settings_meta_title))))]
async fn delete_account(cx: &Cx, Form(posted): Form<DeletionForm>) -> Result<impl View> {
    let language = language(cx);
    let done = api(cx)
        .command(
            asking(cx, &language),
            Method::POST,
            &["account", "delete"],
            Some(&posted),
        )
        .await;
    let failure = match done {
        Ok(()) => return Err(signed_out(cx)),
        Err(err) => Failure::of(cx, err)?,
    };

    // The password is not typed back.
    Ok(view! {
        content(again: Again {
            failure: Some((Part::Deletion, failure)),
            ..Again::default()
        })
    })
}

/// A device the account is signed in on, as `GET /v1/account/sessions`
/// answers it.
#[derive(Debug, Deserialize)]
struct Device {
    id: String,
    app: Option<String>,
    system: Option<String>,
    /// Unix seconds, exact to the day.
    last_used_at: u64,
    current: bool,
}

/// What `GET /v1/account/sessions` answers.
#[derive(Deserialize)]
struct Devices {
    sessions: Vec<Device>,
}

/// A device as the page shows it.
struct Shown {
    id: String,
    /// What it named itself as, when it did.
    name: Option<String>,
    /// How many days ago it was last used.
    days: u64,
    current: bool,
}

/// The devices of who reads the page, as the api holds them: `None` when
/// it cannot be asked, and the page is shown without them.
async fn devices(cx: &Cx) -> Result<Option<Vec<Shown>>> {
    let language = language(cx);
    let asked = api(cx)
        .read::<Devices>(asking(cx, &language), &["account", "sessions"])
        .await;
    let devices = match asked {
        Ok(devices) => devices.sessions,
        Err(err) => {
            Failure::of(cx, err)?;
            return Ok(None);
        }
    };
    let now = unix_now();
    let shown = devices.into_iter().map(|device| Shown {
        id: device.id,
        name: match (device.app, device.system) {
            (Some(app), Some(system)) => Some(format!("{app} · {system}")),
            (name, None) | (None, name) => name,
        },
        days: now.saturating_sub(device.last_used_at) / (24 * 3600),
        current: device.current,
    });
    Ok(Some(shown.collect()))
}

/// A language as its own speakers name it.
fn named(tag: &str) -> &str {
    match tag {
        "en" => "English",
        "fr" => "Français",
        tag => tag,
    }
}

/// The settings and the account, each part with its form: as they stand,
/// or as `again` says the form that was just posted went.
#[component]
async fn content(cx: &Cx, again: Again) -> Result<impl View> {
    let Again {
        failure,
        list,
        name,
    } = again;
    let settings = standing(cx).await?;
    let done = query_params::<Query>(cx)
        .ok()
        .and_then(|query| query.done.clone())
        // What a form that was just refused says replaces it.
        .filter(|_| failure.is_none());
    let done = |part: Part| done.as_deref() == Some(part.word());
    let (list_done, language_done, tutorial_done, name_done, password_done, sessions_done) = (
        done(Part::List),
        done(Part::Language),
        done(Part::Tutorial),
        done(Part::Name),
        done(Part::Password),
        done(Part::Sessions),
    );
    let device_done = done(Part::Device);

    let refused_part = failure.as_ref().map(|(part, _)| *part);
    let refused = |part: Part, field: &str| {
        let (_, failure) = failure.as_ref().filter(|(refused, _)| *refused == part)?;
        failure.field(field)
    };
    let servings_refused = refused(Part::List, "servings");
    let meals_refused = refused(Part::List, "meals");
    let sources_refused = refused(Part::List, "sources");
    let language_refused = refused(Part::Language, "language");
    let name_refused = refused(Part::Name, "name");
    let current_refused = refused(Part::Password, "current_password");
    let password_refused = refused(Part::Password, "password");
    let deletion_refused = refused(Part::Deletion, "password");
    let mut failure = failure.map(|(_, failure)| failure);
    let mut failure_of = |part: Part| failure.take_if(|_| refused_part == Some(part));
    let (list_failure, language_failure, tutorial_failure) = (
        failure_of(Part::List),
        failure_of(Part::Language),
        failure_of(Part::Tutorial),
    );
    let (name_failure, password_failure, sessions_failure) = (
        failure_of(Part::Name),
        failure_of(Part::Password),
        failure_of(Part::Sessions),
    );
    let (device_failure, deletion_failure) = (failure_of(Part::Device), failure_of(Part::Deletion));

    let list = list.unwrap_or_else(|| ListForm {
        servings: settings.servings.to_string(),
        meals: settings.meals.to_string(),
        sources: settings.sources.clone(),
    });
    let sources = [
        (SOURCES[0], t!(settings_sources_plats_and_recipes)),
        (SOURCES[1], t!(settings_sources_plats)),
        (SOURCES[2], t!(settings_sources_recipes)),
    ]
    .map(|(word, name)| (word, name, list.sources == word));
    // A language app does not speak is one that was not chosen.
    let chosen = settings.language.filter(|tag| spoken(tag).is_some());
    let languages: Vec<(String, bool)> = t::locales()
        .iter()
        .map(|locale| locale.id().to_string())
        .map(|tag| {
            let selected = chosen.as_deref() == Some(tag.as_str());
            (tag, selected)
        })
        .collect();
    let of_the_device = chosen.is_none();
    let progress = tutorial::progress(cx).await?;
    let completed = progress.completed();
    let (state, progress_said, under_way) = match progress.current() {
        _ if completed => ("completed", t!(settings_tutorial_completed), false),
        Some(step) => (
            "under_way",
            t!(settings_tutorial_at, number: tutorial::number(step), total: Step::ALL.len()),
            true,
        ),
        None => ("skipped", t!(settings_tutorial_skipped), false),
    };
    // What there is to start over: a step done, or a tutorial skipped.
    let restartable = progress.skipped || !progress.done.is_empty();
    let name = name.unwrap_or_else(|| account(cx).name.clone());
    let email = account(cx).email.clone();
    let devices = devices(cx).await?;
    // Nothing to sign out elsewhere when this device is known to be alone.
    let elsewhere = devices
        .as_ref()
        .is_none_or(|devices| devices.iter().any(|device| !device.current));

    let invalid = |refused: &Option<String>| refused.is_some().then_some("true");
    let section = "mt-10 border-t border-line pt-2";

    Ok(view! {
        <main class="page">
            <h1 class="h1">(t!(settings_title))</h1>

            <section class=(section) data-part="list">
                <h2 class="h2 mt-10">(t!(settings_list))</h2>
                <p class="small mt-1">(t!(settings_list_hint))</p>
                <form class="mt-6 grid gap-5" method="post" action=(href!(set_list))>
                    if list_done {
                        <p class="notice notice-done" role="status" data-done="list">(t!(settings_saved))</p>
                    }
                    failed(failure: list_failure)
                    <div class="grid grid-cols-2 gap-3">
                        <div>
                            <label class="label" for="settings-servings">(t!(settings_servings))</label>
                            <input
                                id="settings-servings"
                                class="input"
                                type="number"
                                name="servings"
                                value=(list.servings)
                                min="1"
                                inputmode="numeric"
                                aria-invalid=(invalid(&servings_refused))
                                required=""
                            >
                            if let Some(message) = servings_refused {
                                <p class="field-error" data-field="servings">(message)</p>
                            }
                        </div>
                        <div>
                            <label class="label" for="settings-meals">(t!(settings_meals))</label>
                            <input
                                id="settings-meals"
                                class="input"
                                type="number"
                                name="meals"
                                value=(list.meals)
                                min="1"
                                inputmode="numeric"
                                aria-invalid=(invalid(&meals_refused))
                                required=""
                            >
                            if let Some(message) = meals_refused {
                                <p class="field-error" data-field="meals">(message)</p>
                            }
                        </div>
                    </div>
                    <fieldset>
                        <legend class="label">(t!(settings_sources))</legend>
                        <div class="mt-2 grid gap-2">
                            for (word, name, checked) in sources {
                                <label class="flex items-center gap-2">
                                    <input
                                        type="radio"
                                        name="sources"
                                        value=(word)
                                        checked=(checked.then_some(""))
                                    >
                                    (name)
                                </label>
                            }
                        </div>
                        if let Some(message) = sources_refused {
                            <p class="field-error" data-field="sources">(message)</p>
                        }
                    </fieldset>
                    <div>
                        <button class="btn" type="submit">(t!(settings_save))</button>
                    </div>
                </form>
            </section>

            <section class=(section) data-part="language">
                <h2 class="h2 mt-10">(t!(settings_language))</h2>
                <p class="small mt-1">(t!(settings_language_hint))</p>
                <form class="mt-6 grid gap-5" method="post" action=(href!(set_language))>
                    if language_done {
                        <p class="notice notice-done" role="status" data-done="language">(t!(settings_saved))</p>
                    }
                    failed(failure: language_failure)
                    <div>
                        <label class="label" for="settings-language">(t!(settings_language))</label>
                        <select
                            id="settings-language"
                            class="input"
                            name="language"
                            aria-invalid=(invalid(&language_refused))
                        >
                            <option value="" selected=(of_the_device.then_some(""))>
                                (t!(settings_language_device))
                            </option>
                            for (tag, selected) in languages {
                                <option
                                    value=(tag.as_str())
                                    lang=(tag.as_str())
                                    selected=(selected.then_some(""))
                                >
                                    (named(&tag).to_owned())
                                </option>
                            }
                        </select>
                        if let Some(message) = language_refused {
                            <p class="field-error" data-field="language">(message)</p>
                        }
                    </div>
                    <div>
                        <button class="btn" type="submit">(t!(settings_save))</button>
                    </div>
                </form>
            </section>

            <section class=(section) data-part="tutorial" data-state=(state)>
                <h2 class="h2 mt-10">(t!(settings_tutorial))</h2>
                <p class="small mt-1">
                    (progress_said)
                    if under_way {
                        " "
                        <a class="link" href=(href!(home))>(t!(settings_tutorial_continue))</a>
                    }
                </p>
                <div class="mt-6 grid gap-5">
                    if tutorial_done {
                        <p class="notice notice-done" role="status" data-done="tutorial">
                            (t!(settings_tutorial_skipped_now))
                        </p>
                    }
                    failed(failure: tutorial_failure)
                    <div class="flex flex-wrap gap-3">
                        if under_way {
                            <form method="post" action=(href!(skip_tutorial))>
                                <button class="btn btn-quiet" type="submit">
                                    (t!(tutorial_skip))
                                </button>
                            </form>
                        }
                        if restartable {
                            <form method="post" action=(href!(restart_tutorial))>
                                <button class="btn btn-quiet" type="submit">
                                    (t!(settings_tutorial_restart))
                                </button>
                            </form>
                        }
                    </div>
                </div>
            </section>

            <section class=(section) data-part="account">
                <h2 class="h2 mt-10">(t!(settings_account))</h2>
                <p class="small mt-1" data-account=(email.as_str())>
                    (t!(settings_account_email, email: email.as_str()))
                </p>
                <form class="mt-6 grid gap-5" method="post" action=(href!(set_name))>
                    if name_done {
                        <p class="notice notice-done" role="status" data-done="name">(t!(settings_saved))</p>
                    }
                    failed(failure: name_failure)
                    <div>
                        <label class="label" for="settings-name">(t!(settings_name))</label>
                        <input
                            id="settings-name"
                            class="input"
                            type="text"
                            name="name"
                            value=(name)
                            autocomplete="name"
                            aria-invalid=(invalid(&name_refused))
                            required=""
                        >
                        if let Some(message) = name_refused {
                            <p class="field-error" data-field="name">(message)</p>
                        }
                    </div>
                    <div>
                        <button class="btn" type="submit">(t!(settings_name_save))</button>
                    </div>
                </form>

                <h3 class="mt-10 font-serif text-lg font-semibold">(t!(settings_password))</h3>
                <p class="small mt-1">(t!(settings_password_hint))</p>
                <form class="mt-4 grid gap-5" method="post" action=(href!(set_password))>
                    if password_done {
                        <p class="notice notice-done" role="status" data-done="password">
                            (t!(settings_password_changed))
                        </p>
                    }
                    failed(failure: password_failure)
                    <div>
                        <label class="label" for="settings-current-password">
                            (t!(settings_current_password))
                        </label>
                        <input
                            id="settings-current-password"
                            class="input"
                            type="password"
                            name="current_password"
                            autocomplete="current-password"
                            aria-invalid=(invalid(&current_refused))
                            required=""
                        >
                        if let Some(message) = current_refused {
                            <p class="field-error" data-field="current_password">(message)</p>
                        }
                    </div>
                    <div>
                        <label class="label" for="settings-new-password">
                            (t!(settings_new_password))
                        </label>
                        <input
                            id="settings-new-password"
                            class="input"
                            type="password"
                            name="password"
                            autocomplete="new-password"
                            aria-invalid=(invalid(&password_refused))
                            required=""
                        >
                        if let Some(message) = password_refused {
                            <p class="field-error" data-field="password">(message)</p>
                        }
                    </div>
                    <div>
                        <button class="btn" type="submit">(t!(settings_password_save))</button>
                    </div>
                </form>

                <h3 class="mt-10 font-serif text-lg font-semibold">(t!(settings_sessions))</h3>
                <p class="small mt-1">(t!(settings_sessions_hint))</p>
                <div class="mt-4 grid gap-5">
                    if device_done {
                        <p class="notice notice-done" role="status" data-done="device">
                            (t!(settings_device_ended))
                        </p>
                    }
                    failed(failure: device_failure)
                    if let Some(devices) = devices {
                        <ul class="divide-y divide-line border-y border-line">
                            for device in devices {
                                <li
                                    class="flex flex-wrap items-center justify-between gap-3 py-3"
                                    data-device=(device.id.as_str())
                                    data-current=(device.current.then_some("true"))
                                >
                                    <div class="min-w-0">
                                        <p class="font-semibold" data-device-name=(device.name.as_deref())>
                                            if let Some(name) = device.name.as_deref() {
                                                (name.to_owned())
                                            } else {
                                                (t!(settings_device_unknown))
                                            }
                                        </p>
                                        <p class="small" data-days=(device.days)>
                                            if device.current {
                                                (t!(settings_device_current))
                                            } else {
                                                (t!(settings_device_used, days: device.days))
                                            }
                                        </p>
                                    </div>
                                    if !device.current {
                                        <form method="post" action=(href!(sign_out_device))>
                                            <input type="hidden" name="id" value=(device.id.as_str())>
                                            <button class="btn btn-quiet btn-sm" type="submit">
                                                (t!(settings_device_end))
                                            </button>
                                        </form>
                                    }
                                </li>
                            }
                        </ul>
                    }
                </div>
                <form class="mt-4 grid gap-5" method="post" action=(href!(sign_out_everywhere))>
                    if sessions_done {
                        <p class="notice notice-done" role="status" data-done="sessions">
                            (t!(settings_sessions_ended))
                        </p>
                    }
                    failed(failure: sessions_failure)
                    if elsewhere {
                        <div>
                            <button class="btn btn-quiet" type="submit">
                                (t!(settings_sessions_end))
                            </button>
                        </div>
                    }
                </form>
            </section>

            <section class=(section) data-part="deletion">
                <h2 class="h2 mt-10">(t!(settings_deletion))</h2>
                <p class="small mt-1">(t!(settings_deletion_hint))</p>
                <form class="mt-6 grid gap-5" method="post" action=(href!(delete_account))>
                    failed(failure: deletion_failure)
                    <div>
                        <label class="label" for="settings-deletion-password">
                            (t!(settings_deletion_password))
                        </label>
                        <input
                            id="settings-deletion-password"
                            class="input"
                            type="password"
                            name="password"
                            autocomplete="current-password"
                            aria-invalid=(invalid(&deletion_refused))
                            required=""
                        >
                        if let Some(message) = deletion_refused {
                            <p class="field-error" data-field="password">(message)</p>
                        }
                    </div>
                    <div>
                        <button class="btn btn-danger" type="submit">(t!(settings_deletion_confirm))</button>
                    </div>
                </form>
            </section>
        </main>
    })
}
