//! app against an api: its sidecar following the api's listener into a
//! store of its own, from scratch, as events come and after either was away,
//! the pages read from what it followed, who the api lets read them, how a
//! browser keeps its session, and what a user does, handed to the api.

use std::collections::HashMap;
use std::future::Future;
use std::io::Cursor;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use evento::remote::ServerHandle;
use evento::subscription::Subscription;
use imkitchen_aggregates::recipe::{Created, Deleted, Ingredient, Instruction};
use imkitchen_api::auth::Auth;
use imkitchen_api::cluster::{self, Cluster, Executor};
use imkitchen_api::config::{
    AuthConfig, RootConfig, Secret, SidecarTokens, SidecarsConfig, Timeouts,
};
use imkitchen_api::images::Images;
use imkitchen_api::mail::{ContactMail, MailError, Mailer, code_mails_subscription};
use imkitchen_api::recipes::{PageError, Pages};
use imkitchen_api::server::{self, AppState};
use imkitchen_api::sidecars;
use imkitchen_app::api::{Api as Commands, Asking, CommandError};
use imkitchen_app::app::_app::_installed::{KEEP, READER};
use imkitchen_app::config::ApiConfig;
use imkitchen_app::db::{self, Db};
use imkitchen_app::events::Events;
use imkitchen_app::session::{CHANGED, MARKER, Sessions};
use imkitchen_app::sessions::Known;
use imkitchen_app::{app, assets, config, dishes, subscriptions};
use serde_json::{Value, json};
use tempfile::TempDir;
use timada_identity::CodeMail;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use topcoat::asset::{
    AssetBundle, AssetConfig, MANIFEST_VERSION, Manifest, ManifestEntry, RouterBuilderAssetExt,
};
use topcoat::context::BaseUrl;
use topcoat::cookie::Key;
use topcoat::router::header::{
    ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE, USER_AGENT,
};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router, RouterBuilder, StatusCode, to_bytes};

const APP_TOKEN: &str = "the token of app in the tests, 32 characters";

/// What the cookies of the tests are encrypted under.
const SESSION_KEY: &[u8] = b"the key of the sessions in the tests, 32 bytes or more";

/// An address of the api nothing answers at.
const NOWHERE: &str = "http://127.0.0.1:1";

/// The root account of the api of the tests: the one that signs in without
/// a mailed code.
const ROOT_EMAIL: &str = "root@example.com";
const ROOT_PASSWORD: &str = "root test password";
/// The argon2 hash of [`ROOT_PASSWORD`].
const ROOT_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$diXOV+PTSdOCfHj2wDAlMA$iVEeQUJsww/h81mHmrcmcJRWuZs2mY3bopNrchI/yog";

/// A password that passes the policy.
const PASSWORD: &str = "correct horse battery";

/// Where www always answers, in the tests: where the public pages are
/// linked.
const ABOUT: &str = "https://about.test";

/// Where the browsers reach the api, in the tests: where the pictures are
/// shown from.
const PICTURES: &str = "https://imkitchen.test/api";

/// What tells whether app is up.
const HEALTH: &str = "/_app/health";

/// Where a visitor signs in.
const SIGN_IN: &str = "/auth/sign-in";
const REGISTER: &str = "/auth/register";
const PASSWORD_RESET: &str = "/auth/password-reset";
const SIGN_OUT: &str = "/auth/sign-out";

/// Where who signs in is sent: the screen that holds the list.
const KITCHEN: &str = "/kitchen";

/// What a browser installs app with, the service worker that keeps what
/// was read, and the page it shows for what was not.
const MANIFEST: &str = "/_app/manifest.webmanifest";
const WORKER: &str = "/_app/worker.js";
const OFFLINE: &str = "/_app/offline";

/// The screens, as their addresses, with their names in English and in
/// French.
const SCREENS: [(&str, &str, &str); 4] = [
    ("/kitchen", "Kitchen", "Cuisine"),
    ("/dishes", "Dishes", "Plats"),
    ("/groceries", "Groceries", "Courses"),
    ("/settings", "Settings", "Réglages"),
];

/// How long a test waits for what app does on its own time.
const SETTLE: Duration = Duration::from_secs(30);

/// Polls `check` until it answers, and panics past [`SETTLE`].
async fn eventually<T, F, Fut>(what: &str, mut check: F) -> T
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + SETTLE;
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Where the api's mails land instead of a server.
#[derive(Default)]
struct Outbox(Mutex<Vec<CodeMail>>);

impl Outbox {
    /// The code of the `nth` mail sent to `email`, once it is there.
    async fn code(&self, email: &str, nth: usize) -> String {
        eventually(&format!("mail {nth} to {email}"), || async {
            let mails = self.0.lock().unwrap();
            let mut to = mails.iter().filter(|mail| mail.email == email);
            to.nth(nth).map(|mail| mail.code.clone())
        })
        .await
    }
}

#[async_trait::async_trait]
impl Mailer for Outbox {
    async fn send_code(&self, mail: &CodeMail) -> Result<(), MailError> {
        self.0.lock().unwrap().push(mail.clone());
        Ok(())
    }

    async fn send_contact(&self, _mail: &ContactMail) -> Result<(), MailError> {
        Ok(())
    }
}

/// The field of a file in a form, and the file that was chosen there when
/// one was.
struct File<'a> {
    field: &'a str,
    name: &'a str,
    content_type: &'a str,
    bytes: Option<&'a [u8]>,
}

/// One thing a form posts: a field as it was typed, or the field of a file.
enum Part<'a> {
    Field(&'a str, &'a str),
    File(File<'a>),
}

/// The web the api imports recipes from, in the tests: the pages and the
/// pictures it was given, and nothing else.
#[derive(Default)]
struct Web {
    pages: Mutex<HashMap<String, String>>,
    images: Mutex<HashMap<String, Bytes>>,
}

impl Web {
    /// Answers `url` with the page `html`.
    fn put(&self, url: &str, html: &str) {
        let mut pages = self.pages.lock().unwrap();
        pages.insert(url.to_owned(), html.to_owned());
    }

    /// Answers `url` with `bytes`, as a site serves a picture.
    fn put_image(&self, url: &str, bytes: &[u8]) {
        let bytes = Bytes::copy_from_slice(bytes);
        self.images.lock().unwrap().insert(url.to_owned(), bytes);
    }
}

#[async_trait::async_trait]
impl Pages for Web {
    async fn fetch(&self, url: &reqwest::Url) -> Result<String, PageError> {
        let nothing = || PageError::Unreachable("nothing answers there".to_owned());
        let pages = self.pages.lock().unwrap();
        pages.get(url.as_str()).cloned().ok_or_else(nothing)
    }

    async fn image(&self, url: &reqwest::Url) -> Result<Bytes, PageError> {
        let nothing = || PageError::Unreachable("nothing answers there".to_owned());
        let images = self.images.lock().unwrap();
        images.get(url.as_str()).cloned().ok_or_else(nothing)
    }
}

/// A PNG of `width` × `height` in one colour, as a camera or a site gives
/// a picture.
fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The api's routes, served over HTTP as the api serves them, its codes
/// mailed into an outbox.
struct Http {
    url: String,
    client: reqwest::Client,
    outbox: Arc<Outbox>,
    /// What mails the codes.
    mailing: Subscription,
    /// What the api does on its own time besides: its lists of the recipes
    /// and of the plats, what is deleted taken out of the plats and off the
    /// lists, and the steps of the tutorials noted as the users do them.
    following: Vec<Subscription>,
    stop: oneshot::Sender<()>,
    served: JoinHandle<()>,
}

/// An api node alone, over a store created the way a deployment creates it,
/// serving the sidecars as the api does.
struct Api {
    cluster: Arc<Cluster>,
    executor: Executor,
    store: imkitchen_api::db::Store,
    /// Where it keeps its files.
    dir: std::path::PathBuf,
    /// Where it imports recipes from.
    web: Arc<Web>,
    /// The sidecars' listener, while there is one.
    server: Option<ServerHandle>,
    addr: SocketAddr,
    /// Its routes, once [`Api::serve_http`] opened them.
    http: Option<Http>,
}

impl Api {
    async fn start(dir: &Path) -> Self {
        let path = dir.join("imkitchen.db");
        drop(imkitchen_api::db::migrate(&path).await.unwrap());
        let store = imkitchen_api::db::open(&path).await.unwrap();
        let (cluster, executor) = cluster::open(None, None, &path, store.clone())
            .await
            .unwrap();
        let (server, addr) = Self::listen(&executor, "127.0.0.1:0".parse().unwrap()).await;
        Self {
            cluster,
            executor,
            store,
            dir: dir.to_owned(),
            web: Arc::default(),
            server: Some(server),
            addr,
            http: None,
        }
    }

