//! admin against an api: its sidecar following the api's listener into a
//! store of its own, from scratch, as events come and after either was away,
//! the pages read from what it followed, who the api lets read them, and
//! what an administrator does from them, handed to the api.

use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use evento::remote::ServerHandle;
use evento::subscription::Subscription;
use imkitchen_admin::api::Api as Accounts;
use imkitchen_admin::config::ApiConfig;
use imkitchen_admin::db::{self, Db};
use imkitchen_admin::events::Events;
use imkitchen_admin::imports::Filter;
use imkitchen_admin::messages::Status;
use imkitchen_admin::session::Sessions;
use imkitchen_admin::users::State;
use imkitchen_admin::{app, config, images, imports, messages, recipes, subscriptions, users};
use imkitchen_aggregates::contact::{Reopened, Resolved, Sent};
use imkitchen_aggregates::identity::{Deleted, EmailRegistered, ProfileUpdated, User};
use imkitchen_aggregates::image::{RecipeImage, Released, Stored, Used};
use imkitchen_aggregates::recipe::{self, Ingredient, Instruction};
use imkitchen_aggregates::recipe_import::{Failed, Imported};
use imkitchen_api::auth::Auth;
use imkitchen_api::cluster::{self, Cluster, Executor};
use imkitchen_api::config::{
    AuthConfig, RootConfig, Secret, SidecarTokens, SidecarsConfig, Timeouts,
};
use imkitchen_api::images::Images;
use imkitchen_api::mail::{ContactMail, MailError, Mailer, code_mails_subscription};
use imkitchen_api::recipes::Web;
use imkitchen_api::server::{self, AppState};
use imkitchen_api::sidecars;
use serde_json::{Value, json};
use tempfile::TempDir;
use timada_core::Picture;
use timada_identity::CodeMail;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use topcoat::asset::{
    AssetConfig, MANIFEST_VERSION, Manifest, ManifestEntry, RouterBuilderAssetExt,
};
use topcoat::cookie::Key;
use topcoat::router::header::{CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router, StatusCode, to_bytes};

const ADMIN_TOKEN: &str = "the token of admin in the tests, 32 characters";

/// What the cookies of the tests are encrypted under.
const SESSION_KEY: &[u8] = b"the key of the sessions in the tests, 32 bytes or more";

/// Where the browsers of the tests get the pictures.
const PICTURES: &str = "https://api.test";

/// An address of the api nothing answers at.
const NOWHERE: &str = "http://127.0.0.1:1";

/// The root account of the api of the tests.
const ROOT_EMAIL: &str = "root@example.com";
const ROOT_PASSWORD: &str = "root test password";
/// The argon2 hash of [`ROOT_PASSWORD`].
const ROOT_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$diXOV+PTSdOCfHj2wDAlMA$iVEeQUJsww/h81mHmrcmcJRWuZs2mY3bopNrchI/yog";

/// A password that passes the policy.
const PASSWORD: &str = "correct horse battery";

/// How long a test waits for what admin does on its own time.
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

