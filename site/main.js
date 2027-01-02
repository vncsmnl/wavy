"use strict";
const $ = id => document.getElementById(id);
const still = matchMedia("(prefers-reduced-motion: reduce)");

/* Words. English lives in index.html; what only the script shows is here. The lines come from locales/. */
const EN = {
  title: document.title, download: "Download Wavy", download_windows: "Download for Windows", pause: "Pause", resume: "Resume", noted: "Noted.", hush: "I'm quiet. Enjoy it.",
  lines: {
    "notice.1.1": "Your body would appreciate a little water.",
    "notice.1.6": "Water, when you get a moment. I can wait.",
    "notice.2.2": "Did the glass quit, or did you forget to tell me?",
    "notice.2.7.missed": "I loved how you pretended not to see the last one. Very natural.",
    "notice.3.2": "The log button doesn't bite. I might.",
    "notice.3.3": "\"In a minute\" was several minutes ago.",
    "notice.4.1.missed": "CONGRATULATIONS. ANOTHER REMINDER IGNORED. YOUR KIDNEYS HAVE NO UNDO BUTTON.",
    "notice.4.3": "Your missing entry has been escalated to the Questionable Decisions Committee.",
    "notice.4.7.missed": "Your silence has been added to the file. HR smiled. HR never smiles.",
  },
};
let words = EN;
const onSpeak = [];

async function speak(code) {
  if (code === "pt-BR") {
    try { words = await (await fetch("lang/pt-BR.json")).json() } catch { code = "en" }
  }
  if (code === "en") words = EN;
  document.documentElement.lang = code;
  document.title = words.title;
  for (const e of document.querySelectorAll("[data-t]")) {
    e.dataset.en ??= e.innerHTML;
    e.innerHTML = words[e.dataset.t] ?? EN[e.dataset.t] ?? e.dataset.en;
  }
  for (const e of document.querySelectorAll("[data-t-alt]")) {
    e.dataset.en ??= e.alt;
    e.alt = words[e.dataset.tAlt] ?? e.dataset.en;
  }
  for (const e of document.querySelectorAll("[data-img]")) e.src = `img/${e.dataset.img}.${code}.webp`;
  $("lang").lang = code === "en" ? "pt-BR" : "en";
  $("lang").textContent = code === "en" ? "Português" : "English";
  for (const f of onSpeak) f();
}

/* How the app changes its tone: see docs/NOTIFICATION_ENGINE.md */
class Tone {
  level = 1; ignored = 0; missed = false; last = null;
  ignore() { if (this.ignored < 4) { this.level = Math.min(4, this.level + 1); this.ignored++ } this.missed = true }
  drink() { this.level = Math.max(1, this.level - 1); this.missed = false }
  next() {
    const fits = Object.keys(EN.lines).filter(id => id[7] === String(this.level) && (this.missed || !id.endsWith(".missed")));
    // After an ignored one, the lines about it come first
    const fresh = fits.filter(id => id !== this.last).sort((a, b) => b.endsWith(".missed") - a.endsWith(".missed"));
    return this.last = fresh[0] ?? fits[0];
  }
}

/* The reminder to try: a day with one every two hours */
{
  const demo = document.querySelector(".demo"), toast = document.querySelector(".toast"), pile = $("pile");
  let tone = new Tone(), hour = 8, line = tone.next(), ignored = [];
  const show = () => {
    demo.dataset.level = tone.level;
    [...$("levels").children].forEach((li, i) => {
      li.classList.toggle("on", i < tone.level);
      if (i + 1 === tone.level) li.setAttribute("aria-current", "true"); else li.removeAttribute("aria-current");
    });
    $("clock").textContent = `${String(hour).padStart(2, "0")}:00`;
    $("line").textContent = words.lines[line];
    pile.replaceChildren(...ignored.slice(0, 3).map((id, i) => {
      const e = document.createElement("div");
      e.style.setProperty("--n", i + 1);
      e.textContent = words.lines[id];
      return e;
    }));
  };
  const next = () => {
    hour += 2;
    if (hour > 22) { hour = 8; tone = new Tone(); ignored = [] }
    line = tone.next();
    show();
    toast.classList.remove("in");
    void toast.offsetWidth;
    toast.classList.add("in");
  };
  $("ignore").addEventListener("click", () => { ignored.unshift(line); tone.ignore(); next() });
  $("log").addEventListener("click", () => { ignored = []; tone.drink(); next() });
  onSpeak.push(show);
}