    /// Serves the routes over HTTP, root among the accounts, and answers
    /// where.
    async fn serve_http(&mut self) -> String {
        let auth = Arc::new(
            Auth::new(&AuthConfig {
                secret: None,
                session_lifetime_secs: 3600,
                root: Some(RootConfig {
                    email: ROOT_EMAIL.to_owned(),
                    password_hash: Secret::new(ROOT_PASSWORD_HASH),
                }),
            })
            .unwrap(),
        );
        let outbox = Arc::new(Outbox::default());
        let mailing =
            code_mails_subscription(&self.executor, outbox.clone(), auth.codes.clone(), "tests")
                .start(&self.executor)
                .await
                .unwrap();
        let db = imkitchen_api::db::Db::from(self.store.clone());
        let following = vec![
            imkitchen_api::recipes::subscription(db.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
            imkitchen_api::plats::subscription(db.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
            imkitchen_api::plats::saga(db.clone(), self.executor.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
            imkitchen_api::list::subscription(db.clone(), self.executor.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
            imkitchen_api::tutorial::subscription(self.executor.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
            imkitchen_api::deletion::saga(db.clone(), self.executor.clone())
                .start(&self.executor.local_reads())
                .await
                .unwrap(),
        ];
        let state = AppState {
            cluster: self.cluster.clone(),
            executor: self.executor.clone(),
            db: imkitchen_api::db::Db::from(self.store.clone()),
            auth,
            sign_ins: Arc::default(),
            pages: self.web.clone(),
            images: Arc::new(Images::on_disk(self.dir.join("images"), None).unwrap()),
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (stop, stopped) = oneshot::channel();
        let served = tokio::spawn(async move {
            let stopped = async {
                let _ = stopped.await;
            };
            let timeouts = Timeouts {
                request: Duration::from_secs(60),
                shutdown: Duration::from_secs(1),
            };
            server::serve(listener, state, timeouts, stopped)
                .await
                .unwrap();
        });
        self.http = Some(Http {
            url: url.clone(),
            client: reqwest::Client::new(),
            outbox,
            mailing,
            following,
            stop,
            served,
        });
        url
    }

    fn http(&self) -> &Http {
        self.http.as_ref().unwrap()
    }

    /// Asks the api over HTTP, as whoever `token` signs in: the status and
    /// what it answers.
    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        token: Option<&str>,
        body: Value,
    ) -> (u16, Value) {
        let http = self.http();
        let mut request = http
            .client
            .request(method, format!("{}{path}", http.url))
            .json(&body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    /// The code of the `nth` mail the api sent to `email`.
    async fn code(&self, email: &str, nth: usize) -> String {
        self.http().outbox.code(email, nth).await
    }

    /// Signs root in at the api itself; the token of its session.
    async fn root_token(&self) -> String {
        let (status, body) = self
            .call(
                reqwest::Method::POST,
                "/v1/auth/sign-in",
                None,
                json!({ "email": ROOT_EMAIL, "password": ROOT_PASSWORD }),
            )
            .await;
        assert_eq!(status, 201, "{body}");
        body["token"].as_str().unwrap().to_owned()
    }

    async fn listen(executor: &Executor, addr: SocketAddr) -> (ServerHandle, SocketAddr) {
        let config = SidecarsConfig {
            listen: addr,
            tls_cert: None,
            tls_key: None,
            tokens: SidecarTokens {
                www: None,
                admin: None,
                app: Some(Secret::new(APP_TOKEN)),
            },
        };
        let listener = TcpListener::bind(addr).await.unwrap();
        let addr = listener.local_addr().unwrap();
        (sidecars::serve(listener, &config, executor).unwrap(), addr)
    }

    /// Stops listening: the node stays, and takes writes.
    async fn stop_listening(&mut self) {
        self.server.take().unwrap().shutdown().await;
    }

    /// Listens again where it did.
    async fn listen_again(&mut self) {
        let (server, _) = Self::listen(&self.executor, self.addr).await;
        self.server = Some(server);
    }

    /// Writes a recipe as the api does; its id.
    async fn write_recipe(&self, title: &str) -> String {
        evento::create()
            .event(&Created {
                owner_id: "alice".to_owned(),
                title: title.to_owned(),
                description: String::new(),
                ingredients: vec![Ingredient {
                    name: "flour".to_owned(),
                    quantity: Some(250.0),
                    unit: Some("g".to_owned()),
                    note: None,
                }],
                instructions: vec![Instruction {
                    text: "Mix everything.".to_owned(),
                    timer_minutes: None,
                    image: None,
                }],
                prep_minutes: 10,
                cook_minutes: 20,
                servings: 4,
            })
            .commit(&self.executor)
            .await
            .unwrap()
    }

    async fn delete_recipe(&self, id: &str) {
        evento::append(id)
            .original_version(1)
            .event(&Deleted)
            .commit(&self.executor)
            .await
            .unwrap();
    }

    /// Stops answering HTTP, and what it does on its own time with it.
    async fn stop_http(&mut self) {
        if let Some(http) = self.http.take() {
            http.mailing.shutdown().await.unwrap();
            for subscription in http.following {
                subscription.shutdown().await.unwrap();
            }
            let _ = http.stop.send(());
            http.served.await.unwrap();
        }
    }

    async fn shutdown(mut self) {
        self.stop_http().await;
        if let Some(server) = self.server {
            server.shutdown().await;
        }
        self.cluster.shutdown().await;
    }
}

/// app over the store at `path`, reading the events of the api at `addr`.
struct App {
    db: Db,
    events: Events,
    /// What follows the api on its own time, when anything does
    /// ([`App::following`]).
    subscriptions: Vec<Subscription>,
    /// Where it asks the api over HTTP.
    api: String,
}

impl App {
    /// app that follows the api when a test says ([`App::drain`]) and not
    /// on its own time: what its tables hold is what the test had it
    /// follow, whatever the machine is busy with. The api is reached: a
    /// page that follows a command reads what the command left.
    async fn start(addr: SocketAddr, path: &Path) -> Self {
        let app = Self::open(addr, path, APP_TOKEN).await;
        assert!(app.events.reached(SETTLE).await.unwrap());
        app
    }

    /// app as it runs: its subscriptions started, following the api on
    /// their own time. A test waits for what they do ([`App::counts`]).
    async fn following(addr: SocketAddr, path: &Path) -> Self {
        Self::following_with(addr, path, APP_TOKEN).await
    }

    async fn following_with(addr: SocketAddr, path: &Path, token: &str) -> Self {
        let mut app = Self::open(addr, path, token).await;
        app.subscriptions = subscriptions::start(app.events.executor(), &app.db)
            .await
            .unwrap();
        app
    }

    async fn open(addr: SocketAddr, path: &Path, token: &str) -> Self {
        drop(db::migrate(path).await.unwrap());
        let store = db::open(path).await.unwrap();
        let db = Db::from(store.clone());
        let api = ApiConfig {
            url: NOWHERE.to_owned(),
            public_url: PICTURES.to_owned(),
            events: addr.to_string(),
            token: Some(config::Secret::new(token)),
            tls_ca: None,
            tls_server_name: None,
        };
        let events = Events::connect(&api, store).unwrap();
        Self {
            db,
            events,
            subscriptions: Vec::new(),
            api: NOWHERE.to_owned(),
        }
    }

    /// Follows all the api wrote until now into the tables, and returns
    /// once they hold it. What the api writes on its own time after a
    /// command (its sagas) may come later: see [`App::settles`].
    async fn drain(&self) {
        subscriptions::run_once(self.events.executor(), &self.db)
            .await
            .unwrap();
    }

    /// Follows all the api wrote until now, and counts `expected` recipes.
    async fn holds(&self, expected: u64) {
        self.drain().await;
        assert_eq!(followed(&self.db).await, expected);
    }

    /// Follows the api until `check` answers, and panics past [`SETTLE`]:
    /// for what the api writes on its own time, a moment after the command
    /// that led to it was answered.
    async fn settles<T, F, Fut>(&self, what: &str, mut check: F) -> T
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Option<T>>,
    {
        let deadline = tokio::time::Instant::now() + SETTLE;
        loop {
            self.drain().await;
            if let Some(value) = check().await {
                return value;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits until app counts `expected` recipes, following on its own
    /// time ([`App::following`]).
    async fn counts(&self, expected: u64) {
        eventually(&format!("app to count {expected} recipes"), || async {
            (followed(&self.db).await == expected).then_some(())
        })
        .await;
    }

    /// The pages, their stylesheet at an address of the tests.
    fn router(&self) -> Router {
        self.router_with(false)
    }

    /// The pages, as app serves them when it is reached over HTTPS
    /// (`secure`) or not.
    fn router_with(&self, secure: bool) -> Router {
        self.pages(secure)
            .assets(AssetConfig::hosted_at(
                "https://assets.test",
                Self::assets(),
            ))
            .build()
    }

    /// The pages, without their assets.
    fn pages(&self, secure: bool) -> RouterBuilder {
        // The same key each time: a browser of the tests keeps its session
        // from a router to the next.
        let sessions = Sessions {
            key: Key::derive_from(SESSION_KEY),
            secure,
        };
        app::router(
            self.db.clone(),
            self.events.clone(),
            self.commands(),
            sessions,
            app::Www(BaseUrl::new(ABOUT).unwrap()),
        )
    }

    /// What a bundle says of the assets: the stylesheet, the scripts of the
    /// cooking screen, of the groceries and of what registers the service
    /// worker, and the fonts and the icons of the design, those of app
    /// installed among them.
    fn assets() -> Manifest {
        let design = imkitchen_design::web::files().map(|(file, kind, asset)| ManifestEntry {
            id: asset.id(),
            file: file.to_owned(),
            hash: String::new(),
            content_type: kind.to_owned(),
        });
        let installed = imkitchen_design::web::INSTALLED
            .into_iter()
            .map(|(file, asset, _, _)| ManifestEntry {
                id: asset.id(),
                file: file.to_owned(),
                hash: String::new(),
                content_type: "image/png".to_owned(),
            });
        let mut assets = vec![
            ManifestEntry {
                id: app::STYLESHEET.id(),
                file: "tailwind.css".to_owned(),
                hash: String::new(),
                content_type: "text/css".to_owned(),
            },
            ManifestEntry {
                id: app::_signed_in::recipes::_cook::SCRIPT.id(),
                file: "cook.js".to_owned(),
                hash: String::new(),
                content_type: "text/javascript".to_owned(),
            },
            ManifestEntry {
                id: app::_signed_in::groceries::SCRIPT.id(),
                file: "groceries.js".to_owned(),
                hash: String::new(),
                content_type: "text/javascript".to_owned(),
            },
            ManifestEntry {
                id: app::_signed_in::kitchen::SCRIPT.id(),
                file: "kitchen.js".to_owned(),
                hash: String::new(),
                content_type: "text/javascript".to_owned(),
            },
            ManifestEntry {
                id: KEEP.id(),
                file: "keep.js".to_owned(),
                hash: String::new(),
                content_type: "text/javascript".to_owned(),
            },
        ];
        assets.extend(design);
        assets.extend(installed);
        Manifest {
            version: MANIFEST_VERSION,
            assets,
        }
    }

    /// The client app asks the api with.
    fn commands(&self) -> Commands {
        Commands::new(&ApiConfig {
            url: self.api.clone(),
            public_url: PICTURES.to_owned(),
            events: "127.0.0.1:1".to_owned(),
            token: None,
            tls_ca: None,
            tls_server_name: None,
        })
        .unwrap()
    }

    async fn stop(self) {
        subscriptions::shutdown(self.subscriptions).await;
    }
}

/// What a page answered.
struct Answer {
    status: StatusCode,
    /// Where it sends the browser on, if anywhere.
    location: String,
    /// The cookies it set, as it wrote them.
    set_cookies: Vec<String>,
    /// Whose page it says it is, when it says so.
    reader: Option<String>,
    body: String,
}

impl Answer {
    /// Where it sends the browser on, when it does.
    fn sent_to(&self) -> (StatusCode, &str) {
        (self.status, self.location.as_str())
    }

    /// The cookie `name` as it was written, when it was.
    fn set_cookie(&self, name: &str) -> Option<&str> {
        self.set_cookies
            .iter()
            .map(String::as_str)
            .find(|cookie| cookie.starts_with(&format!("{name}=")))
    }
}

/// A browser: it reads a language, keeps the cookies it is given and sends
/// them back.
#[derive(Clone)]
struct Browser {
    /// What it says it reads (`Accept-Language`).
    language: String,
    /// By name, as `name=value`.
    cookies: Vec<(String, String)>,
    /// What it names itself as (`User-Agent`), when it does.
    user_agent: Option<String>,
}

impl Browser {
    fn reading(language: &str) -> Self {
        Self {
            language: language.to_owned(),
            cookies: Vec::new(),
            user_agent: None,
        }
    }

    /// One that names itself `user_agent`.
    fn naming_itself(mut self, user_agent: &str) -> Self {
        self.user_agent = Some(user_agent.to_owned());
        self
    }

    /// One that keeps `name=value`, wherever it has it from.
    fn keeping(mut self, name: &str, value: &str) -> Self {
        self.cookies
            .push((name.to_owned(), format!("{name}={value}")));
        self
    }

    fn keeps(&self, name: &str) -> bool {
        self.cookies.iter().any(|(kept, _)| kept == name)
    }

    /// Lets go of the cookie `name`, as a browser does of one whose time
    /// is over.
    fn forgets(&mut self, name: &str) {
        self.cookies.retain(|(kept, _)| kept != name);
    }

    async fn get(&mut self, router: &Router, path: &str) -> Answer {
        self.send(router, "GET", path, None).await
    }

    /// The page at `path` once `app` followed the api and `shown` finds
    /// what it looks for in it: what a page reads from the tables of app,
    /// and not of the aggregate a command just changed, is there once app
    /// followed the command, or what the api wrote after it on its own
    /// time. Panics past [`SETTLE`].
    async fn read_once(
        &mut self,
        app: &App,
        router: &Router,
        path: &str,
        what: &str,
        shown: impl Fn(&str) -> bool,
    ) -> String {
        let deadline = tokio::time::Instant::now() + SETTLE;
        loop {
            app.drain().await;
            let page = self.get(router, path).await.body;
            if shown(&page) {
                return page;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}: {page}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Posts `fields` to `path` as a form.
    async fn post(&mut self, router: &Router, path: &str, fields: &[(&str, &str)]) -> Answer {
        let encode = |text: &str| -> String {
            text.bytes()
                .map(|byte| match byte {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(byte).to_string(),
                    _ => format!("%{byte:02X}"),
                })
                .collect()
        };
        let form: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("{name}={}", encode(value)))
            .collect();
        let form = form.join("&").into_bytes();
        self.send(
            router,
            "POST",
            path,
            Some(("application/x-www-form-urlencoded", form)),
        )
        .await
    }

    /// Posts `fields` to `path` as the form a recipe is written with does
    /// (`multipart/form-data`), in the order they are given, `picture` as
    /// the file that was chosen when one was.
    async fn write(
        &mut self,
        router: &Router,
        path: &str,
        fields: &[(&str, &str)],
        picture: Option<&[u8]>,
    ) -> Answer {
        let file = File {
            field: "picture",
            name: "picture.png",
            content_type: "image/png",
            bytes: picture,
        };
        self.post_with_file(router, path, fields, file).await
    }

    /// Posts `fields` to the form a recipe is imported with, as it asks for
    /// the address alone: the first time.
    async fn import(&mut self, router: &Router, fields: &[(&str, &str)]) -> Answer {
        self.multipart(router, IMPORT, fields, None).await
    }

    /// Posts `fields` to the form a recipe is imported with, as it asks for
    /// the page itself too: `page` as the file that was chosen when one was.
    async fn import_page(
        &mut self,
        router: &Router,
        fields: &[(&str, &str)],
        page: Option<&[u8]>,
    ) -> Answer {
        let file = File {
            field: "page",
            name: "toast.html",
            content_type: "text/html",
            bytes: page,
        };
        self.post_with_file(router, IMPORT, fields, file).await
    }

    /// Posts `fields` to `path` as `multipart/form-data`, with the field of
    /// `file` after them.
    async fn post_with_file(
        &mut self,
        router: &Router,
        path: &str,
        fields: &[(&str, &str)],
        file: File<'_>,
    ) -> Answer {
        self.multipart(router, path, fields, Some(file)).await
    }

    /// Posts `fields` to `path` as `multipart/form-data`, in the order they
    /// are given, and the field of `file` after them when the form has one.
    async fn multipart(
        &mut self,
        router: &Router,
        path: &str,
        fields: &[(&str, &str)],
        file: Option<File<'_>>,
    ) -> Answer {
        let fields = fields.iter().map(|(name, value)| Part::Field(name, value));
        let parts: Vec<Part> = fields.chain(file.map(Part::File)).collect();
        self.parts(router, path, &parts).await
    }

    /// Posts `parts` to `path` as `multipart/form-data`, in the order they
    /// are given: what a form with several files posts.
    async fn parts(&mut self, router: &Router, path: &str, parts: &[Part<'_>]) -> Answer {
        const BOUNDARY: &str = "the-boundary-of-the-tests";
        let mut body = Vec::new();
        for part in parts {
            let file = match part {
                Part::Field(name, value) => {
                    body.extend_from_slice(
                        format!(
                            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                        )
                        .as_bytes(),
                    );
                    continue;
                }
                Part::File(file) => file,
            };
            // A browser sends the field of a file nobody chose, empty.
            let (file_name, content_type) = match file.bytes {
                Some(_) => (file.name, file.content_type),
                None => ("", "application/octet-stream"),
            };
            body.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"; \
                     filename=\"{file_name}\"\r\nContent-Type: {content_type}\r\n\r\n",
                    file.field
                )
                .as_bytes(),
            );
            body.extend_from_slice(file.bytes.unwrap_or_default());
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        let content_type = format!("multipart/form-data; boundary={BOUNDARY}");
        self.send(router, "POST", path, Some((&content_type, body)))
            .await
    }

    /// Asks for `path`, with `form` as what a form posts when there is one:
    /// how it is encoded, and its body.
    async fn send(
        &mut self,
        router: &Router,
        method: &str,
        path: &str,
        form: Option<(&str, Vec<u8>)>,
    ) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(ACCEPT_LANGUAGE, &self.language);
        if let Some(user_agent) = &self.user_agent {
            request = request.header(USER_AGENT, user_agent);
        }
        if !self.cookies.is_empty() {
            let pairs: Vec<&str> = self.cookies.iter().map(|(_, pair)| pair.as_str()).collect();
            request = request.header(COOKIE, pairs.join("; "));
        }
        let body = match form {
            Some((content_type, form)) => {
                request = request.header(CONTENT_TYPE, content_type);
                Body::from(form)
            }
            None => Body::empty(),
        };
        let response = router.handle(request.body(body).unwrap()).await;
        let status = response.status();
        let header =
            |value: &topcoat::router::header::HeaderValue| value.to_str().unwrap().to_owned();
        let location = response
            .headers()
            .get(LOCATION)
            .map(header)
            .unwrap_or_default();
        let set_cookies: Vec<String> = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .map(header)
            .collect();
        for cookie in &set_cookies {
            let pair = cookie.split(';').next().unwrap().trim();
            let (name, value) = pair.split_once('=').unwrap();
            self.cookies.retain(|(kept, _)| kept != name);
            if !value.is_empty() && !cookie.contains("Max-Age=0") {
                self.cookies.push((name.to_owned(), pair.to_owned()));
            }
        }
        let reader = response.headers().get(&READER).map(header);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Answer {
            status,
            location,
            set_cookies,
            reader,
            body: String::from_utf8(body.to_vec()).unwrap(),
        }
    }

    /// Fills the form at `path` (the one that signs in, or the one that
    /// registers). Registering, the code the api mails is typed at the
    /// second step, on a page of its own: `nth` is how many it mailed to
    /// `email` before.
    async fn fill(
        &mut self,
        router: &Router,
        api: &Api,
        path: &str,
        email: &str,
        password: &str,
        nth: usize,
    ) -> Answer {
        let credentials = [("email", email), ("password", password)];
        let answer = self.post(router, path, &credentials).await;
        if !answer.body.contains("data-auth=\"code-sent\"") {
            return answer;
        }
        assert_eq!(answer.status, StatusCode::OK);
        assert!(answer.body.contains("name=\"code\""), "{}", answer.body);
        // The page that asks the code asks nothing else.
        assert!(!answer.body.contains("name=\"email\""), "{}", answer.body);
        assert!(
            !answer.body.contains("name=\"password\""),
            "{}",
            answer.body
        );
        let code = api.code(email, nth).await;
        self.post(router, path, &[("code", &code)]).await
    }

    /// A browser that reads `language`, signed in as root: the account
    /// that needs no code.
    async fn signed_in(router: &Router, language: &str) -> Self {
        let mut browser = Self::reading(language);
        let credentials = [("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)];
        let answer = browser.post(router, SIGN_IN, &credentials).await;
        assert_eq!(
            answer.sent_to(),
            (StatusCode::SEE_OTHER, KITCHEN),
            "{}",
            answer.body
        );
        browser
    }
}

/// `GET path` as a browser that reads `language` and keeps nothing asks
/// for it: the status, where it is sent on and the body.
async fn get(router: &Router, path: &str, language: &str) -> (StatusCode, String, String) {
    let answer = Browser::reading(language).get(router, path).await;
    (answer.status, answer.location, answer.body)
}

fn dir() -> TempDir {
    tempfile::tempdir().unwrap()
}

#[tokio::test]
async fn app_counts_the_recipes_from_scratch_then_as_events_come() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    // Written before app ever ran.
    let soup = api.write_recipe("Soup").await;
    api.write_recipe("Pancakes").await;

    let app = App::following(api.addr, &dir.path().join("app.db")).await;
    app.counts(2).await;

    api.write_recipe("Tart").await;
    app.counts(3).await;
    api.delete_recipe(&soup).await;
    app.counts(2).await;
    assert_eq!(app.events.state(), "connected");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn app_that_was_away_catches_up_from_where_it_stopped() {
    let dir = dir();
    let store = dir.path().join("app.db");
    let api = Api::start(dir.path()).await;
    let soup = api.write_recipe("Soup").await;

    let app = App::following(api.addr, &store).await;
    app.counts(1).await;
    app.stop().await;

    // Nobody follows.
    api.write_recipe("Pancakes").await;
    api.write_recipe("Tart").await;
    api.delete_recipe(&soup).await;

    // The same store: what it counted is there, and its cursor.
    let app = App::following(api.addr, &store).await;
    assert_eq!(followed(&app.db).await, 1);
    app.counts(2).await;

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn app_starts_without_the_api_and_catches_up_when_it_is_back() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.write_recipe("Soup").await;
    api.stop_listening().await;

    // Nothing listens where app dials.
    let app = App::following(api.addr, &dir.path().join("app.db")).await;
    assert!(
        !app.events
            .reached(Duration::from_millis(200))
            .await
            .unwrap()
    );
    assert_eq!(app.events.state(), "connecting");
    assert_eq!(followed(&app.db).await, 0);
    let (status, _, _) = get(&app.router(), SIGN_IN, "en").await;
    assert_eq!(status, StatusCode::OK, "the pages are served all the same");

    api.listen_again().await;
    app.counts(1).await;

    // The listener goes away under app, which keeps running.
    api.stop_listening().await;
    api.write_recipe("Pancakes").await;
    api.listen_again().await;
    app.counts(2).await;

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn app_is_told_when_the_api_does_not_know_its_token() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    api.write_recipe("Soup").await;

    let app = App::following_with(
        api.addr,
        &dir.path().join("app.db"),
        "not the token of app, whatever its length is",
    )
    .await;
    let err = app.events.reached(SETTLE).await.unwrap_err();
    assert!(format!("{err:#}").contains("api.token"), "{err:#}");
    assert_eq!(app.events.state(), "refused");
    assert_eq!(followed(&app.db).await, 0);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn health_says_how_app_stands_with_the_api() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    let app = App::start(api.addr, &dir.path().join("app.db")).await;
    assert!(app.events.reached(SETTLE).await.unwrap());

    let (status, _, body) = get(&app.router(), HEALTH, "en").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"status":"ok","api":"connected"}"#);
    // `/health` of the main domain is www's: app has nothing there.
    let (status, location, _) = get(&app.router(), "/health", "en").await;
    assert_eq!(
        (status, location.as_str()),
        (StatusCode::SEE_OTHER, SIGN_IN)
    );

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_assets_are_at_addresses_of_app_alone() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    let app = App::start(api.addr, &dir.path().join("app.db")).await;
    // A bundle, as `topcoat asset bundle` leaves one next to the binary.
    let bundle = dir.path().join("assets");
    std::fs::create_dir(&bundle).unwrap();
    App::assets().save(bundle.join("manifest.toml")).unwrap();
    std::fs::write(bundle.join("tailwind.css"), "body{}").unwrap();
    std::fs::write(bundle.join("cook.js"), "cook()").unwrap();
    std::fs::write(bundle.join("groceries.js"), "groceries()").unwrap();
    std::fs::write(bundle.join("kitchen.js"), "kitchen()").unwrap();
    std::fs::write(bundle.join("keep.js"), "keep()").unwrap();
    for (file, _, _) in imkitchen_design::web::files() {
        std::fs::write(bundle.join(file), file).unwrap();
    }
    for (file, _, _, _) in imkitchen_design::web::INSTALLED {
        std::fs::write(bundle.join(file), file).unwrap();
    }
    let router = assets::serve(app.pages(false), AssetBundle::load_dir(&bundle).unwrap()).build();

    // The pages of a visitor link to the stylesheet under `/_app`, which
    // the gateway routes to app whoever asks: `/_topcoat` of the main
    // domain is www's for a browser that is not signed in.
    let (status, _, page) = get(&router, SIGN_IN, "en").await;
    assert_eq!(status, StatusCode::OK);
    let stylesheet = "/_app/assets/tailwind.css";
    assert_eq!(
        stylesheet,
        format!("{}/tailwind.css", assets::PREFIX),
        "the gateways route /_app"
    );
    assert!(
        page.contains(&format!("<link rel=\"stylesheet\" href=\"{stylesheet}\">")),
        "{page}"
    );

    // It is served there, to anyone, and for good: its name changes with
    // what it holds.
    let request = Request::builder()
        .uri(stylesheet)
        .body(Body::empty())
        .unwrap();
    let response = router.handle(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "text/css");
    assert!(
        response.headers()[CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"body{}");

    // So are the scripts of the cooking screen, of the groceries and of
    // what registers the service worker.
    for (script, holds) in [
        ("cook.js", "cook()"),
        ("groceries.js", "groceries()"),
        ("kitchen.js", "kitchen()"),
        ("keep.js", "keep()"),
    ] {
        let request = Request::builder()
            .uri(format!("/_app/assets/{script}"))
            .body(Body::empty())
            .unwrap();
        let response = router.handle(request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[CONTENT_TYPE], "text/javascript");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], holds.as_bytes());
    }

    // So are the fonts of the design, which the page loads from app and
    // from nowhere else: the font of the text at once.
    assert!(
        page.contains(
            "<link rel=\"preload\" href=\"/_app/assets/Figtree.woff2\" as=\"font\" \
             type=\"font/woff2\" crossorigin=\"\">"
        ),
        "{page}"
    );
    for (font, family) in [
        ("Figtree.woff2", "Figtree"),
        ("YoungSerif.woff2", "Young Serif"),
    ] {
        assert!(
            page.contains(&format!(
                "@font-face{{font-family:\"{family}\";src:url(\"/_app/assets/{font}\") \
                 format(\"woff2\")"
            )),
            "{page}"
        );
        let request = Request::builder()
            .uri(format!("/_app/assets/{font}"))
            .body(Body::empty())
            .unwrap();
        let response = router.handle(request).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[CONTENT_TYPE], "font/woff2");
    }
    assert!(!page.contains("fonts.googleapis.com"), "{page}");

    // The service worker keeps them from there: every one it is told to
    // keep at once is served.
    let (status, _, worker) = get(&router, WORKER, "en").await;
    assert_eq!(status, StatusCode::OK);
    let told = told(&worker);
    assert_eq!(told["assets_at"], "/_app/assets/");
    let kept = told["assets"].as_array().unwrap();
    for file in [
        "tailwind.css",
        "cook.js",
        "groceries.js",
        "kitchen.js",
        "keep.js",
        "Figtree.woff2",
        "YoungSerif.woff2",
        "icon.svg",
    ] {
        assert!(
            kept.contains(&json!(format!("/_app/assets/{file}"))),
            "{file}: {kept:?}"
        );
    }
    for asset in kept {
        let request = Request::builder()
            .uri(asset.as_str().unwrap())
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router.handle(request).await.status(),
            StatusCode::OK,
            "{asset}"
        );
    }

    // And nowhere else.
    let (status, location, _) = get(&router, "/_topcoat/assets/tailwind.css", "en").await;
    assert_eq!(
        (status, location.as_str()),
        (StatusCode::SEE_OTHER, SIGN_IN)
    );

    app.stop().await;
    api.shutdown().await;
}

/// What the gateways in front of imkitchen route to app is said in their
/// own files: the marker by its name, and the two prefixes of what app
/// serves whoever asks.
#[test]
fn the_gateways_route_what_app_serves() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for gateway in [
        ".docker/traefik/dynamic.yaml",
        "app/helm/templates/httproute.yaml",
    ] {
        let routes = std::fs::read_to_string(root.join(gateway)).unwrap();
        assert!(routes.contains(&format!("{MARKER}=")), "{gateway}");
        for prefix in ["/auth", "/_app"] {
            assert!(routes.contains(prefix), "{gateway}: {prefix}");
            assert!(
                [
                    SIGN_IN,
                    REGISTER,
                    SIGN_OUT,
                    HEALTH,
                    assets::PREFIX,
                    MANIFEST,
                    WORKER,
                    OFFLINE,
                ]
                .iter()
                .any(|served| served.starts_with(&format!("{prefix}/"))),
                "{prefix}"
            );
        }
    }
}

/// What the service worker is told of app: the first line of its script.
fn told(worker: &str) -> serde_json::Value {
    let line = worker.lines().next().unwrap();
    let told = line
        .strip_prefix("const APP = ")
        .and_then(|told| told.strip_suffix(';'));
    serde_json::from_str(told.unwrap_or_else(|| panic!("{line}"))).unwrap()
}

#[tokio::test]
async fn app_is_installed_from_any_page() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();

    // Every page names the manifest, the ones of a visitor too: under
    // `/_app`, which is app's whoever asks.
    let named = format!("<link rel=\"manifest\" href=\"{MANIFEST}\">");
    let (_, _, page) = get(&router, SIGN_IN, "en").await;
    assert!(page.contains(&named), "{page}");
    let mut reader = Browser::signed_in(&router, "en").await;
    let page = reader.get(&router, KITCHEN).await.body;
    assert!(page.contains(&named), "{page}");

    // It is served to a browser that sends no cookie, as a manifest.
    let request = Request::builder()
        .uri(MANIFEST)
        .body(Body::empty())
        .unwrap();
    let response = router.handle(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[CONTENT_TYPE],
        "application/manifest+json"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&body).unwrap();
    // app opens on the kitchen, in a window of its own, over the whole
    // main domain, on the ground of the design.
    assert_eq!(manifest["name"], "imkitchen");
    assert_eq!(manifest["start_url"], KITCHEN);
    assert_eq!(manifest["scope"], "/");
    assert_eq!(manifest["display"], "standalone");
    let ground = imkitchen_design::web::ground().unwrap();
    assert_eq!(manifest["background_color"], ground.as_str());
    assert_eq!(manifest["theme_color"], ground.as_str());
    // With the icons a browser asks for before it offers to install: 192
    // and 512 pixels, and one a system cuts its own shape out of.
    assert_eq!(
        manifest["icons"],
        json!([
            {
                "src": "https://assets.test/icon-192.png",
                "sizes": "192x192",
                "type": "image/png",
                "purpose": "any",
            },
            {
                "src": "https://assets.test/icon-512.png",
                "sizes": "512x512",
                "type": "image/png",
                "purpose": "any",
            },
            {
                "src": "https://assets.test/icon-maskable.png",
                "sizes": "512x512",
                "type": "image/png",
                "purpose": "maskable",
            },
        ])
    );
    // The files are there, as large as the manifest says.
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../design/icons");
    for (file, _, size, _) in imkitchen_design::web::INSTALLED {
        let icon = image::open(icons.join(file)).unwrap();
        assert_eq!((icon.width(), icon.height()), (size, size), "{file}");
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_service_worker_keeps_what_was_read_for_one_user_alone() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();

    // The worker is served to a browser that sends no cookie, as a script
    // allowed to answer for the whole main domain, and asked for again
    // whenever the browser checks for a new one.
    let request = Request::builder().uri(WORKER).body(Body::empty()).unwrap();
    let response = router.handle(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(response.headers()["service-worker-allowed"], "/");
    assert_eq!(response.headers()[CACHE_CONTROL], "no-cache");
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let worker = String::from_utf8(body.to_vec()).unwrap();
    assert!(worker.contains("addEventListener(\"fetch\""), "{worker}");
    // What it is told of app: the page it shows without a copy, where the
    // pictures are shown from, how a page says whose it is, and where a
    // user signs out.
    let told = told(&worker);
    assert_eq!(told["release"], env!("CARGO_PKG_VERSION"));
    assert_eq!(told["offline"], OFFLINE);
    assert_eq!(told["pictures"], format!("{PICTURES}/v1/images/"));
    assert_eq!(told["reader"], READER.as_str());
    assert_eq!(told["sign_out"], SIGN_OUT);
    assert!(
        told["assets"]
            .as_array()
            .unwrap()
            .contains(&json!("https://assets.test/tailwind.css")),
        "{told}"
    );

    // The page it shows without a copy is nobody's, read in the language
    // of the browser, and leads to the address that was asked for again.
    for (language, title) in [
        ("en", "This page was not read on this device yet"),
        ("fr", "Cette page n’a pas encore été lue sur cet appareil"),
    ] {
        let answer = Browser::reading(language).get(&router, OFFLINE).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.reader, None);
        assert!(answer.body.contains(title), "{}", answer.body);
        assert!(
            answer.body.contains("<a class=\"btn\" href=\"\">"),
            "{}",
            answer.body
        );
        assert!(
            answer
                .body
                .contains("href=\"https://assets.test/tailwind.css\""),
            "{}",
            answer.body
        );
    }

    // A page of a visitor is nobody's, and registers no worker.
    let answer = Browser::reading("en").get(&router, SIGN_IN).await;
    assert_eq!(answer.reader, None);
    assert!(!answer.body.contains("keep.js"), "{}", answer.body);

    // Every page of a signed-in user registers the worker and says whose
    // it is: the kitchen, another screen, the page of what does not exist.
    let mut root = Browser::signed_in(&router, "en").await;
    let home = root.get(&router, KITCHEN).await;
    let whose = home.reader.clone().expect("the kitchen says whose it is");
    assert!(!whose.is_empty());
    let registers = format!(
        "<script src=\"https://assets.test/keep.js\" defer=\"\" data-worker=\"{WORKER}\"></script>"
    );
    assert!(home.body.contains(&registers), "{}", home.body);
    let groceries = root.get(&router, "/groceries").await;
    assert_eq!(groceries.reader.as_deref(), Some(whose.as_str()));
    assert!(groceries.body.contains(&registers), "{}", groceries.body);
    let nothing = root.get(&router, "/recipes/nothing").await;
    assert_eq!(nothing.status, StatusCode::NOT_FOUND);
    assert_eq!(nothing.reader.as_deref(), Some(whose.as_str()));

    // Someone else's pages say they are someone else's: the worker drops
    // what it kept.
    let mut alice = Browser::reading("en");
    let answer = alice
        .fill(&router, &api, REGISTER, "alice@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let hers = alice.get(&router, KITCHEN).await.reader.expect("hers");
    assert_ne!(hers, whose);

    // Signing out answers nothing that is anyone's, and neither does what
    // the browser is sent to next.
    let answer = root.post(&router, SIGN_OUT, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert_eq!(answer.reader, None);
    let answer = root.get(&router, "/").await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));
    assert_eq!(answer.reader, None);

    app.stop().await;
    api.shutdown().await;
}

/// Whether the title of `page` names the screen `name`: a screen that
/// lists says it within a few words ("In your kitchen"), the word that
/// matters in a `<span>` of its own.
fn titled(page: &str, name: &str) -> bool {
    let Some(from) = page.find("<h1") else {
        return false;
    };
    let Some(to) = page[from..].find("</h1>") else {
        return false;
    };
    let mut title = String::new();
    let mut tag = false;
    for c in page[from..from + to].chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => title.push(c),
            _ => {}
        }
    }
    title.trim().to_lowercase().ends_with(&name.to_lowercase())
}

/// The link of the navigation to `address`, or the first after it, when
/// the page has one: the name of app, before it, leads to the kitchen too.
fn link<'a>(page: &'a str, address: &str) -> Option<&'a str> {
    let nav = page.find("<nav").unwrap_or_default();
    let at = nav + page[nav..].find(&format!("href=\"{address}\""))?;
    let from = page[..at].rfind("<a ")?;
    let to = at + page[at..].find("</a>")?;
    Some(&page[from..to])
}

#[tokio::test]
async fn the_home_leads_to_the_kitchen_which_is_read_from_what_app_followed() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.write_recipe("Soup").await;
    api.write_recipe("Pancakes").await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    app.holds(2).await;
    let router = app.router();
    let mut reader = Browser::signed_in(&router, "en").await;

    // `/` is no page of its own: it leads to the kitchen.
    let answer = reader.get(&router, "/").await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN));

