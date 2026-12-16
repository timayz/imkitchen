# sparkling-web-page

Custom Sparkling Method: a page of the web is shown to the person, who says
when it is the one to take (see also `../picture`, `../secure-store`,
`../keep-awake` and `../timer-alarm`). The app imports a recipe with it from
a site that refuses the api (`src/lib/web-page.ts`).

Some sites only answer the browsers of people: they answer the api `403`,
or a check that a person is there. The web view is a browser of the person,
on their device and from their address: the page is fetched there, they pass
what the site asks, and the page they are then shown is handed to the app,
which sends it to the api in place of an address to fetch.

`WebPage.open({url, doneLabel, cancelLabel, hint, maxBytes})` shows the page
at `url` (http or https) under a bar that names its site and holds two
buttons. It answers:

- `taken = false` when the person left (`cancelLabel`, or back out of the
  first page);
- `taken = true` with `html` (what `document.documentElement.outerHTML` says
  at that moment) and `url` (the address the page is shown at: the one asked
  for may have led elsewhere) when they tapped `doneLabel`;
- `taken = true` with `tooLarge = true` and no page when it weighs more than
  `maxBytes` of UTF-8: a page that heavy does not cross the bridge.

An empty `doneLabel` shows a page to read, with no button to take it: the
help of imkitchen, which is a page of www (`readPage` in
`src/lib/web-page.ts`). It answers `taken = false` once the person left.

`WebPage.picture({url, maxBytes})` fetches a picture. A site that refuses
its pages to the api refuses its pictures too, and some refuse only those:
the import then names the pictures it could not have, and the app fetches
them here, as a browser of the person, with the cookies of the one they
passed the checks in when there were any. A web view nobody sees
holds an empty page of ours said to be at the site of the picture, whose one
script asks for it: a request of the site to itself, where nothing of the
site is run. It answers `had = true` with `base64` and `mimeType`, or
`had = false` when the site did not give it within 20 s or when it weighs
more than `maxBytes`: a recipe goes without.

The texts are the caller's, so they are translated where the others are.
Links that leave the web (`tel:`, `intent:`, another app) go nowhere.

- Android: `WebPageActivity`, an activity of the package around a `WebView`,
  with scripts, DOM storage and the cookies of framed sites on: the checks
  need them; `PictureFetch` for a picture. The methods are registered in
  `SparklingApplication.kt`.
- iOS: a `WKWebView` in a view controller presented over the page that
  asked, and one nobody sees for a picture (iOS 14, nothing before).
  Auto-registered (direct `PipeMethod` subclasses); pod
  `ios/Sparkling-WebPage.podspec`. Built by the `Mobile` workflow only.

Linked into the app with `npm install ./methods/web-page` + `npm run autolink`.
