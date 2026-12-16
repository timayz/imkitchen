# imkitchen api

The single source of truth of imkitchen: every aggregate and every command
lives here. www, admin and the app never write to a store themselves; they
send their commands to this api over HTTP, as described below.

This page is the convention every endpoint follows. The reference of the
endpoints themselves is generated from the code: `GET /v1/openapi.json` is
the OpenAPI document, `GET /v1/docs` shows it.

## Versions

Every endpoint lives under a version, `/v1`. Adding an endpoint, an optional
field to a body or a field to an answer does not change the version: clients
ignore the fields they do not know. Anything that would break a client
(removing or renaming a field or an endpoint, changing what a status means)
goes to `/v2`, and `/v1` keeps answering as before for as long as a client
uses it.

`/health` and `/ready` are for the probes of the node, not for clients: they
have no version.

## Addresses

An address names a thing, in lowercase `kebab-case`; the method says what is
done with it.

- A collection is a plural noun, one of its members is under its id:
  `/v1/recipes`, `/v1/recipes/{id}`.
- What a user has exactly one of is singular and needs no id, the token says
  whose it is: `/v1/account`.
- What only an administrator may touch is under `/v1/admin`.

| Command | Method and address | Answer |
| --- | --- | --- |
| Create a thing | `POST /v1/recipes` | `201` and the thing, with its `id` |
| Set a thing to what the body says, as a whole | `PUT /v1/recipes/{id}` | `204` |
| Set a part of a thing to what the body says | `PUT /v1/recipes/{id}/{part}` | `204` |
| Take a part off a thing | `DELETE /v1/recipes/{id}/{part}` | `204` |
| Delete a thing | `DELETE /v1/recipes/{id}` | `204` |
| Create a thing out of something else | `POST /v1/recipes/{verb}` (`import`) | `201` and the thing, with its `id` |
| Anything else that is done to a thing | `POST /v1/recipes/{id}/{verb}` | `204`, or `201` and what it created |

- `PUT` is for commands that give the same result sent twice
  (`PUT /v1/account/profile`); a command that is not is a `POST` on a verb
  (`POST /v1/auth/sign-out`, `POST /v1/admin/users/{id}/sign-out`).
- There is no `PATCH`: a command says what it does, it is not a diff.
- A command whose first step leaves something for the person to do (a code
  to read in a mail) answers `202`; the same request with what was missing
  finishes it.
- `GET` reads and never changes anything.

A command has answered once its events are written, and the thing it wrote
reads as it left it (`GET /v1/recipes/{id}`). The lists follow a moment
later: the api's own (`GET /v1/recipes`) and those www, admin and app build
from the events.

## Lists

A list is read a page at a time, the most recent first.

- `limit` is how many things a page holds at most.
- The answer holds the things under their plural name and, while there is a
  page beyond, `next`: what `after` takes to read it.
- `q` keeps the things what was typed is found in, whatever the case and the
  accents.

What belongs to a user is theirs alone: someone else's thing is answered as
one that does not exist (`404`), read or written.

## Bodies

- Bodies are JSON, sent with `Content-Type: application/json`. Fields are in
  `snake_case`.
- Ids are strings. Moments are unix seconds.
- A field left out and a field set to `null` are the same.
- An answer without anything to say is a `204` with no body.
- A picture is the one body that is not JSON: it is sent as it is
  (`PUT /v1/recipes/{id}/image`, and the same for a step under
  `/v1/recipes/{id}/instructions/{index}/image`), with its own
  `Content-Type`.

## Pictures

A recipe that shows a picture answers it under `image`, in the two sizes it
is kept in, each with its address from the root of the api and its
dimensions:

```json
"image": {
  "small": { "url": "/v1/images/400/01JDQ0B6V5K1X5C3E8W4T9Z2YH.webp", "width": 400, "height": 267 },
  "large": { "url": "/v1/images/1200/01JDQ0B6V5K1X5C3E8W4T9Z2YH.webp", "width": 1200, "height": 800 }
}
```

- What is sent as a picture (a JPEG, PNG, WebP or GIF) is not kept as it
  is: it is turned into two WebP files, 400 and 1200 pixels on their longest
  side at most, never enlarged.