/* The screens beside the features */
{
  const stage = $("stage"), small = ["open", "break", "paused"], narrow = matchMedia("(max-width: 860px)"), pairs = [];
  for (const [i, group] of [...document.querySelectorAll(".group")].entries()) {
    const name = group.dataset.show, slide = document.createElement("div"), img = new Image();
    img.dataset.img = name;
    img.alt = "";
    img.className = small.includes(name) ? "small" : "panel";
    slide.className = "slide";
    slide.setAttribute("aria-hidden", "true");
    slide.append(img);
    slide.classList.toggle("on", !i);
    pairs.push([group, slide]);
    const show = () => { for (const e of stage.children) e.classList.toggle("on", e === slide) };
    group.addEventListener("pointerenter", show);
    new IntersectionObserver(([e]) => e.isIntersecting && !narrow.matches && show(), { rootMargin: "-45% 0px -50% 0px" }).observe(group);
  }
  // On a phone each screen goes under its own text
  const settle = () => { for (const [group, slide] of pairs) (narrow.matches ? group : stage).append(slide) };
  narrow.addEventListener("change", settle);
  settle();
}

/* The sea, and the ball of the logo that lives on it */
{
  const hero = document.querySelector(".hero"), pitch = document.querySelector(".pitch"), canvas = $("sea"), say = $("say"), c = canvas.getContext("2d");
  const STEP = 6, TICK = 1 / 120, clamp = (x, a, b) => Math.max(a, Math.min(b, x)), smooth = t => (t = clamp(t, 0, 1), t * t * (3 - 2 * t));
  let W = 0, H = 0, scale = 1, rest = [], h = [], v = [], drops = [], bits = [], time = 0, last = 0, owed = 0, frame = 0, seen = true, quiet = false, pointer = null;
  const ball = { x: 0, y: 0, vx: 0, vy: 0, r: 60, home: 0, turn: 0, heat: 0, lids: 0, look: [0, 0], blink: 3, wide: 0 };
  let tone = new Tone(), timer = 0, line = null;

  const swell = (x, lag = 0) => 7 * Math.sin(x / 130 + time * .9 + lag) + 4 * Math.sin(x / 61 - time * 1.3 + lag * 2);
  const at = (list, x) => { const i = clamp(x / STEP, 0, list.length - 1.001), k = Math.floor(i); return list[k] + (list[k + 1] - list[k]) * (i - k) };
  const surface = x => at(rest, x) - at(h, x) - swell(x);

  function build() {
    const first = !W, top = hero.getBoundingClientRect().top;
    W = hero.clientWidth; H = hero.clientHeight;
    scale = Math.min(devicePixelRatio || 1, 2);
    canvas.width = W * scale; canvas.height = H * scale;
    const narrow = W <= 860, text = $("say").previousElementSibling.lastElementChild.getBoundingClientRect().bottom - top;
    // Under the text on the left, and a big wave on the right with the ball in its hollow, as in the logo
    const low = narrow ? text + 210 : Math.max(text + 34, H * .84), high = narrow ? low - 24 : Math.min(low, H * .56);
    ball.r = narrow ? 44 : clamp(W * .052, 52, 92);
    ball.home = W * (narrow ? .7 : .79);
    const n = Math.ceil(W / STEP) + 2;
    rest = Array.from({ length: n }, (_, i) => {
      const u = i * STEP / W;
      return low + (high - low) * smooth((u - (narrow ? .1 : .44)) / (narrow ? .5 : .2)) + (narrow ? 8 : 44) * Math.exp(-(((u - ball.home / W) / .085) ** 2));
    });
    h = Array(n).fill(0); v = Array(n).fill(0);
    ball.x = ball.home;
    ball.y = first && !still.matches ? -ball.r * 2 : surface(ball.x) - ball.r * .48;
    ball.vx = ball.vy = 0;
    wake();
  }

  function push(x, force, wide = 26) {
    const from = Math.max(0, Math.floor((x - wide * 3) / STEP)), to = Math.min(v.length - 1, Math.ceil((x + wide * 3) / STEP));
    for (let i = from; i <= to; i++) v[i] += force * Math.exp(-(((i * STEP - x) / wide) ** 2));
  }
  function splash(x, size) {
    const y = surface(x);
    push(x, -420 * size);
    for (let i = 0; i < 12 * size; i++) bits.push({ x, y, vx: (Math.random() - .5) * 340 * size, vy: -(140 + Math.random() * 330) * size, r: 2 + Math.random() * 5 });
  }

  function step() {
    time += TICK;
    const n = h.length;
    for (let i = 0; i < n; i++) {
      const left = h[Math.max(0, i - 1)], right = h[Math.min(n - 1, i + 1)];
      v[i] = (v[i] + ((left + right - 2 * h[i]) * 2600 - h[i] * 14) * TICK) * .9935;
    }
    for (let i = 0; i < n; i++) h[i] = clamp(h[i] + v[i] * TICK, -90, 90);

    const line = surface(ball.x), deep = clamp((ball.y + ball.r - line) / (2 * ball.r), 0, 1), was = ball.deep ?? 0;
    ball.deep = deep;
    if (!was && deep && ball.vy > 250) splash(ball.x, clamp(ball.vy / 900, .4, 1.3));
    ball.vy += (1500 * (1 - deep / .26) - ball.vy * deep * 9) * TICK;
    const slope = (surface(ball.x + 24) - surface(ball.x - 24)) / 48;
    ball.vx += ((ball.home - ball.x) * 5 + slope * 420 * (deep ? 1 : 0) - ball.vx * 1.6) * TICK;
    ball.x = clamp(ball.x + ball.vx * TICK, ball.r, W - ball.r);
    ball.y += ball.vy * TICK;
    ball.turn += (slope * .7 + ball.vx * .0016 - ball.turn) * 6 * TICK;
    ball.heat += ((tone.level - 1) / 3 - ball.heat) * 3 * TICK;
    ball.wide = Math.max(0, ball.wide - TICK);
    ball.blink -= TICK;
    if (ball.blink < -.14) ball.blink = 2 + Math.random() * 4;
    aim(8 * TICK);

    for (const d of drops) { d.vy += 1700 * TICK; d.y += d.vy * TICK }
    drops = drops.filter(d => {
      const hit = Math.hypot(d.x - ball.x, d.y - ball.y) < ball.r;
      if (!hit && d.y < surface(d.x)) return true;
      if (hit) { ball.vy += 160; ball.wide = .5 }
      splash(d.x, .8);
      return false;
    });
    for (const b of bits) { b.vy += 1100 * TICK; b.x += b.vx * TICK; b.y += b.vy * TICK }
    bits = bits.filter(b => b.y < surface(b.x) + 4 && b.x > 0 && b.x < W);
  }
  function aim(speed) {
    const x = pointer ? pointer.x - ball.x : -ball.r, y = pointer ? pointer.y - ball.y : 0, far = Math.max(90, Math.hypot(x, y));
    ball.look[0] += (x / far - ball.look[0]) * speed;
    ball.look[1] += (y / far - ball.look[1]) * speed;
  }

  function water(color, offset, lag) {
    c.fillStyle = color;
    c.beginPath();
    c.moveTo(0, H);
    for (let i = 0; i < rest.length; i++) {
      const x = i * STEP;
      c.lineTo(x, offset ? rest[i] - h[i] * .5 - offset - swell(x * .8, lag) * 1.5 : rest[i] - h[i] - swell(x));
    }
    c.lineTo(W + STEP, H);
    c.fill();
  }
  const mix = (a, b, t) => `rgb(${a.map((x, i) => Math.round(x + (b[i] - x) * t))})`;
  function paintBall() {
    const { r, heat } = ball, level = tone.level, body = mix([255, 255, 255], [255, 168, 62], heat), shade = mix([196, 229, 247], [226, 118, 40], heat), ink = "#06263d";
    c.save();
    c.translate(ball.x, ball.y);
    c.rotate(ball.turn);
    c.beginPath(); c.arc(0, 0, r, 0, 7); c.fillStyle = shade; c.fill();
    c.save(); c.clip();
    c.beginPath(); c.arc(-r * .12, -r * .16, r * .98, 0, 7); c.fillStyle = body; c.fill();
    c.restore();
    const open = quiet ? .08 : ball.wide ? 1.2 : ball.blink < 0 ? .08 : 1, lx = ball.look[0] * r * .2, ly = ball.look[1] * r * .12 - r * .14;
    for (const side of [-1, 1]) {
      const x = lx + side * r * .3;
      c.fillStyle = ink;
      c.beginPath(); c.ellipse(x, ly, r * .115, r * .18 * open, 0, 0, 7); c.fill();
      if (level > 1 && !quiet && !ball.wide) {
        // The lid falls with sarcasm and tilts with anger
        const tilt = -side * (level - 2) * .24, cut = level === 2 ? -.03 : -.06;
        c.save(); c.translate(x, ly + r * cut); c.rotate(tilt);
        c.fillStyle = body; c.fillRect(-r * .2, -r * .24, r * .4, r * .24);
        c.fillStyle = ink; c.beginPath(); c.roundRect(-r * .17, -r * .035, r * .34, r * .07, r * .035); c.fill();
        c.restore();
      }
    }
    c.strokeStyle = ink; c.lineWidth = r * .07; c.lineCap = "round";
    c.beginPath();
    const mx = lx * 1.1, my = ly + r * .36, curve = quiet ? 0 : [.16, 0, -.1, -.17][level - 1];
    if (ball.wide) c.ellipse(mx, my, r * .07, r * .09, 0, 0, 7);
    else { c.moveTo(mx - r * .15, my); c.quadraticCurveTo(mx, my + r * curve, mx + r * .15, my) }
    c.stroke();
    c.restore();
  }

  function draw() {
    c.setTransform(scale, 0, 0, scale, 0, 0);
    c.clearRect(0, 0, W, H);
    water("#3fc0f9", 34, 2);
    water("#27b1f5", 14, 4.2);
    paintBall();
    c.globalAlpha = .9;
    const deep = c.createLinearGradient(0, H * .5, 0, H);
    deep.addColorStop(0, "#16a2ef"); deep.addColorStop(1, "#0a78c6");
    water(deep, 0, 0);
    c.globalAlpha = 1;
    c.fillStyle = "#16a2ef";
    for (const d of drops) { c.beginPath(); c.moveTo(d.x, d.y - 26); c.quadraticCurveTo(d.x + 13, d.y - 6, d.x + 11, d.y + 2); c.arc(d.x, d.y + 2, 11, 0, Math.PI); c.quadraticCurveTo(d.x - 13, d.y - 6, d.x, d.y - 26); c.fill() }
    c.fillStyle = "#e3f6ff";
    for (const b of bits) { c.beginPath(); c.arc(b.x, b.y, b.r, 0, 7); c.fill() }
    place();
  }
  function place() {
    if (!line) return;
    const w = say.offsetWidth, x = clamp(ball.x - w / 2, 16, W - w - 16), y = Math.max(8, Math.min(ball.y, surface(ball.x)) - ball.r - say.offsetHeight - 18);
    say.style.translate = `${x}px ${y}px`;
    say.style.setProperty("--tail", `${clamp(ball.x - x, 24, w - 24)}px`);
  }

  function tick(now) {
    frame = 0;
    // A slow computer shows fewer pictures, not slower water
    owed = Math.min(owed + (last ? (now - last) / 1000 : TICK), .25);
    last = now;
    for (; owed >= TICK; owed -= TICK) step();
    draw();
    wake();
  }
  function wake() {
    if (!W) return;
    if (still.matches || quiet) { ball.heat = (tone.level - 1) / 3; if (still.matches) ball.y = surface(ball.x) - ball.r * .48; aim(1); draw(); return }
    if (!frame && seen) frame = requestAnimationFrame(tick);
  }

  function stop() { cancelAnimationFrame(frame); frame = last = 0 }

  /* What it says. It gives up after the fifth, so the page does not nag for ever */
  function tell(id) { line = id; say.textContent = id ? words.lines[id] ?? words[id] : say.textContent; say.classList.toggle("on", !!id); place() }
  function later(ms) { clearTimeout(timer); timer = setTimeout(speakUp, ms) }
  let waiting = false, said = 0;
  function speakUp() {
    if (quiet) return;
    if (!seen || document.hidden) return later(1500);
    if (ball.y + ball.r * 2 < surface(ball.x)) return later(300); // still falling
    if (waiting) tone.ignore();
    waiting = true;
    tell(tone.next());
    wake();
    if (++said < 5 && !still.matches) later(7500);
  }
  function soothe() {
    if (quiet) setQuiet(false);
    tone.drink(); waiting = false; said = 0;
    tell("noted");
    later(4000);
    wake();
  }
  function setQuiet(yes) {
    quiet = yes;
    hero.classList.toggle("quiet", yes);
    $("pause").dataset.t = yes ? "resume" : "pause";
    $("pause").textContent = words[$("pause").dataset.t];
    clearTimeout(timer);
    if (yes) { stop(); drops = []; bits = []; tell("hush") } else { waiting = false; tell(null); later(1500) }
    wake();
  }
  const pour = (x, y) => { soothe(); if (!still.matches) { if (y < surface(x) - 20) drops.push({ x, y, vy: 0 }); else { push(x, 420, 34); splash(x, .6) } } };

  $("pause").addEventListener("click", () => setQuiet(!quiet));
  $("pour").addEventListener("click", () => pour(ball.home - ball.r * 1.9, H * .16));
  const where = e => { const r = canvas.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top } };
  const onBall = p => Math.hypot(p.x - ball.x, p.y - ball.y) < ball.r;
  hero.addEventListener("pointermove", e => {
    const p = where(e);
    if (pointer && !quiet && !still.matches) {
      const dx = p.x - pointer.x, dy = p.y - pointer.y, depth = p.y - surface(p.x);
      if (depth > -30) push(p.x, clamp(Math.abs(dx) * 3 - dy * 5, -130, 130) * Math.exp(-Math.max(0, depth) / 130), 30);
    }
    pointer = p;
    canvas.style.cursor = onBall(p) ? "pointer" : "";
  });
  hero.addEventListener("pointerleave", () => pointer = null);
  canvas.addEventListener("click", e => {
    const p = where(e);
    if (!onBall(p)) return pour(p.x, p.y);
    if (quiet || still.matches) return;
    ball.vy = -620; ball.vx += (ball.x - p.x) * 5; ball.wide = .7;
    splash(ball.x, .7);
  });
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) wake(); else stop() }).observe(hero);
  still.addEventListener("change", wake);
  let size = 0;
  const resized = () => { if (hero.clientWidth !== W || Math.abs(hero.clientHeight - H) > 1) { clearTimeout(size); size = setTimeout(build, W ? 120 : 0) } };
  new ResizeObserver(resized).observe(hero);
  // The water starts under the text, which changes with the language
  new ResizeObserver(() => { if (W) { clearTimeout(size); size = setTimeout(build, 120) } }).observe(pitch);
  onSpeak.push(() => { if (line) tell(line) });
  later(2200);
}

