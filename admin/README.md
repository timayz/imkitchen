# imkitchen admin

The administration of imkitchen, built with
[topcoat](https://github.com/tokio-rs/topcoat).

admin owns no aggregate and no command. What it shows of imkitchen it derives
from the api's events, which it follows as an evento sidecar into a store of
its own. What an administrator does there is a command of the api's, sent
over HTTP: admin writes nothing except through the api.

Only an administrator reads it: the api says who the reader of a page is,
and anyone else is sent to sign in. admin goes by its answer for thirty
seconds (`src/accounts.rs`), and asks again before every command.

## Running it

```sh
make dev          # the api, at http://localhost:3000, its events on 4000
make admin.dev    # admin, at http://localhost:3020, in another terminal
```

`make admin.dev` creates admin's store (`data/admin.db`), then builds,
serves, rebuilds on a change and reloads the page (`topcoat dev`). The two
share a token of the Makefile's, for local use only. admin starts whether the
api runs or not: it serves what its store holds and catches up once the api
answers. `GET /health` says how it stands with it (`"api": "connected"`).

Sign in at <http://localhost:3020/sign-in> with an administrator's address
and password. Locally that is the root account of the api, which needs no
mailed code: give the api one in `api/config/dev.local.toml` (`[auth.root]`,
`api/config/default.toml` says how).

With `make up` (Traefik, after `make cert` once) admin is also at
<https://admin.imkitchen.localhost>.

`make admin.run` runs it once, without the reload. The stylesheet is an asset
bundled next to the binary (`topcoat asset bundle -p imkitchen-admin`): a
plain `cargo run -p imkitchen-admin` refuses to start without the bundle.

The `topcoat` command comes from `topcoat-cli`, installed by the Nix shell at
the version of the workspace's `topcoat`.

## Configuration

`config/default.toml` documents every key. A file given with `--config` (or
`IMKITCHEN_ADMIN_CONFIG`) overrides the defaults, and
`IMKITCHEN_ADMIN__<SECTION>__<KEY>` environment variables override both.
`admin/config/dev.local.toml`, ignored by git, is picked up by the Makefile.

- `server.url`: the address administrators reach admin at. Over `https`
  the cookie of a session is `Secure`.
- `session.key`: what the cookie of a session is encrypted under, 32 bytes
  or more, the same for every replica. Without it admin draws one when it
  starts, and whoever was signed in signs in again.
- `api.url`: where the api answers HTTP, for signing in and out, for asking
  who reads a page and for the commands of the administrators.
- `api.public_url`: where the browsers reach the api, for the pictures of
  the recipes. Without it admin shows none.
- `api.events`: the `[sidecars]` listener of the api (evento's remote
  protocol over TCP, not HTTP). One node, or a name in front of several.
- `api.token`: `sidecars.tokens.admin` of the api.
- `api.tls_ca`: the certificate the listener's is checked against, when the
  api gives its listener one. Without it the token travels in clear text.
- `database.path`: the store. Each replica of admin has its own, and a store
  that is lost is built again from the api's events.

`imkitchen-admin migrate` creates the store and applies its pending
migrations; `serve` refuses a store that is not there or not migrated.

## Deploying it

`admin/Dockerfile` builds the image (`timayz/imkitchen:admin-<version>`):
the binary and, next to it, its assets. `admin/helm` is its chart, whose
README says what it runs and what to set: a StatefulSet, each pod keeping
its store on a volume of its own, and one key for the sessions.

```sh
docker build -f admin/builder.Dockerfile -t timayz/imkitchen:admin-builder .   # once
docker build -f admin/Dockerfile -t timayz/imkitchen:admin-local .
```

The builder image is www's with admin built in it: the same `topcoat-cli`,
read from `Cargo.lock`, and the same Tailwind CLI, pinned with its checksum
(`TAILWIND_VERSION` in `admin/builder.Dockerfile`), moved by hand with
www's when topcoat moves its own.

## Where things are

| Path | Contents |
| --- | --- |
| `src/app.rs`, `src/app/` | The pages: the router, the layout, signing in and out. |
| `src/app/_admin.rs`, `src/app/_admin/` | What an administrator reads: the guard, the dashboard, and each screen at the address of its module. |
| `src/api.rs` | The client of the api: signing in and out, who a session is, and the commands of the administrators. |
| `src/session.rs` | The cookie a browser keeps its session in. |
| `src/accounts.rs` | Who the sessions sign in, as the api last said: remembered a moment. |
| `src/events.rs` | The connection to the api's events. |
| `src/users.rs`, `recipes.rs`, `ingredients.rs`, `imports.rs`, `images.rs`, `messages.rs` | The read models: each its subscription and what the pages read from it. |
| `src/listing.rs` | How the lists are read: a page at a time, and searched. |
| `src/subscriptions.rs` | Every subscription admin runs. |
| `src/db.rs` | The store and the migrations of its tables. |
| `Dockerfile`, `builder.Dockerfile`, `helm/` | The image and the chart admin is deployed with. |
| `styles.css`, `build.rs` | The Tailwind stylesheet, compiled at build time. |

## Pages

admin is read by the people who run imkitchen, in English: the sentences are
in the pages, and no search engine is to list any of them (`noindex`).

A page is declared in `src/app/_admin.rs` or in a module below it: that is
what puts it behind the guard, and the module adds nothing to its address.
Only signing in, signing out and `/health` are declared outside.

Classes are Tailwind's, found in the `.rs` files when the crate is built,
and the theme is the design tokens: a colour, a font, a size of text, a
distance or a corner is one of `design/tokens.toml`, and the parts a page is
built from (`btn`, `input`, `notice`, `table`…) are those admin shares with
www and app, in `design/web/components.css`. The `<body>` is `dense`: the
same parts, lower and smaller, for tables and forms read at a desk; a table
is inside a `table-scroll`, which a phone reads sideways. `make test.design`
refuses a class that is of neither (see
[`design/README.md`](../design/README.md)).

## Who reads admin

Identity is the api's (`timada-identity`): admin holds no account, no
password and no session.

- Signing in posts the address and the password to `POST /v1/auth/sign-in`.
  For an administrator the api mails a code to the address, and the same
  again with the code opens a session (root needs none). The page that asks
  the code asks nothing else: the address and the password stay with the
  browser for the fifteen minutes that follow, in a private cookie sent back
  to `/sign-in` only (`pending`), and the password is in no page. Someone
  the api signs in who is not an administrator, which takes no code, is
  signed out at once.
- The browser keeps the token of the session in a private (encrypted,
  authenticated) cookie, `HttpOnly` and `SameSite=Lax`, for as long as the
  api says the session lasts.
- Every page asks `GET /v1/account` whose token it is. A session that ended
  sends the browser to sign in; one whose user is an administrator no more
  is ended and forgotten; while the api does not answer, nobody is let
  through (503).
- Signing out ends the session at the api and forgets the cookie.

## Screens

| Address | What it shows |
| --- | --- |
| `/` | The key numbers: users, administrators, recipes, imports and those that failed, sources, pictures and those that are shared, the messages that are open. Nothing of who visits. |
| `/users`, `/users/{id}` | The users, searched by address or name (`?state=active`, `suspended` or `deleted` those whose account stands so, `?role=admin` or `user` those of a role); one of them, their recipes and their sessions, whether they are suspended and by whom. |
| `/recipes`, `/recipes/{id}` | The recipes, searched by title or ingredient; one of them with all it says, its owner, its picture and the page it was imported from. |
| `/ingredients` | The names the recipes give what they take, as they are compared (whatever their case, their accents and their plural) and as most recipes spell them, with how many recipes take each: those nobody looked at first, then the most taken. Which are said to be the same thing. Before them, the names that look the same: a name whose words hold all those of another, more taken, one ("tomates bien mûres" holds "tomate"), the pairs that would merge the most recipes first. Names and counts: no user, no recipe. |
| `/imports`, `/imports/sources` | Each try at importing a recipe (`?failed=1` those that gave none, `?host=` those of a site); the sites they are made from. |
| `/images`, `/images/{id}` | The pictures that are used (`?shared=1` those several recipes show); one of them and the recipes that show it. |
| `/messages`, `/messages/{id}` | What was written to imkitchen and is still open (`?status=resolved` what is resolved, `?status=all` both); one message, as it was written, whether it is resolved and by whom, and the link that answers it by mail. |

A list shows 50 rows a page (`?page=`), and `?q=` searches it whatever the
case and the accents. With `api.public_url` the pictures are shown, from the
api, which asks no token for them; without it the screens name them.

## Actions

What an administrator does is a button of a screen, which posts to admin;
admin hands it to the api as a command of `/v1/admin`, with the token of who
pressed it. The api decides whether they may, and writes; admin shows it
once it followed the events.

| Screen | Button | Posts to | Command of the api |
| --- | --- | --- | --- |
| `/users/{id}` | Suspend | `/users/{id}/suspend` | `PUT /v1/admin/users/{id}/suspension` |
| `/users/{id}` | Reactivate | `/users/{id}/reactivate` | `DELETE /v1/admin/users/{id}/suspension` |
| `/users/{id}` | Sign out everywhere | `/users/{id}/sign-out` | `POST /v1/admin/users/{id}/sign-out` |
| `/users/{id}` | Make administrator | `/users/{id}/make-administrator` | `PUT /v1/admin/users/{id}/role` |
| `/users/{id}` | Remove administrator | `/users/{id}/remove-administrator` | `PUT /v1/admin/users/{id}/role` |
| `/users/{id}` | Delete the account | `/users/{id}/delete` | `DELETE /v1/admin/users/{id}` |
| `/recipes/{id}` | Delete the recipe | `/recipes/{id}/delete` | `DELETE /v1/admin/recipes/{id}` |
| `/ingredients` | Say they are the same | `/ingredients/same` | `PUT /v1/admin/ingredients/same` |
| `/ingredients` | Confirm (of a proposal) | `/ingredients/same` | `PUT /v1/admin/ingredients/same` |
| `/ingredients` | Refuse (of a proposal) | `/ingredients/refuse` | `PUT /v1/admin/ingredients/refused` |
| `/ingredients` | Take out | `/ingredients/apart` | `PUT /v1/admin/ingredients/apart` |
| `/ingredients` | Mark as looked at | `/ingredients/seen` | `PUT /v1/admin/ingredients/seen` |
| `/images/{id}` | Take it off the recipes | `/images/{id}/remove` | `DELETE /v1/admin/images/{id}` |
| `/messages/{id}` | Mark resolved | `/messages/{id}/resolve` | `PUT /v1/admin/contact-messages/{id}/resolution` |
| `/messages/{id}` | Reopen | `/messages/{id}/reopen` | `DELETE /v1/admin/contact-messages/{id}/resolution` |

- What is not undone (deleting, taking a picture off) is behind a
  disclosure that says what it does; there is no script on the pages.
- Once the api did it, the browser is sent on to the screen, which says
  what was done. The read models are a second or two behind the api: the
  page waits for them, five seconds at most.
- What the api refuses is said in its words, with its status, and nothing
  is done: an administrator does not suspend or delete another one (root
  does), nobody root or themself. The buttons of an account are not shown
  to its own reader, nor on root.
- Only root makes a user an administrator or one no more: the button is
  shown to root alone, and the api refuses anyone else.
- A message is answered by mail, from the administrator's own: "Reply by
  mail" is a `mailto:` link to who wrote, its subject in their language.
  admin sends nothing. Resolved, a message leaves the open ones, which are
  what `/messages` shows; it is kept, and reopened from its page.
- Names of ingredients are picked on `/ingredients` and said to be the same
  thing as one of them: the one chosen in the last column, or the most
  taken of those picked. It is said for every user, and the groceries of
  all merge them: "lait" and "lait de coco" merged by mistake are one item
  on every list until one is taken out of the group. No recipe is
  rewritten, and an item keeps the name its user's recipes give it. The
  page reads what was said from its row and the events written after it,
  so it shows what was just done without waiting.
- The names that look the same are only proposed: nothing is merged before
  an administrator confirms, for "concentré de tomate" holds "tomate" and
  is not it. A proposal that is refused is not made again, nor is a name
  proposed back into the group it was taken out of. The words that say
  what a name is are those a step finds its ingredients by
  (`imkitchen_aggregates::recipe::uses::naming`): neither the small words
  nor those that say how much or how it comes. 20 are shown at once.
- A session that ended meanwhile is sent to sign in. When the api does not
  answer, the page says that it may have been done all the same.

To add one: a method of `Api` in `src/api.rs` over `command`, and a
`#[page(POST ...)]` next to the screen that calls it and answers with `done`
(`src/app/_admin.rs`). Its command is the api's to have first.

## Read models

Every screen is read from the store of admin and from nothing else: no page
asks the api for what it shows. admin reads the aggregates
`imkitchen-aggregates` lists for it (`Sidecar::Admin`); the api's listener
refuses it anything else, and every write.

| Read model | Tables | Follows |
| --- | --- | --- |
| `users` | `users`, `user_sessions`, `user_suspensions` | `timada-identity/User`, `timada-identity/Session`, `imkitchen/Suspension` |
| `recipes` | `recipes`, `ingredient_uses` | `imkitchen/Recipe` |
| `ingredients` | `ingredient_names` | `imkitchen/IngredientNames` |
| `imports` | `recipe_imports` | `imkitchen/RecipeImport` |
| `images` | `images`, `image_uses` | `imkitchen/Image` |
| `messages` | `contact_messages` | `imkitchen/ContactMessage` |

Each has a subscription and a cursor of its own, so one that fails holds no
other up. A store that is lost, or one given a new path, is built again from
the first event of the api: delete `data/admin.db`, run `migrate`, serve.

To show something else of imkitchen:

1. Add the aggregate to `Sidecar::Admin` in `imkitchen-aggregates`.
2. Give its table a migration in `db::MIGRATIONS`.
3. Write its subscription, whose handlers leave the table as it should be
   when an event is delivered twice, and start it in `subscriptions::start`.
4. Give it a screen under `src/app/_admin/`.
