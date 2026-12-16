//! app installed, and read without network: what a browser needs to put
//! app on a home screen or a desktop, and to show again what was read once
//! while the network is away. All of it is under `/_app`, which the gateway
//! routes to app whoever asks.
//!
//! - `GET /_app/manifest.webmanifest`: what app is called, the icons of the
//!   design and where it opens. Every page names it.
//! - `GET /_app/worker.js`: the service worker (`worker.js`), over the whole
//!   main domain. The assets are kept when it is installed. A page is asked
//!   of app first, and kept; the network away, or app, the copy is shown.
//!   The pictures of the recipes are kept as they are shown, and not asked
//!   for again.
//! - `GET /_app/offline`: what the worker shows for a page it has no copy
//!   of.
//!
//! The pages of a signed-in user register the worker ([`KEEP`], `keep.js`),
//! and tell it what else to keep with the page being read: a recipe, the
//! page it is cooked on.
//!
//! What the worker keeps is of one user: every page of theirs says whose it
//! is ([`READER`]). The worker drops everything when it sees them sign out,
//! when app or www answers a page that is nobody's (the session ended), and
//! when a page is someone else's; it then leaves the browser, until someone
//! signs in again. The main domain is www's for a visitor: the worker
//! answers nothing there.

use serde::Serialize;
use topcoat::{
    Error, Result,
    asset::{Asset, asset, asset_config},
    context::Cx,
    metadata::Metadata,
    router::{
        content::{Js, Json},
        header::{CACHE_CONTROL, CONTENT_TYPE, HeaderName, HeaderValue},
        href, page, route,
    },
    view::{View, view},
};

use crate::app::{_signed_in, STYLESHEET, api, auth, t};
use crate::assets;

/// What registers the worker, on the pages of a signed-in user.
pub const KEEP: Asset = asset!("./_installed/keep.js");

/// The header a page of a signed-in user says whose it is with: their id.
pub const READER: HeaderName = HeaderName::from_static(READER_NAME);

const READER_NAME: &str = "imkitchen-reader";

/// The header that lets a worker served under `/_app` answer for the whole
/// main domain.
const SERVICE_WORKER_ALLOWED: HeaderName = HeaderName::from_static("service-worker-allowed");

/// The worker, without what it is told of app.
const WORKER: &str = include_str!("./_installed/worker.js");

/// How a browser shows app once installed.
#[derive(Serialize)]
pub struct Manifest {
    id: &'static str,
    name: &'static str,
    short_name: &'static str,
    start_url: String,
    scope: &'static str,
    display: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme_color: Option<String>,
    icons: Vec<Icon>,
}

#[derive(Serialize)]
struct Icon {
    src: String,
    sizes: String,
    #[serde(rename = "type")]
    kind: &'static str,
    purpose: &'static str,
}

/// The web manifest. app opens on the kitchen, in a window of its own, drawn
/// on the ground while it does.
#[route(GET "./manifest.webmanifest")]
pub async fn manifest(cx: &Cx) -> Result<([(HeaderName, HeaderValue); 1], Json<Manifest>)> {
    let assets = asset_config(cx);
    let ground = imkitchen_design::web::ground();
    let icons = imkitchen_design::web::INSTALLED
        .into_iter()
        .map(|(_, icon, size, purpose)| Icon {
            src: assets.resolve(cx, icon),
            sizes: format!("{size}x{size}"),
            kind: "image/png",
            purpose,
        })
        .collect();

    Ok((
        [(
            CONTENT_TYPE,
            HeaderValue::from_static("application/manifest+json"),
        )],
        Json(Manifest {
            id: "/",
            name: "imkitchen",
            short_name: "imkitchen",
            start_url: href!(_signed_in::kitchen::show).resolve(cx).to_string(),
            scope: "/",
            display: "standalone",
            background_color: ground.clone(),
            theme_color: ground,
            icons,
        }),
    ))
}

/// What the worker is told of app: where its assets are and which to keep
/// at once, the page it shows without a copy, where the pictures are shown
/// from, how a page says whose it is and where a user signs out.
#[derive(Serialize)]
struct Told {
    /// The release of app: a new one installs the worker again, and reads
    /// the page it shows without a copy again.
    release: &'static str,
    assets_at: String,
    assets: Vec<String>,
    offline: String,
    pictures: String,
    reader: &'static str,
    sign_out: String,
}

/// The service worker: `worker.js`, after what it is told of app. A browser
/// asks for it again whenever it checks for a new one.
#[route(GET "./worker.js")]
pub async fn worker(cx: &Cx) -> Result<([(HeaderName, HeaderValue); 2], Js<String>)> {
    let assets = asset_config(cx);
    let design = imkitchen_design::web::files().map(|(_, _, asset)| asset);
    let kept = [
        STYLESHEET,
        KEEP,
        _signed_in::recipes::_cook::SCRIPT,
        _signed_in::groceries::SCRIPT,
        _signed_in::kitchen::SCRIPT,
    ]
    .into_iter()
    .chain(design)
    .map(|asset| assets.resolve(cx, asset))
    .collect();
    let told = Told {
        release: env!("CARGO_PKG_VERSION"),
        assets_at: format!("{}/", assets::PREFIX),
        assets: kept,
        offline: href!(offline).resolve(cx).to_string(),
        pictures: api(cx).pictures(),
        reader: READER_NAME,
        sign_out: href!(auth::sign_out).resolve(cx).to_string(),
    };
    // JSON is JavaScript, but for `</script>`, which no worker is read in.
    let told = serde_json::to_string(&told).map_err(|err| Error::from_anyhow(err.into()))?;

    Ok((
        [
            (SERVICE_WORKER_ALLOWED, HeaderValue::from_static("/")),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        Js(format!("const APP = {told};\n{WORKER}")),
    ))
}

/// What the worker shows for a page it has no copy of, the network away:
/// it is read from the worker, at the address that was asked for, so
/// trying again asks for that one.
#[page("./offline", with(Metadata::new().title(t!(offline_meta_title))))]
pub async fn offline(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <main class="page" data-offline-page="">
            <div class="state">
                <h1 class="state-title text-2xl">(t!(offline_title))</h1>
                <p class="state-text">(t!(offline_text))</p>
                <p class="mt-2 flex flex-wrap justify-center gap-3">
                    <a class="btn" href="">(t!(offline_again))</a>
                    <a class="btn btn-quiet" href=(href!(_signed_in::kitchen::show))>(t!(back_to_kitchen))</a>
                </p>
            </div>
        </main>
    })
}