/// The api's routes, served over HTTP as the api serves them, its codes
/// mailed into an outbox.
struct Http {
    url: String,
    client: reqwest::Client,
    outbox: Arc<Outbox>,
    /// What the api does on its own time, of what the tests need: its
    /// codes mailed, and the list of the recipes it finds the recipes that
    /// show a picture in.
    subscriptions: Vec<Subscription>,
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
        let listing = imkitchen_api::recipes::subscription(db.clone())
            .start(&self.executor.local_reads())
            .await
            .unwrap();
        let state = AppState {
            cluster: self.cluster.clone(),
            executor: self.executor.clone(),
            db,
            auth,
            sign_ins: Arc::default(),
            pages: Arc::new(Web::new().unwrap()),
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
            subscriptions: vec![mailing, listing],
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

    /// Creates the account of `email` with [`PASSWORD`], through the api's
    /// routes; its id.
    async fn sign_up(&self, email: &str) -> String {
        let credentials = json!({ "email": email, "password": PASSWORD });
        let (status, body) = self
            .call(
                reqwest::Method::POST,
                "/v1/auth/register",
                None,
                credentials.clone(),
            )
            .await;
        assert_eq!(status, 202, "{body}");
        let mut credentials = credentials;
        credentials["code"] = json!(self.code(email, 0).await);
        let (status, body) = self
            .call(
                reqwest::Method::POST,
                "/v1/auth/register",
                None,
                credentials,
            )
            .await;
        assert_eq!(status, 201, "{body}");
        body["user"]["id"].as_str().unwrap().to_owned()
    }

    /// Root makes the user `id` an administrator, or one no more.
    async fn set_role(&self, id: &str, role: &str) {
        let (status, body) = self
            .call(
                reqwest::Method::POST,
                "/v1/auth/sign-in",
                None,
                json!({ "email": ROOT_EMAIL, "password": ROOT_PASSWORD }),
            )
            .await;
        assert_eq!(status, 201, "{body}");
        let (status, body) = self
            .call(
                reqwest::Method::PUT,
                &format!("/v1/admin/users/{id}/role"),
                body["token"].as_str(),
                json!({ "role": role }),
            )
            .await;
        assert_eq!(status, 204, "{body}");
    }

    async fn listen(executor: &Executor, addr: SocketAddr) -> (ServerHandle, SocketAddr) {
        let config = SidecarsConfig {
            listen: addr,
            tls_cert: None,
            tls_key: None,
            tokens: SidecarTokens {
                www: None,
                admin: Some(Secret::new(ADMIN_TOKEN)),
                app: None,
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

    /// Registers a user as the api does; its id.
    async fn register(&self, email: &str) -> String {
        evento::create()
            .event(&EmailRegistered {
                email: email.to_owned(),
                label: email.to_owned(),
                password_hash: "$argon2id$not-a-hash".to_owned(),
            })
            .commit(&self.executor)
            .await
            .unwrap()
    }

    async fn version(&self, id: &str) -> u16 {
        evento::read::<User>(id)
            .execute(&self.executor)
            .await
            .unwrap()
            .len() as u16
    }

    async fn rename(&self, id: &str, email: &str, label: &str) {
        evento::append(id)
            .original_version(self.version(id).await)
            .event(&ProfileUpdated {
                account: email.to_owned(),
                label: label.to_owned(),
            })
            .commit(&self.executor)
            .await
            .unwrap();
    }

    async fn delete(&self, id: &str) {
        evento::append(id)
            .original_version(self.version(id).await)
            .event(&Deleted)
            .commit(&self.executor)
            .await
            .unwrap();
    }

    /// Writes a recipe of `owner_id` as the api does, with flour and
    /// `ingredient`; its id.
    async fn write_recipe(&self, owner_id: &str, title: &str, ingredient: &str) -> String {
        evento::create()
            .event(&recipe::Created {
                owner_id: owner_id.to_owned(),
                title: title.to_owned(),
                description: format!("How {title} is made."),
                ingredients: vec![
                    Ingredient {
                        name: "flour".to_owned(),
                        quantity: Some(250.0),
                        unit: Some("g".to_owned()),
                        note: None,
                    },
                    Ingredient {
                        name: ingredient.to_owned(),
                        quantity: None,
                        unit: None,
                        note: None,
                    },
                ],
                instructions: vec![step("Mix.", None), step("Cook.", Some(20))],
                prep_minutes: 10,
                cook_minutes: 20,
                servings: 4,
            })
            .commit(&self.executor)
            .await
            .unwrap()
    }

    /// Appends `event` to the recipe `id`, which has `version` events.
    async fn change_recipe<D: evento::AggregateEvent + bitcode::Encode>(
        &self,
        id: &str,
        version: u16,
        event: &D,
    ) {
        evento::append(id)
            .original_version(version)
            .event(event)
            .commit(&self.executor)
            .await
            .unwrap();
    }

    /// Notes a try at importing the page at `url` for `user_id`, as the api
    /// does: the recipe it gave, or why it gave none.
    async fn note_import(&self, user_id: &str, url: &str, outcome: Result<&str, &str>) {
        let (user_id, url) = (user_id.to_owned(), url.to_owned());
        let mut write = evento::create();
        match outcome {
            Ok(recipe_id) => write.event(&Imported {
                user_id,
                url,
                page_sent: false,
                recipe_id: recipe_id.to_owned(),
            }),
            Err(reason) => write.event(&Failed {
                user_id,
                url,
                page_sent: true,
                reason: reason.to_owned(),
            }),
        };
        write.commit(&self.executor).await.unwrap();
    }

    /// Appends `event` to the picture `image_id`, which has `version`
    /// events.
    async fn picture<D: evento::AggregateEvent + bitcode::Encode>(
        &self,
        image_id: &str,
        version: u16,
        event: &D,
    ) {
        evento::append(image_id)
            .original_version(version)
            .event(event)
            .commit(&self.executor)
            .await
            .unwrap();
    }

    /// Takes a message as the api does; its id.
    async fn write_message(&self, name: &str, message: &str) -> String {
        evento::create()
            .event(&Sent {
                name: name.to_owned(),
                email: format!("{}@example.com", name.to_lowercase()),
                message: message.to_owned(),
                language: "fr".to_owned(),
            })
            .commit(&self.executor)
            .await
            .unwrap()
    }

    /// Appends `event` to the message `id`, which has `version` events.
    async fn note_on_message<D: evento::AggregateEvent + bitcode::Encode>(
        &self,
        id: &str,
        version: u16,
        event: &D,
    ) {
        evento::append(id)
            .original_version(version)
            .event(event)
            .commit(&self.executor)
            .await
            .unwrap();
    }

    /// Stops answering HTTP, and what it does on its own time with it.
    async fn stop_http(&mut self) {
        if let Some(http) = self.http.take() {
            for subscription in http.subscriptions {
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

/// admin over the store at `path`, following the api at `addr`.
struct Admin {
    db: Db,
    events: Events,
    subscriptions: Vec<Subscription>,
    /// Where it asks the api who reads its pages: nowhere, until a test
    /// says.
    api: String,
}

impl Admin {
    async fn start(addr: SocketAddr, path: &Path) -> Self {
        Self::start_with(addr, path, ADMIN_TOKEN).await
    }

    async fn start_with(addr: SocketAddr, path: &Path, token: &str) -> Self {
        drop(db::migrate(path).await.unwrap());
        let store = db::open(path).await.unwrap();
        let db = Db::from(store.clone());
        let api = ApiConfig {
            url: NOWHERE.to_owned(),
            public_url: None,
            events: addr.to_string(),
            token: Some(config::Secret::new(token)),
            tls_ca: None,
            tls_server_name: None,
        };
        let events = Events::connect(&api, store).unwrap();
        let subscriptions = subscriptions::start(events.executor(), &db).await.unwrap();
        Self {
            db,
            events,
            subscriptions,
            api: NOWHERE.to_owned(),
        }
    }

    /// Waits until admin counts `expected` users.
    async fn counts(&self, expected: u64) {
        eventually(&format!("admin to count {expected} users"), || async {
            (users::count(&self.db).await.unwrap() == expected).then_some(())
        })
        .await;
    }

    /// The pages, their stylesheet at an address of the tests.
    fn router(&self) -> Router {
        self.router_with(false)
    }

    /// The pages, as admin serves them when it is reached over HTTPS
    /// (`secure`) or not.
    fn router_with(&self, secure: bool) -> Router {
        let api = Accounts::new(&ApiConfig {
            url: self.api.clone(),
            public_url: Some(PICTURES.to_owned()),
            events: "127.0.0.1:1".to_owned(),
            token: None,
            tls_ca: None,
            tls_server_name: None,
        })
        .unwrap();
        // The same key each time: a browser of the tests keeps its session
        // from a router to the next.
        let sessions = Sessions {
            key: Key::derive_from(SESSION_KEY),
            secure,
        };
        // The stylesheet, and the fonts of the design.
        let mut assets = vec![ManifestEntry {
            id: app::STYLESHEET.id(),
            file: "tailwind.css".to_owned(),
            hash: String::new(),
            content_type: "text/css".to_owned(),
        }];
        assets.extend(
            imkitchen_design::web::files().map(|(file, kind, asset)| ManifestEntry {
                id: asset.id(),
                file: file.to_owned(),
                hash: String::new(),
                content_type: kind.to_owned(),
            }),
        );
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            assets,
        };
        app::router(self.db.clone(), self.events.clone(), api, sessions)
            .assets(AssetConfig::hosted_at("https://assets.test", manifest))
            .build()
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
    body: String,
}

/// A browser: it keeps the cookies it is given, and sends them back.
#[derive(Default, Clone)]
struct Browser {
    /// By name, as `name=value`.
    cookies: Vec<(String, String)>,
}

impl Browser {
    async fn get(&mut self, router: &Router, path: &str) -> Answer {
        self.send(router, "GET", path, None).await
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
        self.send(router, "POST", path, Some(form.join("&"))).await
    }

    /// Asks for `path`, with `form` as what a form posts when there is one.
    async fn send(
        &mut self,
        router: &Router,
        method: &str,
        path: &str,
        form: Option<String>,
    ) -> Answer {
        let mut request = Request::builder().method(method).uri(path);
        if !self.cookies.is_empty() {
            let pairs: Vec<&str> = self.cookies.iter().map(|(_, pair)| pair.as_str()).collect();
            request = request.header(COOKIE, pairs.join("; "));
        }
        let body = match form {
            Some(form) => {
                request = request.header(CONTENT_TYPE, "application/x-www-form-urlencoded");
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
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Answer {
            status,
            location,
            set_cookies,
            body: String::from_utf8(body.to_vec()).unwrap(),
        }
    }

    /// Signs in through the form, the code the api mails typed at the
    /// second step when there is one: `nth` is how many it mailed to
    /// `email` before.
    async fn sign_in(
        &mut self,
        router: &Router,
        api: &Api,
        email: &str,
        password: &str,
        nth: usize,
    ) -> Answer {
        let credentials = [("email", email), ("password", password)];
        let answer = self.post(router, "/sign-in", &credentials).await;
        if !answer.body.contains("data-sign-in=\"code-sent\"") {
            return answer;
        }
        assert_eq!(answer.status, StatusCode::OK);
        // The page that asks the code asks nothing else.
        assert!(answer.body.contains("name=\"code\""), "{}", answer.body);
        assert!(!answer.body.contains("name=\"email\""), "{}", answer.body);
        assert!(
            !answer.body.contains("name=\"password\""),
            "{}",
            answer.body
        );
        let code = api.code(email, nth).await;
        self.post(router, "/sign-in", &[("code", &code)]).await
    }
}

/// `GET path` as a browser that keeps nothing: the status and the body.
async fn get(router: &Router, path: &str) -> (StatusCode, String) {
    let answer = Browser::default().get(router, path).await;
    (answer.status, answer.body)
}

fn step(text: &str, timer_minutes: Option<u32>) -> Instruction {
    Instruction {
        text: text.to_owned(),
        timer_minutes,
        image: None,
    }
}

fn dir() -> TempDir {
    tempfile::tempdir().unwrap()
}

#[tokio::test]
async fn admin_counts_the_users_from_scratch_then_as_events_come() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    // Registered before admin ever ran.
    let alice = api.register("alice@example.com").await;
    api.register("bob@example.com").await;

    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.counts(2).await;

    let carol = api.register("carol@example.com").await;
    admin.counts(3).await;
    // A user who changes is the same user.
    api.rename(&carol, "carol@example.com", "Carol").await;
    api.delete(&alice).await;
    admin.counts(2).await;
    assert_eq!(admin.events.state(), "connected");

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn admin_that_was_away_catches_up_from_where_it_stopped() {
    let dir = dir();
    let store = dir.path().join("admin.db");
    let api = Api::start(dir.path()).await;
    let alice = api.register("alice@example.com").await;

    let admin = Admin::start(api.addr, &store).await;
    admin.counts(1).await;
    admin.stop().await;

    // Nobody follows.
    api.register("bob@example.com").await;
    api.register("carol@example.com").await;
    api.delete(&alice).await;

    // The same store: what it counted is there, and its cursor.
    let admin = Admin::start(api.addr, &store).await;
    assert_eq!(users::count(&admin.db).await.unwrap(), 1);
    admin.counts(2).await;

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn admin_starts_without_the_api_and_catches_up_when_it_is_back() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.register("alice@example.com").await;
    api.stop_listening().await;

    // Nothing listens where admin dials.
    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    assert!(
        !admin
            .events
            .reached(Duration::from_millis(200))
            .await
            .unwrap()
    );
    assert_eq!(admin.events.state(), "connecting");
    assert_eq!(users::count(&admin.db).await.unwrap(), 0);
    let (status, _) = get(&admin.router(), "/sign-in").await;
    assert_eq!(status, StatusCode::OK, "the pages are served all the same");

    api.listen_again().await;
    admin.counts(1).await;

    // The listener goes away under admin, which keeps running.
    api.stop_listening().await;
    api.register("bob@example.com").await;
    api.listen_again().await;
    admin.counts(2).await;

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn admin_is_told_when_the_api_does_not_know_its_token() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    api.register("alice@example.com").await;

    let admin = Admin::start_with(
        api.addr,
        &dir.path().join("admin.db"),
        "not the token of admin, whatever its length",
    )
    .await;
    let err = admin.events.reached(SETTLE).await.unwrap_err();
    assert!(format!("{err:#}").contains("api.token"), "{err:#}");
    assert_eq!(admin.events.state(), "refused");
    assert_eq!(users::count(&admin.db).await.unwrap(), 0);

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn the_dashboard_says_what_admin_followed() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    api.register("alice@example.com").await;
    api.register("bob@example.com").await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let mut root = Browser::default();
    let answer = root
        .sign_in(&router, &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    // Root is a user too, once it signed in.
    admin.counts(3).await;

    let page = root.get(&router, "/").await;
    assert_eq!(page.status, StatusCode::OK);
    let page = page.body;
    assert!(
        page.starts_with("<!DOCTYPE html><html lang=\"en\""),
        "{page}"
    );
    assert!(page.contains("<title>imkitchen admin</title>"), "{page}");
    assert!(
        page.contains("data-number=\"users\" data-value=\"3\""),
        "{page}"
    );
    assert!(
        page.contains("href=\"https://assets.test/tailwind.css\""),
        "{page}"
    );
    // The fonts of the design are served by admin itself.
    for font in ["Figtree.woff2", "YoungSerif.woff2"] {
        assert!(
            page.contains(&format!("src:url(\"https://assets.test/{font}\")")),
            "{page}"
        );
    }
    // So is the icon the tab shows.
    for icon in ["icon.svg", "icon-32.png", "touch-icon.png"] {
        assert!(
            page.contains(&format!("href=\"https://assets.test/{icon}\"")),
            "{page}"
        );
    }
    // No search engine is to list a page of admin.
    assert!(page.contains("content=\"noindex, nofollow\""), "{page}");

    // Nothing else is a page.
    let page = root.get(&router, "/nowhere").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(
        page.body.contains("This page does not exist"),
        "{}",
        page.body
    );
    assert!(page.body.contains("data-account"), "{}", page.body);

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn nobody_reads_a_page_without_signing_in() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    let router = admin.router();
    let mut visitor = Browser::default();

    // A page, and what is the address of none: nothing tells them apart.
    for path in ["/", "/nowhere", "/sign-in/nowhere"] {
        let answer = visitor.get(&router, path).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{path}");
        assert_eq!(answer.location, "/sign-in", "{path}");
        assert!(answer.body.is_empty(), "{path}: {}", answer.body);
    }
    // A cookie anyone can write is the session of nobody.
    visitor.cookies = vec![("session".to_owned(), "session=anything".to_owned())];
    let answer = visitor.get(&router, "/").await;
    assert_eq!(
        (answer.status, answer.location.as_str()),
        (StatusCode::SEE_OTHER, "/sign-in")
    );

    let page = visitor.get(&router, "/sign-in").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("action=\"/sign-in\""), "{}", page.body);
    assert!(page.body.contains("name=\"password\""), "{}", page.body);
    assert!(!page.body.contains("name=\"code\""), "{}", page.body);
    assert!(!page.body.contains("data-number"), "{}", page.body);
    assert!(
        page.body.contains("content=\"noindex, nofollow\""),
        "{}",
        page.body
    );

    // Signing out who is not signed in sends them to sign in.
    let answer = Browser::default().post(&router, "/sign-out", &[]).await;
    assert_eq!(
        (answer.status, answer.location.as_str()),
        (StatusCode::SEE_OTHER, "/sign-in")
    );

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn an_administrator_signs_in_and_out() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let mut root = Browser::default();

    // A wrong password is refused as the api words it, and keeps nothing.
    let answer = root
        .post(
            &router,
            "/sign-in",
            &[("email", ROOT_EMAIL), ("password", "not the password")],
        )
        .await;
    assert_eq!(
        answer.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        answer.body
    );
    assert!(
        answer.body.contains("data-sign-in=\"refused\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("value=\"root@example.com\""));
    assert!(!answer.body.contains("not the password"), "{}", answer.body);
    assert!(answer.set_cookies.is_empty(), "{:?}", answer.set_cookies);
    assert_eq!(root.get(&router, "/").await.status, StatusCode::SEE_OTHER);

    // Root needs no code.
    let answer = root
        .post(
            &router,
            "/sign-in",
            &[("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, "/");
    // The cookie is the browser's alone: no script reads it, no other site
    // posts with it, and what it holds is not the token.
    let [cookie] = &answer.set_cookies[..] else {
        panic!("{:?}", answer.set_cookies);
    };
    assert!(cookie.starts_with("session="), "{cookie}");
    for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age="] {
        assert!(cookie.contains(attribute), "{attribute}: {cookie}");
    }
    assert!(!cookie.contains("Secure"), "{cookie}");
    assert!(!cookie.contains("token"), "{cookie}");

    let page = root.get(&router, "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("data-account=\"root@example.com\""),
        "{}",
        page.body
    );
    assert!(page.body.contains("action=\"/sign-out\""), "{}", page.body);

    // Signed out, the browser keeps nothing, and what it kept opens
    // nothing: the session ended at the api.
    let signed_in = root.clone();
    let answer = root.post(&router, "/sign-out", &[]).await;
    assert_eq!(
        (answer.status, answer.location.as_str()),
        (StatusCode::SEE_OTHER, "/sign-in")
    );
    assert!(root.cookies.is_empty(), "{:?}", answer.set_cookies);
    assert_eq!(root.get(&router, "/").await.status, StatusCode::SEE_OTHER);
    let mut replayed = signed_in;
    let answer = replayed.get(&router, "/").await;
    assert_eq!(
        (answer.status, answer.location.as_str()),
        (StatusCode::SEE_OTHER, "/sign-in")
    );
    assert!(replayed.cookies.is_empty(), "the cookie is taken back");

    // Reached over HTTPS, admin only ever has the cookie sent encrypted.
    let answer = Browser::default()
        .sign_in(&admin.router_with(true), &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert!(
        answer.set_cookies[0].contains("Secure"),
        "{:?}",
        answer.set_cookies
    );

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_user_who_is_not_an_administrator_reads_no_page() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let alice = api.sign_up("alice@example.com").await;
    let mut browser = Browser::default();

    // The password is hers, and the api signs her in, with no code: admin
    // does not.
    let answer = browser
        .sign_in(&router, &api, "alice@example.com", PASSWORD, 1)
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.body);
    assert!(
        answer.body.contains("data-sign-in=\"not-admin\""),
        "{}",
        answer.body
    );
    assert!(answer.set_cookies.is_empty(), "{:?}", answer.set_cookies);
    for path in ["/", "/nowhere"] {
        let answer = browser.get(&router, path).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{path}");
        assert_eq!(answer.location, "/sign-in", "{path}");
    }

    // Made an administrator, she is mailed a code, and asked it alone:
    // what she typed stays with the browser, where no script reads it and
    // only this page gets it back, and her password is in no page.
    api.set_role(&alice, "admin").await;
    let answer = browser
        .post(
            &router,
            "/sign-in",
            &[("email", "alice@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let page = &answer.body;
    assert!(page.contains("data-sign-in=\"code-sent\""), "{page}");
    assert!(page.contains("alice@example.com"), "{page}");
    assert!(page.contains("name=\"code\""), "{page}");
    assert!(!page.contains("name=\"password\""), "{page}");
    assert!(!page.contains(PASSWORD), "{page}");
    let pending = answer
        .set_cookies
        .iter()
        .find(|cookie| cookie.starts_with("pending="))
        .expect("what was typed");
    for attribute in ["HttpOnly", "SameSite=Lax", "Path=/sign-in", "Max-Age=900"] {
        assert!(pending.contains(attribute), "{attribute}: {pending}");
    }
    assert!(!pending.contains(PASSWORD), "{pending}");

    // A wrong code is asked for again, and still alone.
    let answer = browser
        .post(&router, "/sign-in", &[("code", "000000")])
        .await;
    assert!(answer.status.is_client_error(), "{}", answer.status);
    assert!(
        answer.body.contains("data-sign-in=\"refused\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("name=\"code\""), "{}", answer.body);
    assert!(
        !answer.body.contains("name=\"password\""),
        "{}",
        answer.body
    );

    // A code typed by a browser that keeps nothing of the form: it starts
    // over.
    let answer = Browser::default()
        .post(&router, "/sign-in", &[("code", "123456")])
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        answer.body.contains("data-sign-in=\"expired\""),
        "{}",
        answer.body
    );

    // The code: she reads the pages.
    let code = api.code("alice@example.com", 1).await;
    let answer = browser.post(&router, "/sign-in", &[("code", &code)]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let page = browser.get(&router, "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains("data-account=\"alice@example.com\""),
        "{}",
        page.body
    );

    // One no more, wherever that was decided. Who she is was asked of the
    // api a moment ago, and a page goes by it; a command does not: the
    // session she has does nothing further, and is taken from her browser.
    api.set_role(&alice, "user").await;
    assert_eq!(browser.get(&router, "/").await.status, StatusCode::OK);
    let answer = browser.post(&router, "/users/root/sign-out", &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.location, "/sign-in?refused=1");
    assert!(browser.cookies.is_empty(), "{:?}", answer.set_cookies);
    let page = browser.get(&router, &answer.location).await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    assert!(
        page.body.contains("data-sign-in=\"not-admin\""),
        "{}",
        page.body
    );

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn nobody_is_let_through_while_the_api_is_away() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let mut root = Browser::default();
    let answer = root
        .sign_in(&admin.router(), &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // Nothing answers where admin asks who reads it.
    admin.api = NOWHERE.to_owned();
    let router = admin.router();
    let answer = root.get(&router, "/").await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!answer.body.contains("data-number"), "{}", answer.body);
    assert!(!root.cookies.is_empty(), "the session is kept for later");

    let answer = Browser::default()
        .post(
            &router,
            "/sign-in",
            &[("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        answer.body.contains("data-sign-in=\"failed\""),
        "{}",
        answer.body
    );

    // Signing out forgets the session all the same.
    let answer = root.post(&router, "/sign-out", &[]).await;
    assert_eq!(
        (answer.status, answer.location.as_str()),
        (StatusCode::SEE_OTHER, "/sign-in")
    );
    assert!(root.cookies.is_empty(), "{:?}", answer.set_cookies);

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn an_administrator_reads_on_while_the_api_is_stopped() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let mut root = Browser::default();
    let answer = root
        .sign_in(&router, &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(root.get(&router, "/").await.status, StatusCode::OK);

    api.stop_http().await;
    api.stop_listening().await;

    // Who reads was asked of the api a moment ago: the pages are read
    // from what admin holds.
    for path in ["/", "/users", "/recipes", "/messages"] {
        let page = root.get(&router, path).await;
        assert_eq!(page.status, StatusCode::OK, "{path}: {}", page.body);
    }
    // A command asks the api again, which does not answer: admin goes by
    // what it last said, and the page says the command was not done.
    let answer = root.post(&router, "/users/root/sign-out", &[]).await;
    assert_eq!(answer.status, StatusCode::BAD_GATEWAY, "{}", answer.body);
    assert!(answer.body.contains("data-not-done"), "{}", answer.body);
    assert!(!root.cookies.is_empty(), "the session is kept for later");

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn health_says_how_admin_stands_with_the_api() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    assert!(admin.events.reached(SETTLE).await.unwrap());

    let (status, body) = get(&admin.router(), "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"status":"ok","api":"connected"}"#);

    admin.stop().await;
    api.shutdown().await;
}

/// The picture of the tests, as its stream is named.
const PICTURE: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn picture() -> Picture {
    let mut picture = Picture {
        width: 1600,
        height: 1200,
        ..Picture::default()
    };
    picture.listing.size = 40_000;
    picture.page.size = 260_000;
    picture
}

fn shown(use_id: &str) -> recipe::ImageSet {
    recipe::ImageSet {
        image: RecipeImage {
            image_id: PICTURE.to_owned(),
            use_id: use_id.to_owned(),
            file_id: "file-1".to_owned(),
            picture: picture(),
        },
    }
}

/// What the tests have imkitchen hold: two users, alice with pancakes
/// (imported, with a picture) and a soup that is deleted, bob with crêpes
/// that share the picture; an import that failed, twice from the same
/// site; two messages.
struct Kitchen {
    alice: String,
    bob: String,
    pancakes: String,
    crepes: String,
    message: String,
}

impl Kitchen {
    async fn fill(api: &Api) -> Self {
        let alice = api.register("alice@example.com").await;
        let bob = api.register("bob@example.com").await;
        api.rename(&bob, "bob@example.com", "Bob Léger").await;

        let pancakes = api.write_recipe(&alice, "Pancakes", "milk").await;
        let soup = api.write_recipe(&alice, "Soup", "leek").await;
        let crepes = api.write_recipe(&bob, "Crêpes", "rum").await;
        api.change_recipe(&soup, 1, &recipe::Deleted).await;

        // One picture, shown by two recipes; a third use came and went.
        let stored = Stored {
            file_id: "file-1".to_owned(),
            picture: picture(),
            use_id: "use-1".to_owned(),
        };
        api.picture(PICTURE, 0, &stored).await;
        api.change_recipe(&pancakes, 1, &shown("use-1")).await;
        let used = |use_id: &str| Used {
            use_id: use_id.to_owned(),
        };
        api.picture(PICTURE, 1, &used("use-2")).await;
        api.change_recipe(&crepes, 1, &shown("use-2")).await;
        api.picture(PICTURE, 2, &used("use-3")).await;
        let released = Released {
            use_id: "use-3".to_owned(),
        };
        api.picture(PICTURE, 3, &released).await;

        let marmiton = "https://www.marmiton.org/recettes/pancakes";
        api.note_import(&alice, marmiton, Ok(&pancakes)).await;
        let captcha = "https://captcha.example.com/soup";
        api.note_import(&alice, captcha, Err("page_unreachable"))
            .await;
        api.note_import(&bob, captcha, Err("no_recipe_on_page"))
            .await;

        api.write_message("Carol", "Hello!").await;
        let message = api
            .write_message("Dave", "Bonjour,\nune question sur les crêpes.")
            .await;

        Self {
            alice,
            bob,
            pancakes,
            crepes,
            message,
        }
    }

    /// Waits until the read models of `admin` hold all of it.
    async fn followed(&self, admin: &Admin) {
        eventually("admin to follow the kitchen", || async {
            let db = &admin.db;
            let recipe = recipes::row(db, &self.crepes).await.unwrap();
            let leger = users::Filter {
                q: Some("léger"),
                ..Default::default()
            };
            let settled = users::found(db, leger).await.unwrap() == 1
                && recipes::count(db, None).await.unwrap() == 2
                && recipe.is_some_and(|recipe| recipe.image_id.is_some())
                && imports::count(db, Filter::default()).await.unwrap() == 3
                && images::row(db, PICTURE)
                    .await
                    .unwrap()
                    .is_some_and(|image| image.uses == 2)
                && messages::count(db, Status::All).await.unwrap() == 2;
            settled.then_some(())
        })
        .await;
    }
}

#[tokio::test]
async fn the_read_models_are_built_from_scratch_and_follow() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    // All of it written before admin ever ran.
    let kitchen = Kitchen::fill(&api).await;

    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    kitchen.followed(&admin).await;
    let db = &admin.db;

    // The users, searched whatever the case and the accents.
    assert_eq!(users::count(db).await.unwrap(), 2);
    let leger = users::Filter {
        q: Some("LEGER"),
        ..Default::default()
    };
    let found = users::list(db, leger, 0, 10).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].id.as_str(), found[0].label.as_str()),
        (kitchen.bob.as_str(), "Bob Léger")
    );
    // And filtered by where their account stands and by role.
    for (state, admin, expected) in [
        (None, None, 2),
        (Some(State::Active), None, 2),
        (Some(State::Suspended), None, 0),
        (Some(State::Deleted), None, 0),
        (None, Some(false), 2),
        (None, Some(true), 0),
        (Some(State::Active), Some(true), 0),
    ] {
        let filter = users::Filter {
            q: None,
            state,
            admin,
        };
        assert_eq!(
            users::found(db, filter).await.unwrap(),
            expected,
            "{filter:?}"
        );
        let listed = users::list(db, filter, 0, 10).await.unwrap();
        assert_eq!(listed.len() as u64, expected, "{filter:?}");
    }

    // The recipes that are not deleted, with all they say.
    assert_eq!(recipes::count(db, Some("crepes")).await.unwrap(), 1);
    assert_eq!(
        recipes::count(db, Some("leek")).await.unwrap(),
        0,
        "deleted"
    );
    assert_eq!(recipes::count_of(db, &kitchen.alice).await.unwrap(), 1);
    let pancakes = recipes::row(db, &kitchen.pancakes).await.unwrap().unwrap();
    assert_eq!(pancakes.owner_id, kitchen.alice);
    assert_eq!(pancakes.ingredients.0.len(), 2);
    assert_eq!(pancakes.ingredients.0[0].quantity, Some(250.0));
    let steps = &pancakes.instructions.0;
    assert_eq!(steps.len(), 2);
    assert_eq!(
        (steps[0].text.as_str(), steps[0].timer_minutes),
        ("Mix.", None)
    );
    assert_eq!(
        (steps[1].text.as_str(), steps[1].timer_minutes),
        ("Cook.", Some(20))
    );
    assert_eq!(pancakes.image_id.as_deref(), Some(PICTURE));
    assert_eq!(pancakes.file_id.as_deref(), Some("file-1"));

    // The imports, and where they are made from.
    let failed = Filter {
        failed: true,
        host: None,
    };
    assert_eq!(imports::count(db, failed).await.unwrap(), 2);
    let import = imports::of_recipe(db, &kitchen.pancakes).await.unwrap();
    assert_eq!(import.unwrap().host, "marmiton.org");
    let sources = imports::sources(db, 10).await.unwrap();
    let sources: Vec<_> = sources
        .iter()
        .map(|source| {
            (
                source.host.as_str(),
                source.imported,
                source.failed,
                source.page_sent,
            )
        })
        .collect();
    assert_eq!(
        sources,
        [("captcha.example.com", 0, 2, 2), ("marmiton.org", 1, 0, 0)]
    );

    // The picture, stored once and shown twice.
    assert_eq!(images::count(db, false).await.unwrap(), 1);
    assert_eq!(images::count(db, true).await.unwrap(), 1);
    let image = images::row(db, PICTURE).await.unwrap().unwrap();
    assert_eq!(
        (image.width, image.height, image.bytes),
        (1600, 1200, 300_000)
    );
    let showing = recipes::showing(db, PICTURE, 10).await.unwrap();
    let mut showing: Vec<_> = showing.iter().map(|recipe| recipe.title.as_str()).collect();
    showing.sort();
    assert_eq!(showing, ["Crêpes", "Pancakes"]);

    // The messages, as they were written.
    let message = messages::get(db, &kitchen.message).await.unwrap().unwrap();
    assert_eq!(message.name, "Dave");
    assert_eq!(message.email, "dave@example.com");
    assert_eq!(message.message, "Bonjour,\nune question sur les crêpes.");
    assert_eq!(message.language, "fr");
    assert!(!message.is_resolved());
    assert_eq!(messages::count(db, Status::Open).await.unwrap(), 2);

    // A message is resolved, by whom and since when, then reopened.
    let resolved = Resolved {
        by: kitchen.alice.clone(),
    };
    api.note_on_message(&kitchen.message, 1, &resolved).await;
    let message = eventually("the message to be resolved", || async {
        let message = messages::get(db, &kitchen.message).await.unwrap()?;
        message.is_resolved().then_some(message)
    })
    .await;
    assert_eq!(message.resolved_by.as_deref(), Some(kitchen.alice.as_str()));
    assert_eq!(messages::count(db, Status::Open).await.unwrap(), 1);
    assert_eq!(messages::count(db, Status::Resolved).await.unwrap(), 1);
    let listed = messages::list(db, Status::Resolved, 0, 10).await.unwrap();
    assert_eq!(listed, [message]);
    assert_eq!(
        messages::list(db, Status::All, 0, 10).await.unwrap().len(),
        2
    );
    let reopened = Reopened {
        by: kitchen.bob.clone(),
    };
    api.note_on_message(&kitchen.message, 2, &reopened).await;
    eventually("the message to be open again", || async {
        let message = messages::get(db, &kitchen.message).await.unwrap()?;
        (!message.is_resolved() && message.resolved_by.is_none()).then_some(())
    })
    .await;
    api.note_on_message(&kitchen.message, 3, &resolved).await;

    // Then as events come: a recipe rewritten, shown without its picture,
    // then deleted, and the picture let go of until nobody uses it.
    let edited = recipe::Edited {
        title: "Galettes".to_owned(),
        description: String::new(),
        ingredients: vec![Ingredient {
            name: "buckwheat".to_owned(),
            quantity: None,
            unit: None,
            note: None,
        }],
        instructions: vec![step("Cook.", None)],
        prep_minutes: 5,
        cook_minutes: 5,
        servings: 2,
    };
    api.change_recipe(&kitchen.crepes, 2, &edited).await;
    api.change_recipe(&kitchen.crepes, 3, &recipe::ImageRemoved)
        .await;
    let released = |use_id: &str| Released {
        use_id: use_id.to_owned(),
    };
    api.picture(PICTURE, 4, &released("use-2")).await;
    let galettes = eventually("the recipe to be rewritten", || async {
        let recipe = recipes::row(db, &kitchen.crepes).await.unwrap()?;
        (recipe.title == "Galettes" && recipe.image_id.is_none()).then_some(recipe)
    })
    .await;
    assert_eq!(galettes.ingredients.0.len(), 1);
    assert_eq!(recipes::count(db, Some("rum")).await.unwrap(), 0);
    assert_eq!(recipes::count(db, Some("buckwheat")).await.unwrap(), 1);
    eventually("the picture to be shown once", || async {
        let image = images::row(db, PICTURE).await.unwrap()?;
        (image.uses == 1).then_some(())
    })
    .await;
    assert_eq!(images::count(db, true).await.unwrap(), 0);

    api.change_recipe(&kitchen.pancakes, 2, &recipe::Deleted)
        .await;
    api.picture(PICTURE, 5, &released("use-1")).await;
    eventually("the picture to be gone with its last use", || async {
        images::row(db, PICTURE)
            .await
            .unwrap()
            .is_none()
            .then_some(())
    })
    .await;
    eventually("the recipe to be gone", || async {
        (recipes::count(db, None).await.unwrap() == 1).then_some(())
    })
    .await;
    // The try outlives the recipe it gave.
    assert_eq!(imports::count(db, Filter::default()).await.unwrap(), 3);
    admin.stop().await;

    // A store that is lost is built again from the api, to the same end.
    let again = Admin::start(api.addr, &dir.path().join("again.db")).await;
    eventually("the store to be built again", || async {
        let db = &again.db;
        let settled = users::count(db).await.unwrap() == 2
            && recipes::count(db, None).await.unwrap() == 1
            && recipes::count(db, Some("buckwheat")).await.unwrap() == 1
            && imports::count(db, failed).await.unwrap() == 2
            && images::count(db, false).await.unwrap() == 0
            && messages::count(db, Status::All).await.unwrap() == 2
            && messages::count(db, Status::Resolved).await.unwrap() == 1;
        settled.then_some(())
    })
    .await;

    again.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn a_picture_a_step_shows_is_known_by_its_recipe() {
    let dir = dir();
    let api = Api::start(dir.path()).await;
    let alice = api.register("alice@example.com").await;
    let toast = api.write_recipe(&alice, "Toast", "bread").await;
    api.write_recipe(&alice, "Soup", "leek").await;
    // Rewritten with a picture on its second step.
    let shown = Instruction {
        image: Some(shown("use-1").image),
        ..step("Toast.", None)
    };
    let edited = recipe::Edited {
        title: "Toast".to_owned(),
        description: String::new(),
        ingredients: Vec::new(),
        instructions: vec![step("Slice.", None), shown],
        prep_minutes: 0,
        cook_minutes: 0,
        servings: 2,
    };
    api.change_recipe(&toast, 1, &edited).await;
    let admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;

    let showing = eventually("admin to follow the recipes", || async {
        let showing = recipes::showing(&admin.db, PICTURE, 10).await.unwrap();
        (!showing.is_empty()).then_some(showing)
    })
    .await;
    let titles: Vec<_> = showing.iter().map(|recipe| recipe.title.as_str()).collect();
    assert_eq!(titles, ["Toast"]);
    let recipe = recipes::row(&admin.db, &toast).await.unwrap().unwrap();
    let steps: Vec<_> = recipe
        .instructions
        .0
        .iter()
        .map(|step| (step.image_id.as_deref(), step.file_id.as_deref()))
        .collect();
    assert_eq!(steps, [(None, None), (Some(PICTURE), Some("file-1"))]);
}

#[tokio::test]
async fn each_screen_is_read_from_what_admin_followed() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let kitchen = Kitchen::fill(&api).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    kitchen.followed(&admin).await;
    let router = admin.router();
    let Kitchen {
        alice,
        bob,
        pancakes,
        crepes,
        message,
    } = &kitchen;
    let screens = [
        "/users".to_owned(),
        format!("/users/{alice}"),
        "/recipes".to_owned(),
        format!("/recipes/{pancakes}"),
        "/imports".to_owned(),
        "/imports/sources".to_owned(),
        "/images".to_owned(),
        format!("/images/{PICTURE}"),
        "/messages".to_owned(),
        format!("/messages/{message}"),
    ];

    // Nobody reads any of them without signing in.
    for screen in &screens {
        let answer = Browser::default().get(&router, screen).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{screen}");
        assert_eq!(answer.location, "/sign-in", "{screen}");
    }

    let mut root = Browser::default();
    let answer = root
        .sign_in(&router, &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    admin.counts(3).await;
    // The session of that sign-in follows on its own, after the user.
    eventually("admin to follow the session of root", || async {
        let sessions = users::sessions(&admin.db, "root").await.unwrap();
        (!sessions.is_empty()).then_some(())
    })
    .await;
    let mut read = async |path: &str| {
        let answer = root.get(&router, path).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}: {}", answer.body);
        answer.body
    };
    let has = |page: &str, what: &str| assert!(page.contains(what), "{what}: {page}");
    let lacks = |page: &str, what: &str| assert!(!page.contains(what), "{what}: {page}");
    for screen in &screens {
        read(screen).await;
    }

    // The key numbers.
    let page = read("/").await;
    for (number, value) in [
        ("users", 3),
        ("administrators", 1),
        ("recipes", 2),
        ("imports", 3),
        ("failed-imports", 2),
        ("sources", 2),
        ("pictures", 1),
        ("shared-pictures", 1),
        ("open-messages", 2),
    ] {
        has(
            &page,
            &format!("data-number=\"{number}\" data-value=\"{value}\""),
        );
    }

    // The users, searched, and one of them.
    let page = read("/users").await;
    has(&page, &format!("data-user=\"{alice}\""));
    has(&page, &format!("href=\"/users/{bob}\""));
    has(&page, "data-total=\"3\"");
    let page = read("/users?q=l%C3%A9ger").await;
    has(&page, "Bob Léger");
    lacks(&page, "alice@example.com");
    has(&page, "data-total=\"1\"");
    has(&read("/users?q=nobody").await, "data-empty");
    // Filtered by where their account stands and by role, searched or not.
    let page = read("/users?role=admin").await;
    has(
        &page,
        "data-user=\"root\" data-role=\"admin\" data-state=\"active\"",
    );
    lacks(&page, "alice@example.com");
    has(&page, "data-total=\"1\"");
    has(&read("/users?role=user").await, "data-total=\"2\"");
    has(&read("/users?state=active").await, "data-total=\"3\"");
    has(&read("/users?state=suspended").await, "data-empty");
    has(&read("/users?state=deleted&role=admin").await, "data-empty");
    let page = read("/users?q=l%C3%A9ger&state=active&role=user").await;
    has(&page, "Bob Léger");
    has(&page, "data-total=\"1\"");
    // A search keeps what the list is filtered by.
    has(&page, "name=\"state\" value=\"active\"");
    has(&page, "name=\"role\" value=\"user\"");
    has(&read("/users?q=l%C3%A9ger&role=admin").await, "data-empty");
    // What names no state is no filter.
    has(
        &read("/users?state=gone&role=king").await,
        "data-total=\"3\"",
    );
    let page = read(&format!("/users/{alice}")).await;
    has(&page, "alice@example.com");
    has(&page, "data-recipes=\"1\"");
    has(&page, &format!("href=\"/recipes/{pancakes}\""));
    let page = read("/users/root").await;
    has(&page, "Administrator");
    has(&page, "data-session=\"active\"");

    // The recipes, searched, and one of them with all it says.
    let page = read("/recipes").await;
    has(&page, &format!("data-recipe=\"{crepes}\""));
    has(&page, "Bob Léger");
    lacks(&page, "Soup");
    let page = read("/recipes?q=MILK").await;
    has(&page, "Pancakes");
    lacks(&page, "Crêpes");
    let page = read(&format!("/recipes/{pancakes}")).await;
    has(&page, "How Pancakes is made.");
    has(&page, "250 g flour");
    has(&page, "data-instructions=\"2\"");
    assert_eq!(page.matches("data-timer=").count(), 1);
    has(&page, "data-timer=\"20\"");
    has(&page, "data-imported-from=\"marmiton.org\"");
    has(&page, &format!("href=\"/images/{PICTURE}\""));
    has(&page, "src=\"https://api.test/v1/images/400/file-1.webp\"");
    has(&page, &format!("href=\"/users/{alice}\""));

    // The imports: all, those that failed, those of a site, the sources.
    let page = read("/imports").await;
    assert_eq!(page.matches("data-import=\"imported\"").count(), 1);
    assert_eq!(page.matches("data-import=\"failed\"").count(), 2);
    has(&page, &format!("href=\"/recipes/{pancakes}\""));
    let page = read("/imports?failed=1").await;
    lacks(&page, "data-import=\"imported\"");
    has(&page, "data-reason=\"page_unreachable\"");
    has(&page, "data-reason=\"no_recipe_on_page\"");
    let page = read("/imports?host=marmiton.org").await;
    has(&page, "data-host=\"marmiton.org\"");
    has(&page, "data-total=\"1\"");
    let page = read("/imports/sources").await;
    has(
        &page,
        "data-source=\"captcha.example.com\" data-imported=\"0\" data-failed=\"2\"",
    );
    has(
        &page,
        "data-source=\"marmiton.org\" data-imported=\"1\" data-failed=\"0\"",
    );
    has(&page, "href=\"/imports?host=marmiton.org\"");

    // The pictures, and who shows one.
    let page = read("/images?shared=1").await;
    has(&page, &format!("data-image=\"{PICTURE}\" data-uses=\"2\""));
    has(&page, "1600 × 1200");
    let page = read(&format!("/images/{PICTURE}")).await;
    has(&page, "data-shown-by=\"2\"");
    has(&page, &format!("href=\"/recipes/{crepes}\""));
    has(&page, &format!("href=\"/users/{bob}\""));

    // The messages, and one as it was written.
    let page = read("/messages").await;
    has(&page, "Carol");
    has(&page, &format!("href=\"/messages/{message}\""));
    has(&page, "Bonjour, une question sur les crêpes.");
    let page = read(&format!("/messages/{message}")).await;
    has(&page, "href=\"mailto:dave@example.com\"");
    has(&page, "data-language=\"fr\"");
    has(&page, "Bonjour,\nune question sur les crêpes.");
    // It is answered by mail, in the language of who wrote.
    has(
        &page,
        "href=\"mailto:dave@example.com?subject=Re%3A%20votre%20message%20%C3%A0%20imkitchen\"",
    );
    has(&page, "data-status=\"open\"");
    has(&page, "data-action=\"resolve\"");
    // The open ones are the inbox; none is resolved yet.
    let page = read("/messages?status=open").await;
    has(&page, "data-total=\"2\"");
    has(&read("/messages?status=all").await, "data-total=\"2\"");
    has(&read("/messages?status=resolved").await, "data-empty");

    // What admin knows nothing of is the address of nothing.
    for path in [
        "/users/nobody",
        "/recipes/nothing",
        "/images/nothing",
        "/messages/nothing",
    ] {
        let answer = root.get(&router, path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(answer.body.contains("This page does not exist"), "{path}");
    }

    admin.stop().await;
    api.shutdown().await;
}

#[tokio::test]
async fn what_an_administrator_does_is_handed_to_the_api() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let kitchen = Kitchen::fill(&api).await;
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    kitchen.followed(&admin).await;
    let carol = api.sign_up("carol@example.com").await;
    let router = admin.router();
    let Kitchen {
        alice,
        pancakes,
        crepes,
        message,
        ..
    } = &kitchen;
    let has = |page: &str, what: &str| assert!(page.contains(what), "{what}: {page}");
    let lacks = |page: &str, what: &str| assert!(!page.contains(what), "{what}: {page}");
    let sign_in = || async {
        let carol = json!({ "email": "carol@example.com", "password": PASSWORD });
        let path = "/v1/auth/sign-in";
        let (status, body) = api.call(reqwest::Method::POST, path, None, carol).await;
        (status, body["error"]["code"].as_str().map(str::to_owned))
    };

    // Nobody does anything without signing in.
    let commands = [
        format!("/users/{carol}/suspend"),
        format!("/users/{carol}/reactivate"),
        format!("/users/{carol}/delete"),
        format!("/recipes/{pancakes}/delete"),
        format!("/images/{PICTURE}/remove"),
        format!("/users/{carol}/sign-out"),
        format!("/users/{carol}/make-administrator"),
        format!("/users/{carol}/remove-administrator"),
        format!("/messages/{message}/resolve"),
        format!("/messages/{message}/reopen"),
    ];
    for command in &commands {
        let answer = Browser::default().post(&router, command, &[]).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{command}");
        assert_eq!(answer.location, "/sign-in", "{command}");
    }
    assert_eq!(recipes::count(&admin.db, None).await.unwrap(), 2);

    let mut root = Browser::default();
    let answer = root
        .sign_in(&router, &api, ROOT_EMAIL, ROOT_PASSWORD, 0)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    eventually("admin to know carol and root", || async {
        let known = users::get(&admin.db, &carol).await.unwrap().is_some()
            && users::get(&admin.db, "root").await.unwrap().is_some();
        known.then_some(())
    })
    .await;

    // Root makes carol an administrator: she reads admin, and makes none
    // herself, offered to or not.
    let user = format!("/users/{carol}");
    let page = root.get(&router, &user).await.body;
    has(&page, "<dd data-role=\"user\">User</dd>");
    has(&page, "data-action=\"make-administrator\"");
    lacks(&page, "data-action=\"remove-administrator\"");
    let answer = root.post(&router, &commands[6], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, format!("{user}?done=administrator"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"administrator\"");
    has(&page, "<dd data-role=\"admin\">Administrator</dd>");
    has(&page, "data-action=\"remove-administrator\"");
    lacks(&page, "data-action=\"make-administrator\"");
    let page = root.get(&router, "/users?role=admin").await.body;
    has(&page, &format!("data-user=\"{carol}\""));
    has(&page, "data-total=\"2\"");
    let mut hers = Browser::default();
    let answer = hers
        .sign_in(&router, &api, "carol@example.com", PASSWORD, 1)
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    let other = format!("/users/{alice}");
    let page = hers.get(&router, &other).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    has(&page.body, "data-action=\"suspend\"");
    has(&page.body, "data-action=\"sign-out\"");
    lacks(&page.body, "data-action=\"make-administrator\"");
    let command = format!("{other}/make-administrator");
    let answer = hers.post(&router, &command, &[]).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.body);
    has(&answer.body, "data-not-done=\"\"");
    has(&answer.body, "You are not allowed to do this.");
    // Nobody is offered any of it on their own account.
    lacks(&hers.get(&router, &user).await.body, "data-action=");

    // Signed out everywhere: no session of hers is left, and her browser
    // signs in again.
    eventually("admin to know carol is signed in", || async {
        let now = timada_core::unix_now() as i64;
        let signed_in = users::is_signed_in(&admin.db, &carol, now).await.unwrap();
        signed_in.then_some(())
    })
    .await;
    let page = root.get(&router, &user).await.body;
    has(&page, "data-session=\"active\"");
    let answer = root.post(&router, &commands[5], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, format!("{user}?done=signed-out"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"signed-out\"");
    has(&page, "data-session=\"ended\"");
    lacks(&page, "data-session=\"active\"");
    let answer = hers.get(&router, "/").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.location, "/sign-in");
    // Root's own are left alone.
    assert_eq!(root.get(&router, "/").await.status, StatusCode::OK);

    // An administrator no more.
    let answer = root.post(&router, &commands[7], &[]).await;
    assert_eq!(answer.location, format!("{user}?done=user"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"user\"");
    has(&page, "<dd data-role=\"user\">User</dd>");
    has(&page, "data-action=\"make-administrator\"");

    // Suspended: the page says so once the api did it, and the api signs
    // carol in no more.
    let page = root.get(&router, &user).await.body;
    has(&page, "data-action=\"suspend\"");
    has(&page, "data-action=\"delete\"");
    lacks(&page, "data-action=\"reactivate\"");
    let answer = root.post(&router, &commands[0], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, format!("{user}?done=suspended"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"suspended\"");
    has(&page, "<dd data-state=\"suspended\">Suspended</dd>");
    has(&page, "data-suspended=\"\"");
    has(&page, "href=\"/users/root\"");
    has(&page, "data-action=\"reactivate\"");
    lacks(&page, "data-action=\"suspend\"");
    assert_eq!(sign_in().await, (403, Some("account_suspended".to_owned())));
    let page = root.get(&router, "/users?state=suspended").await.body;
    has(&page, &format!("data-user=\"{carol}\""));
    has(&page, "data-total=\"1\"");
    let page = root.get(&router, "/users?state=active").await.body;
    lacks(&page, &format!("data-user=\"{carol}\""));

    // Reactivated, she signs in again.
    let answer = root.post(&router, &commands[1], &[]).await;
    assert_eq!(answer.location, format!("{user}?done=reactivated"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"reactivated\"");
    has(&page, "<dd data-state=\"active\">Active</dd>");
    has(&page, "data-action=\"suspend\"");
    assert_eq!(sign_in().await.0, 201);

    // What the api refuses is said in its words, and nothing is done:
    // nobody suspends root, who is offered no button for it.
    let page = root.get(&router, "/users/root").await.body;
    lacks(&page, "data-action=");
    let answer = root.post(&router, "/users/root/suspend", &[]).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.body);
    has(&answer.body, "data-not-done=\"\"");
    has(&answer.body, "You are not allowed to do this.");
    has(&answer.body, "href=\"/users/root\"");
    let answer = root.post(&router, "/users/nobody/delete", &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    has(&answer.body, "data-not-done=\"\"");

    // Deleted, the account says so and takes no more.
    let answer = root.post(&router, &commands[2], &[]).await;
    assert_eq!(answer.location, format!("{user}?done=deleted"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"deleted\"");
    has(&page, "<dd data-state=\"deleted\">Deleted</dd>");
    lacks(&page, "data-action=");
    let page = root.get(&router, "/users?state=deleted").await.body;
    has(&page, &format!("data-user=\"{carol}\""));
    has(&page, "data-total=\"1\"");
    assert_eq!(
        sign_in().await,
        (422, Some("invalid_credentials".to_owned()))
    );

    // The picture is taken off the two recipes that show it, which stay.
    let picture = format!("/images/{PICTURE}");
    has(
        &root.get(&router, &picture).await.body,
        "data-action=\"remove\"",
    );
    eventually("the api to list the recipes with their picture", || async {
        let shown: i64 = imkitchen_api::db::Db::from(api.store.clone())
            .fetch_scalar(
                "SELECT count(*) FROM recipes WHERE image_id = ?1",
                (PICTURE,),
            )
            .await
            .unwrap();
        (shown == 2).then_some(())
    })
    .await;
    let answer = root.post(&router, &commands[4], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, "/images?done=removed");
    has(
        &root.get(&router, &answer.location).await.body,
        "data-done=\"removed\"",
    );
    // Each recipe's page at once; the table a moment later.
    eventually("the recipes to show the picture no more", || async {
        recipes::showing(&admin.db, PICTURE, 10)
            .await
            .unwrap()
            .is_empty()
            .then_some(())
    })
    .await;
    for recipe in [pancakes, crepes] {
        let page = root.get(&router, &format!("/recipes/{recipe}")).await;
        assert_eq!(page.status, StatusCode::OK);
        lacks(&page.body, &picture);
    }

    // The recipe is deleted, once: there is none to delete after that.
    let recipe = format!("/recipes/{pancakes}");
    has(
        &root.get(&router, &recipe).await.body,
        "data-action=\"delete\"",
    );
    let answer = root.post(&router, &commands[3], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(
        answer.location,
        format!("/recipes?done=deleted&gone={pancakes}")
    );
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"deleted\"");
    lacks(&page, &recipe);
    has(&page, &format!("/recipes/{crepes}"));
    let answer = root.get(&router, &recipe).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let answer = root.post(&router, &commands[3], &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    has(&answer.body, "This recipe does not exist.");

    // A message is resolved: it leaves the inbox, says by whom, and is
    // reopened from where it went.
    let written = format!("/messages/{message}");
    has(
        &root.get(&router, "/messages").await.body,
        &format!("data-message=\"{message}\" data-status=\"open\""),
    );
    let answer = root.post(&router, &commands[8], &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, format!("{written}?done=resolved"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"resolved\"");
    has(&page, "data-status=\"resolved\"");
    has(&page, "href=\"/users/root\"");
    has(&page, "data-action=\"reopen\"");
    lacks(&page, "data-action=\"resolve\"");
    let page = root.get(&router, "/messages").await.body;
    lacks(&page, &written);
    has(&page, "data-total=\"1\"");
    let page = root.get(&router, "/messages?status=resolved").await.body;
    has(
        &page,
        &format!("data-message=\"{message}\" data-status=\"resolved\""),
    );
    has(&page, "data-total=\"1\"");
    has(
        &root.get(&router, "/messages?status=all").await.body,
        "data-total=\"2\"",
    );
    has(
        &root.get(&router, "/").await.body,
        "data-number=\"open-messages\" data-value=\"1\"",
    );
    let answer = root.post(&router, &commands[9], &[]).await;
    assert_eq!(answer.location, format!("{written}?done=reopened"));
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"reopened\"");
    has(&page, "data-status=\"open\"");
    has(&page, "data-action=\"resolve\"");
    has(&root.get(&router, "/messages").await.body, &written);
    let answer = root.post(&router, "/messages/nothing/resolve", &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    has(&answer.body, "This message does not exist.");

    // A session the api ended does nothing more, and signs in again.
    let (_, session) = api
        .call(
            reqwest::Method::POST,
            "/v1/auth/sign-in",
            None,
            json!({ "email": ROOT_EMAIL, "password": ROOT_PASSWORD }),
        )
        .await;
    let (status, _) = api
        .call(
            reqwest::Method::POST,
            "/v1/account/sign-out-everywhere",
            session["token"].as_str(),
            Value::Null,
        )
        .await;
    assert_eq!(status, 204);
    let command = format!("/recipes/{crepes}/delete");
    let answer = root.post(&router, &command, &[]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.location, "/sign-in");
    assert!(recipes::row(&admin.db, crepes).await.unwrap().is_some());

    admin.stop().await;
    api.shutdown().await;
}

/// The names `page` lists, as they are compared, in the order it lists
/// them.
fn ingredients(page: &str) -> Vec<String> {
    let marker = "data-ingredient=\"";
    page.match_indices(marker)
        .map(|(at, _)| {
            let from = at + marker.len();
            page[from..from + page[from..].find('"').unwrap()].to_owned()
        })
        .collect()
}

/// What `page` shows of the name `key`.
fn ingredient<'a>(page: &'a str, key: &str) -> &'a str {
    let at = page
        .find(&format!("data-ingredient=\"{key}\""))
        .unwrap_or_else(|| panic!("no name {key} in {page}"));
    &page[at..at + page[at..].find("</tr>").unwrap()]
}

#[tokio::test]
async fn an_administrator_says_which_ingredients_are_the_same() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let alice = api.register("alice@example.com").await;
    let mut recipes = Vec::new();
    for (title, ingredient) in [
        ("Salad", "Tomates bien mûres"),
        ("Sauce", "tomate"),
        ("Soup", "Tomates"),
        ("Ratatouille", "courgette"),
        ("Loaf", "zucchini"),
    ] {
        recipes.push(api.write_recipe(&alice, title, ingredient).await);
    }
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let has = |page: &str, what: &str| assert!(page.contains(what), "{what}: {page}");
    let lacks = |page: &str, what: &str| assert!(!page.contains(what), "{what}: {page}");
    eventually("admin to follow what the recipes take", || async {
        let named = imkitchen_admin::ingredients::named(&admin.db).await.ok()?;
        let flour = named.iter().find(|named| named.key == "flour")?;
        (flour.recipes == 5).then_some(())
    })
    .await;
    let same = || async {
        imkitchen_api::ingredients::same(&api.executor)
            .await
            .unwrap()
    };

    // Nobody reads the names nor says anything of them without signing in.
    let (status, _) = get(&router, "/ingredients").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let picked = [("name", "tomate bien mure"), ("name", "tomate")];
    for command in ["same", "apart", "seen"] {
        let path = format!("/ingredients/{command}");
        let answer = Browser::default().post(&router, &path, &picked).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(answer.location, "/sign-in");
    }
    assert!(same().await.is_empty());

    let mut root = Browser::default();
    let credentials = [("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)];
    let answer = root.post(&router, "/sign-in", &credentials).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // Every name the recipes take, whatever its case and its plural, the
    // most taken first, as most recipes spell it: names and counts, no
    // user and no recipe.
    let page = root.get(&router, "/ingredients").await.body;
    has(&page, "href=\"/ingredients\"");
    assert_eq!(
        ingredients(&page),
        [
            "flour",
            "tomate",
            "courgette",
            "tomate bien mure",
            "zucchini"
        ]
    );
    has(ingredient(&page, "flour"), "data-recipes=\"5\"");
    let row = ingredient(&page, "tomate");
    has(row, "data-recipes=\"2\"");
    has(row, "data-looked-at=\"false\"");
    has(ingredient(&page, "tomate bien mure"), "Tomates bien mûres");
    for hidden in recipes.iter().map(String::as_str).chain([
        alice.as_str(),
        "alice@example.com",
        "Salad",
        "Ratatouille",
    ]) {
        lacks(&page, hidden);
    }
    has(&page, "data-total=\"5\"");

    // Two names picked are the same thing as the most taken of them, for
    // everybody: the api holds it, and the page says it at once.
    let stood = [("q", ""), ("page", "1")];
    let fields = [&picked[..], &stood[..]].concat();
    let answer = root.post(&router, "/ingredients/same", &fields).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, "/ingredients?page=1&done=same");
    assert_eq!(same().await.head("tomate bien mure"), "tomate");
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"same\"");
    let row = ingredient(&page, "tomate bien mure");
    has(row, "data-same-as=\"tomate\"");
    has(row, "Same as tomate");
    has(row, "data-apart=\"tomate bien mure\"");
    let row = ingredient(&page, "tomate");
    has(row, "Also tomate bien mure");
    lacks(row, "data-apart");
    // Those nobody looked at come first.
    assert_eq!(
        ingredients(&page),
        [
            "flour",
            "courgette",
            "zucchini",
            "tomate",
            "tomate bien mure"
        ]
    );

    // The one chosen is the one the others are the same as, whatever is
    // taken most; a name looked at leaves the new ones.
    let fields = [
        ("name", "courgette"),
        ("name", "zucchini"),
        ("same_as", "zucchini"),
    ];
    let answer = root.post(&router, "/ingredients/same", &fields).await;
    assert_eq!(answer.location, "/ingredients?done=same");
    assert_eq!(same().await.head("courgette"), "zucchini");
    let answer = root
        .post(&router, "/ingredients/seen", &[("name", "flour")])
        .await;
    assert_eq!(answer.location, "/ingredients?done=seen");
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"seen\"");
    has(ingredient(&page, "flour"), "data-looked-at=\"true\"");
    lacks(&page, "data-new");
    assert_eq!(ingredients(&page)[0], "flour");

    // Searched, whatever the accents.
    let page = root.get(&router, "/ingredients?q=m%C3%BBre").await.body;
    assert_eq!(ingredients(&page), ["tomate bien mure"]);
    has(&page, "data-total=\"1\"");

    // admin follows what was said into its own row, for when the api's
    // events are away.
    eventually("admin to follow what was said of the names", || async {
        let said = imkitchen_admin::ingredients::row(&admin.db).await.ok()?;
        (said.same.head("courgette") == "zucchini" && said.seen.contains("flour")).then_some(())
    })
    .await;

    // Taken out of its group, a name is itself again.
    let fields = [("name", "tomate bien mure"), ("q", "tomate"), ("page", "1")];
    let answer = root.post(&router, "/ingredients/apart", &fields).await;
    assert_eq!(answer.location, "/ingredients?q=tomate&page=1&done=apart");
    assert_eq!(same().await.head("tomate bien mure"), "tomate bien mure");
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"apart\"");
    lacks(&page, "data-same-as");
    lacks(&page, "data-group");

    // One name alone is the same as nothing: nothing is said.
    let answer = root
        .post(&router, "/ingredients/same", &[("name", "flour")])
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    has(&answer.body, "data-not-done");
    let answer = root.post(&router, "/ingredients/seen", &[]).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(same().await.iter().count(), 1);

    admin.stop().await;
    api.shutdown().await;
}

/// The names `page` proposes as the same, each with the one it is
/// proposed as, in the order it proposes them.
fn proposals(page: &str) -> Vec<(String, String)> {
    let read = |from: usize| page[from..from + page[from..].find('"').unwrap()].to_owned();
    let (name, same_as) = ("data-proposal=\"", "data-proposed-as=\"");
    page.match_indices(name)
        .map(|(at, _)| {
            let as_at = at + page[at..].find(same_as).unwrap();
            (read(at + name.len()), read(as_at + same_as.len()))
        })
        .collect()
}

#[tokio::test]
async fn an_administrator_is_proposed_the_ingredients_that_look_the_same() {
    let dir = dir();
    let mut api = Api::start(dir.path()).await;
    let alice = api.register("alice@example.com").await;
    for (title, ingredient) in [
        ("Salad", "Tomates bien mûres"),
        ("Sauce", "tomate"),
        ("Soup", "Tomates"),
        ("Curry", "lait de coco"),
        ("Flan", "lait"),
        ("Cake", "Lait"),
    ] {
        api.write_recipe(&alice, title, ingredient).await;
    }
    let mut admin = Admin::start(api.addr, &dir.path().join("admin.db")).await;
    admin.api = api.serve_http().await;
    let router = admin.router();
    let has = |page: &str, what: &str| assert!(page.contains(what), "{what}: {page}");
    let lacks = |page: &str, what: &str| assert!(!page.contains(what), "{what}: {page}");
    eventually("admin to follow what the recipes take", || async {
        let named = imkitchen_admin::ingredients::named(&admin.db).await.ok()?;
        let flour = named.iter().find(|named| named.key == "flour")?;
        (flour.recipes == 6).then_some(())
    })
    .await;
    let same = || async {
        imkitchen_api::ingredients::same(&api.executor)
            .await
            .unwrap()
    };
    let pair = |name: &str, same_as: &str| (name.to_owned(), same_as.to_owned());

    // Nobody refuses anything without signing in.
    let milk = [("name", "lait de coco"), ("same_as", "lait"), ("page", "1")];
    let answer = Browser::default()
        .post(&router, "/ingredients/refuse", &milk)
        .await;
    assert_eq!(answer.location, "/sign-in");

    let mut root = Browser::default();
    let credentials = [("email", ROOT_EMAIL), ("password", ROOT_PASSWORD)];
    let answer = root.post(&router, "/sign-in", &credentials).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);

    // A name whose words hold those of another, more taken, one is
    // proposed as it, before the list. Nothing is merged for that.
    let page = root.get(&router, "/ingredients").await.body;
    has(&page, "data-proposals=\"2\"");
    assert_eq!(
        proposals(&page),
        [
            pair("lait de coco", "lait"),
            pair("tomate bien mure", "tomate")
        ]
    );
    assert!(page.find("data-proposal=").unwrap() < page.find("data-ingredient=").unwrap());
    has(&page, "<strong>Tomates bien mûres</strong> (1)");
    assert!(same().await.is_empty());
    // A search is not what they are proposed over.
    let page = root.get(&router, "/ingredients?q=lait").await.body;
    lacks(&page, "data-proposals");

    // Confirmed in one click: they are one item on every list, as when
    // they are picked from the list.
    let tomato = [
        ("name", "tomate bien mure"),
        ("same_as", "tomate"),
        ("page", "1"),
    ];
    let answer = root.post(&router, "/ingredients/same", &tomato).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, "/ingredients?page=1&done=same");
    assert_eq!(same().await.head("tomate bien mure"), "tomate");
    let page = root.get(&router, &answer.location).await.body;
    assert_eq!(proposals(&page), [pair("lait de coco", "lait")]);
    has(
        ingredient(&page, "tomate bien mure"),
        "data-same-as=\"tomate\"",
    );

    // Refused in one click: nothing is merged, and it is not proposed
    // again, at once nor once admin followed what was said.
    let answer = root.post(&router, "/ingredients/refuse", &milk).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
    assert_eq!(answer.location, "/ingredients?page=1&done=refused");
    let page = root.get(&router, &answer.location).await.body;
    has(&page, "data-done=\"refused\"");
    lacks(&page, "data-proposals");
    let row = ingredient(&page, "lait de coco");
    has(row, "data-looked-at=\"true\"");
    lacks(row, "data-same-as");
    assert_eq!(same().await.iter().count(), 1);
    eventually("admin to follow what was refused", || async {
        let said = imkitchen_admin::ingredients::row(&admin.db).await.ok()?;
        said.refused
            .contains(&pair("lait de coco", "lait"))
            .then_some(())
    })
    .await;
    lacks(
        &root.get(&router, "/ingredients").await.body,
        "data-proposals",
    );

    // A name taken out of its group is not proposed back into it.
    let apart = [("name", "tomate bien mure")];
    let answer = root.post(&router, "/ingredients/apart", &apart).await;
    assert_eq!(answer.location, "/ingredients?done=apart");
    assert!(same().await.is_empty());
    lacks(
        &root.get(&router, &answer.location).await.body,
        "data-proposals",
    );

    admin.stop().await;
    api.shutdown().await;
}
