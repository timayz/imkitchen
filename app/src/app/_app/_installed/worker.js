// The service worker of app: what was read once is read again while the
// network is away. `APP` is written above this by the route that serves it
// (`_installed.rs`): what the worker is told of app.
//
// What it keeps:
//
//   assets    the stylesheet, the scripts, the fonts and the icons, kept
//             when it is installed, and the page shown without a copy.
//             Their names change with what they hold: never asked again.
//   pages     the pages of who is signed in, as app last answered them.
//             app is asked first; its copy is for when it does not answer.
//   pictures  the pictures of the recipes, as they are shown: not asked
//             again either.
//   reader    whose pages they are.
//
// All of it is one user's. It is dropped when they sign out, when a page
// comes back that is nobody's (the session ended: the main domain is www's
// again) and when a page is someone else's.

const ASSETS = "assets";
const PAGES = "pages";
const PICTURES = "pictures";
const READER = "reader";

// The most pages and pictures kept: the oldest go first.
const MOST_PAGES = 200;
const MOST_PICTURES = 400;

const here = (address) => new URL(address, self.location).href;
const OFFLINE = here(APP.offline);

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(ASSETS);
      const held = new Set((await cache.keys()).map((request) => request.url));
      await Promise.all(
        APP.assets.map(here).map(async (address) => {
          if (held.has(address)) return;
          const response = await fetch(address);
          if (!response.ok) throw new Error(`${address}: ${response.status}`);
          await cache.put(address, response);
        }),
      );
      // The page shown without a copy has one address whatever it says:
      // read again with each release (`APP.release`).
      const offline = await fetch(OFFLINE, { cache: "reload" });
      if (!offline.ok) throw new Error(`${OFFLINE}: ${offline.status}`);
      await cache.put(OFFLINE, offline);
      await self.skipWaiting();
    })(),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      // The assets of a release before this one.
      const cache = await caches.open(ASSETS);
      const wanted = new Set([...APP.assets.map(here), OFFLINE]);
      for (const request of await cache.keys()) {
        if (!wanted.has(request.url)) await cache.delete(request);
      }
      await self.clients.claim();
    })(),
  );
});

// Drops everything that is kept and leaves the browser: nobody is signed
// in. The pages of whoever signs in next register a worker again.
const leave = async () => {
  for (const name of await caches.keys()) await caches.delete(name);
  await self.registration.unregister();
};

// Keeps no more than `most` of `cache`: the oldest go first.
const trim = async (cache, most) => {
  const keys = await cache.keys();
  for (const request of keys.slice(0, Math.max(keys.length - most, 0))) {
    await cache.delete(request);
  }
};

// Notes that the pages are `reader`'s: what was kept of anyone else is
// dropped first.
const read_by = async (reader) => {
  const cache = await caches.open(READER);
  const kept = await cache.match(READER);
  if (kept && (await kept.text()) === reader) return;
  await caches.delete(PAGES);
  await caches.delete(PICTURES);
  await cache.put(READER, new Response(reader));
};

// Keeps what app answered at `address`, a page of `reader`'s: the page
// when there is one, nothing any more when there is none.
const keep = async (address, response, reader) => {
  await read_by(reader);
  const cache = await caches.open(PAGES);
  if (response.status === 200) {
    await cache.put(address, response);
    await trim(cache, MOST_PAGES);
  } else if (response.status === 404) {
    await cache.delete(address);
  }
};

const kept = async (address) => (await caches.open(PAGES)).match(address);

const offline = async () => (await caches.match(OFFLINE)) || Response.error();

const html = (response) => (response.headers.get("Content-Type") || "").startsWith("text/html");

// A page: app is asked, and what it answers is kept. When it does not
// answer, or the gateway answers that it is away, the copy is shown, and
// the page that says there is none without one.
const page = async (event) => {
  const { request } = event;
  const reading = request.method === "GET";
  const signing_out = !reading && new URL(request.url).pathname === APP.sign_out;
  if (signing_out) event.waitUntil(leave());

  let response;
  try {
    response = await fetch(request);
  } catch {
    return (reading && (await kept(request.url))) || offline();
  }
  // The browser follows it, and asks for the page it leads to.
  if (response.type === "opaqueredirect") return response;
  if (response.status >= 500) {
    return (reading && (await kept(request.url))) || response;
  }
  const reader = response.headers.get(APP.reader);
  if (reader) {
    if (reading) event.waitUntil(keep(request.url, response.clone(), reader));
  } else if (html(response) && !signing_out) {
    // A page of www, or one of a visitor: the session ended.
    event.waitUntil(leave());
  }
  return response;
};

// An asset: the copy, and app only without one.
const asset = async (request) => {
  const cache = await caches.open(ASSETS);
  const held = await cache.match(request.url);
  if (held) return held;
  const response = await fetch(request);
  if (response.ok) await cache.put(request.url, response.clone());
  return response;
};

// A picture: the copy, and the api only without one. One the api serves
// from another origin is not kept: the worker cannot tell what it holds.
const picture = async (request) => {
  const cache = await caches.open(PICTURES);
  const held = await cache.match(request.url);
  if (held) return held;
  const response = await fetch(request);
  if (response.ok) {
    await cache.put(request.url, response.clone());
    await trim(cache, MOST_PICTURES);
  }
  return response;
};

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.mode === "navigate") {
    // What is under `/_app` is no page of anyone's.
    const ours = url.origin === self.location.origin && !url.pathname.startsWith("/_app/");
    if (ours) event.respondWith(page(event));
    return;
  }
  if (request.method !== "GET") return;
  if (url.href.startsWith(here(APP.assets_at))) {
    event.respondWith(asset(request));
  } else if (url.href.startsWith(APP.pictures)) {
    event.respondWith(picture(request));
  }
});

// The pictures a page shows, as the addresses its `<img>` name.
const pictures_of = (page) =>
  [...page.matchAll(/<img\b[^>]*?\bsrc="([^"]+)"/g)]
    .map(([, src]) => here(src.replaceAll("&amp;", "&")))
    .filter((src) => src.startsWith(APP.pictures));

// Reads the page at `address` ahead of its reader, and keeps it with its
// pictures: what a page says goes with it (`keep.js`).
const ahead = async (address) => {
  const url = new URL(address, self.location);
  if (url.origin !== self.location.origin) return;
  let response;
  try {
    response = await fetch(url, { credentials: "same-origin", redirect: "manual" });
  } catch {
    return;
  }
  const reader = response.headers.get(APP.reader);
  if (!reader) return;
  const shown = response.status === 200 ? await response.clone().text() : "";
  await keep(url.href, response, reader);
  await Promise.all(
    pictures_of(shown).map((src) => picture(new Request(src, { mode: "no-cors" })).catch(() => {})),
  );
};

self.addEventListener("message", (event) => {
  const addresses = event.data && event.data.keep;
  if (!Array.isArray(addresses)) return;
  event.waitUntil(Promise.all(addresses.map(ahead)));
});