    let Answer {
        status, body: page, ..
    } = reader.get(&router, KITCHEN).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.starts_with("<!DOCTYPE html><html lang=\"en\""),
        "{page}"
    );
    assert!(titled(&page, "Kitchen"), "{page}");
    // The recipes app followed are someone else's: the kitchen shows none
    // of them, nor how many they are.
    assert!(page.contains("data-empty=\"\""), "{page}");
    assert!(!page.contains("Soup"), "{page}");
    assert!(!page.contains("kept in imkitchen"), "{page}");
    assert!(
        page.contains("href=\"https://assets.test/tailwind.css\""),
        "{page}"
    );
    // A phone lays the page out at its own width, and no search engine is
    // to list it.
    assert!(page.contains("name=\"viewport\""), "{page}");
    assert!(page.contains("content=\"noindex, nofollow\""), "{page}");
    // The public pages are www's, where it answers a signed-in user: the
    // main domain is app for them.
    assert!(page.contains(&format!("href=\"{ABOUT}/en\"")), "{page}");
    // So is the help, which every screen leads to.
    assert!(
        page.contains(&format!("href=\"{ABOUT}/en/help\"")),
        "{page}"
    );
    // The tab shows the icon of the design, which app serves itself.
    for icon in ["icon.svg", "icon-32.png", "touch-icon.png"] {
        assert!(
            page.contains(&format!("href=\"https://assets.test/{icon}\"")),
            "{page}"
        );
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn every_screen_is_reached_from_every_other() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut reader = Browser::signed_in(&router, "en").await;

    // The tutorial is no screen of the navigation.
    let page = reader.get(&router, TUTORIAL).await.body;
    assert!(!page.contains("aria-current=\"page\""), "{page}");

    for (address, name, _) in SCREENS {
        let Answer {
            status, body: page, ..
        } = reader.get(&router, address).await;
        assert_eq!(status, StatusCode::OK, "{address}");
        assert!(
            page.contains(&format!("<title>{name} — imkitchen</title>")),
            "{page}"
        );
        assert!(titled(&page, name), "{page}");
        // Every screen is a link away, and the one being read says so.
        for (other, name, _) in SCREENS {
            let link = link(&page, other).unwrap_or_else(|| panic!("no {other} in {page}"));
            assert!(link.ends_with(&format!(">{name}")), "{link}");
            assert_eq!(
                link.contains("aria-current=\"page\""),
                other == address,
                "{other} on {address}: {link}"
            );
        }
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_pages_are_read_in_the_language_of_the_browser() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut reader = Browser::signed_in(&router, "en").await;

    reader.language = "fr-FR,fr;q=0.9,en;q=0.8".to_owned();
    let page = reader.get(&router, KITCHEN).await.body;
    assert!(page.contains("<html lang=\"fr\""), "{page}");
    assert!(titled(&page, "Cuisine"), "{page}");
    assert!(page.contains("Rien n’est encore prévu"), "{page}");
    for (address, _, name) in SCREENS {
        let link = link(&page, address).unwrap();
        assert!(link.ends_with(&format!(">{name}")), "{link}");
        // The same address in each language.
        let Answer {
            status, body: page, ..
        } = reader.get(&router, address).await;
        assert_eq!(status, StatusCode::OK, "{address}");
        assert!(titled(&page, name), "{page}");
    }

    // English when app speaks none of the languages the browser reads.
    reader.language = "de".to_owned();
    let page = reader.get(&router, KITCHEN).await.body;
    assert!(page.contains("<html lang=\"en\""), "{page}");
    assert!(titled(&page, "Kitchen"), "{page}");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn an_address_of_nothing_is_not_found_within_the_layout() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut reader = Browser::signed_in(&router, "en").await;

    reader.language = "fr".to_owned();
    for path in ["/nowhere", "/recipes/nowhere/at/all", "/auth/nowhere"] {
        let Answer {
            status, body: page, ..
        } = reader.get(&router, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(page.contains("Cette page n’existe pas"), "{page}");
        // The navigation is still there to leave by.
        for (address, _, _) in SCREENS {
            assert!(link(&page, address).is_some(), "{address} in {page}");
        }
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn nobody_reads_a_page_without_signing_in() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut visitor = Browser::reading("en");

    // A page, and what is the address of none: nothing tells them apart.
    for path in ["/", "/recipes", "/nowhere", "/auth/nowhere"] {
        let answer = visitor.get(&router, path).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN), "{path}");
        assert!(answer.body.is_empty(), "{path}: {}", answer.body);
        assert!(answer.set_cookies.is_empty(), "{path}");
    }

    // What a visitor is shown is all under `/auth`, and each form leads to
    // the other.
    let page = visitor.get(&router, SIGN_IN).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("<title>Sign in — imkitchen</title>"),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("action=\"/auth/sign-in\""),
        "{}",
        page.body
    );
    assert!(page.body.contains("name=\"password\""), "{}", page.body);
    assert!(!page.body.contains("name=\"code\""), "{}", page.body);
    assert!(
        page.body.contains("href=\"/auth/register\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("href=\"/auth/password-reset\""),
        "{}",
        page.body
    );
    assert!(!page.body.contains("data-empty"), "{}", page.body);
    // And leads back to the public pages, in the language it is read in.
    for public in ["/en", "/en/help", "/en/terms", "/en/privacy"] {
        assert!(
            page.body.contains(&format!("href=\"{ABOUT}{public}\"")),
            "{public}: {}",
            page.body
        );
    }
    assert!(
        page.body.contains("content=\"noindex, nofollow\""),
        "{}",
        page.body
    );
    visitor.language = "fr".to_owned();
    let page = visitor.get(&router, REGISTER).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("<html lang=\"fr\""), "{}", page.body);
    assert!(page.body.contains(">Créer un compte</h1>"), "{}", page.body);
    assert!(
        page.body.contains("action=\"/auth/register\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("href=\"/auth/sign-in\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains(&format!("href=\"{ABOUT}/fr/terms\"")),
        "{}",
        page.body
    );

    // A cookie anyone can write is the session of nobody, and the marker
    // alone opens nothing: both are taken back, and the browser is sent to
    // the main domain, where the gateway then serves it www.
    let forged = Browser::reading("en").keeping("session", "anything");
    let marked = Browser::reading("en").keeping(MARKER, "1");
    let both = forged.clone().keeping(MARKER, "1");
    for mut browser in [forged, marked, both] {
        let kept: Vec<String> = browser
            .cookies
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let answer = browser.get(&router, "/recipes").await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"), "{kept:?}");
        for name in &kept {
            let cookie = answer.set_cookie(name).unwrap_or_else(|| panic!("{name}"));
            assert!(cookie.contains("Max-Age=0"), "{cookie}");
            assert!(cookie.contains("Path=/"), "{cookie}");
        }
        assert!(browser.cookies.is_empty(), "{:?}", browser.cookies);
        // Which, without a gateway, is where it signs in.
        let answer = browser.get(&router, &answer.location).await;
        assert_eq!(
            answer.sent_to(),
            (StatusCode::SEE_OTHER, SIGN_IN),
            "{kept:?}"
        );
    }

    // Signing out who is not signed in sends them there too.
    let answer = Browser::reading("en").post(&router, SIGN_OUT, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_visitor_registers_and_stays_signed_in() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut alice = Browser::reading("fr-FR,fr;q=0.9,en;q=0.8");

    // What the api refuses of a field is said under the field, as the api
    // words it in the language the page is read in. The address stays
    // typed, the password does not.
    let answer = alice
        .post(
            &router,
            REGISTER,
            &[("email", "not an address"), ("password", "short")],
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        answer.body
    );
    let page = &answer.body;
    assert!(page.contains("data-code=\"validation_failed\""), "{page}");
    assert!(
        page.contains("data-field=\"email\">Cette adresse e-mail n&#39;est pas valide.</p>")
            || page.contains("data-field=\"email\">Cette adresse e-mail n'est pas valide.</p>"),
        "{page}"
    );
    assert!(
        page.contains(
            "data-field=\"password\">Le mot de passe doit contenir entre 8 et 128 caractères.</p>"
        ),
        "{page}"
    );
    assert!(page.contains("value=\"not an address\""), "{page}");
    assert!(!page.contains("short"), "{page}");
    assert!(answer.set_cookies.is_empty(), "{:?}", answer.set_cookies);

    // The address and a password, then the code the api mailed.
    let answer = alice
        .post(
            &router,
            REGISTER,
            &[("email", "alice@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert!(
        answer.body.contains("data-auth=\"code-sent\""),
        "{}",
        answer.body
    );
    assert!(
        answer.body.contains("Un code a été envoyé"),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("alice@example.com"), "{}", answer.body);
    // The page asks the code and nothing else: what was typed stays with
    // the browser, where no script reads it and only these pages get it
    // back, and the password is in no page.
    let page = &answer.body;
    assert!(page.contains("name=\"code\""), "{page}");
    assert!(!page.contains("name=\"email\""), "{page}");
    assert!(!page.contains("name=\"password\""), "{page}");
    assert!(!page.contains(PASSWORD), "{page}");
    let pending = answer.set_cookie("pending").expect("what was typed");
    for attribute in ["HttpOnly", "SameSite=Lax", "Path=/auth", "Max-Age=900"] {
        assert!(pending.contains(attribute), "{attribute}: {pending}");
    }
    assert!(!pending.contains(PASSWORD), "{pending}");
    assert!(!pending.contains("alice"), "{pending}");
    assert!(!alice.keeps("session"), "nothing is kept before the code");
    // From there: another code, or the form again for another address.
    assert!(page.contains("name=\"again\""), "{page}");
    assert!(page.contains("Utiliser une autre adresse"), "{page}");

    // A wrong code is asked for again, in French, and still alone.
    let answer = alice.post(&router, REGISTER, &[("code", "000000")]).await;
    assert!(answer.status.is_client_error(), "{}", answer.status);
    assert!(
        answer.body.contains("data-code=\"invalid_code\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("Ce code n"), "{}", answer.body);
    assert!(answer.body.contains("name=\"code\""), "{}", answer.body);
    assert!(
        !answer.body.contains("name=\"password\""),
        "{}",
        answer.body
    );

    // Another code asked for at once: the api mails none so soon, and the
    // one it mailed is still the one to type.
    let answer = alice.post(&router, REGISTER, &[("again", "1")]).await;
    assert!(answer.status.is_client_error(), "{}", answer.status);
    assert!(
        answer.body.contains("data-code=\"code_recently_sent\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("name=\"code\""), "{}", answer.body);

    // A code typed by a browser that keeps nothing of the form: it starts
    // over.
    let answer = Browser::reading("fr")
        .post(&router, REGISTER, &[("code", "123456")])
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        answer.body.contains("data-auth=\"expired\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("name=\"email\""), "{}", answer.body);

    let code = api.code("alice@example.com", 0).await;
    let answer = alice.post(&router, REGISTER, &[("code", &code)]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    assert!(!alice.keeps("pending"), "{:?}", alice.cookies);

    // Two cookies, kept past the browser being closed, for as long as the
    // api says the session lasts. The session is the browser's alone: no
    // script reads it, no other site posts with it, and what it holds is
    // not the token. The marker says a session is there and nothing else.
    let session = answer.set_cookie("session").expect("the session");
    let marker = answer.set_cookie(MARKER).expect("the marker");
    // With them, what was kept of the form is taken back.
    assert_eq!(answer.set_cookies.len(), 3, "{:?}", answer.set_cookies);
    for cookie in [session, marker] {
        for attribute in ["HttpOnly", "SameSite=Lax", "Path=/"] {
            assert!(cookie.contains(attribute), "{attribute}: {cookie}");
        }
        assert!(!cookie.contains("Secure"), "{cookie}");
        let lasts: u64 = cookie
            .split("Max-Age=")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .and_then(|secs| secs.trim().parse().ok())
            .unwrap_or_else(|| panic!("no Max-Age: {cookie}"));
        // The lifetime of a session of the api of the tests.
        assert!((3500..=3600).contains(&lasts), "{cookie}");
    }
    assert!(!session.contains("token"), "{session}");
    assert!(marker.starts_with("signed_in=1;"), "{marker}");

    // The pages are hers to read.
    let page = alice.get(&router, KITCHEN).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(titled(&page.body, "Cuisine"), "{}", page.body);
    assert!(
        page.body.contains("data-account=\"alice@example.com\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("action=\"/auth/sign-out\""),
        "{}",
        page.body
    );
    assert!(page.set_cookies.is_empty(), "{:?}", page.set_cookies);

    // Signed in, the two forms have nothing for her.
    for path in [SIGN_IN, REGISTER] {
        let answer = alice.get(&router, path).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN), "{path}");
    }

    // A session never goes without its marker: lost, it is written again.
    let mut unmarked = alice.clone();
    unmarked.cookies.retain(|(name, _)| name != MARKER);
    let page = unmarked.get(&router, "/dishes").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(unmarked.keeps(MARKER), "{:?}", page.set_cookies);

    // The address is taken: the api says so.
    let answer = Browser::reading("en")
        .post(
            &router,
            REGISTER,
            &[("email", "alice@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert!(answer.status.is_client_error(), "{}", answer.status);
    assert!(
        answer.body.contains("data-auth=\"refused\""),
        "{}",
        answer.body
    );
    assert!(answer.set_cookies.is_empty(), "{:?}", answer.set_cookies);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_who_forgot_their_password_sets_a_new_one() {
    const NEW_PASSWORD: &str = "staple battery horse";
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut elsewhere = Browser::reading("en");
    let answer = elsewhere
        .fill(&router, &api, REGISTER, "carol@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let mut carol = Browser::reading("fr");

    // The page asks for the address and the new password, and leads back
    // to where one signs in.
    let page = carol.get(&router, PASSWORD_RESET).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body
            .contains("<title>Mot de passe oublié — imkitchen</title>"),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("action=\"/auth/password-reset\""),
        "{}",
        page.body
    );
    assert!(page.body.contains("name=\"email\""), "{}", page.body);
    assert!(
        page.body.contains(">Nouveau mot de passe</label>"),
        "{}",
        page.body
    );
    assert!(
        page.body.contains("autocomplete=\"new-password\""),
        "{}",
        page.body
    );
    assert!(!page.body.contains("name=\"code\""), "{}", page.body);
    assert!(
        page.body.contains("href=\"/auth/sign-in\""),
        "{}",
        page.body
    );

    // What is not an address, and a password the api does not take, are
    // refused under their fields, as the api words it, before any code is
    // mailed.
    let answer = carol
        .post(
            &router,
            PASSWORD_RESET,
            &[("email", "not an address"), ("password", "short")],
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        answer.body
    );
    let page = &answer.body;
    assert!(
        page.contains("data-field=\"email\">Cette adresse e-mail n"),
        "{page}"
    );
    assert!(
        page.contains(
            "data-field=\"password\">Le mot de passe doit contenir entre 8 et 128 caractères.</p>"
        ),
        "{page}"
    );
    assert!(page.contains("value=\"not an address\""), "{page}");
    assert!(!page.contains("short"), "{page}");
    assert!(!page.contains("name=\"code\""), "{page}");

    // An address nobody registered is answered as any other: the page
    // tells nothing of who has an account.
    let answer = Browser::reading("en")
        .post(
            &router,
            PASSWORD_RESET,
            &[("email", "nobody@example.com"), ("password", NEW_PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert!(
        answer.body.contains("data-auth=\"code-sent\""),
        "{}",
        answer.body
    );

    // Her address and the new password: a code is mailed, and asked for
    // alone.
    let answer = carol
        .post(
            &router,
            PASSWORD_RESET,
            &[("email", "carol@example.com"), ("password", NEW_PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let page = &answer.body;
    assert!(page.contains("data-auth=\"code-sent\""), "{page}");
    assert!(
        page.contains("a un compte, un code lui a été envoyé"),
        "{page}"
    );
    assert!(page.contains("carol@example.com"), "{page}");
    assert!(page.contains("name=\"code\""), "{page}");
    assert!(!page.contains("name=\"email\""), "{page}");
    assert!(!page.contains("name=\"password\""), "{page}");
    assert!(!page.contains(NEW_PASSWORD), "{page}");
    assert!(carol.keeps("pending"), "{:?}", carol.cookies);
    assert!(!carol.keeps("session"), "nothing is kept before the code");

    // Asked for again at once, the api mails no other: the one it mailed
    // is still asked for.
    let answer = carol.post(&router, PASSWORD_RESET, &[("again", "1")]).await;
    assert!(answer.status.is_client_error(), "{}", answer.status);
    let page = &answer.body;
    assert!(page.contains("data-code=\"code_recently_sent\""), "{page}");
    assert!(page.contains("name=\"code\""), "{page}");
    assert!(!page.contains("name=\"password\""), "{page}");

    // What a browser keeps of one form is no use to another.
    let answer = carol.post(&router, REGISTER, &[("code", "000000")]).await;
    assert!(
        answer.body.contains("data-auth=\"expired\""),
        "{}",
        answer.body
    );

    // A wrong code, and none at all, are refused the same way.
    let code = api.code("carol@example.com", 1).await;
    for wrong in ["000000", ""] {
        let answer = carol
            .post(&router, PASSWORD_RESET, &[("code", wrong)])
            .await;
        assert!(
            answer.status.is_client_error(),
            "{wrong:?}: {}",
            answer.status
        );
        let page = &answer.body;
        assert!(
            page.contains("data-code=\"invalid_code\""),
            "{wrong:?}: {page}"
        );
        assert!(page.contains("name=\"code\""), "{wrong:?}: {page}");
        assert!(!page.contains("name=\"password\""), "{wrong:?}: {page}");
        assert!(!carol.keeps("session"), "{wrong:?}");
    }

    // The code: the password typed before it is hers, and she is signed in.
    let answer = carol
        .post(&router, PASSWORD_RESET, &[("code", &code)])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    assert!(
        carol.keeps("session") && carol.keeps(MARKER),
        "{:?}",
        carol.cookies
    );
    let page = carol.get(&router, "/settings").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("data-account=\"carol@example.com\""),
        "{}",
        page.body
    );
    // Signed in, the page has nothing for her.
    let answer = carol.get(&router, PASSWORD_RESET).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN));

    // The new password signs her in from then on, the forgotten one does
    // not.
    let answer = carol.post(&router, SIGN_OUT, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    let answer = carol
        .post(
            &router,
            SIGN_IN,
            &[("email", "carol@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert!(
        answer.body.contains("data-code=\"invalid_credentials\""),
        "{}",
        answer.body
    );
    let answer = carol
        .fill(&router, &api, SIGN_IN, "carol@example.com", NEW_PASSWORD, 2)
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn an_administrator_signs_in_with_the_code_mailed_to_them() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let email = "dana@example.com";
    let post = reqwest::Method::POST;
    let credentials = json!({ "email": email, "password": PASSWORD });
    let (status, body) = api
        .call(post.clone(), "/v1/auth/register", None, credentials.clone())
        .await;
    assert_eq!(status, 202, "{body}");
    let mut with_code = credentials;
    with_code["code"] = json!(api.code(email, 0).await);
    let (status, body) = api.call(post, "/v1/auth/register", None, with_code).await;
    assert_eq!(status, 201, "{body}");
    let dana_id = body["user"]["id"].as_str().unwrap().to_owned();
    let root = api.root_token().await;
    let (status, body) = api
        .call(
            reqwest::Method::PUT,
            &format!("/v1/admin/users/{dana_id}/role"),
            Some(&root),
            json!({ "role": "admin" }),
        )
        .await;
    assert_eq!(status, 204, "{body}");

    // Her password has a code mailed, which the page asks alone; a wrong
    // one is asked for again, and the right one signs her in.
    let mut dana = Browser::reading("en");
    let answer = dana
        .post(
            &router,
            SIGN_IN,
            &[("email", email), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let page = &answer.body;
    assert!(page.contains("data-auth=\"code-sent\""), "{page}");
    assert!(page.contains("<h1 class=\"h1\">Sign in</h1>"), "{page}");
    assert!(page.contains("name=\"code\""), "{page}");
    assert!(!page.contains("name=\"email\""), "{page}");
    assert!(!page.contains("name=\"password\""), "{page}");
    assert!(dana.keeps("pending") && !dana.keeps("session"));
    let answer = dana.post(&router, SIGN_IN, &[("code", "000000")]).await;
    assert!(
        answer.body.contains("data-code=\"invalid_code\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("name=\"code\""), "{}", answer.body);
    let code = api.code(email, 1).await;
    let answer = dana.post(&router, SIGN_IN, &[("code", &code)]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    assert!(dana.keeps("session") && !dana.keeps("pending"));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_signs_in_and_out() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let answer = Browser::reading("en")
        .fill(&router, &api, REGISTER, "bob@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let mut bob = Browser::reading("fr");

    // A wrong password is refused as the api words it, in the language of
    // the page, and keeps nothing.
    let answer = bob
        .post(
            &router,
            SIGN_IN,
            &[
                ("email", "bob@example.com"),
                ("password", "not the password"),
            ],
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        answer.body
    );
    assert!(
        answer.body.contains("data-code=\"invalid_credentials\""),
        "{}",
        answer.body
    );
    assert!(
        answer
            .body
            .contains("e-mail ou le mot de passe est incorrect."),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("value=\"bob@example.com\""));
    assert!(!answer.body.contains("not the password"), "{}", answer.body);
    assert!(answer.set_cookies.is_empty(), "{:?}", answer.set_cookies);

    // His password, then the code the api mailed: the second to his
    // address, after the one he registered with.
    let answer = bob
        .fill(&router, &api, SIGN_IN, "bob@example.com", PASSWORD, 1)
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    assert!(
        bob.keeps("session") && bob.keeps(MARKER),
        "{:?}",
        bob.cookies
    );
    let page = bob.get(&router, "/settings").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("data-account=\"bob@example.com\""),
        "{}",
        page.body
    );
    assert!(
        page.body.contains(">Se déconnecter</button>"),
        "{}",
        page.body
    );

    // Signed out, the browser keeps neither cookie and is sent to the main
    // domain; what it kept opens nothing: the session ended at the api,
    // and a browser that still has it gets both taken back.
    let signed_in = bob.clone();
    let answer = bob.post(&router, SIGN_OUT, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(bob.cookies.is_empty(), "{:?}", answer.set_cookies);
    let answer = bob.get(&router, "/").await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));
    let mut replayed = signed_in;
    let answer = replayed.get(&router, "/recipes").await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(replayed.cookies.is_empty(), "{:?}", answer.set_cookies);

    // Reached over HTTPS, app only ever has its cookies sent encrypted.
    let secure = app.router_with(true);
    let mut root = Browser::reading("en");
    let answer = root
        .post(
            &secure,
            SIGN_IN,
            &[("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    for name in ["session", MARKER] {
        let cookie = answer.set_cookie(name).unwrap();
        assert!(cookie.contains("Secure"), "{cookie}");
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn nobody_is_let_through_while_the_api_is_away() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let mut root = Browser::signed_in(&app.router(), "fr").await;

    // The session just signed in: app has not followed it, and reads whose
    // it is from the api's events.
    app.api = NOWHERE.to_owned();
    let router = app.router();
    assert_eq!(root.get(&router, KITCHEN).await.status, StatusCode::OK);

    // Nothing answers there either: who reads is not known.
    api.stop_listening().await;
    let answer = root.get(&router, KITCHEN).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!answer.body.contains("data-empty"), "{}", answer.body);
    assert!(
        root.keeps("session") && root.keeps(MARKER),
        "the session is kept for later"
    );

    // Nor where it hands a form: the page says so in its own words.
    for path in [SIGN_IN, REGISTER] {
        let answer = Browser::reading("fr")
            .post(
                &router,
                path,
                &[("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)],
            )
            .await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert!(
            answer.body.contains("data-auth=\"failed\""),
            "{}",
            answer.body
        );
        assert!(answer.body.contains("Réessayez dans un instant."), "{path}");
    }

    // Signing out forgets the session all the same.
    let answer = root.post(&router, SIGN_OUT, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(root.cookies.is_empty(), "{:?}", answer.set_cookies);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_page_that_follows_no_command_asks_the_api_nothing() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    app.holds(1).await;
    let page = cook.get(&router, &format!("/recipes/{soup}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Soup"), "{}", page.body);
    assert!(!cook.keeps(CHANGED), "{:?}", page.set_cookies);

    // app follows nothing from here on: what a page shows that its rows do
    // not hold, it asked the api for.
    let toast = recipe_of(&api, &token, "Toast").await;
    let toast = format!("/recipes/{toast}");
    // Written elsewhere: the page is read from the rows, which do not hold
    // it yet.
    assert_eq!(
        cook.get(&router, &toast).await.status,
        StatusCode::NOT_FOUND
    );

    // The page a command sends the browser to shows what the command did,
    // and so do those read in the seconds after it: these ask the api.
    let answer = cook.write(&router, NEW_RECIPE, &CREPES, None).await;
    recipe_sent_to(&answer);
    let changed = answer.set_cookie(CHANGED).unwrap();
    assert!(changed.contains("Max-Age=10"), "{changed}");
    assert!(changed.contains("HttpOnly"), "{changed}");
    assert!(changed.contains("Path=/"), "{changed}");
    let page = cook.get(&router, &answer.location).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Crêpes"), "{}", page.body);
    // The step of the tutorial the recipe did, too.
    assert_eq!(banner_at(&page.body), Some("plat"), "{}", page.body);
    let page = cook.get(&router, &toast).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Toast"), "{}", page.body);
    // Reading does not make the moment last.
    assert!(page.set_cookie(CHANGED).is_none(), "{:?}", page.set_cookies);

    // The session ended elsewhere. Past that moment, who reads is read
    // from the rows, which do not hold its end yet: the pages are read on.
    cook.forgets(CHANGED);
    let mut reading = cook.clone();
    let (status, body) = api
        .call(
            reqwest::Method::POST,
            "/v1/account/sign-out-everywhere",
            Some(&token),
            json!({}),
        )
        .await;
    assert_eq!(status, 204, "{body}");
    let page = cook.get(&router, &format!("/recipes/{soup}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Soup"), "{}", page.body);
    // Nothing is done though: the api is handed the token with a command,
    // and the browser keeps nothing of a session it refuses.
    let answer = cook.post(&router, GENERATE, &[]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(cook.cookies.is_empty(), "{:?}", answer.set_cookies);

    // Once app followed the end of the session, it reads nothing more.
    let page = reading.get(&router, &format!("/recipes/{soup}")).await;
    assert_eq!(page.status, StatusCode::OK);
    app.drain().await;
    let answer = reading.get(&router, &format!("/recipes/{soup}")).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(reading.cookies.is_empty(), "{:?}", answer.set_cookies);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn who_reads_app_is_kept_under_a_hash_of_their_token() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let token = api.root_token().await;
    app.drain().await;

    let id = imkitchen_app::sessions::id_of(&token);
    let now = timada_core::unix_now();
    let known = imkitchen_app::sessions::row_of(&app.db, &id, now)
        .await
        .unwrap();
    let Known::Reads(reader) = known else {
        panic!("{known:?}");
    };
    assert_eq!(reader.user.email, ROOT_EMAIL);
    // The token is nowhere in what app keeps of the session.
    let id_kept: String = app
        .db
        .fetch_scalar("SELECT id FROM sessions", ())
        .await
        .unwrap();
    assert_eq!(id_kept, id);
    assert!(!id.contains(&token));

    // Another token is nobody's.
    let known = imkitchen_app::sessions::row_of(&app.db, "another", now)
        .await
        .unwrap();
    assert_eq!(known, Known::Unknown);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_signed_in_user_reads_on_while_the_api_is_stopped() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let answer = cook.write(&router, NEW_RECIPE, &CREPES, None).await;
    let crepes = answer.location.clone();
    recipe_sent_to(&answer);
    assert_eq!(cook.get(&router, &crepes).await.status, StatusCode::OK);
    app.holds(1).await;

    api.stop_http().await;
    api.stop_listening().await;

    // Right after a command the api is asked, of who reads and of what the
    // command did: it does not answer, and the page is what app holds.
    assert!(cook.keeps(CHANGED));
    let page = cook.get(&router, &crepes).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Crêpes"), "{}", page.body);

    // Any other page asks it nothing.
    cook.forgets(CHANGED);
    for path in [RECIPES, crepes.as_str()] {
        let page = cook.get(&router, path).await;
        assert_eq!(page.status, StatusCode::OK, "{path}");
        assert!(page.body.contains("Crêpes"), "{path}: {}", page.body);
    }
    for path in [DISHES, KITCHEN, GROCERIES, NEW_RECIPE] {
        assert_eq!(
            cook.get(&router, path).await.status,
            StatusCode::OK,
            "{path}"
        );
    }
    // The settings show the devices of the account, which app follows
    // like the rest.
    let page = cook.get(&router, SETTINGS).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("data-part=\"list\""), "{}", page.body);
    let shown = devices(&page.body);
    assert_eq!(shown.len(), 1, "{}", page.body);
    assert!(shown[0].2, "{}", page.body);

    // What they do is not done, and the page says so.
    let answer = cook.post(&router, GENERATE, &[]).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        answer.body.contains("data-command=\"failed\""),
        "{}",
        answer.body
    );
    assert!(cook.keeps("session") && cook.keeps(MARKER));

    // app restarted, the api still away: who reads is in its store, and
    // so are their recipes.
    app.stop().await;
    let app = App::open(api.addr, &dir.path().join("app.db"), APP_TOKEN).await;
    let router = app.router();
    let page = cook.get(&router, &crepes).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Crêpes"), "{}", page.body);
    let page = cook.get(&router, SETTINGS).await;
    assert_eq!(devices(&page.body).len(), 1, "{}", page.body);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn what_a_user_does_is_handed_to_the_api() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let commands = app.commands();
    let token = api.root_token().await;
    let name = async || {
        let (status, body) = api
            .call(
                reqwest::Method::GET,
                "/v1/account",
                Some(&token),
                Value::Null,
            )
            .await;
        assert_eq!(status, 200, "{body}");
        body["user"]["name"].as_str().unwrap().to_owned()
    };
    let profile = ["account", "profile"];
    let root = Asking {
        language: "fr",
        token: Some(&token),
    };

    // A command is sent as who asks, and the api does it.
    commands
        .command(
            root,
            reqwest::Method::PUT,
            &profile,
            Some(&json!({ "name": "Root of the tests" })),
        )
        .await
        .unwrap();
    assert_eq!(name().await, "Root of the tests");

    // What it refuses of a field comes back under the field, worded in
    // the language that was asked for, and nothing is written.
    let err = commands
        .command(
            root,
            reqwest::Method::PUT,
            &profile,
            Some(&json!({ "name": "n".repeat(256) })),
        )
        .await
        .unwrap_err();
    let CommandError::Refused(refusal) = err else {
        panic!("{err:?}");
    };
    assert_eq!(
        (refusal.status, refusal.code.as_str()),
        (422, "validation_failed")
    );
    assert_eq!(refusal.message, "Certains champs ne sont pas valides.");
    let field = refusal.field("name").expect("the name is refused");
    assert!(field.contains("255"), "{field}");
    assert_eq!(refusal.field("email"), None);
    assert!(!refusal.signed_out());
    assert_eq!(name().await, "Root of the tests");
    let english = Asking {
        language: "en",
        ..root
    };
    let err = commands
        .command(
            english,
            reqwest::Method::PUT,
            &profile,
            Some(&json!({ "name": "" })),
        )
        .await
        .unwrap_err();
    let CommandError::Refused(refusal) = err else {
        panic!("{err:?}");
    };
    assert_eq!(refusal.message, "Some fields are not valid.");

    // A command that takes no body, and one of nobody: the session ended.
    commands
        .command(
            root,
            reqwest::Method::POST,
            &["auth", "sign-out"],
            None::<&()>,
        )
        .await
        .unwrap();
    let err = commands
        .command(
            root,
            reqwest::Method::PUT,
            &profile,
            Some(&json!({ "name": "Nobody" })),
        )
        .await
        .unwrap_err();
    let CommandError::Refused(refusal) = err else {
        panic!("{err:?}");
    };
    assert!(refusal.signed_out(), "{refusal:?}");

    // An api that is away is not one that refused.
    app.api = NOWHERE.to_owned();
    let err = app
        .commands()
        .command(
            root,
            reqwest::Method::PUT,
            &profile,
            Some(&json!({ "name": "Nobody" })),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CommandError::Unreachable(_)), "{err:?}");

    app.stop().await;
    api.shutdown().await;
}

/// Where a recipe is written, imported, and the list of them.
/// Where every recipe is listed: on the screen of the dishes.
const RECIPES: &str = "/dishes?show=recipes";
const NEW_RECIPE: &str = "/recipes/new";
const IMPORT: &str = "/recipes/import";

/// A page of the web that holds a recipe, and where it says its picture is.
const PAGE: &str = "https://recipes.example.com/toast";
const PICTURE: &str = "https://cdn.example.com/img/toast.png";

/// A page that describes a recipe the way schema.org says to.
fn page_of_toast() -> String {
    let recipe = json!({
        "@context": "https://schema.org",
        "@type": "Recipe",
        "name": "Toast",
        "image": PICTURE,
        "recipeIngredient": ["2 slices of bread"],
        "recipeInstructions": "Toast the bread.",
    });
    format!(r#"<html><head><script type="application/ld+json">{recipe}</script></head></html>"#)
}

/// What the form posts of crêpes: a row left blank among the ingredients,
/// and one after the steps.
const CREPES: [(&str, &str); 24] = [
    ("title", "Crêpes"),
    ("description", "Thin ones."),
    ("prep_minutes", "10"),
    ("cook_minutes", "20"),
    ("servings", "6"),
    ("ingredient_quantity", "250"),
    ("ingredient_unit", "g"),
    ("ingredient_name", "flour"),
    ("ingredient_note", "sifted"),
    ("ingredient_quantity", "0,5"),
    ("ingredient_unit", "l"),
    ("ingredient_name", "milk"),
    ("ingredient_quantity", ""),
    ("ingredient_unit", ""),
    ("ingredient_name", ""),
    ("ingredient_quantity", ""),
    ("ingredient_unit", ""),
    ("ingredient_name", "salt"),
    ("instruction_text", "Mix everything."),
    ("instruction_timer_minutes", ""),
    ("instruction_text", "Let it rest."),
    ("instruction_timer_minutes", "30"),
    ("instruction_text", ""),
    ("instruction_timer_minutes", ""),
];

/// The id of the recipe an answer sends the browser to.
fn recipe_sent_to(answer: &Answer) -> String {
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let id = answer.location.strip_prefix("/recipes/");
    id.unwrap_or_else(|| panic!("sent to {}", answer.location))
        .to_owned()
}

/// A step as the form of a recipe posts its row: its text, the picture it
/// keeps, whether that one is to be taken off, and the one chosen for it.
fn step_row<'a>(
    text: &'a str,
    kept: Option<&'a str>,
    remove: bool,
    chosen: Option<&'a [u8]>,
) -> Vec<Part<'a>> {
    let mut row = vec![
        Part::Field("instruction_text", text),
        Part::Field("instruction_timer_minutes", ""),
    ];
    row.extend(kept.map(|id| Part::Field("instruction_picture_id", id)));
    row.extend(remove.then_some(Part::Field("instruction_remove_picture", "1")));
    row.push(Part::File(File {
        field: "instruction_picture",
        name: "step.png",
        content_type: "image/png",
        bytes: chosen,
    }));
    row
}

/// What the form on `page` keeps the picture of a step by: the first one
/// it holds.
fn step_picture_kept(page: &str) -> Option<String> {
    let field = page.find("name=\"instruction_picture_id\"")?;
    let from = field + page[field..].find("value=\"")? + "value=\"".len();
    let to = from + page[from..].find('"')?;
    Some(page[from..to].to_owned())
}

#[tokio::test]
async fn a_user_gives_the_steps_of_a_recipe_their_pictures() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let head = || vec![Part::Field("title", "Toast"), Part::Field("servings", "2")];
    let large = format!("src=\"{PICTURES}/v1/images/1200/");
    let small = format!("src=\"{PICTURES}/v1/images/400/");

    // Every row of the form takes a picture.
    let page = cook.get(&router, NEW_RECIPE).await.body;
    assert_eq!(count(&page, "name=\"instruction_picture\""), 3, "{page}");
    assert!(!page.contains("instruction_picture_id"), "{page}");

    // Written with a picture on its first step: the recipe shows it with
    // the step, where it is read and where it is cooked.
    let picture = png(1600, 1200, [200, 120, 40]);
    let mut parts = head();
    parts.extend(step_row("Slice the bread.", None, false, Some(&picture)));
    parts.extend(step_row("Toast it.", None, false, None));
    // A picture chosen on a row left blank is nobody's.
    parts.extend(step_row("", None, false, Some(&picture)));
    let answer = cook.parts(&router, NEW_RECIPE, &parts).await;
    let id = recipe_sent_to(&answer);
    let at = format!("/recipes/{id}");
    let edit = format!("{at}/edit");
    for path in [at.clone(), format!("{at}/cook")] {
        let page = cook.get(&router, &path).await.body;
        assert_eq!(count(&page, "data-step-picture"), 1, "{page}");
        assert_eq!(count(&page, &large), 1, "{page}");
        assert!(
            page.contains("width=\"1200\"") && page.contains("height=\"900\""),
            "{page}"
        );
        // The picture comes with the first step.
        let shown = page.find("data-step-picture").unwrap();
        assert!(shown < page.find("Toast it.").unwrap(), "{page}");
    }

    // Its form shows the picture in the row of its step, and what keeps it.
    let page = cook.get(&router, &edit).await.body;
    assert!(page.contains("data-step-picture=\"0\""), "{page}");
    assert_eq!(count(&page, &small), 1, "{page}");
    assert_eq!(count(&page, "name=\"instruction_remove_picture\""), 1);
    let kept = step_picture_kept(&page).unwrap();

    // Asking for more rows keeps it where it is.
    let mut parts = head();
    parts.extend(step_row("Slice the bread.", Some(&kept), false, None));
    parts.push(Part::Field("more", "rows"));
    let page = cook.parts(&router, &edit, &parts).await.body;
    assert!(page.contains("data-step-picture=\"0\""), "{page}");
    assert_eq!(step_picture_kept(&page).as_deref(), Some(kept.as_str()));

    // Rewritten with its steps the other way round: the picture follows
    // its step, and the other step is given one.
    let other = png(300, 600, [20, 20, 200]);
    let mut parts = head();
    parts.extend(step_row("Toast it.", None, false, Some(&other)));
    parts.extend(step_row("Slice the bread.", Some(&kept), false, None));
    let answer = cook.parts(&router, &edit, &parts).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert_eq!(count(&page, "data-step-picture"), 2, "{page}");
    assert!(
        page.contains("width=\"300\"") && page.contains("height=\"600\""),
        "{page}"
    );
    let page = cook.get(&router, &edit).await.body;
    assert!(page.contains("data-step-picture=\"0\""), "{page}");
    assert!(page.contains("data-step-picture=\"1\""), "{page}");
    let first = step_picture_kept(&page).unwrap();
    assert_ne!(first, kept);

    // What is not a picture is refused: the recipe is rewritten without
    // it, and the form keeps the pictures the steps have.
    let mut parts = head();
    parts.extend(step_row("Toast it.", Some(&first), false, None));
    parts.extend(step_row(
        "Slice the bread.",
        Some(&kept),
        false,
        Some(b"not a picture"),
    ));
    let Answer {
        status, body: page, ..
    } = cook.parts(&router, &edit, &parts).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-saved=\"without-picture\""), "{page}");
    assert!(page.contains("data-code=\"unsupported_image\""), "{page}");
    assert!(page.contains("data-step-picture=\"0\""), "{page}");
    assert!(page.contains("data-step-picture=\"1\""), "{page}");

    // Taken off the first step, the second one's left where it is.
    let mut parts = head();
    parts.extend(step_row("Toast it.", Some(&first), true, None));
    parts.extend(step_row("Slice the bread.", Some(&kept), false, None));
    let answer = cook.parts(&router, &edit, &parts).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert_eq!(count(&page, "data-step-picture"), 1, "{page}");
    assert!(page.contains("width=\"1200\""), "{page}");
    let page = cook.get(&router, &edit).await.body;
    assert!(!page.contains("data-step-picture=\"0\""), "{page}");
    assert!(page.contains("data-step-picture=\"1\""), "{page}");

    // A row saved without what keeps its picture has none.
    let mut parts = head();
    parts.extend(step_row("Toast it.", None, false, None));
    parts.extend(step_row("Slice the bread.", None, false, None));
    let answer = cook.parts(&router, &edit, &parts).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert!(!page.contains("data-step-picture"), "{page}");

    app.stop().await;
    api.shutdown().await;
}

/// How many recipes app has followed into `db`, whoever's they are.
async fn followed(db: &Db) -> u64 {
    let count: i64 = db
        .fetch_scalar("SELECT count(*) FROM recipes", ())
        .await
        .unwrap();
    count as u64
}

/// How many times `what` is in `page`.
fn count(page: &str, what: &str) -> usize {
    page.matches(what).count()
}

#[tokio::test]
async fn a_user_writes_a_recipe_with_its_picture_rewrites_it_and_deletes_it() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;

    // Nothing yet, and the two ways to a first recipe.
    let page = cook.get(&router, RECIPES).await.body;
    assert!(page.contains("data-empty"), "{page}");
    assert!(page.contains("You have no recipe yet."), "{page}");
    assert!(link(&page, NEW_RECIPE).is_some(), "{page}");
    assert!(link(&page, IMPORT).is_some(), "{page}");

    let Answer {
        status, body: page, ..
    } = cook.get(&router, NEW_RECIPE).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>New recipe — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("enctype=\"multipart/form-data\""), "{page}");
    assert!(page.contains("action=\"/recipes/new\""), "{page}");
    assert!(page.contains("name=\"picture\""), "{page}");
    assert_eq!(count(&page, "name=\"ingredient_name\""), 6, "{page}");
    assert_eq!(count(&page, "name=\"instruction_text\""), 3, "{page}");
    // The recipes are on the screen of the dishes: it is the one being
    // read on the pages of a recipe.
    let screen = link(&page, DISHES).unwrap();
    assert!(screen.contains("aria-current=\"page\""), "{screen}");

    // Written with its picture: the browser is sent to it, and app shows
    // it from what it followed.
    let picture = png(1600, 1200, [200, 120, 40]);
    let answer = cook
        .write(&router, NEW_RECIPE, &CREPES, Some(&picture))
        .await;
    let id = recipe_sent_to(&answer);
    let at = format!("/recipes/{id}");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &at).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(">Crêpes</h1>"), "{page}");
    assert!(page.contains("Thin ones."), "{page}");
    assert!(page.contains("data-prep=\"10\""), "{page}");
    assert!(page.contains("data-cook=\"20\""), "{page}");
    assert!(page.contains("data-servings=\"6\""), "{page}");
    // The row left blank is no ingredient, nor the one after the steps a
    // step.
    assert!(page.contains("data-ingredients=\"3\""), "{page}");
    assert!(page.contains("data-ingredient=\"250 g flour\""), "{page}");
    assert!(page.contains("data-ingredient=\"0.5 l milk\""), "{page}");
    assert!(page.contains("data-ingredient=\"salt\""), "{page}");
    // What is said of an ingredient beside its name, under it: of the
    // flour alone.
    assert_eq!(count(&page, "data-note=\"\">sifted<"), 1, "{page}");
    assert_eq!(count(&page, "data-note"), 1, "{page}");
    let edit = cook.get(&router, &format!("{at}/edit")).await.body;
    assert!(edit.contains("value=\"sifted\""), "{edit}");
    assert!(page.contains("data-instructions=\"2\""), "{page}");
    assert!(page.contains("Let it rest."), "{page}");
    assert!(page.contains("data-timer=\"30\""), "{page}");
    // Its picture, where the browsers reach the api, in the larger size.
    let large = format!("src=\"{PICTURES}/v1/images/1200/");
    assert!(page.contains(&large), "{page}");
    assert!(
        page.contains("width=\"1200\"") && page.contains("height=\"900\""),
        "{page}"
    );
    assert!(link(&page, &format!("{at}/edit")).is_some(), "{page}");

    // In the list, with the smaller size of its picture, once app followed
    // both into its table.
    let listed = format!("data-recipe=\"{id}\"");
    let small = format!("src=\"{PICTURES}/v1/images/400/");
    let page = cook
        .read_once(&app, &router, RECIPES, "the recipe to be listed", |page| {
            page.contains(&listed) && page.contains(&small)
        })
        .await;
    assert!(link(&page, &at).unwrap().contains("Crêpes"), "{page}");
    assert!(page.contains("data-minutes=\"30\""), "{page}");
    assert!(page.contains("data-servings=\"6\""), "{page}");
    assert!(!page.contains("data-empty"), "{page}");

    // Searched by title or by ingredient, whatever the case and the
    // accents.
    for q in ["crepe", "MILK", "%C3%AApes"] {
        let page = cook.get(&router, &format!("{RECIPES}&q={q}")).await.body;
        assert!(
            page.contains(&format!("data-recipe=\"{id}\"")),
            "{q}: {page}"
        );
    }
    let page = cook
        .get(&router, "/dishes?show=recipes&q=butter")
        .await
        .body;
    assert!(!page.contains("data-recipe="), "{page}");
    assert!(page.contains("No recipe is found."), "{page}");
    assert!(page.contains("value=\"butter\""), "{page}");

    // Its form holds what it says, and a few rows more.
    let edit = format!("{at}/edit");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &edit).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(&format!("action=\"{edit}\"")), "{page}");
    assert!(page.contains("value=\"Crêpes\""), "{page}");
    assert!(page.contains("value=\"0.5\""), "{page}");
    assert!(page.contains("value=\"salt\""), "{page}");
    assert!(page.contains("Let it rest."), "{page}");
    assert_eq!(count(&page, "name=\"ingredient_name\""), 6, "{page}");
    assert!(page.contains("name=\"remove_picture\""), "{page}");

    // Rewritten as a whole, its picture taken off.
    let rewritten = [
        ("title", "Crêpes Suzette"),
        ("servings", "2"),
        ("ingredient_quantity", "3"),
        ("ingredient_unit", ""),
        ("ingredient_name", "oranges"),
        ("instruction_text", "Flambé."),
        ("instruction_timer_minutes", ""),
        ("remove_picture", "1"),
    ];
    let answer = cook.write(&router, &edit, &rewritten, None).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">Crêpes Suzette</h1>"), "{page}");
    assert!(page.contains("data-ingredients=\"1\""), "{page}");
    assert!(page.contains("data-ingredient=\"3 oranges\""), "{page}");
    assert!(!page.contains("flour"), "{page}");
    assert!(!page.contains("Thin ones."), "{page}");
    assert!(!page.contains("data-prep"), "{page}");
    assert!(!page.contains("data-picture"), "{page}");

    // Saved as it stands: nothing to wait for, and the browser is sent on.
    let answer = cook.write(&router, &edit, &rewritten[..7], None).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));

    // Given another picture from its form.
    let picture = png(300, 600, [20, 20, 200]);
    let answer = cook
        .write(&router, &edit, &rewritten[..7], Some(&picture))
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(&large), "{page}");
    assert!(
        page.contains("width=\"300\"") && page.contains("height=\"600\""),
        "{page}"
    );

    // Deleted for good: the list says so, and the recipe is nowhere, though
    // its row may still be there.
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    let gone = format!("/dishes?show=recipes&done=deleted&gone={id}");
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, gone.as_str()));
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"deleted\""), "{page}");
    assert!(page.contains("data-empty"), "{page}");
    for gone in [at.as_str(), edit.as_str()] {
        assert_eq!(
            cook.get(&router, gone).await.status,
            StatusCode::NOT_FOUND,
            "{gone}"
        );
    }
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn what_the_api_refuses_of_a_recipe_is_said_on_its_form() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "fr").await;

    // A field the api refuses is said under it, a row under the row, in
    // the language of the page, and what was typed is still there.
    let refused = [
        ("title", ""),
        ("description", "Fines."),
        ("servings", "0"),
        ("ingredient_quantity", "2"),
        ("ingredient_unit", ""),
        ("ingredient_name", ""),
        ("instruction_text", "Tout mélanger."),
        ("instruction_timer_minutes", "0"),
    ];
    let Answer {
        status, body: page, ..
    } = cook.write(&router, NEW_RECIPE, &refused, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"validation_failed\""), "{page}");
    assert!(
        page.contains("Certains champs ne sont pas valides."),
        "{page}"
    );
    for field in ["title", "servings", "ingredients[0]", "instructions[0]"] {
        assert!(
            page.contains(&format!("data-field=\"{field}\"")),
            "{field}: {page}"
        );
    }
    assert!(!page.contains("data-field=\"description\""), "{page}");
    assert!(page.contains("Fines."), "{page}");
    assert!(page.contains("Tout mélanger."), "{page}");
    assert!(page.contains("action=\"/recipes/new\""), "{page}");

    // What is not a number is the api's to refuse too.
    let mut typed = CREPES;
    typed[5] = ("ingredient_quantity", "beaucoup");
    let Answer {
        status, body: page, ..
    } = cook.write(&router, NEW_RECIPE, &typed, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"invalid_request\""), "{page}");
    assert!(page.contains("value=\"beaucoup\""), "{page}");

    // Asking for more rows writes nothing: the form comes back as it was
    // typed, longer.
    let mut more = CREPES.to_vec();
    more.push(("more", "rows"));
    let Answer {
        status, body: page, ..
    } = cook.write(&router, NEW_RECIPE, &more, None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("value=\"Crêpes\""), "{page}");
    assert!(page.contains("value=\"milk\""), "{page}");
    assert_eq!(count(&page, "name=\"ingredient_name\""), 12, "{page}");
    assert_eq!(count(&page, "name=\"instruction_text\""), 7, "{page}");

    // Nothing was written so far.
    let page = cook.get(&router, RECIPES).await.body;
    assert!(page.contains("data-empty"), "{page}");
    app.holds(0).await;

    // What is not a picture is refused, and the recipe is written without
    // it: the form says both, and rewrites the recipe from then on.
    let Answer {
        status, body: page, ..
    } = cook
        .write(&router, NEW_RECIPE, &CREPES, Some(b"not a picture"))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-saved=\"without-picture\""), "{page}");
    assert!(page.contains("data-code=\"unsupported_image\""), "{page}");
    let id = app
        .settles("the recipe to be followed", || async {
            let page = cook.clone().get(&router, RECIPES).await.body;
            let from = page.find("data-recipe=\"")? + "data-recipe=\"".len();
            let to = from + page[from..].find('"')?;
            Some(page[from..to].to_owned())
        })
        .await;
    assert!(
        page.contains(&format!("action=\"/recipes/{id}/edit\"")),
        "{page}"
    );
    let page = cook.get(&router, &format!("/recipes/{id}")).await.body;
    assert!(page.contains(">Crêpes</h1>"), "{page}");
    assert!(!page.contains("data-picture"), "{page}");

    // The api away: the form says so, as it was typed.
    app.api = NOWHERE.to_owned();
    let away = app.router();
    // Who reads is asked of the api too: nothing is let through.
    let answer = cook.write(&away, NEW_RECIPE, &CREPES, None).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_imports_a_recipe_by_pasting_the_address_of_its_page() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.web.put(PAGE, &page_of_toast());
    api.web.put_image(PICTURE, &png(800, 600, [180, 140, 90]));
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;

    let Answer {
        status, body: page, ..
    } = cook.get(&router, IMPORT).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Import a recipe — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("name=\"url\""), "{page}");
    // Nothing else is asked.
    assert!(!page.contains("data-page"), "{page}");

    // The address is all it takes: the recipe is the user's, with the
    // picture of the page.
    let answer = cook.import(&router, &[("url", PAGE)]).await;
    let id = recipe_sent_to(&answer);
    let at = format!("/recipes/{id}");
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">Toast</h1>"), "{page}");
    assert!(page.contains("data-ingredients=\"1\""), "{page}");
    assert!(page.contains("bread"), "{page}");
    assert!(page.contains("Toast the bread."), "{page}");
    assert!(
        page.contains(&format!("src=\"{PICTURES}/v1/images/1200/")),
        "{page}"
    );
    // Nothing says where it came from.
    assert!(!page.contains("recipes.example.com"), "{page}");
    let page = cook.get(&router, RECIPES).await.body;
    assert!(link(&page, &at).unwrap().contains("Toast"), "{page}");

    // It is rewritten and deleted as one that was written by hand: the same
    // form, the same buttons.
    let written = cook.write(&router, NEW_RECIPE, &CREPES, None).await;
    let written = format!("/recipes/{}", recipe_sent_to(&written));
    let actions = |page: &str, at: &str| {
        (
            link(page, &format!("{at}/edit")).is_some(),
            page.contains(&format!("action=\"{at}/delete\"")),
        )
    };
    let by_hand = cook.get(&router, &written).await.body;
    assert_eq!(
        actions(&page_at(&mut cook, &router, &at).await, &at),
        (true, true)
    );
    assert_eq!(actions(&by_hand, &written), (true, true));
    let edit = format!("{at}/edit");
    let page = cook.get(&router, &edit).await.body;
    assert!(page.contains("value=\"Toast\""), "{page}");
    assert!(page.contains("name=\"remove_picture\""), "{page}");
    let rewritten = [
        ("title", "French toast"),
        ("servings", "2"),
        ("ingredient_quantity", "2"),
        ("ingredient_unit", ""),
        ("ingredient_name", "eggs"),
    ];
    let answer = cook.write(&router, &edit, &rewritten, None).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">French toast</h1>"), "{page}");
    assert!(page.contains("data-ingredient=\"2 eggs\""), "{page}");
    // Its picture stays: the form did not take it off.
    assert!(page.contains("data-picture"), "{page}");

    // A page the api cannot read, and an address that is not one, are said
    // as the api words them, what was typed still there.
    let nowhere = "https://recipes.example.com/nothing";
    let Answer {
        status, body: page, ..
    } = cook.import(&router, &[("url", nowhere)]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"page_unreachable\""), "{page}");
    assert!(page.contains("This page could not be read."), "{page}");
    assert!(page.contains(&format!("value=\"{nowhere}\"")), "{page}");
    api.web
        .put(nowhere, "<html><body>Nothing to cook.</body></html>");
    let page = cook.import(&router, &[("url", nowhere)]).await.body;
    assert!(page.contains("data-code=\"no_recipe_on_page\""), "{page}");
    let page = cook.import(&router, &[("url", "toast")]).await.body;
    assert!(page.contains("data-field=\"url\""), "{page}");
    assert!(
        page.contains("This is not the address of a web page."),
        "{page}"
    );

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_imports_a_recipe_from_a_page_the_api_cannot_fetch() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    // The site answers nobody but its picture's.
    api.web.put_image(PICTURE, &png(800, 600, [180, 140, 90]));
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;

    // The page the api could not fetch is asked of the person: its source,
    // or the file it was saved as.
    let Answer {
        status, body: page, ..
    } = cook.import(&router, &[("url", PAGE)]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"page_unreachable\""), "{page}");
    assert!(page.contains("data-page=\"asked\""), "{page}");
    assert!(page.contains("name=\"html\""), "{page}");
    assert!(page.contains("name=\"page\""), "{page}");
    assert!(page.contains("enctype=\"multipart/form-data\""), "{page}");
    assert!(page.contains(&format!("value=\"{PAGE}\"")), "{page}");

    // Neither given, the api is asked to fetch it again.
    let fields = [("url", PAGE), ("html", "  ")];
    let page = cook.import_page(&router, &fields, None).await.body;
    assert!(page.contains("data-code=\"page_unreachable\""), "{page}");
    assert!(page.contains("data-page=\"asked\""), "{page}");

    // A source that holds no recipe is said so, the page still asked.
    let fields = [
        ("url", PAGE),
        ("html", "<html><body>Nothing.</body></html>"),
    ];
    let page = cook.import_page(&router, &fields, None).await.body;
    assert!(page.contains("data-code=\"no_recipe_on_page\""), "{page}");
    assert!(page.contains("data-page=\"asked\""), "{page}");

    // One past what the api takes is not handed to it.
    let heavy = format!("<html>{}</html>", " ".repeat(4 * 1024 * 1024));
    let fields = [("url", PAGE), ("html", heavy.as_str())];
    let Answer {
        status, body: page, ..
    } = cook.import_page(&router, &fields, None).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{page}");
    assert!(page.contains("data-field=\"html\""), "{page}");
    assert!(page.contains("more than 4 MB"), "{page}");
    let fields = [("url", PAGE), ("html", "")];
    let answer = cook
        .import_page(&router, &fields, Some(heavy.as_bytes()))
        .await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);

    // The source pasted makes the recipe, with the picture the page names.
    let toast = page_of_toast();
    let fields = [("url", PAGE), ("html", toast.as_str())];
    let answer = cook.import_page(&router, &fields, None).await;
    let at = format!("/recipes/{}", recipe_sent_to(&answer));
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">Toast</h1>"), "{page}");
    assert!(page.contains("Toast the bread."), "{page}");
    assert!(page.contains("data-picture"), "{page}");

    // So does the page saved as a file, which is read before what is
    // pasted.
    let fields = [("url", PAGE), ("html", "<html></html>")];
    let answer = cook
        .import_page(&router, &fields, Some(toast.as_bytes()))
        .await;
    let other = format!("/recipes/{}", recipe_sent_to(&answer));
    assert_ne!(other, at);
    let page = cook.get(&router, &other).await.body;
    assert!(page.contains(">Toast</h1>"), "{page}");

    app.stop().await;
    api.shutdown().await;
}

