// Runs inside the page (stringified by theme-qa.mjs). Returns a list of
// contrast problems for what is visible right now.
(() => {
  const parse = (s) => {
    const m = s.match(/rgba?\(([^)]+)\)/) ?? s.match(/color\(srgb ([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number);
    const srgb = s.startsWith("color(");
    return { r: srgb ? p[0] * 255 : p[0], g: srgb ? p[1] * 255 : p[1], b: srgb ? p[2] * 255 : p[2], a: p.length > 3 ? p[3] : 1 };
  };
  const over = (top, bot) => {
    const a = top.a + bot.a * (1 - top.a);
    if (a === 0) return { r: 0, g: 0, b: 0, a: 0 };
    const f = (t, b) => (t * top.a + b * bot.a * (1 - top.a)) / a;
    return { r: f(top.r, bot.r), g: f(top.g, bot.g), b: f(top.b, bot.b), a };
  };
  const lum = (c) => {
    const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const SKIP_IMG = new Set(["HTML", "BODY"]);
  // Effective background: composite ancestors' fills over the page colour.
  const bgOf = (el) => {
    const stack = [];
    let e = el, unknown = false;
    while (e && e.nodeType === 1) {
      const cs = getComputedStyle(e);
      if (cs.backgroundImage !== "none" && !SKIP_IMG.has(e.tagName) && !e.classList.contains("dock-root") && !e.classList.contains("pages") && !e.classList.contains("page")) unknown = true;
      const c = parse(cs.backgroundColor);
      if (c && c.a > 0) { stack.push(c); if (c.a >= 1) break; }
      e = e.parentElement;
    }
    let acc = parse(getComputedStyle(document.documentElement).backgroundColor) ?? { r: 0, g: 0, b: 0, a: 1 };
    if (acc.a < 1) acc = over(acc, { r: 255, g: 255, b: 255, a: 1 });
    for (let i = stack.length - 1; i >= 0; i--) acc = over(stack[i], acc);
    return { c: acc, unknown };
  };
  const opacityOf = (el) => { let o = 1; for (let e = el; e && e.nodeType === 1; e = e.parentElement) o *= Number(getComputedStyle(e).opacity); return o; };
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    for (let e = el; e && e.nodeType === 1; e = e.parentElement) {
      const cs = getComputedStyle(e);
      if (cs.display === "none" || cs.visibility === "hidden") return false;
    }
    return true;
  };
  const name = (el) => {
    const cell = el.closest(".cell");
    const kind = cell ? [...cell.classList].find((c) => c.startsWith("k-"))?.slice(2) : "";
    const par = el.parentElement && el.tagName.toLowerCase() !== "span" && /^(path|circle|line|rect|polyline)$/.test(el.tagName) ? `(in ${el.closest("svg")?.parentElement?.tagName.toLowerCase()}${(el.closest("svg")?.parentElement?.className || "").toString().trim().split(/\s+/).filter(Boolean).map((c) => "." + c).join("")}) ` : "";
    return `${kind ? kind + " " : ""}${par}${el.tagName.toLowerCase()}${el.className && typeof el.className === "string" ? "." + el.className.trim().split(/\s+/).join(".") : ""}`;
  };
  const out = [];
  const seen = new Set();
  const add = (kind, el, fg, bg, min, extra = "") => {
    const r = ratio(fg, bg);
    if (r >= min) return;
    const key = `${kind}|${name(el)}|${Math.round(r * 10)}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push({ kind, el: name(el), ratio: Math.round(r * 100) / 100, min, extra });
  };
  const hex = (c) => "#" + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");

  // Text.
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (!n.textContent.trim()) continue;
    const el = n.parentElement;
    if (!el || !visible(el) || el.closest("[aria-hidden=true]") || el.closest("script,style")) continue;
    const cs = getComputedStyle(el);
    const fg0 = parse(cs.color);
    if (!fg0) continue;
    const { c: bg, unknown } = bgOf(el);
    if (unknown) continue;
    const disabled = el.closest(":disabled,[disabled]");
    if (disabled) continue;
    const fg = over({ ...fg0, a: fg0.a * opacityOf(el) }, bg);
    const size = parseFloat(cs.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(cs.fontWeight) >= 700);
    add("text", el, fg, bg, large ? 3 : 4.5, `${hex(fg)} on ${hex(bg)} ${size}px "${n.textContent.trim().slice(0, 24)}"`);
  }
  // Icons, chart lines, gauge arcs: 3:1 against what is behind them.
  for (const s of document.querySelectorAll("svg")) {
    if (!visible(s) || s.closest("[aria-hidden=true]") && !s.closest("button,.shortcut")) continue;
    const { c: bg, unknown } = bgOf(s.parentElement);
    if (unknown) continue;
    const shapes = s.querySelectorAll("path,circle,line,polyline,rect,text,polygon");
    for (const sh of shapes) {
      if (sh.classList.contains("track") || sh.classList.contains("forecast") || sh.closest(".qr")) continue;
      const cs = getComputedStyle(sh);
      for (const prop of ["stroke", "fill"]) {
        const v = cs[prop];
        if (!v || v === "none" || v.startsWith("url")) continue;
        const c = parse(v);
        if (!c) continue;
        if (prop === "fill" && /^(line|polyline)$/.test(sh.tagName)) continue;
        const sw = prop === "stroke" ? parseFloat(cs.strokeWidth) : 1;
        if (prop === "stroke" && !(sw > 0)) continue;
        add("graphic", sh, over({ ...c, a: c.a * Number(cs[prop + "Opacity"]) * opacityOf(sh) }, bg), bg, 3, `${prop} ${hex(c)} on ${hex(bg)}`);
      }
    }
  }
  // Bars and meters: the filled part against its track.
  for (const f of document.querySelectorAll(".bar > span, .meter > span")) {
    if (!visible(f)) continue;
    const track = f.parentElement;
    const { c: bg, unknown } = bgOf(track);
    if (unknown) continue;
    const c = parse(getComputedStyle(f).backgroundColor);
    if (c) add("graphic", f, over(c, bg), bg, 3, `bar ${hex(c)} on ${hex(bg)}`);
  }
  // Theme tokens used as status colours, as text on the page and on cards.
  const root = getComputedStyle(document.documentElement);
  const tok = (n) => {
    const probe = document.createElement("i");
    probe.style.color = `var(${n})`;
    document.body.appendChild(probe);
    const c = parse(getComputedStyle(probe).color);
    probe.remove();
    return c;
  };
  const tokens = {};
  for (const n of ["--bg", "--card", "--fg", "--muted", "--accent", "--accent-fg", "--ok", "--warn", "--danger"]) tokens[n] = tok(n);
  const solid = (c) => (c && c.a < 1 ? over(c, tokens["--bg"] ?? { r: 0, g: 0, b: 0, a: 1 }) : c);
  for (const s of ["--accent", "--ok", "--warn", "--danger", "--muted", "--fg"]) {
    for (const b of ["--bg", "--card"]) if (tokens[s] && tokens[b]) add("token", document.documentElement, solid(tokens[s]), solid(tokens[b]), s === "--fg" ? 7 : s === "--muted" ? 4.5 : 3, `${s} ${hex(tokens[s])} on ${b} ${hex(tokens[b])}`);
  }
  if (tokens["--accent"] && tokens["--accent-fg"]) add("token", document.documentElement, solid(tokens["--accent-fg"]), solid(tokens["--accent"]), 4.5, `--accent-fg on --accent`);
  return { problems: out, tokens: Object.fromEntries(Object.entries(tokens).map(([k, v]) => [k, v && hex(v)])), hc: root.getPropertyValue("--bg") };
})()
