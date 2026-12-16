// Registers the service worker of app (`data-worker`, on the tag of this
// script), which keeps what is read for when the network is away, and
// tells it what goes with the page being read: the pages its links marked
// `data-offline` lead to. A recipe is cooked without network once its page
// was read.
(() => {
  if (!("serviceWorker" in navigator)) return;
  const worker = document.currentScript.dataset.worker;
  // The first page is read before the worker is there to keep it.
  const first = !navigator.serviceWorker.controller;

  navigator.serviceWorker.register(worker, { scope: "/" }).catch(() => {});
  navigator.serviceWorker.ready
    .then((registration) => {
      const keep = [...document.querySelectorAll("a[data-offline]")].map((link) => link.href);
      if (first) keep.push(location.href);
      if (keep.length > 0 && registration.active) registration.active.postMessage({ keep });
    })
    .catch(() => {});
})();
