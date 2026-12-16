# imkitchen mobile

imkitchen on Android and iOS, one code base for both: built with
[Sparkling](https://tiktok.github.io/sparkling/) on top of
[Lynx](https://lynxjs.org/) (ReactLynx, TSX, native rendering). The same
features as `app`, which serves the browser and the desktop, with the
imkitchen api as backend over its JSON API.

This is the project the features are built in (#812): navigation, theme and
translations are in place, a user registers, signs in and out at the api
and keeps their recipes, written by hand or imported from a page of the web,
and the dishes they compose of them, fills their list by generating it or
by picking its meals, and sets how the list is generated, the language they
read and their account, cooks a recipe a step at a time, and checks their
groceries in the shop, both with or without a connection. A tutorial walks a
new user through all of it, in five steps done with what they really do.

## Layout

| Path | What |
|---|---|
| `app.config.ts` | Rspeedy entries (one bundle per native container), package ids, splash |
| `src/pages/<name>/` | One Lynx entry per native container; `main` hosts the tab bar |
| `src/ui/` | Shared components: `Screen` (page root: theme, status bar inset), `BottomTabs` |
| `src/lib/nav.ts` | Navigation between containers: `push`, `replace`, `back`, `pageParams` |
| `src/lib/i18n/` | Translations (`en.ts` is the reference, `fr.ts` must have every key), `t()`; the language is the one the user chose in their settings, else the device's (below) |
| `src/lib/theme.ts`, `src/styles/tokens.css`, `src/lib/tokens.ts` | Light and dark themes following the system, in the design tokens of imkitchen (`design/tokens.toml`, written here by `make tokens`); a screen only uses the tokens (below) |
| `src/styles/base.css`, `src/ui/` | What every screen is built from: the texts, cards, rows and notices, and the components (button, field, recipe and dish cards, what a step takes, meter, loading shape, empty state, tab bar, offline banner, what puts a meal on the list, what makes a recipe part of a dish) |
| `src/lib/api/client.ts` | The api over HTTP: `read`, `command`, `create`, the refusals as the api words them (`ApiError`), an api that cannot be reached (`NetworkError`) |
| `src/lib/api/auth.ts` | Registering, signing in and out, a forgotten password, who the session signs in, and their account: name, password, the other devices |
| `src/lib/api/settings.ts` | The settings of the user: how their list is generated, the language they read |
| `src/lib/api/recipes.ts` | The recipes of the user: list, read, write, rewrite, delete, import, picture, and the picture of a step |
| `src/lib/api/plats.ts` | The dishes of the user ("plats" to the api): list, read, compose, recompose, delete, add a recipe |
| `src/lib/api/list.ts` | The list of the user, the meals they plan to cook: read, generate, add, replace, remove |
| `src/lib/cooking.ts`, `src/lib/store.ts` | What cooking keeps on the device, in its local store (`sparkling-storage`), and never sends: the recipes the app has read (the last 30), for each recipe being cooked the step the user is on and the timers they started, and for each recipe read where the user was on its page (how far down, the step they tapped), so that it opens there again |
| `src/lib/api/groceries.ts`, `src/lib/groceries.ts` | The groceries of the user: read, check, uncheck; kept on the device to be read without a connection, with what was checked since; a tap is one request, what was checked without a connection is sent together once the api answers again. The aisles the user sorts them into are kept with them: renaming, removing and ordering them and placing an item wait for the api like the other commands (`src/lib/writes.ts`); making one takes the api, which names it |
| `src/lib/api/tutorial.ts`, `src/lib/tutorial.ts` | The tutorial of the user, which is the api's: read, skip, start over; held for the `main` bundle and read again each time it may have moved (below) |
| `src/lib/reads.ts`, `src/lib/listed.ts` | What the api last said, kept on the device by resource for every screen to show at once and without a connection; the recipes of the meals of the list, read whole to be cooked without one (below) |
| `src/lib/waiting.ts`, `src/lib/writes.ts` | The commands that can wait for the api: kept on the device in the order they were made, shown as done meanwhile, sent once it answers again (below) |
| `src/lib/timer-alarm.ts`, `src/lib/keep-awake.ts`, `src/lib/countdown.ts` | The ring of a cooking timer handed to the system, the screen kept on, and what is left of a timer counted from the time it rings at |
| `src/lib/recipe-form.ts` | The form a recipe is written with, as it is typed, and the body the api is sent of it |
| `src/lib/picture.ts`, `src/lib/base64.ts` | A picture chosen with the photo picker of the system, and its bytes for the upload |
| `src/lib/changes.ts`, `src/lib/lifecycle.ts` | What a pushed screen tells the tabs it changed, and a container hearing it is back in front |
| `src/lib/lacking.ts` | A recipe written or imported from the form of a dish that lacks it: the screen that makes it leaves it for the form, which stays under it as it was left and picks it when it is back in front |
| `src/lib/session.ts`, `src/lib/secure-store.ts` | The session of the device, kept in the Android Keystore / iOS Keychain |
| `src/lib/device.ts` | What the host says about the device (`lynx.__globalProps`), null-safe |
| `src/assets/fonts/` | The fonts of the design tokens, one static file a weight (SIL OFL): Young Serif Regular for titles, Figtree Regular and SemiBold for text. A build puts them next to the bundles (`dist/fonts`), and each shell gives them to Lynx under the name of their file before a page is shown (`HostFonts`): no stylesheet declares one, no bundle holds one |
| `methods/secure-store/` | `sparkling-secure-store`: a few secrets (the session token) sealed by the Android Keystore or kept in the iOS Keychain, linked into both shells |
| `methods/picture/` | `sparkling-picture`: one picture chosen with the photo picker of the system, handed over as a JPEG small enough to upload; no permission asked |
| `src/lib/web-page.ts`, `methods/web-page/` | `sparkling-web-page`: a page of the web shown to the person in a web view of the platform, and handed over as it is shown once they say so: how a recipe is imported from a site that refuses the api |
| `methods/keep-awake/`, `methods/timer-alarm/` | `sparkling-keep-awake` (screen stays on) and `sparkling-timer-alarm` (a timer rings through AlarmManager / UNUserNotificationCenter, so it survives sleep and process death), linked into both shells for the cooking screen (`src/pages/cook`) |
| `scripts/icons.mjs` | Renders launcher, splash and store icons from `resource/icon.svg` (`npm run icons`) |
| `scripts/timer-sound.mjs` | Renders the timer's bell into `methods/timer-alarm` for both platforms (`npm run sound`) |
| `android/` | Android shell (`app.imkitchen.android`), Kotlin, Gradle 9 / AGP 9, compileSdk 37 |
| `android/methods/` | Build scripts for the published Sparkling method packages (sources stay in `node_modules`) |
| `ios/` | iOS shell (`app.imkitchen.ios`). No Mac in the dev environment: it is only ever built and started by the `Mobile` GitHub workflow (see below) |

### The theme

A stylesheet takes its colours, fonts, sizes of text, distances and corners
from the design tokens, through `var()`, and nothing else:
`src/styles/theme.test.ts` fails on a literal colour, a `font-size` in pixels,
a padding that is not a `--space-*`, a `font-weight` (a heavier text names
`--font-strong`: Lynx takes one font file a weight) or a text that sizes
itself without naming its font (Lynx hands none down from a parent). The
size of a thing (an icon, the height of a button) is its own. The text typed
in an `<input>` is drawn by the host, in the font of the system.

The component gallery (`src/pages/gallery`) shows every component and every
token, in the theme of the system. It is only in a build that asks for it:

```sh
npm run dev                          # has it
IMKITCHEN_DEV_TOOLS=1 npm run build  # has it; a plain build does not
```

Settings → About → Components opens it. A debug build of a shell also opens
any page it is asked for instead of `main`, without a tap:

```sh
adb shell am start -n app.imkitchen.android/.SplashActivity --es page "gallery?section=buttons"
SIMCTL_CHILD_IMKITCHEN_PAGE="gallery?section=buttons" xcrun simctl launch booted app.imkitchen.ios
```

The `ios` job of the Mobile workflow screenshots every section that way, in
light and in dark (`ios-smoke` artifact).

### The Dishes tab

There are four tabs: Kitchen, Dishes, Groceries, Settings. The recipes have
none of their own, since a recipe is there to make a dish: the Dishes tab
(`src/pages/main/Library.tsx`) holds the dishes (`Dishes.tsx`) and, behind a
switch, every recipe (`Recipes.tsx`), both kept as they were left like the
tabs are. One button adds a dish, a recipe or an import. Above the dishes,
the recipes that are in no dish (`Apart.tsx`, `GET /v1/recipes?in_plat=false`)
are each a tap from being one: a generated list draws from the dishes only.

### Adding a screen

A tab is a component rendered by `src/pages/main/App.tsx`, which draws it the
first time it is shown and keeps it: the other tabs are only hidden
(`visibility`, one over the other, so that each stays laid out), and coming
back to one shows it at once with what it had read, what was typed in it and
where it was scrolled to. Each tab scrolls on its own (`TabPage`, or a
`<list>` for the recipes and the dishes, which draws the cards on the screen
only and reads the page that follows as its end comes near) and puts what the
shell hands it (`above`: the tutorial, what is being cooked, what waits, its
title) at its top. A hidden tab asks the api nothing: it takes `active`, and
reads again when it comes in front (`useFront`, `src/lib/lifecycle.ts`), only
what may have changed.

A screen opened on top of the tabs is its own bundle, so it keeps the native back gesture: add
`src/pages/<name>/index.tsx`, declare it in `source.entry` of `app.config.ts`
and in `Bundle` of `src/lib/nav.ts`, then open it with `push('<name>', params)`
and read the parameters with `pageParams()`. Each bundle is its own JS
runtime: nothing in memory survives a push. A screen that writes something a
tab lists leaves a mark (`noteChange`, `src/lib/changes.ts`); the tab reads it
when it is in front again and reads its list again, once: the lists of the
api follow its commands a moment later, so it waits until the mark is 1.5 s
old (`settlesIn`). Without a mark, a tab only reads again what it read more
than a minute ago (`STALE_MS`), and leaves what it shows as it is when the
api says the same.

Wrap every page in `Screen`, take every colour from `src/styles/tokens.css`
and every text from `t()`.

### Cooking

`cook` is the one screen that works without the api, and that tells it
nothing: the recipe is the one the device last read (`keepRecipe`, written by
the `recipe` and `cook` screens each time the api answers), and where the user
is lives in the local store only (`saveCooking`), per recipe, from the moment
the screen opens until the last step is finished or the cooking is stopped.
Closing the screen or the app keeps it: `main` lists what is being cooked
above its tabs. The recipes of the meals of the list are read whole each time
the list is (`src/lib/listed.ts`) and kept for as long as they are on it:
what is planned is cooked without a connection, opened before or not.

A meal of the list is cooked for its servings, as the groceries were bought
for them: the Kitchen tab hands them to `cook` (`servings`). The recipe is
made whole times, as many as feeds them (`feeds`: one for 2 is made twice
for 3, and the screen says it serves 4, one for 4 is made once for 2); the
quantities follow (`takenFor`), and the number of the list is kept with the
cooking, so that it is come back to for as many. Opened from the page of the
recipe, it is cooked for as many as it is written for.

A timer is the time it rings at, not a countdown: the system rings it
(`methods/timer-alarm`), the screen only shows what is left. A timer that
reached its time is left alone, since cancelling its alarm is what silences
the ring; it is cancelled when the user stops it, and with the cooking. What
the device keeps belongs to the user who signed in last (`claimKitchen`): it
stays through a session that ends, and is forgotten when someone else signs in.

### Tutorial

The five steps (a recipe written or imported, a dish composed, the settings
changed, the list filled, an item of the groceries checked) are kept by the
api, so the tutorial is the same on every device and in the web application:
the app keeps nothing of it. `main` shows the step the user is at above every
tab (`src/pages/main/Tutorial.tsx`), with the way to where it is done, and
every step when asked; it is skipped from there, and skipped or started over
from the settings.

No command does a step for its own sake, and the api notes one a moment after
the command that does it. So the tutorial is read again when the tab changes,
once when `main` is back in front, and 1.5 s after any command of `main`
went through (`onCommand` of the client) or after a screen pushed on top
wrote what the step asks for (its mark), once more at 4 s should the api be
late. Once it is skipped or done, nothing is asked as the tabs change or
after a command, and back in front only when it was read over a minute ago. It is kept on the device as the api last said it, so an app started
without a connection shows it where it was; skipped or started over then, it
is so at once and the api is told later (below).

### Without a connection

Every screen shows what the device keeps at once, then what the api answers,
and what the device keeps alone when the api cannot be reached.

- **What was read** (`src/lib/reads.ts`) is kept by resource, as the api said
  it: the first page of the recipes and of the dishes, each dish that was
  opened, the list, the settings, the devices, the tutorial. A recipe is kept
  with what cooks it (`src/lib/cooking.ts`), the groceries with their checks
  (`src/lib/groceries.ts`). A search and the pages that follow take the api.
- **The commands that can wait** (`src/lib/writes.ts`): a meal put on the
  list, taken off or replaced, a dish deleted, how the list is generated, the
  language, the tutorial skipped or started over. `say(write)` sends one at
  once when the api answers; when it cannot be reached the command is kept
  (`src/lib/waiting.ts`), in the order it was made, and what the api last
  said is shown with what waits said over it (`overList`, `overPlats`,
  `overSettings`, `overTutorial`): never by rewriting what was read. The
  shell of `main` sends what waits (`sendWrites`) when it starts, when the
  api answers again, when it is back in front, and every 30 s while offline;
  it says above the tabs how many wait. One the api refuses once it is sent
  is dropped, and what the api said of it is shown until the user has read
  it. A meal is only put on the list later when the api was not reached at
  all (`NetworkError.unreached`): the api gives the entry its id, and one it
  may have taken would be there twice.
- **Everything else cannot wait**, and says so (`error.offline.command`):
  signing in, importing, a picture, writing a recipe or a dish, generating
  the list, the account.

Every bundle is its own JS runtime over the same store, so a key has one
writer: each command waits under a key of its own, that only the bundle which
sends (`main`) empties, and the list of them is only rewritten when a command
is added, by the screen in front. A new command that can wait is a kind of
`Write`, its call in `tell`, what it does to what is kept in `done`, and what
it shows meanwhile in an `over…`.

It all belongs to the user who signed in last (`claimKitchen`): it stays
through a session that ends, the commands that wait included, and is
forgotten when someone else signs in.

### Talking to the api

The app writes nothing itself: everything goes through
`src/lib/api/client.ts`, by the conventions of `api/README.md`, and what it
keeps is what the api said (above).

```ts
const recipe = await read<Recipe>(['recipes', id]);             // GET  /v1/recipes/{id}
const page = await read<Recipes>(['recipes'], { q, after });    // GET  /v1/recipes?q=…
const made = await create<{ id: string }>(['recipes'], body);   // POST /v1/recipes -> 201
await command('PUT', ['recipes', id], body);                    // 204
await upload(['recipes', id, 'image'], bytes, 'image/jpeg');    // 204
```

- Every request carries the token of the session, the language of the
  device (`Accept-Language`) and a `User-Agent` naming the app and the OS.
- A refusal rejects with an `ApiError`: `message` is the api's own sentence,
  already in the user's language, and `field(name)` what it says of one
  field. Show them with `errorMessage(err)` and `fieldMessage(err, name)`;
  the app translates nothing of what the api refuses.
- An api that cannot be reached rejects with a `NetworkError` and raises the
  offline flag (`src/lib/api/reachability.ts`), which the shell shows as a
  banner; any answer lowers it.
- A 401 on a request that carried a token forgets the session: the `main`
  bundle hears of it (`onSessionChange`) and shows the sign-in form. A
  pushed bundle reads the session from the secure store on its first
  request; `main` reads it again each time it comes back in front.

### The language

The app is read in the language the user chose in their settings
(`PUT /v1/settings/language`), on every device they sign in on, and in the
language of the device when they chose none. The api keeps it; the device
keeps what the api said last with the session (`Session.language`), so the
app starts in it, the api reached or not:

- `main` asks for it with the session (`refreshSession`: at start, after a
  sign-in, each time it is back in front) and renders again when it changed.
- Every bundle is its own JS runtime, and reads the session only after its
  first render: `scheme()` hands the language to the container it opens
  (`lang`), which is what `locale()` goes by until then.
- The api words its refusals in it too (`Accept-Language`).

The api the bundles talk to is fixed at build time: `IMKITCHEN_API_URL`,
`http://10.0.2.2:3000` by default (the api of `make dev`, seen from the
Android emulator). Plain http only goes through in an Android debug build.
So is www, whose help the settings show in a web view (`readPage`):
`IMKITCHEN_WWW_URL`, `http://10.0.2.2:3010` by default (`make www.dev`).

Template: `sparkling-app-template` 2.0.1 via `create-sparkling-app` 2.0.1
(`sparkling-app-cli` 2.0.1, Android SDK `com.tiktok.sparkling:sparkling:2.0.1`).
Sparkling is in public beta, so every JS dependency is pinned exactly; bump them
deliberately and re-run `npm run autolink` afterwards.

## CI (and the only iOS build)

`.github/workflows/mobile.yaml` runs typecheck + vitest + bundles on every
change under `mobile/`. The two native builds only run when the workflow is
started by hand (`gh workflow run mobile.yaml --ref <branch>`), since they
take up to 20 minutes (the builds for the stores are another workflow, see
Release): an Android debug APK on Ubuntu, and the iOS simulator
build on a GitHub macOS runner (`pod install`, then `xcodebuild` with code
signing off). The iOS job uploads the `Podfile.lock` it resolved
and the full `xcodebuild` log as the `ios-build` artifact; after a Podfile
change, commit the uploaded lock.

The same job then boots a simulator (an iPhone on the newest iOS runtime the
runner's Xcode ships), installs the app and launches it once in light and
once in dark mode. The step fails if the process is gone 30 s after a launch,
which is how a missing pod, a broken bundle or a QuickJS compile error
surfaces, and if a page reported an error (an exception in `main-thread.js`,
an element the host does not provide): such a page keeps the process alive
and renders nothing. It uploads the `ios-smoke` artifact: `main-light.png`
and `main-dark.png`, `app-light.log` and `app-dark.log` (stdout/stderr),
`system.log` (unified log filtered to the app) and `lynx-errors.log`.

The iOS job caches `ios/Pods` and the derived data under `ios/build`, both
keyed on `Podfile.lock`, and builds arm64 only (the runner's native simulator
architecture). Cold: about 14 min; warm: about 2 min, the app target alone
recompiles. GitHub scopes caches per ref, so a run on a branch only sees the caches saved
on that branch or on the default one.

iOS stays on Lynx 3.6.0: the `Sparkling` 2.0.1 pod depends on
`Lynx/Framework (= 3.6.0)` exactly, which CocoaPods cannot override the way
Gradle lets Android pin a newer engine (`android/gradle/libs.versions.toml`).
Both engines move together again once Sparkling publishes a 2.1 release.

## Develop (Android)

Everything below runs inside the repo's `nix develop` shell, which provides
Node 24, JDK 17, the Android SDK (platforms 34 and 37), the emulator (an
Android 37 image) and `adb`.

```bash
# 1. Emulator (first time: create the AVD)
android-avd-create
android-emulator &

# 2. Build + install the debug app, start the dev server with HMR
cd mobile
npm install
npm run run:android
```

Other commands:

```bash
npm run dev          # Rspeedy dev server only (port 5969)
npm run build        # bundles -> dist/, copied into the native asset folders
npm run typecheck    # tsc --noEmit
npm test             # vitest
npm run format       # prettier
npm run doctor       # environment check (see note below)
npm run icons        # regenerate android/…/mipmap-*, resource/ and the iOS icon (ImageMagick)
cd android && ./gradlew assembleDebug   # debug APK without the CLI
```

## Screens (bundles)

| Bundle | Params | What |
|---|---|---|
| `main` | `tab?` | The sign-in form (sign in, create an account, set a new password for one forgotten) for whoever is not signed in; else the tab shell: Kitchen (the list: generated once confirmed, for so many meals and people, a meal taken off), Recipes, Dishes, Groceries (what the list takes, aisle by aisle for who made aisles of their own, checked in the shop, with or without a connection; the aisles are kept and an item is put in one from the tab itself, `src/pages/main/Aisles.tsx`), Settings (how the list is generated, language, tutorial, name, password, the other devices, sign out); above every tab, the step of the tutorial the user is at |
| `about` | — | Version of the app and what the host reports (platform, language, theme); in a build with the development tools, the way to the gallery |
| `gallery` | `section?` | Development only (below): every component and every token, a section a screen |
| `recipe` | `id` | A recipe, all it says; put on the list for so many people, edit, delete (confirmed) |
| `recipe-edit` | `id?` | The form a recipe is written with: a new one without `id`, the recipe rewritten with it. Ingredients and steps are rows; the picture is chosen with the system picker and sent once the recipe is written |
| `recipe-import` | `url?` | The address of a page that holds a recipe; the api fetches and reads it. A page the api cannot fetch is opened here for the person, and sent as they are shown it (below). With `url` (a page shared to the app), it is imported at once |
| `dish` | `id` | A dish: its name and the recipes it is composed of, each opened on its own screen; put on the list for so many people, edit, delete (confirmed) |
| `dish-edit` | `id?` | The form a dish is composed with: its name, and recipes of the user picked with a tap, in the order they are served |
| `meal-pick` | `entry?`, `servings?`, `title?` | Where a meal of the list is picked by hand among the dishes and the recipes of the user, for so many people: one more on the list without `entry`, in the place of the entry `entry` with it |

### Importing from a site that refuses the api

Some sites only answer the browsers of people: they answer the api `403`,
or a check that a person is there, and the import is refused with
`page_unreachable`. The api does not try to pass for a person. The import
screen then offers to open the page here: `showPage` (`src/lib/web-page.ts`,
`methods/web-page`) shows it in a web view of the platform (`WebView`,
`WKWebView`), fetched by the device of the person, who passes what the site
asks and taps Import. The page as it is shown then goes to the api as
`html`, next to the address it is shown at, and the api reads the recipe on
it without fetching anything (`POST /v1/recipes/import`).

- What is sent is held to the api's bound (`PAGE_MAX_BYTES`, 4 MiB of
  UTF-8): a heavier page never crosses the bridge, and the screen says so.
- A site the api reads on its own never opens the web view.
- On Android a page shared to imkitchen from a browser (the share sheet,
  `ShareActivity`) opens the import screen on its address, in the task of
  the app, which starts under it when it was not running. iOS has no such
  entry: an app is only in the share sheet there through a share extension,
  a target of its own, which the shell does not have.
- A check that a person is there cannot be passed for them: on the emulator
  Cloudflare asks for it, and the flow is tested there with a page served
  from the machine (`http://10.0.2.2:<port>/…`, which the api cannot fetch
  and the web view can). A headless emulator needs `-feature -Vulkan`, or
  it dies when the web view first draws.

### Known quirks

- `@rsbuild/core` is a direct devDependency only because `@lynx-js/qrcode-rsbuild-plugin`
  imports it while declaring it an optional peer; without a hoisted copy
  `npm run build` fails with `ERR_MODULE_NOT_FOUND`.
- `sparkling doctor` reports "Java is not installed" even though JDK 17 is on
  the PATH: it only reads `java -version` from stdout, while the JDK prints to
  stderr. Gradle builds work; ignore that line.
- The `--namespace` flag of `create-sparkling-app` 2.0.1 is ignored; the
  package was renamed by hand to `app.imkitchen.android` (Kotlin package,
  Gradle `namespace`/`applicationId`, manifest, `app.config.ts`); the iOS
  shell uses `app.imkitchen.ios` (`app.config.ts`, Xcode project, autolink).
- Lynx `fetch` has no cookie jar, does not follow redirects and has no
  `FormData`/`Blob`: the app talks to the api with a token and JSON bodies.
  It does take an `ArrayBuffer` as a body, which is how a picture is sent;
  the runtime has no `atob`, hence `src/lib/base64.ts`.
- The Lynx `clearTimeout` throws when handed more than the timer:
  `timers.forEach(clearTimeout)` passes the index and the array too. Wrap it.
- Sparkling (Android) tells a page it is back in front with its own
  `viewAppeared` global event; Lynx's `onShow` never comes. `useShown`
  listens to both, and to `onEnterForeground`: several may tell of the same
  return, which is said once (those within a second of the first are it).
- A tab hidden with `display: none` is laid out anew when it is shown again,
  and a `<list>` then scrolls to about where it was, not where it was:
  `visibility: hidden` on tabs laid one over the other keeps it to the
  pixel, takes no touch and is not read by TalkBack.
- In vitest a `<list>` draws no item until asked: `find` of
  `src/test/screen.ts` draws them all (`drawLists`), and `scrollToEnd` says
  its end was reached.
- A keyboard's confirm may fire twice in a row (a hardware Enter does), before
  the page has rendered again: what must not be sent twice is guarded by a
  ref, not by state.
- The bundled Lynx has no `<input>`: both hosts provide it
  (`LynxInputComponent.kt`, `LynxInput.m`), with the same props: `type`
  (`password` masks, `email`, `url`, `number` and `digit` pick the keyboard), `maxlength`,
  `confirm-type` and the `input` / `confirm` events. It defaults to
  `maxlength=140`; always set it explicitly, and keep it uncontrolled
  (initial value only): echoing every keystroke back through `value` races
  the native cursor.
- `LynxInputComponent` has no generated props setter (the Lynx annotation
  processor is not part of the build), so Lynx sets its props by reflection.
  A debug build refuses that unless told otherwise and leaves every
  `<input>` out of the page: `SparklingApplication` calls
  `LynxEnv.setCheckPropsSetter(false)`.
- `multiline` (a wrapping text area) only exists in the Android input; on
  iOS a long text is typed on one scrolling line (`TextField` only passes
  the prop on Android).
- `sparkling-storage` writes SharedPreferences / UserDefaults in the clear:
  nothing that signs a user in goes there, see `methods/secure-store`.
- The iOS shell has no App Transport Security exception: a simulator build
  only reaches an api served over https.
- Sparkling 2.0.1 (iOS) builds the global props but never hands them to the
  Lynx view, so a page finds `lynx.__globalProps` null and one that reads a
  field of it throws before its first render. The host injects what the pages
  read (`HostGlobalProps` in `SparklingSwiftVC.swift`, fixed upstream in
  2.1); pages go through `hostProps()` (`src/lib/device.ts`) all the same.
  A new field of `GlobalProps` (`src/typing.d.ts`) must be added there too.
- Sparkling 2.0.1 (iOS) does not compile with Xcode 26.4 and later, which
  the App Store asks for: it names the services it starts with in a section
  of its binary, from Swift, in a way that compiler refuses. The `Podfile`
  rewrites those two declarations in Objective-C after `pod install`
  (`post_install`), and fails if the pod is no longer written as 2.0.1 is;
  fixed upstream in 2.1.
- Sparkling 2.0.1 (iOS) only loads the images that are files of the app
  bundle. `HostImageFetcher.swift` loads the ones inlined in a Lynx bundle
  (`data:`, the tab icons) and the ones behind a URL.
- On iOS the container fills the screen and the page pads its own edges
  (`insets()`, applied by `Screen` and `BottomTabs`); on Android the
  container sits between the system bars and the insets are 0. From
  Android 15 on the system no longer holds it there for an app that targets
  it (`targetSdk` 36, what Google Play asks): `BetweenTheSystemBars`
  (`SparklingApplication.kt`) pads the content of every activity by the
  bars and by the keyboard, over the ground of the design, and sets the
  icons of the bars for the theme. It only shows on an emulator of Android
  15 or later, which is why the one of the nix shell is on API 37.
- A page takes the theme when its container opens. Android recreates the
  container when the system setting changes; on iOS an open page keeps its
  theme until it is opened again.
- Sparkling 2.0.1 (Android) never delivers custom scheme query params to the
  page: `lynx.__globalProps.queryItems` only holds `containerInitTime`. The
  host router (`SparklingHostRouterDepend.kt`) injects them as
  `__globalProps.pageQuery` through the container's `RuntimeInfo`.
- `sparkling-storage` declares `project(":sparkling-method")`; the shim module
  `android/sparkling-method` re-exports the Maven artifact. Keep it outside
  the autolink block of `settings.gradle.kts`.
- The published method packages (`sparkling-navigation`, `-storage`) ship AGP 7 / Kotlin 1.8 build scripts (`kotlinOptions`, compileSdk 34, the
  Kotlin Gradle plugin AGP 9 rejects). `settings.gradle.kts` points those
  projects at `android/methods/<name>/build.gradle.kts` instead, which compile
  the sources from `node_modules`; keep their dependency lists in sync when
  bumping Sparkling.
- Every autolinked method package must also be registered in
  `SparklingApplication.kt` (`registerIDLMethod`); autolink only writes the
  registry file.
- `sparkling-method-cli codegen` 2.0.1 emits broken TypeScript and Swift;
  `methods/keep-awake` keeps only its Kotlin abstract class and hand-writes
  the rest.
- `methods/timer-alarm` rings through the OS: Android's exact-alarm
  permission is `SCHEDULE_EXACT_ALARM`, which the person gives in the
  settings of the system from Android 14 on (`USE_EXACT_ALARM`, given at
  once, is kept by Google Play for alarm clocks, timers and calendars).
  Until they do a timer may ring late: the cooking screen says so under the
  timer, with a button to the setting, and sets the alarm again when they
  come back. Both platforms ask for notification permission on the first
  start of a timer.
- `SplashActivity` is `singleTask` and finishes itself, so an icon or
  notification tap while the app runs recreates it on top of the live
  containers: it leaves at once when the task already exists. A
  `SparklingActivity` recreated after the process was killed has lost its
  context (the transfer station is in memory) and would show an empty
  "Sparkling Page"; `SparklingApplication` restarts from the splash instead.

## Release

A version tag (`v2.1.0`, which the Release workflow pushes) builds the app
for the two stores and sends it to them: `.github/workflows/mobile-store.yaml`.
Nothing it sends is in front of the public: the Android bundle goes to the
internal testing track of Google Play, the iOS archive to App Store Connect,
where it is a TestFlight build. Someone promotes them from the console of
each store.

Run by hand on any branch (`gh workflow run mobile-store.yaml --ref <branch>`),
it builds the same and sends nothing: the bundle, the APK and the ipa are
artifacts of the run. Without the secrets of a store its job still builds,
unsigned, and stops there.

### Version

Nothing in the repository is edited for a release:

- the **version** is the tag: `v2.1.0-alpha.3` is `2.1.0-alpha.3` on the
  about screen and on Google Play (`versionName`), and `2.1.0` on the App
  Store, which takes three numbers and no more; a run by hand has the
  version of the last tag before it;
- the **build number** (`versionCode`, `CFBundleVersion`) is the count of
  commits the build is made of (`git rev-list --count HEAD`): it only grows
  from a release to the next, which both stores ask for, and a build is found
  again from it.

The workflow hands them over as `IMKITCHEN_VERSION` and
`IMKITCHEN_VERSION_CODE` (`app.config.ts`, `android/app/build.gradle.kts`)
and as `MARKETING_VERSION` / `CURRENT_PROJECT_VERSION` to `xcodebuild`. A
build that is told nothing is `2.0.0` (1).

The app talks to `https://api.imkitchen.app` and shows the help of
`https://about.imkitchen.app`; the repository variables `MOBILE_API_URL` and
`MOBILE_WWW_URL` name others.

### Google Play

The app is `app.imkitchen.android`. Google signs what users install (Play App
Signing); the workflow signs the bundle with the **upload key**, which is
made once and kept outside the repository:

```sh
keytool -genkeypair -v -keystore upload.jks -alias upload \
  -keyalg RSA -keysize 2048 -validity 10000
```

| Secret | What |
|---|---|
| `ANDROID_KEYSTORE` | The keystore, `base64 -w0 upload.jks` |
| `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | Its passwords and the alias of the key |
| `GOOGLE_PLAY_SERVICE_ACCOUNT` | The JSON key of a Google Cloud service account, invited in the Play Console (Users and permissions) with the right to release the app to testing tracks |

The variables `GOOGLE_PLAY_TRACK` (`internal` by default) and
`GOOGLE_PLAY_STATUS` (`completed` by default) say where a build goes.

Done once, by hand, in the Play Console:

1. Create the app, and upload a first bundle to the internal track by hand
   (the `android-release` artifact of a run): the API only takes a bundle
   for a package the console has already seen.
2. Set `GOOGLE_PLAY_STATUS` to `draft` until the app has passed its first
   review: Google Play refuses a release that is not a draft before that.
3. Fill what the console asks before a review: the listing (texts,
   screenshots, the icon, `resource/app_icon.png`), the privacy policy
   (`/privacy` on www), the data safety form (an account: e-mail and name;
   what the user writes: recipes, pictures; nothing shared, nothing to
   follow anyone), the address where an account is deleted
   (`/en/help#account` on www, which says how: the settings of the app or
   of the web application), the content rating and a test account for the
   reviewers. The app links to the privacy policy and to the terms itself,
   under its sign-in form and in its settings, as the store asks.

Locally, the same bundle with the same four values as Gradle properties in
`~/.gradle/gradle.properties` (`imkitchen.keystore`,
`imkitchen.keystore.password`, `imkitchen.key.alias`,
`imkitchen.key.password`) or as the `IMKITCHEN_*` variables the workflow
sets:

```sh
IMKITCHEN_API_URL=https://api.imkitchen.app IMKITCHEN_WWW_URL=https://about.imkitchen.app npm run build
(cd android && ./gradlew bundleRelease assembleRelease)
```

Set none of them and the release build stays unsigned rather than falling
back to a key nobody chose, so nothing ships under the wrong identity by
accident. To install a release build without the upload key, pass the debug
keystore on the command line; never for distribution:

```sh
./gradlew assembleRelease \
  -Pimkitchen.keystore="$HOME/.android/debug.keystore" \
  -Pimkitchen.keystore.password=android \
  -Pimkitchen.key.alias=androiddebugkey -Pimkitchen.key.password=android
```

### App Store

The app is `app.imkitchen.ios`, of the team the Xcode project names
(`DEVELOPMENT_TEAM`), for the iPhone and the iPad. No certificate and no profile is
kept anywhere: the archive is built unsigned, then signed as it is exported
with the distribution certificate App Store Connect keeps for the team
(`xcodebuild -exportArchive -allowProvisioningUpdates`), which the key of its
API gives the right to.

| Secret | What |
|---|---|
| `APP_STORE_CONNECT_KEY` | The content of the `.p8` key of the App Store Connect API (Users and Access → Integrations), of a key with the Admin role: a lesser one cannot sign |
| `APP_STORE_CONNECT_KEY_ID`, `APP_STORE_CONNECT_ISSUER_ID` | Its id, and the issuer id shown above the keys |

Done once, by hand: register the identifier `app.imkitchen.ios`
(Certificates, Identifiers & Profiles), create the app in App Store Connect,
then fill what a review asks: the listing and its screenshots (iPhone and
iPad), the privacy
answers (the same as `ios/SparklingGo/SparklingGo/PrivacyInfo.xcprivacy`,
which says them in the app), the age rating and a test account for the
reviewers. A build that was sent appears under TestFlight a few minutes
later.

### Links on www

www shows a link to each store once it is told where the listing is
(`app.google_play`, `app.app_store` in its configuration, `www/README.md`):
set them when the listings are live.