- A picture never changes at its address: a recipe given another picture
  answers another address. It is served with a `Cache-Control` that lets a
  browser or a cache keep it for good.
- Its address needs no token, so that whatever shows a picture can fetch
  it. It is only handed out with the recipe, and cannot be guessed.
- The same picture given twice, by one user or by two, is stored once: two
  users who import the same recipe show the same files. It is kept for as
  long as one recipe shows it.
- With several nodes, every node keeps every picture and any of them serves
  it: a picture is on a majority of the nodes before the recipe that shows
  it is written, and a node that lacks one takes it from another.
- Or the nodes keep the pictures in a bucket of an S3-compatible service
  they all read and write (`[images.bucket]`, see `config/default.toml`):
  nothing is copied between them, and a picture is in the bucket before the
  recipe that shows it is written. The api still serves them, at the same
  addresses. The files have the same names on a disk and in a bucket
  (`400/<id>.webp`, `1200/<id>.webp`), so a library moves from one to the
  other by a copy of the directory.

### Pictures of the steps

A step of a recipe may show a picture too, answered under the `image` of
the step, in the same two sizes, with what the recipe knows it by under
`image_id`:

```json
"instructions": [
  { "text": "Slice the bread." },
  { "text": "Toast it.", "image_id": "01JDQ0B6V5K1X5C3E8W4T9Z2YH", "image": { "small": {}, "large": {} } }
]
```

- It is given to the step at a place among `instructions`, from 0
  (`PUT /v1/recipes/{id}/instructions/{index}/image`, the picture as the
  body), and taken off the same way (`DELETE`). A place the recipe has no
  step at is refused with `instruction_not_found`.
- Rewriting a recipe (`PUT /v1/recipes/{id}`) says every step again: a
  step keeps its picture by saying its `image_id` again, wherever it now
  stands among the steps. A step that leaves it out has no picture any
  more, and neither has one that names what the recipe does not know.
- So a recipe is rewritten first, and the pictures of its new steps are
  given after, each to the place its step then has.

### Imports

A recipe imported from a page (`POST /v1/recipes/import`) says nothing of
the page: it is its owner's like one they wrote. Each try is noted apart,
as an aggregate of its own (`imkitchen/RecipeImport`): who asked, the
address of the page, whether the client sent the page itself, and the
recipe it gave or the word the import was refused with (`page_unreachable`,
`no_recipe_on_page`). The api keeps no list of them: admin reads them from
the events, to tell which sites are imported from and which the api fails
to read. An import whose try could not be noted went as it went.