/// The page at `path`, as `browser` reads it.
async fn page_at(browser: &mut Browser, router: &Router, path: &str) -> String {
    browser.get(router, path).await.body
}

#[tokio::test]
async fn a_recipe_is_its_owners_alone() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    // Someone else's.
    let soup = api.write_recipe("Soup").await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    app.holds(1).await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let at = format!("/recipes/{soup}");
    let edit = format!("{at}/edit");

    // Not in the list, searched for or not, and not found at its address.
    for list in [RECIPES, "/dishes?show=recipes&q=soup"] {
        let page = cook.get(&router, list).await.body;
        assert!(!page.contains("Soup"), "{page}");
        assert!(page.contains("data-empty"), "{page}");
    }
    for path in [at.as_str(), edit.as_str()] {
        let Answer { status, body, .. } = cook.get(&router, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(!body.contains("Soup"), "{body}");
    }

    // Nor rewritten, nor deleted: the api refuses, and the recipe stays.
    let answer = cook.write(&router, &edit, &CREPES, None).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    app.holds(1).await;

    // Nobody reads anything of the recipes without signing in.
    for path in [RECIPES, NEW_RECIPE, IMPORT, at.as_str()] {
        let (status, location, _) = get(&router, path, "en").await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, SIGN_IN)
        );
    }
    let answer = Browser::reading("en")
        .write(&router, NEW_RECIPE, &CREPES, None)
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_list_of_the_recipes_is_read_a_page_at_a_time() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    for nth in 0..26 {
        let title = if nth % 2 == 0 { "Soup" } else { "Tart" };
        let recipe = json!({ "title": format!("{title} {nth}"), "servings": 2 });
        let (status, body) = api
            .call(reqwest::Method::POST, "/v1/recipes", Some(&token), recipe)
            .await;
        assert_eq!(status, 201, "{body}");
    }
    app.holds(26).await;

    // The most recent first, and the way to those that follow.
    let page = cook.get(&router, RECIPES).await.body;
    assert_eq!(count(&page, "data-recipe="), 24, "{page}");
    let from = page.find("data-more").expect("a page beyond");
    let more = &page[page[..from].rfind("<a ").unwrap()..from];
    let from = more.find("href=\"").unwrap() + "href=\"".len();
    let next = more[from..from + more[from..].find('"').unwrap()].replace("&amp;", "&");
    let rest = cook.get(&router, &next).await.body;
    assert_eq!(count(&rest, "data-recipe="), 2, "{rest}");
    assert!(!rest.contains("data-more"), "{rest}");
    // No recipe twice, none left out.
    for nth in 0..26 {
        let title = format!(" {nth}</h2>");
        assert_eq!(count(&page, &title) + count(&rest, &title), 1, "{nth}");
    }

    // A search is read the same way.
    let page = cook.get(&router, "/dishes?show=recipes&q=tart").await.body;
    assert_eq!(count(&page, "data-recipe="), 13, "{page}");
    assert!(!page.contains("Soup"), "{page}");
    assert!(!page.contains("data-more"), "{page}");

    app.stop().await;
    api.shutdown().await;
}

/// Where a dish is composed, and the list of them.
const DISHES: &str = "/dishes";
const NEW_DISH: &str = "/dishes/new";

