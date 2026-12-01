// The groceries (`groceries.rs`): an item is checked, and unchecked, without
// the page being read again.
//
// Each item is a form that posts to its page. Here the item is shown as it
// was just said at once, and said behind the page, which is not rendered
// for it: one that was not done is shown as it was again, and the page
// says so. Every sentence
// shown is the page's: nothing is worded here.
(() => {
  const root = document.querySelector("[data-groceries]");
  if (!root) return;

  const count = root.querySelector("[data-groceries-checked]");
  const failed = root.querySelector("[data-groceries-failed]");
  // How far along the shop is, and that everything is in the basket.
  const meter = root.querySelector("[data-groceries-meter]");
  const done = root.querySelector("[data-groceries-done]");
  const items = root.querySelectorAll("[data-item]").length;
  // The tutorial, when the groceries are the step it is at: the last one,
  // done by the first item said, and the tutorial with it.
  const tutorial = document.querySelector('[data-tutorial-banner="groceries"]');

  const show = (item) => {
    item.li.dataset.checked = String(item.wanted);
    item.button.setAttribute("aria-checked", String(item.wanted));
    // What the form does next, were it posted without this script.
    item.form.action = item.wanted ? item.form.dataset.uncheck : item.form.dataset.check;
    const checked = root.querySelectorAll('[data-item][data-checked="true"]').length;
    if (count) count.textContent = String(checked);
    if (meter) meter.value = checked;
    if (done) done.hidden = checked < items;
  };

  // Says `checked` of `item`, and answers whether it was done. What is
  // asked answers without a page: the item is put at its address, or
  // deleted from it. Sent anywhere else, the session ended: that is for the
  // browser itself to follow.
  const say = async (item, checked) => {
    try {
      const response = await fetch(item.form.dataset.check, {
        method: checked ? "PUT" : "DELETE",
        credentials: "same-origin",
        redirect: "manual",
        // Sent to its end, were the page left meanwhile.
        keepalive: true,
      });
      if (response.type === "opaqueredirect") {
        location.reload();
        return true;
      }
      if (response.status === 409) {
        // The list changed: its groceries as they now stand.
        location.replace(root.dataset.changedAt);
        return true;
      }
      return response.ok;
    } catch {
      return false;
    }
  };

  // Sends what is wanted of `item` until its page knows it: one command at
  // a time, and none for what was said and unsaid meanwhile.
  // What the service worker keeps of the page for when the network is
  // away is read again once the checks are said: a moment after the last.
  let kept = 0;
  const keep = () => {
    clearTimeout(kept);
    kept = setTimeout(() => {
      const worker = navigator.serviceWorker && navigator.serviceWorker.controller;
      if (worker) worker.postMessage({ keep: [location.pathname] });
    }, 2000);
  };

  const settle = async (item) => {
    if (item.busy) return;
    item.busy = true;
    while (item.said !== item.wanted) {
      const wanted = item.wanted;
      if (await say(item, wanted)) {
        item.said = wanted;
        failed.hidden = true;
        if (tutorial) tutorial.hidden = true;
        keep();
      } else {
        item.wanted = item.said;
        show(item);
        failed.hidden = false;
      }
    }
    item.busy = false;
  };

  for (const li of root.querySelectorAll("[data-item]")) {
    const form = li.querySelector("form");
    const button = form.querySelector("[role=checkbox]");
    const checked = li.dataset.checked === "true";
    const item = { li, form, button, said: checked, wanted: checked, busy: false };
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      item.wanted = !item.wanted;
      show(item);
      settle(item);
    });
  }
})();