An ingredient is read from the line its page writes: how much, in what
unit, and its name. The name is what the ingredient is, for the groceries
to merge it with the same thing of another recipe: the article it starts
with leaves it ("des œufs frais" is "œufs frais"), and how it is prepared
leaves it for the `note` of the ingredient, which is shown next to it and
is no part of what the groceries know it by. That is what the line writes
in parentheses ("ail (haché)" is "ail", noted "haché") and, for a line that
gives an amount, after its first comma ("2 tomates bien mûres, coupées en
dés" is 2 of "tomates bien mûres", noted "coupées en dés"). Only what is
read for sure is cut: "sel, poivre" stays whole, and so does a name that
would be left empty or without a word that names something. An ingredient
a user writes is saved as written, with the `note` they give it (200
characters at most).

The pictures a page gives its steps come with them: the `image` of a
`HowToStep` where the page describes its recipe to machines, the picture
that stands before the text of a step where it only shows it, which is a
guess. Those of the first 20 steps that have one are fetched, together, and
waited for 15 seconds at most: a step whose picture is not had is imported
without it. A picture cut to a size the way WordPress names them
(`…-300x205.jpeg`) is asked whole first, and as the page writes it when
nothing is there.

## Plats

A plat is a composed dish: a name and recipes of the user, in the order they
are served (`recipe_ids`, 1 to 20, none twice). It holds nothing of its
recipes: it answers each under `recipes` as the list of the recipes shows
it, as the recipe now stands.

- A plat is only composed of its owner's recipes: any other id is refused
  under its field (`recipe_ids[1]`, `recipe_not_found`).
- Deleting a recipe is never refused for the plats it is part of: the
  recipe leaves each of them a moment later, the others as they were. A
  plat left with no recipe stays, for its owner to recompose or delete.
- Deleting a plat deletes none of its recipes.
- A recipe is added to a plat without recomposing it
  (`POST /v1/plats/{id}/recipes`, `{ "recipe_id": "…" }`): it is served
  last. One the plat is already made of changes nothing; a plat of 20
  recipes takes no more (`recipe_id`, `too_many`).
- The list of the recipes takes `in_plat`: `false` for those no plat is
  made of, `true` for those one is, as the list of the plats knows them, a
  moment behind.
- A recipe that is read (`GET /v1/recipes/{id}`) names the plats it is part
  of under `plats` (`id`, `name`), the oldest first, as the list of the
  plats knows them: a moment behind. The answers that write a recipe leave
  them out.

## Settings

A user has one set of settings, there from the start: `GET /v1/settings`
answers the defaults until they set something. Each part is set as a whole,
on every device they sign in on.

```json
{
  "list": { "servings": 4, "meals": 7 },
  "language": "fr"
}
```

- `PUT /v1/settings/list` sets how their list is generated: how many people
  it is cooked for (`servings`, 1 to 1000, 4 by default) and how many meals
  it holds (`meals`, 1 to 31, 7 by default). The list as it stands is left
  as it is: the next one generated follows.
- `PUT /v1/settings/language` sets the language they read, one of those the
  api speaks. Without one (`language` left out, as it is until it is set),
  each device goes by its own. It is for the clients to show themselves in:
  the api words its refusals as `Accept-Language` asks, whatever it says.

## List

A user has one list, there from the start and empty: the meals they plan to
cook, in the order they were planned. A meal is a recipe of theirs or one of
their plats, cooked for so many people. The same one may be planned more
than once, so each entry has an id of its own. `GET /v1/list` answers each
with its `recipe` or its `plat`, as it now stands:

```json
{
  "entries": [
    { "id": "01JDQ0B6V5K1X5C3E8W4T9Z2YH", "servings": 4, "recipe": { "id": "…", "title": "Soup" } },
    { "id": "01JDQ0B7M2R8N4P6S0V3X5Z7AB", "servings": 2, "plat": { "id": "…", "name": "Sunday roast", "recipes": [] } }
  ]
}
```

- `POST /v1/list/generate` draws the list anew as the settings say, in
  place of what it held: `meals` of them at random, none twice, each for
  `servings`. They are the user's plats, never a recipe alone: a recipe
  may be anything of a meal, and is on the list alone only when it is
  picked (`POST /v1/list/entries`). A plat made of no recipe is never
  drawn.
- The body is optional: `meals` (1 to 31) and `servings` (1 to 1000) say
  how many for this once, and leave the settings as they are.
- There are fewer meals than asked when the user has not as many, and what
  the list held is drawn last, so that a list generated again changes as
  much as it can. Without a plat to draw it is refused
  (`nothing_to_generate`).
- It draws from what `GET /v1/plats` lists: a plat just composed is drawn
  from a moment later.
- `POST /v1/list/entries` puts a meal after the others (`recipe_id` or
  `plat_id`, one of the two, and `servings`, the settings' when left out);
  `PUT /v1/list/entries/{id}` replaces one in its place, as a whole;
  `DELETE` takes it off. A list holds 50 meals at most (`list_full`).
- A recipe or a plat that is deleted leaves the list a moment later, the
  other meals as they were.
- Changing the settings changes nothing of the list as it stands.

## Groceries

A user has one set of groceries: what their list takes, as it stands.
`GET /v1/groceries` works it out at every read from the list and from its
recipes, so there is nothing to generate and nothing to wait for: a meal
picked, replaced or taken off, a list generated again or a recipe rewritten
is in the next answer.

```json
{
  "items": [
    { "id": "5e0f…", "name": "Eggs", "placed_as": "egg", "amounts": [{ "id": "5e0f…", "quantity": 6 }], "checked": true },
    {
      "id": "9b1c…", "name": "flour", "placed_as": "flour", "checked": false,
      "amounts": [
        { "id": "a31d…", "unit": "g", "quantity": 530, "adjusted_quantity": 1000 },
        { "id": "77e2…", "unit": "cups", "quantity": 2 }
      ]
    },
    { "id": "c47a…", "name": "salt", "placed_as": "salt", "amounts": [{ "id": "c47a…" }], "checked": false, "aisle_id": "01JD…" }
  ],
  "aisles": [
    { "id": "01JD…", "name": "Épicerie" },
    { "id": "01JE…", "name": "Crèmerie" }
  ]
}
```

- A recipe of a meal is made whole times, as many as feeds the people the
  meal is cooked for (`servings` of its entry over those of the recipe,
  rounded up, never less than once): one for 2 is made twice for 3, and one
  for 4 once for 2. Every ingredient is taken that many times; a plat is
  each of its recipes, each by its own servings. What they add up to is
  rounded up to what is bought.
- The same thing is one item however its recipes spell it:
  a name is the same whatever its case, its accents, its punctuation and
  its plural, so "Tomates", "tomate" and "TOMATE" are one item, and
  "Échalote" and "echalote" too. It is compared the way a step finds the
  ingredients it names (`imkitchen_aggregates::recipe::name`). The item
  is named as most of the recipes of the list spell it, the first of them
  when they tie, never as it is compared.
- It is one item whatever its recipes count it in too. Its `amounts` say
  how much the list calls for, one for each unit the recipes write:
  flour is `[{ "unit": "g", "quantity": 500 }, { "unit": "kg",
  "quantity": 0.5 }, { "unit": "cups", "quantity": 2 }]`, to be read
  "500 g, 0.5 kg, 2 cups". What is written in the same unit is added up,
  however the unit is spelled ("g", "Grammes"; "1 c. à s." and "2 tbsp"):
  the units are those the import reads, the same whatever their case and
  their spacing. No unit is turned into another, not even one of the same
  kind: an amount reads as its recipes wrote it, in the `unit` the first
  of them wrote. A unit that is not a known one adds up with itself
  alone. What is counted in no unit ("2 eggs") comes first and has no
  `unit`. An amount is one to buy, so it is rounded up to what a shop
  sells: to a tenth in "kg", "l" and "lb", to one in any other unit and
  for the thing itself (333.333 g is 334, 1.3333 l is 1.4, 3.333 cloves
  are 4, 2.5 eggs are 3). `amounts` is never empty: an ingredient no recipe gives an
  amount of ("salt") has one, without a `quantity`.
- Items come by name. An item's `id` says what it is of, as its name is
  compared: it is the same whatever the list holds and whatever it is
  counted in. An amount's `id` says the unit too. `placed_as` is what the
  item is sorted as. It is compared, not shown.
- `PUT /v1/groceries/items/{id}/check` puts an item in the basket, all of
  it, `DELETE` takes it out. `PUT /v1/groceries/amounts/{id}/quantity`
  sets how much the user buys in place of one amount, in its `unit`
  (`adjusted_quantity`, next to what the list calls for), `DELETE` goes
  back to what the list calls for. Each may be sent again: the same as it
  stands writes nothing.
- `PUT /v1/groceries/checks` says it of several items at once, 200 at
  most, in one write: `{ "items": [{ "id": "5e0f…", "checked": true }] }`.
  It is for what was checked without a connection. An item the list no
  longer calls for is left out and refuses nothing of the others; of one
  that is there twice the last stands.
- What is said of an item is said of the amounts the list then called
  for, and holds for as long as it calls for that much. A list change that
  leaves an item as it was leaves it checked and adjusted; one that changes
  how much is needed, or adds a unit it is counted in, has it to buy
  again, as the list calls for it.
- An item the list does not call for is refused
  (`grocery_item_not_found`).
- The names an administrator said are the same thing (`PUT
  /v1/admin/ingredients/same`) are one item too, on every list. The item is
  still named as the recipes of its user spell it: who writes "courgette"
  never reads "zucchini". Its `id` and `placed_as` are those of the name
  the others are the same as, so what was said of an item on a list in
  progress (bought, another amount) is no longer said once its name joins a
  group or leaves one.

### Aisles

A user sorts their groceries into aisles of their own, those of the store
they shop at, in the order they walk it. Nothing is guessed from what an
item is: a user who made no aisle has none, and an item is in no aisle
until they put it in one.

- `aisles` of `GET /v1/groceries` are all of them, in the user's order,
  those nothing of the list is in too. An item says its own by `aisle_id`,
  left out for one in no aisle. Items still come by name: showing them
  aisle by aisle, and those in no aisle last, is for who reads them.
- `POST /v1/groceries/aisles` makes one (`{ "name": "Épicerie" }`, 40
  characters at most), after those there are, and answers it with its
  `id`. A user has 30 at most (`aisles_full`). `PUT
  /v1/groceries/aisles/{id}` renames it, `DELETE` removes it: what was in
  it is in no aisle, and still to buy.
- `PUT /v1/groceries/aisles` puts them in order: `{ "ids": ["01JE…",
  "01JD…"] }`, first to last. An aisle left out comes after those named,
  and an id that is no aisle's counts for nothing, so an order said without
  knowing of an aisle made elsewhere still stands.
- `PUT /v1/groceries/items/{id}/aisle` puts an item in an aisle
  (`{ "aisle_id": "01JD…" }`), `DELETE` takes it out of any. Unlike a
  check, it is not said of one list: the item is there on every list that
  calls for it, whatever the amount. It is said of what the item is
  sorted as (`placed_as`), whatever it is counted in and however it is
  spelled: flour by weight and flour by the cup are two items in the same
  aisle, and placing one places the other.
- Each may be sent again, the same as it stands writes nothing. An aisle
  the user does not have is refused (`aisle_not_found`), but for removing
  it.

## Contact messages

`POST /v1/contact-messages` is how someone writes to imkitchen: a visitor of
www, through its contact form, or a user. It needs no token.

```json
{ "name": "Alice", "email": "alice@example.com", "message": "Hello!" }
```

- `name` (1 to 100 characters) and `message` (1 to 4000) are kept without
  the blanks around them; `email` is where the person is answered. Nothing
  proves the address is theirs: no code is mailed.
- The language of the request (`Accept-Language`) is kept with the message:
  the one to answer in.
- A message is an aggregate of its own (`imkitchen/ContactMessage`). The
  api keeps no list of them: reading them is for admin, from the events.
  An administrator says which need nothing more (see Administration).
- With `mail.contact_to` set, each message is mailed to that address once
  the request is answered, in the language of the message and with
  `Reply-To` its sender: answering the mail answers them. A mail server
  that does not answer is tried again for a day; how the mail went is on
  the message's stream. Without the address nothing is mailed.

## Tutorial

The app walks a new user through five steps. How far they are is kept here,
so it is the same on every device: `GET /v1/tutorial` answers every step, in
order, and whether it is done.

```json
{
  "steps": [
    { "step": "recipe", "completed": true },
    { "step": "plat", "completed": false },
    { "step": "settings", "completed": false },
    { "step": "list", "completed": false },
    { "step": "groceries", "completed": false }
  ],
  "skipped": false,
  "completed": false
}
```

- No command does a step for its own sake: each is done by what it names,
  wherever it is made from, and shows a moment later. `recipe` by writing a
  recipe or importing one, `plat` by composing a plat, `settings` by setting
  how the list is generated or the language, `list` by generating the list
  or picking a meal, `groceries` by checking or adjusting an item.
- The steps are done in any order; `completed` says they all are.
- `POST /v1/tutorial/skip` skips it: the steps done stay done, and no other
  is noted. `POST /v1/tutorial/restart` starts it over, skipped or not: no
  step is done, and each is done again by the next command that does it,
  whatever the user already has.

## Administration

What only an administrator may do is under `/v1/admin`, and refused to
anyone else (`403`, `not_allowed`). It is what admin sends: it writes
nothing by itself.

- `PUT /v1/admin/users/{id}/suspension` suspends a user, `DELETE` reactivates
  them. Suspended, their account and all that is theirs stay, but every
  session of theirs ends and signing in is refused (`403`,
  `account_suspended`), whatever proves who they are, until they are
  reactivated. Each may be sent again. A suspension is an aggregate of its
  own (`imkitchen/Suspension`), under the id of the user.
- `DELETE /v1/admin/users/{id}` deletes an account: its sessions end, and
  the person may register again. What the account kept goes with it a
  moment later: each of its recipes and of its plats is deleted as its owner
  would, and its list, its groceries, its settings and its tutorial are
  deleted (`Deleted`, on each of their streams), so www, admin and app drop
  what they hold of them. A picture only its recipes showed loses its files;
  one another user also shows stays for them.
- As with making administrators, identity holds its rules on top: an
  administrator suspends and deletes members, root administrators too,
  nobody themself or root.
- `DELETE /v1/admin/recipes/{id}` deletes a recipe, whoever's it is, as its
  owner would.
- `DELETE /v1/admin/images/{id}` takes a picture off every recipe that shows
  it: the recipes stay, and the files go with the last use. `id` is what the
  picture is known under (`imkitchen/Image`), not the name of its files. It
  goes by the list of the recipes, so a recipe given the picture a moment
  ago may keep it: sent again, it is taken off that one too. Nothing keeps
  the same picture from being given to a recipe again.
- `PUT /v1/admin/contact-messages/{id}/resolution` resolves a message
  written to imkitchen: it needs nothing more. `DELETE` reopens it. Each may
  be sent again, and who asked is on the message's stream (`Resolved`,
  `Reopened`). A message that does not exist is refused
  (`contact_message_not_found`).
- `PUT /v1/admin/ingredients/same` says names of ingredients are the same
  thing (`{ "names": ["tomates bien mûres"], "same_as": "tomate" }`, 100
  names at most), for everybody: on every list, the recipes that call for
  one of them give one item. Some names are the same and no rule tells
  ("courgette" and "zucchini"). A name is taken as it is compared, so
  however it is spelled. The names join the group `same_as` is in, each
  leaving the one it was in, and those that were the same as one of them
  follow it. `PUT /v1/admin/ingredients/apart` (`{ "name": "…" }`) takes a
  name out of its group; the others stay together. `PUT
  /v1/admin/ingredients/seen` (`{ "names": […] }`) says names were looked
  at, which merges nothing: admin lists them after those nobody looked at.
  `PUT /v1/admin/ingredients/refused` (`{ "name": "lait de coco",
  "same_as": "lait" }`) says a name is not the same thing as one it looks
  like, which merges nothing either: admin proposes the two no more.
  Each may be sent again, and who asked is on the stream of the names
  (`imkitchen/IngredientNames`, one for all). No recipe is rewritten, and
  the api answers no list of names: admin reads them from the recipes it
  follows.

## Who asks

Signing in answers a token. It is sent back with every request as
`Authorization: Bearer <token>`. An endpoint that needs one says so in the
reference.

A session is one device signed in. `GET /v1/account/sessions` lists those of
who asks: what each device named itself as when it signed in (`app`, a
browser or `imkitchen` for the mobile app, and `system`, each `null` when it
is not known), when it signed in and when it was last used, the one of the
request first and marked `current`. `last_used_at` is exact to the day: a
session in use is written once a day. `DELETE /v1/account/sessions/{id}`
signs one device out, which is refused at its next request (`401`,
`signed_out`); someone else's session is one that does not exist (`404`,
`session_not_found`).