/// Writes a recipe of whoever `token` signs in, at the api; its id.
async fn recipe_of(api: &Api, token: &str, title: &str) -> String {
    let recipe = json!({ "title": title, "servings": 2 });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/recipes", Some(token), recipe)
        .await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

/// Where each of `whats` is in `page`: all of them are, in that order.
fn in_order(page: &str, whats: &[String]) -> bool {
    let places: Option<Vec<usize>> = whats.iter().map(|what| page.find(what.as_str())).collect();
    places.is_some_and(|places| places.is_sorted())
}

#[tokio::test]
async fn a_user_composes_a_dish_of_their_recipes_recomposes_it_and_deletes_it() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;

    // Nothing yet, not a recipe to make a dish of: the way to a first one,
    // and to a first dish.
    let page = cook.get(&router, DISHES).await.body;
    assert!(page.contains("data-empty"), "{page}");
    assert!(page.contains("A dish is made of your recipes"), "{page}");
    assert!(!page.contains("role=\"search\""), "{page}");
    for add in [NEW_DISH, NEW_RECIPE, IMPORT] {
        assert!(link(&page, add).is_some(), "{add} in {page}");
    }

    // A dish is composed of recipes: without any, the form leads to one.
    let Answer {
        status, body: page, ..
    } = cook.get(&router, NEW_DISH).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>New dish — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("data-others=\"no-recipe\""), "{page}");
    assert!(link(&page, NEW_RECIPE).is_some(), "{page}");
    // The dishes screen is the one being read on the pages under it.
    let screen = link(&page, DISHES).unwrap();
    assert!(screen.contains("aria-current=\"page\""), "{screen}");

    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    let roast = recipe_of(&api, &token, "Roast").await;
    let tart = recipe_of(&api, &token, "Tart").await;
    app.holds(3).await;
    let chosen = |id: &str| format!("data-chosen=\"{id}\"");
    let other = |id: &str| format!("data-other=\"{id}\"");

    // The recipes to pick among, none picked yet.
    let page = cook.get(&router, NEW_DISH).await.body;
    assert!(page.contains("action=\"/dishes/new\""), "{page}");
    assert!(page.contains("data-chosen=\"none\""), "{page}");
    for id in [&soup, &roast, &tart] {
        assert!(page.contains(&other(id)), "{page}");
    }

    // Searching writes nothing: the form comes back as it was left, what
    // was ticked part of the dish, the others those the search finds.
    let searched = [
        ("name", "Sunday"),
        ("recipe_ids", roast.as_str()),
        ("q", "TART"),
        ("search", "1"),
    ];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, NEW_DISH, &searched).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("value=\"Sunday\""), "{page}");
    assert!(page.contains("value=\"TART\""), "{page}");
    assert!(page.contains(&chosen(&roast)), "{page}");
    assert!(page.contains(&other(&tart)), "{page}");
    assert!(!page.contains(&other(&soup)), "{page}");
    assert!(!page.contains(&other(&roast)), "{page}");
    let page = cook
        .post(
            &router,
            NEW_DISH,
            &[("name", ""), ("q", "butter"), ("search", "1")],
        )
        .await
        .body;
    assert!(page.contains("data-others=\"none\""), "{page}");

    // A recipe is moved before the one it follows, or after the next.
    let moved = [
        ("name", "Sunday"),
        ("recipe_ids", roast.as_str()),
        ("recipe_ids", tart.as_str()),
        ("up", tart.as_str()),
    ];
    let page = cook.post(&router, NEW_DISH, &moved).await.body;
    assert!(in_order(&page, &[chosen(&tart), chosen(&roast)]), "{page}");
    assert!(page.contains(&other(&soup)), "{page}");
    let mut back = moved;
    back[3] = ("down", tart.as_str());
    let page = cook.post(&router, NEW_DISH, &back).await.body;
    assert!(in_order(&page, &[chosen(&roast), chosen(&tart)]), "{page}");
    // The last stays the last.
    back[3] = ("down", roast.as_str());
    back.swap(1, 2);
    let page = cook.post(&router, NEW_DISH, &back).await.body;
    assert!(in_order(&page, &[chosen(&tart), chosen(&roast)]), "{page}");

    // Nothing was written so far.
    let page = cook.get(&router, DISHES).await.body;
    assert!(page.contains("data-empty"), "{page}");

    // Composed: the browser is sent to it, and app shows it from what it
    // followed, its recipes in the order they were picked in.
    let composed = [
        ("name", " Sunday roast "),
        ("recipe_ids", tart.as_str()),
        ("recipe_ids", roast.as_str()),
    ];
    let answer = cook.post(&router, NEW_DISH, &composed).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let at = answer.location.clone();
    let id = at.strip_prefix("/dishes/").expect("sent to the dish");
    let recipe = |id: &str| format!("data-recipe=\"{id}\"");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &at).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(">Sunday roast</h1>"), "{page}");
    assert!(page.contains("data-recipes=\"2\""), "{page}");
    assert!(in_order(&page, &[recipe(&tart), recipe(&roast)]), "{page}");
    // Each leads to the recipe.
    let part = link(&page, &format!("/recipes/{roast}")).unwrap();
    assert!(part.contains("Roast"), "{part}");
    assert!(link(&page, &format!("{at}/edit")).is_some(), "{page}");

    // In the list, with what it is made of, and searched by name whatever
    // the case.
    let page = cook.get(&router, DISHES).await.body;
    assert!(page.contains(&format!("data-dish=\"{id}\"")), "{page}");
    let card = link(&page, &at).unwrap();
    assert!(card.contains("Sunday roast"), "{card}");
    assert!(card.contains("data-recipes=\"2\""), "{card}");
    assert!(card.contains("Tart · Roast"), "{card}");
    assert!(!page.contains("data-empty"), "{page}");
    let page = cook.get(&router, "/dishes?q=SUNDAY").await.body;
    assert!(page.contains(&format!("data-dish=\"{id}\"")), "{page}");
    let page = cook.get(&router, "/dishes?q=tart").await.body;
    assert!(!page.contains("data-dish="), "{page}");
    assert!(page.contains("No dish is found."), "{page}");

    // Its form holds what it is made of, and the recipes it is not.
    let edit = format!("{at}/edit");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &edit).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Edit the dish — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains(&format!("action=\"{edit}\"")), "{page}");
    assert!(page.contains("value=\"Sunday roast\""), "{page}");
    assert!(in_order(&page, &[chosen(&tart), chosen(&roast)]), "{page}");
    assert!(page.contains(&other(&soup)), "{page}");
    assert_eq!(count(&page, "data-other="), 1, "{page}");

    // Recomposed as a whole: a recipe taken out, another put in.
    let recomposed = [
        ("name", "Roast and soup"),
        ("recipe_ids", roast.as_str()),
        ("recipe_ids", soup.as_str()),
    ];
    let answer = cook.post(&router, &edit, &recomposed).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">Roast and soup</h1>"), "{page}");
    assert!(in_order(&page, &[recipe(&roast), recipe(&soup)]), "{page}");
    assert!(!page.contains(&recipe(&tart)), "{page}");

    // Saved as it stands: nothing to wait for, and the browser is sent on.
    let answer = cook.post(&router, &edit, &recomposed).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, at.as_str()));

    // A recipe that is deleted leaves the dish, which stays: once app
    // followed the recipe out of its table.
    let answer = cook
        .post(&router, &format!("/recipes/{roast}/delete"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook
        .read_once(&app, &router, &at, "the recipe to leave the dish", |page| {
            page.contains("data-recipes=\"1\"")
        })
        .await;
    assert!(!page.contains(&recipe(&roast)), "{page}");
    // The api takes it out a moment later, and app follows.
    let left = json!([soup]).to_string();
    app.settles("the recipe to be taken out of the dish", || async {
        let named: String = app
            .db
            .fetch_scalar("SELECT recipe_ids FROM dishes WHERE id = ?1", (id,))
            .await
            .unwrap();
        (named == left).then_some(())
    })
    .await;
    let answer = cook
        .post(&router, &format!("/recipes/{soup}/delete"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook
        .read_once(
            &app,
            &router,
            &at,
            "the last recipe to leave the dish",
            |page| page.contains("data-recipes=\"0\""),
        )
        .await;
    assert!(page.contains("This dish has no recipe left."), "{page}");
    // The list reads the dish and the recipes from the tables of app: a
    // moment later than the dish's own page.
    cook.read_once(
        &app,
        &router,
        DISHES,
        "the list to show no recipe",
        |page| link(page, &at).is_some_and(|card| card.contains("No recipe")),
    )
    .await;

    // Deleted for good: the list says so, and the dish is nowhere, though
    // its row may still be there. The recipe it was not made of stays.
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    let gone = format!("/dishes?done=deleted&gone={id}");
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, gone.as_str()));
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"deleted\""), "{page}");
    assert!(page.contains("data-empty"), "{page}");
    for gone in [at.as_str(), edit.as_str()] {
        assert_eq!(
            cook.get(&router, gone).await.status,
            StatusCode::NOT_FOUND,
            "{gone}"
        );
    }
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let page = cook.get(&router, RECIPES).await.body;
    assert!(page.contains(&recipe(&tart)), "{page}");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_recipe_becomes_a_dish_in_one_tap_and_joins_another() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    let roast = recipe_of(&api, &token, "Roast").await;
    app.holds(2).await;
    let at = format!("/recipes/{soup}");
    let roast_at = format!("/recipes/{roast}");

    // In no dish: the page says so, and offers to make one of it. There is
    // no dish to add it to.
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains("data-dishes=\"0\""), "{page}");
    assert!(page.contains("This recipe is in no dish yet."), "{page}");
    assert!(page.contains(&format!("action=\"{at}/dish\"")), "{page}");
    assert!(page.contains(">Make it a dish</button>"), "{page}");
    assert!(!page.contains("data-action=\"add-to-dish\""), "{page}");

    // One tap, nothing typed: the browser is sent back to the recipe,
    // which names the dish at once.
    let answer = cook.post(&router, &format!("{at}/dish"), &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let back = answer.location.clone();
    let dish = back
        .strip_prefix(&format!("{at}?done=dish&dish="))
        .expect("sent back to the recipe")
        .to_owned();
    let dish_at = format!("/dishes/{dish}");
    let page = cook.get(&router, &back).await.body;
    assert!(page.contains("data-done=\"dish\""), "{page}");
    assert!(page.contains("It is part of the dish"), "{page}");
    assert!(page.contains("data-dishes=\"1\""), "{page}");
    assert!(page.contains(&format!("data-dish=\"{dish}\"")), "{page}");
    assert!(link(&page, &dish_at).is_some(), "{page}");
    // Not offered a second time as it was the first.
    assert!(!page.contains(">Make it a dish</button>"), "{page}");

    // The dish is named after the recipe, which it holds alone.
    let page = cook.get(&router, &dish_at).await.body;
    assert!(page.contains(">Soup</h1>"), "{page}");
    assert!(page.contains("data-recipes=\"1\""), "{page}");
    assert!(page.contains(&format!("data-recipe=\"{soup}\"")), "{page}");

    // Another recipe is offered the dish, a moment later, and joins it,
    // served last.
    let offered = format!("<option value=\"{dish}\"");
    let page = cook
        .read_once(&app, &router, &roast_at, "the dish to be offered", |page| {
            page.contains(&offered)
        })
        .await;
    assert!(page.contains("data-dishes=\"0\""), "{page}");
    assert!(
        page.contains(&format!("action=\"{roast_at}/dishes\"")),
        "{page}"
    );
    let picked = [("dish_id", dish.as_str())];
    let answer = cook
        .post(&router, &format!("{roast_at}/dishes"), &picked)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, format!("{roast_at}?done=dish&dish={dish}"));
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"dish\""), "{page}");
    assert!(page.contains(&format!("data-dish=\"{dish}\"")), "{page}");
    // The dish it is part of is no longer one to add it to.
    assert!(!page.contains(&offered), "{page}");
    let recipe = |id: &str| format!("data-recipe=\"{id}\"");
    let page = cook.get(&router, &dish_at).await.body;
    assert!(page.contains("data-recipes=\"2\""), "{page}");
    assert!(in_order(&page, &[recipe(&soup), recipe(&roast)]), "{page}");

    // Added again, it is there once.
    let answer = cook
        .post(&router, &format!("{roast_at}/dishes"), &picked)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, &dish_at).await.body;
    assert!(page.contains("data-recipes=\"2\""), "{page}");

    // The table says it too, a moment later, and a recipe that is in a
    // dish can still be made a new one of.
    let page = cook
        .read_once(
            &app,
            &router,
            &roast_at,
            "the recipe to name its dish",
            |page| page.contains(&format!("data-dish=\"{dish}\"")),
        )
        .await;
    assert!(page.contains(">Make a new dish of it</button>"), "{page}");
    assert!(!page.contains("data-done"), "{page}");

    // A dish that does not exist, and a recipe that does not: not found.
    let nothing = [("dish_id", "nothing")];
    let answer = cook.post(&router, &format!("{at}/dishes"), &nothing).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let answer = cook.post(&router, "/recipes/nothing/dish", &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_dishes_screen_tells_apart_the_recipes_that_are_in_no_dish() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    let roast = recipe_of(&api, &token, "Roast").await;
    app.holds(2).await;
    let apart = |id: &str| format!("data-apart-recipe=\"{id}\"");
    let shown = |what: &str| format!("aria-current=\"page\" data-show=\"{what}\"");

    // Where the recipes had their screen leads to where they are listed,
    // searched the same.
    let answer = cook.get(&router, "/recipes?q=so").await;
    let all = "/dishes?show=recipes&q=so";
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, all));
    let page = cook.get(&router, all).await.body;
    assert!(page.contains(&shown("recipes")), "{page}");
    assert!(page.contains("data-recipes-shown=\"1\""), "{page}");
    assert!(!page.contains("data-apart"), "{page}");

    // No dish yet: the recipes are all in none, each a tap from being one.
    let page = cook.get(&router, DISHES).await.body;
    assert!(page.contains(&shown("dishes")), "{page}");
    assert!(page.contains("You have no dish yet."), "{page}");
    assert!(page.contains("data-apart=\"2\""), "{page}");
    assert!(page.contains(">Not in a dish yet</h2>"), "{page}");
    for id in [&soup, &roast] {
        assert!(page.contains(&apart(id)), "{page}");
        assert!(
            page.contains(&format!("action=\"/recipes/{id}/dish\"")),
            "{page}"
        );
    }

    // Made a dish of from here: the browser comes back here, where the dish
    // is at once and the recipe no longer apart.
    let from = [("from", "dishes")];
    let answer = cook
        .post(&router, &format!("/recipes/{soup}/dish"), &from)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let dish = answer
        .location
        .strip_prefix(&format!("/dishes?done=dishes&made={soup}&dish="))
        .expect("sent back to the dishes")
        .to_owned();
    let listed = format!("data-dish=\"{dish}\"");
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"dishes\""), "{page}");
    assert!(page.contains("is a dish now."), "{page}");
    assert!(page.contains(&listed), "{page}");
    assert!(page.contains("data-apart=\"1\""), "{page}");
    assert!(page.contains(&apart(&roast)), "{page}");
    assert!(!page.contains(&apart(&soup)), "{page}");

    // The tables say the same a moment later, whatever the address.
    let page = cook
        .read_once(&app, &router, DISHES, "the dish to be listed", |page| {
            page.contains(&listed) && !page.contains(&apart(&soup))
        })
        .await;
    assert!(!page.contains("data-done"), "{page}");
    assert!(page.contains(&apart(&roast)), "{page}");

    // Searched, both by what is typed: the dishes by name, the recipes that
    // are in none by title or ingredient.
    let page = cook.get(&router, "/dishes?q=roast").await.body;
    assert!(page.contains("No dish is found."), "{page}");
    assert!(page.contains(&apart(&roast)), "{page}");
    let page = cook.get(&router, "/dishes?q=SOUP").await.body;
    assert!(page.contains(&listed), "{page}");
    assert!(!page.contains("data-apart"), "{page}");

    // Its dish deleted, a recipe is in none again.
    let answer = cook
        .post(&router, &format!("/dishes/{dish}/delete"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, &answer.location).await.body;
    assert!(!page.contains(&listed), "{page}");
    assert!(page.contains("data-apart=\"2\""), "{page}");
    assert!(page.contains(&apart(&soup)), "{page}");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_recipe_a_dish_lacks_is_written_or_imported_from_its_form() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.web.put(PAGE, &page_of_toast());
    api.web.put_image(PICTURE, &png(800, 600, [180, 140, 90]));
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    app.holds(1).await;
    // app follows nothing from here on: no table holds what is written
    // below, and the pages that follow a command show it all the same.
    let chosen = |id: &str| format!("data-chosen=\"{id}\"");
    // An address as a page writes it in a link.
    let linked = |address: &str| address.replace('&', "&amp;");

    // The form offers both, whatever it holds.
    let page = cook.get(&router, NEW_DISH).await.body;
    assert!(page.contains("data-lacking"), "{page}");
    assert!(page.contains("name=\"write\""), "{page}");
    assert!(page.contains("name=\"import\""), "{page}");

    // A recipe is missing: the form is left as it is, and the browser sent
    // to where one is written, which says what it is for.
    let left = [
        ("name", "Sunday roast"),
        ("recipe_ids", soup.as_str()),
        ("write", "1"),
    ];
    let answer = cook.post(&router, NEW_DISH, &left).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let writing = answer.location.clone();
    let carried = writing
        .strip_prefix("/recipes/new?")
        .expect("sent to the form of a recipe");
    assert!(
        carried.starts_with("for_dish=new&dish_name=Sunday"),
        "{carried}"
    );
    assert!(
        carried.ends_with(&format!("&dish_recipes={soup}")),
        "{carried}"
    );
    let page = cook.get(&router, &writing).await.body;
    assert!(page.contains("data-for=\"dish\""), "{page}");
    assert!(
        page.contains(&format!("action=\"{}\"", linked(&writing))),
        "{page}"
    );

    // Giving up leads back to the form as it was left.
    let back = "/dishes/new?name=Sunday+roast&recipes=";
    let given_up = format!("{back}{soup}&add=");
    assert!(
        page.contains(&format!("href=\"{}\"", linked(&given_up))),
        "{page}"
    );
    let page = cook.get(&router, &given_up).await.body;
    assert!(page.contains("value=\"Sunday roast\""), "{page}");
    assert!(page.contains(&chosen(&soup)), "{page}");
    assert!(!page.contains("name=\"added\""), "{page}");

    // Asking for more rows keeps what the form is for; written, the recipe
    // is picked in the form of the dish, last, though the table does not
    // hold it.
    let more = [("title", "Gravy"), ("more", "1")];
    let page = cook.write(&router, &writing, &more, None).await.body;
    assert!(
        page.contains(&format!("action=\"{}\"", linked(&writing))),
        "{page}"
    );
    let gravy = [("title", "Gravy"), ("servings", "2")];
    let answer = cook.write(&router, &writing, &gravy, None).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let added = answer
        .location
        .strip_prefix(&given_up)
        .expect("sent back to the form of the dish")
        .to_owned();
    assert!(!added.is_empty(), "{}", answer.location);
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("value=\"Sunday roast\""), "{page}");
    assert!(in_order(&page, &[chosen(&soup), chosen(&added)]), "{page}");
    assert!(page.contains("Gravy"), "{page}");
    assert!(
        page.contains(&format!("name=\"added\" value=\"{added}\"")),
        "{page}"
    );

    // The dish is saved with both.
    let composed = [
        ("name", "Sunday roast"),
        ("recipe_ids", soup.as_str()),
        ("recipe_ids", added.as_str()),
        ("added", added.as_str()),
    ];
    let answer = cook.post(&router, NEW_DISH, &composed).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let at = answer.location.clone();
    let id = at.strip_prefix("/dishes/").expect("sent to the dish");
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains("data-recipes=\"2\""), "{page}");
    assert!(page.contains(&format!("data-recipe=\"{added}\"")), "{page}");

    // The same from the form that recomposes it, with an import: the dish
    // is named in the address, and what was typed since is kept.
    let edit = format!("{at}/edit");
    let left = [
        ("name", "Roast"),
        ("recipe_ids", added.as_str()),
        ("import", "1"),
    ];
    let answer = cook.post(&router, &edit, &left).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let importing = answer.location.clone();
    let expected = format!("/recipes/import?for_dish={id}&dish_name=Roast&dish_recipes={added}");
    assert_eq!(importing, expected);
    let page = cook.get(&router, &importing).await.body;
    assert!(page.contains("data-for=\"dish\""), "{page}");
    let given_up = format!("{edit}?name=Roast&recipes={added}&add=");
    assert!(
        page.contains(&format!(
            "href=\"{}\" data-back=\"dish\"",
            linked(&given_up)
        )),
        "{page}"
    );
    let answer = cook
        .multipart(&router, &importing, &[("url", PAGE)], None)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let toast = answer
        .location
        .strip_prefix(&given_up)
        .expect("sent back to the form of the dish")
        .to_owned();
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("value=\"Roast\""), "{page}");
    assert!(in_order(&page, &[chosen(&added), chosen(&toast)]), "{page}");
    // What it held and was not picked again is no longer picked.
    assert!(!page.contains(&chosen(&soup)), "{page}");
    assert!(page.contains("Toast"), "{page}");
    // Nothing was written of the dish meanwhile.
    let page = cook.get(&router, &at).await.body;
    assert!(page.contains(">Sunday roast</h1>"), "{page}");

    // Opened as it stands, the form holds the dish as it is.
    let page = cook.get(&router, &edit).await.body;
    assert!(page.contains("value=\"Sunday roast\""), "{page}");
    assert!(in_order(&page, &[chosen(&soup), chosen(&added)]), "{page}");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn what_the_api_refuses_of_a_dish_is_said_on_its_form() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "fr").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soupe").await;
    app.holds(1).await;

    // A dish without a name, made of nothing: each is said where it is
    // typed, in the language of the page.
    let Answer {
        status, body: page, ..
    } = cook.post(&router, NEW_DISH, &[("name", " ")]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"validation_failed\""), "{page}");
    assert!(
        page.contains("Certains champs ne sont pas valides."),
        "{page}"
    );
    assert!(page.contains("data-field=\"name\""), "{page}");
    assert!(page.contains("data-field=\"recipe_ids\""), "{page}");
    assert!(page.contains("action=\"/dishes/new\""), "{page}");

    // A recipe that is not one of theirs is refused, what was left still
    // there.
    let refused = [
        ("name", "Dimanche"),
        ("recipe_ids", soup.as_str()),
        ("recipe_ids", "nothing"),
    ];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, NEW_DISH, &refused).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("value=\"Dimanche\""), "{page}");
    assert!(page.contains(&format!("data-chosen=\"{soup}\"")), "{page}");
    assert!(page.contains("data-field=\"recipe_ids\""), "{page}");
    assert!(!page.contains("data-field=\"recipe_ids[0]\""), "{page}");

    // Nothing was written.
    let page = cook.get(&router, DISHES).await.body;
    assert!(page.contains("data-empty"), "{page}");

    // The api away: nothing is let through.
    app.api = NOWHERE.to_owned();
    let away = app.router();
    let answer = cook.post(&away, NEW_DISH, &refused).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_dish_is_its_owners_alone() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    // Someone else's.
    let stew = evento::create()
        .event(&imkitchen_aggregates::plat::Created {
            owner_id: "alice".to_owned(),
            name: "Stew".to_owned(),
            recipe_ids: Vec::new(),
        })
        .commit(&api.executor)
        .await
        .unwrap();
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    app.settles("app to follow the dish", || async {
        dishes::row_own(&app.db, "alice", &stew).await.unwrap()
    })
    .await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let at = format!("/dishes/{stew}");
    let edit = format!("{at}/edit");

    // Not in the list, searched for or not, and not found at its address.
    for list in [DISHES, "/dishes?q=stew"] {
        let page = cook.get(&router, list).await.body;
        assert!(!page.contains("Stew"), "{page}");
        assert!(page.contains("data-empty"), "{page}");
    }
    for path in [at.as_str(), edit.as_str()] {
        let Answer { status, body, .. } = cook.get(&router, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(!body.contains("Stew"), "{body}");
    }

    // Nor recomposed, nor deleted: the api refuses, and the dish stays.
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    let mine = [("name", "Mine"), ("recipe_ids", soup.as_str())];
    let answer = cook.post(&router, &edit, &mine).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let answer = cook.post(&router, &format!("{at}/delete"), &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let theirs = dishes::get_own(app.events.executor(), &app.db, "alice", &stew)
        .await
        .unwrap();
    assert_eq!(theirs.unwrap().name, "Stew");

    // Nobody reads anything of the dishes without signing in.
    for path in [DISHES, NEW_DISH, at.as_str()] {
        let (status, location, _) = get(&router, path, "en").await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, SIGN_IN)
        );
    }
    let answer = Browser::reading("en").post(&router, NEW_DISH, &mine).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_list_of_the_dishes_is_read_a_page_at_a_time() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    for nth in 0..26 {
        let name = if nth % 2 == 0 { "Lunch" } else { "Dinner" };
        let plat = json!({ "name": format!("{name} {nth}"), "recipe_ids": [soup] });
        let (status, body) = api
            .call(reqwest::Method::POST, "/v1/plats", Some(&token), plat)
            .await;
        assert_eq!(status, 201, "{body}");
    }
    app.settles("app to follow the dishes", || async {
        let dishes: i64 = app
            .db
            .fetch_scalar("SELECT count(*) FROM dishes", ())
            .await
            .unwrap();
        (dishes == 26).then_some(())
    })
    .await;
    app.holds(1).await;

    // The most recent first, and the way to those that follow.
    let page = cook.get(&router, DISHES).await.body;
    assert_eq!(count(&page, "data-dish="), 24, "{page}");
    let from = page.find("data-more").expect("a page beyond");
    let more = &page[page[..from].rfind("<a ").unwrap()..from];
    let from = more.find("href=\"").unwrap() + "href=\"".len();
    let next = more[from..from + more[from..].find('"').unwrap()].replace("&amp;", "&");
    let rest = cook.get(&router, &next).await.body;
    assert_eq!(count(&rest, "data-dish="), 2, "{rest}");
    assert!(!rest.contains("data-more"), "{rest}");
    // No dish twice, none left out.
    for nth in 0..26 {
        let name = format!(" {nth}</h2>");
        assert_eq!(count(&page, &name) + count(&rest, &name), 1, "{nth}");
    }

    // A search is read the same way.
    let page = cook.get(&router, "/dishes?q=dinner").await.body;
    assert_eq!(count(&page, "data-dish="), 13, "{page}");
    assert!(!page.contains("Lunch"), "{page}");
    assert!(!page.contains("data-more"), "{page}");

    app.stop().await;
    api.shutdown().await;
}

/// The settings, and where each of their parts is posted.
const SETTINGS: &str = "/settings";

/// The tag of `page` that holds `marker`: `<input … value="recipes" …>`.
fn tag<'a>(page: &'a str, marker: &str) -> &'a str {
    let at = page
        .find(marker)
        .unwrap_or_else(|| panic!("no {marker} in {page}"));
    let from = page[..at].rfind('<').unwrap();
    let to = at + page[at..].find('>').unwrap();
    &page[from..=to]
}

