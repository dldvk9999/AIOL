// `aiol ui tree`: put first in the app's page so the tree knows when the app is idle (no
// timers or fetches pending, no DOM change) and what went wrong (errors, panics).
(() => {
  const st = (window.__aiolTreeHook = { timers: new Set(), busy: 0, changed: 0, errors: [] });
  const setT = window.setTimeout.bind(window), clearT = window.clearTimeout.bind(window);
  window.setTimeout = (f, ms, ...a) => {
    const id = setT(() => { st.timers.delete(id); if (typeof f === "function") f(...a); }, ms);
    st.timers.add(id);
    return id;
  };
  window.clearTimeout = (id) => { st.timers.delete(id); clearT(id); };
  if (window.fetch) {
    const f0 = window.fetch.bind(window);
    window.fetch = (...a) => { st.busy++; return f0(...a).finally(() => { st.busy--; st.changed = performance.now(); }); };
  }
  const e0 = console.error.bind(console);
  console.error = (...a) => { st.errors.push(a.map(String).join(" ")); e0(...a); };
  window.addEventListener("error", (e) => st.errors.push(String(e.message)));
  window.addEventListener("unhandledrejection", (e) => st.errors.push("unhandled rejection: " + String((e.reason && e.reason.message) || e.reason)));
  new MutationObserver(() => { st.changed = performance.now(); })
    .observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true });
})();
