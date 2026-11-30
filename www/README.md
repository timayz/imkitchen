# imkitchen www

The public and landing pages of imkitchen, built with
[topcoat](https://github.com/tokio-rs/topcoat).

www owns no aggregate and no command. What it shows of imkitchen it derives
from the api's events, which it follows as an evento sidecar into a store of
its own; what it writes, it sends to the api as a command over HTTP.

## Running it

```sh
make dev        # the api, at http://localhost:3000, its events on 4000
make www.dev    # www, at http://localhost:3010, in another terminal
```

`make www.dev` creates www's store (`data/www.db`), then builds, serves,
rebuilds on a change and reloads the page (`topcoat dev`). The two share a
token of the Makefile's, for local use only. www starts whether the api runs
or not: it serves what its store holds and catches up once the api answers.
`GET /health` says how it stands with it (`"api": "connected"`).

With `make up` (Traefik, after `make cert` once) www is also at
<https://imkitchen.localhost>, the main domain, for a browser that is not
signed in: one that is gets app there (`make app.dev`), and www at
<https://about.imkitchen.localhost>. The api is at
<https://api.imkitchen.localhost> and <https://imkitchen.localhost/api>.

`make www.run` runs it once, without the reload. The stylesheet is an asset
bundled next to the binary (`topcoat asset bundle -p imkitchen-www`): a plain
`cargo run -p imkitchen-www` refuses to start without the bundle.

The `topcoat` command comes from `topcoat-cli`, installed by the Nix shell at
the version of the workspace's `topcoat`.

## Configuration

`config/default.toml` documents every key. A file given with `--config` (or
`IMKITCHEN_WWW_CONFIG`) overrides the defaults, and
`IMKITCHEN_WWW__<SECTION>__<KEY>` environment variables override both.
`www/config/dev.local.toml`, ignored by git, is picked up by the Makefile.

What a deployment sets:

- `server.url`: the address visitors reach www at, the main domain. The
  addresses a search engine is given start with it.
- `app.web`: the application in a browser, where a visitor signs in
  (`/auth/sign-in` of the main domain). Set, every page links to it.
- `app.google_play`, `app.app_store`, `app.desktop`: where the application
  is got. A listing is linked once it is set; while none is, the home says
  the application is coming.
- `contact.email`: the address the contact and legal pages give.
- `api.url`: where the api answers HTTP, for the commands of www (the
  contact form).
- `api.events`: the `[sidecars]` listener of the api (evento's remote
  protocol over TCP, not HTTP). One node, or a name in front of several.
- `api.token`: `sidecars.tokens.www` of the api.
- `api.tls_ca`: the certificate the listener's is checked against, when the
  api gives its listener one. Without it the token travels in clear text.
- `database.path`: the store. Each replica of www has its own, and a store
  that is lost is built again from the api's events.

`imkitchen-www migrate` creates the store and applies its pending
migrations; `serve` refuses a store that is not there or not migrated.

## Deploying it

`www/Dockerfile` builds the image (`timayz/imkitchen:www-<version>`): the
binary and, next to it, its assets. `www/helm` is its chart, whose README
says what it runs and what to set: a StatefulSet, each pod keeping its
store on a volume of its own.

```sh
docker build -f www/builder.Dockerfile -t timayz/imkitchen:www-builder .   # once
docker build -f www/Dockerfile -t timayz/imkitchen:www-local .
```

The builder image holds the two tools the build needs besides cargo:
`topcoat-cli`, at the version of `topcoat` in `Cargo.lock`, and the Tailwind
CLI, pinned with its checksum (`TAILWIND_VERSION` in
`www/builder.Dockerfile`, the release topcoat pins): the one to move by hand
when topcoat moves its own.

## Where things are

| Path | Contents |
| --- | --- |
| `src/app.rs`, `src/app/` | The pages: the router, the layout, each page at the address of its module. |
| `src/app/language.rs`, `src/app/language/` | The pages of a language: the home, the help, the terms, the privacy page, the contact. |
| `src/app/l10n/` | The sentences of the pages, one Fluent file per language. |
| `src/api.rs` | The commands www sends to the api, and what it refuses of them. |
| `src/events.rs` | The connection to the api's events. |
| `src/recipes.rs` | A read model: its subscription and what the pages read from it. |
| `src/subscriptions.rs` | Every subscription www runs. |
| `src/db.rs` | The store and the migrations of its tables. |
| `Dockerfile`, `builder.Dockerfile`, `helm/` | The image and the chart www is deployed with. |
| `styles.css`, `build.rs` | The Tailwind stylesheet, compiled at build time. |

## Pages and languages

Every page is under its language, the first part of its address (`/en`,
`/fr`): a module under `src/app/language/` is a page of every language. `/`
sends a visitor to the home of the language their browser prefers.

A page names a sentence by its key, `t!(home_title)`, and the sentence is
read in the language of the address. A language is spoken once it has a file
in `src/app/l10n/`. `make l10n` tells a key a language lacks, a sentence no
page uses and an argument a page does not give.

A page added under `src/app/language/` is also added to `language::PAGES`:
the sitemap (`/sitemap.xml`, which `/robots.txt` points to) lists it in every
language, and the layout names it in the other languages (`hreflang`) next
to its canonical address. Its title and description are the `Metadata` of
its `#[page]`: they are also what a link to the page is shown with where a
link is shown with a title, a sentence and a picture (`og:title`,
`og:description`, the card of X). The picture is the same for every page:
`design/icons/preview.png`.

The help (`/en/help`) says what the tutorial of the application does not.
app and the mobile app link to it: a part added there keeps its `id`, which
an address may end with (`/en/help#groceries`).

No page loads a script, a picture or anything from another site, and none
reports a visit: the tests read every page for it, and for the words of what
imkitchen no longer is (ads, premium, payment, sharing, chefs). Sentences
are written around them.

Classes are Tailwind's, found in the `.rs` files when the crate is built,
and the theme is the design tokens: a colour, a font, a size of text, a
distance or a corner is one of `design/tokens.toml`, and the parts a page is
built from (`btn`, `input`, `notice`, `card`…) are those www shares with
admin and app, in `design/web/components.css`. `make test.design` refuses a
class that is of neither (see [`design/README.md`](../design/README.md)).

## Two addresses

www answers at the main domain of imkitchen and at `about.` of it. The main
domain is shared with app: the gateway in front of the two hands it to app
when the browser keeps the `signed_in` cookie, under `/auth` and `/_app`,
and to the api under `/api` (`app/README.md` has the table). `about.` is
www whoever asks: where a signed-in user reads the public pages.

- A page has one address for a search engine, on the main domain
  (`server.url`): its canonical address, its other languages and the
  sitemap say it at `about.` too.
- Every answer says `Vary: Cookie`: what is at an address of the main
  domain depends on the cookies sent, and no cache is to hand www to a
  signed-in user, or keep it from a visitor.
- A page that is read says `Cache-Control: public, max-age=60`: it is the
  same for everyone in its language, and a browser shows it again for a
  minute without asking. The count of the home is no older than that.
  Nothing else says it: not `/`, which leads to the language of who asks,
  nor `/health`, nor what answers a form or says a page is not there.
- With `app.web` set, the top of every page leads to signing in, and the
  home lists the application in a browser first.

## Commands

www writes nothing of imkitchen itself: what a visitor does that is to be
kept is a command of the api, POSTed over HTTP (`api.url`) by `src/api.rs`.
Today that is the contact form, `POST /v1/contact-messages`.

A form is a `#[page(POST)]` next to the page that shows it. It sends the
command in the language of its address, and:

- taken, sends the visitor on (`303`) to a page that does not send it again;
- refused (`validation_failed`), shows the form again over what was typed,
  each field under what the api says of it, in the api's words;
- when the api does not answer, shows the form again and says so.

To send another command, give `Api` a method for it and its body a struct;
the sentences of a refusal are the api's, so www has none to add.

## Read models

www reads the aggregates `imkitchen-aggregates` lists for it
(`Sidecar::Www`); the api refuses it anything else, and every write. Today
that is the recipes, of which www keeps how many there are and nothing they
say: the count is one row of `counts`, which the subscription moves in the
transaction that writes or deletes the row of a recipe, so the home reads
one row however many recipes there are.

To show something else of imkitchen:

1. Add the aggregate to `Sidecar::Www` in `imkitchen-aggregates`.
2. Give its table a migration in `db::MIGRATIONS`.
3. Write its subscription, whose handlers leave the table as it should be
   when an event is delivered twice, and start it in `subscriptions::start`.