#[tokio::test]
async fn a_user_sets_how_their_list_is_generated_and_the_language_they_read() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;

    // Nothing was set: the defaults, and the language of the device.
    let Answer {
        status, body: page, ..
    } = cook.get(&router, SETTINGS).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("action=\"/settings/list\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    assert!(tag(&page, "name=\"meals\"").contains("value=\"7\""));
    assert!(!page.contains("name=\"sources\""), "{page}");
    assert!(tag(&page, "<option value=\"\"").contains("selected"));
    assert!(!tag(&page, "<option value=\"fr\"").contains("selected"));
    assert!(page.contains(">Français"), "{page}");
    assert!(!page.contains("data-done"), "{page}");

    // The list is set as a whole, through the api, and the page says so
    // from what app followed.
    let list = [("servings", "2"), ("meals", "5")];
    let answer = cook.post(&router, "/settings/list", &list).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=list"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"list\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"2\""));
    assert!(tag(&page, "name=\"meals\"").contains("value=\"5\""));
    let (_, told) = api
        .call(
            reqwest::Method::GET,
            "/v1/settings",
            Some(&token),
            json!({}),
        )
        .await;
    assert_eq!(told["list"], json!({ "servings": 2, "meals": 5 }));

    // Saved as it stands: nothing to wait for, and the browser is sent on.
    let answer = cook.post(&router, "/settings/list", &list).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // What the api refuses is said under the field, what was typed still
    // there, and the settings stay.
    let refused = [("servings", "0"), ("meals", "5")];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, "/settings/list", &refused).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"validation_failed\""), "{page}");
    assert!(page.contains("data-field=\"servings\""), "{page}");
    assert!(!page.contains("data-field=\"meals\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"0\""));
    let many = [("servings", "many"), ("meals", "5")];
    let page = cook.post(&router, "/settings/list", &many).await.body;
    assert!(page.contains("data-code=\"invalid_request\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"many\""));
    let page = cook.get(&router, SETTINGS).await.body;
    assert!(tag(&page, "name=\"servings\"").contains("value=\"2\""));

    // The language: the page the browser is sent to is read in it, whatever
    // the browser asks for.
    let answer = cook
        .post(&router, "/settings/language", &[("language", "fr")])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=language"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("<html lang=\"fr\""), "{page}");
    assert!(
        page.contains("<title>Réglages — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains(">Réglages</h1>"), "{page}");
    assert!(page.contains("data-done=\"language\""), "{page}");
    assert!(tag(&page, "<option value=\"fr\"").contains("selected"));
    assert!(!tag(&page, "<option value=\"\"").contains("selected"));
    // Every page, the navigation with it, and what the api refuses.
    let page = cook.get(&router, RECIPES).await.body;
    assert!(titled(&page, "Plats"), "{page}");
    assert!(link(&page, DISHES).unwrap().ends_with(">Plats"), "{page}");
    let page = cook.post(&router, "/settings/list", &refused).await.body;
    assert!(
        page.contains("Certains champs ne sont pas valides."),
        "{page}"
    );

    // On every device they sign in on: another browser, which reads
    // English. What a visitor is shown stays in the language of the device.
    let page = get(&router, SIGN_IN, "en").await.2;
    assert!(page.contains(">Sign in</h1>"), "{page}");
    // It follows no command there: it reads what app followed, a moment
    // later.
    let mut elsewhere = Browser::signed_in(&router, "en").await;
    let page = elsewhere
        .read_once(&app, &router, KITCHEN, "the language chosen", |page| {
            page.contains("<html lang=\"fr\"")
        })
        .await;
    assert!(titled(&page, "Cuisine"), "{page}");

    // A language the api does not speak is refused, and nothing changes.
    let Answer {
        status, body: page, ..
    } = cook
        .post(&router, "/settings/language", &[("language", "tlh")])
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("<html lang=\"fr\""), "{page}");
    assert!(tag(&page, "<option value=\"fr\"").contains("selected"));

    // Back to the language of the device: each reads its own again.
    let answer = cook
        .post(&router, "/settings/language", &[("language", "")])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, SETTINGS).await.body;
    assert!(page.contains("<html lang=\"en\""), "{page}");
    assert!(page.contains(">Settings</h1>"), "{page}");
    assert!(tag(&page, "<option value=\"\"").contains("selected"));
    // The list was left as it was set.
    assert!(tag(&page, "name=\"servings\"").contains("value=\"2\""));
    let mut french = cook.clone();
    french.language = "fr".to_owned();
    let page = french.get(&router, SETTINGS).await.body;
    assert!(page.contains(">Réglages</h1>"), "{page}");

    // Nobody reads or sets anything of the settings without signing in.
    let (status, location, _) = get(&router, SETTINGS, "en").await;
    assert_eq!(
        (status, location.as_str()),
        (StatusCode::SEE_OTHER, SIGN_IN)
    );
    let answer = Browser::reading("en")
        .post(&router, "/settings/list", &list)
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_settings_of_a_user_are_theirs_alone() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let mut alice = Browser::reading("en");
    let answer = alice
        .fill(&router, &api, REGISTER, "alice@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // A language is the first thing alice sets: the rest is the defaults.
    let answer = alice
        .post(&router, "/settings/language", &[("language", "fr")])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = alice.get(&router, SETTINGS).await.body;
    assert!(page.contains(">Réglages</h1>"), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    assert!(tag(&page, "name=\"meals\"").contains("value=\"7\""));
    let list = [("servings", "1"), ("meals", "3")];
    let answer = alice.post(&router, "/settings/list", &list).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // Nothing of it is someone else's.
    let page = cook.get(&router, SETTINGS).await.body;
    assert!(page.contains(">Settings</h1>"), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    let page = alice.get(&router, SETTINGS).await.body;
    assert!(tag(&page, "name=\"servings\"").contains("value=\"1\""));
    assert!(tag(&page, "<option value=\"fr\"").contains("selected"));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_manages_their_account() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let email = "alice@example.com";
    let mut alice = Browser::reading("en");
    let answer = alice
        .fill(&router, &api, REGISTER, email, PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let mut phone = Browser::reading("en");
    let answer = phone.fill(&router, &api, SIGN_IN, email, PASSWORD, 1).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // The account: the address it signs in with, and the name it shows.
    let page = alice.get(&router, SETTINGS).await.body;
    assert!(
        page.contains(&format!("data-account=\"{email}\"")),
        "{page}"
    );
    let answer = alice
        .post(&router, "/settings/name", &[("name", " Alice ")])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=name"),
        "{}",
        answer.body
    );
    let page = alice.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"name\""), "{page}");
    assert!(tag(&page, "name=\"name\"").contains("value=\"Alice\""));
    // On every device.
    let page = phone.get(&router, SETTINGS).await.body;
    assert!(tag(&page, "name=\"name\"").contains("value=\"Alice\""));
    let Answer {
        status, body: page, ..
    } = alice
        .post(&router, "/settings/name", &[("name", " ")])
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-field=\"name\""), "{page}");

    // A new password takes the current one, and one the api takes.
    let new_password = "another long password";
    let wrong = [("current_password", "not it"), ("password", new_password)];
    let Answer {
        status, body: page, ..
    } = alice.post(&router, "/settings/password", &wrong).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"wrong_password\""), "{page}");
    // Neither is typed back.
    assert!(!page.contains("not it"), "{page}");
    assert!(!page.contains(new_password), "{page}");
    let weak = [("current_password", PASSWORD), ("password", "short")];
    let page = alice.post(&router, "/settings/password", &weak).await.body;
    assert!(page.contains("data-field=\"password\""), "{page}");
    assert_eq!(phone.get(&router, SETTINGS).await.status, StatusCode::OK);

    // Changed: this browser stays signed in, the other is signed out.
    let changed = [("current_password", PASSWORD), ("password", new_password)];
    let answer = alice.post(&router, "/settings/password", &changed).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=password"),
        "{}",
        answer.body
    );
    let page = alice.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"password\""), "{page}");
    let answer = phone.get(&router, SETTINGS).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(!phone.keeps(MARKER));

    // Signed out everywhere else: here stays.
    let mut phone = Browser::reading("en");
    let answer = phone
        .fill(&router, &api, SIGN_IN, email, new_password, 2)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(phone.get(&router, SETTINGS).await.status, StatusCode::OK);
    let answer = alice
        .post(&router, "/settings/sign-out-everywhere", &[])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=sessions"),
        "{}",
        answer.body
    );
    let page = alice.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"sessions\""), "{page}");
    let answer = phone.get(&router, SETTINGS).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));

    app.stop().await;
    api.shutdown().await;
}

/// What the settings show of each device, in the order they show them:
/// its id, the name it is shown under, and whether it is the one reading.
fn devices(page: &str) -> Vec<(String, String, bool)> {
    let marker = "data-device=\"";
    page.match_indices(marker)
        .map(|(at, _)| {
            let from = at + marker.len();
            let id = page[from..from + page[from..].find('"').unwrap()].to_owned();
            let item = &page[at..at + page[at..].find("</li>").unwrap()];
            let named = "data-device-name=\"";
            let name = item.find(named).map_or("", |at| {
                let from = at + named.len();
                &item[from..from + item[from..].find('"').unwrap()]
            });
            let current = item[..item.find('>').unwrap()].contains("data-current=\"true\"");
            (id, name.to_owned(), current)
        })
        .collect()
}

#[tokio::test]
async fn a_user_signs_a_device_out_and_deletes_their_account() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let email = "alice@example.com";
    let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
    let mut alice = Browser::reading("en").naming_itself(firefox);
    let answer = alice
        .fill(&router, &api, REGISTER, email, PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    // A browser that names itself nothing known.
    let mut other = Browser::reading("en").naming_itself("something/1.0");
    let answer = other.fill(&router, &api, SIGN_IN, email, PASSWORD, 1).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let mut bob = Browser::reading("en");
    let answer = bob
        .fill(&router, &api, REGISTER, "bob@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // Her devices, as app followed them, the one she reads on first: it
    // is not one to sign out from the list.
    app.drain().await;
    let page = alice.get(&router, SETTINGS).await.body;
    let shown = devices(&page);
    assert_eq!(shown.len(), 2, "{page}");
    assert_eq!(
        (shown[0].1.as_str(), shown[0].2),
        ("Firefox · Linux", true),
        "{page}"
    );
    assert_eq!((shown[1].1.as_str(), shown[1].2), ("", false), "{page}");
    assert!(page.contains("action=\"/settings/sessions/end\""), "{page}");
    let hers = format!("value=\"{}\"", shown[0].0);
    assert!(!page.contains(&hers), "{page}");
    let elsewhere = shown[1].0.clone();
    // Read in French too, and each their own.
    let mut lisant = alice.clone();
    lisant.language = "fr".to_owned();
    let page = lisant.get(&router, SETTINGS).await.body;
    assert!(page.contains("Cet appareil"), "{page}");
    assert!(page.contains("Appareil inconnu"), "{page}");
    assert_eq!(devices(&bob.get(&router, SETTINGS).await.body).len(), 1);

    // Someone else's device is none.
    let answer = bob
        .post(&router, "/settings/sessions/end", &[("id", &elsewhere)])
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    assert_eq!(other.get(&router, SETTINGS).await.status, StatusCode::OK);

    // Signed out: gone from the list at once, and out at its next page
    // once app followed it.
    let answer = alice
        .post(&router, "/settings/sessions/end", &[("id", &elsewhere)])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=device"),
        "{}",
        answer.body
    );
    let page = alice.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"device\""), "{page}");
    assert_eq!(devices(&page).len(), 1, "{page}");
    // Alone, there is nowhere else to sign out.
    assert!(
        !part(&page, "account").contains("Sign out everywhere else"),
        "{page}"
    );
    assert_eq!(other.get(&router, SETTINGS).await.status, StatusCode::OK);
    app.drain().await;
    let answer = other.get(&router, SETTINGS).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    assert!(!other.keeps(MARKER));

    // Deleting the account takes its password, which is not typed back.
    let mut other = Browser::reading("en");
    let answer = other.fill(&router, &api, SIGN_IN, email, PASSWORD, 2).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = alice.get(&router, SETTINGS).await.body;
    assert!(
        part(&page, "deletion").contains("action=\"/settings/delete\""),
        "{page}"
    );
    let Answer {
        status, body: page, ..
    } = alice
        .post(&router, "/settings/delete", &[("password", "not it")])
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        part(&page, "deletion").contains("data-code=\"wrong_password\""),
        "{page}"
    );
    assert!(!page.contains("not it"), "{page}");
    assert_eq!(alice.get(&router, SETTINGS).await.status, StatusCode::OK);

    // Deleted: this browser keeps nothing of it, the other is signed out,
    // and nobody signs in with the address any more.
    let answer = alice
        .post(&router, "/settings/delete", &[("password", PASSWORD)])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/"),
        "{}",
        answer.body
    );
    assert!(!alice.keeps(MARKER));
    let answer = other.get(&router, SETTINGS).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, "/"));
    let mut back = Browser::reading("en");
    let answer = back
        .post(
            &router,
            SIGN_IN,
            &[("email", email), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        answer.body.contains("data-code=\"invalid_credentials\""),
        "{}",
        answer.body
    );
    // Nobody else is touched.
    assert_eq!(bob.get(&router, SETTINGS).await.status, StatusCode::OK);

    app.stop().await;
    api.shutdown().await;
}

/// The list, and where a meal is added to it.
const ADD_MEAL: &str = "/kitchen/add";
const GENERATE: &str = "/kitchen/generate";

/// The ids of the entries `page` shows, in the order it shows them.
fn entries(page: &str) -> Vec<String> {
    let marker = "data-entry=\"";
    page.match_indices(marker)
        .map(|(at, _)| {
            let from = at + marker.len();
            page[from..from + page[from..].find('"').unwrap()].to_owned()
        })
        .collect()
}

/// What `page` shows of the entry `id`.
fn entry<'a>(page: &'a str, id: &str) -> &'a str {
    let at = page
        .find(&format!("data-entry=\"{id}\""))
        .unwrap_or_else(|| panic!("no entry {id} in {page}"));
    let from = page[..at].rfind("<li").unwrap();
    &page[from..at + page[at..].find("</li>").unwrap()]
}

#[tokio::test]
async fn a_user_generates_their_list_and_picks_meals_by_hand() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;

    // Nothing yet, and the two ways to fill it.
    let Answer {
        status, body: page, ..
    } = cook.get(&router, KITCHEN).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("data-empty"), "{page}");
    assert!(page.contains("data-entries=\"0\""), "{page}");
    assert!(link(&page, GENERATE).is_some(), "{page}");
    assert!(link(&page, ADD_MEAL).is_some(), "{page}");
    // Generating is asked on a page of its own: nothing on the list does it
    // in one tap.
    assert!(!page.contains("action=\"/kitchen/generate\""), "{page}");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, GENERATE).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Generate my list — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("action=\"/kitchen/generate\""), "{page}");
    // As many meals, for as many, as the settings say until another number
    // is typed; an empty list has nothing to be replaced.
    assert!(tag(&page, "name=\"meals\"").contains("value=\"7\""));
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    assert!(!page.contains("data-replaces"), "{page}");

    // With nothing written there is nothing to generate, nor to pick: the api
    // says the first, the page the second.
    let Answer {
        status, body: page, ..
    } = cook.post(&router, GENERATE, &[]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-code=\"nothing_to_generate\""), "{page}");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, ADD_MEAL).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Add a meal — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("data-pick=\"nothing\""), "{page}");
    assert!(link(&page, NEW_RECIPE).is_some(), "{page}");
    // The list is the screen being read on the pages under it.
    let screen = link(&page, KITCHEN).unwrap();
    assert!(screen.contains("aria-current=\"page\""), "{screen}");

    // Three recipes, two of them composed into a dish.
    let soup = recipe_of(&api, &token, "Soup").await;
    let roast = recipe_of(&api, &token, "Roast").await;
    let tart = recipe_of(&api, &token, "Tart").await;
    let plat = json!({ "name": "Sunday", "recipe_ids": [roast, tart] });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/plats", Some(&token), plat)
        .await;
    assert_eq!(status, 201, "{body}");
    let sunday = body["id"].as_str().unwrap().to_owned();
    app.holds(3).await;
    // The api draws from its own lists, a moment behind what was written.
    eventually("the api to list what was written", || async {
        let (_, recipes) = api
            .call(reqwest::Method::GET, "/v1/recipes", Some(&token), json!({}))
            .await;
        let (_, plats) = api
            .call(reqwest::Method::GET, "/v1/plats", Some(&token), json!({}))
            .await;
        let listed = |list: &Value| list.as_array().map_or(0, Vec::len);
        (listed(&recipes["recipes"]) == 3 && listed(&plats["plats"]) == 1).then_some(())
    })
    .await;

    // Generated in one action: as the settings say by default, the dish
    // for four. No recipe alone, the one that is part of no dish neither.
    let answer = cook.post(&router, GENERATE, &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/kitchen?done=generated"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"generated\""), "{page}");
    assert!(page.contains("data-entries=\"1\""), "{page}");
    assert!(!page.contains("data-empty"), "{page}");
    let generated = entries(&page);
    assert_eq!(generated.len(), 1, "{page}");
    let dish = entry(&page, &generated[0]);
    assert!(dish.contains("data-kind=\"dish\""), "{dish}");
    assert!(dish.contains("Sunday"), "{dish}");
    assert!(dish.contains("Roast · Tart"), "{dish}");
    assert!(
        dish.contains(&format!("href=\"/dishes/{sunday}\"")),
        "{dish}"
    );
    assert!(dish.contains("data-servings=\"4\""), "{dish}");
    // A recipe alone is on the list when it is picked.
    let picked = [("servings", "4"), ("recipe_id", soup.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, &answer.location).await.body;
    let generated = entries(&page);
    assert_eq!(generated.len(), 2, "{page}");
    let recipe = entry(&page, &generated[1]);
    // The way back to its cooking is on the page, for the script to show
    // when the cooking screen keeps it in the browser: hidden until then.
    let back = format!("data-kitchen-cooked=\"{soup}\"");
    assert!(recipe.contains(&back), "{recipe}");
    assert!(
        recipe.contains(&format!("href=\"/recipes/{soup}/cook?servings=4\"")),
        "{recipe}"
    );
    assert!(
        page.contains("<script src=\"https://assets.test/kitchen.js\" defer"),
        "{page}"
    );
    assert!(recipe.contains("data-kind=\"recipe\""), "{recipe}");
    assert!(recipe.contains("Soup"), "{recipe}");
    assert!(
        recipe.contains(&format!("href=\"/recipes/{soup}\"")),
        "{recipe}"
    );

    // Picked by hand: the dishes and the recipes to pick among, for as
    // many as the settings say until another number is typed.
    let page = cook.get(&router, ADD_MEAL).await.body;
    assert!(page.contains("action=\"/kitchen/add\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    assert!(page.contains(&format!("data-dish=\"{sunday}\"")), "{page}");
    for id in [&soup, &roast, &tart] {
        assert!(page.contains(&format!("data-recipe=\"{id}\"")), "{page}");
    }
    // Searching picks nothing: the page comes back as it was left.
    let searched = [("servings", "2"), ("q", "TART"), ("search", "1")];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, ADD_MEAL, &searched).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"2\""));
    assert!(tag(&page, "name=\"q\"").contains("value=\"TART\""));
    assert!(page.contains(&format!("data-recipe=\"{tart}\"")), "{page}");
    assert_eq!(count(&page, "data-recipe="), 1, "{page}");
    assert!(!page.contains("data-dish="), "{page}");
    let nothing = [("servings", "2"), ("q", "butter")];
    let page = cook.post(&router, ADD_MEAL, &nothing).await.body;
    assert!(page.contains("data-pick=\"none\""), "{page}");

    // A recipe picked for two: after the others.
    let picked = [
        ("servings", "2"),
        ("q", "tart"),
        ("recipe_id", tart.as_str()),
    ];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/kitchen?done=added"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"added\""), "{page}");
    let listed = entries(&page);
    assert_eq!(listed[..2], generated[..], "{page}");
    assert_eq!(listed.len(), 3, "{page}");
    let added = listed[2].clone();
    let shown = entry(&page, &added);
    assert!(shown.contains("Tart"), "{shown}");
    assert!(shown.contains("data-kind=\"recipe\""), "{shown}");
    assert!(shown.contains("data-servings=\"2\""), "{shown}");

    // Replaced in its place, as a whole: by the dish, for six.
    let replace = format!("/kitchen/{added}/replace");
    assert!(link(&page, &replace).is_some(), "{page}");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &replace).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Replace a meal — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains(&format!("action=\"{replace}\"")), "{page}");
    assert!(page.contains("data-replaces"), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"2\""));
    // What the api refuses is said on the page, and the list stays.
    let refused = [("servings", "0"), ("dish_id", sunday.as_str())];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, &replace, &refused).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-field=\"servings\""), "{page}");
    let unknown = [("servings", "2"), ("recipe_id", "nothing")];
    let page = cook.post(&router, &replace, &unknown).await.body;
    assert!(page.contains("data-field=\"meal\""), "{page}");
    let replaced = [("servings", "6"), ("dish_id", sunday.as_str())];
    let answer = cook.post(&router, &replace, &replaced).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/kitchen?done=replaced"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert_eq!(entries(&page), listed, "{page}");
    let shown = entry(&page, &added);
    assert!(shown.contains("data-kind=\"dish\""), "{shown}");
    assert!(shown.contains("Sunday"), "{shown}");
    assert!(shown.contains("data-servings=\"6\""), "{shown}");

    // Taken off: the others stay, and so does what it was made from.
    let remove = format!("/kitchen/{added}/remove");
    assert!(page.contains(&format!("action=\"{remove}\"")), "{page}");
    let answer = cook.post(&router, &remove, &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/kitchen?done=removed"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"removed\""), "{page}");
    assert_eq!(entries(&page), generated, "{page}");
    assert_eq!(
        cook.get(&router, &format!("/dishes/{sunday}")).await.status,
        StatusCode::OK
    );
    // An entry that is not on the list is not found, replaced or removed.
    assert_eq!(
        cook.get(&router, &replace).await.status,
        StatusCode::NOT_FOUND
    );
    let answer = cook.post(&router, &replace, &replaced).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let answer = cook.post(&router, &remove, &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);

    // Put on the list from its own page: a recipe, for as many as the
    // settings say until another number is typed.
    let (tart_page, tart_listed) = (format!("/recipes/{tart}"), format!("/recipes/{tart}/list"));
    let page = cook.get(&router, &tart_page).await.body;
    assert!(
        page.contains(&format!("action=\"{tart_listed}\"")),
        "{page}"
    );
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));
    assert!(!page.contains("data-done"), "{page}");
    // What the api refuses is said on the page of the recipe, as it was
    // typed, and the list stays.
    let Answer {
        status, body: page, ..
    } = cook.post(&router, &tart_listed, &[("servings", "0")]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-field=\"servings\""), "{page}");
    assert!(tag(&page, "name=\"servings\"").contains("value=\"0\""));
    assert!(page.contains(&format!("data-recipe=\"{tart}\"")), "{page}");
    let answer = cook.post(&router, &tart_listed, &[("servings", "3")]).await;
    let listed_at = format!("{tart_page}?done=listed");
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, listed_at.as_str()),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"listed\""), "{page}");
    assert!(link(&page, KITCHEN).is_some(), "{page}");
    // And a dish, for as many as the settings say when nothing is typed.
    let (sunday_page, sunday_listed) = (
        format!("/dishes/{sunday}"),
        format!("/dishes/{sunday}/list"),
    );
    let page = cook.get(&router, &sunday_page).await.body;
    assert!(
        page.contains(&format!("action=\"{sunday_listed}\"")),
        "{page}"
    );
    let answer = cook
        .post(&router, &sunday_listed, &[("servings", "")])
        .await;
    let listed_at = format!("{sunday_page}?done=listed");
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, listed_at.as_str()),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"listed\""), "{page}");
    let page = cook.get(&router, KITCHEN).await.body;
    let listed = entries(&page);
    assert_eq!(listed[..2], generated[..], "{page}");
    assert_eq!(listed.len(), 4, "{page}");
    let shown = entry(&page, &listed[2]);
    assert!(shown.contains("Tart"), "{shown}");
    assert!(shown.contains("data-kind=\"recipe\""), "{shown}");
    assert!(shown.contains("data-servings=\"3\""), "{shown}");
    let shown = entry(&page, &listed[3]);
    assert!(shown.contains("data-kind=\"dish\""), "{shown}");
    assert!(shown.contains("data-servings=\"4\""), "{shown}");
    // A recipe that is not theirs is not found, and not put on a list.
    let answer = cook
        .post(&router, "/recipes/nothing/list", &[("servings", "2")])
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    for added in &listed[2..] {
        let answer = cook
            .post(&router, &format!("/kitchen/{added}/remove"), &[])
            .await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    }

    // A recipe that is deleted leaves the list, the other meals as they
    // were: on the page once app followed the recipe out of its table, and
    // in the list itself once the api took it off.
    let answer = cook
        .post(&router, &format!("/recipes/{soup}/delete"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook
        .read_once(
            &app,
            &router,
            KITCHEN,
            "the recipe to leave the list",
            |page| page.contains("data-entries=\"1\""),
        )
        .await;
    assert!(!page.contains("Soup"), "{page}");
    app.settles("the meal to be taken off the list", || async {
        let entries: String = app
            .db
            .fetch_scalar("SELECT entries FROM lists", ())
            .await
            .unwrap();
        (!entries.contains(&soup)).then_some(())
    })
    .await;

    // Generated again, in place of what it held: the page says what is
    // replaced before anything is.
    let page = cook
        .read_once(
            &app,
            &router,
            GENERATE,
            "the meal to be off the list",
            |page| page.contains("data-replaces=\"1\""),
        )
        .await;
    assert!(page.contains("Replace my list"), "{page}");
    // A number the api refuses is said under its field, as it was typed,
    // and the list stays.
    let refused = [("meals", "0"), ("servings", "3")];
    let Answer {
        status, body: page, ..
    } = cook.post(&router, GENERATE, &refused).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-field=\"meals\""), "{page}");
    assert!(tag(&page, "name=\"meals\"").contains("value=\"0\""));
    assert!(tag(&page, "name=\"servings\"").contains("value=\"3\""));
    let page = cook.get(&router, KITCHEN).await.body;
    assert_eq!(entries(&page).len(), 1, "{page}");
    assert!(page.contains("data-servings=\"4\""), "{page}");
    // For this once, for three: the settings stay as they were.
    let asked = [("meals", "5"), ("servings", "3")];
    let answer = cook.post(&router, GENERATE, &asked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, KITCHEN).await.body;
    assert!(page.contains("data-entries=\"1\""), "{page}");
    assert!(page.contains("data-kind=\"dish\""), "{page}");
    assert!(page.contains("data-servings=\"3\""), "{page}");
    let page = cook.get(&router, GENERATE).await.body;
    assert!(tag(&page, "name=\"meals\"").contains("value=\"7\""));
    assert!(tag(&page, "name=\"servings\"").contains("value=\"4\""));

    // Nobody reads or fills a list without signing in.
    for path in [KITCHEN, GENERATE, ADD_MEAL, replace.as_str()] {
        let (status, location, _) = get(&router, path, "en").await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, SIGN_IN)
        );
    }
    for path in [GENERATE, tart_listed.as_str(), sunday_listed.as_str()] {
        let answer = Browser::reading("en").post(&router, path, &[]).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_list_is_its_owners_alone() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let soup = recipe_of(&api, &token, "Soup").await;
    app.holds(1).await;
    let picked = [("servings", "3"), ("recipe_id", soup.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, KITCHEN).await.body;
    let mine = entries(&page);
    assert_eq!(mine.len(), 1, "{page}");

    // Someone else reads a list of their own, picks nothing of what is
    // not theirs, and reaches no entry of another list.
    let mut alice = Browser::reading("en");
    let answer = alice
        .fill(&router, &api, REGISTER, "alice@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = alice.get(&router, KITCHEN).await.body;
    assert!(page.contains("data-empty"), "{page}");
    assert!(!page.contains("Soup"), "{page}");
    let page = alice.get(&router, ADD_MEAL).await.body;
    assert!(page.contains("data-pick=\"nothing\""), "{page}");
    let Answer {
        status, body: page, ..
    } = alice.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("data-field=\"meal\""), "{page}");
    let theirs = format!("/kitchen/{}", mine[0]);
    assert_eq!(
        alice
            .get(&router, &format!("{theirs}/replace"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let answer = alice.post(&router, &format!("{theirs}/remove"), &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    let page = cook.get(&router, KITCHEN).await.body;
    assert_eq!(entries(&page), mine, "{page}");

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_recipe_is_cooked_a_step_at_a_time() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    // Someone else's.
    let theirs = api.write_recipe("Soup").await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let bread = json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [
            { "name": "flour", "quantity": 250, "unit": "g" },
            { "name": "salt" },
        ],
        "instructions": [
            { "text": "Mix the flour with the salt." },
            { "text": "Bake.", "timer_minutes": 25 },
            { "text": "Let it cool." },
        ],
    });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/recipes", Some(&token), bread)
        .await;
    assert_eq!(status, 201, "{body}");
    let bread = body["id"].as_str().unwrap().to_owned();
    let toast = recipe_of(&api, &token, "Toast").await;
    app.holds(3).await;

    // Cooked from the recipe.
    let at = format!("/recipes/{bread}");
    let cooking = format!("{at}/cook");
    let page = cook.get(&router, &at).await.body;
    assert!(link(&page, &cooking).is_some(), "{page}");
    // The page it is cooked on is kept with the recipe for when the
    // network is away.
    assert!(
        link(&page, &cooking).unwrap().contains("data-offline"),
        "{page}"
    );

    // The page holds the whole recipe, for its script to show a step at a
    // time: every step, the timer of the one that has one, the ingredients
    // at hand.
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &cooking).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Cooking — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains(&format!("data-cook=\"{bread}\"")), "{page}");
    assert!(page.contains("data-title=\"Bread\""), "{page}");
    assert!(page.contains("data-cook-steps=\"3\""), "{page}");
    assert_eq!(count(&page, "data-cook-step="), 3, "{page}");
    assert!(page.contains("Mix the flour with the salt."), "{page}");
    assert!(page.contains("Let it cool."), "{page}");
    // A step is shown with how much it takes of what it names.
    assert_eq!(count(&page, "data-uses="), 1, "{page}");
    assert!(
        tag(&page, "data-uses=").contains("data-uses=\"2\""),
        "{page}"
    );
    assert!(page.contains("data-use=\"250 g flour\""), "{page}");
    assert!(page.contains("data-use=\"salt\""), "{page}");
    assert_eq!(count(&page, "data-cook-mark="), 3, "{page}");
    assert!(!tag(&page, "data-cook-step=\"0\"").contains("data-minutes"));
    assert!(tag(&page, "data-cook-step=\"1\"").contains("data-minutes=\"25\""));
    assert_eq!(count(&page, "data-cook-start"), 1, "{page}");
    assert!(page.contains("data-servings=\"4\""), "{page}");
    assert!(page.contains("data-ingredient=\"250 g flour\""), "{page}");
    assert!(page.contains("data-ingredient=\"salt\""), "{page}");
    assert!(
        page.contains("<script src=\"https://assets.test/cook.js\""),
        "{page}"
    );
    // Stopping and finishing lead back to the recipe.
    assert!(tag(&page, "data-cook-leave").contains(&format!("href=\"{at}\"")));
    assert!(tag(&page, "data-cook-finish").contains(&format!("href=\"{at}\"")));
    // Nothing but the recipe is on the page: the screens are a tap away
    // once the cooking is stopped.
    assert!(link(&page, DISHES).is_none(), "{page}");
    assert!(!page.contains("data-tutorial-banner"), "{page}");

    // Cooked for more than it is written for: it is made whole times, as
    // many as feeds them (twice for six, which serves eight), and the
    // quantities follow. What is not a number of people is the recipe's.
    let page = cook
        .get(&router, &format!("{cooking}?servings=6"))
        .await
        .body;
    assert!(page.contains("data-servings=\"8\""), "{page}");
    assert!(page.contains("data-ingredient=\"500 g flour\""), "{page}");
    assert!(page.contains("data-ingredient=\"salt\""), "{page}");
    assert!(page.contains("data-use=\"500 g flour\""), "{page}");
    for servings in ["many", "0", "-2", "100000"] {
        let page = cook
            .get(&router, &format!("{cooking}?servings={servings}"))
            .await
            .body;
        assert!(
            page.contains("data-ingredient=\"250 g flour\""),
            "{servings}: {page}"
        );
    }

    // From the list: for as many as the list says, and never less than
    // the recipe made once.
    let picked = [("servings", "2"), ("recipe_id", bread.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, KITCHEN).await.body;
    let for_two = format!("{cooking}?servings=2");
    assert!(link(&page, &for_two).is_some(), "{page}");
    let page = cook.get(&router, &for_two).await.body;
    assert!(page.contains("data-servings=\"4\""), "{page}");
    assert!(page.contains("data-ingredient=\"250 g flour\""), "{page}");

    // A dish asks which of its recipes to cook, and for how many goes with
    // the one that is picked.
    let plat = json!({ "name": "Breakfast", "recipe_ids": [bread, toast] });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/plats", Some(&token), plat)
        .await;
    assert_eq!(status, 201, "{body}");
    let breakfast = body["id"].as_str().unwrap().to_owned();
    // The list names its meals as the tables of app hold them.
    let listed = format!("data-dish=\"{breakfast}\"");
    cook.read_once(&app, &router, DISHES, "app to follow the dish", |page| {
        page.contains(&listed)
    })
    .await;
    let picked = [("servings", "6"), ("dish_id", breakfast.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, KITCHEN).await.body;
    let asked = format!("/dishes/{breakfast}/cook?servings=6");
    assert!(link(&page, &asked).is_some(), "{page}");
    let Answer {
        status, body: page, ..
    } = cook.get(&router, &asked).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("data-recipes=\"2\""), "{page}");
    let bread_for_six = link(&page, &format!("{cooking}?servings=6")).unwrap();
    assert!(bread_for_six.contains("Bread"), "{bread_for_six}");
    assert!(
        link(&page, &format!("/recipes/{toast}/cook?servings=6")).is_some(),
        "{page}"
    );
    // From the dish itself: for as many as each recipe says.
    let page = cook
        .get(&router, &format!("/dishes/{breakfast}"))
        .await
        .body;
    let asked = format!("/dishes/{breakfast}/cook");
    assert!(link(&page, &asked).is_some(), "{page}");
    let page = cook.get(&router, &asked).await.body;
    assert!(link(&page, &cooking).is_some(), "{page}");

    // A dish of one recipe has nothing to ask.
    let plat = json!({ "name": "Snack", "recipe_ids": [toast] });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/plats", Some(&token), plat)
        .await;
    assert_eq!(status, 201, "{body}");
    let snack = body["id"].as_str().unwrap().to_owned();
    app.settles("app to follow the dish", || async {
        let page = cook.clone().get(&router, &format!("/dishes/{snack}")).await;
        (page.status == StatusCode::OK).then_some(())
    })
    .await;
    let answer = cook
        .get(&router, &format!("/dishes/{snack}/cook?servings=3"))
        .await;
    let only = format!("/recipes/{toast}/cook?servings=3");
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, only.as_str()));

    // A recipe without a step says so, and is finished as any.
    let page = cook
        .get(&router, &format!("/recipes/{toast}/cook"))
        .await
        .body;
    assert!(page.contains("data-cook-empty"), "{page}");
    assert!(page.contains("data-cook-steps=\"0\""), "{page}");
    assert!(page.contains("data-cook-finish"), "{page}");

    // Someone else's recipe is not cooked, nor anything without signing in.
    let answer = cook.get(&router, &format!("/recipes/{theirs}/cook")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let answer = cook.get(&router, "/dishes/nothing/cook").await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let (status, location, _) = get(&router, &cooking, "en").await;
    assert_eq!(
        (status, location.as_str()),
        (StatusCode::SEE_OTHER, SIGN_IN)
    );

    app.stop().await;
    api.shutdown().await;
}

const GROCERIES: &str = "/groceries";

/// The ids of the items `page` shows, in the order it shows them.
fn items(page: &str) -> Vec<String> {
    let marker = "data-item=\"";
    page.match_indices(marker)
        .map(|(at, _)| {
            let from = at + marker.len();
            page[from..from + page[from..].find('"').unwrap()].to_owned()
        })
        .collect()
}

/// What `page` shows of the item `id`.
fn item<'a>(page: &'a str, id: &str) -> &'a str {
    let at = page
        .find(&format!("data-item=\"{id}\""))
        .unwrap_or_else(|| panic!("no item {id} in {page}"));
    &page[at..at + page[at..].find("</li>").unwrap()]
}

