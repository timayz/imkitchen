// The kitchen (`kitchen.rs`): a meal whose recipe is being cooked is told
// from the others, with the timer that ends next and the way back to the
// step it was left at.
//
// What is being cooked is what the cooking screen keeps in this browser
// (`recipes/cook.js`), under the id of the recipe: nothing is asked of
// anyone. Every sentence shown is the page's: nothing is worded here.
(() => {
  const meals = [...document.querySelectorAll("[data-entry]")];
  if (meals.length === 0) return;

  // What the cooking screen keeps of the recipe `id`, when it is cooked.
  const kept = (id) => {
    try {
      const state = JSON.parse(localStorage.getItem(`imkitchen:cook:${id}`) || "null");
      if (!state || !Number.isInteger(state.step)) return null;
      const timers = Object.values(state.timers || {}).filter(
        (timer) => timer && Number.isFinite(timer.at),
      );
      return { step: state.step, timers };
    } catch {
      // Nothing is kept where the browser keeps nothing.
      return null;
    }
  };

  const left = (seconds) => {
    const two = (n) => String(n).padStart(2, "0");
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    const rest = `${two(minutes)}:${two(seconds % 60)}`;
    return hours > 0 ? `${hours}:${rest}` : rest;
  };

  const show = () => {
    const now = Date.now();
    for (const meal of meals) {
      const backs = [...meal.querySelectorAll("[data-kitchen-cooked]")];
      const cooked = backs.map((back) => [back, kept(back.dataset.kitchenCooked)]);
      const cooking = cooked.some(([, state]) => state !== null);
      // The way back to each recipe that is cooked, at the step it is at.
      for (const [back, state] of cooked) {
        back.hidden = state === null;
        if (state !== null) back.textContent = back.dataset.label.replace("{n}", state.step + 1);
      }
      meal.toggleAttribute("data-cooking", cooking);
      const chip = meal.querySelector("[data-kitchen-cooking]");
      if (chip) chip.hidden = !cooking;
      const cook = meal.querySelector('[data-action="cook"]');
      if (cook) cook.hidden = cooking;

      // The timer that ends next; one that is over when none runs.
      const timers = cooked.flatMap(([, state]) => (state === null ? [] : state.timers));
      const running = timers.filter((timer) => timer.at > now).sort((a, b) => a.at - b.at);
      const timer = meal.querySelector("[data-kitchen-timer]");
      if (!timer) continue;
      timer.hidden = timers.length === 0;
      const over = running.length === 0;
      timer.dataset.state = over ? "over" : "running";
      timer.querySelector("[data-kitchen-left]").hidden = over;
      timer.querySelector("[data-kitchen-over]").hidden = !over;
      if (!over) {
        timer.querySelector("[data-kitchen-left]").textContent = left(
          Math.ceil((running[0].at - now) / 1000),
        );
      }
    }
  };

  show();
  setInterval(show, 1000);
  // The cooking may have been finished on another tab, or on this one a
  // step back in the history.
  window.addEventListener("storage", show);
  window.addEventListener("pageshow", show);
})();
