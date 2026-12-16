# imkitchen app

The imkitchen application in a browser, on a desktop as on a phone, built
with [topcoat](https://github.com/tokio-rs/topcoat).

app owns no aggregate and no command. Its pages are read from read models of
its own, never from the api: it derives them from the api's events, which it
follows as an evento sidecar into a store of its own.

It owns no account either, and writes nothing itself: a user registers and
signs in at the api, through app, and what they do is a command app sends to
the api over HTTP.

## Running it

```sh
make dev        # the api, at http://localhost:3000, its events on 4000
make app.dev    # app, at http://localhost:3030, in another terminal
```

`make app.dev` creates app's store (`data/app.db`), then builds, serves,
rebuilds on a change and reloads the page (`topcoat dev`). The two share a
token of the Makefile's, for local use only. app starts whether the api runs
or not, and catches up with its events once the api answers:
`GET /_app/health` says how it stands with them (`"api": "connected"`).
Nobody signs in while the api is away; who is signed in goes on reading.

<http://localhost:3030> sends a browser that is not signed in to
`/auth/sign-in`, where an address and its password sign in. Root
(`auth.root` of the api) is there from the start; anyone else registers at
`/auth/register` and types the code the api mails (`[mail]` of the api:
locally the maildev of `compose.yml`).

With `make up` (Traefik, after `make cert` once) app is at
<https://imkitchen.localhost>, the main domain, which it shares with www
(`make www.dev`): a visitor is shown www there, and app once signed in
(<https://imkitchen.localhost/auth/sign-in>). The api is under its `/api`,
and www whoever asks at <https://about.imkitchen.localhost>. The Makefile
gives app and www these addresses to link to each other at.

`make app.run` runs it once, without the reload. The stylesheet is an asset
bundled next to the binary (`topcoat asset bundle -p imkitchen-app`): a plain
`cargo run -p imkitchen-app` refuses to start without the bundle.

The `topcoat` command comes from `topcoat-cli`, installed by the Nix shell at
the version of the workspace's `topcoat`.

## Configuration

`config/default.toml` documents every key. A file given with `--config` (or
`IMKITCHEN_APP_CONFIG`) overrides the defaults, and
`IMKITCHEN_APP__<SECTION>__<KEY>` environment variables override both.
`app/config/dev.local.toml`, ignored by git, is picked up by the Makefile.

What a deployment sets:

- `server.url`: the address users reach app at, the main domain of
  imkitchen. Over `https` the cookies of a session are `Secure`.
- `www.url`: the address that always serves www (`about.`), where the pages
  link to the public ones.
- `api.url`: where the api answers HTTP.
- `api.public_url`: where the browsers reach the api, which the pictures of
  the recipes are shown from: `/api` of the main domain.
- `session.key`: what the cookie of a session is encrypted under, the same
  for every replica. Without one a key is drawn at each start, and whoever
  was signed in signs in again.
- `api.events`: the `[sidecars]` listener of the api (evento's remote
  protocol over TCP, not HTTP). One node, or a name in front of several.
- `api.token`: `sidecars.tokens.app` of the api.
- `api.tls_ca`: the certificate the listener's is checked against, when the
  api gives its listener one. Without it the token travels in clear text.
- `database.path`: the store. Each replica of app has its own, and a store
  that is lost is built again from the api's events.

`imkitchen-app migrate` creates the store and applies its pending
migrations; `serve` refuses a store that is not there or not migrated.

## Deploying it

`app/Dockerfile` builds the image (`timayz/imkitchen:app-<version>`): the
binary and, next to it, its assets. `app/helm` is its chart, whose README
says what it runs and what to set: a StatefulSet, each pod keeping its
store on a volume of its own.

```sh
docker build -f app/builder.Dockerfile -t timayz/imkitchen:app-builder .   # once
docker build -f app/Dockerfile -t timayz/imkitchen:app-local .
```

The builder image holds the two tools the build needs besides cargo:
`topcoat-cli`, at the version of `topcoat` in `Cargo.lock`, and the Tailwind
CLI, pinned with its checksum (`TAILWIND_VERSION` in
`app/builder.Dockerfile`, the release topcoat pins): the one to move by hand
when topcoat moves its own.

## Where things are

| Path | Contents |
| --- | --- |
| `src/app.rs` | The router, the language of a page and the document every page is in. |
| `src/app/_signed_in.rs`, `src/app/_signed_in/` | What a signed-in user reads: who is let through, the layout and its navigation, each screen at the address of its module, `/` leading to the kitchen. |
| `src/app/_signed_in/recipes.rs`, `src/app/_signed_in/recipes/` | The recipes: the list, a recipe, the form one is written and rewritten with, the import, and the cooking screen with its script (`cook.js`). |
| `src/app/_signed_in/dishes.rs`, `src/app/_signed_in/dishes/` | The dishes: the list, a dish, and the form one is composed and recomposed with. |
| `src/app/_signed_in/kitchen.rs`, `src/app/_signed_in/kitchen/` | The kitchen, the screen that holds the list: its meals, generating it, and where a meal is picked by hand. |
| `src/app/_signed_in/groceries.rs`, `src/app/_signed_in/groceries.js` | The groceries: what the list takes, and the items checked in the shop, with the script that checks them without reloading. |
| `src/app/_signed_in/groceries/aisles.rs`, `src/app/_signed_in/groceries/_place.rs` | The aisles a user sorts their groceries into, and the page an item is put in one from. |
| `src/app/_signed_in/settings.rs` | The settings: how the list is generated, the language, the tutorial, and the account. |
| `src/app/_signed_in/tutorial.rs` | The tutorial: its steps on its page, the one the reader is at above the other pages, and skipping it. |
| `src/app/auth.rs`, `src/app/auth/` | What a visitor is shown, under `/auth`: signing in, registering, a forgotten password, and signing out. |
| `src/app/_app.rs`, `src/app/_app/` | What is not a page, under `/_app`: the health, and what a browser installs app and reads it without network with (`_installed.rs`: the web manifest, the service worker `worker.js`, the page it shows without a copy, and `keep.js`, which registers it). |
| `src/assets.rs` | The assets (the stylesheet, the scripts of the cooking screen, of the groceries and of what registers the service worker), served under `/_app/assets`. |
| `src/app/l10n/` | The sentences of the pages, one Fluent file per language. |
| `src/api.rs` | The api over HTTP: registering, signing in and out, a forgotten password, and the commands. |
| `src/session.rs` | What a browser keeps of its session: the two cookies, and the one of a command just handed. |
| `src/events.rs` | The connection to the api's events. |
| `src/recipes.rs`, `src/dishes.rs`, `src/list.rs`, `src/groceries.rs`, `src/aisles.rs`, `src/names.rs`, `src/settings.rs`, `src/tutorial.rs`, `src/sessions.rs` | The read models: the subscription of each and what the pages read from it. |
| `src/subscriptions.rs` | Every subscription app runs. |
| `src/db.rs` | The store and the migrations of its tables. |
| `Dockerfile`, `builder.Dockerfile`, `helm/` | The image and the chart app is deployed with. |
| `styles.css`, `build.rs` | The Tailwind stylesheet, compiled at build time. |

## One address with www

The main domain of imkitchen is www for a visitor and app for a signed-in
user. The gateway in front of the two chooses (Traefik locally,
`.docker/traefik/dynamic.yaml`; Envoy Gateway deployed, the `HTTPRoute` of
each chart), on what the browser sends:

| Request to the main domain | Goes to |
| --- | --- |
| `/api/…` | the api, as its `/…` |
| `/auth/…`, `/_app/…` | app, whoever asks |
| anything else, with the `signed_in` cookie among those sent | app |
| anything else | www |

`about.` of the main domain is www whoever asks: it is where app links to
the public pages (`www.url`), the help, the terms and the privacy page under
the forms of `/auth`, and the help and "About imkitchen" beside the
navigation.

The gateway only sees that the marker is there, not that the session is one:
app tells, and takes the marker back when it is not (see below), which
brings www back.

What app serves a browser without the marker is under the two prefixes:
the pages of a visitor under `/auth`, and under `/_app` what is not a page.
That is its health (`/_app/health`; `/health` of the main domain is www's),
what a browser installs it with (see "Installed, and read without network")
and its assets: topcoat serves those of any application under
`/_topcoat/assets`, where a visitor reading `/auth/sign-in` would ask www
for app's stylesheet, so app serves its own under `/_app/assets`
(`src/assets.rs`). A page or a route added for visitors goes under one of
the two, or the gateway hands it to www.

## Screens and layout

Each screen of the application has a module under `src/app/_signed_in/`
and is at its address: `/kitchen`, `/dishes`, `/groceries`, `/settings`.
The recipes have no screen of their own: they are listed on the screen of
the dishes, which is the current one on their pages (`/recipes/…`) too. The kitchen holds the list: it is the screen opened most, so
it comes first, and it is where `/`, signing in and the name of app lead.

One layout (`signed_in` in `src/app/_signed_in.rs`) serves the desktop and
the phone. The navigation between the screens is a bar that stays at the
bottom of a phone, and from Tailwind's `md` up a column that stays beside
the page. It is the same links either way, and the screen being read says
so (`aria-current`). Signing out is beside it. While the reader goes
through the tutorial, the step they are at is above every page but the
tutorial's own (see [Tutorial](#tutorial)).

A screen added under `src/app/_signed_in/` is also added to `screens` in
`src/app/_signed_in.rs`, which is what the navigation lists.

Classes are Tailwind's, found in the `.rs` files when the crate is built,
and the theme is the design tokens: a colour, a font, a size of text, a
distance or a corner is one of `design/tokens.toml`, and the parts a page is
built from (`btn`, `input`, `notice`, `card`…) are those app shares with www
and admin, in `design/web/components.css`. `make test.design` refuses a
class that is of neither (see [`design/README.md`](../design/README.md)).

## Languages

A page is read in the language its reader set (`/settings`), on every
device they sign in on. For who set none, and for a visitor, it is the
language the browser prefers (`Accept-Language`) among those app speaks,
English otherwise. The address of a page is the same in each. A page
names a sentence by its key, `t!(list_title)`. A language is spoken once it
has a file in `src/app/l10n/`. `make l10n` tells a key a language lacks, a
sentence no page uses and an argument a page does not give.

No search engine is to list a page (`noindex, nofollow`).

## Signing in

Signing in is the api's (`api/README.md`): app hands it what the forms of
`/auth/sign-in` and `/auth/register` post and keeps the token it answers.
Signing in takes an address and its password, and no mail, but for an
administrator, whom the api mails a code as well. Registering takes an
address and a password, then the code the api mails to the address.

Who forgot their password sets a new one at `/auth/password-reset`, linked
from the form that signs in, the way an account is created: the address and
the new password, then the code mailed to the address, which changes the
password, signs them in and ends their sessions everywhere else
(`POST /v1/auth/password-reset`). An address nobody registered is answered
the same, so the page tells nothing of who has an account.

The page that asks a code asks nothing else. What was typed before it
stays with the browser for the fifteen minutes that follow, in a private
cookie sent back to `/auth` only (`pending`, `src/session.rs`), and goes to
the api again with the code: the password is in no page. From there a
visitor has another code mailed, or starts the form over to correct the
address.

A signed-in browser keeps two cookies, for as long as the api says the
session lasts, closed or not:

- `session`: the token, encrypted under `session.key`. No script reads it.
- `signed_in`: the marker. It says a session is there and nothing else, and
  opens nothing by itself. It is what the gateway in front of imkitchen
  routes the main domain on: to app when the browser sends it, to www when
  it does not.

The two are written together and taken back together. Every page a user
reads is declared under `src/app/_signed_in/`, which lets the session the
browser keeps through (`signed_in_only`). Whose it is, app reads from its
own store: it follows the sessions of the api and the users they sign in
like the rest (`src/sessions.rs`), and asks the api nothing. A session is
kept under the id of its stream, a hash of its token: the token is in the
cookie and nowhere in the store. On the pages that follow a command, the
session and its user are read with the events the api wrote after their
rows, like what the page shows. A session that ended elsewhere reads until
app followed its end, a second or two, and does nothing meanwhile: the api
is handed the token with every command.

- A browser that keeps nothing is sent to `/auth/sign-in`. Behind the
  gateway this does not happen: without the marker the main domain is www.
- A session the api no longer knows (signed out elsewhere, expired,
  suspended), or a marker without a session, has both cookies taken back
  and the browser sent to `/`: the main domain, which is then www.
- While the api does not answer, app goes by what it followed of the
  session: the pages are read all the same, by an app that just started
  too. A session app has not followed yet (it signed in a moment ago) is
  read from the api's events; while they are away it is a `503`, and the
  cookies stay.
- The api extends a session it sees used, and notes the day: it sees the
  commands, not the pages read. app tells it once a day that a session is
  in use (`GET /v1/account`, on its own time: no page waits for it), so a
  user who only reads stays signed in.

`POST /auth/sign-out` ends the session at the api, takes back both cookies
and sends the browser to `/` the same way.

Everything a visitor who is not signed in is shown is under `/auth`: the
one prefix the gateway routes to app whether the marker is there or not.

## Commands

app writes nothing: what a user does is a command of the api's, sent with
the token of their session (`Api::command` in `src/api.rs`): the method, the
address under `/v1` and the JSON the command takes.

```rust
let asking = Asking { language: &language(cx), token: Some(&token) };
api(cx).command(asking, Method::PUT, &["recipes", id], Some(&recipe)).await
```

What the api refuses comes back as it worded it (`Refusal`), in the language
the page is read in (app asks for it with `Accept-Language`): `message` for
the whole, and under `validation_failed` one message per field
(`refusal.field("title")`), for the form to show beside the field. A `401`
(`refusal.signed_out()`) is a session that ended. An api that did not answer
is not a refusal (`CommandError::Unreachable`): whether it did what was
asked is not known.

A page that posts a command (`src/app/_signed_in.rs`) sends it with the
token of who reads it (`asking`), says what failed above its form
(`Failure`, `failed`) and, once the api did it, sends the browser on at
once.

What a page shows is in the store of app, a second or two behind the api.
The page a command sends the browser to cannot wait for that: a browser
that posts anything keeps a third cookie, `changed`, for ten seconds, and
the pages it reads meanwhile load the recipe, the dish, the list, the
groceries, the settings and the tutorial they show from their row and the
events the api wrote after it (`fresh`). Any other page is read from the
rows alone and asks the api nothing, so it is read while the api is away:
`/settings` with the devices of the account among them.

The settings (for the language) and the tutorial (for the step above the
page) are read once per request and together, before the page
(`signed_in_only`): a page takes them from there (`settings::standing`,
`tutorial::progress`).

## Recipes

| Address | What it is |
| --- | --- |
| `/dishes?show=recipes` | The recipes of who reads it, on the screen of the dishes: the most recent first, 24 at a time; `q` searches their titles and their ingredients, whatever the case and the accents. `/recipes`, where they had a screen of their own, leads there. |
| `/recipes/new` | The form a recipe is written with. |
| `/recipes/import` | Where the address of a page is pasted: the api fetches it and makes a recipe of it. A page the api cannot fetch (`page_unreachable`: a site that only answers the browsers of people) is then asked of the person, as its source pasted or the page saved as a file (4 MiB at most), and sent next to its address: the api reads the recipe on it. |
| `/recipes/{id}` | A recipe, the dishes it is part of, and the buttons that make a dish of it (`POST /recipes/{id}/dish`), add it to one (`POST /recipes/{id}/dishes`) and delete it. |
| `/recipes/{id}/edit` | The same form, to rewrite it. |

A recipe is its owner's alone: someone else's is one that does not exist,
read or written. One that was imported says nothing of where it came from,
and is read, rewritten and deleted as one that was written.

The form works without a script. An ingredient and a step are a row each,
an ingredient with a note beside its name when there is something to say
of it ("finely chopped"), shown under the name where the recipe is read and
cooked. The rows left blank are left out, and "More rows" posts the form to
get it back longer. It posts as `multipart/form-data`, the picture with it: the
recipe is written first (`POST /v1/recipes`, `PUT /v1/recipes/{id}`), then
its picture (`PUT /v1/recipes/{id}/image`). A picture the api refuses leaves
the recipe written without it, and the form says both. app checks nothing of
what is typed: what the api refuses is said under the field, or under the
row.

A step may show a picture, chosen in its row and shown with the step where
the recipe is read and cooked. The row of a step that has one says which it
is (`image_id`), so the step keeps it when the recipe is rewritten, wherever
its row then stands, unless the row asks for it to be taken off. A picture
chosen for a step is sent after the recipe is written, to the place the step
then has (`PUT /v1/recipes/{id}/instructions/{index}/image`). The form
takes 40 MiB in all.

A picture is shown from the api, where the browsers reach it
(`api.public_url`): app keeps the name of its files and stores none.

## What a step takes

A recipe says what it takes and how it is made, not which ingredient goes
into which step. The page of a recipe and its cooking screen show, next to
each step, how much it takes of the ingredients it names (`used` in
`src/app/_signed_in/recipes.rs`): `imkitchen_aggregates::recipe::uses` works
it out from the names, case, accents and plurals aside, and the api tells
the mobile app the same with each step. A step that names nothing is shown
alone.

## Cooking

`/recipes/{id}/cook` is the recipe being cooked: one step at a time, in a
text read from across the counter, with how much it takes of what it names
under it and every ingredient at hand (beside the steps on a desktop, folded
above them on a phone). Nothing else is on the page: `signed_in` leaves the
navigation and the tutorial out of it. It is opened from a recipe, from a meal of the list
(`?servings=` says how many the list cooks it for: the recipe is made whole
times, as many as feeds them, one for 2 twice for 3, and the quantities
follow) and from a dish: `/dishes/{id}/cook` asks which of its recipes to
cook, unless it has only one.

It is one of the two pages of app with a script of its own (`cook.js`, an
asset like the stylesheet; the other is the groceries'). Without it the page is the whole recipe, every step in order.
With it:

- One step is shown at a time, with "Previous" and "Next" (the arrow keys
  too), and "Finish" on the last.
- The screen stays awake while the page is shown, where the browser has the
  Screen Wake Lock (a secure context: `https`, or `localhost`). Where it
  does not, or refuses, the page says the screen may go dark.
- A step that says how long to wait has a timer, started by who cooks. It
  counts down above the steps, whatever step is read; when it is over the
  page says so, with a sound and a notification when the browser grants
  them (the notification is asked for when a first timer is started). A
  browser rings nothing once the tab is closed: reopened, the page says the
  timer is over.
- The step being read and the timers started are kept in the browser
  (`localStorage`, `imkitchen:cook:{recipe id}`): they survive reloading the
  page and closing the tab. Nothing of them goes to the api, nor is found on
  another device. "Finish" and "Stop cooking" forget them.

Every sentence the script shows is in the page, in the language it is read
in: the script words nothing.

## Installed, and read without network

app is installed from the browser, on a phone as on a desktop: every page
names a web manifest (`/_app/manifest.webmanifest`) with the icons of the
design (`imkitchen_design::web::INSTALLED`, drawn by `make icons`). Once
installed it opens on the kitchen, in a window of its own.

A recipe is cooked in a kitchen and the groceries are read in a shop, where
the network comes and goes. The pages of a signed-in user register a
service worker (`/_app/worker.js`, over the whole main domain; `keep.js`
registers it), which keeps:

| What | How |
| --- | --- |
| The assets (stylesheet, scripts, fonts, icons) | Kept when the worker is installed, and never asked for again: their names change with what they hold. |
| The pages | app is asked first, and what it answers is kept. When it does not answer (no network, or the gateway says app is away), the copy is shown. |
| The pictures of the recipes | Kept as they are shown, and not asked for again. Only where the api is served from the main domain (`api.public_url` under it, as deployed and as `make` serves it): a picture of another origin is not kept. |

So what was read once is read again without network: the recipes, a recipe,
the groceries, the list. A page that was never read is answered by one that
says so (`/_app/offline`), which leads to the same address again. A link
marked `data-offline` is read ahead with its page: the page a recipe is
cooked on, so a recipe opened once is cooked with the network off, its step
and its timers being the browser's already. The groceries are kept again a
moment after an item is checked.

Nothing is written without network: a form, or an item of the groceries,
says it was not possible, as when the api does not answer.

What is kept is one user's. Every page of a signed-in user says whose it is
(the header `imkitchen-reader`, their id), and the worker drops everything
it keeps, then leaves the browser:

- when it sees `POST /auth/sign-out`,
- when a page comes back that is nobody's: www's, or one of a visitor
  (the session ended, here or from another device).

When a page is someone else's, what was kept of the one before is dropped
first. So another user signing in on the same browser reads nothing of the
previous one. The worker answers nothing for a visitor: it is registered by
the pages of a signed-in user alone, and gone once they are not.

The worker is plain JavaScript served by a route, not an asset: the route
writes above it what it is told of app (`const APP = …`: the assets to
keep, the page shown without a copy, where the pictures come from), so it
changes, and is installed again, whenever an asset does, and with each
release.

## Groceries

`/groceries` is what the list takes, to be read in the shop: the ingredients
of every meal, its recipes made as many whole times as feeds those it is
cooked for, the same thing added up
whatever the case, the accents and the plural of its name and across the
units of one kind, by name. Nothing of it is kept: it is worked out at every
read from the list, the dishes and the recipes as app knows them
(`src/groceries.rs`), the way the api works its own out
(`imkitchen_aggregates::groceries::items`, which both call). So the
groceries are the list's as it stands, the names an administrator said are
the same thing merged as the api merges them (`src/names.rs`, one row app
follows from `imkitchen/IngredientNames`), and an item has the same id for
app and for the api.

An item is checked once it is in the basket: a command of the api's
(`PUT` and `DELETE /v1/groceries/items/{id}/check`), which app follows into
`grocery_marks`, so it is checked when the page is read again, here or on
another device. What is said of an item holds for as long as the list calls
for as much of it. An amount set elsewhere (the api's `quantity`) is shown
in place of what the list calls for; app sets none.

Each item is a form that posts to `/groceries/{id}/check` or `/uncheck`,
which sends the browser back to the groceries. With the script
(`groceries.js`) the item is checked at once and its form sent behind the
page, which is not read again: what was not done is shown as it was, and
the page says so. An item the list no longer calls for, checked from a page
read before, sends the browser to the groceries as they now stand
(`?done=changed`). A page left open does not follow what another device
says: it is read again for that.

### Aisles

A user sorts their groceries into aisles of their own, those of the store
they shop at (`/groceries/aisles`): they make them, rename them, remove them
and move each one place earlier or later, every one a form that posts a
command of the api's (`/v1/groceries/aisles`) and sends the browser back to
the aisles. app follows them into `aisles` (`src/aisles.rs`), one row per
user: the aisles in order, and the aisle of what was put in one.

Who has aisles reads the groceries aisle by aisle, in their order, each
under its name, and last what is in no aisle; an aisle the list takes
nothing of is not shown, and inside one the items come by name, checked or
not. Each item then leads to `/groceries/{id}/aisle`, where every aisle is a
button: the item is put in one once, for every list that calls for it,
whatever it is counted in. With no aisle at all the groceries are the one
list they were. None of it needs a script, and the script of the groceries
checks an item wherever it is shown.

## Dishes

A dish is what the api calls a plat: a name, and recipes of the user in the
order they are served.

| Address | What it is |
| --- | --- |
| `/dishes` | The dishes of who reads it, the most recent first, 24 at a time; `q` searches their names, whatever the case and the accents. Under the first page, the recipes that are in no dish (12 at most, searched by `q` too), each with the button that makes a dish of it. A switch leads to every recipe (`show=recipes`), and the page holds everything that is added: a dish, a recipe, an import. |
| `/dishes/new` | The form a dish is composed with. |
| `/dishes/{id}` | A dish: its recipes, each leading to the recipe, and the button that deletes it. |
| `/dishes/{id}/edit` | The same form, to recompose it. |

Like a recipe, a dish is its owner's alone. It names its recipes and keeps
nothing of them: each is shown as it now stands. A recipe that is deleted
leaves the dishes it was part of, and a dish left with none stays, to be
recomposed or deleted. Deleting a dish deletes none of its recipes.

A generated list draws from the dishes only, so a recipe that is in none is
told apart on the screen. Making a dish of it there sends the browser back
with the recipe and the dish in the address (`made`, `dish`): the dish is
read as the command left it and the recipe left out, while the tables are a
moment behind.

A recipe a dish lacks is written or imported from the form of the dish
("New recipe", "Import from a web page"). The form posts itself and the
browser is sent to `/recipes/new` or `/recipes/import` with what the form
held in the address (`for_dish`, `dish_name`, `dish_recipes`), which those
pages carry from one post to the next. Once the recipe is made, or given
up, the browser comes back to the form with the same in its own address
(`name`, `recipes`, and `add` for the recipe that was made): it is as it was
left, the new recipe picked last and read as its command left it. Nothing is
kept on the server meanwhile.

The form works without a script. It shows the recipes of the dish, a ticked
box each, then the user's other recipes: the 24 most recent, or those a
search finds (by title or ingredient). Searching, and moving a recipe up or
down, post the form to get it back as it was left: what was ticked among the
others has joined the dish, after its recipes, and what was unticked has
left it. The Enter key in a field searches. Nothing is written until the
form is saved (`POST /v1/plats`, `PUT /v1/plats/{id}`), and what the api
refuses is said under the name or under the recipes.

## List

The list is the meals a user plans to cook, in the order they were planned.
A meal is one of their recipes or of their dishes, cooked for so many
people; the same one may be on the list more than once.

| Address | What it is |
| --- | --- |
| `/kitchen` | The list: each meal leading to its recipe or its dish, with what replaces it and what takes it off, and the way to generating the list. |
| `/kitchen/generate` | Where the list is generated: how many meals and for how many people, and what is replaced. |
| `/kitchen/add` | Where a meal is picked by hand, to go after the others. |
| `/kitchen/{entry}/replace` | The same page, for a meal that takes the place of another. |

Generating replaces what the list holds, so no tap on the list does it:
`/kitchen/generate` asks first. It takes how many meals and for how many
people, as the settings say until another number is typed, for this once
(the settings stay as they are), and over a list that holds meals it says
how many are replaced, and that the groceries follow. Its form posts to
itself (the api's `POST /v1/list/generate`): the api draws the meals, in
place of what the list held, and refuses when there is nothing to draw.

A recipe and a dish are put on the list from their own page too
(`POST /recipes/{id}/list`, `POST /dishes/{id}/list`, the api's
`POST /v1/list/entries`), for as many people as the settings say until
another number is typed. The browser comes back to the page, which says
the meal is on the list and leads there; a dish made of no recipe has no
such form.

Picking works without a script. The page shows the user's dishes and their
recipes, the most recent or those a search finds (dishes by name, recipes
by title or ingredient), each with the button that picks it, and how many
the meal is cooked for: as many as the settings say when adding, as many as
the meal it replaces when replacing. Searching, and the Enter key in a
field, post the form to get it back as it was left
(`POST /v1/list/entries`, `PUT /v1/list/entries/{id}` once a meal is
picked; `DELETE` takes one off).

The list names its meals and keeps nothing of them: each is shown as it now
stands, and a recipe or a dish that is deleted leaves it.

## Settings

`/settings` is one page of several forms, each posted to an address of its
own and saved as a whole by a command of the api's:

| Form | Posted to | Command |
| --- | --- | --- |
| How the list is generated: for how many, how many meals | `/settings/list` | `PUT /v1/settings/list` |
| The language | `/settings/language` | `PUT /v1/settings/language` |
| Skipping the tutorial | `/settings/tutorial/skip` | `POST /v1/tutorial/skip` |
| Starting it over | `/settings/tutorial/restart` | `POST /v1/tutorial/restart` |
| The name of the account | `/settings/name` | `PUT /v1/account/profile` |
| Its password | `/settings/password` | `PUT /v1/account/password` |
| Signing out everywhere else | `/settings/sign-out-everywhere` | `POST /v1/account/sign-out-everywhere` |

Once a part is set the browser is sent back to `/settings?done=…`, which
says so; what the api refuses is said in the form it was asked of. The
tutorial started over is the exception: the browser is sent to
`/tutorial`, where its first step is.

The settings are the user's on every device: app follows them into its
store, and a user who set nothing has the defaults the api has
(`imkitchen-aggregates`). The language is what every page of a signed-in
user is read in (`signed_in_only`); "the language of the device" leaves it
to each browser. The account is the api's alone: its name and its address
come with who the session signs in. A new password, and signing out
everywhere else, end every other session and keep this one.

## Tutorial

The tutorial walks a new user through the whole application in five steps,
each done by what it asks, with their own recipes:

| Step | Done by | Leads to |
| --- | --- | --- |
| A recipe | writing one, or importing one | `/recipes/new`, `/recipes/import` |
| A dish | composing one | `/dishes/new` |
| The settings | changing how the list is generated, or the language | `/settings` |
| The list | generating it, or adding a meal by hand | `/kitchen`, `/kitchen/add` |
| The groceries | checking an item, or unchecking one | `/groceries` |

How far a user is is the api's (`/v1/tutorial`, `api/README.md`), which
notes each step a moment after the command that does it, wherever it was
made from. app follows it into its store (`src/tutorial.rs`): who leaves
finds it where they left it, here or on another device.

- `/tutorial` shows every step, those done and the one the user is at (the
  first ahead, in the order above), each leading to where it is done. The
  steps are done in any order.
- Every other page shows the step the user is at above it, with the way to
  where it is done and to `/tutorial`.
- A page that posts a command doing a step also waits for the api to have
  noted the step before it sends the browser on (`tutorial::noted`), so
  the next page leads to the next step. Only while the step is ahead of
  the user: once it is done, or the tutorial skipped, nothing is waited
  for. And only when the api wrote something: settings saved as they
  stood, or an item said as it already was, do no step. The api is asked
  a few times, further apart each time, for two seconds at most.
- With the script of the groceries, the step shown above them goes away
  once an item is checked, the page not being read again.
- Its page skips it (`POST /tutorial/skip`), and the settings skip it and
  start it over. Skipped, no page shows it, and `/tutorial` leads to the
  kitchen; the steps done stay done. Once every step is done its page says
  so, and closing it skips it.
- Started over, no step is done, whatever the user already has: each is
  done again by the next command that does it.

## Read models

app reads the aggregates `imkitchen-aggregates` lists for it
(`Sidecar::App`); the api refuses it anything else, and every write. Today
that is the recipes, of which app keeps all each one says, whose it is and
the picture it shows (`src/recipes.rs`), and the plats, its dishes: the name
of each, whose it is and the recipes it names (`src/dishes.rs`), the list
of each user, the meals it names (`src/list.rs`), what each user says of
their groceries, item by item (`src/groceries.rs`), the settings of each
user who set some (`src/settings.rs`), the tutorial of each user who
did a step of it or skipped it (`src/tutorial.rs`), and who reads app: the
sessions and the users they sign in (`src/sessions.rs`). Of a user the api
tells app all but the hash of their password (`Sidecar::told`).

To show something else of imkitchen:

1. Add the aggregate to `Sidecar::App` in `imkitchen-aggregates`.
2. Give its table a migration in `db::MIGRATIONS`.
3. Write its subscription, whose handlers leave the table as it should be
   when an event is delivered twice, and start it in `subscriptions::start`.