#[tokio::test]
async fn the_groceries_are_what_the_list_takes_and_are_checked_in_the_shop() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let groceries = || async {
        let (status, body) = api
            .call(
                reqwest::Method::GET,
                "/v1/groceries",
                Some(&token),
                json!({}),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        body["items"].as_array().unwrap().clone()
    };

    // An empty list takes nothing, and the page leads to it.
    let Answer {
        status, body: page, ..
    } = cook.get(&router, GROCERIES).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<title>Groceries — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains("data-empty"), "{page}");
    assert!(page.contains("data-items=\"0\""), "{page}");
    assert!(link(&page, KITCHEN).is_some(), "{page}");

    // Two recipes that take flour, one of them part of a dish.
    let write = |recipe: Value| async {
        let (status, body) = api
            .call(reqwest::Method::POST, "/v1/recipes", Some(&token), recipe)
            .await;
        assert_eq!(status, 201, "{body}");
        body["id"].as_str().unwrap().to_owned()
    };
    let bread = write(json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [
            { "name": "flour", "quantity": 250, "unit": "g" },
            { "name": "salt" },
        ],
    }))
    .await;
    let pancakes = write(json!({
        "title": "Pancakes",
        "servings": 2,
        "ingredients": [
            { "name": "Flours", "quantity": 100, "unit": "G" },
            { "name": "eggs", "quantity": 2 },
        ],
    }))
    .await;
    let plat = json!({ "name": "Breakfast", "recipe_ids": [pancakes] });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/plats", Some(&token), plat)
        .await;
    assert_eq!(status, 201, "{body}");
    let breakfast = body["id"].as_str().unwrap().to_owned();
    app.holds(2).await;
    app.settles("app to follow the dish", || async {
        let listed = cook.clone().get(&router, DISHES).await.body;
        listed.contains(&breakfast).then_some(())
    })
    .await;

    // The bread for eight and the dish for three, its pancakes for two
    // made twice: the same thing in the same unit is one item, of the sum,
    // whatever its case and its plural, and the items come by name.
    let picked = [("servings", "8"), ("recipe_id", bread.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let picked = [("servings", "3"), ("dish_id", breakfast.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(!page.contains("data-empty"), "{page}");
    assert!(page.contains("data-items=\"3\""), "{page}");
    assert!(
        page.contains("<script src=\"https://assets.test/groceries.js\" defer"),
        "{page}"
    );
    // They are the api's, item for item: what is said of one is said of
    // its id.
    let told = groceries().await;
    let told: Vec<&str> = told
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    let shown = items(&page);
    assert_eq!(shown, told, "{page}");
    let (eggs, flour, salt) = (&shown[0], &shown[1], &shown[2]);
    let row = item(&page, eggs);
    assert!(row.contains("eggs"), "{row}");
    assert!(row.contains("data-amount=\"4\""), "{row}");
    let row = item(&page, flour);
    assert!(row.contains("flour") && !row.contains("Flours"), "{row}");
    assert!(row.contains("data-amount=\"700 g\""), "{row}");
    assert!(row.contains("data-checked=\"false\""), "{row}");
    assert!(row.contains("aria-checked=\"false\""), "{row}");
    assert!(
        row.contains(&format!("action=\"/groceries/{flour}/check\"")),
        "{row}"
    );
    let row = item(&page, salt);
    assert!(row.contains("salt"), "{row}");
    assert!(!row.contains("data-amount"), "{row}");
    assert!(page.contains("data-groceries-checked=\"\">0<"), "{page}");

    // Checked: it stays so when the page is read again, and on any other
    // device, the api's own answer among them.
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, GROCERIES),
        "{}",
        answer.body
    );
    let page = cook.get(&router, GROCERIES).await.body;
    let row = item(&page, flour);
    assert!(row.contains("data-checked=\"true\""), "{row}");
    assert!(row.contains("aria-checked=\"true\""), "{row}");
    assert!(
        row.contains(&format!("action=\"/groceries/{flour}/uncheck\"")),
        "{row}"
    );
    assert!(page.contains("data-groceries-checked=\"\">1<"), "{page}");
    assert!(item(&page, eggs).contains("data-checked=\"false\""));
    let mut phone = Browser::signed_in(&router, "fr").await;
    let page = phone.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"true\""),
        "{page}"
    );
    assert!(page.contains("dans le panier"), "{page}");
    let told = groceries().await;
    assert_eq!(told[1]["checked"], true, "{told:?}");
    // Checked again changes nothing.
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));

    // What is said elsewhere is followed: an item checked and another
    // bought in another amount, at the api.
    let (status, body) = api
        .call(
            reqwest::Method::PUT,
            &format!("/v1/groceries/items/{salt}/check"),
            Some(&token),
            json!({}),
        )
        .await;
    assert_eq!(status, 204, "{body}");
    let (status, body) = api
        .call(
            reqwest::Method::PUT,
            &format!("/v1/groceries/amounts/{eggs}/quantity"),
            Some(&token),
            json!({ "quantity": 6 }),
        )
        .await;
    assert_eq!(status, 204, "{body}");
    let page = app
        .settles("app to follow what was said at the api", || async {
            let page = cook.clone().get(&router, GROCERIES).await.body;
            (item(&page, salt).contains("data-checked=\"true\"")
                && item(&page, eggs).contains("data-called-for"))
            .then_some(page)
        })
        .await;
    let row = item(&page, eggs);
    assert!(row.contains("data-amount=\"6\""), "{row}");
    assert!(row.contains("data-called-for=\"4\""), "{row}");
    assert!(row.contains("data-checked=\"false\""), "{row}");

    // Unchecked: to buy again.
    let answer = cook
        .post(&router, &format!("/groceries/{salt}/uncheck"), &[])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, salt).contains("data-checked=\"false\""),
        "{page}"
    );
    assert!(page.contains("data-groceries-checked=\"\">1<"), "{page}");

    // The groceries are the list's as it stands: the dish taken off, its
    // eggs are no longer to buy, and the flour, of which the list calls
    // for less, is to buy again.
    let listed = cook.get(&router, KITCHEN).await.body;
    let meals = entries(&listed);
    assert_eq!(meals.len(), 2, "{listed}");
    let answer = cook
        .post(&router, &format!("/kitchen/{}/remove", meals[1]), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, GROCERIES).await.body;
    assert_eq!(items(&page), [flour.clone(), salt.clone()], "{page}");
    let row = item(&page, flour);
    assert!(row.contains("data-amount=\"500 g\""), "{row}");
    assert!(row.contains("data-checked=\"false\""), "{row}");

    // An item the list no longer calls for, checked from a page read
    // before: the groceries are shown as they now stand, and say so.
    let answer = cook
        .post(&router, &format!("/groceries/{eggs}/check"), &[])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/groceries?done=changed"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert!(page.contains("data-done=\"changed\""), "{page}");
    assert_eq!(items(&page).len(), 2, "{page}");

    // The script says an item at an address that answers without a page:
    // put there it is checked, deleted from it unchecked.
    assert!(
        page.contains("data-changed-at=\"/groceries?done=changed\""),
        "{page}"
    );
    let said = format!("/groceries/{flour}/check");
    for (method, checked) in [("PUT", "true"), ("PUT", "true"), ("DELETE", "false")] {
        let answer = cook.send(&router, method, &said, None).await;
        assert_eq!(
            (
                answer.status,
                answer.body.as_str(),
                answer.location.as_str()
            ),
            (StatusCode::NO_CONTENT, "", ""),
            "{method}"
        );
        let page = cook.get(&router, GROCERIES).await.body;
        assert!(
            item(&page, flour).contains(&format!("data-checked=\"{checked}\"")),
            "{method}: {page}"
        );
    }
    // An item the list no longer calls for is a conflict, which the script
    // answers by reading the groceries again.
    let answer = cook
        .send(&router, "PUT", &format!("/groceries/{eggs}/check"), None)
        .await;
    assert_eq!(
        (answer.status, answer.body.as_str()),
        (StatusCode::CONFLICT, "")
    );

    // A rewritten recipe is in the groceries too.
    let rewritten = json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [{ "name": "flour", "quantity": 300, "unit": "g" }],
    });
    let (status, body) = api
        .call(
            reqwest::Method::PUT,
            &format!("/v1/recipes/{bread}"),
            Some(&token),
            rewritten,
        )
        .await;
    assert!(status == 200 || status == 204, "{status}: {body}");
    app.settles("app to follow the recipe", || async {
        let page = cook.clone().get(&router, GROCERIES).await.body;
        (items(&page) == [flour.clone()] && item(&page, flour).contains("data-amount=\"600 g\""))
            .then_some(())
    })
    .await;

    // What its recipes count in several units is one item still, a row
    // with every amount of it, each as it is written: checked whole.
    let rewritten = json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [
            { "name": "flour", "quantity": 300, "unit": "g" },
            { "name": "Flour", "quantity": 0.5, "unit": "kg" },
            { "name": "flour", "quantity": 2, "unit": "cups" },
        ],
    });
    let (status, body) = api
        .call(
            reqwest::Method::PUT,
            &format!("/v1/recipes/{bread}"),
            Some(&token),
            rewritten,
        )
        .await;
    assert!(status == 200 || status == 204, "{status}: {body}");
    app.settles("app to follow the recipe", || async {
        let page = cook.clone().get(&router, GROCERIES).await.body;
        let row = item(&page, flour);
        (items(&page) == [flour.clone()] && row.contains("data-amount=\"4 cups, 600 g, 1 kg\""))
            .then_some(())
    })
    .await;
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"true\""),
        "{page}"
    );
    assert!(page.contains("data-groceries-checked=\"\">1<"), "{page}");
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/uncheck"), &[])
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // The groceries of someone else are their own: nothing of these, and
    // nothing checked among them.
    let mut alice = Browser::reading("en");
    let answer = alice
        .fill(&router, &api, REGISTER, "alice@example.com", PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = alice.get(&router, GROCERIES).await.body;
    assert!(page.contains("data-empty"), "{page}");
    assert!(!page.contains("flour"), "{page}");
    let answer = alice
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/groceries?done=changed")
    );
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"false\""),
        "{page}"
    );

    // Nor is anything read or checked without signing in.
    let (status, location, _) = get(&router, GROCERIES, "en").await;
    assert_eq!(
        (status, location.as_str()),
        (StatusCode::SEE_OTHER, SIGN_IN)
    );
    let answer = Browser::reading("en")
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));
    let answer = Browser::reading("en")
        .send(&router, "PUT", &format!("/groceries/{flour}/check"), None)
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN));

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn ingredients_said_to_be_the_same_are_one_item_as_they_are_to_the_api() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let call = |method: reqwest::Method, path: &'static str, body: Value| {
        let (api, token) = (&api, &token);
        async move {
            let (status, body) = api.call(method, path, Some(token), body).await;
            assert!(status == 200 || status == 201 || status == 204, "{body}");
            body
        }
    };
    let told = || async {
        let body = call(reqwest::Method::GET, "/v1/groceries", json!({})).await;
        let ids = body["items"].as_array().unwrap().iter();
        ids.map(|item| item["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    for (title, name) in [("Salad", "Tomates bien mûres"), ("Sauce", "tomate")] {
        let recipe = json!({
            "title": title,
            "servings": 2,
            "ingredients": [{ "name": name, "quantity": 1 }],
        });
        let written = call(reqwest::Method::POST, "/v1/recipes", recipe).await;
        let id = written["id"].as_str().unwrap().to_owned();
        app.drain().await;
        let picked = [("servings", "2"), ("recipe_id", id.as_str())];
        let answer = cook.post(&router, ADD_MEAL, &picked).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    }
    app.drain().await;
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(page.contains("data-items=\"2\""), "{page}");
    assert_eq!(items(&page), told().await, "{page}");

    // Said the same by an administrator: one item, the api's own, named
    // as the recipes of its user spell it. Read at once from the streams,
    // then from the rows once app followed what was said.
    let same = json!({ "names": ["tomates bien mûres"], "same_as": "tomate" });
    call(reqwest::Method::PUT, "/v1/admin/ingredients/same", same).await;
    for _ in 0..2 {
        let page = cook.get(&router, GROCERIES).await.body;
        assert!(page.contains("data-items=\"1\""), "{page}");
        let shown = items(&page);
        assert_eq!(shown, told().await, "{page}");
        let row = item(&page, &shown[0]);
        assert!(row.contains("Tomates bien mûres"), "{row}");
        assert!(row.contains("data-amount=\"2\""), "{row}");
        app.drain().await;
        cook.forgets(CHANGED);
    }

    // Taken back: two items again.
    let apart = json!({ "name": "tomates bien mûres" });
    call(reqwest::Method::PUT, "/v1/admin/ingredients/apart", apart).await;
    app.drain().await;
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(page.contains("data-items=\"2\""), "{page}");
    assert_eq!(items(&page), told().await, "{page}");

    app.stop().await;
    api.shutdown().await;
}

const AISLES: &str = "/groceries/aisles";

/// The aisles `page` shows, each as its id and what it shows of it, in the
/// order it shows them: the sections of the groceries, the rows of the
/// aisles, the buttons an item is placed with.
fn aisles(page: &str) -> Vec<(String, &str)> {
    let marker = "data-aisle=\"";
    let ats: Vec<usize> = page.match_indices(marker).map(|(at, _)| at).collect();
    ats.iter()
        .enumerate()
        .map(|(nth, at)| {
            let from = at + marker.len();
            let id = page[from..from + page[from..].find('"').unwrap()].to_owned();
            let until = ats.get(nth + 1).copied().unwrap_or(page.len());
            (id, &page[from..until])
        })
        .collect()
}

/// The names of the aisles the page of the aisles shows, in their order.
fn aisle_names(page: &str) -> Vec<String> {
    let marker = "data-name=\"";
    aisles(page)
        .into_iter()
        .map(|(_, row)| {
            let from = row.find(marker).unwrap() + marker.len();
            row[from..from + row[from..].find('"').unwrap()].to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_groceries_are_read_by_the_aisles_their_user_made() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let recipe = json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [
            { "name": "flour", "quantity": 250, "unit": "g" },
            { "name": "milk", "quantity": 1, "unit": "l" },
            { "name": "salt" },
        ],
    });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/recipes", Some(&token), recipe)
        .await;
    assert_eq!(status, 201, "{body}");
    let bread = body["id"].as_str().unwrap().to_owned();
    app.holds(1).await;
    let picked = [("servings", "4"), ("recipe_id", bread.as_str())];
    let answer = cook.post(&router, ADD_MEAL, &picked).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // With no aisle at all the groceries are one list, by name, under no
    // heading, and lead to where aisles are made.
    let page = cook.get(&router, GROCERIES).await.body;
    let shown = items(&page);
    let (flour, milk, salt) = (&shown[0], &shown[1], &shown[2]);
    assert!(item(&page, flour).contains("flour"), "{page}");
    let sections = aisles(&page);
    assert_eq!(sections.len(), 1, "{page}");
    assert_eq!(sections[0].0, "");
    assert!(!sections[0].1.contains("<h2"), "{page}");
    assert!(!page.contains("data-action=\"place\""), "{page}");
    assert!(link(&page, AISLES).is_some(), "{page}");
    let page = cook.get(&router, AISLES).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("<title>Aisles — imkitchen</title>"),
        "{}",
        page.body
    );
    assert!(page.body.contains("data-aisles=\"0\""), "{}", page.body);
    assert!(page.body.contains("data-empty"), "{}", page.body);
    // An item is put in no aisle while there is none.
    let placing = format!("/groceries/{flour}/aisle");
    let page = cook.get(&router, &placing).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("data-empty"), "{}", page.body);
    assert!(aisles(&page.body).is_empty(), "{}", page.body);

    // Made, each after those there are.
    for name in ["Grocery", "Dairy", " Bakery "] {
        let answer = cook.post(&router, AISLES, &[("name", name)]).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, AISLES), "{name}");
    }
    let page = cook.get(&router, AISLES).await.body;
    assert!(page.contains("data-aisles=\"3\""), "{page}");
    assert!(!page.contains("data-empty"), "{page}");
    assert_eq!(aisle_names(&page), ["Grocery", "Dairy", "Bakery"]);
    let made: Vec<String> = aisles(&page).into_iter().map(|(id, _)| id).collect();
    let (grocery, dairy, bakery) = (&made[0], &made[1], &made[2]);

    // A name the api refuses is said on the form it was typed in, which
    // keeps it.
    let long = "x".repeat(41);
    let answer = cook.post(&router, AISLES, &[("name", &long)]).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let form = &answer.body[answer.body.find("data-action=\"make\"").unwrap()..];
    assert!(form.contains("data-field=\"name\""), "{form}");
    assert!(form.contains(&format!("value=\"{long}\"")), "{form}");
    let renaming = format!("{AISLES}/{grocery}/rename");
    let answer = cook.post(&router, &renaming, &[("name", &long)]).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let rows = aisles(&answer.body);
    assert!(rows[0].1.contains("data-field=\"name\""), "{}", rows[0].1);
    assert!(rows[0].1.contains(&format!("value=\"{long}\"")));
    assert!(rows[0].1.contains("data-name=\"Grocery\""), "{}", rows[0].1);
    assert!(!rows[1].1.contains("data-field=\"name\""), "{}", rows[1].1);

    // Renamed, and put in the order the store is walked: one place at a
    // time, the first no earlier and the last no later.
    let answer = cook.post(&router, &renaming, &[("name", "Épicerie")]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, AISLES));
    for (aisle, way) in [
        (bakery, "up"),
        (bakery, "up"),
        (bakery, "up"),
        (dairy, "down"),
    ] {
        let moving = format!("{AISLES}/{aisle}/{way}");
        let answer = cook.post(&router, &moving, &[]).await;
        assert_eq!(
            answer.sent_to(),
            (StatusCode::SEE_OTHER, AISLES),
            "{moving}"
        );
    }
    let page = cook.get(&router, AISLES).await.body;
    assert_eq!(aisle_names(&page), ["Bakery", "Épicerie", "Dairy"]);
    let rows = aisles(&page);
    assert_eq!(count(rows[0].1, "disabled"), 1, "{}", rows[0].1);
    assert_eq!(count(rows[1].1, "disabled"), 0, "{}", rows[1].1);
    assert_eq!(count(rows[2].1, "disabled"), 1, "{}", rows[2].1);

    // An item is put in an aisle from the groceries: each aisle is a
    // button, and there is nothing to take it out of yet.
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(link(item(&page, flour), &placing).is_some(), "{page}");
    let page = cook.get(&router, &placing).await.body;
    let offered: Vec<String> = aisles(&page).into_iter().map(|(id, _)| id).collect();
    assert_eq!(offered, [bakery.clone(), grocery.clone(), dairy.clone()]);
    assert!(!page.contains("aria-pressed=\"true\""), "{page}");
    let answer = cook.post(&router, &placing, &[("aisle_id", grocery)]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));
    let milk_placing = format!("/groceries/{milk}/aisle");
    let answer = cook
        .post(&router, &milk_placing, &[("aisle_id", dairy)])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));

    // The groceries, aisle by aisle in the order of the aisles, each under
    // its name; the one the list takes nothing of is not shown, and what
    // is in no aisle comes last, under its own heading.
    let by_aisle = |page: &str| -> Vec<(String, Vec<String>)> {
        let page = &page[..page.find("</main>").unwrap()];
        aisles(page)
            .into_iter()
            .map(|(id, section)| (id, items(section)))
            .collect()
    };
    let page = cook.get(&router, GROCERIES).await.body;
    assert_eq!(
        by_aisle(&page),
        [
            (grocery.clone(), vec![flour.clone()]),
            (dairy.clone(), vec![milk.clone()]),
            (String::new(), vec![salt.clone()]),
        ],
        "{page}"
    );
    let sections = aisles(&page);
    assert!(sections[0].1.contains(">Épicerie</h2>"), "{page}");
    assert!(sections[2].1.contains(">No aisle</h2>"), "{page}");
    assert!(page.contains("data-items=\"3\""), "{page}");
    // An item is checked where it is, and stays there.
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"true\""),
        "{page}"
    );
    assert_eq!(by_aisle(&page)[0], (grocery.clone(), vec![flour.clone()]));

    // The same from what app followed, on a page that follows no command.
    app.drain().await;
    let mut other = cook.clone();
    other.forgets("changed");
    let page = other.get(&router, GROCERIES).await.body;
    assert_eq!(by_aisle(&page).len(), 3, "{page}");
    assert_eq!(by_aisle(&page)[1], (dairy.clone(), vec![milk.clone()]));

    // Where it is, is told on the page it is placed from, which now takes
    // it out of any aisle too.
    let page = cook.get(&router, &placing).await.body;
    let offered = aisles(&page);
    assert_eq!(offered.len(), 4, "{page}");
    assert!(offered[1].1.contains("aria-pressed=\"true\""), "{page}");
    assert_eq!(offered[3].0, "");
    let answer = cook.post(&router, &placing, &[("aisle_id", "")]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));
    let page = cook.get(&router, GROCERIES).await.body;
    assert_eq!(
        by_aisle(&page),
        [
            (dairy.clone(), vec![milk.clone()]),
            (String::new(), vec![flour.clone(), salt.clone()]),
        ],
        "{page}"
    );

    // Removing an aisle removes nothing to buy: what was in it is in no
    // aisle. Removed again, or renamed once gone, it is the aisles there
    // are.
    let removing = format!("{AISLES}/{dairy}/remove");
    for _ in 0..2 {
        let answer = cook.post(&router, &removing, &[]).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, AISLES));
    }
    let gone = format!("{AISLES}/{dairy}/rename");
    let answer = cook.post(&router, &gone, &[("name", "Milk")]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, AISLES));
    let page = cook.get(&router, AISLES).await.body;
    assert_eq!(aisle_names(&page), ["Bakery", "Épicerie"]);
    let page = cook.get(&router, GROCERIES).await.body;
    assert_eq!(
        by_aisle(&page),
        [(
            String::new(),
            vec![flour.clone(), milk.clone(), salt.clone()]
        )],
        "{page}"
    );
    // An aisle that is no more takes nothing: the page of those there are.
    let answer = cook.post(&router, &placing, &[("aisle_id", dairy)]).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, placing.as_str()));

    // An item the list does not call for is placed nowhere.
    let unknown = format!("/groceries/{}/aisle", "0".repeat(32));
    let answer = cook.get(&router, &unknown).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let answer = cook.post(&router, &unknown, &[("aisle_id", grocery)]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/groceries?done=changed")
    );

    // Nor is anything of it read or done without signing in.
    for path in [AISLES, placing.as_str()] {
        let (status, location, _) = get(&router, path, "en").await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, SIGN_IN)
        );
        let answer = Browser::reading("en").post(&router, path, &[]).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN), "{path}");
    }

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn groceries_whose_stream_is_full_are_followed_in_the_next_one() {
    use imkitchen_aggregates::groceries::{Checked, STREAM_FULL, Unchecked};

    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let said = |method: reqwest::Method, path: String| {
        let (api, token) = (&api, &token);
        async move {
            let (status, body) = api.call(method, &path, Some(token), json!({})).await;
            assert_eq!(status, 204, "{body}");
        }
    };

    let bread = json!({
        "title": "Bread",
        "servings": 4,
        "ingredients": [{ "name": "flour", "quantity": 250, "unit": "g" }, { "name": "salt" }],
    });
    let (status, body) = api
        .call(reqwest::Method::POST, "/v1/recipes", Some(&token), bread)
        .await;
    assert_eq!(status, 201, "{body}");
    let picked = json!({ "recipe_id": body["id"] });
    let (status, body) = api
        .call(
            reqwest::Method::POST,
            "/v1/list/entries",
            Some(&token),
            picked,
        )
        .await;
    assert_eq!(status, 201, "{body}");
    let page = app
        .settles("app to follow the list", || async {
            let page = cook.clone().get(&router, GROCERIES).await.body;
            (items(&page).len() == 2).then_some(page)
        })
        .await;
    let shown = items(&page);
    let (flour, salt) = (&shown[0], &shown[1]);

    // The flour checked, then an item the list does not call for checked
    // and unchecked until the stream is full.
    said(
        reqwest::Method::PUT,
        format!("/v1/groceries/items/{flour}/check"),
    )
    .await;
    let other = "0".repeat(32);
    let mut version = 1;
    while version < STREAM_FULL {
        let mut write = evento::append(timada_core::ROOT_USER_ID);
        write.original_version(version);
        for _ in 0..(STREAM_FULL - version).min(1000) {
            if version % 2 == 1 {
                write.event(&Checked {
                    item_id: other.clone(),
                    needed: None,
                });
            } else {
                write.event(&Unchecked {
                    item_id: other.clone(),
                });
            }
            version += 1;
        }
        write.commit(&api.executor).await.unwrap();
    }

    // What is said next is in the stream after it, which says again what
    // the full one left: app follows both, and the page shows what the
    // last one says.
    said(
        reqwest::Method::PUT,
        format!("/v1/groceries/items/{salt}/check"),
    )
    .await;
    let db = app.db.clone();
    app.settles("app to follow the stream after the full one", || async {
        let groceries = imkitchen_app::groceries::row_of(&db, timada_core::ROOT_USER_ID)
            .await
            .unwrap();
        groceries
            .iter()
            .all(|grocery| grocery.checked)
            .then_some(())
    })
    .await;
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"true\""),
        "{page}"
    );
    assert!(
        item(&page, salt).contains("data-checked=\"true\""),
        "{page}"
    );

    // And it is said there from the page too.
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/uncheck"), &[])
        .await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, GROCERIES));
    let page = cook.get(&router, GROCERIES).await.body;
    assert!(
        item(&page, flour).contains("data-checked=\"false\""),
        "{page}"
    );
    assert!(
        item(&page, salt).contains("data-checked=\"true\""),
        "{page}"
    );

    app.stop().await;
    api.shutdown().await;
}