`POST /v1/account/delete` deletes the account of who asks, for who sends its
`password` once more (`422`, `wrong_password` otherwise). Every session of
the account ends, the person may register again a moment later, and what
the account kept goes with it as when an administrator deletes it. The root
account is not one to delete (`403`, `not_allowed`).

## Refusals

Whenever the api does not do what was asked, it answers with a status of
`400` or more and this body, always of the same shape:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "Some fields are not valid.",
    "fields": [
      {
        "field": "name",
        "code": "too_long",
        "message": "This must be at most 255 characters.",
        "params": { "max": 255 }
      }
    ]
  }
}
```

- `code` is a stable word: what a client acts on. It never changes within a
  version.
- `message` is the same thing said to a person, ready to be shown.
- `fields` is only there with `validation_failed`. Each entry names a field
  of the body, or a parameter of a list, by its path (`name`, `ingredients[2].quantity`), with a code
  and a message of its own and, when the value is held to bounds, the bounds
  in `params`.

| Status | Meaning | Codes |
| --- | --- | --- |
| `400` | The body is not JSON, or what follows the `?` cannot be read | `invalid_request` |
| `401` | Nobody is signed in: sign in (again) | `sign_in_required`, `signed_out` |
| `403` | The user may not do this, or is suspended | `not_allowed`, `account_suspended` |
| `404` | Nothing at this address, or the thing does not exist | `not_found`, … |
| `405` | The address does not take this method | `method_not_allowed` |
| `409` | The command no longer fits the state of things: start again | `invalid_state` |
| `422` | The person can correct it: a field, a wrong code | `validation_failed`, `invalid_request` (a body of the wrong shape), the command's own codes |
| `429` | Asked again too soon | `code_recently_sent`, `too_many_sign_ins` |
| `500` | The api failed; nothing is said of why | `internal` |
| `503` | The store is not taking writes for the moment, or the request was not answered in time: send it again | `writes_paused`, `write_not_taken`, `timed_out` |

### Language

Messages are worded in the language the request asks for with
`Accept-Language`, among those the api speaks: English (`en`, the default)
and French (`fr`). The answer says which it used with `Content-Language`.
Codes are the same in every language.

The mail of a one-time code is written in the language of the request that
asked for it, as text and as HTML: a mail client shows the one it can.

## Answers

An answer goes out compressed to a client that says it accepts it
(`Accept-Encoding: gzip` or `br`), and says so with `Content-Encoding`. The
pictures are not: they are WebP already.

A request gets a minute to be answered (`server.request_timeout_secs`). Past
it the api stops working on it and answers `503` with `timed_out`. What was
asked may have been done all the same: a command sent again after it is one
sent twice.

## Events for www, admin and app

www, admin and app keep read models of their own and build them from the
api's events. They do not ask for them over HTTP: with a `[sidecars]` section
in its configuration, the api listens on a second port that speaks evento's
remote protocol, and each of them follows it as an evento `Sidecar`, the
events read from the api, the cursors of its subscriptions and its read
models kept in a store of its own.

```rust
let client = evento::RemoteClient::builder("api:4000")
    .token(token)          // sidecars.tokens.www, .admin or .app
    .connect_lazy();       // the sidecar starts whether the api answers or not
