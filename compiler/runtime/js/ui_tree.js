// `aiol ui tree`: runs in a host page around the app's iframe (the CLI serves both). Waits
// until the app is idle, runs the steps (click, type, submit, wait, back, offline, hold, online), then writes the
// widget tree with boxes, layout warnings and errors as JSON into
// <script id="aiol-ui-tree"> for the CLI to read from the page the browser dumps.
(() => {
  const cfg = window.__aiolTreeConfig || { steps: [] };
  const frame = document.getElementById("app");
  const out = { size: [frame.width | 0, frame.height | 0], steps: [], nodes: [], warnings: [], errors: [], output: "", idle: true };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  // ------------------------------------------------------------------ idle
  async function settle(win) {
    const start = performance.now();
    for (;;) {
      await sleep(20);
      const h = win.__aiolTreeHook;
      if (!h) return true;
      if (h.timers.size === 0 && h.busy === 0 && win.performance.now() - h.changed >= 50) return true;
      if (performance.now() - start > 5000) return false;
    }
  }

  // ------------------------------------------------------------------ widgets
  const clean = (s) => (s || "").replace(/\s+/g, " ").trim();
  // A widget's text as the page shows it: runs of spaces stay where its CSS keeps them.
  const shown = (el) => {
    const ws = el.ownerDocument.defaultView.getComputedStyle(el).whiteSpace;
    return /^(pre|pre-wrap|break-spaces)$/.test(ws) ? (el.textContent || "") : clean(el.textContent);
  };
  function kindOf(el) {
    const c = el.classList;
    if (c.contains("aiol-scroll")) return "Scroll";
    if (c.contains("aiol-col")) return "Column";
    if (c.contains("aiol-row")) return "Row";
    if (c.contains("aiol-text")) return "Text";
    if (c.contains("aiol-button")) return "Button";
    if (c.contains("aiol-field")) return "TextField";
    if (c.contains("aiol-check")) return "Checkbox";
    if (c.contains("aiol-seg")) return "SegmentedControl";
    if (c.contains("aiol-spacer")) return "Spacer";
    if (c.contains("aiol-divider")) return "Divider";
    if (c.contains("aiol-spinner")) return "Spinner";
    if (c.contains("aiol-image")) return "Image";
    // Any other page: plain HTML controls and text.
    const tag = el.tagName;
    if (tag === "BUTTON") return "Button";
    if (tag === "INPUT" && el.type === "checkbox") return "Checkbox";
    if (tag === "INPUT" || tag === "TEXTAREA") return "TextField";
    if (tag === "SELECT") return "SegmentedControl";
    if (tag === "IMG") return "Image";
    if (tag === "HR") return "Divider";
    if (tag === "SCRIPT" || tag === "STYLE" || tag === "TEMPLATE") return null;
    if (el.children.length === 0 && clean(el.textContent)) return "Text";
    return null;
  }
  const CONTAINERS = new Set(["Column", "Row", "Scroll"]);
  function visible(el) {
    const win = el.ownerDocument.defaultView;
    if (el.hidden) return false;
    const s = win.getComputedStyle(el);
    return s.display !== "none" && s.visibility !== "hidden";
  }
  function box(el) {
    const win = el.ownerDocument.defaultView;
    const r = el.getBoundingClientRect();
    return [Math.round(r.left + win.scrollX), Math.round(r.top + win.scrollY), Math.round(r.width), Math.round(r.height)];
  }
  function describe(el, w) {
    const n = { w, box: box(el) };
    const d = el.dataset || {};
    switch (w) {
      case "Text":
        n.text = shown(el);
        if (d.style && d.style !== "body") n.style = d.style;
        if (d.color && d.color !== "default") n.color = d.color;
        if (el.classList.contains("aiol-strike")) n.strike = true;
        break;
      case "Button":
        n.text = clean(el.textContent);
        if (d.style && d.style !== "default") n.style = d.style;
        if (el.disabled) n.disabled = true;
        break;
      case "TextField":
        n.value = el.value;
        if (el.placeholder) n.placeholder = el.placeholder;
        if (el.disabled) n.disabled = true;
        break;
      case "Checkbox": {
        const input = el.tagName === "INPUT" ? el : el.querySelector("input");
        n.checked = !!(input && input.checked);
        const label = el.tagName === "INPUT" ? "" : clean(Array.from(el.querySelectorAll("span")).filter(visible).map((s) => s.textContent).join(" "));
        if (label) n.text = label;
        break;
      }
      case "SegmentedControl": {
        const items = el.tagName === "SELECT" ? Array.from(el.options) : Array.from(el.children);
        n.options = items.map((b) => clean(b.textContent));
        n.selected = items.findIndex((b) => (el.tagName === "SELECT" ? b.selected : b.classList.contains("aiol-on")));
        break;
      }
      case "Spinner":
        n.text = el.getAttribute("aria-label") || "";
        break;
      case "Image":
        if (el.getAttribute("role") === "presentation") n.decorative = true;
        else n.alt = el.alt;
        n.src = el.getAttribute("src") || "";
        break;
      case "Scroll":
        if (el.style.maxHeight) n.max_height = parseInt(el.style.maxHeight, 10);
        break;
    }
    return n;
  }
  // Pre-order walk: wrappers that are not widgets are skipped, their children kept.
  function walk(parentEl, kids, els, parent) {
    for (const el of parentEl.childNodes) {
      // Loose text in a plain element (pages not made by AIOL): a Text of its own.
      if (el.nodeType === 3) {
        const text = clean(el.textContent);
        if (!text) continue;
        const r = el.ownerDocument.createRange();
        r.selectNodeContents(el);
        const b = r.getBoundingClientRect(), win = el.ownerDocument.defaultView;
        const n = { w: "Text", text, box: [Math.round(b.left + win.scrollX), Math.round(b.top + win.scrollY), Math.round(b.width), Math.round(b.height)], id: els.length };
        els.push({ el: parentEl, n, parent, loose: true });
        kids.push(n);
        continue;
      }
      if (el.nodeType !== 1 || !visible(el)) continue;
      const w = kindOf(el);
      if (!w) { walk(el, kids, els, parent); continue; }
      const n = describe(el, w);
      n.id = els.length;
      els.push({ el, n, parent });
      kids.push(n);
      if (CONTAINERS.has(w)) { n.kids = []; walk(el, n.kids, els, n); }
    }
  }

  // ------------------------------------------------------------------ targets for steps
  // Inside a widget (a SegmentedControl's buttons, a Checkbox's box): not a widget itself.
  function insideWidget(el) {
    for (let p = el.parentElement; p; p = p.parentElement) {
      const w = kindOf(p);
      if (w && !CONTAINERS.has(w)) return true;
    }
    return false;
  }
  function targets(doc) {
    const list = [];
    for (const el of doc.querySelectorAll("*")) {
      if (!visible(el) || insideWidget(el)) continue;
      const w = kindOf(el);
      if (w === "SegmentedControl" && el.tagName !== "SELECT") {
        for (const b of el.children) list.push({ w, names: [clean(b.textContent)], el: b });
        continue;
      }
      if (!w || CONTAINERS.has(w) || w === "Spacer" || w === "Divider") continue;
      const n = describe(el, w);
      const names = [n.text, n.placeholder, n.value, n.alt].filter((x) => typeof x === "string" && x !== "");
      list.push({ w, names, el });
    }
    return list;
  }
  function tokens(s) {
    const re = /\s*(?:"((?:[^"\\]|\\.)*)"|(\S+))/gy;
    const toks = [];
    let m;
    while ((m = re.exec(s)) && m[0].trim() !== "") toks.push(m[1] !== undefined ? { q: m[1].replace(/\\(.)/g, "$1") } : { b: m[2] });
    return toks;
  }
  const show = (t) => t.w + (t.names[0] !== undefined ? " " + JSON.stringify(t.names[0]) : "");
  function pick(doc, toks) {
    let w = null, text = null, nth = null;
    for (const t of toks) {
      if (t.q !== undefined) { text = t.q; continue; }
      const m = /^([A-Z][A-Za-z]*)?(?:#(\d+))?$/.exec(t.b);
      if (!m || (!m[1] && !m[2])) throw new Error("cannot read `" + t.b + "`: name a widget (Button, TextField, ...), its text in quotes, and #n for the n-th");
      if (m[1]) w = m[1];
      if (m[2]) nth = +m[2];
    }
    if (!w && text === null && nth === null) throw new Error("which widget? e.g. `Button \"Save\"`, `TextField`, `Checkbox#2`");
    let all = targets(doc).filter((t) => !w || t.w === w);
    let found = all;
    const byText = (text) => {
      const exact = all.filter((t) => t.names.some((x) => clean(x) === clean(text)));
      return exact.length ? exact : all.filter((t) => t.names.some((x) => x.toLowerCase().includes(text.toLowerCase())));
    };
    if (text !== null) {
      found = byText(text);
      // `"+#2"`: the n-th written inside the quotes.
      const m = /^(.*?)\s*#(\d+)$/.exec(text);
      if (!found.length && m && nth === null && byText(m[1]).length) { text = m[1]; nth = +m[2]; found = byText(text); }
    }
    const what = [w, text !== null ? JSON.stringify(text) : null].filter(Boolean).join(" ") || "widget";
    if (!found.length) {
      const here = all.slice(0, 12).map(show).join(", ");
      throw new Error("no " + what + " on the screen" + (here ? "; here: " + here : w ? "" : ""));
    }
    if (nth !== null) {
      if (nth < 1 || nth > found.length) throw new Error(what + " #" + nth + ": there are " + found.length);
      return found[nth - 1];
    }
    if (found.length > 1) throw new Error(found.length + " widgets match " + what + ": " + found.slice(0, 8).map((t, i) => show(t) + " #" + (i + 1)).join(", ") + "; add #n after it, as in " + what + " #2");
    return found[0];
  }
  async function step(win, s) {
    const doc = win.document;
    const toks = tokens(s);
    const verb = toks.length && toks[0].b;
    const rest = toks.slice(1);
    switch (verb) {
      case "click": {
        const t = pick(doc, rest);
        if (t.el.disabled) throw new Error(show(t) + " is disabled");
        const input = t.el.tagName === "LABEL" ? t.el.querySelector("input") : null;
        (input || t.el).click();
        break;
      }
      case "type": {
        const last = rest[rest.length - 1];
        if (!last || last.q === undefined) throw new Error("type needs the text last, in quotes: type TextField \"milk\"");
        const t = pick(doc, rest.length > 1 ? rest.slice(0, -1) : [{ b: "TextField" }]);
        if (!("value" in t.el)) throw new Error(show(t) + " does not take text");
        t.el.focus();
        t.el.value = last.q;
        t.el.dispatchEvent(new win.Event("input", { bubbles: true }));
        t.el.dispatchEvent(new win.Event("change", { bubbles: true }));
        break;
      }
      case "submit": {
        // No target: the field typed into last (it has the focus), else the only one.
        const a = doc.activeElement;
        const t = rest.length ? pick(doc, rest) : a && kindOf(a) === "TextField" ? { el: a } : pick(doc, [{ b: "TextField" }]);
        const key = { key: "Enter", code: "Enter", bubbles: true, cancelable: true };
        const go = t.el.dispatchEvent(new win.KeyboardEvent("keydown", key));
        t.el.dispatchEvent(new win.KeyboardEvent("keyup", key));
        // Enter in a form's field submits the form when the form has a submit button or only
        // this one field (the browser's implicit submission), unless the keydown was cancelled.
        const f = t.el.form;
        if (go && f) {
          const fields = Array.from(f.elements).filter((e) => e.tagName === "INPUT" && !["checkbox", "radio", "button", "submit", "reset", "hidden", "file", "image"].includes(e.type));
          const button = Array.from(f.elements).find((e) => (e.tagName === "BUTTON" && (e.type || "submit") === "submit") || (e.tagName === "INPUT" && (e.type === "submit" || e.type === "image")));
          if (button || fields.length === 1) f.requestSubmit(button && !button.disabled ? button : undefined);
        }
        break;
      }
      case "wait": {
        const ms = rest[0] && /^\d+$/.test(rest[0].b || "") ? +rest[0].b : NaN;
        if (!(ms >= 0)) throw new Error("wait needs milliseconds: wait 500");
        await sleep(ms);
        break;
      }
      case "back":
        // Going back from the first page would leave the app (and the tool would wait in vain).
        if (win.navigation && !win.navigation.canGoBack) throw new Error("there is no page before this one: the app started here");
        win.history.back();
        break;
      case "offline":
      case "hold":
      case "online": {
        const h = win.__aiolTreeHook;
        if (!h || !h.online) throw new Error("this page cannot fetch, so there is no network to change");
        if (verb === "online") h.online();
        else h.net = verb;
        break;
      }
      default:
        throw new Error("unknown step `" + (verb || s) + "`: use click, type, submit, wait, back, offline, hold or online");
    }
  }

  // ------------------------------------------------------------------ warnings
  function rgba(s) {
    const m = /rgba?\(([^)]+)\)/.exec(s || "");
    if (!m) return null;
    const p = m[1].split(/[,\s/]+/).filter(Boolean).map(Number);
    return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 };
  }
  const over = (fg, bg) => ({ r: fg.r * fg.a + bg.r * (1 - fg.a), g: fg.g * fg.a + bg.g * (1 - fg.a), b: fg.b * fg.a + bg.b * (1 - fg.a), a: 1 });
  function background(el) {
    const win = el.ownerDocument.defaultView;
    const layers = [];
    for (let e = el; e && e.nodeType === 1; e = e.parentElement) {
      const c = rgba(win.getComputedStyle(e).backgroundColor);
      if (c && c.a > 0) { layers.push(c); if (c.a >= 1) break; }
    }
    const dark = win.matchMedia("(prefers-color-scheme: dark)").matches && /dark/.test(win.getComputedStyle(el.ownerDocument.documentElement).colorScheme || "");
    let bg = dark ? { r: 18, g: 18, b: 18, a: 1 } : { r: 255, g: 255, b: 255, a: 1 };
    for (let i = layers.length - 1; i >= 0; i--) bg = over(layers[i], bg);
    return bg;
  }
  function lum(c) {
    const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  }
  const hex = (c) => "#" + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
  function contrast(el, n) {
    const win = el.ownerDocument.defaultView;
    const s = win.getComputedStyle(el);
    const bg = background(el);
    let fg = rgba(s.color);
    if (!fg) return;
    if (fg.a < 1) fg = over(fg, bg);
    let opacity = 1;
    for (let e = el; e && e.nodeType === 1; e = e.parentElement) opacity *= parseFloat(win.getComputedStyle(e).opacity) || 1;
    if (opacity < 1) fg = over({ ...fg, a: opacity }, bg);
    const l1 = lum(fg), l2 = lum(bg);
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    const size = parseFloat(s.fontSize), weight = parseInt(s.fontWeight, 10) || 400;
    const need = size >= 24 || (size >= 18.66 && weight >= 700) ? 3 : 4.5;
    if (ratio + 0.005 < need) {
      out.warnings.push({ kind: "contrast", id: n.id, msg: hex(fg) + " on " + hex(bg) + " is " + ratio.toFixed(1) + ":1, needs " + need + ":1" });
    }
  }
  function lineCount(el) {
    const r = el.ownerDocument.createRange();
    r.selectNodeContents(el);
    const tops = new Set();
    for (const rect of r.getClientRects()) if (rect.width > 0) tops.add(Math.round(rect.top));
    return tops.size;
  }
  function checks(doc, els) {
    const win = doc.defaultView;
    const W = win.innerWidth;
    for (const { el, n, parent, loose } of els) {
      const [x, y, w, h] = n.box;
      // Sticking out of its row or column (a Scroll may hold more than it shows).
      if (parent && parent.w !== "Scroll" && w > 0 && h > 0) {
        const [px, py, pw, ph] = parent.box;
        const right = x + w - (px + pw), bottom = y + h - (py + ph);
        if (right > 1 || x < px - 1) out.warnings.push({ kind: "overflow", id: n.id, msg: "sticks out of its " + parent.w + " by " + Math.max(right, px - x) + "px (" + w + "px wide in " + pw + "px)" });
        else if (bottom > 1) out.warnings.push({ kind: "overflow", id: n.id, msg: "sticks out of its " + parent.w + " by " + bottom + "px at the bottom" });
      }
      if (x + w > W + 1 && w > 0 && !(parent && x + w > parent.box[0] + parent.box[2] + 1)) out.warnings.push({ kind: "offscreen", id: n.id, msg: "ends at x=" + (x + w) + ", past the " + W + "px window" });
      // Text cut off inside its own box.
      if ((n.w === "Button" || n.w === "TextField") && el.scrollWidth > el.clientWidth + 1) out.warnings.push({ kind: "clipped", id: n.id, msg: "its text needs " + el.scrollWidth + "px, it has " + el.clientWidth + "px" });
      // A word too long for its line runs out of its box.
      if (n.w === "Text" && !loose && el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1) out.warnings.push({ kind: "overflow", id: n.id, msg: "its text runs " + (el.scrollWidth - el.clientWidth) + "px past its " + el.clientWidth + "px box (a word too long to wrap)" });
      // Tap targets: at least 24x24 (WCAG 2.5.8).
      if (["Button", "TextField", "Checkbox"].includes(n.w) && !n.disabled && w > 0 && (w < 24 || h < 24)) out.warnings.push({ kind: "small-target", id: n.id, msg: w + "x" + h + "px, tap targets need 24x24" });
      if (n.w === "SegmentedControl") for (const b of el.children) { const r = b.getBoundingClientRect(); if (r.width < 24 || r.height < 24) { out.warnings.push({ kind: "small-target", id: n.id, msg: JSON.stringify(clean(b.textContent)) + " is " + Math.round(r.width) + "x" + Math.round(r.height) + "px, tap targets need 24x24" }); break; } }
      if (n.w === "Image" && el.complete && el.naturalWidth === 0 && n.src) out.warnings.push({ kind: "image", id: n.id, msg: "cannot load " + JSON.stringify(n.src) });
      if (n.w === "Button" && !n.text) out.warnings.push({ kind: "empty", id: n.id, msg: "a button with no label" });
      // A label broken over lines: the button is too narrow for it.
      const labels = n.w === "Button" ? [el] : n.w === "SegmentedControl" ? Array.from(el.children) : [];
      for (const b of labels) {
        const lines = lineCount(b);
        if (lines > 1) { out.warnings.push({ kind: "wrapped", id: n.id, msg: JSON.stringify(clean(b.textContent)) + " breaks onto " + lines + " lines in " + Math.round(b.getBoundingClientRect().width) + "px" }); break; }
      }
      // Contrast of what reads as text.
      if (!n.disabled) {
        if (n.w === "Text" || n.w === "Button" || (n.w === "TextField" && n.value)) contrast(el, n);
        if (n.w === "Checkbox" && n.text) { const span = Array.from(el.querySelectorAll("span")).find(visible); if (span) contrast(span, n); }
        if (n.w === "SegmentedControl") for (const b of el.children) contrast(b, n);
      }
    }
    // Siblings drawn on top of each other.
    for (const { n } of els) {
      const kids = n.kids || [];
      for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
        const a = kids[i].box, b = kids[j].box;
        if (!a[2] || !a[3] || !b[2] || !b[3]) continue;
        const ix = Math.min(a[0] + a[2], b[0] + b[2]) - Math.max(a[0], b[0]);
        const iy = Math.min(a[1] + a[3], b[1] + b[3]) - Math.max(a[1], b[1]);
        if (ix > 1 && iy > 1) out.warnings.push({ kind: "overlap", id: kids[i].id, other: kids[j].id, msg: "overlaps by " + ix + "x" + iy + "px" });
      }
    }
    const sw = doc.documentElement.scrollWidth;
    if (sw > W + 1) out.warnings.push({ kind: "page-width", id: null, msg: "the page is " + sw + "px wide in a " + W + "px window, so it scrolls sideways" });
  }

  // ------------------------------------------------------------------ run
  function finish() {
    const s = document.createElement("script");
    s.type = "application/json";
    s.id = "aiol-ui-tree";
    s.textContent = JSON.stringify(out).replace(/</g, "\\u003c");
    document.head.appendChild(s);
  }
  async function run() {
    const win = frame.contentWindow;
    try {
      out.idle = await settle(win);
      for (const s of cfg.steps) {
        try {
          await step(win, s);
          const idle = await settle(win);
          out.steps.push(idle ? { step: s, ok: true } : { step: s, ok: true, note: "still busy after 5s" });
        } catch (e) {
          out.steps.push({ step: s, ok: false, error: String(e && e.message ? e.message : e) });
          break;
        }
      }
      const doc = win.document;
      const root = doc.getElementById("aiol-root") || doc.body;
      const els = [];
      walk(root, out.nodes, els, null);
      checks(doc, els);
      const o = doc.getElementById("aiol-out");
      if (o) {
        out.output = Array.from(o.children).filter((l) => !l.classList.contains("err")).map((l) => l.textContent).join("\n");
        for (const e of o.querySelectorAll(".err")) out.errors.push(e.textContent);
      }
      const h = win.__aiolTreeHook;
      if (h) for (const e of h.errors) if (!out.errors.includes(e)) out.errors.push(e);
      if (h && h.held && h.held.length) out.held = h.held.length;
      out.route = win.location.hash || "";
      out.dark = win.matchMedia("(prefers-color-scheme: dark)").matches;
    } catch (e) {
      out.errors.push("ui tree: " + String(e && e.stack ? e.stack : e));
    }
    finish();
  }
  if (frame.contentDocument && frame.contentDocument.readyState === "complete" && frame.contentWindow.location.href !== "about:blank") run();
  else frame.addEventListener("load", run, { once: true });
})();