/// The page of the tutorial, and where it is skipped from it.
const TUTORIAL: &str = "/tutorial";
const SKIP_TUTORIAL: &str = "/tutorial/skip";

/// The banner of `page`: the step of the tutorial the reader is at, above
/// the pages but its own.
fn banner(page: &str) -> Option<&str> {
    let at = page.find("data-tutorial-banner=\"")?;
    let from = page[..at].rfind("<aside")?;
    Some(&page[from..at + page[at..].find("</aside>")?])
}

/// The step of the tutorial the banner of `page` says the reader is at.
fn banner_at(page: &str) -> Option<&str> {
    let marker = "data-tutorial-banner=\"";
    let from = page.find(marker)? + marker.len();
    Some(&page[from..from + page[from..].find('"')?])
}

/// The step the page of the tutorial says the reader is at (`none` once
/// every step is done), when it shows it.
fn tutorial_at(page: &str) -> Option<&str> {
    let marker = "data-tutorial=\"";
    let from = page.find(marker)? + marker.len();
    Some(&page[from..from + page[from..].find('"')?])
}

/// What the page of the tutorial shows of `step`.
fn step<'a>(page: &'a str, step: &str) -> &'a str {
    let at = page
        .find(&format!("data-tutorial-step=\"{step}\""))
        .unwrap_or_else(|| panic!("no step {step} in {page}"));
    let from = page[..at].rfind("<li").unwrap();
    &page[from..at + page[at..].find("</li>").unwrap()]
}

/// Whether the page of the tutorial shows each of `steps` done (`true`) or ahead.
fn steps_done(page: &str, steps: &[&str], done: bool) -> bool {
    let marker = format!("data-completed=\"{done}\"");
    steps.iter().all(|word| step(page, word).contains(&marker))
}

/// What the settings show of their part `name`.
fn part<'a>(page: &'a str, name: &str) -> &'a str {
    let at = page
        .find(&format!("data-part=\"{name}\""))
        .unwrap_or_else(|| panic!("no part {name} in {page}"));
    let from = page[..at].rfind("<section").unwrap();
    &page[from..at + page[at..].find("</section>").unwrap()]
}

#[tokio::test]
async fn a_new_user_is_walked_through_the_tutorial_by_what_they_do() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;
    let all = ["recipe", "plat", "settings", "list", "groceries"];

    // Every step ahead: its page shows them all, the first where it leads
    // to, and the way to skip them.
    let page = cook.get(&router, TUTORIAL).await.body;
    assert!(
        page.contains("<title>Tutorial — imkitchen</title>"),
        "{page}"
    );
    assert!(page.contains(">Tutorial</h1>"), "{page}");
    assert_eq!(tutorial_at(&page), Some("recipe"), "{page}");
    assert!(page.contains(">Get started</h2>"), "{page}");
    assert!(steps_done(&page, &all, false), "{page}");
    let first = step(&page, "recipe");
    assert!(first.contains("aria-current=\"step\""), "{first}");
    assert!(first.contains(&format!("href=\"{NEW_RECIPE}\"")), "{first}");
    assert!(first.contains(&format!("href=\"{IMPORT}\"")), "{first}");
    assert!(!step(&page, "plat").contains("aria-current"), "{page}");
    assert!(
        step(&page, "settings").contains(&format!("href=\"{SETTINGS}\"")),
        "{page}"
    );
    assert!(
        page.contains(&format!("action=\"{SKIP_TUTORIAL}\"")),
        "{page}"
    );
    // Its page has the whole tutorial, and no banner: the other pages have
    // the step the reader is at, where it is done and the way to them all.
    assert_eq!(banner(&page), None, "{page}");
    let page = cook.get(&router, RECIPES).await.body;
    let at = banner(&page).unwrap();
    assert!(at.contains("data-tutorial-banner=\"recipe\""), "{at}");
    assert!(at.contains(&format!("href=\"{NEW_RECIPE}\"")), "{at}");
    assert!(at.contains(&format!("href=\"{IMPORT}\"")), "{at}");
    assert!(at.contains(&format!("href=\"{TUTORIAL}\"")), "{at}");
    // The kitchen, where who signs in lands, is one of them.
    let page = cook.get(&router, KITCHEN).await.body;
    assert_eq!(banner_at(&page), Some("recipe"), "{page}");

    // A recipe written: the page the browser is sent to leads to the next
    // step, which the api noted a moment after the recipe.
    let answer = cook.write(&router, NEW_RECIPE, &CREPES, None).await;
    let crepes = recipe_sent_to(&answer);
    let page = cook.get(&router, &answer.location).await.body;
    let at = banner(&page).unwrap();
    assert!(at.contains("data-tutorial-banner=\"plat\""), "{at}");
    assert!(at.contains(&format!("href=\"{NEW_DISH}\"")), "{at}");

    // A dish composed of it.
    let composed = [("name", "Crêpes party"), ("recipe_ids", crepes.as_str())];
    let answer = cook.post(&router, NEW_DISH, &composed).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, &answer.location).await.body;
    assert_eq!(banner_at(&page), Some("settings"), "{page}");

    // Where they left it, on another device too.
    // It follows no command there: it reads what app followed, a moment
    // later.
    let mut elsewhere = Browser::signed_in(&router, "en").await;
    let page = elsewhere
        .read_once(&app, &router, TUTORIAL, "the steps done", |page| {
            tutorial_at(page) == Some("settings")
        })
        .await;
    assert!(steps_done(&page, &all[..2], true), "{page}");
    assert!(steps_done(&page, &all[2..], false), "{page}");
    assert!(
        step(&page, "settings").contains("aria-current=\"step\""),
        "{page}"
    );

    // The settings saved as they stand write nothing, and do no step:
    // nothing is waited for (two seconds at most, when something is).
    let defaults = [("servings", "4"), ("meals", "7")];
    let started = tokio::time::Instant::now();
    let answer = cook.post(&router, "/settings/list", &defaults).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=list"),
        "{}",
        answer.body
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    let page = cook.get(&router, &answer.location).await.body;
    assert_eq!(banner_at(&page), Some("settings"), "{page}");
    // Changed, they do it.
    let list = [("servings", "2"), ("meals", "1")];
    let answer = cook.post(&router, "/settings/list", &list).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = cook.get(&router, &answer.location).await.body;
    assert_eq!(banner_at(&page), Some("list"), "{page}");

    // The list generated: the api draws from its own list of the dishes,
    // a moment behind what was written.
    eventually("the api to list the dish", || async {
        let (_, plats) = api
            .call(reqwest::Method::GET, "/v1/plats", Some(&token), json!({}))
            .await;
        (plats["plats"].as_array().map_or(0, Vec::len) == 1).then_some(())
    })
    .await;
    let answer = cook.post(&router, GENERATE, &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/kitchen?done=generated"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    let at = banner(&page).unwrap();
    assert!(at.contains("data-tutorial-banner=\"groceries\""), "{at}");
    assert!(at.contains(&format!("href=\"{GROCERIES}\"")), "{at}");

    // An item of the groceries checked: the last step. No page shows a step
    // any more, and its page says the tutorial is done, until it is
    // closed.
    let page = cook.get(&router, GROCERIES).await.body;
    let shown = items(&page);
    let flour = shown
        .iter()
        .find(|id| item(&page, id).contains("flour"))
        .unwrap_or_else(|| panic!("no flour in {page}"));
    let answer = cook
        .post(&router, &format!("/groceries/{flour}/check"), &[])
        .await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, GROCERIES),
        "{}",
        answer.body
    );
    let page = cook.get(&router, GROCERIES).await.body;
    assert_eq!(banner(&page), None, "{page}");
    let page = cook.get(&router, TUTORIAL).await.body;
    assert_eq!(tutorial_at(&page), Some("none"), "{page}");
    assert!(
        page.contains(">You went through the tutorial</h2>"),
        "{page}"
    );
    assert!(steps_done(&page, &all, true), "{page}");
    assert!(!page.contains("aria-current=\"step\""), "{page}");
    assert!(page.contains("Close the tutorial"), "{page}");
    // The api says the same, and so does the other device, in its
    // language.
    let (status, told) = api
        .call(
            reqwest::Method::GET,
            "/v1/tutorial",
            Some(&token),
            json!({}),
        )
        .await;
    assert_eq!(status, 200, "{told}");
    assert_eq!(told["completed"], json!(true), "{told}");
    assert_eq!(told["skipped"], json!(false), "{told}");
    elsewhere.language = "fr".to_owned();
    let page = elsewhere
        .read_once(&app, &router, TUTORIAL, "the tutorial done", |page| {
            page.contains(">Vous avez fait le tutoriel</h2>")
        })
        .await;
    assert!(page.contains("Fermer le tutoriel"), "{page}");

    // Closed: the browser is sent to the kitchen, its page has nothing left
    // to show and leads there too, and the settings start it over.
    let answer = cook.post(&router, SKIP_TUTORIAL, &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    let answer = cook.get(&router, TUTORIAL).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN));
    let page = cook.get(&router, SETTINGS).await.body;
    let tutorial = part(&page, "tutorial");
    assert!(tutorial.contains("data-state=\"completed\""), "{tutorial}");
    assert!(
        tutorial.contains("action=\"/settings/tutorial/restart\""),
        "{tutorial}"
    );
    assert!(
        !tutorial.contains("action=\"/settings/tutorial/skip\""),
        "{tutorial}"
    );

    app.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_tutorial_is_skipped_and_started_over_from_the_settings() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let router = app.router();
    let mut cook = Browser::signed_in(&router, "en").await;
    let token = api.root_token().await;

    // Nothing done: it can be skipped, and there is nothing to start over.
    let page = cook.get(&router, SETTINGS).await.body;
    let tutorial = part(&page, "tutorial");
    assert!(tutorial.contains("data-state=\"under_way\""), "{tutorial}");
    assert!(
        tutorial.contains(&format!("href=\"{TUTORIAL}\"")),
        "{tutorial}"
    );
    assert!(
        tutorial.contains("action=\"/settings/tutorial/skip\""),
        "{tutorial}"
    );
    assert!(
        !tutorial.contains("action=\"/settings/tutorial/restart\""),
        "{tutorial}"
    );
    assert!(!page.contains("data-done"), "{page}");

    // A step done: there is something to start over.
    let answer = cook.write(&router, NEW_RECIPE, &CREPES, None).await;
    recipe_sent_to(&answer);
    let page = cook.get(&router, SETTINGS).await.body;
    assert_eq!(banner_at(&page), Some("plat"), "{page}");
    let tutorial = part(&page, "tutorial");
    assert!(
        tutorial.contains("action=\"/settings/tutorial/restart\""),
        "{tutorial}"
    );

    // Skipped, on every device: no page shows it, and the steps done stay
    // done.
    let answer = cook.post(&router, "/settings/tutorial/skip", &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, "/settings?done=tutorial"),
        "{}",
        answer.body
    );
    let page = cook.get(&router, &answer.location).await.body;
    assert_eq!(banner(&page), None, "{page}");
    let tutorial = part(&page, "tutorial");
    assert!(tutorial.contains("data-state=\"skipped\""), "{tutorial}");
    assert!(tutorial.contains("data-done=\"tutorial\""), "{tutorial}");
    assert!(
        !tutorial.contains("action=\"/settings/tutorial/skip\""),
        "{tutorial}"
    );
    assert!(
        tutorial.contains("action=\"/settings/tutorial/restart\""),
        "{tutorial}"
    );
    let mut elsewhere = Browser::signed_in(&router, "en").await;
    elsewhere
        .read_once(&app, &router, TUTORIAL, "the tutorial skipped", |page| {
            tutorial_at(page).is_none()
        })
        .await;
    let answer = elsewhere.get(&router, TUTORIAL).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN));
    let page = elsewhere.get(&router, RECIPES).await.body;
    assert_eq!(banner(&page), None, "{page}");
    let (_, told) = api
        .call(
            reqwest::Method::GET,
            "/v1/tutorial",
            Some(&token),
            json!({}),
        )
        .await;
    assert_eq!(told["skipped"], json!(true), "{told}");
    assert_eq!(
        told["steps"][0],
        json!({ "step": "recipe", "completed": true }),
        "{told}"
    );

    // Started over: no step is done, the recipe written before included,
    // and the browser is sent to its page, where the first one is.
    let answer = cook.post(&router, "/settings/tutorial/restart", &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, TUTORIAL),
        "{}",
        answer.body
    );
    let page = cook.get(&router, TUTORIAL).await.body;
    assert_eq!(tutorial_at(&page), Some("recipe"), "{page}");
    let all = ["recipe", "plat", "settings", "list", "groceries"];
    assert!(steps_done(&page, &all, false), "{page}");
    elsewhere
        .read_once(
            &app,
            &router,
            RECIPES,
            "the tutorial started over",
            |page| banner_at(page) == Some("recipe"),
        )
        .await;
    let page = cook.get(&router, SETTINGS).await.body;
    let tutorial = part(&page, "tutorial");
    assert!(tutorial.contains("data-state=\"under_way\""), "{tutorial}");
    assert!(
        !tutorial.contains("action=\"/settings/tutorial/restart\""),
        "{tutorial}"
    );

    // Skipped from its page: the browser is sent to the kitchen.
    let answer = cook.post(&router, SKIP_TUTORIAL, &[]).await;
    assert_eq!(
        answer.sent_to(),
        (StatusCode::SEE_OTHER, KITCHEN),
        "{}",
        answer.body
    );
    let answer = cook.get(&router, TUTORIAL).await;
    assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, KITCHEN));
    let page = cook.get(&router, SETTINGS).await.body;
    assert!(
        part(&page, "tutorial").contains("data-state=\"skipped\""),
        "{page}"
    );

    // Nobody skips it nor starts it over without signing in.
    for path in [
        SKIP_TUTORIAL,
        "/settings/tutorial/skip",
        "/settings/tutorial/restart",
    ] {
        let answer = Browser::reading("en").post(&router, path, &[]).await;
        assert_eq!(answer.sent_to(), (StatusCode::SEE_OTHER, SIGN_IN), "{path}");
    }

    app.stop().await;
    api.shutdown().await;
}

/// How many rows app keeps of the user `user_id`, in every table that is
/// of a user.
async fn kept_of(app: &App, user_id: &str) -> i64 {
    let mut kept = 0;
    for (table, whose) in [
        ("recipes", "owner_id"),
        ("dishes", "owner_id"),
        ("lists", "owner_id"),
        ("groceries", "owner_id"),
        ("aisles", "owner_id"),
        ("settings", "user_id"),
        ("tutorials", "user_id"),
        ("sessions", "user_id"),
        ("users", "id"),
    ] {
        let rows: i64 = app
            .db
            .fetch_scalar(
                &format!("SELECT count(*) FROM {table} WHERE {whose} = ?1"),
                (user_id,),
            )
            .await
            .unwrap();
        kept += rows;
    }
    kept
}

#[tokio::test]
async fn app_keeps_nothing_of_a_user_whose_account_was_deleted() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut app = App::start(api.addr, &dir.path().join("app.db")).await;
    app.api = api.serve_http().await;
    let root = api.root_token().await;
    let post = reqwest::Method::POST;
    let put = reqwest::Method::PUT;

    // A user with something of everything app follows.
    let email = "alice@example.com";
    let credentials = json!({ "email": email, "password": "correct horse battery" });
    let (status, body) = api
        .call(post.clone(), "/v1/auth/register", None, credentials.clone())
        .await;
    assert_eq!(status, 202, "{body}");
    let mut with_code = credentials;
    with_code["code"] = json!(api.code(email, 0).await);
    let (status, body) = api
        .call(post.clone(), "/v1/auth/register", None, with_code)
        .await;
    assert_eq!(status, 201, "{body}");
    let token = body["token"].as_str().unwrap().to_owned();
    let user_id = body["user"]["id"].as_str().unwrap().to_owned();
    let recipe = json!({
        "title": "Soup",
        "servings": 2,
        "ingredients": [{ "name": "flour", "quantity": 250, "unit": "g" }],
    });
    let (status, body) = api
        .call(post.clone(), "/v1/recipes", Some(&token), recipe)
        .await;
    assert_eq!(status, 201, "{body}");
    let soup = body["id"].as_str().unwrap().to_owned();
    let plat = json!({ "name": "Dinner", "recipe_ids": [soup] });
    let (status, body) = api
        .call(post.clone(), "/v1/plats", Some(&token), plat)
        .await;
    assert_eq!(status, 201, "{body}");
    let meal = json!({ "recipe_id": soup });
    let (status, body) = api
        .call(post.clone(), "/v1/list/entries", Some(&token), meal)
        .await;
    assert_eq!(status, 201, "{body}");
    let (_, groceries) = api
        .call(
            reqwest::Method::GET,
            "/v1/groceries",
            Some(&token),
            json!({}),
        )
        .await;
    let flour = groceries["items"][0]["id"].as_str().unwrap();
    let check = format!("/v1/groceries/items/{flour}/check");
    let (status, body) = api.call(put.clone(), &check, Some(&token), json!({})).await;
    assert_eq!(status, 204, "{body}");
    let aisle = json!({ "name": "Grocery" });
    let (status, body) = api
        .call(post.clone(), "/v1/groceries/aisles", Some(&token), aisle)
        .await;
    assert_eq!(status, 201, "{body}");
    let language = json!({ "language": "fr" });
    let (status, body) = api
        .call(put, "/v1/settings/language", Some(&token), language)
        .await;
    assert_eq!(status, 204, "{body}");
    // A recipe, a dish, a list, groceries, aisles, settings, a tutorial,
    // the session that wrote them and who it signs in.
    app.settles("app to follow all of it", || async {
        (kept_of(&app, &user_id).await == 9).then_some(())
    })
    .await;

    let path = format!("/v1/admin/users/{user_id}");
    let (status, body) = api
        .call(reqwest::Method::DELETE, &path, Some(&root), json!({}))
        .await;
    assert_eq!(status, 204, "{body}");
    app.settles("app to keep nothing of the user", || async {
        (kept_of(&app, &user_id).await == 0).then_some(())
    })
    .await;

    app.stop().await;
    api.shutdown().await;
}