/* Downloads. The list gets the newest files; without an answer from GitHub, it leads to the release page */
const agent = navigator.userAgent, windows = /Windows NT/.test(agent);
if (windows) for (const a of document.querySelectorAll("a.get")) a.dataset.t = "download_windows";
Promise.all([
  fetch("https://api.github.com/repos/vncsmnl/wavy/releases/latest").then(r => r.ok ? r.json() : null).catch(() => null),
  navigator.userAgentData?.getHighEntropyValues(["architecture"]).catch(() => null),
]).then(([release, cpu]) => {
  for (const a of document.querySelectorAll("[data-file]")) {
    const file = release?.assets?.find(f => f.name.endsWith(a.dataset.file));
    if (file) a.href = file.browser_download_url;
  }
  if (!windows) return; // A Mac does not tell its chip, nor Linux its packages
  const arch = cpu?.architecture === "arm" ? "arm64" : /Win64|WOW64/.test(agent) ? "x64" : "x86";
  const mine = document.querySelector(`[data-file="${arch}-setup.exe"]`);
  mine.classList.add("mine");
  for (const a of document.querySelectorAll("a.get")) a.href = mine.href;
});

/* Language: the one of the link (?lang=pt), the one chosen before, the one of the browser, or English */
{
  const known = code => /^pt\b/i.test(code ?? "") ? "pt-BR" : /^en\b/i.test(code ?? "") ? "en" : null;
  let saved = null;
  try { saved = localStorage.getItem("wavy-lang") } catch {}
  speak(known(new URLSearchParams(location.search).get("lang")) ?? known(saved) ?? navigator.languages.map(known).find(Boolean) ?? "en");
  $("lang").addEventListener("click", () => {
    const code = $("lang").lang;
    speak(code);
    try { localStorage.setItem("wavy-lang", code) } catch {}
  });
}