let executor = evento::Sidecar::new(client, local_store);
subscription.supervised().start(&executor).await?;
```

- A connection opens with the token of its sidecar and is refused without
  one. With `tls_cert` and `tls_key` the listener speaks TLS; without them
  the token travels in clear text.
- A sidecar reads the aggregates the `imkitchen-aggregates` crate lists for
  it (`Sidecar::reads`), which is also where their event types are. Anything
  else is refused.
- An event is read as its sidecar is told it (`Sidecar::told`): app reads
  the users, for who reads it, without the hashes of their passwords.
- Nothing is written this way: an event, a cursor or a snapshot. Commands go
  through the HTTP endpoints.
- A sidecar that was away, or whose api was, goes on from its own cursor
  once it is connected again. It may connect to any node of the cluster.

An aggregate is exposed by adding it to `imkitchen-aggregates` and to the
list of the sidecars that need it.

## Adding a command

1. Give its body a struct deriving `Deserialize`, `Validate` and `ToSchema`,
   with a `#[validate(...)]` on every field held to a rule.
2. Write the handler: it takes the body as `Body<T>`, which refuses what is
   not valid before the handler runs, and `Session` or `Admin` when it needs
   someone signed in. It returns `ApiResult<_>`; domain errors turn into an
   `ApiError` with a code.
3. Describe it with `#[utoipa::path(...)]` and register it with
   `routes!(handler)`: the router only takes handlers that are described, so
   the reference cannot fall behind the code.
4. Give every new code its sentence in each file of `locales/`.

A list takes its parameters as `Params<T>`, checked the way a body is, and
reads a table of the store a subscription fills from the events: the table
goes in `db::MIGRATIONS`, the subscription in `subscriptions::start`.
